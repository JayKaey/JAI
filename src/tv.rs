//! J.A.I. on Sir's Samsung TV, over the home network (Tizen: 2016 and later). The PC stays where it is. In the TV's own
//! browser stands a page of his (`assets/tv.html`, served by `satellite` in the clear, with a key for this one evening
//! that can only listen), and his voice goes there clause by clause as it is made (`tts::set_voice_tap`). He works the
//! TV as its remote does: on, off, its volume, its apps. The first time the TV itself asks Sir whether J.A.I. may.
//! (Sir, 2026-12-30: "i want JAi to be able to connect to my TV and talk from there".)

use crate::intents::normalize_phrase;
use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::tools::ToolContext;
use crate::vault::Vault;
use crate::ws_client::{Message, Reader, Writer};
use base64::Engine;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;
use tracing::{info, warn};

pub const TOOL: &str = "tv";
/// Whose words they are that he says there for Sir.
pub(crate) const FROM_UPSTAIRS: &str = "A message from upstairs";
pub(crate) const VON_OBEN: &str = "Eine Nachricht von oben";
pub const PAGE: &str = include_str!("../assets/tv.html");
/// What the TV gave him for its "Allow" lies in the vault.
const VAULT_SERVICE: &str = "tv";
const TOKEN: &str = "token";
/// Where a Samsung TV answers: about itself, to its remote (the older ones in the clear), and for its volume (DLNA).
pub(crate) const ABOUT: u16 = 8001;
const REMOTE: u16 = 8002;
const RENDERER: u16 = 9197;

pub(crate) static HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| reqwest::Client::builder().no_proxy().build().unwrap_or_default());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ------------------------------------------------------------------------- the TV ----

/// His TV as it names itself (kept in the kit's store: "tv", "mine").
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Tv {
    pub name: String,
    pub ip: String,
    pub mac: String,
    pub model: String,
    /// It asks before anybody may work it, and wants what it gave for the yes from then on (2018 and later).
    pub asks: bool,
    /// The network card it answered with. (One on a cable names its wireless card, `mac`, and sleeps with the other.)
    #[serde(default)]
    pub card: String,
}

impl Tv {
    /// Its address at `port`. (A pretended TV has one port for everything.)
    pub(crate) fn at(&self, port: u16) -> String {
        if self.ip.contains(':') { self.ip.clone() } else { format!("{}:{port}", self.ip) }
    }
}

/// What a TV says of itself, and whether its screen is on. None: no TV of Samsung's.
fn read(ip: &str, v: &Value) -> Option<(Tv, bool)> {
    let of = |key: &str| v["device"][key].as_str().unwrap_or("").trim().to_string();
    if ![v["type"].as_str(), v["device"]["type"].as_str()].into_iter().flatten().any(|kind| kind.contains("Samsung")) {
        return None;
    }
    let name = of("name").trim_start_matches("[TV]").trim().to_string();
    let tv = Tv { name: if name.is_empty() { "Samsung TV".into() } else { name }, ip: ip.into(), mac: of("wifiMac"), model: of("modelName"), asks: of("TokenAuthSupport") == "true", card: String::new() };
    Some((tv, !matches!(of("PowerState").as_str(), "standby" | "off")))
}

/// The TV at `ip`, if one answers there.
async fn ask(ip: &str) -> Option<(Tv, bool)> {
    let at = Tv { ip: ip.into(), ..Tv::default() }.at(ABOUT);
    let v = HTTP.get(format!("http://{at}/api/v2/")).timeout(Duration::from_secs(2)).send().await.ok()?.json::<Value>().await.ok()?;
    read(ip, &v)
}

/// Looks for the TV at every address of the home network. (A search by multicast stays without an answer behind a
/// firewall: each comes from somebody who was not asked.)
async fn sweep(wanted: &str) -> Option<(Tv, bool)> {
    // (A test or a scripted session has a pretended one, or none.)
    if let Ok(pretended) = std::env::var("JAI_TV") {
        return ask(&pretended).await;
    }
    if crate::platform::hands_off() {
        return None;
    }
    let IpAddr::V4(me) = crate::satellite::lan_ip() else { return None };
    let [a, b, c, own] = me.octets();
    let answers = futures_util::stream::iter((1..=254u8).filter(move |n| *n != own))
        .map(move |n| async move {
            let ip = format!("{a}.{b}.{c}.{n}");
            tokio::time::timeout(Duration::from_millis(900), tokio::net::TcpStream::connect((ip.as_str(), ABOUT))).await.ok()?.ok()?;
            ask(&ip).await
        })
        .buffer_unordered(64)
        // (A second Samsung TV at home is another one, whatever address it has today.)
        .filter_map(|found| async move { found.filter(|(tv, _)| wanted.is_empty() || tv.mac == wanted) });
    Box::pin(answers).next().await
}

pub fn known() -> Option<Tv> {
    serde_json::from_value(crate::kit::get("tv", "mine")?).ok()
}

/// His TV where it answers now: where it was last, else wherever it is. (A router gives its addresses anew.)
async fn reach() -> Option<(Tv, bool)> {
    let mine = known();
    let mac = mine.as_ref().map_or("", |tv| tv.mac.as_str());
    let last = match &mine {
        Some(tv) => ask(&tv.ip).await.filter(|(found, _)| mac.is_empty() || found.mac == mac),
        None => None,
    };
    let (mut tv, on) = match last {
        Some(found) => found,
        None => sweep(mac).await?,
    };
    tv.card = tv.ip.parse().ok().and_then(crate::network_radar::card_at).or(mine.as_ref().map(|tv| tv.card.clone())).unwrap_or_default();
    if mine.as_ref() != Some(&tv) {
        info!("[TV] {} ({}) found", tv.name, tv.model);
        let _ = crate::kit::put("tv", "mine", &json!(tv));
    }
    Some((tv, on))
}

/// The packet a sleeping network card wakes at: six times 255, then sixteen times its own address.
fn waking_packet(mac: &str) -> Option<Vec<u8>> {
    let mac: Vec<u8> = mac.split(':').map(|part| u8::from_str_radix(part, 16).ok()).collect::<Option<_>>()?;
    (mac.len() == 6).then(|| [0xFF; 6].into_iter().chain(mac.iter().copied().cycle().take(96)).collect())
}

/// Wakes a sleeping TV over the network (its setting "Power on with mobile").
async fn wake(tv: &Tv) {
    let IpAddr::V4(me) = crate::satellite::lan_ip() else { return };
    if crate::platform::hands_off() {
        return;
    }
    let Ok(socket) = tokio::net::UdpSocket::bind("0.0.0.0:0").await else { return };
    let _ = socket.set_broadcast(true);
    let [a, b, c, _] = me.octets();
    for packet in [&tv.mac, &tv.card].into_iter().filter_map(|card| waking_packet(card)) {
        for to in ["255.255.255.255:9".to_string(), format!("{a}.{b}.{c}.255:9")] {
            let _ = socket.send_to(&packet, to).await;
        }
    }
}

const NOT_THERE: &str = "I can't find a Samsung TV in your network, Sir. A TV that is switched off doesn't answer.";

/// His TV, switched on: woken and waited for if it sleeps.
pub(crate) async fn awake(vault: &Vault) -> Result<Tv, String> {
    let _one = POWER.lock().await;
    let tv = match known() {
        // (One that sleeps deeply answers nothing: it is woken at once, and looked for elsewhere only if that fails.)
        Some(tv) if ask(&tv.ip).await.is_none() => tv,
        mine => match reach().await {
            Some((tv, true)) => return Ok(tv),
            Some((tv, false)) => {
                press(vault, &tv, &["KEY_POWER"]).await?;
                tv
            }
            None => mine.ok_or(NOT_THERE)?,
        },
    };
    let (began, mut woken, mut looked) = (Instant::now(), None::<Instant>, false);
    while began.elapsed() < Duration::from_secs(25) {
        // (Its card sleeps deeply at times: asked again.)
        if woken.is_none_or(|at| at.elapsed() > Duration::from_secs(4)) {
            wake(&tv).await;
            woken = Some(Instant::now());
        }
        tokio::time::sleep(Duration::from_millis(600)).await;
        if let Some((tv, true)) = ask(&tv.ip).await {
            return Ok(tv);
        }
        if !looked && began.elapsed() > Duration::from_secs(12) {
            looked = true;
            if let Some((tv, true)) = reach().await {
                return Ok(tv);
            }
        }
    }
    Err("Your TV doesn't wake up over the network, Sir. Its own setting for that is “Power On with Mobile”, in the expert settings of its network.".into())
}

// ---------------------------------------------------------------------- its remote ----

/// A line to the TV's remote control. The first time the TV asks Sir on its screen: his answer is waited for, and what
/// the TV gives for a yes is kept.
async fn remote(vault: &Vault, tv: &Tv) -> Result<(Reader, Writer), String> {
    let token = vault.secret(VAULT_SERVICE, TOKEN).filter(|_| tv.asks);
    let name = base64::engine::general_purpose::STANDARD.encode("J.A.I.");
    let secure = tv.asks && !tv.ip.contains(':');
    let (scheme, at) = if secure { ("wss", tv.at(REMOTE)) } else { ("ws", tv.at(ABOUT)) };
    let key = token.as_ref().map(|token| format!("&token={token}")).unwrap_or_default();
    let (mut reader, writer) = crate::ws_client::connect_at_home(&format!("{scheme}://{at}/api/v2/channels/samsung.remote.control?name={name}{key}")).await.map_err(|e| {
        warn!("[TV] {e}");
        "Your TV doesn't let me near its remote control, Sir."
    })?;
    let answered = tokio::time::timeout(Duration::from_secs(if tv.asks { 45 } else { 8 }), async {
        loop {
            let Message::Text(said) = reader.recv().await? else { continue };
            let said: Value = serde_json::from_str(&said).unwrap_or_default();
            match said["event"].as_str() {
                Some("ms.channel.connect") => return Ok(said["data"]["token"].as_str().map(str::to_string).or_else(|| said["data"]["token"].as_u64().map(|n| n.to_string()))),
                Some("ms.channel.unauthorized") => return Err("no".to_string()),
                Some("ms.channel.timeOut") => return Err("nobody".to_string()),
                _ => info!("[TV] It says {}", said["event"]),
            }
        }
    })
    .await;
    match answered {
        Ok(Ok(given)) => {
            if let Some(given) = given.filter(|given| token.as_ref() != Some(given)) {
                vault.set_secret(VAULT_SERVICE, TOKEN, &given)?;
            }
            Ok((reader, writer))
        }
        Ok(Err(why)) if !matches!(why.as_str(), "no" | "nobody") => {
            warn!("[TV] {why}");
            Err("Your TV hung up on me, Sir.".into())
        }
        Ok(Err(why)) if why == "no" => Err("Your TV refused me, Sir. Its settings keep who may work it, under its external device manager.".into()),
        _ => Err("The TV asked whether I may work it, Sir, and nobody answered there.".into()),
    }
}

/// `messages` to the TV, one after another.
async fn send(vault: &Vault, tv: &Tv, messages: &[Value]) -> Result<(), String> {
    let (_reader, writer) = remote(vault, tv).await?;
    for message in messages {
        writer.send_text(&message.to_string()).await?;
        // (Too fast, or closed at once, and it drops the last one.)
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let _ = writer.close(1000, "").await;
    Ok(())
}

/// Presses keys of its remote.
async fn press(vault: &Vault, tv: &Tv, keys: &[&str]) -> Result<(), String> {
    send(vault, tv, &keys.iter().map(|key| click(key)).collect::<Vec<_>>()).await
}

fn click(key: &str) -> Value {
    json!({ "method": "ms.remote.control", "params": { "Cmd": "Click", "DataOfCmd": key, "Option": "false", "TypeOfRemote": "SendRemoteKey" } })
}

/// The TV's own name for a key of its remote.
fn key_of(name: &str) -> Option<&'static str> {
    const FIGURES: [&str; 10] = ["KEY_0", "KEY_1", "KEY_2", "KEY_3", "KEY_4", "KEY_5", "KEY_6", "KEY_7", "KEY_8", "KEY_9"];
    Some(match name {
        "ok" | "enter" | "select" => "KEY_ENTER",
        "back" | "return" | "zurück" => "KEY_RETURN",
        "home" => "KEY_HOME",
        "menu" | "menü" | "settings" => "KEY_MENU",
        "subtitles" => "KEY_CAPTION",
        "exit" => "KEY_EXIT",
        "up" => "KEY_UP",
        "down" => "KEY_DOWN",
        "left" => "KEY_LEFT",
        "right" => "KEY_RIGHT",
        "guide" => "KEY_GUIDE",
        "info" => "KEY_INFO",
        "louder" => "KEY_VOLUP",
        "quieter" => "KEY_VOLDOWN",
        "mute" => "KEY_MUTE",
        "next channel" => "KEY_CHUP",
        "last channel" => "KEY_CHDOWN",
        "live" => "KEY_TV",
        "source" => "KEY_SOURCE",
        "play" => "KEY_PLAY",
        "pause" => "KEY_PAUSE",
        "rewind" => "KEY_REWIND",
        "forward" => "KEY_FF",
        _ => FIGURES[name.parse::<usize>().ok().filter(|n| *n < 10 && name.len() == 1)?],
    })
}

/// Opens the TV's browser at `url`.
async fn browse(vault: &Vault, tv: &Tv, url: &str) -> Result<(), String> {
    let newer = HTTP.get(format!("http://{}/api/v2/applications/{}", tv.at(ABOUT), BROWSER[0])).timeout(Duration::from_secs(3)).send().await;
    let id = BROWSER[usize::from(!newer.is_ok_and(|answer| answer.status().is_success()))];
    let data = json!({ "action_type": "NATIVE_LAUNCH", "appId": id, "metaTag": url });
    send(vault, tv, &[json!({ "method": "ms.channel.emit", "params": { "event": "ed.apps.launch", "to": "host", "data": data } })]).await
}

/// The TV's browser: its number on the newer ones, and on those before.
const BROWSER: &[&str] = &["3202010022079", "org.tizen.browser"];

/// The apps he knows by name, and their numbers at Samsung (the newest first).
const APPS: &[(&str, &str, &[&str])] = &[
    ("Netflix", "netflix", &["3201907018807", "11101200001"]),
    ("YouTube", "youtube|you tube", &["111299001912"]),
    ("Prime Video", "prime video|amazon prime(?: video)?|amazon video|prime", &["3201910019365", "3201512006785"]),
    ("Disney Plus", "disney plus|disney\\+?|disney channel plus", &["3202204027038", "3202009021709", "3201901017640"]),
    ("Spotify", "spotify", &["3201606009684"]),
    ("Apple TV", "apple tv", &["3201807016597"]),
    ("ARD Mediathek", "ard(?: ?media ?(?:thek|theque|tech|library))?", &["3201412000679"]),
    ("ZDF Mediathek", "zdf(?: ?media ?(?:thek|theque|tech|library))?", &["3201705012365"]),
    ("ARTE", "arte(?: ?media ?(?:thek|theque|tech|library))?", &["3202011022316"]),
    ("Joyn", "joyn|join app", &["3201502001386"]),
    ("RTL Plus", "rtl(?: ?plus|\\+)?", &["3201908018988", "3201909019211"]),
    ("Paramount Plus", "paramount(?: ?plus|\\+)?", &["3202110025305", "3201710014981"]),
    ("HBO Max", "hbo(?: max)?", &["3202301029760", "3201601007230"]),
    ("DAZN", "dazn|da zone|dazone", &["3201806016390"]),
    ("MagentaTV", "magenta ?tv|magenta", &["3201907018746"]),
    ("Samsung TV Plus", "samsung tv plus|tv plus", &["3202405035480"]),
    ("Twitch", "twitch", &["3202203026841"]),
    ("TikTok", "tik ?tok", &["3202008021577"]),
    ("YouTube Kids", "(?:youtube|you tube) kids", &["3201611010983"]),
    ("Plex", "plex", &["3201512006963"]),
    ("Amazon Music", "amazon music", &["3201710014874"]),
    ("Apple Music", "apple music", &["3201908019041"]),
    ("Deezer", "deezer", &["3201608010191"]),
    ("The browser", "(?:your )?(?:web ?)?browser|internet", BROWSER),
];

fn app_named(name: &str) -> Option<&'static (&'static str, &'static str, &'static [&'static str])> {
    APPS.iter().find(|(_, words, _)| re(&format!("(?i)^(?:(?:the|my|die|den|das|meine?) )?(?:{words})(?: app)?$")).is_match(name.trim()))
}

