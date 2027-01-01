//! The PC side of J.A.I.'s iPhone app (API 1, the satellite server's `/api/phone/*`): what the
//! phone said of itself, the typed action outbox with its acks, the long poll, the two tools
//! (`phone_do`, `phone_status`), the sentences that reach them and the way an order spoken INTO
//! the app acts on the phone. The phone only records, plays and acts; the PC hears, thinks and
//! speaks (`tts::TtsController::render`).

use crate::crash_guard::lock;
use crate::stark::StarkSystems;
use crate::tools::ToolContext;
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const DO: &str = "phone_do";
pub const STATUS: &str = "phone_status";
/// The protocol's version, answered to `hello`.
const API: u32 = 1;
/// The phone counts as connected for this long after it last spoke.
const CONNECTED_FOR: Duration = Duration::from_secs(180);
/// How long a tool waits for the phone's ack.
const ACK_WAIT: Duration = Duration::from_secs(6);
/// … and for its music, where it listens whether anything really sounds.
const MUSIC_WAIT: Duration = Duration::from_secs(14);
/// What he puts before a reason of the phone's.
const REFUSED: &str = "Your phone couldn't do that, Sir: ";
/// The app's last word where a thing played without internet: it lies on the phone itself.
pub const WITHOUT_INTERNET: &str = "(without internet)";
/// The longest an events poll is held. (The app asks anew each time, which costs its battery; a tunnel lets go after 100 s.)
pub const MAX_WAIT: u64 = 90;
const NOT_CONNECTED: &str = "Your phone isn't connected, Sir.";

// ------------------------------------------------------------------ the phone's state ----

/// What the phone said of itself, its acks and the wake-up of the long poll. One per PC.
#[derive(Clone, Default)]
pub struct PhoneLink(Arc<Link>);

#[derive(Default)]
struct Link {
    wake: tokio::sync::Notify,
    /// Events polls waiting right now.
    polling: AtomicUsize,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    hello: Option<Value>,
    seen: Option<Instant>,
    acks: HashMap<u64, (bool, String)>,
    /// The actions somebody waits for right now.
    open: Vec<u64>,
}

impl PhoneLink {
    /// The outbox got an entry: every waiting poll answers.
    pub fn wake(&self) {
        self.0.wake.notify_waiters();
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn touch(&self) {
        self.state().seen = Some(Instant::now());
    }

    /// `POST /api/phone/hello`: keeps the latest as the phone's status; the answer.
    pub fn hello(&self, body: &Value) -> Value {
        let device: String = body["device"].as_str().unwrap_or("iPhone").chars().take(20).collect();
        runs_there(&device, &body["timers"]);
        // (An iPad beside the iPhone that rings knows nothing of it.)
        if body["rings"] == true || crate::phone_alarms::rings_on(&device) {
            crate::smart_alarm::rings_on_his_phone(body["rings"] == true);
        }
        let mut st = self.state();
        st.hello = Some(body.clone());
        st.seen = Some(Instant::now());
        json!({ "ok": true, "api": API, "name": "J.A.I.", "version": crate::fleet::VERSION, "pc": crate::fleet::pc_name() })
    }

    /// `POST /api/phone/ack`: false when it names no action.
    pub fn ack(&self, body: &Value) -> bool {
        let Some(id) = body["id"].as_u64() else { return false };
        let mut st = self.state();
        st.seen = Some(Instant::now());
        if st.acks.len() >= 64 {
            st.acks.clear();
        }
        st.acks.insert(id, (body["ok"].as_bool().unwrap_or(false), body["detail"].as_str().unwrap_or("").chars().take(300).collect()));
        true
    }

    /// Spoke within three minutes, or an events poll is waiting. (Inside the app he is the phone.)
    pub fn connected(&self) -> bool {
        crate::platform::inside() || self.0.polling.load(Ordering::Acquire) > 0 || self.state().seen.is_some_and(|at| at.elapsed() < CONNECTED_FOR)
    }

    /// The action kinds its app listed (none listed: it has not said).
    fn kinds(&self) -> Vec<String> {
        let st = self.state();
        st.hello.as_ref().and_then(|h| h["kinds"].as_array()).map(|k| k.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
    }

    /// "Your phone is at 82 percent and charging, Sir."
    pub fn battery_line(&self) -> Result<String, String> {
        if !self.connected() {
            return Err(NOT_CONNECTED.into());
        }
        let st = self.state();
        let hello = st.hello.as_ref().ok_or("Your phone hasn't told me its battery yet, Sir.")?;
        let level = hello["battery"].as_f64().filter(|b| (0.0..=1.0).contains(b)).ok_or("Your phone hasn't told me its battery yet, Sir.")?;
        let charging = if hello["charging"].as_bool().unwrap_or(false) { " and charging" } else { "" };
        let note = expiry_note(hello, chrono::Local::now()).unwrap_or_default();
        Ok(format!("Your phone is at {} percent{charging}, Sir.{note}", (level * 100.0).round()))
    }

    fn take_ack(&self, id: u64) -> Option<(bool, String)> {
        self.state().acks.remove(&id)
    }
}

/// The app's own signature, when it runs out by the day after tomorrow (a free Apple ID signs it
/// for seven days): `expires` in its hello, seconds since 1970.
fn expiry_note(hello: &Value, now: chrono::DateTime<chrono::Local>) -> Option<String> {
    let at = chrono::DateTime::from_timestamp(hello["expires"].as_i64()?, 0)?.with_timezone(&chrono::Local);
    if at <= now {
        return Some(" The J.A.I. app on it has run out: I renew it once it is at home and unlocked.".into());
    }
    let when = match (at.date_naive() - now.date_naive()).num_days() {
        0 => "today",
        1 => "tomorrow",
        2 => "the day after tomorrow",
        _ => return None,
    };
    Some(format!(" The J.A.I. app on it runs out {when} at {}: I renew it once it is at home and unlocked.", at.format("%H:%M")))
}

struct Polling<'a>(&'a PhoneLink);

impl<'a> Polling<'a> {
    fn new(link: &'a PhoneLink) -> Self {
        link.0.polling.fetch_add(1, Ordering::AcqRel);
        link.touch();
        Self(link)
    }
}

impl Drop for Polling<'_> {
    fn drop(&mut self) {
        self.0 .0.polling.fetch_sub(1, Ordering::AcqRel);
        self.0.touch();
    }
}

// --------------------------------------------------------------------- the action outbox ----

/// The outbox line of a typed action.
pub fn act_line(kind: &str, args: &Value) -> String {
    format!("ACT|{}", json!({ "kind": kind, "args": args }))
}

/// An outbox entry as the phone's action: a typed one, or a text line shown. None: lines made
/// for the web page alone (a scan, a file offer).
pub fn action_of(id: u64, text: &str) -> Option<Value> {
    if let Some(rest) = text.strip_prefix("ACT|") {
        if let Ok(v) = serde_json::from_str::<Value>(rest) {
            if let Some(kind) = v["kind"].as_str() {
                return Some(json!({ "id": id, "kind": kind, "args": if v["args"].is_object() { v["args"].clone() } else { json!({}) } }));
            }
        }
    }
    if ["AIRDROP|", "SCAN|", "LISTEN|", "VIEW|", "OFFER|"].iter().any(|page| text.starts_with(page)) {
        return None;
    }
    Some(json!({ "id": id, "kind": "show", "args": { "text": text } }))
}

/// The answer of `GET /api/phone/events`.
pub fn events_json(items: &[(u64, String)], next: u64, state: &str) -> Value {
    json!({ "next": next, "state": state, "actions": items.iter().filter_map(|(id, text)| action_of(*id, text)).collect::<Vec<_>>() })
}

/// `GET /api/phone/events?since=&wait=`: at once when there is something newer than `since`,
/// else held for up to `wait` seconds (90 at most) and answered the moment the outbox gets one.
pub async fn poll(stark: &StarkSystems, since: u64, wait: u64, state: &str) -> Value {
    let link = &stark.phone;
    let _polling = Polling::new(link);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(wait.min(MAX_WAIT));
    loop {
        // (Armed before the look, so an entry pushed in between is not missed.)
        let woken = link.0.wake.notified();
        tokio::pin!(woken);
        woken.as_mut().enable();
        // (Who asks for the first time, with a number from beyond the last, gets only what somebody waits for this very moment.)
        let items = if since > stark.satellite_last() {
            let open = link.state().open.clone();
            stark.satellite_since(0).into_iter().filter(|(id, _)| open.contains(id)).collect()
        } else {
            stark.satellite_since(since)
        };
        if !items.is_empty() || tokio::time::timeout_at(deadline, woken).await.is_err() {
            return events_json(&items, stark.satellite_last(), state);
        }
    }
}

// ------------------------------------------------------------------------- the tools ----

pub fn is_tool(name: &str) -> bool {
    matches!(name, DO | STATUS)
}

pub fn definitions() -> Vec<Value> {
    vec![
        json!({"type": "function", "function": {
            "name": DO,
            "description": "Does something on Sir's iPhone (the J.A.I. app): call or FaceTime someone, text them, set an alarm or timer, remind me, turn the flashlight on or off, set the brightness, open an app, navigate with Maps, play, pause or skip music, run a Shortcut, copy something to my phone, ring it so I can find it. Args by kind: call and facetime {to}; sms {to, body}; alarm {time \"HH:MM\", label}; timer {seconds, label}; reminder {text, due}; torch {on}; brightness {level 0-1}; open_app {app}; maps {destination, mode}; music {cmd play|pause|next|previous, query}; shortcut {name, input}; clipboard {text}; ring {}.",
            "parameters": {"type": "object", "properties": {
                "kind": {"type": "string", "enum": ["call", "facetime", "sms", "whatsapp", "mail", "open_url", "open_app", "maps", "music", "timer", "alarm", "reminder", "torch", "brightness", "shortcut", "clipboard", "speak", "show", "locate", "battery", "ring"]},
                "args": {"type": "object"}
            }, "required": ["kind"]}
        }}),
        json!({"type": "function", "function": {
            "name": STATUS,
            "description": "How much battery Sir's phone has and whether it is connected (\"how much battery does my phone have\", \"is my phone connected\").",
            "parameters": {"type": "object", "properties": {}, "required": []}
        }}),
    ]
}

