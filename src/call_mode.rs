//! Call mode: while another program records from the microphone in a call (Discord, Zoom,
//! Teams, a browser's meeting), he says nothing unprompted (`speech_gate`, the setting) and
//! keeps his load off the machine the call needs (`in_call`: the Workshop pauses, the HUD paces
//! itself down, Whisper decodes at normal priority). He never changes another program's volume
//! for it (Sir, 2026-12-10: he lowered Sonora on his own). Linux: PipeWire's source outputs
//! through `pactl`; Windows: the capture sessions of the audio-session API
//! (`audio_mixer::recorders`).
//!
//! "Mute me in Discord", "deafen me" (tool `call_mute`) press Discord's own two buttons
//! (`discord_rpc`, 2026-12-24). In any other call, and in Discord until it knows J.A.I., Sir's
//! microphone is silenced for that program alone; that ends with the call and is not carried into
//! the next one. J.A.I. hears him either way.

use crate::audio_mixer::{self as mixer, AppSession};
use crate::crash_guard::lock;
use crate::discord_rpc;
use crate::pattern::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tracing::{info, warn};

static IN_CALL: AtomicBool = AtomicBool::new(false);
static QUIET: AtomicBool = AtomicBool::new(true);

/// Whether Sir is in a call and wants him quiet for it (the `call_mode` setting).
pub fn active() -> bool {
    in_call() && QUIET.load(Ordering::Relaxed)
}

/// Whether Sir is in a call now, whatever the setting says.
pub fn in_call() -> bool {
    IN_CALL.load(Ordering::Acquire)
}

/// Programs that hold calls; the browsers carry meetings (Meet, Teams on the web).
const CALL_APPS: &[&str] = &["discord", "zoom", "teams", "skype", "slack", "webex", "signal", "element", "jitsi", "telegram", "whatsapp", "firefox", "chrome", "chromium", "brave", "msedge", "vivaldi", "opera", "zen"];

/// The program of a call among those recording, if any (J.A.I. himself never counts).
pub fn call_app(recording: &[String]) -> Option<String> {
    recording.iter().find(|name| {
        let n = name.to_lowercase();
        !n.starts_with("jai") && CALL_APPS.iter().any(|a| n.contains(a))
    }).cloned()
}

/// A call starts after two looks in a row that find one and ends after two that do not (a
/// browser's microphone blip is no call).
#[derive(Default)]
pub struct Debounce {
    streak: u8,
    on: bool,
}

impl Debounce {
    /// The change this look makes: Some(true) a call began, Some(false) it ended.
    pub fn step(&mut self, seen: bool) -> Option<bool> {
        if seen == self.on {
            self.streak = 0;
            return None;
        }
        self.streak += 1;
        if self.streak < 2 {
            return None;
        }
        self.streak = 0;
        self.on = seen;
        Some(seen)
    }
}

/// Looks every 5 s for a call.
pub fn start(config: crate::config::ConfigStore, stop: tokio_util::sync::CancellationToken) {
    if cfg!(test) || crate::platform::in_test_session() {
        return;
    }
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(5));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut debounce = Debounce::default();
        let mut gone = std::collections::HashMap::new();
        loop {
            tokio::select! {
                _ = stop.cancelled() => break,
                _ = tick.tick() => {}
            }
            QUIET.store(config.read(|c| c.call_mode), Ordering::Relaxed);
            let before = muted();
            // (A sound server that does not answer says nothing about the call: it stays as it was.)
            let Some(recorders) = mixer::recorders().await else { continue };
            let call = call_app(&recorders.iter().map(|s| s.name.clone()).collect::<Vec<_>>());
            match debounce.step(call.is_some()) {
                Some(true) => {
                    info!("[CALL] {} is in a call: his load steps back", call.as_deref().unwrap_or("?"));
                    IN_CALL.store(true, Ordering::Release);
                }
                Some(false) => {
                    info!("[CALL] the call is over");
                    IN_CALL.store(false, Ordering::Release);
                }
                None => {}
            }
            if !before.is_empty() {
                // (Muted or unmuted by him while this looked: what it saw is no longer so.)
                let still = muted();
                for one in before.into_iter().filter(|one| still.contains(one)) {
                    let gone = gone.entry(one.app.clone()).or_insert(0);
                    watch_mute(one, &recorders, gone).await;
                }
            }
        }
        IN_CALL.store(false, Ordering::Release);
    });
}

// ------------------------------------------------------------------- Sir muted in the call ----

pub const TOOL: &str = "call_mute";