/// Its browser from the beginning: where Sir made his page its start page, he stands there in seconds. (One that is open
/// already would only come to the front with whatever it showed last.)
async fn browser_afresh(tv: &Tv) -> Result<(), String> {
    for id in BROWSER {
        let _ = HTTP.delete(format!("http://{}/api/v2/applications/{id}", tv.at(ABOUT))).timeout(Duration::from_secs(4)).send().await;
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    launch(tv, "browser").await.map(drop)
}

/// When an app was started there last.
static STARTED: Mutex<Option<Instant>> = Mutex::new(None);

/// Opens the app of that number there. Whether there is one.
pub(crate) async fn start(tv: &Tv, id: &str) -> bool {
    *lock(&STARTED) = Some(Instant::now());
    HTTP.post(format!("http://{}/api/v2/applications/{id}", tv.at(ABOUT))).timeout(Duration::from_secs(6)).send().await.is_ok_and(|answer| answer.status().is_success())
}

async fn launch(tv: &Tv, name: &str) -> Result<String, String> {
    let (called, _, ids) = app_named(name).ok_or_else(|| format!("I don't know {name} as an app of the TV, Sir."))?;
    for id in *ids {
        if start(tv, id).await {
            return Ok(format!("{called} is opening on the TV, Sir."));
        }
    }
    Err(format!("{called} isn't on your TV, Sir."))
}

/// A video of YouTube's in the TV's own app, from second `from` on. (DIAL, as a phone casts one: the app takes its number.)
// shortcut: at the port Samsung's TVs have had for it since 2016; asked of the TV itself (SSDP) once one has another.
async fn dial(tv: &Tv, id: &str, from: u32) -> Result<(), String> {
    let video = if from > 5 { format!("v={id}&t={from}") } else { format!("v={id}") };
    for port in [8080, ABOUT] {
        let asked = HTTP.post(format!("http://{}/ws/apps/YouTube", tv.at(port))).header("Content-Type", "text/plain; charset=utf-8").body(video.clone());
        match asked.timeout(Duration::from_secs(6)).send().await {
            Ok(answer) if answer.status().is_success() => return Ok(()),
            Ok(answer) => info!("[TV] YouTube at port {port}: {}", answer.status()),
            Err(e) => info!("[TV] YouTube at port {port}: {}", e.without_url()),
        }
    }
    Err("the app takes none".into())
}

/// When his phone's page last saw the TV off.
static WAS_OFF: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether the app with this number is in front there; nothing where it is not installed.
async fn is_in_front(at: String, id: &'static str) -> Option<bool> {
    let answer = HTTP.get(format!("http://{at}/api/v2/applications/{id}")).timeout(Duration::from_secs(3)).send().await.ok().filter(|answer| answer.status().is_success())?;
    Some(answer.json::<Value>().await.is_ok_and(|app| app["visible"] == true))
}

/// Which of the apps he knows this TV has, and whether each is in front. (It is a slow computer and may be showing a film:
/// which there are is asked now and then only, and the one that was in front is asked first, since as a rule it still is.)
async fn apps_there(tv: &Tv) -> Vec<(&'static str, bool)> {
    struct Has {
        ip: String,
        asked: Instant,
        apps: Vec<(&'static str, &'static str)>,
        front: &'static str,
        /// When all of them were asked last.
        looked: Instant,
    }
    static HAS: Mutex<Option<Has>> = Mutex::new(None);
    // (One that has just been turned on does not know all of its own yet.)
    let young = |at: Instant| lock(&WAS_OFF).is_some_and(|off| at.saturating_duration_since(off) < Duration::from_secs(60));
    let holds = |at: Instant| at.elapsed() < Duration::from_secs(if young(at) { 10 } else { 180 });
    // (None in front: a channel runs there. They are not all asked again at once, unless one was just started.)
    let started = |at: Instant| lock(&STARTED).is_some_and(|last| last.elapsed() < Duration::from_secs(12) || last > at);
    let channel = lock(&HAS).as_ref().filter(|has| has.ip == tv.ip && holds(has.asked) && has.front.is_empty() && has.looked.elapsed() < Duration::from_secs(9)).map(|has| (has.apps.clone(), has.looked));
    if let Some((apps, _)) = channel.filter(|(_, looked)| !started(*looked)) {
        return apps.into_iter().map(|(name, _)| (name, false)).collect();
    }
    let kept = lock(&HAS).as_ref().filter(|has| has.ip == tv.ip && holds(has.asked)).map(|has| (has.apps.clone(), has.front));
    let of = |apps: Vec<(&'static str, &'static str)>, front: &str| apps.into_iter().map(|(name, id)| (name, id == front)).collect();
    if let Some((apps, front)) = kept.clone().filter(|(_, front)| !front.is_empty()) {
        if is_in_front(tv.at(ABOUT), front).await == Some(true) {
            return of(apps, front);
        }
    }
    let known = kept.is_some();
    let asked: Vec<(&'static str, &'static str)> = match kept {
        Some((apps, _)) => apps,
        None => APPS.iter().flat_map(|(name, _, ids)| ids.iter().map(move |id| (*name, *id))).collect(),
    };
    let mut there: Vec<(&'static str, &'static str, bool)> = Vec::new();
    for some in asked.chunks(6) {
        let answers = futures_util::future::join_all(some.iter().map(|app| is_in_front(tv.at(ABOUT), app.1))).await;
        there.extend(some.iter().zip(answers).filter_map(|(app, front)| Some((app.0, app.1, front?))));
    }
    let front = there.iter().find(|app| app.2).map_or("", |app| app.1);
    // (Of two numbers the one in front, else the newer.)
    there.sort_by_key(|app| !app.2);
    let apps: Vec<(&'static str, &'static str)> = APPS.iter().filter_map(|(name, _, _)| there.iter().find(|app| app.0 == *name)).map(|app| (app.0, app.1)).collect();
    let mut has = lock(&HAS);
    if let Some(has) = has.as_mut().filter(|_| known) {
        (has.front, has.looked) = (front, Instant::now());
    } else if !apps.is_empty() {
        *has = Some(Has { ip: tv.ip.clone(), asked: Instant::now(), apps: apps.clone(), front, looked: Instant::now() });
    }
    of(apps, front)
}

/// Which of the apps he knows is in front there.
async fn in_front(tv: &Tv) -> Option<&'static str> {
    apps_there(tv).await.into_iter().find(|(name, front)| *front && *name != "The browser").map(|(name, _)| name)
}

// --------------------------------------------------------------- the remote on Sir's phone ----

/// The line to the TV while keys come from the phone: opened by the first, closed when none came for a while. (A line for
/// each takes a second.)
struct Line {
    opened: Instant,
    used: Instant,
    writer: Writer,
}

static LINE: tokio::sync::Mutex<Option<Line>> = tokio::sync::Mutex::const_new(None);
const LINE_KEPT: Duration = Duration::from_secs(20);

/// What Sir does on his phone's remote: `{"key": "up"}`, `{"write": "…"}` into the line the TV has open, `{"app": "Netflix"}`,
/// `{"power": true}`.
/// The channels that go by a name here, and how each is said. (Which number it has only Sir's own list knows.)
pub(crate) const CHANNELS: [(&str, &str); 31] = [
    ("Das Erste", "ard|(?:das )?erste programm|das erste"),
    ("ZDF", "zdf|(?:das )?zweite programm|das zweite"),
    ("RTL", "rtl"),
    ("SAT.1", r"sat[ .]?(?:1|eins|one)"),
    ("ProSieben", r"pro ?(?:sieben|7|seven)"),
    ("VOX", "vox"),
    ("Kabel Eins", "kabel ?(?:eins|1|one)"),
    ("RTL ZWEI", "rtl ?(?:zwei|2|two)"),
    ("arte", "arte"),
    ("3sat", "(?:3|drei) ?sat"),
    ("KiKA", r"ki\.?ka|kinderkanal"),
    ("SUPER RTL", "super ?rtl"),
    ("NDR", "ndr"),
    ("WDR", "wdr"),
    ("BR", "br fernsehen|bayerisches fernsehen"),
    ("SWR", "swr"),
    ("MDR", "mdr"),
    ("HR", "hr fernsehen|hessen fernsehen"),
    ("RBB", "rbb"),
    ("ntv", "n-? ?tv"),
    ("WELT", "welt tv|n24"),
    ("DMAX", "d-?max"),
    ("TLC", "tlc"),
    ("sixx", "sixx"),
    ("ProSieben MAXX", "pro ?(?:sieben|7|seven) maxx?"),
    ("SPORT1", "sport ?(?:1|eins|one)"),
    ("Eurosport", "euro ?sport(?: 1)?"),
    ("Nickelodeon", "nickelodeon"),
    ("Disney Channel", "disney channel"),
    ("zdfneo", "zdf ?neo"),
    ("phoenix", "phoenix tv"),
];
/// The store's kind for them: a channel's name and its number on Sir's TV.
const NUMBERS: &str = "tv_channel";

fn channels() -> Vec<(String, i64)> {
    let mut all: Vec<(String, i64)> = crate::kit::list(NUMBERS).into_iter().filter_map(|(name, n, _)| Some((name, n.as_i64()?))).collect();
    all.sort_by_key(|(_, n)| *n);
    all
}

/// The channel somebody means: one Sir has named, else one that goes by that name here.
fn channel_named(said: &str) -> Option<String> {
    static KNOWN: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| CHANNELS.iter().map(|(name, said)| (*name, re(&format!("(?i)^(?:{said})$")))).collect());
    let said = said.trim();
    let his = channels().into_iter().map(|(name, _)| name).find(|name| name.to_lowercase() == said.to_lowercase());
    his.or_else(|| KNOWN.iter().find(|(name, way)| way.is_match(said) || name.eq_ignore_ascii_case(said)).map(|(name, _)| name.to_string()))
}

/// Keeps a channel's number; 0 forgets it.
fn number_is(name: &str, n: i64) -> Result<(), String> {
    let name = channel_named(name).unwrap_or_else(|| name.trim().chars().take(24).collect());
    if name.is_empty() || !(0..10_000).contains(&n) {
        return Err("A channel has a name and a number, Sir.".into());
    }
    if n == 0 {
        crate::kit::remove(NUMBERS, &name);
        return Ok(());
    }
    crate::kit::put(NUMBERS, &name, &json!(n))
}

/// Presses a channel's number, or goes one on (`by`).
async fn to_channel(vault: &Vault, tv: &Tv, to: Option<i64>, by: i64) -> Result<(), String> {
    // (An app takes no channel: back to the TV's own programme first.)
    if page_there() || in_front(tv).await.is_some() {
        press(vault, tv, &["KEY_TV"]).await?;
        tokio::time::sleep(Duration::from_millis(2500)).await;
    }
    let keys = match to {
        Some(n) => n.to_string().chars().map(|digit| format!("KEY_{digit}")).chain(["KEY_ENTER".to_string()]).collect(),
        None => vec![if by < 0 { "KEY_CHDOWN" } else { "KEY_CHUP" }.to_string()],
    };
    press(vault, tv, &keys.iter().map(String::as_str).collect::<Vec<_>>()).await
}

pub async fn by_hand(vault: &Vault, said: &Value) -> Result<(), String> {
    match said["power"].as_bool() {
        Some(true) => return awake(vault).await.map(drop),
        Some(false) => return switch_off(vault).await.map(drop),
        None => {}
    }
    if let Some(app) = said["app"].as_str() {
        return launch(&switched_on().await?, app).await.map(drop);
    }
    if let Some(name) = said["name"].as_str() {
        return number_is(name, said["number"].as_i64().unwrap_or(0));
    }
    if let Some(n) = said["channel"].as_i64().filter(|n| (1..10_000).contains(n)) {
        return to_channel(vault, &switched_on().await?, Some(n), 1).await;
    }
    // (A text goes into the line that is open there, and the TV's keyboard closes.)
    let messages = match said["write"].as_str() {
        Some(text) => {
            let text = base64::engine::general_purpose::STANDARD.encode(crate::crash_guard::clip(text, 400));
            let written = json!({ "Cmd": text, "DataOfCmd": "base64", "TypeOfRemote": "SendInputString" });
            [written, json!({ "TypeOfRemote": "SendInputEnd" })].map(|params| json!({ "method": "ms.remote.control", "params": params })).to_vec()
        }
        None => vec![click(said["key"].as_str().and_then(key_of).ok_or("The TV's remote has no such key.")?)],
    };
    let mut line = LINE.lock().await;
    if let Some(kept) = line.as_mut().filter(|line| line.used.elapsed() < LINE_KEPT) {
        if say_all(&kept.writer, &messages).await.is_ok() {
            kept.used = Instant::now();
            return Ok(());
        }
    }
    let (mut reader, writer) = remote(vault, &switched_on().await?).await?;
    say_all(&writer, &messages).await?;
    let opened = Instant::now();
    *line = Some(Line { opened, used: opened, writer });
    drop(line);
    // (What the TV says meanwhile is dropped unread: it tells every remote what is typed on its own keyboard.)
    tokio::spawn(async move {
        loop {
            let gone = matches!(tokio::time::timeout(Duration::from_secs(5), reader.recv()).await, Ok(Err(_) | Ok(Message::Close(..))));
            let mut line = LINE.lock().await;
            if line.as_ref().is_none_or(|line| line.opened != opened) {
                return;
            }
            if let Some(over) = line.take_if(|line| gone || line.used.elapsed() > LINE_KEPT) {
                let _ = over.writer.close(1000, "").await;
                return;
            }
        }
    });
    Ok(())
}

async fn say_all(writer: &Writer, messages: &[Value]) -> Result<(), String> {
    for message in messages {
        writer.send_text(&message.to_string()).await?;
    }
    Ok(())
}

/// His TV, if it is on.
async fn switched_on() -> Result<Tv, String> {
    reach().await.filter(|(_, on)| *on).map(|(tv, _)| tv).ok_or_else(|| "Your TV is off, Sir.".into())
}

/// What his phone's page shows of the TV: whether it is on, how loud, its apps and which of them is in front.
pub async fn state() -> Value {
    let Some(mine) = known() else { return json!({ "known": false }) };
    let found = ask(&mine.ip).await.filter(|(found, _)| mine.mac.is_empty() || found.mac == mine.mac);
    // (Its router may have given it another address, or the card it sleeps with is not known yet: looked for now and then.)
    static LOOKED: Mutex<Option<Instant>> = Mutex::new(None);
    if (found.is_none() || mine.card.is_empty()) && lock(&LOOKED).is_none_or(|at| at.elapsed() > Duration::from_secs(120)) {
        *lock(&LOOKED) = Some(Instant::now());
        tokio::spawn(async { reach().await.is_some() });
    }
    let Some((tv, true)) = found else {
        *lock(&WAS_OFF) = Some(Instant::now());
        // (A line to it is worth nothing after that.)
        if let Ok(mut line) = LINE.try_lock() {
            *line = None;
        }
        return json!({ "known": true, "name": mine.name, "on": false });
    };
    let (apps, level) = tokio::join!(apps_there(&tv), sound(&tv, "GetVolume", ""));
    let apps: Vec<Value> = apps.into_iter().map(|(name, front)| json!({ "name": name, "front": front })).collect();
    json!({ "known": true, "name": tv.name, "on": true, "volume": level.ok().and_then(|answer| volume_in(&answer)), "apps": apps, "channels": channels().into_iter().map(|(name, number)| json!({ "name": name, "number": number })).collect::<Vec<_>>() })
}

/// One at a time turns it on or off: the key for both is the same one.
static POWER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Off, if it is on: he leaves it first, and waits until it says so.
async fn switch_off(vault: &Vault) -> Result<bool, String> {
    let _one = POWER.lock().await;
    let Some((tv, true)) = reach().await else { return Ok(false) };
    leave();
    crate::tv_player::stop().await;
    *LINE.lock().await = None;
    press(vault, &tv, &["KEY_POWER"]).await?;
    for _ in 0..16 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if !matches!(ask(&tv.ip).await, Some((_, true))) {
            break;
        }
    }
    Ok(true)
}

pub async fn send_video(ctx: &ToolContext, id: &str, from: u32) -> Result<(), String> {
    let vault = ctx.pim.config().vault();
    let tv = awake(vault).await?;
    // (The app takes the screen: he speaks at the PC again.)
    leave();
    match dial(&tv, id, from).await {
        Ok(()) => Ok(()),
        // (Then in its browser, as here.)
        Err(_) => browse(vault, &tv, &format!("https://www.youtube.com/watch?v={id}&t={from}s")).await,
    }
}

/// A page of the web in the TV's own browser.
pub async fn send_page(ctx: &ToolContext, link: &str) -> Result<(), String> {
    let vault = ctx.pim.config().vault();
    let tv = awake(vault).await?;
    leave();
    browse(vault, &tv, link).await
}

/// Whether the TV is on.
pub async fn is_on() -> bool {
    matches!(reach().await, Some((_, true)))
}

/// One question or order about its sound: the answer's text.
async fn sound(tv: &Tv, order: &str, more: &str) -> Result<String, String> {
    upnp(tv, "RenderingControl", order, &format!("<Channel>Master</Channel>{more}")).await
}

/// This PC's address as the TV sees it.
pub(crate) fn my_address(tv: &Tv) -> IpAddr {
    crate::satellite::address_towards(&tv.at(ABOUT)).unwrap_or_else(crate::satellite::lan_ip)
}

/// One question or order to a `service` of its player (DLNA: "RenderingControl", "AVTransport"): the answer's text.
pub(crate) async fn upnp(tv: &Tv, service: &str, order: &str, more: &str) -> Result<String, String> {
    let kind = format!("urn:schemas-upnp-org:service:{service}:1");
    let which = if service == "ConnectionManager" { "" } else { "<InstanceID>0</InstanceID>" };
    // (Told an address, a player may look at it before it answers.)
    let patience = Duration::from_secs(if service == "AVTransport" { 15 } else { 4 });
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{order} xmlns:u=\"{kind}\">{which}{more}</u:{order}></s:Body></s:Envelope>"
    );
    let request = HTTP.post(format!("http://{}/upnp/control/{service}1", tv.at(RENDERER))).header("Content-Type", "text/xml; charset=\"utf-8\"").header("SOAPAction", format!("\"{kind}#{order}\""));
    let answer = request.body(body).timeout(patience).send().await.map_err(|e| e.to_string())?;
    if !answer.status().is_success() {
        let (status, text) = (answer.status().as_u16(), answer.text().await.unwrap_or_default());
        let fault = |name: &str| Some(text.split_once(name)?.1.split('<').next()?.trim().to_string());
        return Err(format!("{order}: HTTP {status}, {} {}", fault("<errorCode>").unwrap_or_default(), fault("<errorDescription>").unwrap_or_default()));
    }
    answer.text().await.map_err(|e| e.to_string())
}

fn volume_in(answer: &str) -> Option<u32> {
    answer.split_once("<CurrentVolume>")?.1.split('<').next()?.trim().parse().ok()
}

/// Louder or quieter by `by`, or `to` a volume of its own (0 to 100).
async fn volume(vault: &Vault, tv: &Tv, by: i64, to: Option<i64>) -> Result<String, String> {
    let now = sound(tv, "GetVolume", "").await.ok().and_then(|answer| volume_in(&answer));
    let goal = to.or(now.map(|now| i64::from(now) + by)).map(|goal| goal.clamp(0, 100));
    if let Some(goal) = goal {
        if sound(tv, "SetVolume", &format!("<DesiredVolume>{goal}</DesiredVolume>")).await.is_ok() {
            return Ok(format!("The TV is at {goal}, Sir."));
        }
    }
    // (It takes no figure: by its keys, one at a time.)
    let steps = match (to, now) {
        (Some(to), Some(now)) => to - i64::from(now),
        (Some(_), None) => return Err("Your TV takes no figure from me, Sir, only louder and quieter.".into()),
        (None, _) if by == 0 => return Err("Your TV doesn't say how loud it is, Sir.".into()),
        (None, _) => by,
    };
    press(vault, tv, &vec![if steps > 0 { "KEY_VOLUP" } else { "KEY_VOLDOWN" }; steps.unsigned_abs().min(30) as usize]).await?;
    Ok(if steps > 0 { "The TV is louder, Sir." } else { "The TV is quieter, Sir." }.into())
}

// ---------------------------------------------------------------- his voice down there ----

/// While he speaks from the TV: the key that opens his page, the pieces of his voice it fetches, and the line on which
/// it hears of each.
struct Stage {
    key: String,
    clauses: VecDeque<(u64, Arc<Vec<u8>>)>,
    next: u64,
    news: broadcast::Sender<String>,
    /// How many pages listen, and whether the browser lets one of them sound.
    pages: usize,
    sounds: bool,
    /// When a page last said that it is there: every three seconds.
    told: std::time::Instant,
    /// Until when he speaks there.
    until: Option<std::time::Instant>,
    /// The app that was in front before he came: it gets the TV back.
    before: Option<&'static str>,
    /// Sir called him from there: he says that he has come.
    called: bool,
    /// His page stands in his own app (`tv_app`), not in the TV's browser.
    in_app: bool,
}