/// The tool's call: the kind and its args, checked and normalised for the phone; what is
/// missing is asked for.
pub fn build_action(raw: &Value) -> Result<(String, Value), String> {
    let kind = raw["kind"].as_str().unwrap_or("").trim().to_lowercase();
    let mut a = if raw["args"].is_object() { raw["args"].clone() } else { raw.clone() };
    if let Some(o) = a.as_object_mut() {
        o.remove("kind");
    }
    let text = |keys: &[&str]| keys.iter().find_map(|k| a[*k].as_str().map(str::trim).filter(|v| !v.is_empty())).map(|v| v.chars().take(3000).collect::<String>());
    let need = |what: &str, v: Option<String>| v.ok_or_else(|| format!("I need {what} for that, Sir."));
    let kind = match kind.as_str() {
        "flashlight" | "light" | "taschenlampe" => "torch",
        "text" | "message" | "imessage" => "sms",
        "navigate" | "navigation" | "directions" | "route" | "map" => "maps",
        "remind" | "reminders" => "reminder",
        "app" | "open" | "launch" => "open_app",
        "copy" | "paste" => "clipboard",
        "phone" | "dial" => "call",
        "play" | "pause" | "skip" | "next" | "previous" => "music",
        "notify" => "show",
        "url" | "link" => "open_url",
        "email" => "mail",
        "find" | "find_phone" | "vibrate" | "klingeln" => "ring",
        k => KINDS.iter().find(|n| **n == k).copied().ok_or_else(|| format!("I don't know how to do \"{k}\" on your phone, Sir."))?,
    };
    let args = match kind {
        "call" | "facetime" => json!({ "to": need("a name or number", text(&["to", "number", "contact", "name", "who"]))? }),
        "sms" => json!({ "to": need("who to text", text(&["to", "number", "contact", "name", "who"]))?, "body": text(&["body", "text", "message"]).unwrap_or_default() }),
        "whatsapp" => json!({ "to": text(&["to", "number", "contact", "name"]), "body": need("the message", text(&["body", "text", "message"]))? }),
        "mail" => json!({ "to": need("an address", text(&["to", "address"]))?, "subject": text(&["subject"]), "body": text(&["body", "text"]) }),
        "open_url" => json!({ "url": need("a link", text(&["url", "link"]))? }),
        "open_app" => json!({ "app": need("an app's name", text(&["app", "name", "app_name"]))? }),
        "maps" => {
            let mode = text(&["mode"]).map(|m| m.to_lowercase()).and_then(|m| match m.as_str() {
                "driving" | "car" | "drive" => Some("driving"),
                "walking" | "walk" | "foot" => Some("walking"),
                "transit" | "public" | "bus" | "train" => Some("transit"),
                _ => None,
            });
            json!({ "destination": need("a destination", text(&["destination", "to", "address", "place"]))?, "mode": mode })
        }
        "music" => {
            let cmd = text(&["cmd", "command", "action"]).unwrap_or_else(|| raw["kind"].as_str().unwrap_or("play").to_string()).to_lowercase();
            let cmd = match cmd.as_str() {
                "play" | "resume" | "music" => "play",
                "pause" | "stop" => "pause",
                "toggle" | "play_pause" => "toggle",
                "next" | "skip" | "next_track" => "next",
                "previous" | "back" | "prev" | "previous_track" => "previous",
                "like" => "like",
                "shuffle" => "shuffle",
                "reshuffle" => "reshuffle",
                "in_order" => "in_order",
                other => return Err(format!("\"{other}\" is not something I can ask your phone's music to do, Sir.")),
            };
            json!({ "cmd": cmd, "query": text(&["query", "song", "artist", "title"]), "uri": text(&["uri"]), "list": text(&["list"]), "name": text(&["name"]), "shuffled": (a["shuffled"] == true).then_some(true) })
        }
        // (What becomes of one that runs there, or how long it still does.)
        "timer" if a["cmd"].is_string() => json!({ "cmd": a["cmd"], "name": text(&["name"]), "seconds": a["seconds"].as_f64(), "device": text(&["device"]) }),
        "timer" => {
            let num = |k: &str| a[k].as_f64().or_else(|| a[k].as_str().and_then(|s| s.trim().parse().ok()));
            let secs = num("seconds").or_else(|| num("minutes").map(|m| m * 60.0)).or_else(|| num("hours").map(|h| h * 3600.0)).filter(|s| *s >= 1.0);
            json!({ "seconds": secs.ok_or("I need a length of time for that, Sir.")?.round() as u64, "label": text(&["label", "title"]), "device": text(&["device"]) })
        }
        "alarm" => {
            let time = text(&["time", "at", "wake_time"]).and_then(|t| clock(&t)).ok_or("I need a time for that alarm, Sir.")?;
            json!({ "time": time, "label": text(&["label", "title"]) })
        }
        "reminder" => json!({ "text": need("what to remind you of", text(&["text", "what", "title"]))?, "due": text(&["due", "when"]) }),
        "torch" => {
            let on = match &a["on"] {
                Value::Bool(b) => *b,
                Value::String(s) => !matches!(s.to_lowercase().as_str(), "off" | "false" | "aus" | "0"),
                _ => true,
            };
            json!({ "on": on, "level": a["level"].as_f64().map(|l| l.clamp(0.0, 1.0)) })
        }
        "brightness" => {
            let level = a["level"].as_f64().or_else(|| a["level"].as_str().and_then(|s| s.trim().parse().ok())).ok_or("I need a brightness level for that, Sir.")?;
            json!({ "level": (if level > 1.0 { level / 100.0 } else { level }).clamp(0.0, 1.0) })
        }
        // (`back`: as loud as it was before it was muted.)
        "volume" if a["back"] == true => json!({ "back": true }),
        "volume" => match (a["level"].as_f64(), a["by"].as_f64()) {
            (Some(level), _) => json!({ "level": level.clamp(0.0, 100.0) }),
            (None, Some(by)) => json!({ "by": by.clamp(-100.0, 100.0) }),
            _ => return Err("I need a loudness for that, Sir.".into()),
        },
        "shortcut" => json!({ "name": need("the Shortcut's name", text(&["name", "shortcut"]))?, "input": text(&["input", "text"]) }),
        "clipboard" | "speak" | "show" => json!({ "text": need("the text", text(&["text", "body", "message"]))? }),
        _ => json!({}),
    };
    // (A missing optional value is no key: the phone reads absence, not null.)
    let args = Value::Object(args.as_object().cloned().unwrap_or_default().into_iter().filter(|(_, v)| !v.is_null()).collect());
    Ok((kind.to_string(), args))
}

/// Every kind the phone is asked for.
pub const KINDS: &[&str] = &[
    "call", "facetime", "sms", "whatsapp", "mail", "open_url", "open_app", "maps", "music", "timer", "alarm", "reminder", "torch", "brightness", "shortcut", "clipboard", "speak", "show", "locate", "battery", "ring", "volume", "alarms",
];