/// A program Sir is muted in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Muted {
    app: String,
    /// What the sound server knows the recording by (`mixer::forget_mute`).
    known: Option<String>,
    /// The call is over and the mute could not be taken back without it: the next one begins
    /// unmuted.
    over: bool,
}

/// The programs Sir is muted in, from the kit's store: a mute outlives a restart of J.A.I.
fn muted() -> Vec<Muted> {
    crate::kit::get(TOOL, "apps").and_then(|kept| serde_json::from_value(kept).ok()).unwrap_or_default()
}

/// Keeps how it stands with `app` (None: Sir is heard there again).
fn keep(app: &str, now: Option<Muted>) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = lock(&ONE_AT_A_TIME);
    let all: Vec<Muted> = muted().into_iter().filter(|m| m.app != app).chain(now).collect();
    if all.is_empty() {
        crate::kit::remove(TOOL, "apps");
    } else if let Err(e) = crate::kit::put(TOOL, "apps", &json!(all)) {
        warn!("[CALL] Where Sir is muted could not be kept: {e}");
    }
}

#[derive(Debug, PartialEq)]
enum Next {
    Stay,
    /// Unmuted in the sound settings: nothing of his is left to take back.
    Forget,
    /// The call is over: the mute goes with it.
    End,
    /// The next call has begun muted.
    Unmute,
}

/// `recording`: whether what the program records is muted (None: it records nothing, for `gone`
/// looks in a row).
fn next(muted: &Muted, recording: Option<bool>, gone: u8) -> Next {
    match recording {
        Some(false) => Next::Forget,
        Some(true) if muted.over => Next::Unmute,
        None if gone >= 2 && !muted.over => Next::End,
        _ => Next::Stay,
    }
}

async fn watch_mute(muted: Muted, recorders: &[AppSession], gone: &mut u8) {
    let recording = recorders.iter().filter(|s| s.name.eq_ignore_ascii_case(&muted.app)).map(|s| s.muted).reduce(|all, one| all && one);
    *gone = if recording.is_none() { gone.saturating_add(1) } else { 0 };
    match next(&muted, recording, *gone) {
        Next::Stay => {}
        Next::Forget => keep(&muted.app, None),
        Next::Unmute => match mixer::mute_recording(&muted.app, false).await {
            Ok(_) => {
                info!("[CALL] {} records again: Sir's mute from the last call is taken back", muted.app);
                keep(&muted.app, None);
            }
            Err(e) => warn!("[CALL] {} is still muted: {e}", muted.app),
        },
        Next::End => {
            let taken = match muted.known.clone() {
                Some(known) => mixer::forget_mute(known).await,
                None => Err("the recording has no name".into()),
            };
            info!("[CALL] The call in {} is over: Sir's mute goes with it{}", muted.app, taken.as_ref().err().map_or(String::new(), |e| format!(", when it records again ({e})")));
            keep(&muted.app, taken.is_err().then(|| Muted { over: true, ..muted.clone() }));
        }
    }
}

/// "Deafen me (in Discord)", "undeafen me", "mach mich in Discord taub": Discord's own button.
fn deafens(s: &str) -> Option<Value> {
    static ASK: LazyLock<Regex> = LazyLock::new(|| {
        const CALL: &str = r"(?:discord|(?:the |my |this |our )?(?:discord )?(?:voice )?(?:call|chat))";
        const ANRUF: &str = r"(?:discord|(?:dem |im )?(?:anruf|gespräch|sprachchat))";
        let forms = [
            format!(r"(?:mute (?:me )?and |fully )?(?P<deaf>deafen)(?: and mute)?(?: me| myself)?(?: (?:in |on |for )?{CALL})?"),
            // (Whisper hears "defend me" and "deaf me": only where the place says what he means.)
            format!(r"(?P<misheard>defend|deaf|deafened|defen) me (?:in|on) {CALL}"),
            format!(r"(?:unmute and )?un[- ]?deafen(?: me| myself)?(?: (?:in |on |for )?{CALL})?"),
            format!(r"(?P<deafe>deafen?) mich(?: (?:in|im|auf) {ANRUF})?"),
            format!(r"(?:un|ent)[- ]?deafen? mich(?: (?:in|im|auf) {ANRUF})?"),
            format!(r"(?:schalte?|mache?|stelle?) mich(?: (?:in|im|auf) {ANRUF})? (?:(?P<taub>taub)|nicht mehr taub|wieder hörend)"),
        ];
        Regex::new(&format!("^(?:please |bitte )?(?:{})(?: again)?(?: please| bitte)?$", forms.join("|"))).expect("the deafen orders")
    });
    let c = ASK.captures(s)?;
    let on = ["deaf", "misheard", "deafe", "taub"].iter().any(|n| c.name(n).is_some());
    Some(json!({ "mute": on, "app": "discord", "deaf": on }))
}