impl Stage {
    fn new(key: String) -> Self {
        Self { key, clauses: VecDeque::new(), next: 0, news: broadcast::channel(64).0, pages: 0, sounds: false, in_app: false, told: std::time::Instant::now(), until: None, before: None, called: false }
    }
}

static STAGE: Mutex<Option<Stage>> = Mutex::new(None);
/// His page may be loaded anew; one that stays away longer is closed, and he speaks at the PC again.
const GONE_AFTER: Duration = Duration::from_secs(12);

/// Whether his voice comes out of the TV now.
pub fn on_stage() -> bool {
    lock(&STAGE).as_ref().is_some_and(|stage| stage.sounds)
}

/// Whether his page is on the TV, or awaited there.
pub fn is_open() -> bool {
    lock(&STAGE).is_some()
}

/// Whether his page stands there, with or without a sound.
pub fn page_there() -> bool {
    lock(&STAGE).as_ref().is_some_and(|stage| stage.pages > 0)
}

/// How often he was asked there: what went there for a moment goes home only when nothing newer was asked.
pub fn comings() -> u64 {
    COMINGS.load(Ordering::Relaxed)
}
static COMINGS: AtomicU64 = AtomicU64::new(0);

/// Until when he speaks there, once he did.
pub fn speaks_until() -> Option<std::time::Instant> {
    lock(&STAGE).as_ref()?.until
}

/// Tells his page something.
pub fn tell(news: &Value) {
    if let Some(stage) = lock(&STAGE).as_ref() {
        let _ = stage.news.send(news.to_string());
    }
}

/// Whether `from` is his TV.
pub fn is_his(from: IpAddr) -> bool {
    known().is_some_and(|tv| tv.ip.split(':').next() == Some(from.to_canonical().to_string().as_str()))
}

/// What the TV itself gets that asks for his page without a key: the way in, or a dark page that asks again and on which
/// OK calls him, once he was there. (Some TVs take no address from afar: there his is typed once.) His own app there brings
/// the `pass` along: opening it is that press of OK.
pub fn door(from: IpAddr, pass: Option<&str>) -> Option<String> {
    if !is_his(from) {
        return None;
    }
    let by_app = pass.and_then(|pass| called(from, pass));
    let awaited = by_app.clone().or_else(|| lock(&STAGE).as_ref().map(|stage| stage.key.clone()));
    if by_app.is_none() && awaited.is_some() && crate::kit::get("tv", "start_page") != Some(json!(true)) {
        let _ = crate::kit::put("tv", "start_page", &json!(true));
    }
    Some(crate::satellite::page_of("tv_door.html", include_str!("../assets/tv_door.html")).replace("__NEXT__", &awaited.map_or("5".to_string(), |key| format!("0;url=/tv?k={key}"))))
}

/// With this the TV calls him: its browser keeps it, and his app there.
pub(crate) fn pass() -> String {
    crate::kit::get("tv", "pass").and_then(|pass| pass.as_str().map(str::to_string)).unwrap_or_else(|| {
        let new = crate::streamdeck_bridge::new_token();
        let _ = crate::kit::put("tv", "pass", &json!(new));
        new
    })
}

/// His page for the TV he is on. Its browser keeps the pass: with it OK calls him on another evening.
pub fn page() -> String {
    crate::satellite::with_core(&crate::satellite::page_of("tv.html", PAGE)).replace("__JAI_PASS__", &pass())
}

/// Sir pressed OK on the dark page: he comes to the TV that shows the pass it was given. The key to his page.
pub fn called(from: IpAddr, pass: &str) -> Option<String> {
    if pass.is_empty() || !is_his(from) || crate::kit::get("tv", "pass") != Some(json!(pass)) {
        return None;
    }
    COMINGS.fetch_add(1, Ordering::Relaxed);
    let key = lock(&STAGE).get_or_insert_with(|| Stage { called: true, ..Stage::new(crate::streamdeck_bridge::new_token()) }).key.clone();
    info!("[TV] Sir calls him there");
    unless_opened(key.clone(), 60);
    Some(key)
}

/// What the TV's browser said of a microphone (tv_ear.html).
pub fn ears_found(v: &Value) {
    info!("[TV] A microphone there: {v}");
    let _ = crate::kit::put("tv", "ears", &json!(v["there"] == true));
    crate::kit_games::alert(if v["there"] == true { "Your TV has a microphone I could use, Sir." } else { NO_EARS }.into());
}
const NO_EARS: &str = "Your TV has no microphone for me, Sir. OK on its remote opens a line to write or dictate, and your phone's page hears you there.";

/// Awaits him there no longer, if his page wasn't opened within so many seconds.
fn unless_opened(key: String, seconds: u64) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        if lock(&STAGE).as_ref().is_some_and(|stage| stage.key == key && stage.pages == 0) {
            leave();
        }
    });
}

/// Whether `key` opens the page.
pub fn holds(key: &str) -> bool {
    !key.is_empty() && lock(&STAGE).as_ref().is_some_and(|stage| stage.key == key)
}

/// Piece `n` of his voice, a WAV.
pub fn clause(n: u64) -> Option<Arc<Vec<u8>>> {
    lock(&STAGE).as_ref()?.clauses.iter().find(|(at, _)| *at == n).map(|(_, wav)| wav.clone())
}

/// A page that listens: it hears the news as long as this lives.
pub struct Listener(pub broadcast::Receiver<String>);

pub fn join() -> Option<Listener> {
    let mut stage = lock(&STAGE);
    let stage = stage.as_mut()?;
    stage.pages += 1;
    stage.told = std::time::Instant::now();
    Some(Listener(stage.news.subscribe()))
}

/// Whether his page is still there. (A TV whose plug was pulled says no goodbye, and what is sent to it seems to arrive
/// for minutes: his voice must not go nowhere.)
pub fn page_lives() -> bool {
    let silent = lock(&STAGE).as_ref().is_some_and(|stage| stage.told.elapsed() > GONE_AFTER);
    if silent {
        info!("[TV] His page fell silent: he speaks at the PC again");
        leave();
    }
    !silent
}

impl Drop for Listener {
    fn drop(&mut self) {
        let Some((key, patience)) = lock(&STAGE).as_mut().map(|stage| {
            stage.pages = stage.pages.saturating_sub(1);
            // (Awaited longer while the TV asks for its microphone: `told` lies ahead then.)
            (stage.key.clone(), stage.told.saturating_duration_since(std::time::Instant::now()) + GONE_AFTER)
        }) else { return };
        // (The browser was closed, or the TV switched off: his voice must not go nowhere.)
        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                tokio::time::sleep(patience).await;
                if lock(&STAGE).as_ref().is_some_and(|stage| stage.key == key && stage.pages == 0) {
                    info!("[TV] His page is closed: he speaks at the PC again");
                    leave();
                }
            });
        }
    }
}

/// The page says whether the browser lets it sound. (Most want one press of OK first.) His voice goes there as soon as
/// it does, and no longer than it does. Back after an update: the orders for what stood there before.
pub fn page_says(v: &Value) -> Vec<Value> {
    if let Some(film) = v["film"].as_str() {
        info!("[TV] The film there: {film}");
        crate::tv_show::reached(film);
    }
    // (How smoothly its browser draws: frames, their longest gap and what one costs, in milliseconds.)
    if v["pace"].is_object() {
        info!("[TV] Its pictures: {}", v["pace"]);
    }
    if let Some(turn) = v["over"].as_u64() {
        if let Some(why) = v["why"].as_str() {
            warn!("[TV] The film can't be shown there: {why}");
            crate::kit_games::alert("The TV can't play that, Sir.".into());
        }
        crate::tv_show::over(turn);
    }
    let sounds = v["sound"] == true;
    let (before, called) = match lock(&STAGE).as_mut() {
        Some(stage) => {
            stage.told = std::time::Instant::now();
            stage.in_app = v["app"] == true;
            (std::mem::replace(&mut stage.sounds, sounds), sounds && std::mem::take(&mut stage.called))
        }
        None => return Vec::new(),
    };
    if sounds != before {
        info!("[TV] Its browser: sound {sounds}, microphone {}, {}", v["ear"], v["browser"]);
        if sounds { voice_back() } else { voice_home() }
    }
    if !called {
        return Vec::new();
    }
    let stood = crate::tv_show::stood();
    if stood.is_none() {
        crate::kit_games::alert("I'm down here now, Sir.".into());
    }
    stood.unwrap_or_default()
}

/// One clause of his voice for the TV (48 kHz mono); None: he was interrupted.
fn put(clause: Option<&[f32]>, words: &str) {
    let mut stage = lock(&STAGE);
    let Some(stage) = stage.as_mut() else { return };
    let news = match clause {
        Some(pcm) => {
            stage.next += 1;
            let now = std::time::Instant::now();
            stage.until = Some(stage.until.unwrap_or(now).max(now) + Duration::from_secs_f32(pcm.len() as f32 / crate::jai_voice_dsp::MASTER_RATE as f32));
            stage.clauses.push_back((stage.next, Arc::new(crate::tts::wav_i16(pcm, crate::jai_voice_dsp::MASTER_RATE))));
            // (Fetched within the second it is made: a long answer needs no more.)
            while stage.clauses.len() > 40 {
                stage.clauses.pop_front();
            }
            json!({ "say": stage.next, "words": words })
        }
        None => {
            stage.clauses.clear();
            stage.until = stage.until.map(|_| std::time::Instant::now());
            json!({ "hush": stage.next })
        }
    };
    let _ = stage.news.send(news.to_string());
}

/// His voice goes to the TV, and the speaker here stays silent. Also after a call, which has it while it lasts.
pub fn voice_back() {
    if on_stage() && !crate::telephone::with_sir() {
        crate::tts::set_voice_tap(Some(Box::new(|clause| put(clause, &crate::tts::saying()))));
        crate::tts::set_voice_exclusive(true);
    }
}

/// And to the speaker at the PC again.
fn voice_home() {
    if !crate::telephone::with_sir() {
        crate::tts::set_voice_tap(None);
        crate::discord_bot::voice_back();
    }
}

/// He speaks at the PC again. Whether he spoke from the TV.
fn leave() -> bool {
    let Some(stage) = lock(&STAGE).take() else { return false };
    let _ = stage.news.send(json!({ "bye": true }).to_string());
    if stage.sounds {
        voice_home();
    }
    crate::tv_show::clear();
    true
}

/// Back to the PC, and the TV to what it did before. Whether he was there.
pub async fn go_home(ctx: &ToolContext, off: bool) -> bool {
    let (before, in_app) = lock(&STAGE).as_ref().map_or((None, false), |stage| (stage.before.filter(|_| !off), stage.in_app && !off));
    let there = leave();
    if let (true, Some(tv)) = (there, known()) {
        let given_back = match before {
            Some(app) => launch(&tv, app).await.is_ok(),
            None => false,
        };
        // (His own app steps aside by itself.)
        if !given_back && !in_app {
            let _ = press(ctx.pim.config().vault(), &tv, &[if off { "KEY_POWER" } else { "KEY_EXIT" }]).await;
        }
    }
    there
}

/// Waits until `there`, `within` at most.
async fn wait_until(within: Duration, there: impl Fn(&Stage) -> bool) -> bool {
    let end = tokio::time::Instant::now() + within;
    loop {
        match lock(&STAGE).as_ref() {
            Some(stage) if there(stage) => return true,
            Some(_) if tokio::time::Instant::now() < end => {}
            _ => return false,
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// His page in the TV's browser, and his voice there. None: there he is; else what he says instead. `then`: the order it
/// is for, once Sir let the TV in.
pub async fn come(ctx: &ToolContext, then: &Value) -> Result<Option<String>, String> {
    // (One way there at a time: a second press of the same key would shut the page the first one is just opening.)
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let vault = ctx.pim.config().vault();
    COMINGS.fetch_add(1, Ordering::Relaxed);
    let _one = ONE.lock().await;
    if on_stage() {
        return Ok(None);
    }
    let (served, port) = ctx.config.read(|c| (c.satellite.enabled, c.satellite.port));
    if !served {
        return Err("The TV gets my page from the same place as your phone, Sir, and that is switched off in the connections.".into());
    }
    if crate::worldwide_tunnel::shut_out(port) {
        ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": "let_in", "then": then }), terminate: None });
        return Ok(Some(say(
            format!("This PC's firewall keeps every other device out, the TV and your phone too (port {port}). Shall I let your home network in?"),
            "This PC's firewall keeps the TV out, Sir. Shall I let your home network in?",
        )));
    }
    let tv = awake(vault).await?;
    let there = |stage: &Stage| stage.pages > 0;
    let (mut key, me) = (String::new(), my_address(&tv));
    // (His page may stand there already, without a sound yet.)
    let open = page_there();
    // (Some TVs open nothing for an address sent to them, others their browser without it: his page may be its start
    // page. Which way it came is tried first the next time.)
    let start_page = crate::kit::get("tv", "start_page") == Some(json!(true));
    let app = crate::tv_app::on(&tv);
    if !open {
        leave();
        let before = in_front(&tv).await;
        key = crate::streamdeck_bridge::new_token();
        *lock(&STAGE) = Some(Stage { before, ..Stage::new(key.clone()) });
        let sent = match &app {
            // (His own app asks for him as soon as it stands.)
            Some(app) if crate::tv_app::open(vault, &tv, app, port).await => Ok(()),
            _ if start_page => browser_afresh(&tv).await,
            _ => browse(vault, &tv, &format!("http://{me}:{port}/tv?k={key}")).await.map(drop),
        };
        if let Err(e) = sent {
            leave();
            return Err(e);
        }
    }
    let mut stands = open || wait_until(Duration::from_secs(20), there).await;
    // (A TV that was only just switched on may have swallowed the first word.)
    if let (false, true, Some(app)) = (stands, is_open(), &app) {
        stands = start(&tv, app).await && wait_until(Duration::from_secs(12), there).await;
    }
    if !stands {
        let by_address = start_page && app.is_none();
        let opened = if by_address { browse(vault, &tv, &format!("http://{me}:{port}/tv?k={key}")).await.map(drop) } else { browser_afresh(&tv).await };
        info!("[TV] {}: {opened:?}", if app.is_some() { "His app didn't open his page; the browser" } else if start_page { "No start page of his; the address" } else { "It took no address; its browser" });
        if wait_until(Duration::from_secs(15), there).await {
            let _ = crate::kit::put("tv", "start_page", &json!(!by_address));
        } else {
            if !is_open() {
                return Err("The TV's browser didn't open my page, Sir.".into());
            }
            unless_opened(key, 600);
            // (He was there before: its browser knows the page.)
            if crate::kit::get("tv", "pass").is_some() {
                return Ok(Some(say(format!("The TV's browser is open, and my page is among its recent ones (http://{me}:{port}/tv)."), "The TV's browser is open, Sir. My page is among its recent ones.")));
            }
            return Ok(Some(say(
                format!("Your TV doesn't open my page by itself. In its browser, typed once: http://{me}:{port}/tv\nFrom then on it is among the recent ones there, and OK on it calls me."),
                "Your TV doesn't open my page by itself, Sir. Typed into its browser once, it's among the recent ones there. The address is on the board.",
            )));
        }
    }
    // (Its browser lets a page sound once somebody pressed OK on it: he does.)
    for _ in 0..4 {
        if wait_until(Duration::from_millis(1500), |stage| stage.sounds).await {
            break;
        }
        press(vault, &tv, &["KEY_ENTER"]).await?;
    }
    if !on_stage() {
        return Ok(Some(say("My page is on the TV. It has no sound until OK is pressed on its remote.", "My page is on the TV, Sir, but it has no sound until OK is pressed on its remote.")));
    }
    info!("[TV] He speaks from {}", tv.name);
    Ok(None)
}

// ------------------------------------------------------------------------ the orders ----

const A_TV: &str = r"(?:(?:the|my|our|your|der|den|dem|mein|meinen|meinem|unser|unseren|unserem|that|this) )?(?:(?:samsung|smart|big|living room|family room|großen?|wohnzimmer) ?)*(?:tv|telly|television|fernseher|fernsehgerät)(?: set)?(?: (?:downstairs|in the living room|in my living room|unten|im wohnzimmer))?";

fn rule(pattern: &str) -> Regex {
    re(&format!("(?i)^(?:{})$", pattern.replace("TV", A_TV)))
}

static ON_AND: LazyLock<Regex> = LazyLock::new(|| {
    rule(r"(?:turn|switch) (?:on TV|TV on) and (?P<then>(?:show|play|put|open|watch|start|say) .+?)(?: (?:on it|there))?|(?:schalte?|mach) TV (?:an|ein) und (?P<dann>(?:zeige?|spiele?|öffne) .+?)(?: darauf| dort)?")
});

static NAMED: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)(?:^| ){A_TV}(?: |$)")));

/// Whether a sentence names a TV.
pub fn named(text: &str) -> bool {
    NAMED.is_match(normalize_phrase(text).trim())
}

/// "Install Netflix on my TV": its own store does that, never this PC.
static THEIRS: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:install|download|uninstall) .+? (?:on|onto|to|from) TV|(?:(?:de)?installiere?|lade?) .+? (?:auf|am|vom) TV(?: herunter| runter)?"));
/// "Put yourself on my TV as an app": `tv_app`.
static AS_APP: LazyLock<Regex> = LazyLock::new(|| {
    rule(concat!(
        r"(?:install|set up|add) (?:yourself|your(?: own)? app|jai|jay|the jai app) (?:on|onto|to|for) TV(?: as an? (?:tv )?app)?|(?:put|get|bring|add) (?:yourself|jai|jay) (?:on|onto|to) TV as an? (?:tv )?app|(?:put|get|bring) your(?: own)? app (?:on|onto|to) TV",
        r"|(?:make yourself|make jai|become|be|turn yourself into|turn into)(?: into)? an? app (?:on|for|of|in) TV|make an app(?: (?:of|out of) (?:yourself|jai))? (?:on|for) TV|(?:make|build)(?: me)? a TV app(?: of yourself)?",
        r"|(?:installiere?|installier) (?:dich|deine app|jai) (?:auf|am|für|in) TV(?: als app)?|(?:setz|setze|pack|bring|bringe) dich (?:als app )?(?:auf|in) TV(?: als app)?|(?:mach|mache) dich (?:zur|zu einer|als) app (?:auf|am|für) TV|(?:werd|werde|sei) (?:eine )?app (?:auf|am|für) TV",
    ))
});

/// Whether it is one order though it holds an "and": "turn the TV on and play my music". (The music stayed at the PC.)
pub fn wakes_it(text: &str) -> bool {
    ON_AND.is_match(normalize_phrase(text).trim()) && command(text).is_some()
}

/// What an order about the TV asks for.
pub fn command(original: &str) -> Option<Value> {
    as_said(original).or_else(|| {
        // ("I want to be able to listen to music on my TV": he plays it there. "I want to hear you on my TV": he talks there.)
        static LISTENS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:(?:i|we) (?:(?:just|really|also) )*(?:want|wanna|would like|d like)(?: to)?|id like to|(?:can|could|may) (?:i|we)|let (?:me|us)|lets) )?(?:be able to )?(?:hear|listen to) (?P<en>.+)$|^(?:(?:ich|wir) (?:will|wollen|möchten?|würden? gerne?)|(?:kann|darf) ich|können wir|lass (?:mich|uns)) (?P<de>.+) hören$"));
        // (What is heard goes "over the TV", as music; "on the TV" is where a video is seen.)
        static ON_IT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r" (?:on|from|auf|am|im|aus) (?P<tv>{A_TV})$")));
        // (At its end, or the whole of it: a song may be called "Let it be".)
        static SEEN: LazyLock<Regex> = LazyLock::new(|| {
            re(&format!(r"(?:^(?:it|that|this|das|es)|\b(?:news|nachrichten|games?|spiel|films?|movies?|videos?|clips?|shows?|series|episodes?|match|speech|streams?|concerts?|konzert))(?: (?:on|from|over|through|via|auf|am|im|aus|über) {A_TV})?$"))
        });
        static NO_MUSIC: LazyLock<Regex> = LazyLock::new(|| {
            // (Whole: a song may be called "You belong with me".)
            re(concat!(
                r"^(?:(?P<you>you|your voice)|(?P<dich>dich|deine stimme)|me|us|him|her|them|mich|mir|uns|ihn|(?:my|the|meine) (?:friends?|family|guests?|others|freunde|gäste)|(?:every|any|some)(?:one|body)|people|(?:(?:a|another|some) )?(?:jokes?|storys?|stories|poems?)|the (?:time|date|weather))",
                r"(?: better| louder| too| as well| besser| lauter| auch)?(?P<there>(?: (?:on|in|over|from|through|via|out of|downstairs|auf|über|im|am|aus|durch)\b.*)?)$"
            ))
        });
        static THE_PC: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:the|my|this|your|den|meinen) )?(?:pc|computer) (?P<at>on|in|over|from|through|via|downstairs|auf|über|im|am)\b"));
        let said = normalize_phrase(original);
        let heard = LISTENS.captures(said.trim())?;
        let (what, verb, over) = heard.name("en").map(|m| (m.as_str(), "play", "over")).or(heard.name("de").map(|m| (m.as_str(), "spiel", "über")))?;
        match NO_MUSIC.captures(what) {
            Some(c) if c.name("you").is_some() => as_said(&format!("talk{}", &c["there"])),
            Some(c) if c.name("dich").is_some() => as_said(&format!("sprich{}", &c["there"])),
            Some(_) => None,
            None if SEEN.is_match(what) => as_said(&format!("{verb} {what}")),
            None => as_said(&format!("{verb} {}", ON_IT.replace(&THE_PC.replace(what, "the sound of my pc $at"), format!(" {over} $tv")))),
        }
    })
}