/// "7", "7:30", "07.30", "7 pm", "19 Uhr" as "HH:MM".
pub fn clock(text: &str) -> Option<String> {
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(\d{1,2})(?:[:.](\d{2}))?\s*(am|pm|uhr|o'?clock)?\b").expect("clock expression"));
    let c = CLOCK.captures(text)?;
    let (mut h, m): (u32, u32) = (c[1].parse().ok()?, c.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?);
    match c.get(3).map(|s| s.as_str().to_lowercase()).as_deref() {
        Some("pm") if h < 12 => h += 12,
        Some("am") if h == 12 => h = 0,
        _ => {}
    }
    (h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// Pushes a typed action and tells Sir the truth about it: not connected, refused, done, or
/// sent without an answer within `wait`.
pub async fn send(stark: &StarkSystems, raw: &Value, wait: Duration) -> Result<String, String> {
    let (kind, args) = build_action(raw)?;
    let link = &stark.phone;
    if !link.connected() {
        return crate::telephone::find().filter(|_| kind == "ring").ok_or(NOT_CONNECTED.into());
    }
    let kinds = link.kinds();
    if !kinds.is_empty() && !kinds.contains(&kind) {
        return Err("Your phone's app can't do that yet, Sir.".into());
    }
    let id = stark.push_phone_action(&kind, &args);
    link.state().open.push(id);
    let said = answer_of(link, id, wait).await;
    link.state().open.retain(|open| *open != id);
    said
}

async fn answer_of(link: &PhoneLink, id: u64, wait: Duration) -> Result<String, String> {
    let deadline = Instant::now() + wait;
    loop {
        if let Some((ok, detail)) = link.take_ack(id) {
            return match (ok, detail.is_empty()) {
                (true, true) => Ok("Done, Sir.".into()),
                (true, false) => Ok(detail),
                (false, true) => Err("Your phone couldn't do that, Sir.".into()),
                (false, false) => Err(format!("{REFUSED}{detail}")),
            };
        }
        if Instant::now() >= deadline {
            return Ok("I sent it to your phone, Sir, but it hasn't confirmed yet.".into());
        }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

pub async fn run_tool(tools: &ToolContext, name: &str, args: &Value) -> Result<String, String> {
    // Nothing reaches a real phone from a test or a dry run.
    if crate::live_self_tester::dry() || crate::platform::hands_off() {
        return Ok(crate::tools::NOT_CARRIED_OUT.into());
    }
    match name {
        STATUS => tools.stark.phone.battery_line(),
        _ if args["kind"] == "alarm" => {
            let (_, alarm) = build_action(args)?;
            let set = Box::pin(tools.execute("set_smart_morning_alarm", &json!({ "action": "set", "wake_time": alarm["time"], "label": alarm["label"] }))).await;
            if set.success { Ok(set.output) } else { Err(set.output) }
        }
        // ("Play my music on my phone" without the app: what plays here, through his page there.)
        _ if args["kind"] == "music" && !tools.stark.phone.connected() && matches!(args["args"]["cmd"].as_str(), Some("play" | "pause")) => {
            crate::phone_sound::run(tools, &json!({ "on": args["args"]["cmd"] == "play", "play": args["args"]["query"].as_str().unwrap_or("the music") })).await
        }
        _ if args["kind"] == "music" => {
            let (what, began) = (with_the_song(tools, args).await, Instant::now());
            let done = send(&tools.stark, &what, MUSIC_WAIT).await;
            // (Its kind alone, and no name.)
            let kind = what["args"]["uri"].as_str().and_then(|uri| uri.split(':').nth(1)).unwrap_or("");
            let went = match &done {
                Ok(said) if said.ends_with(WITHOUT_INTERNET) => "done without internet",
                Ok(_) => "done",
                Err(_) => "not done",
            };
            crate::phone_self::took(&["music:", what["args"]["cmd"].as_str().unwrap_or(""), kind, went].into_iter().filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" "), began);
            // (The app says itself what came of it: a whole sentence.)
            let done = done.map_err(|why| why.trim_start_matches(REFUSED).to_string())?;
            if what["args"]["uri"].is_string() {
                tools.music.plays_there(&what["args"], done.ends_with(WITHOUT_INTERNET));
            }
            Ok(done.trim_end_matches(WITHOUT_INTERNET).trim().to_string())
        }
        _ => send(&tools.stark, args, ACK_WAIT).await,
    }
}

/// An order for the phone's music that names something, with the very thing: out of Sir's own library, which needs no line, else a song as
/// it is found in the world. (Spotify on the phone goes to what it is given, and of a search it only shows what it found.)
async fn with_the_song(tools: &ToolContext, args: &Value) -> Value {
    let mut args = args.clone();
    if args["args"]["cmd"] != "play" {
        return args;
    }
    let (music, named) = (tools.music.clone(), args["args"].clone());
    if let Some(there) = tokio::task::spawn_blocking(move || music.there(&named)).await.ok().flatten() {
        (args["args"]["name"], args["args"]["uri"], args["args"]["list"]) = (json!(there.name), json!(there.uri), json!(there.list));
        return args;
    }
    // (A mood or a genre no playlist of his is called after is no song either: Spotify shows what it has of it.)
    if args["args"]["style"].is_string() {
        return args;
    }
    if let Some(query) = args["args"]["query"].as_str().map(str::to_string) {
        let found = crate::music::offered(&query, 1).await;
        if let Some(song) = found.first().and_then(|song| crate::music::spotify_uri(&song.link)) {
            args["args"]["uri"] = json!(song);
        }
    }
    args
}

// ---------------------------------------------------------- orders spoken into the app ----

/// A timer on one of his devices: what it is called there (small letters), how long it is (s), and when it rings (ms; none: it rests).
struct Runs {
    device: String,
    name: String,
    long: u64,
    due: Option<i64>,
}

/// The timers that run on his devices, by their own word (`hello`).
static TIMERS_THERE: Mutex<Vec<Runs>> = Mutex::new(Vec::new());

fn runs_there(device: &str, timers: &Value) {
    let now = chrono::Utc::now().timestamp_millis();
    let mut all = lock(&TIMERS_THERE);
    all.retain(|t| t.device != device);
    all.extend(timers.as_array().into_iter().flatten().take(40).map(|t| Runs { device: device.into(), name: t["name"].as_str().unwrap_or("").to_lowercase(), long: t["long"].as_u64().unwrap_or(0), due: t["left"].as_i64().filter(|_| t["rests"] != true).map(|left| now + left) }));
}

/// Those of that name ("": all of them; "600": of ten minutes). One that has rung for a quarter of an hour is none any more.
fn timers_called<T>(called: &str, of: impl Fn(&Runs) -> T) -> Vec<T> {
    let over = chrono::Utc::now().timestamp_millis() - 900_000;
    lock(&TIMERS_THERE).iter().filter(|t| t.due.is_none_or(|due| due > over) && (called.is_empty() || t.name.contains(called) || t.long.to_string() == called)).map(of).collect()
}

/// On which of his devices a timer of that name runs.
pub fn timer_on(called: &str) -> Option<String> {
    timers_called(called, |t| t.device.clone()).pop()
}

/// In how many seconds one of that name rings there; without a name the next one.
pub fn rings_in(called: &str) -> Option<i64> {
    let now = chrono::Utc::now().timestamp_millis();
    timers_called(called, |t| t.due).into_iter().flatten().filter(|due| *due > now).min().map(|due| (due - now + 999) / 1000)
}

/// What a call says of a timer that runs: what it is called ("": nothing).
fn of_timer(name: &str, args: &Value) -> Option<String> {
    let id = args["id"].as_str().or(args["name"].as_str()).unwrap_or("").trim().to_lowercase();
    match name {
        "timer_left" => (!matches!(id.as_str(), "stopwatch" | "focus")).then(|| id.trim_start_matches("timer").trim_start_matches('_').to_string()),
        "remove_widget" if id == "all timers" => Some(String::new()),
        "create_or_update_widget" | "remove_widget" if args["type"].is_null() => id.strip_prefix("timer").map(|rest| rest.trim_start_matches('_').to_string()),
        _ => None,
    }
}

/// Turns that came from the phone, running (counters: turns may overlap).
static APP_TURNS: AtomicUsize = AtomicUsize::new(0);
static MUSIC_THERE: AtomicUsize = AtomicUsize::new(0);
static CLOCK_THERE: AtomicUsize = AtomicUsize::new(0);
/// … and on which device that last one was said.
static CLOCK_AT: Mutex<String> = Mutex::new(String::new());

/// What is so of a turn from the phone, as long as this lives.
pub struct There(&'static AtomicUsize);

impl There {
    /// It came from the phone app, which plays the reply itself: its orders act on the phone where they can.
    pub fn app() -> Self {
        Self::begin(&APP_TURNS)
    }

    /// The phone itself plays something (its own Spotify) and this PC nothing: "pause", "next song" and "louder", said there, mean the phone.
    pub fn music() -> Self {
        Self::begin(&MUSIC_THERE)
    }

    /// It was said into the app on that device, which has a clock of its own: a timer set there runs and rings there.
    pub fn clock(at: &str) -> Self {
        *lock(&CLOCK_AT) = if crate::phone_sound::is_pad(at) { "iPad" } else { "iPhone" }.into();
        Self::begin(&CLOCK_THERE)
    }

    fn begin(of: &'static AtomicUsize) -> Self {
        of.fetch_add(1, Ordering::AcqRel);
        Self(of)
    }
}

impl Drop for There {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The phone's own action in place of a PC tool's call, where the turn is the phone's. `timer_here`: one of that name runs on the PC, or
/// the phone is out of reach. ("How long is left on the timer?", asked at the PC, means the phone's where there is no other.)
pub fn in_place(name: &str, args: &Value, timer_here: impl FnOnce(&str) -> bool) -> Option<Value> {
    let so = |of: &AtomicUsize| of.load(Ordering::Acquire) > 0;
    let music = so(&MUSIC_THERE) && matches!(name, "control_music" | "media_and_volume_control" | "control_audio_mixer");
    // (A new timer runs where it is said, and one that runs is meant where it runs.)
    let timer = match of_timer(name, args) {
        None => so(&CLOCK_THERE) && name == "create_or_update_widget",
        Some(called) => timer_on(&called).is_some() && (so(&CLOCK_THERE) || !timer_here(&called)),
    };
    // (Inside the phone there is nothing else, whoever calls: a timer that ends the music, too.)
    (app_turn() || music || timer || crate::platform::inside()).then(|| redirect(name, args)).flatten()
}

/// Whether the turn being answered was said on the phone.
pub fn said_there() -> bool {
    app_turn() || CLOCK_THERE.load(Ordering::Acquire) > 0 || crate::platform::inside()
}

/// Whether the turn being answered came from the phone app (it asks for the reply as audio):
/// its reply is not spoken on the PC and its orders act on the phone where they can.
pub fn app_turn() -> bool {
    APP_TURNS.load(Ordering::Acquire) > 0
}

/// A tool the PC would carry out, as the phone does it, for a turn spoken into the app.
pub fn redirect(name: &str, args: &Value) -> Option<Value> {
    let s = |k: &str| args[k].as_str().map(str::trim).filter(|v| !v.is_empty());
    let action = args["action"].as_str().unwrap_or("");
    let call = match name {
        "create_or_update_widget" if args["type"] == "CountdownOrStopwatch" && args["mode"] != "stopwatch" => {
            let secs = args["duration_secs"].as_f64().filter(|d| *d >= 1.0)?;
            // (One without a name of its own is called by its length there, too.)
            let title = s("title").filter(|title| *title != crate::widgets::timer_name(secs as u64)).map(|title| crate::pim::capitalise(title.strip_suffix(" timer").unwrap_or(title)));
            let device = Some(lock(&CLOCK_AT).clone()).filter(|_| CLOCK_THERE.load(Ordering::Acquire) > 0);
            json!({ "kind": "timer", "args": { "seconds": secs, "label": title, "device": device } })
        }
        "create_or_update_widget" | "remove_widget" | "timer_left" if of_timer(name, args).is_some_and(|called| crate::platform::inside() || timer_on(&called).is_some()) => {
            let called = of_timer(name, args)?;
            let (cmd, seconds) = match name {
                "remove_widget" if s("id") == Some("all timers") => ("cancel all", None),
                "remove_widget" => ("cancel", None),
                "timer_left" => ("left", None),
                _ if args["pause"] == true => ("pause", None),
                _ if args["reset"] == true => ("restart", None),
                _ if args["start"] == true => ("go on", None),
                _ if args["add_seconds"].is_number() => ("add", args["add_seconds"].as_f64()),
                _ if args["set_seconds"].is_number() => ("set to", args["set_seconds"].as_f64()),
                _ => return None,
            };
            json!({ "kind": "timer", "args": { "cmd": cmd, "name": called, "seconds": seconds, "device": timer_on(&called).filter(|_| cmd != "cancel all") } })
        }
        "reminders" if action == "set" => {
            let due = args["due_ms"].as_i64().and_then(chrono::DateTime::from_timestamp_millis).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%dT%H:%M:%S").to_string());
            json!({ "kind": "reminder", "args": { "text": s("text")?, "due": due } })
        }
        "open_application" => {
            let app = s("app_name")?;
            if app.starts_with("http") {
                json!({ "kind": "open_url", "args": { "url": app } })
            } else if app.contains(['/', '\\', '.']) {
                return None;
            } else {
                json!({ "kind": "open_app", "args": { "app": app } })
            }
        }
        "control_music" => {
            let named = [("song", s("song_name")), ("artist", s("artist_name")), ("album", s("album_name")), ("playlist", s("playlist_name"))];
            let query = named.iter().filter_map(|(_, name)| *name).collect::<Vec<_>>().join(" ");
            let cmd = match action {
                "shuffle" if query.is_empty() => "shuffle",
                "play" | "play_from_playlist" | "resume" | "shuffle" | "pick_music" => "play",
                "pause" | "stop_all" => "pause",
                "toggle" => "toggle",
                "next_track" => "next",
                "previous_track" => "previous",
                "like" => "like",
                "set_shuffle" => match args["state"].as_str() {
                    Some("off") => "in_order",
                    Some("again") => "reshuffle",
                    _ => "shuffle",
                },
                _ => return None,
            };
            let style = s("style").or(s("mood")).or(s("genre")).filter(|_| cmd == "play" && query.is_empty());
            let query = style.map_or(query, |style| format!("{style} music"));
            let mut call = json!({ "cmd": cmd, "query": (cmd == "play" && !query.is_empty()).then_some(query) });
            if let Some(style) = style {
                call["style"] = json!(style);
            }
            if cmd == "play" {
                for (what, name) in named {
                    if let Some(name) = name {
                        call[what] = json!(name);
                    }
                }
                for (what, is) in [("shuffled", action == "shuffle"), ("pick", action == "pick_music" && call["query"].is_null())] {
                    if is {
                        call[what] = json!(true);
                    }
                }
            }
            json!({ "kind": "music", "args": call })
        }
        "media_and_volume_control" => {
            let cmd = match action {
                "play_pause" => "toggle",
                "next_track" => "next",
                "prev_track" => "previous",
                "set_volume" => return Some(json!({ "kind": "volume", "args": { "level": args["level"].as_f64()? } })),
                "volume_up" | "volume_down" => {
                    let step = args["level"].as_f64().unwrap_or(10.0) * if action == "volume_up" { 1.0 } else { -1.0 };
                    return Some(json!({ "kind": "volume", "args": { "by": step } }));
                }
                _ => return None,
            };
            json!({ "kind": "music", "args": { "cmd": cmd } })
        }
        // (A phone has one loudness: that of its music is the same one. Nothing of a single program of the PC's is meant.)
        "control_audio_mixer" if s("app").is_none_or(crate::audio_mixer::is_music) && args["apps"].is_null() => {
            let number = |key: &str| args[key].as_f64().or_else(|| args[key].as_str()?.trim().trim_end_matches('%').parse().ok());
            let args = match action {
                "set_master" | "set_volume" | "set_app" if args["level"].as_str().is_some_and(|level| level.starts_with(['+', '-'])) => json!({ "by": number("level")? }),
                "set_master" | "set_volume" | "set_app" => json!({ "level": number("level")? }),
                "change_master" | "change_app" if args["times"].is_null() => json!({ "by": number("delta").unwrap_or(10.0) }),
                "mute_master" | "mute_app" => json!({ "level": 0.0 }),
                "unmute_master" | "unmute_app" => json!({ "back": true }),
                _ => return None,
            };
            json!({ "kind": "volume", "args": args })
        }
        _ => return None,
    };
    Some(call)
}

// ------------------------------------------------------------- sentences, said or typed ----

/// The phone named in a sentence: "my phone", "my iPhone", "auf dem Handy".
static MARKED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:(?:on|auf|an|via|per|zu|through|over|durch|über)\s+)?\b(?:(?:my|mein\w*)\s+(?:i?phone|handy|smartphone)|(?:on|auf)\s+(?:the|this|dem|diesem)\s+(?:i?phone|handy|smartphone))\b(?:['’]?s)?").expect("phone marker")
});

macro_rules! re {
    ($pat:expr) => {{
        static R: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).expect("phone order expression"));
        &*R
    }};
}

/// Apps a bare "open …" on the phone app means (anything else needs "on my phone").
const PHONE_APPS: &[&str] = &[
    "spotify", "youtube", "instagram", "whatsapp", "music", "maps", "photos", "shortcuts", "safari", "mail", "messages", "camera", "telegram", "signal", "tiktok", "netflix",
];

fn tool(kind: &str, args: Value) -> Option<(&'static str, Value)> {
    Some((DO, json!({ "kind": kind, "args": args })))
}

/// Sentences for the phone: "turn on my phone's flashlight", "call Max on my phone", "Max auf
/// meinem Handy anrufen". `from_app`: the turn came from the phone app, where the words need
/// no "on my phone" for the orders only a phone can do.
pub fn command(text: &str, from_app: bool) -> Option<(&'static str, Value)> {
    // ("Call me", "call Max and tell him …" are J.A.I.'s own calls; the app dials "call Max".)
    if crate::telephone::command(text).is_some_and(|own| own["action"] != "call" || !own["what"].is_null() || !from_app) {
        return None;
    }
    // ("Play the PC's sound on my phone": what sounds here, and no song of that name.)
    if crate::phone_sound::command(text).is_some_and(|heard| heard["on"] == true && heard["play"].is_null()) {
        return None;
    }
    let marked = MARKED.is_match(text);
    // ("My phone shop" is a shop.)
    if (!marked && !from_app) || re!(r"(?i)\b(?:i?phone|handy|smartphone)\s+(?:shop|store|provider|company|bill|contract|plan|case|screen|charger|number|laden|vertrag|rechnung)\b").is_match(text) {
        return None;
    }
    let mut c = text.trim().trim_end_matches(['.', '!', '?', ' ']).to_string();
    // "copy this to my phone": the phone is the target, not the place.
    if let Some(m) = re!(r"(?i)^(?:copy|kopiere)\s+(.+?)\s+(?:to|auf|zu)\s+(?:my|mein\w*)\s+(?:i?phone|handy|smartphone)(?:['’]?s?\s+(?:clipboard|zwischenablage))?$").captures(&c) {
        return tool("clipboard", json!({ "text": m[1].trim_matches(['"', '“', '”']) }));
    }
    c = MARKED.replace_all(&c, " ").to_string();
    c = re!(r"(?i)^(?:(?:hey\s+)?(?:jai|jay)[,.:]?\s+|(?:can|could|would)\s+you\s+|kannst\s+du\s+|könntest\s+du\s+|i\s+want\s+you\s+to\s+|(?:have|let|get)\s+(?:to\s+)?)+").replace(&c, "").to_string();
    c = re!(r"(?i)\b(?:please|bitte|mal|kurz|doch|schnell|eben)\b").replace_all(&c, " ").to_string();
    c = c.split_whitespace().collect::<Vec<_>>().join(" ");
    let c = c.trim_matches([',', ' ']);
    if c.is_empty() || c.split_whitespace().count() > 24 {
        return None;
    }
    let words = c.split_whitespace().count();
    let lower = c.to_lowercase();
    let has = |w: &str| lower.split(|ch: char| !ch.is_alphanumeric()).any(|x| x == w);

    // "Find my phone", "where's my phone", "lass mein Handy klingeln": it rings, even on silent.
    if marked && re!(r"(?i)^(?:find|ring|where\s+is|where['’]?s|make\s+ring|wo\s+ist|finde\w*|klingeln(?:\s+lassen)?|lass\s+klingeln)$").is_match(c) {
        return tool("ring", json!({}));
    }
    // What iOS keeps from apps ("turn on Do Not Disturb on my phone", "my phone's volume to 30"):
    // Sir's own Shortcut of that name ("JAI Focus On", "JAI Volume"), made once.
    if marked {
        if let Some(m) = re!(r"(?i)^(?:set\s+|turn\s+|put\s+|stell\w*\s+)?(?:the\s+|die\s+)?(?:volume|lautstärke)\s+(?:to\s+|auf\s+|at\s+)?(\d{1,3})\s*(?:%|percent|prozent)?$").captures(c) {
            return tool("shortcut", json!({ "name": "JAI Volume", "input": m[1].parse::<u32>().ok()?.min(100).to_string() }));
        }
        if let Some(name) = phone_setting(c) {
            let off = re!(r"(?i)\b(?:off|aus|disable|deactivate|deaktivier\w*|ausschalten|ausmachen)\b").is_match(c);
            return tool("shortcut", json!({ "name": format!("JAI {name} {}", if off { "Off" } else { "On" }) }));
        }
    }

    // (A remark about the phone is no order for it: "my phone's flashlight is so bright", "its battery died".)
    if re!(r"(?i)\b(?:battery|akku|batterie)\b").is_match(c) && words <= 9 && !re!(r"(?i)\b(?:died|dead|drains?|drained|sucks|bad|laptop|pc|computer|mouse|maus|keyboard|tastatur|headphones?|headset|kopfh\w+|airpods|controller|watch)\b").is_match(c) && (marked || from_app) {
        return Some((STATUS, json!({})));
    }
    if re!(r"(?i)\b(?:flash\s*light|torch|taschenlampe)\b").is_match(c) && words <= 8 && !re!(r"(?i)\b(?:is|was|are|isnt|broken|keeps|too|so|dead|bad)\b").is_match(c) {
        return tool("torch", json!({ "on": !re!(r"(?i)\b(?:off|aus\w*|out)\b").is_match(c) }));
    }
    if let Some(m) = re!(r"(?i)\b(?:brightness|helligkeit)\b.*?(\d{1,3})\s*(?:%|percent|prozent)?").captures(c) {
        return tool("brightness", json!({ "level": m[1].parse::<f64>().ok()?.min(100.0) / 100.0 }));
    }
    if let Some(m) = re!(r"(?i)^(?:run|start|launch|f(?:ü|ue)hre(?:\s+aus)?|starte)\s+(?:the\s+|my\s+|die\s+|das\s+)?(?:shortcut|kurzbefehl)\s+(.+?)$").captures(c) {
        return tool("shortcut", json!({ "name": m[1].trim() }));
    }
    if let Some(m) = re!(r"(?i)^(?:facetime|face\s*time)\s+(.+)$").captures(c) {
        return tool("facetime", json!({ "to": m[1].trim() }));
    }
    // "text Max that I'm late", "schreib Max dass ich spät bin", "send a message to Max saying …".
    if let Some(m) = re!(r"(?i)^(?:send\s+(?:a\s+|an\s+)?(?:text|message|sms)\s+to|(?:text|sms|message|schreib(?:e)?|simse)(?:\s+an)?)\s+(.+?)\s+(saying|that\s+says|that|to\s+say|dass|:)\s*(.+)$").captures(c) {
        let to = m[1].trim();
        if !re!(r"(?i)^(?:me|mir|us|him|her)$").is_match(to) {
            let body = m[3].trim();
            return tool("sms", json!({ "to": to, "body": if m[2].eq_ignore_ascii_case("dass") { crate::whatsapp_client::main_clause(body) } else { body.to_string() } }));
        }
    }
    if let Some(m) = re!(r"(?i)^(?:text|sms)\s+([\p{L}][\p{L} .'-]{0,40})$").captures(c) {
        if !re!(r"(?i)^(?:me|us|back|it)$").is_match(m[1].trim()) {
            return tool("sms", json!({ "to": m[1].trim(), "body": "" }));
        }
    }
    let callee = re!(r"(?i)^(?:call(?:\s+up)?|ring|dial|rufe?|ruf)\s+(.+?)(?:\s+an)?$").captures(c).or_else(|| re!(r"(?i)^(.+?)\s+anrufen$").captures(c));
    if let Some(m) = callee {
        let to = m[1].trim();
        if !re!(r"(?i)^(?:me|us|it|that|this|a|an|the|back|off|out|up|mich|uns)\b").is_match(to) {
            return tool("call", json!({ "to": to }));
        }
    }
    // ("Remind me to charge my phone": it is spoken of, not where the reminder goes. "Have my phone
    // wake me", "an alarm for seven for my phone": it is to do it.)
    if !from_app && !re!(r"(?i)\b(?:on|auf|an|via|per|with|mit|through|over|durch|über|(?:alarm|timer|reminder)\s+(?:to|in))\s+(?:my|the|this|mein\w*|dem|diesem)\s+(?:i?phone|handy|smartphone)\b|\b(?:i?phone|handy|smartphone)(?:['’]?s\b|\s+(?:alarm|timer|countdown|reminder|wecker|erinnerung))|^(?:have|let|make|get|lass)\s+(?:my|mein\w*)\s+(?:i?phone|handy|smartphone)\b|\b(?:alarm|timer|countdown|wecker)\b.*\b(?:for|für)\s+(?:my|mein\w*)\s+(?:i?phone|handy|smartphone)[.!]?$").is_match(text) {
        return None;
    }
    // (His alarms are one list, and the phone rings with it: they are read as anywhere, `phone_alarms`. "On my phone" is none of it.)
    if has("alarm") || has("alarms") || has("wecker") || re!(r"(?i)\b(?:wake me|weck mich)\b").is_match(c) {
        let said = re!(r"(?i)\s+(?:for|für|to|auf)$").replace(c, "").to_string();
        return crate::features::route_text(&said).filter(|route| marked && route.tool == "set_smart_morning_alarm").map(|route| (route.tool, route.args));
    }
    // (A timer is read as anywhere, too; `redirect` says what of it the phone does. That reading comes by here itself, with what is said in
    // the app: so it is asked only for a sentence that names the phone.)
    if has("timer") || has("countdown") {
        if !marked {
            return None;
        }
        let crate::intents::Intent::Tool { name, args } = crate::intents::parse(c)? else { return None };
        return redirect(name, &args).map(|call| (DO, call));
    }
    if let Some((due, what)) = crate::reminders::parse_request(c, chrono::Local::now()) {
        return tool("reminder", json!({ "text": what, "due": due.format("%Y-%m-%dT%H:%M:%S").to_string() }));
    }
    if let Some(m) = re!(r"(?i)^(?:remind me|erinnere mich|erinner mich)\s+(?:to\s+|that\s+|daran,?\s+|an\s+)?(.+)$").captures(c) {
        if !re!(r"(?i)\bwhen\b.*\bback\b|\bwenn\b.*\bzurück\b").is_match(c) {
            return tool("reminder", json!({ "text": m[1].trim() }));
        }
    }
    let nav = re!(r"(?i)^(?:(?:please\s+)?navigat\w*(?:\s+me)?|navigier\w*|directions?|give me directions|route|wegbeschreibung)\s+(?:to\s+|nach\s+|zu\s+|zum\s+|zur\s+)?(.+)$").captures(c);
    let nav = nav.or_else(|| if marked { re!(r"(?i)^(?:take me|bring mich|fahr mich|lotse mich)\s+(?:to\s+|nach\s+|zu\s+|zum\s+|zur\s+)(.+)$").captures(c) } else { None });
    if let Some(m) = nav {
        let mut dest = m[1].trim().to_string();
        let mut mode = None;
        for (pat, which) in [
            (r"(?i)\s+(?:on foot|walking|by foot|zu fu(?:ß|ss))$", "walking"),
            (r"(?i)\s+(?:by (?:public )?transit|by bus|by train|public transport|mit (?:dem|der) (?:bus|bahn|zug)|öffentlich\w*)$", "transit"),
            (r"(?i)\s+(?:by car|driving|mit dem auto)$", "driving"),
        ] {
            let tail = Regex::new(pat).expect("mode tail");
            if tail.is_match(&dest) {
                dest = tail.replace(&dest, "").to_string();
                mode = Some(which);
            }
        }
        return tool("maps", json!({ "destination": dest.trim(), "mode": mode }));
    }
    if let Some(m) = re!(r"(?i)^(?:open|launch|start|öffne|öffnen|starte)\s+(?:the\s+|die\s+|den\s+|das\s+)?(.+?)(?:\s+app)?$").captures(c) {
        let app = m[1].trim();
        // ("Open the Earth on my phone": a window of his own, and no app.)
        if marked && !PHONE_APPS.contains(&app.to_lowercase().as_str()) && crate::phone_windows::command(text).is_some() {
            return None;
        }
        if marked || PHONE_APPS.contains(&app.to_lowercase().as_str()) {
            return tool("open_app", json!({ "app": app }));
        }
    }
    if re!(r"(?i)^(?:play|resume|continue|weiter(?:spielen)?|spiel(?:e)?(?:\s+ab)?)(?:\s+(?:the\s+)?(?:music|song|musik|it))?$").is_match(c) {
        return tool("music", json!({ "cmd": "play" }));
    }
    if re!(r"(?i)^(?:pause|pausiere|stop|halt)(?:\s+(?:the\s+)?(?:music|song|musik|it))?$").is_match(c) {
        return tool("music", json!({ "cmd": "pause" }));
    }
    if re!(r"(?i)^(?:next|skip|nächste\w*|weiter)(?:\s+(?:the\s+)?(?:song|track|one|lied|titel))?$|^skip\s+(?:this\s+)?(?:song|track)$").is_match(c) {
        return tool("music", json!({ "cmd": "next" }));
    }
    if re!(r"(?i)^(?:previous|go back|last|vorherige\w*|zurück)(?:\s+(?:the\s+)?(?:song|track|one|lied|titel))?$").is_match(c) {
        return tool("music", json!({ "cmd": "previous" }));
    }
    if marked {
        if let Some(m) = re!(r"(?i)^(?:play|spiel(?:e)?)\s+(.+)$").captures(c) {
            return tool("music", json!({ "cmd": "play", "query": m[1].trim() }));
        }
    }
    None
}

/// A setting iOS keeps from apps, named as Sir's Shortcut for it ("Wi-Fi", "Focus"), when the
/// words switch it ("turn off wifi"), not when they talk about it ("the wifi is slow").
fn phone_setting(c: &str) -> Option<&'static str> {
    static SETTINGS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
        [
            (r"wi-?fi|wlan", "Wi-Fi"),
            (r"bluetooth", "Bluetooth"),
            (r"do\s+not\s+disturb|don'?t\s+disturb|focus(?:\s+mode)?|nicht\s+st(?:ö|oe)ren|fokus", "Focus"),
            (r"low\s+power(?:\s+mode)?|power\s+sav\w*|battery\s+saver|energiesparmodus|stromsparmodus", "Low Power"),
            (r"dark\s+mode|dunkelmodus|dunkler\s+modus", "Dark Mode"),
            (r"airplane\s+mode|aeroplane\s+mode|flight\s+mode|flugmodus", "Airplane Mode"),
            (r"mobile\s+data|cellular(?:\s+data)?|mobile\s+daten", "Mobile Data"),
        ]
        .into_iter()
        .map(|(p, n)| (Regex::new(&format!(r"(?i)\b(?:{p})\b")).expect("phone setting"), n))
        .collect()
    });
    let remark = re!(r"(?i)\b(?:is|was|are|isn'?t|doesn'?t|keeps|slow|broken|weak|ist|geht|langsam|kaputt)\b").is_match(c);
    // (An order for later or for something else that names a setting is not this one: "remind me
    // to turn off bluetooth", "when I'm home turn on wifi".)
    let later = re!(r"(?i)\b(?:remind\w*|erinner\w*|timer|alarm|wecker|tomorrow|morgen|tonight|later|später|when|wenn|if|falls|at\s+\d|um\s+\d|in\s+\d+)\b").is_match(c);
    if remark || later || c.split_whitespace().count() > 10 {
        return None;
    }
    let (setting, name) = SETTINGS.iter().find(|(r, _)| r.is_match(c))?;
    let at = setting.find(c)?;
    // The order switches it ("turn off wifi", "schalte das WLAN aus"), or names it with its state
    // ("wifi off", "Flugmodus an", "WLAN ausschalten").
    let verb_first = re!(r"(?i)^(?:turn|switch|put|set|enable|disable|activate|deactivate|toggle|schalt\w*|mach\w*|aktivier\w*|deaktivier\w*|stell\w*)\b").is_match(c);
    let named_first = re!(r"(?i)^(?:(?:the|das|den|die)\s+)?$").is_match(&c[..at.start()])
        && re!(r"(?i)^\s*(?:on|off|an|aus|ein|(?:an|aus|ein)(?:schalten|machen)|(?:de)?aktivieren)$").is_match(&c[at.end()..]);
    (verb_first || named_first).then_some(*name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(text: &str, app: bool) -> Option<(String, Value)> {
        command(text, app).map(|(n, a)| (n.to_string(), a))
    }

    fn act(text: &str, app: bool) -> Option<(String, Value)> {
        let (name, args) = cmd(text, app)?;
        assert!(name == DO || name == STATUS);
        Some((args["kind"].as_str().unwrap_or("status").to_string(), args["args"].clone()))
    }

    #[test]
    fn act_lines_round_trip_and_text_becomes_show() {
        let line = act_line("torch", &json!({ "on": true }));
        assert_eq!(line, r#"ACT|{"args":{"on":true},"kind":"torch"}"#);
        assert_eq!(action_of(17, &line), Some(json!({ "id": 17, "kind": "torch", "args": { "on": true } })));
        assert_eq!(action_of(3, "Dinner is ready"), Some(json!({ "id": 3, "kind": "show", "args": { "text": "Dinner is ready" } })));
        assert_eq!(action_of(4, "ACT|not json").map(|a| a["kind"].clone()), Some(json!("show")));
        assert_eq!(action_of(5, "SCAN|document"), None);
        assert_eq!(action_of(6, "AIRDROP|1|a.pdf"), None);
    }

    #[test]
    fn the_events_answer_has_the_protocols_shape() {
        let items = vec![(5, act_line("timer", &json!({ "seconds": 60 }))), (6, "hi".to_string())];
        let v = events_json(&items, 6, "idle");
        assert_eq!(v["next"], 6);
        assert_eq!(v["state"], "idle");
        assert_eq!(v["actions"][0], json!({ "id": 5, "kind": "timer", "args": { "seconds": 60 } }));
        assert_eq!(v["actions"][1]["kind"], "show");
        assert_eq!(events_json(&[], 6, "idle")["actions"], json!([]));
    }

    #[test]
    fn hello_is_answered_and_remembered() {
        let link = PhoneLink::default();
        assert!(!link.connected());
        let v = link.hello(&json!({ "device": "iPhone", "kinds": ["torch", "call"], "battery": 0.82, "charging": true }));
        assert_eq!((v["ok"].clone(), v["api"].clone(), v["name"].clone()), (json!(true), json!(1), json!("J.A.I.")));
        assert_eq!(v["version"], crate::fleet::VERSION);
        assert!(link.connected());
        assert_eq!(link.kinds(), vec!["torch", "call"]);
        assert_eq!(link.battery_line().unwrap(), "Your phone is at 82 percent and charging, Sir.");
        assert_eq!(PhoneLink::default().battery_line().unwrap_err(), "Your phone isn't connected, Sir.");
        assert!(link.ack(&json!({ "id": 9, "ok": true, "detail": "Torch on." })));
        assert!(!link.ack(&json!({ "ok": true })));
        assert_eq!(link.take_ack(9), Some((true, "Torch on.".into())));
        assert_eq!(v["pc"], crate::fleet::pc_name());
        // The app's signature: named from the day before the day after tomorrow, by the calendar.
        use chrono::TimeZone;
        let now = chrono::Local.with_ymd_and_hms(2026, 12, 10, 23, 0, 0).unwrap();
        let at = |d: u32, h: u32| json!({ "expires": chrono::Local.with_ymd_and_hms(2026, 12, d, h, 30, 0).unwrap().timestamp() });
        assert_eq!(expiry_note(&at(11, 3), now).as_deref(), Some(" The J.A.I. app on it runs out tomorrow at 03:30: I renew it once it is at home and unlocked."));
        assert!(expiry_note(&at(12, 23), now).unwrap().contains("the day after tomorrow at 23:30"));
        assert_eq!(expiry_note(&at(13, 0), now), None, "three days ahead: nothing yet");
        assert!(expiry_note(&at(10, 22), now).unwrap().contains("has run out"));
        assert_eq!(expiry_note(&json!({}), now), None, "an app that does not say");
    }

    #[test]
    fn a_phone_not_heard_from_for_three_minutes_is_not_connected() {
        let link = PhoneLink::default();
        link.hello(&json!({}));
        link.state().seen = Some(Instant::now() - Duration::from_secs(181));
        assert!(!link.connected());
    }

    #[tokio::test]
    async fn the_long_poll_answers_at_once_when_there_is_news_and_wakes_on_a_push() {
        let stark = StarkSystems::in_memory();
        let id = stark.push_phone_action("torch", &json!({ "on": true }));
        let v = poll(&stark, 0, 5, "idle").await;
        assert_eq!(v["actions"][0]["id"], id);
        // Nothing newer: held, and the push wakes it long before the wait is over.
        let waiting = stark.clone();
        let task = tokio::spawn(async move { poll(&waiting, id, 20, "thinking").await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(stark.phone.connected(), "a waiting poll counts as connected");
        let started = Instant::now();
        let second = stark.push_phone_action("music", &json!({ "cmd": "pause" }));
        let v = tokio::time::timeout(Duration::from_secs(3), task).await.expect("woken").unwrap();
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!((v["next"].clone(), v["state"].clone(), v["actions"][0]["kind"].clone()), (json!(second), json!("thinking"), json!("music")));
        // A wait that runs out answers with none.
        let v = poll(&stark, second, 0, "idle").await;
        assert_eq!(v["actions"], json!([]));
    }

    /// An app that comes just now gets what somebody waits for, and nothing older.
    #[tokio::test]
    async fn who_asks_for_the_first_time_gets_the_order_that_waits() {
        let stark = StarkSystems::in_memory();
        stark.push_phone_action("torch", &json!({ "on": true }));
        let first = || poll(&stark, 1 << 62, 0, "idle");
        assert_eq!(first().await["actions"], json!([]), "that one is over");
        stark.phone.hello(&json!({ "kinds": ["torch"] }));
        let (waits, torch) = (stark.clone(), json!({ "kind": "torch", "args": { "on": false } }));
        let said = tokio::spawn(async move { send(&waits, &torch, Duration::from_millis(400)).await });
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert_eq!(first().await["actions"][0]["args"]["on"], json!(false));
        said.await.unwrap().unwrap();
        assert_eq!(first().await["actions"], json!([]));
    }

    #[tokio::test]
    async fn the_tool_tells_the_truth_about_the_ack() {
        let stark = StarkSystems::in_memory();
        let torch = json!({ "kind": "flashlight", "args": { "on": true } });
        assert_eq!(send(&stark, &torch, Duration::from_millis(100)).await.unwrap_err(), "Your phone isn't connected, Sir.");
        stark.phone.hello(&json!({ "kinds": ["torch", "call"] }));
        // Acked at once: its detail is the answer; refused: said so; silent: not claimed done.
        let (phone, first) = (stark.clone(), stark.satellite_last() + 1);
        let answer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(80)).await;
            phone.phone.ack(&json!({ "id": first, "ok": true, "detail": "Torch on." }));
            tokio::time::sleep(Duration::from_millis(150)).await;
            phone.phone.ack(&json!({ "id": first + 1, "ok": false, "detail": "no torch" }));
        });
        let long = Duration::from_secs(10);
        assert_eq!(send(&stark, &torch, long).await.unwrap(), "Torch on.");
        assert_eq!(send(&stark, &torch, long).await.unwrap_err(), "Your phone couldn't do that, Sir: no torch");
        answer.await.unwrap();
        assert!(send(&stark, &torch, Duration::from_millis(100)).await.unwrap().contains("hasn't confirmed"));
        assert!(send(&stark, &json!({ "kind": "alarm", "args": { "time": "07:00" } }), Duration::from_millis(50)).await.unwrap_err().contains("can't do that yet"));
        // The outbox holds what was sent, typed.
        let sent = stark.satellite_since(0);
        assert_eq!(action_of(sent[0].0, &sent[0].1).unwrap()["args"], json!({ "on": true }));
    }

    #[test]
    fn calls_are_checked_and_normalised() {
        let ok = |v: Value| build_action(&v).unwrap();
        assert_eq!(ok(json!({ "kind": "call", "args": { "to": "Max Mustermann" } })), ("call".into(), json!({ "to": "Max Mustermann" })));
        assert_eq!(ok(json!({ "kind": "text", "to": "Max", "text": "late" })), ("sms".into(), json!({ "to": "Max", "body": "late" })));
        assert_eq!(ok(json!({ "kind": "timer", "args": { "minutes": 10 } })), ("timer".into(), json!({ "seconds": 600 })));
        assert_eq!(ok(json!({ "kind": "alarm", "args": { "time": "7" } })), ("alarm".into(), json!({ "time": "07:00" })));
        assert_eq!(ok(json!({ "kind": "alarm", "args": { "time": "7:30 pm", "label": "Gym" } })), ("alarm".into(), json!({ "time": "19:30", "label": "Gym" })));
        assert_eq!(ok(json!({ "kind": "flashlight", "args": { "on": "off" } })), ("torch".into(), json!({ "on": false })));
        assert_eq!(ok(json!({ "kind": "brightness", "args": { "level": 50 } })), ("brightness".into(), json!({ "level": 0.5 })));
        assert_eq!(ok(json!({ "kind": "maps", "args": { "to": "Musterstadt", "mode": "walk" } })), ("maps".into(), json!({ "destination": "Musterstadt", "mode": "walking" })));
        assert_eq!(ok(json!({ "kind": "skip" })), ("music".into(), json!({ "cmd": "next" })));
        assert_eq!(ok(json!({ "kind": "locate" })), ("locate".into(), json!({})));
        for bad in [json!({ "kind": "call" }), json!({ "kind": "alarm", "args": { "time": "25:99" } }), json!({ "kind": "timer", "args": {} }), json!({ "kind": "teleport" }), json!({})] {
            assert!(build_action(&bad).is_err(), "{bad}");
        }
        // Every kind in the table is one the builder knows.
        for k in KINDS {
            let probe = json!({ "kind": k, "args": { "to": "x", "body": "x", "url": "https://example.com", "app": "x", "destination": "x", "seconds": 5, "time": "07:00", "text": "x", "level": 1, "name": "x" } });
            assert_eq!(build_action(&probe).unwrap().0, *k);
        }
    }

    #[test]
    fn the_phone_is_reached_from_the_pc_by_its_name() {
        let t = |s: &str| act(s, false);
        assert_eq!(t("Turn on my phone's flashlight"), Some(("torch".into(), json!({ "on": true }))));
        assert_eq!(t("turn the flashlight off on my phone"), Some(("torch".into(), json!({ "on": false }))));
        assert_eq!(t("Taschenlampe an auf meinem Handy"), Some(("torch".into(), json!({ "on": true }))));
        assert_eq!(t("call Max Mustermann on my phone"), Some(("call".into(), json!({ "to": "Max Mustermann" }))));
        assert_eq!(t("ruf Max auf meinem Handy an"), Some(("call".into(), json!({ "to": "Max" }))));
        assert_eq!(t("FaceTime Max on my iPhone"), Some(("facetime".into(), json!({ "to": "Max" }))));
        assert_eq!(t("text Max that I'm late on my phone"), Some(("sms".into(), json!({ "to": "Max", "body": "I'm late" }))));
        assert_eq!(t("schreib Max auf meinem Handy dass ich spät bin"), Some(("sms".into(), json!({ "to": "Max", "body": "ich bin spät" }))));
        // (His alarms are one list, whichever device rings.)
        for alarm in ["set an alarm for 7:30 on my phone", "set my phone alarm for 7:30", "set an alarm for 7:30 for my phone", "have my phone wake me at 7:30"] {
            let (tool, args) = command(alarm, false).expect(alarm);
            assert_eq!((tool, args["wake_time"].as_str()), ("set_smart_morning_alarm", Some("07:30")), "{alarm}: {args}");
        }
        let (_, args) = command("wake me at 6:45 every weekday on my phone", false).unwrap();
        assert!(args["repeat"].as_str().is_some_and(|days| crate::reminders::days_mask(days) == Some(31)), "{args}");
        assert_eq!(t("set a timer for 10 minutes on my phone"), Some(("timer".into(), json!({ "seconds": 600.0, "label": null, "device": null }))));
        assert_eq!(t("start a 1 hour 30 minute timer on my phone"), Some(("timer".into(), json!({ "seconds": 5400.0, "label": null, "device": null }))));
        assert_eq!(t("set a pizza timer for 12 minutes on my phone"), Some(("timer".into(), json!({ "seconds": 720.0, "label": "Pizza", "device": null }))));
        for reminder in ["remind me to buy milk on my phone", "have my phone remind me to buy milk"] {
            assert_eq!(t(reminder), Some(("reminder".into(), json!({ "text": "buy milk" }))), "{reminder}");
        }
        assert_eq!(t("navigate to Musterstadt on my phone"), Some(("maps".into(), json!({ "destination": "Musterstadt", "mode": null }))));
        assert_eq!(t("take me to Musterstadt on foot on my phone"), Some(("maps".into(), json!({ "destination": "Musterstadt", "mode": "walking" }))));
        assert_eq!(t("open Spotify on my phone"), Some(("open_app".into(), json!({ "app": "Spotify" }))));
        assert_eq!(t("open the settings app on my phone"), Some(("open_app".into(), json!({ "app": "settings" }))));
        assert_eq!((t("open the Earth on my phone"), t("Öffne den Mixer auf meinem Handy"), t("open the settings on my phone")), (None, None, None), "his own windows");
        assert_eq!(t("skip the song on my phone"), Some(("music".into(), json!({ "cmd": "next" }))));
        assert_eq!(t("play Back in Black on my phone"), Some(("music".into(), json!({ "cmd": "play", "query": "Back in Black" }))));
        assert_eq!(t("copy https://example.com to my phone"), Some(("clipboard".into(), json!({ "text": "https://example.com" }))));
        assert_eq!(t("run the shortcut Gute Nacht on my phone"), Some(("shortcut".into(), json!({ "name": "Gute Nacht" }))));
        assert_eq!(t("set my phone's brightness to 40 percent"), Some(("brightness".into(), json!({ "level": 0.4 }))));
        assert_eq!(cmd("how much battery does my phone have", false), Some((STATUS.into(), json!({}))));
        assert_eq!(cmd("wie viel Akku hat mein Handy", false), Some((STATUS.into(), json!({}))));
        assert_eq!(cmd("how much battery do I have", true), Some((STATUS.into(), json!({}))), "said into the phone it is the phone's");
        assert!(cmd("how much battery do I have", false).is_none() && cmd("how much battery does my headset have", true).is_none());
    }

    #[test]
    fn what_is_no_order_for_the_phone_stays_where_it_was() {
        for s in [
            "turn on the flashlight",
            "call Max",
            "open Spotify",
            "set an alarm for 7",
            "the brightness on my phone keeps changing by itself",
            "my phone is slow today",
            "I dropped my phone",
            "call my phone shop a liar",
            "how much battery does my laptop have",
            "play some music",
            "remind me to charge my phone tonight",
            "erinnere mich um sechs daran, mein Handy zu laden",
            "set an alarm for 7:30 to charge my phone",
        ] {
            assert_eq!(cmd(s, false), None, "{s}");
        }
    }

    #[test]
    fn spoken_into_the_app_the_orders_only_a_phone_can_do_act_on_it() {
        let t = |s: &str| act(s, true);
        assert_eq!(t("flashlight on"), Some(("torch".into(), json!({ "on": true }))));
        assert_eq!(t("call Max"), Some(("call".into(), json!({ "to": "Max" }))));
        assert_eq!(t("set an alarm for seven thirty").map(|a| a.0), None, "words for numbers are the PC parser's");
        // (In the app too an alarm is read where all of them are: its days, its music, "move it".)
        assert_eq!(command("set an alarm for 7", true), None);
        // (A timer is read as anywhere: its name was lost, and "add five minutes to the timer" set a second one.)
        for s in ["set a timer for 5 minutes", "set a pizza timer for 12 minutes", "add five minutes to the timer", "cancel the timer"] {
            assert_eq!(t(s), None, "{s}");
        }
        assert_eq!(t("open Spotify"), Some(("open_app".into(), json!({ "app": "Spotify" }))));
        assert_eq!(t("pause"), Some(("music".into(), json!({ "cmd": "pause" }))));
        assert_eq!(t("next song"), Some(("music".into(), json!({ "cmd": "next" }))));
        assert_eq!(t("navigate to Musterstadt").map(|a| a.0), Some("maps".into()));
        // JAI's own orders and unknown apps are not hijacked.
        for s in ["open the workshop", "open my calendar window", "what is the weather", "cancel the alarm", "how much time is left on the timer", "call me an optimist", "play Back in Black"] {
            assert_eq!(cmd(s, true), None, "{s}");
        }
    }

    #[test]
    fn the_phone_rings_and_its_settings_go_through_sirs_shortcuts() {
        let t = |s: &str| act(s, false);
        for s in ["Find my phone", "Jay, where's my iPhone?", "Where is my phone", "Can you ring my phone", "Lass mein Handy klingeln", "Wo ist mein Handy?"] {
            assert_eq!(t(s), Some(("ring".into(), json!({}))), "{s}");
        }
        let shortcut = |s: &str| t(s).filter(|a| a.0 == "shortcut").map(|a| (a.1["name"].as_str().unwrap_or("").to_string(), a.1["input"].as_str().map(String::from)));
        for (s, name) in [
            ("Turn on Do Not Disturb on my phone", "JAI Focus On"),
            ("Turn off my phone's wifi", "JAI Wi-Fi Off"),
            ("Put my phone on do not disturb", "JAI Focus On"),
            ("Set my phone to airplane mode", "JAI Airplane Mode On"),
            ("turn on battery saver on my phone", "JAI Low Power On"),
            ("Schalte das WLAN auf meinem Handy aus", "JAI Wi-Fi Off"),
            ("Mach den Flugmodus auf meinem Handy an", "JAI Airplane Mode On"),
            ("Disable bluetooth on my iPhone", "JAI Bluetooth Off"),
            ("Switch my phone to dark mode", "JAI Dark Mode On"),
        ] {
            assert_eq!(shortcut(s), Some((name.to_string(), None)), "{s}");
        }
        assert_eq!(shortcut("Set my phone's volume to 30"), Some(("JAI Volume".into(), Some("30".into()))));
        assert_eq!(shortcut("Stell die Lautstärke auf meinem Handy auf 250 Prozent"), Some(("JAI Volume".into(), Some("100".into()))));
        // Talk about the phone is no order, and said into the app the PC's own settings stay the PC's.
        assert_eq!(shortcut("wifi off on my phone"), Some(("JAI Wi-Fi Off".into(), None)));
        assert_eq!(shortcut("Flugmodus an auf meinem Handy"), Some(("JAI Airplane Mode On".into(), None)));
        assert_eq!(shortcut("WLAN ausschalten auf meinem Handy"), Some(("JAI Wi-Fi Off".into(), None)));
        assert_eq!(shortcut("Flugmodus einschalten auf meinem Handy"), Some(("JAI Airplane Mode On".into(), None)));
        assert_eq!(shortcut("Bluetooth deaktivieren auf meinem Handy"), Some(("JAI Bluetooth Off".into(), None)));
        // An order for later, a question, or another order that names a setting is not a switch.
        for s in [
            "remind me to turn off bluetooth on my phone",
            "set a timer to turn off wifi on my phone",
            "when I get home turn on wifi on my phone",
            "is wifi on on my phone",
            "does my phone have bluetooth on",
            "play focus music on my phone",
            "erinnere mich morgen das WLAN auf meinem Handy auszuschalten",
        ] {
            assert_eq!(t(s).map(|a| a.0).filter(|k| k == "shortcut"), None, "{s}");
        }
        for s in ["my phone's wifi is so slow", "is my phone in dark mode", "my phone keeps losing bluetooth", "find", "where is it"] {
            assert_ne!(t(s).map(|a| a.0), Some("shortcut".into()), "{s}");
            assert_ne!(t(s).map(|a| a.0), Some("ring".into()), "{s}");
        }
        for s in ["turn on dark mode", "turn off wifi", "find my keys"] {
            assert_eq!(cmd(s, true), None, "{s}");
        }
    }

    #[test]
    fn a_pc_tool_called_in_an_app_turn_becomes_the_phones_action() {
        let r = |n: &str, a: Value| redirect(n, &a);
        // (His alarms are one list: the phone hears of it by itself.)
        assert_eq!(r("set_smart_morning_alarm", json!({ "wake_time": "06:30", "label": "Run" })), None);
        // A timer that runs on the phone is the one he means there; without one they are the PC's. (Devices of other names than those which
        // say hello in the other tests meanwhile.)
        assert_eq!(r("timer_left", json!({ "name": "" })), None);
        runs_there("his phone", &json!([{ "name": "Pizza", "long": 720, "left": 400_000 }, { "name": "", "long": 600, "left": 90_000 }]));
        // (An iPad that runs none says so too: those of the iPhone stand.)
        runs_there("his pad", &json!([]));
        for (tool, call, cmd, name, seconds) in [
            ("timer_left", json!({ "name": "" }), "left", "", None),
            ("timer_left", json!({ "name": "pizza" }), "left", "pizza", None),
            ("create_or_update_widget", json!({ "id": "timer", "pause": true }), "pause", "", None),
            ("create_or_update_widget", json!({ "id": "timer", "start": true }), "go on", "", None),
            ("create_or_update_widget", json!({ "id": "timer", "start": true, "reset": true }), "restart", "", None),
            ("create_or_update_widget", json!({ "id": "timer_pizza", "add_seconds": 300 }), "add", "pizza", Some(300.0)),
            ("create_or_update_widget", json!({ "id": "timer_600", "set_seconds": 900 }), "set to", "600", Some(900.0)),
            ("remove_widget", json!({ "id": "timer" }), "cancel", "", None),
            ("remove_widget", json!({ "id": "all timers" }), "cancel all", "", None),
        ] {
            assert_eq!(r(tool, call.clone()), Some(json!({ "kind": "timer", "args": { "cmd": cmd, "name": name, "seconds": seconds, "device": (cmd != "cancel all").then_some("his phone") } })), "{call}");
        }
        assert_eq!([rings_in(""), rings_in("pizza"), rings_in("tea")], [Some(90), Some(400), None]);
        for (tool, call) in [("timer_left", json!({ "name": "tea" })), ("remove_widget", json!({ "id": "timer_tea" })), ("timer_left", json!({ "name": "stopwatch" })), ("create_or_update_widget", json!({ "id": "stopwatch", "pause": true })), ("remove_widget", json!({ "id": "note_1" })), ("create_or_update_widget", json!({ "type": "MarkdownNoteCard", "markdown": "milk" }))] {
            assert_eq!(r(tool, call.clone()), None, "{call}");
        }
        runs_there("his phone", &json!([]));
        assert_eq!(build_action(&json!({ "kind": "timer", "args": { "cmd": "add", "name": "pizza", "seconds": 300.0 } })).unwrap(), ("timer".into(), json!({ "cmd": "add", "name": "pizza", "seconds": 300.0 })));
        assert_eq!(r("create_or_update_widget", json!({ "type": "CountdownOrStopwatch", "mode": "countdown", "duration_secs": 300, "title": "Tea" })), Some(json!({ "kind": "timer", "args": { "seconds": 300.0, "label": "Tea", "device": null } })));
        assert_eq!(r("create_or_update_widget", json!({ "type": "CountdownOrStopwatch", "mode": "stopwatch" })), None);
        assert_eq!(r("reminders", json!({ "action": "set", "text": "milk" })), Some(json!({ "kind": "reminder", "args": { "text": "milk", "due": null } })));
        assert_eq!(r("reminders", json!({ "action": "list" })), None);
        assert_eq!(r("open_application", json!({ "app_name": "spotify" })), Some(json!({ "kind": "open_app", "args": { "app": "spotify" } })));
        assert_eq!(r("open_application", json!({ "app_name": "/home/max/file.txt" })), None);
        assert_eq!(r("control_music", json!({ "action": "play", "song_name": "Back in Black", "artist_name": "AC/DC" })), Some(json!({ "kind": "music", "args": { "cmd": "play", "query": "Back in Black AC/DC", "song": "Back in Black", "artist": "AC/DC" } })));
        assert_eq!(r("control_music", json!({ "action": "shuffle", "playlist_name": "Gym" })), Some(json!({ "kind": "music", "args": { "cmd": "play", "query": "Gym", "playlist": "Gym", "shuffled": true } })));
        assert_eq!(r("control_music", json!({ "action": "set_shuffle", "state": "again" })), Some(json!({ "kind": "music", "args": { "cmd": "reshuffle", "query": null } })));
        assert_eq!(r("control_music", json!({ "action": "set_shuffle", "state": "on" })), Some(json!({ "kind": "music", "args": { "cmd": "shuffle", "query": null } })));
        assert_eq!(r("control_music", json!({ "action": "pick_music", "style": "calm" })), Some(json!({ "kind": "music", "args": { "cmd": "play", "query": "calm music", "style": "calm" } })));
        assert_eq!(r("control_music", json!({ "action": "set_shuffle", "state": "off" })), Some(json!({ "kind": "music", "args": { "cmd": "in_order", "query": null } })));
        assert_eq!(r("control_music", json!({ "action": "pick_music" })), Some(json!({ "kind": "music", "args": { "cmd": "play", "query": null, "pick": true } })));
        assert_eq!(r("control_music", json!({ "action": "like" })), Some(json!({ "kind": "music", "args": { "cmd": "like", "query": null } })));
        assert_eq!(r("control_music", json!({ "action": "stop_all" })), Some(json!({ "kind": "music", "args": { "cmd": "pause", "query": null } })));
        assert_eq!(r("media_and_volume_control", json!({ "action": "next_track" })), Some(json!({ "kind": "music", "args": { "cmd": "next" } })));
        assert_eq!(r("media_and_volume_control", json!({ "action": "set_volume" })), None);
        assert_eq!(r("media_and_volume_control", json!({ "action": "set_volume", "level": 30 })), Some(json!({ "kind": "volume", "args": { "level": 30.0 } })));
        assert_eq!(r("media_and_volume_control", json!({ "action": "volume_down" })), Some(json!({ "kind": "volume", "args": { "by": -10.0 } })));
        assert_eq!(build_action(&json!({ "kind": "volume", "args": { "by": -10.0 } })).unwrap(), ("volume".into(), json!({ "by": -10.0 })));
        // ("Louder", "volume 40", "mute": the mixer's calls, which a phone answers with its one loudness.)
        for (call, args) in [(json!({ "action": "change_master", "delta": 10 }), json!({ "by": 10.0 })), (json!({ "action": "set_master", "level": 40 }), json!({ "level": 40.0 })), (json!({ "action": "set_master", "level": "-15" }), json!({ "by": -15.0 })), (json!({ "action": "mute_master" }), json!({ "level": 0.0 })), (json!({ "action": "unmute_master" }), json!({ "back": true })), (json!({ "action": "change_app", "app": "spotify", "delta": -10 }), json!({ "by": -10.0 })), (json!({ "action": "change_app", "app": "music", "delta": -10 }), json!({ "by": -10.0 }))] {
            assert_eq!(r("control_audio_mixer", call.clone()), Some(json!({ "kind": "volume", "args": args })), "{call}");
        }
        for other in [json!({ "action": "set_app", "app": "discord", "level": 30 }), json!({ "action": "list" }), json!({ "action": "set_apps", "apps": [{ "app": "sonora", "level": 30 }] })] {
            assert_eq!(r("control_audio_mixer", other.clone()), None, "{other}");
        }
        // Said where the phone itself plays: its music, and nothing else of the PC's.
        let pause = ("media_and_volume_control", json!({ "action": "play_pause" }));
        let none_here = |_: &str| false;
        assert_eq!(in_place(pause.0, &pause.1, none_here), None);
        let there = There::music();
        assert_eq!(in_place(pause.0, &pause.1, none_here), Some(json!({ "kind": "music", "args": { "cmd": "toggle" } })));
        assert_eq!(in_place("open_application", &json!({ "app_name": "spotify" }), none_here), None);
        drop(there);
        assert_eq!(in_place(pause.0, &pause.1, none_here), None);
        // Said into the app, a timer runs there, and nothing else of the turn goes there. Asked about at the PC, it is that one where no other runs.
        let (pizza, left) = (json!({ "id": "timer_pizza", "type": "CountdownOrStopwatch", "mode": "countdown", "duration_secs": 720.0, "title": "pizza timer" }), json!({}));
        assert_eq!(in_place("create_or_update_widget", &pizza, none_here), None);
        let there = There::clock("iPad");
        assert_eq!(in_place("create_or_update_widget", &pizza, none_here), Some(json!({ "kind": "timer", "args": { "seconds": 720.0, "label": "Pizza", "device": "iPad" } })));
        assert!(said_there() && in_place(pause.0, &pause.1, none_here).is_none() && in_place("timer_left", &left, none_here).is_none());
        drop(there);
        runs_there("his phone", &json!([{ "name": "Tea", "long": 180, "left": 60_000 }]));
        assert_eq!(in_place("timer_left", &left, none_here).map(|call| call["args"]["cmd"].clone()), Some(json!("left")));
        assert!(!said_there() && in_place("timer_left", &left, |_| true).is_none() && in_place("create_or_update_widget", &pizza, none_here).is_none());
        // (The PC's own pizza timer, asked about in the app while only tea is on the phone.)
        let there = There::clock("phone");
        assert!(in_place("remove_widget", &json!({ "id": "timer_pizza" }), |_| true).is_none() && in_place("remove_widget", &json!({ "id": "timer" }), |_| true).is_some());
        drop(there);
        runs_there("his phone", &json!([]));
        assert_eq!(r("web_search", json!({})), None);
        // What the redirect makes is accepted by the tool's own check.
        let call = r("control_music", json!({ "action": "shuffle", "playlist_name": "Gym" })).unwrap();
        assert_eq!(build_action(&call).unwrap(), ("music".into(), json!({ "cmd": "play", "query": "Gym", "shuffled": true })));
        let call = r("control_music", json!({ "action": "next_track" })).unwrap();
        assert_eq!(build_action(&call).unwrap(), ("music".into(), json!({ "cmd": "next" })));
    }

    #[test]
    fn the_fast_path_reaches_the_phone_without_the_model() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        for (said, kind) in [("Jay, call Max on my phone", "call"), ("JAI, turn on my phone's flashlight", "torch"), ("Set a timer for five minutes on my phone", "timer")] {
            let routed = crate::phrasings::route(&crate::wake::canon(said));
            assert!(routed.as_ref().is_some_and(|(n, a)| n == DO && a["kind"] == kind), "{said}: {routed:?}");
        }
        assert!(crate::phrasings::route("how much battery does my phone have").is_some_and(|(n, _)| n == STATUS));
        // Without the phone named, "call Max" is not this tool's.
        assert!(!crate::phrasings::route("call Max").is_some_and(|(n, _)| n == DO));
    }

    #[test]
    fn an_app_turn_lasts_as_long_as_its_guard() {
        assert!(!app_turn());
        // (In a turn of the app the reading of a timer comes by `command` again: "cancel the timer" went round and round. Asked once before,
        // so that the turn is over at once: other tests read orders meanwhile.)
        assert_eq!(command("cancel the timer", true), None);
        let turn = There::app();
        assert!(app_turn() && command("cancel the timer", true).is_none());
        drop(turn);
        assert!(!app_turn());
    }

    #[test]
    fn the_tools_are_described_and_known() {
        for d in definitions() {
            let name = d["function"]["name"].as_str().unwrap();
            assert!(is_tool(name));
            assert!(d["function"]["description"].as_str().unwrap().len() > 40);
        }
    }

    #[test]
    fn lengths_and_clocks_in_words_and_figures() {
        assert_eq!((clock("19 Uhr").as_deref(), clock("12 am").as_deref(), clock("7.05").as_deref(), clock("24:00")), (Some("19:00"), Some("00:00"), Some("07:05"), None));
    }
}