/// "Hang up", "who's in my Discord call?", "leg auf": the call Sir is in.
fn asks_call(s: &str) -> Option<Value> {
    static ASK: LazyLock<Regex> = LazyLock::new(|| {
        const CALL: &str = r"(?:(?:the|my|this|our|that|a) )?(?:discord )?(?:voice )?(?:call|channel|chat|vc)(?: (?:in|on) discord)?";
        const ANRUF: &str = r"(?:im|in (?:dem|der|meinem|unserem)|den|das|dem|meinen) (?:discord[- ]?)?(?:anruf|gespräch|call|sprachkanal|sprachchat|channel)";
        let end = [
            format!(r"hang up(?: now| {CALL}| on (?:them|him|her|everyone))?"),
            format!(r"(?:end|leave|quit) {CALL}"),
            format!(r"(?:get|take|drop|disconnect) me (?:out of|from|off) {CALL}|disconnect from {CALL}"),
            format!(r"leg(?:e)? (?:bitte )?auf|auflegen|(?:beende|verlass|verlasse) {ANRUF}"),
        ];
        let who = [
            format!(r"who(?:s| is| are)?(?: all| else| still| currently| right now| is| people)* (?:in|on) {CALL}"),
            format!(r"(?:who|which people) (?:all )?(?:is|are) (?:there )?(?:in|on) {CALL}(?: with me)?|(?:whos|who is|who am i) (?:in|on) {CALL} with(?: me)?|who am i (?:talking|speaking) (?:to|with) (?:in|on) discord"),
            format!(r"how many (?:people|friends|of us)? ?are (?:there )?(?:in|on) {CALL}"),
            format!(r"wer ist(?: alles| noch| gerade| da| denn)* {ANRUF}"),
        ];
        Regex::new(&format!("^(?:please |bitte )?(?:(?P<end>{})|(?:{}))(?: right now| now| please| bitte)?$", end.join("|"), who.join("|"))).expect("the call's orders")
    });
    let end = ASK.captures(s)?.name("end").is_some();
    // (While J.A.I. is in the call himself, by his own account or with his ears, he is told to leave it.)
    let his = crate::discord_bot::in_call() || crate::discord_bridge::mode() != crate::discord_bridge::CallMode::Off && ["leave the call", "verlass den call"].iter().any(|w| s.contains(w));
    (!his).then(|| if end { json!({ "end": true }) } else { json!({ "who": true }) })
}

/// Who else is in the call, in one sentence.
pub(crate) fn who_line(name: &str, who: &[String]) -> String {
    let place = if name.is_empty() { "the call".to_string() } else { name.to_string() };
    match who.len() {
        0 => format!("You're alone in {place}, Sir."),
        n @ 1..=6 => format!("{} {} in {place} with you, Sir.", crate::briefing::join_and(who), if n == 1 { "is" } else { "are" }),
        n => format!("{n} others are in {place}, Sir: {} and {} more.", who[..5].join(", "), n - 5),
    }
}

/// Discord takes such orders only from an application of Sir's own: he may use the Stream Deck's.
/// His question, or "" where there is none.
fn offers_link(tools: &crate::tools::ToolContext, args: &Value) -> &'static str {
    if discord_rpc::deck().is_none() {
        return "";
    }
    let mut yes = args.clone();
    yes["link"] = json!(true);
    tools.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: yes, terminate: None });
    "Shall I press Discord's own button, with your Stream Deck's Discord app?"
}