fn as_said(original: &str) -> Option<Value> {
    static COME: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:talk|speak|answer|reply)(?: to me| with me| to us)? (?:from|on|through|via|over|out of|with) TV|(?:go|come|move|switch|jump|change)(?: your voice| yourself)?(?: over| down| downstairs)? (?:to|onto|on) TV|(?:show yourself|appear) on TV|(?:talk|speak|answer|reply)(?: to me| to us| with me)? (?:in the living room|downstairs)|come (?:with me )?(?:downstairs|(?:to|into|in) the living room)",
            r"|(?:sprich|sprech|rede|antworte)(?: mit mir)? (?:über|aus|auf|durch|von|vom|am|im) TV(?: aus)?|(?:geh|komm|wechsel|wechsle)(?: runter| rüber)? (?:auf|zu|zum|an|in) TV|zeig dich (?:auf|am) TV|(?:sprich|rede|antworte)(?: mit mir)? (?:unten|im wohnzimmer)|komm (?:mit )?(?:nach unten|ins wohnzimmer)|komm mit runter"
        ))
    });
    static BACK: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"stop (?:talking|speaking|answering) (?:from|on|through|via|over) TV|(?:leave|get off|go off|come off) TV|(?:come|go) back (?:from TV|(?:to|on) (?:the |my )?(?:pc|computer|speakers?))|(?:talk|speak|answer)(?: to me)? (?:from|on|through|at) (?:the |my )?(?:pc|computer)(?: again)?",
            r"|(?:sprich|rede|antworte)(?: wieder)? (?:am|vom|über den|auf dem) (?:pc|computer|rechner)|(?:verlass|verlasse) TV|(?:geh|komm)(?: wieder)? (?:vom|von) TV(?: weg| runter| zurück)?|(?:geh|komm)(?: wieder)? (?:zurück )?(?:zum|auf den|an den) (?:pc|computer|rechner)(?: zurück)?"
        ))
    });
    static HERE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:talk|speak|answer)(?: to me)? (?:here|upstairs)(?: again)?|(?:sprich|rede|antworte) wieder (?:hier|oben)|(?:come|go)(?: back)? upstairs(?: again)?|(?:im|i am) (?:back )?upstairs(?: again| now)?|(?:komm|geh)(?: wieder)? (?:hoch|rauf|nach oben)|(?:ich )?bin (?:wieder )?oben"));
    static POWER: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:turn|switch|power|put) (?:(?P<a>on|off) TV|TV (?P<b>on|off))|shut (?:(?P<e>off|down) TV|TV (?P<f>off|down))|(?:schalt|schalte|mach|mache) TV (?P<c>an|ein|aus)|(?:kannst du |könntest du )?TV (?P<d>on|off|an|aus|ein)(?:machen|schalten)?|(?:lets |i want to |i wanna |we want to )watch TV|watch (?:tv|telly|television)|(?:ich|wir) (?:will|wollen|möchten?) fernsehen"));
    static LEVEL: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:(?:turn|make|set|put) )?TVs?(?: volume)?(?: a bit| a little| much| a lot)?(?: (?P<way>up|down|louder|quieter|higher|lower))?(?: a bit| a little)?(?: (?:to|at|on|by) (?P<n>\d{1,3})(?: ?%| percent)?)?",
            r"|turn (?P<first>up|down) (?:TVs?(?: volume)?|the (?:volume|sound) (?:of|on|from) TV)(?: a bit| a little)?(?: (?:to|by) (?P<m>\d{1,3})(?: ?%| percent)?)?",
            r"|(?:turn|set|put) the (?:volume|sound) (?:of|on|from) TV(?: (?P<there>up|down|louder|quieter))?(?: a bit| a little)?(?: (?:to|at|by) (?P<k>\d{1,3})(?: ?%| percent)?)?",
            r"|(?:(?:(?:turn|make|set|put) )?(?:the )?(?:volume|sound) (?P<hin>up|down|louder|quieter|higher|lower)|(?:(?:turn|make) )?it (?P<es>up|down)|(?:(?:turn|make|set|put) )?it (?P<so>louder|quieter|higher|lower))(?: a bit| a little)? (?:on|of|from) TV(?: (?:to|by) (?P<q>\d{1,3})(?: ?%| percent)?)?|(?P<allein>louder|quieter) (?:on|of) TV",
            r"|(?:(?:mach|mache|stell|stelle|dreh|drehe) )?TV(?: etwas| ein bisschen)?(?: (?P<weg>lauter|leiser))?(?: (?:auf|um) (?P<zahl>\d{1,3})(?: ?%| prozent)?)?",
            r"|(?:(?:mach|mache|stell|stelle|dreh|drehe) )?(?:(?:(?:den |die )?(?:ton|lautstärke)|es|das) )?(?P<her>lauter|leiser) (?:am|auf|beim) TV|(?:(?:mach|mache|stell|stelle|dreh|drehe) )?(?:den |die )?(?:ton|lautstärke) (?:am|vom|beim|auf) TV (?P<ton>lauter|leiser)",
            r"|TV is (?:way |far |a bit |much |a little )?too (?P<too>loud|quiet|low)|(?P<deaf>i cant hear) TV|TV ist (?:viel |etwas )?zu (?P<zu>laut|leise)|(?P<how>how loud|wie laut) (?:is|ist) TV"
        ))
    });
    static MUTE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?P<un>un)?mute TV|(?:stell|mach|schalt)e? TV (?P<stumm>stumm|wieder laut)|(?:stell|mach|schalt)e? (?:den )?ton (?:am|auf|vom|beim) TV (?P<ton>aus|ab|(?:wieder )?(?:an|ein))|turn (?:the )?sound (?P<sound>off|(?:back )?on) (?:on|of) TV|turn (?P<turn>off|(?:back )?on) (?:the )?sound (?:on|of) TV|turn (?:the )?sound (?:on|of) TV (?P<last>off|(?:back )?on)"));
    // (By its keys: they are the same on every Samsung TV.)
    static CHANNEL: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:(?:go|switch|change|turn|set|put)(?: TV)? (?:to |on )?|give me )?(?:the )?(?P<step>next|previous|last) channel(?: on TV)?|channel (?P<way>up|down)(?: on TV)?|TV channel (?P<ways>up|down)",
            r"|(?:(?:go|switch|change|turn|set|put)(?: TV)? (?:to |on )?)?channel (?P<n>\w+)(?: on TV)?|(?:schalte?|stelle?|geh)(?: TV)? auf (?:kanal|programm|sender) (?P<k>\w+)(?: (?:auf|am|im) TV)?|(?P<nach>nächster|voriger|letzter) (?:kanal|sender)(?: (?:auf|am|im) TV)?"
        ))
    });
    static SOURCE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:switch|change|go|turn|set|put)(?: TV)?(?: over)? (?:to|on) hdmi ?(?P<n>\w+)(?: on TV)?|(?:schalte?|stelle?|mach)(?: TV)? auf hdmi ?(?P<k>\w+)(?: (?:auf|am|im) TV)?"));
    static EARS: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:can you |could you )?(?:listen|hear me|listen to me|hear us)(?: to me)? (?:from|through|over|on|via|with) TV|use TVs? (?:microphone|mic)s?|(?:does|has) TV (?:have |got )?(?:a |any |built in )*(?:microphone|mic)s?",
            r"|(?:kannst du )?(?:mich |mir )?(?:über|durch|vom|am) TV (?:hören|zuhören)|hörst du mich (?:über|durch|am) TV|hat TV (?:ein )?(?:mikrofon|mikro)"
        ))
    });
    static FORGET: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:forget|unpair) TV|vergiss TV"));
    // ("Close your TV view": his page there, not what stands on it.)
    static GONE: LazyLock<Regex> = LazyLock::new(|| rule(r"disconnect(?: yourself)? from TV|(?:close|end|exit|quit|stop) TVs? (?:view|page|site|website|mode|session|connection)s?|trenne? dich (?:von|vom) TV|(?:schließe?|beende) (?:die )?TV ?(?:ansicht|seite|verbindung)"));
    static OPEN: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?P<verb>open up|open|pull up|start|launch|put on|put|show me|show us|show|display|bring up|play me|play us|play|watch|cast|mirror|stream|send|share|throw|turn on|switch on|move|bring|switch|get|take|push|drag|transfer|shift|swipe|sling|fling) (?P<app>.+?)(?: over)? (?:on|to|onto|with) TV",
            r"|(?P<tu>öffne|starte|mach|zeige?|leg|spiele?|schau|lass|übertrage?|spiegle?|schick|bring|verschiebe?|schiebe?|bewege?|packe?|wirf|hole?|nimm)(?: mir| uns)? (?P<was>.+?)(?: (?:rüber|hinüber|runter))? (?:auf|am|im|an|über) TV(?: an| auf| ab| laufen)?"
        ))
    });
    // ("YouTube on the TV", "go to Netflix on the TV", "schalt Netflix auf dem Fernseher ein": an app he knows, and nothing else.)
    static APP: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:(?:(?:(?:can|could|shall) we|lets|(?:i|we) want to|(?:i|we) wanna|id like to) )?(?:go(?: over)? to|change(?: over)? to|get|use|see|watch) |(?:i|we) want )?(?P<app>.+?)(?: up)? (?:on|onto|to) TV",
            r"|(?:(?:schalte?|geh(?: auf| zu)?|wechsle?(?: auf| zu)?|(?:ich|wir) (?:will|möchten?|wollen)|lass uns|kannst du) )?(?P<was>.+?) (?:auf|am|im) TV(?: (?:an|auf|ein)?(?:machen|schalten|schauen|gucken|sehen|öffnen|starten)?)?"
        ))
    });
    // ("Show me how to …" and "show me what's on TV" ask something.)
    static ASKS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what|how|where|why|when|which|whether|who|if|was|wie|wo|warum|wann|wer|ob)(?:s|re)?\b"));
    // (What is no thing that could be moved there: "take me to the TV", "switch the channel on the TV".)
    static NO_THING: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:me|us|you|him|her|on|off|up|down|out|back|rid|mir|uns|an|aus|a (?:screenshot|picture|photo)|(?:the |my |a |another )?(?:(?:audio |sound )?output|mic(?:rophone)?|button|channels?|language|input|source|subtitles?|brightness|settings?|sound mode|picture mode))\b"));
    // ("Party lyrics on the TV", "I want the lyrics on my TV".)
    static LYRICS: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:(?:i|we) ?(?:want|wanna|would like|d like)(?: to)?(?: (?:see|have|watch|get))? |ich (?:will|möchte|hätte gern) )?(?:(?:the|my|die|den) )?(?:party ?lyrics|lyrics|liedte?xte?|songte?xte?)(?: over)? (?:on|to|onto|auf|am|im) TV(?: (?:sehen|haben))?"));
    // (Said by him down there, whoever sits before it.)
    static SAY: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:say|announce|call out)(?: that)? (?P<a>.+?) (?:on|from|through|over|via) TV|(?:say|announce)(?: (?:on|from|through|over|via)) TV(?: that)? (?P<b>.+)",
            r"|(?:tell|let) (?:them|everyone|everybody|the others|(?:my |the )?(?:family|parents|mum|mom|dad|mother|father|brother|sister|kids|guests))(?: know)?(?: (?:who are|whos))? (?:downstairs|in the living room|(?:on|from|through|over|via) TV)(?: know)?(?: that)? (?P<c>.+)",
            r"|(?:say|announce)(?: that)? (?P<d>.+?) (?:downstairs|in the living room)",
            r"|wish (?:everyone|everybody|them|(?:my |the )?(?:family|parents)) (?:(?:downstairs|in the living room|(?:on|over|through) TV) (?P<f>.+)|(?P<g>.+?) (?:downstairs|in the living room|(?:on|over|through) TV))",
            r"|(?:sage?|ruf|melde)(?: (?:ihnen|allen|denen|den anderen|(?:der|meiner) familie|meinen eltern))? (?:(?:auf|über|am|im|durch|vom) TV|unten|im wohnzimmer)(?: bescheid)?(?P<dass> dass)? (?P<e>.+)"
        ))
    });
    static BUTTON: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:press|push|hit|click) (?:the )?(?P<a>ok|enter|select|back|return|home|menu|exit|up|down|left|right|guide|info)(?: (?:button|key))? (?:on|of) TV(?:s remote)?|go (?P<b>back|home|left|right|up|down) on TV|(?:go to |open |show )?TVs? (?P<c>home|menu|guide|settings)(?: ?screen)?",
            r"|(?:turn|switch) (?:(?:on|off) )?(?:TVs (?P<s>subtitles)|the (?P<t>subtitles) (?:on|of) TV)(?: (?:on|off))?",
            r"|drücke? (?:die |auf )?(?P<d>ok|enter|zurück|home|menü)(?: ?taste)? (?:auf|am) TV",
            // (YouTube's button for that is the one chosen there: OK presses it.)
            r"|skip (?:the |this |that )?(?:ads?|commercials?) on TV|überspringe? (?:die )?werbung (?:auf|am) TV"
        ))
    });
    static OFF_IT: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:no more )?(?:the |my )?(?:music|sound) off TV|no more (?:music|sound|songs) (?:on|from|over|through) TV|(?:keine )?musik (?:mehr (?:auf|am|aus)|weg vom|runter vom) TV|(?:stop|end|close|hide|remove|cancel|clear)(?: (?:showing|mirroring|casting|streaming|sharing|playing|sending))?(?: .+?)? (?:on|onto|from|off|to) TV|take .+? off TV|get rid of .+? (?:on|from) TV|clear TVs?(?: screen)?|turn off (?:my|the) (?:screen|video|film|music|pictures?|clock|time|timer|countdown|sign|fireworks|slideshow) (?:on|from) TV",
            r"|(?:beende|stoppe?) .+? (?:wieder )?(?:vom|auf|am) TV|(?:nimm|hole?) .+? (?:(?:wieder )?(?:weg |runter )?vom TV(?: weg| runter| herunter)?|(?:auf|am) TV (?:weg|runter|herunter|aus))|mach .+? (?:(?:weg |runter )?vom TV(?: weg| runter| herunter)?|(?:auf|am) TV (?:weg|aus))"
        ))
    });
    static TURN: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:show (?:me |us )?|go to )?(?:the )?(?P<way>next|previous|last) (?:picture|photo|image) on TV|(?:zeige? )?(?:das )?(?P<weg>nächste|vorige|letzte) (?:bild|foto) (?:auf|am) TV"));
    static NO_CAST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop|end) (?:the )?(?:screen ?)?(?:mirroring|casting)(?: my screen)?$|^(?:beende|stoppe?) (?:die )?(?:bildschirm)?(?:übertragung|spiegelung)$"));

    // ("I'm going downstairs": he comes along.)
    static DOWN: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:im|i am|were|we are|ill be|well be)(?: now| just)?(?: (?:going|heading|coming|walking|off))?(?: back)? downstairs(?: now| again)?|(?:im|i am|were|we are)(?: now| just)? (?:(?:going|heading|walking|off) (?:in)?to|in|sitting in) (?:the|my) living room(?: now)?",
            r"|(?:ich|wir) (?:gehe?n?|bin|sind)(?: jetzt| mal| kurz)* (?:runter|nach unten|unten|ins wohnzimmer|im wohnzimmer)(?: jetzt)?|bin (?:jetzt |mal |kurz )?(?:unten|im wohnzimmer)"
        ))
    });
    // ("… on the TV" as "… on the screen", in the words of a sign or of the countdown.)
    static ON_IT: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)(?:^| )(?:on|onto|auf|am|im) {A_TV}(?P<after> |$)")));
    static KEY: LazyLock<Regex> = LazyLock::new(|| rule(r"(?P<key>pause|resume|unpause|continue|go on|carry on|stop) (?:(?:the (?:film|movie|video|show) |with (?:the|that) (?:film|movie|video|show) )?on )?TV|(?:pausiere?|halte?) TV(?: an)?"));
    // (Whose sound it is to be there. "Play the music through my TV" is no song of that name.)
    static MUSIC: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:(?:i|we) (?:want|wanna|would like|d like)(?: to)?(?: be able to)? |id like to |(?:can|could|may) i |lets |let me )?(?:play|put on|put|move|route|send|switch|bring|get|start|turn on)(?: me| us)? (?:(?:the|my|some|this|all) )*(?:(?:pc|computer)s? )?(?:music|songs?|sound|audio|musics sound)(?: (?:of|from) (?:my|the) (?:pc|computer))?(?: (?:out|over))? (?:(?:through|over|via|out of|from|on|onto|to|with) TV|in the living room|downstairs)",
            r"|(?:(?:the|my|some) )?music (?:(?:through|over|via|on|onto|to|from) TV|in the living room|downstairs)|play (?:the song |what |whats |whatever )(?:that |which )?(?:is |s )?playing(?: here| now| right now| at the moment)? (?:through|over|on) TV",
            r"|(?:die |meine |etwas )?musik (?:(?:über|auf|am|aus) TV|im wohnzimmer|unten)(?: an)?|(?:spiele?|mach|starte?)(?: mir| uns)? (?:(?:die|meine|etwas) )?musik (?:im wohnzimmer|unten)(?: an| ab)?",
            r"|(?:let|have|make) TV play (?:what|whatever) (?:(?:my|the) (?:pc|computer) (?:plays|is playing)|is playing(?: here| on my pc)?)|(?:let|have|make|i want|id like|i want to hear)(?: (?:the|my|some))? (?:(?:pc|computer)s? )?(?:music|song|sound|audio|musics sound)(?: (?:of|from) (?:my|the) (?:pc|computer))?(?: to)?(?: (?:play|come|sound|run|be))?(?: out)? (?:from|on|through|over|via|out of|of) TV",
            r"|(?:spiele?|lass|leg|schick)(?: (?:die|meine|den|das))? (?:musik|lied|ton)(?: (?:vom|von meinem|meines) (?:pc|computer|rechner)s?)? (?:über|aus|auf|durch|am|vom) TV(?: laufen| kommen| spielen| ab| abspielen)?"
        ))
    });
    static CONNECT: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:connect|pair)(?: yourself)? (?:to|with) TV|(?:verbinde? dich|kopple dich) mit TV"));
    static STATE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:is|are)(?: there)? (?:anything|something|(?:the |my |any )?(?:music|songs?))(?: of yours| of mine)?(?: still)?(?: playing| running)? (?:on|from|over) TV|(?:find|look for|search for) TV|(?:is|are you connected to|can you (?:see|find|reach)|do you (?:see|know)|did i leave|(?:can you )?(?:control|work|operate)) TV(?: (?:on|off|connected|there))?|(?:such|suche|findest du|siehst du) TV|ist TV (?:an|aus|verbunden)|(?:what|which)(?: kind of| sort of)? TV (?:do i have|is (?:it|that))|was für (?:einen |ein )?TV habe? ich"));
    let text = normalize_phrase(original);
    let text = text.trim();
    // ("What's on TV?" asks for the programme, "what's on the TV?" for what stands there.)
    static PROGRAMME: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:show|tell)(?: me| us)? )?(?:whats|what is)(?: playing| running)? on (?:tv|telly|television)$"));
    // What is to be seen there.
    static SHOWN: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:(?:show|tell)(?: me| us)? )?(?:whats|what is|what stands|(?:what|which) song is)(?: playing| running| standing)?(?: there)? on TV(?: now| right now| rn)?|what (?:are you|do you) show(?:ing)?(?: me| us)? on TV|what does TV show|was (?:läuft|ist|steht|zeigst du|zeigst du mir)(?: denn)?(?: da)?(?: gerade| jetzt)? auf TV(?: gerade| jetzt)?|was zeigt TV(?: gerade| jetzt)?"));
    let asks = if PROGRAMME.is_match(text) { None } else if SHOWN.is_match(text) { Some("shows") } else { STATE.is_match(text).then_some("status") };
    let asked = || asks.map(|action| json!({ "action": action }));
    // ("… without the cover", "… in the background": as it plays there anyway. "Hide the cover": the music goes on.)
    static UNSEEN: LazyLock<Regex> = LazyLock::new(|| re(r" (?:without (?:(?:the|a|any|showing|seeing|its|album|song|big|me) )*(?:cover|song|picture|it|this|that|anything|artwork|screen)|in the background|ohne (?:(?:das|ein|dass?) )*(?:album ?)?(?:cover|bild)|im hintergrund)$"));
    static NO_COVER: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:hide|remove|close|clear|take(?: away)?|turn off|get rid of) (?:(?:the|that|this|my|big|large|album|song|songs|music) )*(?:cover|artwork|album art)(?: (?:off|from|on) TV)?|(?:only|just)(?: play)? the (?:sound|music) (?:on|from|through|over) TV",
            r"|(?:nimm|mach|blende?|entferne?) (?:(?:das|dieses|große) )*(?:album ?)?cover(?: (?:vom|von|auf|am) TV)?(?: (?:weg|aus|runter|herunter|ab))?|nur (?:den|die) (?:ton|musik) (?:auf|über|am|vom) TV"
        ))
    });
    let heard = UNSEEN.replace(text, "");
    if NO_COVER.is_match(text) && (named(text) || crate::tv_show::kind() == "cover") {
        return Some(json!({ "action": "show", "what": "music", "cover": false }));
    }
    if MUSIC.is_match(&heard) {
        return Some(json!({ "action": "show", "what": "music" }));
    }
    // ("Play Thunderstruck over the TV": the sound alone; "on the TV" may be a video, `tv_show::watch`.)
    static SONG: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:(?:i|we) (?:want|wanna|would like|d like) to (?:play|hear) |id like to (?:play|hear) |(?:play|put on|start)(?: me| us)? )(?P<a>.+?) (?:through|over|via|out of) TV|(?:spiele?|lass)(?: mir| uns)? (?P<b>.+?) (?:über|durch|aus) TV(?: ab| laufen)?"));
    static SEEN: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:videos?|films?|movies?|clips?|screen|monitor|window|pictures?|photos?|slide ?show|bildschirm|fenster|bilder|fotos)\b"));
    if let Some(song) = SONG.captures(&heard).and_then(|c| c.name("a").or(c.name("b"))).filter(|song| !SEEN.is_match(song.as_str())) {
        return Some(json!({ "action": "show", "what": "music", "first": format!("play {}", song.as_str()) }));
    }
    // (It is there, and Sir wants it back.)
    static HOME: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:play|bring|put|move|send|switch|get) (?:(?:the|my) )?(?:music|sound|song)(?: back)? (?:(?:on|to|from|through|at) (?:the |my )?(?:pc|computer|headset|headphones|speakers?)|here|upstairs)(?: again)?|(?:spiele?|hol|bring) (?:die |meine )?musik (?:wieder )?(?:(?:am|auf dem|auf den|zum) (?:pc|computer|rechner)|hier|hoch)(?: ab| zurück)?"));
    if HOME.is_match(text) && (crate::tv_player::on() || crate::tv_show::stands()) {
        return Some(json!({ "action": "show", "what": "nothing" }));
    }
    // ("Bring them back to my PC": what stands there comes back here.)
    static TO_PC: LazyLock<Regex> = LazyLock::new(|| {
        rule(concat!(
            r"(?:move|bring|put|send|get|take|switch|show|pull|push)(?: me)? (?P<a>.+?)(?: back)?(?: (?:from|off) TV)?(?: back)? (?:(?:to|on|onto|over to) (?:(?:my|the|this) )?(?:pc|computer|desktop|laptop)|here|upstairs)(?: again)?",
            r"|(?:bring|hole?|schiebe?|verschiebe?|bewege?|packe?|mach|zeige?)(?: mir)? (?P<b>.+?)(?: (?:vom|von) TV)?(?: (?:wieder|zurück))* (?:(?:auf|an) (?:den|meinen) (?:pc|computer|rechner)|hierher)(?: zurück)?",
            r"|(?:move|get|pull|bring) (?P<c>.+?)(?: back)? (?:from|off) TV|(?:hole?|bring) (?P<d>.+?) (?:vom|von) TV (?:wieder|zurück)"
        ))
    });
    if let Some(what) = TO_PC.captures(text).and_then(|c| c.name("a").or(c.name("b")).or(c.name("c")).or(c.name("d"))).filter(|_| crate::tv_show::stands()) {
        // (A file goes "back to my desktop" too: it has to be what stands there.)
        let (what, back) = (what.as_str(), re(r"\b(?:back|zurück|wieder)\b").is_match(text));
        if is_it(what) || named(text) || crate::party_lyrics::on_tv() && crate::party_lyrics::named(what) || back && crate::own_windows::find(what).is_some() || crate::gui::far::meant(what).is_some_and(|(id, _)| crate::tv_show::view() == Some(id)) {
            return Some(json!({ "action": "show", "what": "nothing", "back": true }));
        }
    }
    if AS_APP.is_match(text) {
        return Some(json!({ "action": "app" }));
    }
    if THEIRS.is_match(text) {
        return Some(json!({ "action": "store" }));
    }
    // ("Open your app on the TV": he goes there, and it is his app that opens, where it stands.)
    static HIS_APP: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:open|start|launch) (?:yourself|jai|jay|(?:your(?: own)?|jais|the jai) app) (?:on|at) TV|(?:öffne|starte|mach) (?:dich|jai|deine app) (?:auf|am) TV(?: auf)?"));
    if HIS_APP.is_match(text) {
        return Some(json!({ "action": "talk", "on": true }));
    }
    // ("Connect to my TV": he goes there, and is introduced to it on the way.)
    if (COME.is_match(text) && !text.starts_with("go on on ")) || CONNECT.is_match(text) {
        return Some(json!({ "action": "talk", "on": true }));
    }
    if BACK.is_match(text) || GONE.is_match(text) || (HERE.is_match(text) && on_stage()) {
        return Some(json!({ "action": "talk", "on": false }));
    }
    // (Only where he knows a TV of Sir's: else it is told, not asked.)
    if known().is_some() && DOWN.is_match(text) {
        return Some(json!({ "action": "talk", "on": true, "ask": true }));
    }
    if let Some(c) = SAY.captures(text) {
        let words = ["a", "b", "c", "d", "e", "f", "g"].iter().find_map(|k| c.name(k))?.as_str();
        let words = crate::ways::as_said(original, words);
        let words = if c.name("f").or(c.name("g")).is_some() { format!("I wish you {words}") } else { words };
        let words = if c.name("dass").is_some() { crate::whatsapp_client::main_clause(&words) } else { words };
        return Some(json!({ "action": "say", "text": crate::tv_show::message(&words, VON_OBEN, FROM_UPSTAIRS) }));
    }
    if let Some(c) = BUTTON.captures(text) {
        let key = ["a", "b", "c", "d", "s", "t"].iter().find_map(|k| c.name(k)).map_or("ok".to_string(), |m| m.as_str().to_lowercase());
        return Some(json!({ "action": "press", "key": key }));
    }
    // ("Turn the TV on and play Thunderstruck": what he shows there wakes it.)
    if let Some(c) = ON_AND.captures(text) {
        let then = c.name("then").or(c.name("dann"))?.as_str();
        return command(&format!("{} {}", crate::ways::as_said(original, then), if c.name("dann").is_some() { "auf dem Fernseher" } else { "on the TV" }));
    }
    if let Some(c) = POWER.captures(text) {
        let on = ["a", "b", "c", "d", "e", "f"].iter().find_map(|k| c.name(k)).is_none_or(|m| matches!(m.as_str().to_lowercase().as_str(), "on" | "an" | "ein"));
        // ("The TV on?" is a question.)
        if original.trim_end().ends_with('?') && c.name("d").is_some_and(|m| m.end() == text.len()) {
            return Some(json!({ "action": "status" }));
        }
        return Some(json!({ "action": if on { "on" } else { "off" } }));
    }
    if let Some(c) = MUTE.captures(text) {
        let way = ["stumm", "ton", "sound", "turn", "last"].iter().find_map(|k| c.name(k));
        let on = c.name("un").is_none() && way.is_none_or(|m| matches!(m.as_str().to_lowercase().as_str(), "stumm" | "aus" | "ab" | "off"));
        return Some(json!({ "action": "mute", "on": on }));
    }
    if let Some(c) = LEVEL.captures(text) {
        let way = ["way", "first", "there", "weg", "too", "deaf", "zu", "hin", "es", "so", "allein", "her", "ton"].iter().find_map(|k| c.name(k)).map(|m| if matches!(m.as_str().to_lowercase().as_str(), "up" | "louder" | "higher" | "lauter" | "quiet" | "low" | "leise" | "i cant hear") { 1 } else { -1 });
        let n = ["n", "m", "k", "zahl", "q"].iter().find_map(|k| c.name(k)).and_then(|m| m.as_str().parse::<i64>().ok());
        // ("The TV" alone is no order. "Down to 10" is a figure, "down by 10" a step.)
        let step = text.contains(" by ") || text.contains(" um ");
        if c.name("how").is_some() {
            return Some(json!({ "action": "volume", "by": 0 }));
        }
        return match (way, n) {
            (Some(way), Some(n)) if step => Some(json!({ "action": "volume", "by": way * n })),
            (_, Some(n)) if !step => Some(json!({ "action": "volume", "to": n.min(100) })),
            (Some(way), None) => Some(json!({ "action": "volume", "by": way * 4 })),
            _ => None,
        };
    }
    let figure = |m: &str| crate::reminders::number(m).filter(|n| n.fract() == 0.0 && (0.0..10_000.0).contains(n)).map(|n| n as i64);
    if let Some(args) = by_its_name(text, &figure) {
        return Some(args);
    }
    if let Some(c) = CHANNEL.captures(text).filter(|_| NAMED.is_match(text)) {
        if let Some(m) = ["step", "way", "ways", "nach"].iter().find_map(|k| c.name(k)) {
            return Some(json!({ "action": "channel", "by": if matches!(m.as_str(), "next" | "up" | "nächster") { 1 } else { -1 } }));
        }
        return c.name("n").or(c.name("k")).and_then(|m| figure(m.as_str())).map(|n| json!({ "action": "channel", "to": n }));
    }
    if let Some(c) = SOURCE.captures(text).filter(|_| NAMED.is_match(text)) {
        return c.name("n").or(c.name("k")).and_then(|m| figure(m.as_str())).filter(|n| (1..=4).contains(n)).map(|n| json!({ "action": "source", "to": n }));
    }
    if EARS.is_match(text) {
        return Some(json!({ "action": "ears" }));
    }
    if FORGET.is_match(text) {
        return Some(json!({ "action": "forget" }));
    }
    if let Some(c) = TURN.captures(text) {
        let on = c.name("way").or(c.name("weg")).is_some_and(|m| matches!(m.as_str(), "next" | "nächste"));
        return Some(json!({ "action": "show", "what": "turn", "by": if on { 1 } else { -1 } }));
    }
    // ("No more …": his ear for orders takes a "no" in front for a filler.)
    static NO_MORE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^no more .{{2,40}}? on {A_TV}[.!]?$")));
    if NO_MORE.is_match(original.trim()) || OFF_IT.is_match(text) && (crate::tv_show::stands() || !KEY.is_match(text)) || NO_CAST.is_match(text) && crate::tv_show::stands() {
        return Some(json!({ "action": "show", "what": "nothing" }));
    }
    static SET_THERE: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:set|start)(?: (?:a|an|the|another))?(?: .+?)? timer .+? on TV|(?:stelle?|starte?)(?: (?:einen|den))?(?: .+?)? timer .+? (?:auf|am) TV"));
    if SET_THERE.is_match(text) {
        return Some(json!({ "action": "show", "what": "timer", "first": ON_IT.replace(original, "$after").trim() }));
    }
    if NAMED.is_match(text) {
        let screen = |s: &str| ON_IT.replace(s, " on the screen$after").trim().to_string();
        if let Some(sign) = crate::big_words::command(&screen(text), &screen(original)).filter(|sign| sign["text"].is_string()) {
            return Some(json!({ "action": "show", "what": "sign", "text": sign["text"], "alert": sign["alert"] == true }));
        }
        if let Some(year) = crate::fireworks::command(ON_IT.replace(text, " ").trim()).filter(|year| year["action"] != "end_show") {
            return Some(json!({ "action": "show", "what": year["action"] }));
        }
    }
    if LYRICS.is_match(text) {
        return Some(json!({ "action": "show", "what": "window", "of": "party lyrics" }));
    }
    if let Some(c) = OPEN.captures(text) {
        // ("Switch over to Netflix on the TV".)
        static TOWARDS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:back )?(?:over )?to "));
        let name = c.name("app").or(c.name("was"))?.as_str();
        let mut name = &name[TOWARDS.find(name).map_or(0, |m| m.end())..];
        // ("Put it up on the TV".)
        name = name.strip_suffix(" up").filter(|it| is_it(it)).unwrap_or(name);
        if ASKS.is_match(name) {
            return asked();
        }
        if let Some((called, _, _)) = app_named(name) {
            return Some(json!({ "action": "open", "app": called }));
        }
        let verb = c.name("verb").or(c.name("tu")).map_or("", |m| m.as_str());
        let moved = matches!(verb, "move" | "bring" | "switch" | "get" | "take" | "push" | "drag" | "transfer" | "shift" | "swipe" | "sling" | "fling" | "throw" | "send" | "schick" | "wirf" | "nimm")
            || ["verschieb", "schieb", "beweg", "pack", "hol"].iter().any(|v| verb.starts_with(v));
        if moved && NO_THING.is_match(name) {
            return None;
        }
        // ("Move it to my TV", with the party lyrics up here. "This window" is the one in front.)
        if is_it(name) && !["window", "fenster"].iter().any(|w| name.ends_with(w)) {
            name = if crate::party_lyrics::here() { "party lyrics" } else { "that" };
        }
        let mut args = crate::tv_show::asked(name, verb.starts_with("play") || matches!(verb, "watch" | "put on" | "start" | "launch" | "spiel" | "spiele" | "schau" | "lass" | "starte" | "mach"));
        if args["of"] == "party lyrics" {
            args["move"] = json!(moved);
            return Some(args);
        }
        // ("Stream my music to the TV": its sound. "Show my music" is its cover in large.)
        if matches!(verb, "stream" | "cast" | "share" | "mirror") && args["what"] == "music" && !name.contains("cover") {
            return Some(json!({ "action": "show", "what": "music" }));
        }
        // ("Put X on the TV": the window of that name, else a video.)
        if verb == "put" && args["what"] == "window" && !matches!(args["of"].as_str(), Some("screen" | "window")) {
            args["or"] = json!("watch");
        }
        // (What is moved leaves this PC, where it can.)
        if moved {
            args["move"] = json!(true);
        }
        return Some(args);
    }
    if let Some((called, _, _)) = APP.captures(text).and_then(|c| app_named(c.name("app").or(c.name("was"))?.as_str())) {
        return Some(json!({ "action": "open", "app": called }));
    }
    if let Some(c) = KEY.captures(text) {
        let key = c.name("key").map_or("pause".to_string(), |m| m.as_str().to_lowercase());
        return Some(json!({ "action": if matches!(key.as_str(), "resume" | "unpause" | "continue" | "go on" | "carry on") { "play" } else { "pause" } }));
    }
    if CONNECT.is_match(text) {
        return Some(json!({ "action": "connect" }));
    }
    asked()
}

/// Whether it is only pointed at.
fn is_it(name: &str) -> bool {
    crate::focus::is_pronoun(name) || matches!(name, "them" | "these" | "those" | "die" | "diese")
}

/// Whether a call only looks (the kit's question).
/// "Switch to ZDF", "schalt auf ProSieben", "ZDF is channel 2 on my TV", "what number is RTL on the TV?".
fn by_its_name(text: &str, figure: &dyn Fn(&str) -> Option<i64>) -> Option<Value> {
    const N: &str = r"(?:channel|number|nummer|programm(?:platz)?|sender|kanal|sendeplatz|platz)";
    // (What his answer to "Which number is ZDF?" begins with: "channel two", "it's on two".)
    const BEFORE: &str = r"(?:(?:its|it is|is|on|at|number|channel|nummer|kanal|programm|sender|platz|es ist|ist|auf|die|der|the) )*";
    static WAYS: LazyLock<[Regex; 4]> = LazyLock::new(|| {
        let names = format!("(?:{})", CHANNELS.iter().flat_map(|(name, said)| [regex::escape(name), said.to_string()]).collect::<Vec<_>>().join("|"));
        [
            rule(&format!(r"(?:(?:go|switch|change|turn|tune|zap|flip)(?: TV| it| (?:the )?channel)?(?: over| back)? (?:to|onto)|(?:put|turn|switch)(?: TV)? on|(?:(?:i want to|lets|let us|can we) )?(?:watch|see)|(?:schalte?|stelle?|geh|wechsle?)(?: TV)?(?: um| zurück)? (?:aufs?|zum?)(?: das| den)?|(?:schalte?|mache?)(?: mir)?) (?:(?:the )?{N} )?(?P<ch>{names})(?: {N})?(?: (?:um|an|ein|live))?(?: (?:(?:on|at|auf|an|am|im) )?TV)?(?:,? {N} {BEFORE}(?P<n>\w+))?")),
            rule(&format!(r"put (?P<ch>{names}) on(?: TV)?|TV (?:auf|to) (?P<ch2>{names})(?: (?:schalten|stellen|umschalten))?|(?P<ch3>{names}) (?:einschalten|anschalten|anmachen)")),
            rule(&format!(r"(?:(?:on|auf|an|am) TV,? )?(?P<ch>{names}) (?:is|has|ist|hat|liegt|läuft)(?: (?:on|at|auf|der|the|now|jetzt))* (?:(?P<loose>number|nummer|platz)|{N}) {BEFORE}(?P<n>\w+)(?: (?:on|at|auf|an|am) TV)?")),
            rule(&format!(r"(?:(?:what|which) {N}(?: (?:is|has|on TV is))|(?:auf )?(?:welche[rmsn]?|was für ein(?:e[rn]?)?) {N} (?:ist|hat|liegt)) (?P<ch>{names})(?: on)?(?: (?:on|at|auf|an|am) TV)?")),
        ]
    });
    let named = NAMED.is_match(text);
    // (Not told that the TV is meant, "RTL" is a channel only where he knows a TV.)
    if !named && !cfg!(test) && known().is_none() {
        return None;
    }
    // (Where no TV is named "HR" may be an office, Phoenix a city, "TLC" and "NDR" something to hear, "das Erste" the first
    // of some things.)
    static LOOSE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:go|put|turn|change|geh|mache?|(?:(?:i want to|lets|let us|can we) )?see)\b"));
    static ELSE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^(?:hr|br|welt|phoenix|tlc|[nwsm]dr|rbb|das (?:erste|zweite))$"));
    let loose = !named && LOOSE.is_match(text);
    let ch = |c: &regex::Captures| {
        let said = c.name("ch").or(c.name("ch2")).or(c.name("ch3"))?.as_str();
        (!loose || !ELSE.is_match(said)).then(|| channel_named(said))?
    };
    if let Some(c) = WAYS[0].captures(text).or_else(|| WAYS[1].captures(text)) {
        let mut args = json!({ "action": "channel", "name": ch(&c)? });
        if let Some(n) = c.name("n") {
            args["to"] = json!(figure(n.as_str())?);
        }
        return Some(args);
    }
    // ("RTL is number one": of the TV that is only where one is named.)
    if let Some(c) = WAYS[2].captures(text).filter(|c| named || c.name("loose").is_none()) {
        return Some(json!({ "action": "channel", "name": ch(&c)?, "to": figure(&c["n"])?, "only": "note" }));
    }
    if let Some(c) = WAYS[3].captures(text) {
        return Some(json!({ "action": "channel", "name": ch(&c)?, "only": "tell" }));
    }
    // ("Switch to Comedy on the TV": a name of his own.)
    static ANY: LazyLock<Regex> = LazyLock::new(|| rule(r"(?:go|switch|change|turn|schalte?|stelle?)(?: TV)? (?:to|auf|zu) (?P<ch>.+?)(?: (?:on|at|auf|an|am) TV)?"));
    let any = ANY.captures(text).filter(|_| named)?["ch"].to_lowercase();
    channels().into_iter().find(|(name, _)| name.to_lowercase() == any).map(|(name, _)| json!({ "action": "channel", "name": name }))
}