/// "Mute me in Discord", "unmute me", "schalte mich im Anruf stumm": neither Discord's sound nor
/// J.A.I.'s own ears ("mute my mic" alone is those: `listening_lock`). `s`: any wording of it,
/// punctuation and all.
pub fn command(s: &str) -> Option<Value> {
    static ASK: LazyLock<Regex> = LazyLock::new(|| {
        const ME: &str = r"(?:me|myself|my (?:own )?(?:voice|mic|microphone))";
        const MICH: &str = r"(?:mich|mein mikro|mein mikrofon)";
        const IN: &str = r"(?:in|on|for|from|at) (?:the |my |this |our )?(?P<A>[a-z][a-z0-9 .]{1,24}?)(?: again)?";
        const BEI: &str = r"(?:in|im|bei|auf|für) (?:dem |der |den |das |die |meinem )?(?P<B>[a-zäöü][a-z0-9äöüß .]{1,24}?)";
        let forms = [
            format!("(?P<verb>mute|unmute) {ME}(?: {})?", IN.replace("(?P<A>", "(?P<a>")),
            format!("turn my (?:mic|microphone) (?P<way>off|on|back on) {}", IN.replace("(?P<A>", "(?P<b>")),
            format!("(?:schalte?|mache?|stelle?) {MICH}(?: {})? (?P<wie>stumm|wieder laut|wieder an|laut|an|aus)", BEI.replace("(?P<B>", "(?P<c>")),
            format!("(?P<mute>mute|entmute) {MICH}(?: {})?", BEI.replace("(?P<B>", "(?P<d>")),
        ];
        Regex::new(&format!("^(?:please |bitte )?(?:{})(?: please| bitte)?$", forms.join("|"))).expect("the mute orders")
    });
    // ("… real quick", "… for a sec": no place, and he unmutes himself when he is ready.)
    static QUICK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?: (?:real |really )?quick(?:ly)?| real fast| for a (?:sec|second|moment|bit)| (?:mal )?(?:kurz|eben))+$").expect("the hurry"));
    let s = crate::intents::normalize_phrase(s);
    let s = if s.contains("discord") { QUICK.replace(s.trim_end_matches(['?', '.', '!']), "").into_owned() } else { s };
    static ASKED: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"^(?:am i|is my (?:mic|microphone|mike)|bin ich|ist mein (?:mikro|mikrofon)) (?:(?:still|currently|now|noch|gerade) )*(?:(?:in|on|bei|im) (?P<x>discord|the call|call|anruf) )?(?:(?:still|noch) )?",
            r"(?P<how>muted|deafened|deaf|stumm|stummgeschaltet|taub)(?: (?:in|on|bei|im) (?P<y>discord|the call|my call|anruf))?$"
        ))
        .expect("how he stands in the call")
    });
    if let Some(c) = ASKED.captures(s.trim_end_matches(['?', '.', '!'])) {
        let deaf = matches!(&c["how"], "deafened" | "deaf" | "taub");
        // ("Am I muted?" alone asks after J.A.I.'s own ear, and in a call after that.)
        let place = c.name("x").or(c.name("y")).map(|m| m.as_str()).or(deaf.then_some("discord")).or(in_call().then_some("call"))?;
        let mut args = json!({ "asked": true, "app": if place == "discord" { "discord" } else { "" }, "mute": true });
        if deaf {
            args["deaf"] = true.into();
        }
        return Some(args);
    }
    if let Some(order) = deafens(s.trim_end_matches(['?', '.', '!'])).or_else(|| asks_call(s.trim_end_matches(['?', '.', '!']))) {
        return Some(order);
    }
    let c = ASK.captures(s.trim_end_matches(['?', '.', '!']))?;
    let group = |names: &[&str]| names.iter().find_map(|n| c.name(n)).map(|m| m.as_str());
    let mute = matches!(group(&["verb", "way", "wie", "mute"])?, "mute" | "off" | "stumm" | "aus");
    let at = ["a", "b", "c", "d"].iter().find_map(|n| c.name(n));
    let place = at.map_or("", |m| m.as_str());
    // ("Mute me in the game and open Discord": two orders.)
    if [" and ", " und ", " then "].iter().any(|joint| place.contains(joint)) {
        return None;
    }
    let place = [" voice chat", " voice call", " call", " chat", " anruf"].iter().find_map(|tail| place.strip_suffix(tail)).unwrap_or(place);
    // ("In" says where. "For", "on" and "from" may lead to anything: "mute my mic for a sec", "… on
    // my headset", "… for the night". There only a call's program or the game is a place.)
    let within = at.is_some_and(|m| s[..m.start()].split(' ').rev().find(|w| ["in", "im", "bei", "on", "for", "from", "at", "auf", "für"].contains(w)).is_some_and(|w| ["in", "im", "bei"].contains(&w)));
    const TIMES: &[&str] = &["second", "minute", "hour", "moment", "while", "bit", "sekunde", "stunde", "weile"];
    let app = match place {
        // (While Sir is muted in a call, "unmute my mic" is said of that.)
        "" if (s.contains("mic") || s.contains("mikro")) && (mute || muted().is_empty()) => return None,
        "" | "call" | "voice" | "voice chat" | "voice call" | "chat" | "meet" | "google meet" | "meeting" | "them" | "everyone" | "everybody" | "others" | "friends" | "anruf" | "gespräch" | "alle" | "anderen" | "freunde" | "sprachchat" => "",
        // ("In a minute", "in half an hour": a time, not a place.)
        _ if place.split(' ').any(|w| w.chars().all(|c| c.is_ascii_digit()) || ["sec", "secs", "min", "mins"].contains(&w) || TIMES.iter().any(|t| w.starts_with(t))) => return None,
        named if within || matches!(named, "game" | "spiel") || call_app(&[named.to_string()]).is_some() => named,
        _ => return None,
    };
    Some(json!({ "mute": mute, "app": app }))
}