pub fn only_looks(args: &Value) -> bool {
    matches!(args["action"].as_str(), Some("status" | "shows" | "ears")) || args["action"] == "volume" && args["by"] == 0 || args["only"] == "tell"
}

pub fn definition() -> Value {
    json!({"type": "function", "function": {
        "name": TOOL,
        "description": "Sir's Samsung TV in the living room: J.A.I. talks from the TV (\"talk from the TV\", \"come back to the PC\"), turns the TV on or off, louder or quieter, mutes it, changes its channel or HDMI source, opens YouTube, Netflix or another app on the TV, shows the PC's screen, a window, music, pictures, a timer or the countdown on the TV, plays a video there, says something to whoever is downstairs, puts himself onto the TV as an app.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["talk", "on", "off", "volume", "mute", "open", "pause", "play", "channel", "source", "connect", "forget", "ears", "status", "shows", "show", "watch", "say", "app"]},
            "on": {"type": "boolean", "description": "for talk and mute: true = from the TV, muted"},
            "app": {"type": "string", "description": "YouTube, Netflix, Prime Video, Disney Plus, Spotify"},
            "what": {"type": "string", "enum": ["window", "music", "pictures", "sign", "timer", "clock", "new_year", "fireworks", "nothing"], "description": "for show"},
            "cover": {"type": "boolean", "description": "for music: the song's cover in large"},
            "of": {"type": "string", "description": "for show: screen, second monitor, or the program"},
            "topic": {"type": "string", "description": "for watch: the video"},
            "link": {"type": "string", "description": "for watch: its address"},
            "text": {"type": "string", "description": "for say and sign: the words"},
            "to": {"type": "integer", "description": "the volume (0 to 100), the channel or the HDMI number"},
            "name": {"type": "string", "description": "for channel: its name, such as ZDF or RTL"},
            "by": {"type": "integer", "description": "louder (4) or quieter (-4)"}
        }, "required": ["action"]}
    }})
}

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    if ctx.caller.guest().is_some() {
        return Err("The TV is Sir's to work.".into());
    }
    let vault = ctx.pim.config().vault();
    let on = args["on"].as_bool().unwrap_or(true);
    // (A channel by its name: the number it has on this TV Sir tells once.)
    let mut args = args.clone();
    if let Some(name) = args["name"].as_str().filter(|_| args["action"] == "channel").map(|name| channel_named(name).unwrap_or_else(|| name.to_string())) {
        let known = channels().into_iter().find(|(kept, _)| *kept == name).map(|(_, n)| n);
        match (args["to"].as_i64(), known, args["only"].as_str()) {
            (Some(n), ..) => number_is(&name, n)?,
            (None, Some(n), Some(_)) => {
                let line = format!("Number {n}, Sir.");
                return Ok(say(&line, &line));
            }
            (None, Some(n), None) => args["to"] = json!(n),
            (None, None, only) => {
                let order = if only.is_some() { format!("{name} is channel {{}} on the TV") } else { format!("switch the TV to {name}, channel {{}}") };
                return crate::missing::run(&json!({ "question": format!("Which number is {name} on your TV, Sir?"), "orders": [order], "tool": TOOL }));
            }
        }
        if args["only"] == "note" {
            let line = format!("{name} is number {}. Noted, Sir.", args["to"]);
            return Ok(say(&line, &line));
        }
    }
    let args = &args;
    let line = match args["action"].as_str().unwrap_or("") {
        "app" => return crate::tv_app::order(&vault, ctx.config.read(|c| c.satellite.port)).await,
        "store" => {
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": "press", "key": "home" }), terminate: None });
            "The TV installs its apps itself, Sir. Shall I open its home screen?".to_string()
        }
        // (Somebody may be watching there.)
        "talk" if on && args["ask"] == true && !on_stage() => {
            ctx.focus.note_offer(crate::focus::PendingOffer { tool: TOOL.into(), args: json!({ "action": "talk", "on": true }), terminate: None });
            "Shall I come along and talk from the TV, Sir?".to_string()
        }
        "talk" if on => {
            // (The music its own player has goes on from his page: a TV plays one of the two.)
            let (there, music) = (on_stage(), crate::tv_player::stop().await);
            let came = come(ctx, args).await?;
            if music {
                if let Err(e) = Box::pin(crate::tv_show::run(ctx, &json!({ "action": "show", "what": "music" }))).await {
                    info!("[TV] The music stays behind: {e}");
                }
            }
            match came {
                Some(instead) => return Ok(instead),
                None => if there { "I'm here already, Sir." } else { "I'm down here now, Sir." }.to_string(),
            }
        }
        // (His yes to the question above; the desktop asks for the password itself.)

        "let_in" => {
            crate::worldwide_tunnel::let_in(ctx.config.read(|c| c.satellite.port)).await?;
            let then = Some(args["then"].clone()).filter(|then| then["action"].is_string() && then["action"] != "let_in");
            return Box::pin(run(ctx, &then.unwrap_or_else(|| json!({ "action": "talk", "on": true })))).await;
        }
        "talk" => if go_home(ctx, false).await { "I'm back at the PC, Sir." } else { "I'm speaking at the PC, Sir." }.to_string(),
        "show" | "watch" | "say" => return crate::tv_show::run(ctx, args).await,
        // (A film or pictures of his stand there: they wait.)
        action @ ("pause" | "play") if crate::tv_show::stands() => {
            crate::tv_show::hold(action == "pause");
            "Done, Sir.".to_string()
        }
        "on" => match reach().await {
            Some((_, true)) => "Your TV is on already, Sir.".to_string(),
            _ => {
                awake(vault).await?;
                "Your TV is on, Sir.".to_string()
            }
        },
        "off" => match switch_off(vault).await? {
            true => "Your TV is off, Sir.".to_string(),
            false => "Your TV is off already, Sir.".to_string(),
        },
        "connect" => {
            // (The first time the TV asks Sir on its screen.)
            let tv = awake(vault).await?;
            remote(vault, &tv).await?;
            format!("I'm connected with your TV, Sir ({}).", tv.name)
        }
        // (A browser gives a page its microphone only when that came encrypted: his own certificate, which the TV asks about.)
        "ears" => {
            const ASKS: Duration = Duration::from_secs(90);
            let page = crate::satellite::pairing_url(&ctx.config);
            let safe = page.split("/satellite").next().filter(|page| page.starts_with("https:")).map(str::to_string);
            let key = lock(&STAGE).as_ref().filter(|stage| stage.sounds).map(|stage| stage.key.clone());
            match (safe, key) {
                (Some(safe), Some(key)) if crate::kit::get("tv", "ears") != Some(json!(false)) => {
                    // (He says so there first; then the page is away while the TV asks Sir, and he waits for it.)
                    tokio::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(8)).await;
                        if let Some(stage) = lock(&STAGE).as_mut().filter(|stage| stage.key == key) {
                            stage.told = std::time::Instant::now() + ASKS;
                        }
                        tell(&json!({ "go": format!("{safe}/tv/ear?k={key}") }));
                    });
                    "I'm asking your TV for a microphone, Sir. It may warn you of my page: the certificate is this PC's own.".to_string()
                }
                _ => NO_EARS.to_string(),
            }
        }
        "forget" => {
            leave();
            vault.clear_secret(VAULT_SERVICE, TOKEN);
            crate::kit::remove("tv", "pass");
            if crate::kit::remove("tv", "mine") { "I've forgotten your TV, Sir." } else { "I know no TV of yours, Sir." }.to_string()
        }
        "open" if app_named(args["app"].as_str().unwrap_or("")).is_none() => {
            return crate::tv_show::run(ctx, &crate::tv_show::asked(&args["app"].as_str().unwrap_or("").to_lowercase(), true)).await;
        }
        // ("shows": what is to be seen there; "status": whether it is on.)
        action @ ("status" | "shows") => {
            let there = crate::tv_show::standing();
            let music = crate::tv_player::on() || there.as_deref() == Some("your music");
            match reach().await {
                Some((_, true)) if action == "shows" && !music && there.is_some() => format!("On your TV, Sir: {}.", there.unwrap_or_default()),
                Some(_) if music => match crate::music::now_playing().await.filter(|p| p.playing && !p.title.is_empty()) {
                    Some(p) => format!("Your music is on the TV, Sir: {}{}.", p.title, if p.artist.is_empty() { String::new() } else { format!(" by {}", p.artist) }),
                    None => "The TV waits for your music, Sir.".to_string(),
                },
                Some((tv, true)) if action == "shows" => match apps_there(&tv).await.into_iter().find(|(_, front)| *front) {
                    Some((app, _)) => format!("{app} is open on your TV, Sir."),
                    None if on_stage() => "Only me, Sir.".to_string(),
                    None => "Nothing of mine, Sir, and no app I know.".to_string(),
                },
                Some((tv, true)) if on_stage() => format!("I'm speaking from your TV, Sir ({}).", tv.name),
                Some((tv, true)) => format!("Your TV is on, Sir ({}).", tv.name),
                Some((tv, false)) => format!("Your TV is asleep, Sir ({}).", tv.name),
                None if known().is_some() => "Your TV is off, Sir.".to_string(),
                None => return Err(NOT_THERE.into()),
            }
        }
        action => {
            // (An app to be opened there wakes it.)
            let tv = if action == "open" { awake(vault).await? } else { switched_on().await? };
            match action {
                "open" => launch(&tv, args["app"].as_str().unwrap_or("")).await?,
                "volume" => volume(vault, &tv, args["by"].as_i64().unwrap_or(4), args["to"].as_i64()).await?,
                "press" => {
                    press(vault, &tv, &[key_of(args["key"].as_str().unwrap_or("")).unwrap_or("KEY_ENTER")]).await?;
                    "Done, Sir.".to_string()
                }
                "mute" => {
                    if sound(&tv, "SetMute", &format!("<DesiredMute>{}</DesiredMute>", u8::from(on))).await.is_err() {
                        press(vault, &tv, &["KEY_MUTE"]).await?;
                    }
                    // ("Mute it for a minute": its sound comes back by itself, unless it was muted or unmuted since.)
                    static TURN: AtomicU64 = AtomicU64::new(0);
                    let turn = TURN.fetch_add(1, Ordering::AcqRel) + 1;
                    if let Some(secs) = args["seconds"].as_u64().filter(|_| on) {
                        let tv = tv.clone();
                        tokio::spawn(async move {
                            tokio::time::sleep(Duration::from_secs(secs)).await;
                            if TURN.load(Ordering::Acquire) == turn {
                                let _ = sound(&tv, "SetMute", "<DesiredMute>0</DesiredMute>").await;
                            }
                        });
                    }
                    if on { "The TV is muted, Sir." } else { "The TV has its sound back, Sir." }.to_string()
                }
                "pause" | "play" => {
                    press(vault, &tv, &[if action == "pause" { "KEY_PAUSE" } else { "KEY_PLAY" }]).await?;
                    "Done, Sir.".to_string()
                }
                "channel" => {
                    let to = args["to"].as_i64().filter(|n| (0..10_000).contains(n));
                    to_channel(vault, &tv, to, args["by"].as_i64().unwrap_or(1)).await?;
                    match (args["name"].as_str(), to) {
                        (Some(name), _) => format!("{name}, Sir."),
                        (None, Some(n)) => format!("Channel {n}, Sir."),
                        (None, None) => "Done, Sir.".to_string(),
                    }
                }
                "source" => {
                    let n = args["to"].as_i64().unwrap_or(1).clamp(1, 4);
                    press(vault, &tv, &[format!("KEY_HDMI{n}").as_str()]).await?;
                    format!("HDMI {n}, Sir.")
                }
                other => return Err(format!("unknown action '{other}'")),
            }
        }
    };
    Ok(say(&line, &line))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const ITSELF: &str = r#"{"device":{"OS":"Tizen","PowerState":"on","TokenAuthSupport":"true","developerIP":"127.0.0.1","developerMode":"1","modelName":"UE55TEST","name":"[TV] Samsung 7 Series (55)","type":"Samsung SmartTV","wifiMac":"aa:bb:cc:01:02:03"},"name":"[TV] Samsung 7 Series (55)","type":"Samsung SmartTV","version":"2.0.25"}"#;

    #[test]
    fn orders_about_the_tv_are_known() {
        let _one = crate::kit::test_lock();
        for (said, asked) in [
            ("Talk from the TV", json!({"action": "talk", "on": true})),
            ("Open your app on the TV", json!({"action": "talk", "on": true})),
            ("Öffne deine App auf dem Fernseher", json!({"action": "talk", "on": true})),
            ("Put yourself on my TV as an app", json!({"action": "app"})),
            ("Installier dich auf meinem Fernseher", json!({"action": "app"})),
            ("Speak to me through my TV downstairs", json!({"action": "talk", "on": true})),
            ("Go over to the Samsung TV", json!({"action": "talk", "on": true})),
            ("Switch to the TV in the living room", json!({"action": "talk", "on": true})),
            ("Show yourself on the TV", json!({"action": "talk", "on": true})),
            ("Sprich über den Fernseher", json!({"action": "talk", "on": true})),
            ("Rede vom Fernseher aus", json!({"action": "talk", "on": true})),
            ("Komm runter zum Fernseher", json!({"action": "talk", "on": true})),
            ("Stop talking from the TV", json!({"action": "talk", "on": false})),
            ("Come back to the PC", json!({"action": "talk", "on": false})),
            ("Leave the TV", json!({"action": "talk", "on": false})),
            ("Sprich wieder am PC", json!({"action": "talk", "on": false})),
            ("Turn on the TV", json!({"action": "on"})),
            ("Turn the TV off", json!({"action": "off"})),
            ("Mach den Fernseher aus", json!({"action": "off"})),
            ("Schalte den Fernseher ein", json!({"action": "on"})),
            ("Turn the TV down", json!({"action": "volume", "by": -4})),
            ("Turn up the TV", json!({"action": "volume", "by": 4})),
            ("Make the TV a bit louder", json!({"action": "volume", "by": 4})),
            ("Set the TV volume to 20", json!({"action": "volume", "to": 20})),
            ("Turn the TV down to 10 percent", json!({"action": "volume", "to": 10})),
            ("Turn the TV up by 6", json!({"action": "volume", "by": 6})),
            ("Mach den Fernseher leiser", json!({"action": "volume", "by": -4})),
            ("Stell den Fernseher auf 15", json!({"action": "volume", "to": 15})),
            ("Mute the TV", json!({"action": "mute", "on": true})),
            ("Unmute the TV", json!({"action": "mute", "on": false})),
            ("Mach den Ton am Fernseher aus", json!({"action": "mute", "on": true})),
            ("Turn the sound on the TV back on", json!({"action": "mute", "on": false})),
            ("Turn off the sound on the TV", json!({"action": "mute", "on": true})),
            ("Skip the ad on the TV", json!({"action": "press", "key": "ok"})),
            ("Wish everyone downstairs a happy new year", json!({"action": "say", "text": "A message from upstairs: I wish you a happy new year."})),
            ("Wish my family a happy new year on the TV", json!({"action": "say", "text": "A message from upstairs: I wish you a happy new year."})),
            ("Turn the TV on and show my screen", json!({"action": "show", "what": "window", "of": "screen"})),
            ("Open YouTube on the TV", json!({"action": "open", "app": "YouTube"})),
            ("Put Netflix on the TV", json!({"action": "open", "app": "Netflix"})),
            ("Starte Disney Plus auf dem Fernseher", json!({"action": "open", "app": "Disney Plus"})),
            ("Pause the TV", json!({"action": "pause"})),
            ("Is the TV on?", json!({"action": "status"})),
            ("TV aus", json!({"action": "off"})),
            ("Connect to my TV", json!({"action": "talk", "on": true})),
            ("Disconnect from my TV", json!({"action": "talk", "on": false})),
            ("Close your TV view", json!({"action": "talk", "on": false})),
            ("Play the music through my TV", json!({"action": "show", "what": "music"})),
            ("Play my PC's sound on the TV", json!({"action": "show", "what": "music"})),
            ("Put the sound of my PC on the TV", json!({"action": "show", "what": "music"})),
            ("Let the TV play what my PC plays", json!({"action": "show", "what": "music"})),
            ("Spiel den Ton vom PC auf dem Fernseher ab", json!({"action": "show", "what": "music"})),
            ("Play my music on the TV", json!({"action": "show", "what": "music"})),
            ("Play my music on the TV without the cover", json!({"action": "show", "what": "music"})),
            ("Play my music on the TV without showing it", json!({"action": "show", "what": "music"})),
            ("Play the music on my TV in the background", json!({"action": "show", "what": "music"})),
            ("Take the cover off the TV", json!({"action": "show", "what": "music", "cover": false})),
            ("Hide the album cover on the TV", json!({"action": "show", "what": "music", "cover": false})),
            ("Just play the music on the TV", json!({"action": "show", "what": "music", "cover": false})),
            ("Spiel meine Musik auf dem Fernseher ohne das Cover", json!({"action": "show", "what": "music"})),
            ("Show the cover on the TV", json!({"action": "show", "what": "music", "cover": true})),
            ("Show the album cover on my TV", json!({"action": "show", "what": "music", "cover": true})),
            ("Show my music on the TV", json!({"action": "show", "what": "music", "cover": true})),
            ("Zeig das Cover auf dem Fernseher", json!({"action": "show", "what": "music", "cover": true})),
            ("Let the music come from the TV", json!({"action": "show", "what": "music"})),
            ("Spiel die Musik über den Fernseher", json!({"action": "show", "what": "music"})),
            ("Find my Samsung TV", json!({"action": "status"})),
            ("Verbinde dich mit meinem Fernseher", json!({"action": "talk", "on": true})),
            ("Talk to me through the living room TV", json!({"action": "talk", "on": true})),
            ("Come downstairs", json!({"action": "talk", "on": true})),
            ("Komm ins Wohnzimmer", json!({"action": "talk", "on": true})),
            ("Turn on the living room TV", json!({"action": "on"})),
            ("I want to watch TV", json!({"action": "on"})),
            ("Fernseher lauter", json!({"action": "volume", "by": 4})),
            ("Turn the volume of the TV up", json!({"action": "volume", "by": 4})),
            ("Turn down the volume on the TV", json!({"action": "volume", "by": -4})),
            ("Set the volume of the TV to 15", json!({"action": "volume", "to": 15})),
            ("The TV is too loud", json!({"action": "volume", "by": -4})),
            ("I can't hear the TV", json!({"action": "volume", "by": 4})),
            ("Der Fernseher ist zu leise", json!({"action": "volume", "by": 4})),
            ("Next channel on the TV", json!({"action": "channel", "by": 1})),
            ("Go to channel five on the TV", json!({"action": "channel", "to": 5})),
            ("Switch to ZDF on the TV", json!({"action": "channel", "name": "ZDF"})),
            ("Switch to ZDF", json!({"action": "channel", "name": "ZDF"})),
            ("Schalt auf ProSieben", json!({"action": "channel", "name": "ProSieben"})),
            ("Schalte den Fernseher auf RTL 2", json!({"action": "channel", "name": "RTL ZWEI"})),
            ("Put ZDF on", json!({"action": "channel", "name": "ZDF"})),
            ("Switch it to ZDF", json!({"action": "channel", "name": "ZDF"})),
            ("Change channel to RTL", json!({"action": "channel", "name": "RTL"})),
            ("Let's watch ZDF", json!({"action": "channel", "name": "ZDF"})),
            ("Schalt auf das Zweite", json!({"action": "channel", "name": "ZDF"})),
            ("ZDF einschalten", json!({"action": "channel", "name": "ZDF"})),
            ("Switch to Phoenix", json!({"action": "channel", "name": "phoenix"})),
            ("Switch the TV to ZDF, channel number two", json!({"action": "channel", "name": "ZDF", "to": 2})),
            ("VOX is channel channel two on the TV", json!({"action": "channel", "name": "VOX", "to": 2, "only": "note"})),
            ("VOX is channel it's on seven on the TV", json!({"action": "channel", "name": "VOX", "to": 7, "only": "note"})),
            ("Put on Sat 1 on the TV", json!({"action": "channel", "name": "SAT.1"})),
            ("I want to watch ARD", json!({"action": "channel", "name": "Das Erste"})),
            ("Mach RTL an", json!({"action": "channel", "name": "RTL"})),
            ("Switch the TV to ZDF, channel two", json!({"action": "channel", "name": "ZDF", "to": 2})),
            ("ZDF is channel 2 on my TV", json!({"action": "channel", "name": "ZDF", "to": 2, "only": "note"})),
            ("RTL ist auf Programm vier", json!({"action": "channel", "name": "RTL", "to": 4, "only": "note"})),
            ("What number is VOX on the TV?", json!({"action": "channel", "name": "VOX", "only": "tell"})),
            ("Open the ZDF Mediathek on the TV", json!({"action": "open", "app": "ZDF Mediathek"})),
            ("Schalte den Fernseher auf Kanal 12", json!({"action": "channel", "to": 12})),
            ("Switch the TV to HDMI 2", json!({"action": "source", "to": 2})),
            ("Go to HDMI one on the TV", json!({"action": "source", "to": 1})),
            ("Listen through the TV", json!({"action": "ears"})),
            ("Does my TV have a microphone?", json!({"action": "ears"})),
            ("Forget my TV", json!({"action": "forget"})),
            ("Put the TV on", json!({"action": "on"})),
            ("How loud is the TV?", json!({"action": "volume", "by": 0})),
            ("Can you control my TV?", json!({"action": "status"})),
            ("Cast this to my TV", json!({"action": "watch", "this": true})),
            ("Show my screen on the TV", json!({"action": "show", "what": "window", "of": "screen"})),
            ("Mirror my PC to the TV", json!({"action": "show", "what": "window", "of": "screen"})),
            ("Zeig meinen Bildschirm auf dem Fernseher", json!({"action": "show", "what": "window", "of": "screen"})),
            ("Show Discord on the TV", json!({"action": "show", "what": "window", "of": "discord"})),
            ("Put the party lyrics on the TV", json!({"action": "show", "what": "window", "of": "party lyrics", "move": false})),
            ("Start the party lyrics on the TV", json!({"action": "show", "what": "window", "of": "party lyrics", "move": false})),
            ("Switch on the party lyrics on the TV", json!({"action": "show", "what": "window", "of": "party lyrics", "move": false})),
            ("Party lyrics on the TV", json!({"action": "show", "what": "window", "of": "party lyrics"})),
            ("I want the party lyrics on my TV", json!({"action": "show", "what": "window", "of": "party lyrics"})),
            ("Move the party lyrics on my TV", json!({"action": "show", "what": "window", "of": "party lyrics", "move": true})),
            ("Can you move the party lyrics over to my TV?", json!({"action": "show", "what": "window", "of": "party lyrics", "move": true})),
            ("Schieb die Party Lyrics rüber auf den Fernseher", json!({"action": "show", "what": "window", "of": "party lyrics", "move": true})),
            ("Move the Earth to my TV", json!({"action": "show", "what": "window", "of": "earth", "move": true})),
            ("Move Discord to the TV", json!({"action": "show", "what": "window", "of": "discord", "move": true})),
            ("Move this window to my TV", json!({"action": "show", "what": "window", "of": "window", "move": true})),
            ("Send a video about black holes to the TV", json!({"action": "watch", "topic": "black holes", "own": false, "move": true})),
            ("Switch over to Netflix on the TV", json!({"action": "open", "app": "Netflix"})),
            ("Set a timer for ten minutes on the TV", json!({"action": "show", "what": "timer", "first": "Set a timer for ten minutes"})),
            ("Turn the TV's subtitles on", json!({"action": "press", "key": "subtitles"})),
            ("Continue on the TV", json!({"action": "play"})),
            ("Go on on the TV", json!({"action": "play"})),
            ("Go on the TV", json!({"action": "talk", "on": true})),
            ("Start the countdown on the TV", json!({"action": "show", "what": if crate::fireworks::last_day(chrono::Local::now().date_naive()) { "new_year" } else { "countdown" }})),
            ("Share my screen with the TV", json!({"action": "show", "what": "window", "of": "screen"})),
            ("Turn on fireworks on the TV", json!({"action": "show", "what": "fireworks"})),
            ("Sag unten Bescheid, dass das Essen fertig ist", json!({"action": "say", "text": "Das Essen ist fertig."})),
            ("Put this video on the TV", json!({"action": "watch", "this": true, "video": true})),
            ("Play Thunderstruck on the TV", json!({"action": "watch", "topic": "thunderstruck", "own": true})),
            ("Play Thunderstruck over the TV", json!({"action": "show", "what": "music", "first": "play thunderstruck"})),
            ("Spiel Back in Black über den Fernseher ab", json!({"action": "show", "what": "music", "first": "play back in black"})),
            ("I want to play my music over the TV", json!({"action": "show", "what": "music"})),
            ("I want to be able to listen to music on my TV", json!({"action": "show", "what": "music"})),
            ("I want to listen to my PC on the TV", json!({"action": "show", "what": "music"})),
            ("I want to hear you on my TV", json!({"action": "talk", "on": true})),
            ("Ich will dich auf dem Fernseher hören", json!({"action": "talk", "on": true})),
            ("I want to listen to You Belong With Me on the TV", json!({"action": "show", "what": "music", "first": "play you belong with me"})),
            ("Let me listen to jazz on my TV", json!({"action": "show", "what": "music", "first": "play jazz"})),
            ("I want to listen to Let It Be on my TV", json!({"action": "show", "what": "music", "first": "play let it be"})),
            ("I want to listen to it on the TV", json!({"action": "watch", "this": true})),
            ("Ich möchte Rammstein auf dem Fernseher hören", json!({"action": "show", "what": "music", "first": "play rammstein"})),
            ("Kann ich meine Musik auf dem Fernseher hören", json!({"action": "show", "what": "music"})),
            ("Put on some music downstairs", json!({"action": "show", "what": "music"})),
            ("Stream my music to the TV", json!({"action": "show", "what": "music"})),
            ("Cast the cover to the TV", json!({"action": "show", "what": "music", "cover": true})),
            ("I want to hear the news on the TV", json!({"action": "watch", "own": true, "topic": "the news"})),
            ("Let me listen to my music on the TV without seeing it", json!({"action": "show", "what": "music"})),
            ("Ich will meine Musik über den Fernseher hören", json!({"action": "show", "what": "music"})),
            ("I want to be able to play my music over the TV", json!({"action": "show", "what": "music"})),
            ("Play some music in the living room", json!({"action": "show", "what": "music"})),
            ("Music on the TV, please", json!({"action": "show", "what": "music"})),
            ("Musik im Wohnzimmer", json!({"action": "show", "what": "music"})),
            ("Turn on the TV and play my music on it", json!({"action": "show", "what": "music"})),
            ("No more music on the TV", json!({"action": "show", "what": "nothing"})),
            ("Is my music still on the TV?", json!({"action": "status"})),
            ("What's playing on the TV?", json!({"action": "shows"})),
            ("What is on the TV?", json!({"action": "shows"})),
            ("What's on my TV right now?", json!({"action": "shows"})),
            ("What are you showing on the TV?", json!({"action": "shows"})),
            ("What does the TV show?", json!({"action": "shows"})),
            ("Was läuft gerade auf dem Fernseher?", json!({"action": "shows"})),
            ("Was zeigt der Fernseher?", json!({"action": "shows"})),
            ("Spiel Thunderstruck auf dem Fernseher", json!({"action": "watch", "topic": "thunderstruck", "own": true})),
            ("Play a video about black holes on the TV", json!({"action": "watch", "topic": "black holes", "own": false})),
            ("Show my holiday pictures on the TV", json!({"action": "show", "what": "pictures", "of": "", "query": "holiday"})),
            ("Next picture on the TV", json!({"action": "show", "what": "turn", "by": 1})),
            ("Count down to New Year on the TV", json!({"action": "show", "what": "new_year"})),
            ("Show the New Year's countdown on the TV", json!({"action": "show", "what": "new_year"})),
            ("Show fireworks on the TV", json!({"action": "show", "what": "fireworks"})),
            ("Put the timer on the TV", json!({"action": "show", "what": "timer", "of": ""})),
            ("Show the time on the TV", json!({"action": "show", "what": "clock"})),
            ("Put happy birthday Max on the TV", json!({"action": "show", "what": "sign", "text": "happy birthday Max", "alert": false})),
            ("Write dinner is ready on the TV", json!({"action": "show", "what": "sign", "text": "dinner is ready", "alert": false})),
            ("Say on the TV that dinner is ready", json!({"action": "say", "text": "Dinner is ready."})),
            ("Say dinner is ready on the TV", json!({"action": "say", "text": "Dinner is ready."})),
            ("Tell them downstairs that I'm coming", json!({"action": "say", "text": "A message from upstairs: I'm coming."})),
            ("Sag auf dem Fernseher, dass das Essen fertig ist", json!({"action": "say", "text": "Das Essen ist fertig."})),
            ("Press OK on the TV", json!({"action": "press", "key": "ok"})),
            ("Go back on the TV", json!({"action": "press", "key": "back"})),
            ("Go to the TV's home screen", json!({"action": "press", "key": "home"})),
            ("Stop my screen on the TV", json!({"action": "show", "what": "nothing"})),
            ("Take that off the TV", json!({"action": "show", "what": "nothing"})),
            ("Close YouTube on the TV", json!({"action": "show", "what": "nothing"})),
            ("Get rid of the clock on the TV", json!({"action": "show", "what": "nothing"})),
            ("Move them to the TV", json!({"action": "watch", "this": true, "move": true})),
            ("Hol die Nachrichten auf den Fernseher", json!({"action": "show", "what": "window", "of": "nachrichten", "move": true})),
            ("Mach Netflix auf dem Fernseher an", json!({"action": "open", "app": "Netflix"})),
            ("Mach Netflix auf dem Fernseher", json!({"action": "open", "app": "Netflix"})),
            ("Open the Netflix app on my TV", json!({"action": "open", "app": "Netflix"})),
            ("Open the arte Mediathek on the TV", json!({"action": "open", "app": "ARTE"})),
            ("Open the ZDF media library on the TV", json!({"action": "open", "app": "ZDF Mediathek"})),
            ("Öffne die ARD Mediathek auf dem Fernseher", json!({"action": "open", "app": "ARD Mediathek"})),
            ("Pull up Disney Plus on the TV", json!({"action": "open", "app": "Disney Plus"})),
            ("Go to Netflix on the TV", json!({"action": "open", "app": "Netflix"})),
            ("YouTube on the TV, please", json!({"action": "open", "app": "YouTube"})),
            ("Schalt Netflix auf dem Fernseher ein", json!({"action": "open", "app": "Netflix"})),
            ("Netflix auf dem Fernseher anmachen", json!({"action": "open", "app": "Netflix"})),
            ("Turn the volume up on the TV", json!({"action": "volume", "by": 4})),
            ("Volume down on the TV", json!({"action": "volume", "by": -4})),
            ("Make it louder on the TV", json!({"action": "volume", "by": 4})),
            ("Mach den Ton am Fernseher leiser", json!({"action": "volume", "by": -4})),
            ("Mach es lauter am Fernseher", json!({"action": "volume", "by": 4})),
            ("Shut off the TV", json!({"action": "off"})),
            ("Shut the TV down", json!({"action": "off"})),
            ("Fernseher ausschalten", json!({"action": "off"})),
            ("Kannst du den Fernseher ausmachen?", json!({"action": "off"})),
            ("Fernseher einschalten", json!({"action": "on"})),
            ("Show me what is on the TV", json!({"action": "shows"})),
            ("The TV on?", json!({"action": "status"})),
            ("Der Fernseher an?", json!({"action": "status"})),
            ("Kannst du den Fernseher anmachen?", json!({"action": "on"})),
            ("Watch TV", json!({"action": "on"})),
            ("Put it up on the TV", json!({"action": "watch", "this": true})),
            ("Turn it up on the TV", json!({"action": "volume", "by": 4})),
            ("Make it louder on the TV", json!({"action": "volume", "by": 4})),
            ("Mach das Bild auf dem Fernseher weg", json!({"action": "show", "what": "nothing"})),
            ("Put on my holiday pictures on the TV", json!({"action": "show", "what": "pictures", "of": "", "query": "holiday"})),
            ("Nimm das vom Fernseher runter", json!({"action": "show", "what": "nothing"})),
            ("Did I leave the TV on?", json!({"action": "status"})),
            ("Install Netflix on my TV", json!({"action": "store"})),
            ("Lade Disney Plus auf den Fernseher", json!({"action": "store"})),
            ("Install your app on my TV", json!({"action": "app"})),
            ("What TV do I have?", json!({"action": "status"})),
            ("Play some music on the TV", json!({"action": "show", "what": "music"})),
        ] {
            assert_eq!(command(said), Some(asked), "{said}");
        }
        for not_his in [
            "Turn the music down", "Talk to Max", "Turn it down", "Open YouTube", "I'm watching TV", "What's on TV tonight?", "What's on TV?", "Show me what is on TV", "Watch the TV!", "Set it down on the TV", "Was läuft heute im Fernsehen?", "Buy a new TV", "How much is a Samsung TV?", "The TV",
            "Show my screen", "Say dinner is ready", "Tell Max I'm late", "Press OK", "Go back", "Take that off", "I'm going downstairs", "Count down to New Year", "Next picture", "Close YouTube", "What time is it on TV?", "Show me what's on TV",
            "Next channel", "Go to channel five", "Come back upstairs", "I'm upstairs", "Come down", "What did they show on TV?", "I want to watch YouTube", "Set the volume to 15", "I can't hear you", "It's too loud", "Listen to this song", "Switch to HDMI 2",
            "Come back", "Talk louder", "Show me pictures of TVs", "Open the TV cabinet", "Put a photo on the TV stand", "Go to YouTube", "Switch to the other monitor", "Move the party lyrics to my second monitor", "Take me to the TV", "Switch the audio output to the TV", "Move the photos from downloads to my desktop", "Remind me to turn the TV off", "Talk here",
        ] {
            assert_eq!(command(not_his), None, "{not_his}");
        }
    }

    /// The TV that takes no address from afar: his page lets it in while he is awaited there, and OK on the dark page
    /// calls him with the pass that TV was given. Nobody else in the house gets either.
    #[tokio::test]
    async fn his_page_opens_for_the_known_tv_and_calls_him_only_with_its_pass() {
        let _one = crate::kit::test_lock();
        let (his, other): (IpAddr, IpAddr) = ("192.0.2.7".parse().unwrap(), "192.0.2.8".parse().unwrap());
        let door = |from| door(from, None);
        assert!(door(his).is_none(), "no TV is known yet");
        crate::kit::put("tv", "mine", &json!(Tv { name: "TV".into(), ip: "192.0.2.7".into(), ..Tv::default() })).unwrap();
        assert!(door(other).is_none());
        assert!(door(his).is_some_and(|page| !page.contains("url=/tv?k=")), "he is not awaited: the dark page");
        assert!(called(his, "").is_none() && called(his, "guessed").is_none(), "no pass was given yet");
        let page = page();
        let pass = crate::kit::get("tv", "pass").and_then(|pass| pass.as_str().map(str::to_string)).unwrap();
        assert!(page.contains(&pass) && !page.contains("__JAI_PASS__") && page.contains("function JaiCore"), "its browser keeps the pass, and draws him");
        assert!(called(other, &pass).is_none() && called(his, "guessed").is_none() && COMINGS.load(Ordering::Relaxed) == 0);
        let key = called(his, &pass).unwrap();
        assert!(holds(&key) && !on_stage(), "awaited: he speaks there once the page sounds");
        assert!(door(his).is_some_and(|page| page.contains(&format!("url=/tv?k={key}"))) && door(other).is_none());
        leave();
        assert!(!holds(&key) && door(his).is_some_and(|page| !page.contains("url=/tv?k=")));
    }

    #[test]
    fn a_tv_tells_its_name_and_whether_it_is_on() {
        let v: Value = serde_json::from_str(ITSELF).unwrap();
        let (tv, on) = read("192.168.1.50", &v).unwrap();
        assert_eq!((tv.name.as_str(), tv.model.as_str(), tv.asks, on), ("Samsung 7 Series (55)", "UE55TEST", true, true));
        assert_eq!((tv.at(ABOUT).as_str(), Tv { ip: "127.0.0.1:9".into(), ..tv.clone() }.at(REMOTE).as_str()), ("192.168.1.50:8001", "127.0.0.1:9"));
        let mut asleep = v.clone();
        asleep["device"]["PowerState"] = json!("standby");
        assert_eq!(read("192.168.1.50", &asleep).map(|(_, on)| on), Some(false));
        // (An older one says nothing of its power: it answers only while it is on.)
        asleep["device"].as_object_mut().unwrap().remove("PowerState");
        assert_eq!(read("192.168.1.50", &asleep).map(|(_, on)| on), Some(true));
        for other in [json!({}), json!({"device": {"type": "Chromecast"}, "type": "Speaker"})] {
            assert_eq!(read("192.168.1.51", &other), None);
        }
        let packet = waking_packet(&tv.mac).unwrap();
        assert_eq!((packet.len(), &packet[..8], &packet[96..]), (102, &[255, 255, 255, 255, 255, 255, 0xAA, 0xBB][..], &[0xAA, 0xBB, 0xCC, 1, 2, 3][..]));
        assert!(waking_packet("none").is_none() && waking_packet("").is_none());
    }

    /// A pretended TV: it tells of itself, takes a volume (or no figure at all), has YouTube and no other app (in a trial
    /// some more), goes off and on by its key, and gives a token to whoever comes near its remote. What it was asked and
    /// told stands in the list.
    async fn pretended(figures: bool) -> (Tv, Arc<Mutex<Vec<String>>>) {
        let door = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tv = Tv { ip: door.local_addr().unwrap().to_string(), asks: true, ..Tv::default() };
        let told = Arc::new(Mutex::new(Vec::new()));
        let list = told.clone();
        tokio::spawn(async move {
            while let Ok((mut tcp, _)) = door.accept().await {
                let list = list.clone();
                tokio::spawn(async move {
                    let mut head = [0u8; 2048];
                    let n = tcp.peek(&mut head).await.unwrap_or(0);
                    let first = String::from_utf8_lossy(&head[..n]).lines().next().unwrap_or("").to_string();
                    // (Its developer port: it takes an app of his, `tv_app`.)
                    if head.starts_with(b"CNXN") {
                        let (asked, app) = crate::tv_app::tests::a_tv(tcp).await;
                        lock(&list).extend(asked);
                        if let Ok(file) = std::env::var("JAI_PRETEND_TV") {
                            let _ = std::fs::write(format!("{file}.wgt"), app);
                        }
                        return;
                    }
                    lock(&list).push(first.clone());
                    if first.contains("/channels/") {
                        let (_, mut reader, writer) = crate::ws_client::accept(tcp).await.unwrap();
                        writer.send_text(r#"{"event":"ms.channel.connect","data":{"token":"12345678"}}"#).await.unwrap();
                        while let Ok(Message::Text(said)) = reader.recv().await {
                            lock(&list).push(said);
                        }
                        return;
                    }
                    let mut asked = Vec::new();
                    let mut some = [0u8; 4096];
                    while let Ok(Ok(n @ 1..)) = tokio::time::timeout(Duration::from_millis(120), tcp.read(&mut some)).await {
                        asked.extend_from_slice(&some[..n]);
                    }
                    let asked = String::from_utf8_lossy(&asked).to_string();
                    let (off, front) = {
                        let list = lock(&list);
                        let started = list.iter().rev().find(|told| told.starts_with("POST /api/v2/applications/"));
                        (list.iter().filter(|told| told.contains("KEY_POWER")).count() % 2 == 1, started.is_some_and(|told| told.split(' ').nth(1) == first.split(' ').nth(1)))
                    };
                    let has = |ids: &[&str]| ids.iter().any(|id| first.contains(&format!("/applications/{id} ")));
                    let more = ["3201907018807", "3201910019365", "3201901017640", "3201606009684", "3201412000679", "3201705012365"];
                    let answer = match () {
                        _ if first.starts_with("GET /api/v2/ ") => ITSELF.replace(r#""PowerState":"on""#, if off { r#""PowerState":"standby""# } else { r#""PowerState":"on""# }),
                        _ if first.contains("/applications/jai") && lock(&list).iter().any(|told| told.contains("vd_appinstall")) => {
                            format!("{{\"id\":\"{}\"}}", first.split('/').nth(4).and_then(|rest| rest.split(' ').next()).unwrap_or(""))
                        }
                        _ if has(&["111299001912", "org.tizen.browser"]) || has(&more) && std::env::var("JAI_PRETEND_TV").is_ok() => format!("{{\"ok\":true,\"visible\":{front}}}"),
                        _ if first.starts_with("POST /ws/apps/YouTube ") => {
                            lock(&list).push(asked);
                            "http://127.0.0.1/run".to_string()
                        }
                        // (Its player: it takes an MP3 with a length alone, fetches it and plays once something came.)
                        _ if figures && asked.contains("#SetAVTransportURI") => {
                            let address = asked.split_once("<CurrentURI>").and_then(|(_, rest)| rest.split('<').next()).unwrap_or("").to_string();
                            lock(&list).push(asked);
                            let takes = address.contains("/radio.mp3?");
                            *lock(&PLAYER) = (address, 0);
                            if takes { "<u:SetAVTransportURIResponse/>".to_string() } else { String::new() }
                        }
                        _ if figures && asked.contains("AVTransport:1#Play\"") => {
                            let address = lock(&PLAYER).0.clone();
                            tokio::spawn(async move {
                                let Ok(mut sound) = HTTP.get(&address).header("Range", "bytes=0-").send().await else { return };
                                let mut file = std::env::var("JAI_PRETEND_TV").ok().and_then(|file| std::fs::File::create(format!("{file}.mp3")).ok());
                                while let Ok(Some(some)) = sound.chunk().await {
                                    if lock(&PLAYER).0 != address {
                                        return;
                                    }
                                    lock(&PLAYER).1 += some.len();
                                    let _ = file.as_mut().map(|file| std::io::Write::write_all(file, &some));
                                }
                            });
                            "<u:PlayResponse/>".to_string()
                        }
                        _ if figures && asked.contains("GetTransportInfo") => format!("<CurrentTransportState>{}</CurrentTransportState>", if lock(&PLAYER).1 > 20_000 { "PLAYING" } else { "TRANSITIONING" }),
                        _ if figures && asked.contains("AVTransport:1#Stop\"") => {
                            lock(&list).push("its player stops".into());
                            *lock(&PLAYER) = Default::default();
                            "<u:StopResponse/>".to_string()
                        }
                        _ if figures && asked.contains("GetVolume") => "<u:GetVolumeResponse><CurrentVolume>12</CurrentVolume></u:GetVolumeResponse>".to_string(),
                        _ if figures && asked.contains("SetVolume") => {
                            lock(&list).push(asked);
                            "<u:SetVolumeResponse/>".to_string()
                        }
                        _ => String::new(),
                    };
                    let status = if answer.is_empty() { "404 Not Found" } else { "200 OK" };
                    let _ = tcp.write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).as_bytes()).await;
                });
            }
        });
        (tv, told)
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn he_works_a_tv_as_its_remote_does() {
        let (tv, told) = pretended(true).await;
        let vault = Vault::in_memory();
        let (found, on) = ask(&tv.ip).await.unwrap();
        assert!(on && found.asks && found.ip == tv.ip, "{found:?}");
        assert_eq!(volume(&vault, &found, 4, None).await.unwrap(), "The TV is at 16, Sir.");
        assert_eq!(volume(&vault, &found, 0, Some(30)).await.unwrap(), "The TV is at 30, Sir.");
        assert_eq!(launch(&found, "you tube").await.unwrap(), "YouTube is opening on the TV, Sir.");
        assert_eq!(launch(&found, "Netflix").await.unwrap_err(), "Netflix isn't on your TV, Sir.");
        press(&vault, &found, &["KEY_MUTE"]).await.unwrap();
        assert_eq!(vault.secret(VAULT_SERVICE, TOKEN).as_deref(), Some("12345678"), "what it gave for the yes is kept");
        browse(&vault, &found, "http://192.168.1.10:8443/tv?k=abc").await.unwrap();
        dial(&found, "dQw4w9WgXcQ", 42).await.unwrap();
        let told = lock(&told).clone();
        let lines: Vec<&String> = told.iter().filter(|line| line.contains("/channels/")).collect();
        assert!(lines.len() == 2 && !lines[0].contains("token=") && lines[1].contains("&token=12345678"), "{lines:?}");
        for wanted in ["<DesiredVolume>16<", "<DesiredVolume>30<", "KEY_MUTE", "ed.apps.launch", "http://192.168.1.10:8443/tv?k=abc", "org.tizen.browser", "v=dQw4w9WgXcQ&t=42"] {
            assert!(told.iter().any(|line| line.contains(wanted)), "{wanted} in {told:?}");
        }
        // One that takes no figure: by its keys.
        let (tv, told) = pretended(false).await;
        assert_eq!(volume(&vault, &tv, -3, None).await.unwrap(), "The TV is quieter, Sir.");
        assert!(volume(&vault, &tv, 0, Some(20)).await.is_err());
        assert_eq!(lock(&told).iter().filter(|line| line.contains("KEY_VOLDOWN")).count(), 3);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn his_phone_is_the_tvs_remote() {
        let _one = crate::kit::test_lock();
        let (tv, told) = pretended(true).await;
        let vault = Vault::in_memory();
        crate::kit::put("tv", "mine", &json!(Tv { card: "AA:BB:CC:01:02:04".into(), ..tv })).unwrap();
        let now = state().await;
        assert!(now["on"] == true && now["volume"] == 12, "{now}");
        assert_eq!(now["apps"], json!([{ "name": "YouTube", "front": false }, { "name": "The browser", "front": false }]));
        for does in [json!({ "key": "up" }), json!({ "key": "7" }), json!({ "key": "next channel" }), json!({ "write": "Käse" }), json!({ "app": "YouTube" })] {
            by_hand(&vault, &does).await.unwrap();
        }
        assert!(by_hand(&vault, &json!({ "key": "eject" })).await.is_err() && by_hand(&vault, &json!({ "key": "70" })).await.is_err() && by_hand(&vault, &json!({})).await.is_err());
        for _ in 0..2 {
            assert_eq!(state().await["apps"][0], json!({ "name": "YouTube", "front": true }), "the one in front");
        }
        // One line for all the keys, and none is left when it goes off.
        let lines = |told: &Mutex<Vec<String>>| lock(told).iter().filter(|line| line.contains("/channels/")).count();
        assert_eq!(lines(&told), 1);
        by_hand(&vault, &json!({ "power": false })).await.unwrap();
        assert_eq!((state().await["on"].clone(), LINE.lock().await.is_none()), (json!(false), true));
        assert_eq!(by_hand(&vault, &json!({ "key": "up" })).await.unwrap_err(), "Your TV is off, Sir.");
        by_hand(&vault, &json!({ "power": true })).await.unwrap();
        assert_eq!(state().await["on"], true);
        let told = lock(&told).clone();
        for wanted in ["KEY_UP", "KEY_7", "KEY_CHUP", "S8Okc2U=", "SendInputEnd", "POST /api/v2/applications/111299001912 "] {
            assert!(told.iter().any(|line| line.contains(wanted)), "{wanted} in {told:?}");
        }
        crate::kit::remove("tv", "mine");
    }

    /// What the pretended TV's player was given, and how much of it has come.
    static PLAYER: Mutex<(String, usize)> = Mutex::new((String::new(), 0));

    /// The same for a trial of the whole J.A.I. (`JAI_TV=<its address>` there): its address and what it is told stand in
    /// the file `JAI_PRETEND_TV`.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "a stand-in for trials"]
    async fn a_tv_stands_in_for_a_trial() {
        let Ok(file) = std::env::var("JAI_PRETEND_TV") else { return };
        let (tv, told) = pretended(true).await;
        for _ in 0..3000 {
            let _ = std::fs::write(&file, format!("{}\n{}\n", tv.ip, lock(&told).join("\n")));
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn his_voice_goes_to_the_page_piece_by_piece() {
        assert!(!holds("") && !holds("abc") && join().is_none());
        assert_eq!(command("Talk here again"), None, "he does");
        *lock(&STAGE) = Some(Stage::new("abc".into()));
        assert!(holds("abc") && !holds("abd") && !on_stage());
        let mut page = join().unwrap();
        page_says(&json!({ "sound": true }));
        assert!(on_stage());
        assert_eq!(command("Talk here again"), Some(json!({"action": "talk", "on": false})));
        put(Some(&[0.0, 0.5, -0.5, 0.0]), "Good evening, Sir.");
        put(Some(&[0.1; 480]), "It is late.");
        assert_eq!(serde_json::from_str::<Value>(&page.0.recv().await.unwrap()).unwrap(), json!({ "say": 1, "words": "Good evening, Sir." }));
        let wav = clause(1).unwrap();
        assert!(wav.starts_with(b"RIFF") && wav.len() == 44 + 8 && clause(2).unwrap().len() == 44 + 960 && clause(3).is_none());
        let _ = page.0.recv().await;
        put(None, "");
        assert_eq!(page.0.recv().await.unwrap(), r#"{"hush":2}"#);
        assert!(clause(1).is_none(), "interrupted: nothing more to fetch");
        assert!(leave() && !leave() && !on_stage() && !holds("abc"));
        assert_eq!(page.0.recv().await.unwrap(), r#"{"bye":true}"#);
    }
}