/// The recordings Sir means: the program he named (or the running game); without one all those
/// he is `muted_in`, else the call's, else the game's.
fn meant<'a>(recorders: &'a [AppSession], app: &str, muted_in: &[String], is_game: impl Fn(u32) -> bool) -> Vec<&'a AppSession> {
    let others: Vec<&AppSession> = recorders.iter().filter(|s| !s.name.to_lowercase().starts_with("jai")).collect();
    let game = || others.iter().find(|s| is_game(s.pid)).copied();
    let muted: Vec<&AppSession> = others.iter().filter(|s| muted_in.iter().any(|app| s.name.eq_ignore_ascii_case(app))).copied().collect();
    match app {
        "" if !muted.is_empty() => muted,
        "" => others.iter().find(|s| call_app(&[s.name.clone()]).is_some()).copied().or_else(game).into_iter().collect(),
        "game" | "spiel" => game().into_iter().collect(),
        named => mixer::named_among(recorders, named).into_iter().collect(),
    }
}

/// Whether Sir is muted (deafened) where this order would mute (deafen) him.
pub async fn stands(vault: &crate::vault::Vault, args: &Value) -> Result<bool, String> {
    let (app, deaf) = (args["app"].as_str().unwrap_or("").to_lowercase(), args["deaf"].is_boolean());
    let recorders = mixer::recorders().await.unwrap_or_default();
    let programs = meant(&recorders, &app, &[], crate::vram_guard::is_game_process);
    if (deaf || discords(&app, &programs.iter().map(|s| s.name.clone()).collect::<Vec<_>>())) && discord_rpc::linked(vault) {
        // (Nothing changed: he is only asked how it stands.)
        if let Ok((muted, deafened)) = discord_rpc::set(vault, &json!({})).await {
            return Ok(if deaf { deafened } else { muted });
        }
    }
    programs.iter().map(|s| s.muted).reduce(|all, one| all && one).ok_or_else(|| "No call is using your microphone, Sir.".into())
}

/// Whether an order for `app` ("": where he is) is Discord's, given the `programs` it would silence.
fn discords(app: &str, programs: &[String]) -> bool {
    let discord = |name: &str| name.to_lowercase().contains("discord");
    discord(app) || app.is_empty() && (programs.is_empty() || programs.iter().any(|p| discord(p)))
}

/// His line once Discord has pressed its button: how it stands then.
fn pressed(change: &Value, (muted, deaf): (bool, bool)) -> Result<String, String> {
    let line = match (change["mute"].as_bool(), change["deaf"].as_bool()) {
        (_, Some(true)) if deaf => "You're deafened in Discord",
        (Some(true), _) if muted => "You're muted in Discord",
        (Some(false), _) if !muted => "They can hear you again",
        (None, Some(false)) if !deaf => "You can hear them again",
        _ => return Err("Discord didn't take it, Sir.".into()),
    };
    let still = if change["mute"].is_null() && !deaf && muted { " You're still muted." } else { "" };
    Ok(crate::kit::say(format!("{line}.{still}"), format!("{line}, Sir.{still}")))
}

pub async fn run(tools: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    /// With a mute he offers Discord's own button once, not each time.
    static OFFERED: AtomicBool = AtomicBool::new(false);
    let (mute, app, deaf) = (args["mute"] != false, args["app"].as_str().unwrap_or("").to_lowercase(), args["deaf"].as_bool());
    if crate::platform::hands_off() {
        return Err("No call is touched in a test session.".into());
    }
    let vault = tools.pim.config().vault();
    // (His yes to "Shall I use your Stream Deck's Discord app?".)
    if args["link"] == true {
        discord_rpc::keep(vault, &discord_rpc::deck().ok_or("Your Stream Deck has no Discord app any more, Sir.")?)?;
    }
    // ("Am I muted in Discord?")
    if args["asked"] == true && args["friend"].is_null() {
        let what = if deaf.is_some() { "deafened" } else { "muted" };
        return Ok(format!("You're {}{what}{}, Sir.", if stands(vault, args).await? { "" } else { "not " }, if app == "discord" { " in Discord" } else { "" }));
    }
    const NO_APP: &str = "Discord lets only an application of your own do that, Sir. Quick Connections has a place for it.";
    if args["end"] == true || args["who"] == true || args["friend"].is_string() {
        if !discord_rpc::linked(vault) {
            let offer = offers_link(tools, args);
            return if offer.is_empty() { Err(NO_APP.into()) } else { Ok(crate::kit::say(offer, offer)) };
        }
        if args["friend"].is_string() {
            return crate::call_friends::run(tools, args).await;
        }
        let line = match discord_rpc::call(vault).await? {
            None => "You're in no Discord call, Sir.".to_string(),
            Some((name, who)) if args["who"] == true => who_line(&name, &who),
            Some(_) => {
                discord_rpc::hang_up(vault).await?;
                "You're out of the call, Sir.".to_string()
            }
        };
        return Ok(crate::kit::say(&line, &line));
    }
    let recorders = mixer::recorders().await;
    let muted_in: Vec<String> = if mute { Vec::new() } else { muted().into_iter().map(|m| m.app).collect() };
    let mut programs: Vec<String> = meant(recorders.as_deref().unwrap_or_default(), &app, &muted_in, crate::vram_guard::is_game_process).into_iter().map(|s| s.name.clone()).collect();
    programs.dedup();
    let mut offer = "";
    // (What Discord's own button did, only it can undo: "unmute me" beside a browser that listens.)
    if deaf.is_some() || discords(&app, &programs) || !mute && app.is_empty() && discord_rpc::holds() {
        let change = match deaf {
            Some(on) => json!({ "deaf": on }),
            None if mute => json!({ "mute": true }),
            None => json!({ "mute": false, "deaf": false }),
        };
        if discord_rpc::linked(vault) {
            match discord_rpc::set(vault, &change).await {
                Ok(now) => {
                    // (Discord's button counts from here on, not a mute of his from before.)
                    for old in muted().into_iter().filter(|m| discords(&m.app, &[])) {
                        if mixer::mute_recording(&old.app, false).await.is_ok() {
                            keep(&old.app, None);
                        }
                    }
                    let line = pressed(&change, now)?;
                    // ("Unmute me" is said of every call he is muted in, not of Discord's alone.)
                    programs.retain(|p| !discords(p, &[]) && muted_in.iter().any(|m| m.eq_ignore_ascii_case(p)));
                    if !app.is_empty() || programs.is_empty() {
                        return Ok(line);
                    }
                }
                Err(e) if deaf.is_some() => return Err(e),
                Err(e) => warn!("[CALL] Discord's own mute: {e}"),
            }
        } else if deaf.is_some() || mute && !OFFERED.swap(true, Ordering::Relaxed) {
            offer = offers_link(tools, args);
        }
        if deaf.is_some() {
            return if offer.is_empty() { Err(NO_APP.into()) } else { Ok(crate::kit::say(offer, offer)) };
        }
    }
    if recorders.is_none() {
        return Err("I can't see which programs use your microphone, Sir.".into());
    }
    if programs.is_empty() {
        return Err(if app.is_empty() { "No call is using your microphone, Sir.".into() } else if crate::winctl::the_game(&app) { "I see no game that uses your microphone, Sir.".into() } else { format!("{} isn't using your microphone, Sir.", mixer::called(&app)) });
    }
    for program in &programs {
        let known = mixer::mute_recording(program, mute).await?;
        keep(program, mute.then(|| Muted { app: program.clone(), known, over: false }));
        info!("[CALL] Sir is {} in {program}", if mute { "muted" } else { "heard again" });
    }
    let name = if app.is_empty() || app == "game" || app == "spiel" { programs.iter().map(|p| mixer::called(p)).collect::<Vec<_>>().join(" and ") } else { mixer::called(&app) };
    let offer = if offer.is_empty() { String::new() } else { format!(" {offer}") };
    Ok(if mute { crate::kit::say(format!("You're muted in {name} until you want to be heard again, or the call ends.{offer}"), format!("You're muted in {name}, Sir.{offer}")) } else { crate::kit::say(format!("They hear you in {name} again."), "They can hear you again, Sir.") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sir_is_muted_in_the_call_and_never_in_the_next_one() {
        let _one = crate::kit::test_lock();
        crate::kit::clear(TOOL);
        let ask = |said: &str| command(said).map(|a| (a["mute"].as_bool().unwrap(), a["app"].as_str().unwrap().to_string()));
        for (said, mute, app) in [
            ("Mute me in Discord.", true, "discord"),
            ("mute me on discord please", true, "discord"),
            ("Mute my mic in the Discord call", true, "discord"),
            ("mute me for them", true, ""),
            ("mute me for my friends", true, ""),
            ("Mute me in the game", true, "game"),
            ("mute me", true, ""),
            ("Unmute me!", false, ""),
            ("Mute my mic in Fortnite", true, "fortnite"),
            ("unmute me in Fortnite", false, "fortnite"),
            ("Unmute my microphone in Discord", false, "discord"),
            ("turn my mic off in discord", true, "discord"),
            ("Schalte mich in Discord stumm", true, "discord"),
            ("Mach mich im Anruf stumm", true, ""),
            ("Mach mich in Discord wieder laut", false, "discord"),
            ("entmute mich in discord", false, "discord"),
        ] {
            assert_eq!(ask(said), Some((mute, app.to_string())), "{said}");
            // (Not Discord's sound, nor his own ears.)
            let said = crate::wake::canon(&format!("JAI, {said}"));
            assert!(matches!(crate::app::Jai::admit(&said), crate::app::Admission::Turn), "{said}");
            let (tool, args) = crate::phrasings::route(&said).unwrap_or_default();
            assert_eq!(tool, TOOL, "{said}: {args}");
        }
        for said in ["mute Discord", "mute my mic", "unmute my mic", "Mikro aus", "mute my mic for a sec", "mute my mic on my headset", "turn my mic off for the night", "mach mein Mikro für fünf Minuten aus", "mute me in a bit", "mute me for a minute", "mute my mic for 5 minutes", "mute my mic for the next five minutes", "mute everyone in discord", "did you mute me in discord", "remind me in discord", "mach das licht an"] {
            assert_eq!(ask(said), None, "{said}");
        }
        for said in ["mute me on discord real quick", "can you mute me in discord for a second", "mute my mic on discord for a sec"] {
            assert_eq!(ask(said), Some((true, "discord".to_string())), "{said}");
        }
        for (said, on) in [
            ("Deafen me in Discord.", true),
            ("deafen myself", true),
            ("Deafen me", true),
            ("Mute and deafen me in the Discord call", true),
            ("Defend me in Discord", true),
            ("Undeafen me!", false),
            ("un-deafen me in discord please", false),
            ("Mach mich in Discord taub", true),
            ("Mach mich in Discord nicht mehr taub", false),
            ("deafe mich", true),
            ("undeafe mich in Discord", false),
        ] {
            assert_eq!(command(said), Some(json!({"mute": on, "app": "discord", "deaf": on})), "{said}");
            let said = crate::wake::canon(&format!("JAI, {said}"));
            assert!(matches!(crate::app::Jai::admit(&said), crate::app::Admission::Turn), "{said}");
            assert_eq!(crate::phrasings::route(&said).map(|(tool, args)| (tool, args["deaf"] == on)), Some((TOOL.to_string(), true)), "{said}");
        }
        for (said, order) in [
            ("Hang up", "end"),
            ("hang up the call please", "end"),
            ("End the call", "end"),
            ("Get me out of this call", "end"),
            ("Disconnect me from the voice channel", "end"),
            ("Leg auf", "end"),
            ("Beende den Anruf", "end"),
            ("Who's in my Discord call?", "who"),
            ("who else is in the call", "who"),
            ("Who am I in a call with?", "who"),
            ("Who is still in the voice channel", "who"),
            ("Wer ist alles im Call?", "who"),
        ] {
            assert_eq!(command(said), Some(json!({ order: true })), "{said}");
            assert_eq!(crate::phrasings::route(said).map(|(tool, args)| (tool, args[order] == true)), Some((TOOL.to_string(), true)), "{said}");
        }
        for said in ["who called me", "call max", "hang up my coat", "who is in the room", "end the song", "leave the room", "who's on the chat show"] {
            assert_eq!(command(said), None, "{said}");
        }
        assert_eq!(who_line("General", &["Max".into(), "Erika".into()]), "Max and Erika are in General with you, Sir.");
        assert_eq!(who_line("", &[]), "You're alone in the call, Sir.");
        for said in ["defend me", "deafen the music", "is he deaf in discord", "why did you deafen me", "deaf me"] {
            assert_eq!(ask(said), None, "{said}");
        }
        assert!(matches!(crate::app::Jai::admit("mute my mic"), crate::app::Admission::Privacy(_)), "his own ear");
        assert_eq!(crate::phrasings::route("mute discord").map(|(tool, _)| tool).as_deref(), Some("control_audio_mixer"));
        let both = crate::compound_planner::plan("mute me in discord and pause the music", &crate::intent_engine::ReflexContext::default()).expect("two orders");
        assert_eq!(both.calls.iter().map(|c| c.tool).collect::<Vec<_>>(), [TOOL, "control_music"]);

        let session = |name: &str, pid, label: &str, muted| AppSession { name: name.into(), pid, level: 1.0, muted, labels: vec![label.into()] };
        let recorders = [session("jai", 1, "PipeWire ALSA [jai]", false), session("wine64-preloader", 2, "FortniteClient-Win64-Shipping.exe", false), session("Discord", 3, "WEBRTC VoiceEngine", true)];
        let pick = |app: &str, muted_in: &[&str]| meant(&recorders, app, &names(muted_in), |pid| pid == 2).iter().map(|s| s.pid).collect::<Vec<_>>();
        assert_eq!((pick("", &[]), pick("discord", &[]), pick("game", &[]), pick("fortnite", &[]), pick("zoom", &[])), (vec![3], vec![3], vec![2], vec![2], vec![]));
        assert_eq!(pick("", &["wine64-preloader"]), [2], "\"unmute me\" is about where he muted him");
        assert_eq!(pick("", &["discord", "wine64-preloader"]), [2, 3], "and about all of it");
        assert_eq!(meant(&recorders[..2], "", &[], |pid| pid == 2).len(), 1, "the voice chat of a game is a call too");

        // Discord's own buttons: where he names it, where it is the call, and where nothing else is.
        assert!(discords("discord", &[]) && discords("", &names(&["Discord"])) && discords("", &[]));
        assert!(!discords("game", &names(&["Discord"])) && !discords("", &names(&["wine64-preloader"])) && !discords("zoom", &[]));
        let line = |change: Value, now| pressed(&change, now).map(|said| said.lines().next().unwrap_or("").to_string());
        assert_eq!(line(json!({"mute": true}), (true, false)).as_deref(), Ok("You're muted in Discord."));
        assert_eq!(line(json!({"deaf": true}), (true, true)).as_deref(), Ok("You're deafened in Discord."));
        assert_eq!(line(json!({"deaf": false}), (true, false)).as_deref(), Ok("You can hear them again. You're still muted."));
        assert_eq!(line(json!({"mute": false, "deaf": false}), (false, false)).as_deref(), Ok("They can hear you again."));
        assert!(line(json!({"mute": true}), (false, false)).is_err(), "he never says it is so where it is not");

        // (Muted in two programs, each is taken back by itself; meanwhile "unmute my mic" is said of them.)
        let mute = |app: &str| Muted { app: app.into(), known: None, over: false };
        keep("Discord", Some(mute("Discord")));
        keep("zoom", Some(mute("zoom")));
        assert_eq!(muted(), [mute("Discord"), mute("zoom")]);
        assert_eq!((ask("unmute my mic"), ask("mute my mic")), (Some((false, String::new())), None));
        keep("Discord", None);
        assert_eq!(muted(), [mute("zoom")]);
        keep("zoom", None);
        assert!(muted().is_empty());

        let now = Muted { app: "Discord".into(), known: Some("application.name=WEBRTC VoiceEngine".into()), over: false };
        assert_eq!(next(&now, Some(true), 0), Next::Stay);
        assert_eq!(next(&now, Some(false), 0), Next::Forget, "unmuted elsewhere");
        assert_eq!(next(&now, None, 1), Next::Stay, "a new recording within one call stays muted");
        assert_eq!(next(&now, None, 2), Next::End);
        let later = Muted { over: true, ..now };
        assert_eq!(next(&later, None, 9), Next::Stay);
        assert_eq!(next(&later, Some(true), 0), Next::Unmute, "the next call begins unmuted");
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_call_is_a_call_program_recording_and_never_jai_himself() {
        assert_eq!(call_app(&names(&["Discord"])).as_deref(), Some("Discord"));
        assert_eq!(call_app(&names(&["ms-teams", "obs"])).as_deref(), Some("ms-teams"));
        assert_eq!(call_app(&names(&["zoom.exe"])).as_deref(), Some("zoom.exe"));
        assert_eq!(call_app(&names(&["firefox"])).as_deref(), Some("firefox"));
        assert_eq!(call_app(&names(&["jai", "obs", "audacity"])), None);
        assert_eq!(call_app(&[]), None);
    }

    #[test]
    fn two_looks_start_a_call_and_two_end_it_so_a_blip_is_none() {
        let mut d = Debounce::default();
        assert_eq!(d.step(true), None);
        assert_eq!(d.step(false), None, "a blip");
        assert_eq!(d.step(true), None);
        assert_eq!(d.step(true), Some(true));
        assert_eq!(d.step(true), None);
        assert_eq!(d.step(false), None);
        assert_eq!(d.step(true), None, "still the same call");
        assert_eq!(d.step(false), None);
        assert_eq!(d.step(false), Some(false));
    }
}
