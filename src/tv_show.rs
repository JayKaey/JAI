//! What stands on Sir's TV beside J.A.I. himself (`tv`): this PC's screen or one window of it as a live film
//! (`screen_recorder::live`), the music it plays, a video or pictures of his own, a sign, the time left on a timer or to
//! New Year; a message to whoever sits there; and a video of YouTube's in the TV's own app, which takes the number of
//! one from anybody in its network (DIAL). (Sir's PC stands a floor above his TV.)

use crate::kit::say;
use crate::pattern::{re, Regex};
use crate::screen_recorder as recorder;
use crate::tools::ToolContext;
use chrono::{Datelike, Local, TimeZone, Timelike, Utc};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tracing::{info, warn};

/// What a film is made of: this PC as it is, or a video of Sir's.
#[derive(Clone)]
enum Film {
    Live(recorder::Target),
    /// The party lyrics, drawn for the TV itself (`gui_party_tv`).
    Lyrics,
    /// A view of his own, by the dock's name for it: laid out and drawn for the TV (`gui_far`).
    View(String),
    File(PathBuf),
}

struct Show {
    /// What stands there, as his page is told of it (`now`).
    what: Value,
    /// Its number: what belongs to an older one ends.
    turn: u64,
    film: Option<(Film, Arc<AtomicBool>)>,
    /// The number its film came with: music that goes on beneath something else keeps its own.
    first: u64,
    pictures: Vec<PathBuf>,
    /// How Sir called it, and how far its film is (seconds): for `keep`.
    asked: String,
    at: f32,
}

static SHOW: Mutex<Show> = Mutex::new(Show { what: Value::Null, turn: 0, film: None, first: 0, pictures: Vec::new(), asked: String::new(), at: 0.0 });

fn lock() -> MutexGuard<'static, Show> {
    SHOW.lock().unwrap_or_else(|e| e.into_inner())
}

/// He quits, for an update maybe, while his page is on the TV: what stands there is kept as the orders that bring it back.
pub fn keep() {
    if let Some(orders) = stands_there() {
        let _ = crate::kit::put("tv", "stood", &json!({ "at": Local::now().timestamp(), "orders": orders }));
    }
}

/// The same while he runs (`goes_on`), for an end that leaves him no time to `keep` it.
pub fn stands_there() -> Option<Value> {
    if !crate::tv::page_there() {
        return None;
    }
    let show = lock();
    let (what, film, pictures, at, asked) = (show.what.clone(), show.film.as_ref().map(|(film, _)| film.clone()), show.pictures.clone(), show.at, show.asked.clone());
    drop(show);
    Some(json!(as_orders(&what, film, &pictures, at, &asked)))
}

pub fn take_up(orders: Value) {
    let now = Local::now().timestamp();
    if crate::kit::get("tv", "stood").and_then(|kept| lately(&kept, now)).is_none() {
        let _ = crate::kit::put("tv", "stood", &json!({ "at": Local::now().timestamp(), "orders": orders }));
    }
}

/// `asked`: how Sir called one of his own views or windows, which has no number after a new start.
fn as_orders(what: &Value, film: Option<Film>, pictures: &[PathBuf], at: f32, asked: &str) -> Vec<Value> {
    let asked = if matches!(asked, "it" | "this" | "that" | "window" | "screen") { "" } else { asked };
    let held = what["held"] == true;
    let thing = match (what["kind"].as_str().unwrap_or(""), film) {
        // (Paused, what is live has no place to go on from.)
        ("music", _) | ("film", Some(Film::Live(_) | Film::View(_) | Film::Lyrics)) if held => return Vec::new(),
        ("music", _) => json!({ "what": "music", "cover": what["cover"] == true }),
        ("film", Some(Film::Lyrics)) => json!({ "what": "window", "of": "party lyrics" }),
        ("film", Some(Film::View(id))) if asked.is_empty() => json!({ "what": "window", "his": true, "of": crate::gui::far::name(&id) }),
        ("film", Some(Film::Live(recorder::Target::Window(..)))) if what["his"] == true && asked.is_empty() => return Vec::new(),
        ("film", Some(Film::Live(recorder::Target::Window(id, _)))) if what["his"] != true => json!({ "what": "window", "window": id }),
        ("film", Some(Film::Live(recorder::Target::Screen(monitor)))) => json!({ "what": "window", "of": format!("{} monitor", monitor.index) }),
        ("film", Some(Film::File(path))) => json!({ "what": "file", "of": path, "from": at }),
        ("film", Some(_)) => json!({ "what": "window", "his": true, "of": asked }),
        ("pictures", _) => json!({ "what": "pictures", "paths": pictures }),
        ("sign", _) => json!({ "what": "sign", "text": what["text"], "alert": what["alert"] }),
        ("count", _) if !what["year"].is_number() => json!({ "what": "timer", "of": what["label"].as_str().unwrap_or("").to_lowercase() }),
        ("count", _) => json!({ "what": "new_year", "year": what["year"] }),
        (kind @ ("clock" | "fireworks"), _) => json!({ "what": kind }),
        _ => return Vec::new(),
    };
    // (Music beneath it comes first: what comes then takes it along.)
    let beneath = (what["music"] == true && !held).then(|| json!({ "what": "music" }));
    let again = |mut order: Value| {
        (order["action"], order["again"], order["held"]) = (json!("show"), json!(true), json!(held));
        order
    };
    beneath.into_iter().chain([thing]).map(again).collect()
}

/// His page is on the TV again a moment after he quit: the orders for what stood there then. Told once.
pub fn stood() -> Option<Vec<Value>> {
    let kept = crate::kit::get("tv", "stood")?;
    crate::kit::remove("tv", "stood");
    lately(&kept, Local::now().timestamp())
}

fn lately(kept: &Value, now: i64) -> Option<Vec<Value>> {
    (0..300).contains(&(now - kept["at"].as_i64()?)).then(|| kept["orders"].as_array().cloned().unwrap_or_default())
}

/// A film or pictures there wait, or go on.
pub fn hold(on: bool) {
    let mut show = lock();
    if show.what.is_object() {
        show.what["held"] = json!(on);
    }
    drop(show);
    crate::tv::tell(&json!({ "hold": on }));
}

/// How far the film there is, as its page says once a minute ("1920x1080 at 997.5 s, ...").
pub fn reached(film: &str) {
    if let Some(at) = film.split(" at ").nth(1).and_then(|rest| rest.split(' ').next()?.parse().ok()) {
        lock().at = at;
    }
}

/// The show whose single pictures broke off (`quick`): its film goes on alone.
static NOT_QUICK: AtomicU64 = AtomicU64::new(0);

/// What Sir steers from his phone while something of this PC stands there live (`touch::steers`).
pub fn steered() -> Option<&'static str> {
    let show = lock();
    if NOT_QUICK.load(Ordering::Acquire) == show.turn {
        return None;
    }
    match &show.film {
        Some((Film::Live(target), _)) if !matches!(target, recorder::Target::Sound) => crate::touch::steers(),
        Some((Film::View(_), _)) => crate::touch::steers().filter(|by| *by == "view"),
        _ => None,
    }
}

/// The view of his that stands there, drawn for the TV: the dock's name for it.
pub fn view() -> Option<String> {
    match &lock().film {
        Some((Film::View(id), _)) => Some(id.clone()),
        _ => None,
    }
}

/// What of his stands there, in words.
pub fn standing() -> Option<String> {
    let show = lock();
    let there = match (show.what["kind"].as_str()?, show.film.as_ref().map(|(film, _)| film)) {
        ("count", _) if show.what["year"].is_number() => "the countdown to the new year",
        ("count", _) => "a timer",
        ("sign", _) => "a sign",
        ("clock", _) => "the time",
        ("fireworks", _) => "the fireworks",
        ("pictures", _) => "pictures",
        (_, Some(Film::Lyrics)) => "the party lyrics",
        (_, Some(Film::Live(recorder::Target::Sound))) => "your music",
        (_, Some(Film::Live(recorder::Target::Window(..)))) => "a window of your PC",
        (_, Some(Film::Live(recorder::Target::Screen(_)))) => "your PC's screen",
        (_, Some(Film::File(path))) => return Some(path.file_stem()?.to_string_lossy().into_owned()),
        (_, Some(Film::View(id))) => {
            let id = id.clone();
            drop(show);
            return Some(crate::gui::far::name(&id));
        }
        _ => return None,
    };
    Some(there.into())
}

/// Whether something of his stands on the TV.
pub fn stands() -> bool {
    !lock().what.is_null()
}

/// What stands there, in a word for the phone's page ("cover": the song in large).
pub fn kind() -> Value {
    let show = lock();
    if show.what["cover"] == true { json!("cover") } else { show.what["kind"].clone() }
}

/// Puts something there, or takes it away (null): its number.
fn put(what: Value, film: Option<Film>, pictures: Vec<PathBuf>) -> u64 {
    let next = if let Some(Film::View(id)) = &film { id.clone() } else { String::new() };
    let (turn, before) = {
        let mut show = lock();
        // (Music that sounds there goes on without a gap.)
        let goes_on = matches!((&show.film, &film), (Some((Film::Live(recorder::Target::Sound), _)), Some(Film::Live(recorder::Target::Sound))));
        let before = if goes_on { None } else { show.film.take() };
        if let Some((_, stop)) = &before {
            stop.store(true, Ordering::Release);
        }
        show.turn += 1;
        if !goes_on {
            show.film = film.map(|film| (film, Arc::default()));
            show.first = show.turn;
        }
        (show.what, show.pictures, show.asked, show.at) = (what, pictures, String::new(), 0.0);
        (show.turn, before)
    };
    if let Some((Film::View(id), _)) = before.filter(|(film, _)| !matches!(film, Film::View(id) if *id == next)) {
        crate::gui::far::off_the_tv(&id);
    }
    crate::tv::tell(&now());
    turn
}

/// Changes one thing of what stands there, if it still does.
fn change(turn: u64, key: &str, value: Value) -> bool {
    {
        let mut show = lock();
        if show.turn != turn || show.what.is_null() {
            return false;
        }
        if show.what[key] == value {
            return true;
        }
        show.what[key] = value;
    }
    crate::tv::tell(&now());
    true
}

pub fn clear() {
    if stands() {
        put(Value::Null, None, Vec::new());
    }
}

/// "Volume up", "turn the music down" on the phone's page, while he or his music sounds from the TV: that call for the TV's own
/// volume. (None: the PC's.)
pub fn louder(tool: &str, args: &Value) -> Option<Value> {
    let there = matches!(tool, "control_audio_mixer" | "media_and_volume_control") && crate::gui::far::on_the_page() && (crate::tv::on_stage() || crate::tv_player::on());
    there.then(|| of_the_tv(args)).flatten()
}

/// (The TV's steps are larger than the PC's; a level is meant as Sir says it.)
fn of_the_tv(args: &Value) -> Option<Value> {
    // (What sounds there he hears by the TV's volume alone; another program is the PC's.)
    let of = match args["apps"].as_array().map(Vec::as_slice) {
        None => args,
        Some([one]) => one,
        Some(_) => return None,
    };
    if !crate::audio_mixer::at_large(of["app"].as_str()) {
        return None;
    }
    let by = |by: f64| json!({ "action": "volume", "by": (by / 2.5).abs().ceil().copysign(by) as i64 });
    Some(match args["action"].as_str()? {
        "change_master" | "change_app" => by(args["delta"].as_f64()?),
        "volume_up" => by(10.0),
        "volume_down" => by(-10.0),
        "set_master" | "set_app" | "set_apps" | "set_volume" => json!({ "action": "volume", "to": of["level"].as_i64()? }),
        // ("Mute it for a minute.")
        "mute_master" | "mute_app" if args["seconds"].is_number() => json!({ "action": "mute", "on": true, "seconds": args["seconds"] }),
        "mute_master" | "mute_app" | "mute" => json!({ "action": "mute", "on": true }),
        "unmute_master" | "unmute_app" | "unmute" => json!({ "action": "mute", "on": false }),
        _ => return None,
    })
}

/// The party lyrics leave the TV.
pub fn without_lyrics() {
    if lyrics() {
        clear();
    }
}

fn lyrics() -> bool {
    matches!(lock().film, Some((Film::Lyrics, _)))
}

/// His page saw a film to its end, or it broke off. (What only had the music beneath it stays, without.)
pub fn over(film: u64) {
    let (turn, beneath) = {
        let show = lock();
        if film != show.turn && film != show.first {
            return;
        }
        (show.turn, show.what["music"] == true)
    };
    if beneath {
        lock().film = None;
        change(turn, "music", json!(false));
    } else {
        clear();
    }
}

/// What stood there has had its time.
fn done(turn: u64) {
    if lock().turn == turn {
        take_away();
    }
}

/// It goes, and the music beneath it comes forward again.
fn take_away() {
    if lock().what["music"] == true {
        let turn = put(json!({ "kind": "music" }), Some(Film::Live(recorder::Target::Sound)), Vec::new());
        tokio::spawn(songs(turn));
    } else {
        clear();
    }
}

/// What his page is told: how long it is to a moment, and what the clock says here. (A TV's own may be wrong.)
pub fn now() -> Value {
    let show = lock();
    let mut what = show.what.clone();
    if what.is_object() {
        what["n"] = json!(show.turn);
        what["film"] = json!(show.first);
        if let Some(at) = what["at"].as_i64() {
            what["ms"] = json!(at - Utc::now().timestamp_millis());
        }
        if what["kind"] == "clock" {
            what["ms"] = json!(Local::now().num_seconds_from_midnight() * 1000);
            what["label"] = json!(Local::now().format("%A, %-d %B").to_string());
        }
    }
    json!({ "show": what })
}

// ------------------------------------------------------------------------------- what is asked for ----

/// The party lyrics, as Sir calls them.
static LYRICS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:the|my|our|die|den|meine) )?(?:party ?)?(?:lyrics|liedte?xte?|songte?xte?)(?: (?:mode|window|show))?$"));

/// "Show my screen on the TV", "play Thunderstruck on the TV": what `name` is, where it is no app of the TV's. `plays`:
/// asked for as something that plays.
pub fn asked(name: &str, plays: bool) -> Value {
    const HIS: &str = r"(?:(?:my|the|this|that|our|all|some|an?|meine?[mnrs]?|unsere?|den|die|das|dies(?:e[nrs]?)?|etwas|eine?[nr]?) )*";
    static THIS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?P<it>this|that|it|das|dies(?:es)?|es)|(?:this|that|the|das|dieses) (?:youtube )?(?:video|film|movie|clip))$"));
    static SCREEN: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^{HIS}(?:(?:whole|entire|ganzen?|pcs?|computers?) )*(?:(?P<which>second|third|first|other|left|right|main|primary|zweiten?|andere[nr]?|linken?|rechten?) )?(?:screen|desktop|display|monitor|pc|computer|bildschirm|schreibtisch|rechner)$|^what (?:you|i|we) see$|^what im (?:doing|seeing|looking at|playing)$|^was (?:du siehst|ich (?:sehe|mache))$")));
    // ("Play my party playlist": here, and its sound goes there.)
    static LIST: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:playlists?|albums?|wiedergabeliste)\b"));
    static MUSIC: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^{HIS}(?:music|songs?|track|sound|audio|musik|lied|ton)(?: (?:from|of|on|von|vom|aus) {HIS}(?:pc|computer|sonora|spotify|rechner))?$|^what(?:s| is) playing$")));
    static COVER: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^{HIS}(?:(?:big|large|full|current|album|song|music|track|gro(?:ß|ss)e[ns]?) ?)*(?:cover|artwork|album art)(?: (?:of|from|to|von|vom|zu|zum) {HIS}(?:song|music|album|track|lied|musik|what(?:s| is) playing).*)?(?: (?:in )?(?:big|large|full|groß|gross))?$|^{HIS}(?:song|music|lied|musik) (?:in |as )?(?:big|large|full|groß|gross)$"))
    });
    static PICTURES: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(r"^{HIS}(?:slide ?show (?:of|with|from) {HIS})?(?:(?P<of>.+?) )??(?P<k>pictures?|photos?|pics?|images?|screenshots?|(?P<glued>\w*?)(?:bilder|bild|fotos?))(?: (?:from|of|in|on|taken|i took|von|vom|aus|im|auf)(?: (?:on|in))? {HIS}(?P<from>.+))?$"))
    });
    static ARTICLE: LazyLock<Regex> = LazyLock::new(|| re(&format!("^{HIS}")));
    static TIMER: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^{HIS}(?:(?P<of>.+?) )?(?:timer|(?P<down>count ?down)|stoppuhr)$")));
    static CLOCK: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:the|a|die) )?(?:clock|time|uhr|uhrzeit)$"));
    static WINDOW: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:this|the current|the active|that|dieses|das) (?:window|app|game|program|fenster|spiel|programm)$"));
    // ("A video about black holes" is YouTube's, "the video holiday" one of his own if there is one.)
    static ABOUT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?P<own>my|the|mein|das|den) )?(?:(?:an?|some|ein(?:en)?|etwas) )?(?:(?:good|funny|nice|new|latest|music|youtube) )*(?:videos?|song|clip|movie|film|lied|musikvideo)(?: (?:of|about|on|from|by|called|named|with|über|von|mit|namens))? (?P<t>.+)$"));
    static ANY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:an?|some|ein(?:en)?|etwas) )?(?:videos?|film|movie|clip|something|anything|irgendwas)$"));
    let name = name.trim();
    if let Some(c) = THIS.captures(name) {
        return if c.name("it").is_some() { json!({ "action": "watch", "this": true }) } else { json!({ "action": "watch", "this": true, "video": true }) };
    }
    // ("Start the party lyrics on the TV".)
    if LYRICS.is_match(name) {
        return json!({ "action": "show", "what": "window", "of": "party lyrics" });
    }
    // (A video of his own by its name or its folder.)
    if crate::kit_files::video_command(&format!("play {name}")).is_some_and(|video| video["ask"].is_null()) {
        return json!({ "action": "watch", "topic": name, "own": true });
    }
    if let Some(c) = SCREEN.captures(name) {
        return json!({ "action": "show", "what": "window", "of": c.name("which").map_or("screen".to_string(), |m| format!("{} monitor", english(m.as_str()))) });
    }
    if WINDOW.is_match(name) {
        return json!({ "action": "show", "what": "window", "of": "window" });
    }
    // ("Show my music": its cover in large. Played it only sounds, and he stands there as ever.)
    if COVER.is_match(name) || !plays && MUSIC.is_match(name) {
        return json!({ "action": "show", "what": "music", "cover": true });
    }
    if MUSIC.is_match(name) {
        return json!({ "action": "show", "what": "music" });
    }
    if [" on shuffle", " shuffled", " auf shuffle"].iter().find_map(|how| name.strip_suffix(how)).is_some_and(|what| MUSIC.is_match(what)) {
        return json!({ "action": "show", "what": "music", "first": "turn on shuffle" });
    }
    if plays && LIST.is_match(name) {
        return json!({ "action": "show", "what": "music", "first": format!("play {name}") });
    }
    if CLOCK.is_match(name) {
        return json!({ "action": "show", "what": "clock" });
    }
    if let Some(year) = crate::fireworks::command(&format!("show {name}")).filter(|a| a["action"] != "end_show") {
        return json!({ "action": "show", "what": year["action"] });
    }
    if let Some(c) = TIMER.captures(name) {
        let of = c.name("of").map_or("", |m| m.as_str());
        // ("The countdown", at the end of the year: `show`.)
        return if of.is_empty() && c.name("down").is_some() { json!({ "action": "show", "what": "countdown" }) } else { json!({ "action": "show", "what": "timer", "of": of }) };
    }
    // ("Play pictures of you" is a song.)
    let his = ["my ", "our ", "meine ", "unsere "].iter().any(|my| name.starts_with(my));
    if let Some(c) = PICTURES.captures(name).filter(|_| (!plays || his || name.contains("slide")) && !name.ends_with(" of the day") && !name.ends_with(" des tages")) {
        let word = |key: &str| c.name(key).map_or("", |m| m.as_str().trim());
        let shots = word("k").starts_with("screenshot") || word("k").starts_with("bildschirmfoto");
        let glued = Some(word("glued")).filter(|glued| *glued != "bildschirm").unwrap_or("");
        let (of, from) = ([word("of"), glued].join(" "), word("from"));
        let of = of.trim();
        // ("This picture" is the one he looks at.)
        let one = of.is_empty() && from.is_empty() && re(r"^(?:this|that|the|it|das|dieses|dies) (?:picture|photo|image|bild|foto|screenshot)$").is_match(name);
        let which = match () {
            _ if one => "this",
            _ if shots => "latest_screenshot",
            _ if from.is_empty() && of.is_empty() || matches!(of, "newest" | "latest" | "last" | "neuesten" | "letzten") => "pictures",
            _ if matches!(from, "downloads" | "downloads folder" | "download") => "downloads",
            _ if matches!(from, "desktop" | "schreibtisch") => "desktop",
            _ => "",
        };
        let query = if from.is_empty() { of } else { from };
        return json!({ "action": "show", "what": "pictures", "of": which, "query": if which.is_empty() { query } else { "" } });
    }
    if ANY.is_match(name) {
        return json!({ "action": "watch", "topic": "" });
    }
    if let Some(c) = ABOUT.captures(name) {
        return json!({ "action": "watch", "topic": &c["t"], "own": c.name("own").is_some() });
    }
    if plays { json!({ "action": "watch", "topic": name, "own": true }) } else { json!({ "action": "show", "what": "window", "of": ARTICLE.replace(name, "") }) }
}

fn english(which: &str) -> &str {
    match which {
        "zweite" | "zweiten" => "second",
        "andere" | "anderen" | "anderer" => "other",
        "linke" | "linken" => "left",
        "rechte" | "rechten" => "right",
        "main" => "primary",
        same => same,
    }
}

/// "Say on the TV that dinner is ready": what he says there. ("I'm coming" would be J.A.I.'s own coming: whose words they
/// are comes first, `german` or `english`.)
pub fn message(said: &str, german: &str, english: &str) -> String {
    static OWN: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:i|im|i'm|ill|i'll|ive|i've|id|me|my|we|we're|our|(?P<ich>ich|mir|mich|meine?[nrs]?|wir))\b"));
    let said = said.trim().trim_end_matches(['.', ',']).trim();
    let line: String = said.chars().take(1).flat_map(char::to_uppercase).chain(said.chars().skip(1)).collect();
    let line = if line.ends_with(['?', '!']) { line } else { format!("{line}.") };
    match OWN.captures(said) {
        None => line,
        Some(c) if c.name("ich").is_some() => format!("{german}: {line}"),
        Some(_) => format!("{english}: {line}"),
    }
}

// ------------------------------------------------------------------------------------ carried out ----

pub async fn run(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    match args["action"].as_str() {
        Some("watch") => watch(ctx, args).await,
        Some("say") => announce(ctx, args).await,
        _ => show(ctx, args).await,
    }
}

/// A view of his own ("the weather", "pictures of cats"), opened here by its own order: what it shows and what he says
/// to it, or why it does not open.
async fn opened(ctx: &ToolContext, name: &str) -> Option<Result<(Option<Film>, String), String>> {
    let titles = || crate::own_windows::list().into_iter().map(|w| w.title).collect::<Vec<_>>();
    let before = titles();
    let errand = crate::gui::far::Errand::begin();
    // (Or an order said another way: "show the weather" is "what's the weather". What is no view of his: "Minecraft" that
    // isn't running would open its page.)
    let his = |tool: &str| !matches!(tool, crate::tv::TOOL | "open_website" | "open_application" | "window_management");
    let (tool, call) = ["show", "open"].iter().find_map(|verb| {
        crate::gui::far::call_of(&format!("{verb} {name}")).filter(|(tool, _)| his(tool))
    })?;
    let did = Box::pin(ctx.execute(&tool, &call)).await;
    if !did.success {
        return Some(Err(did.output));
    }
    if let Some(id) = errand.opened(crate::gui::far::Seat::Tv, None).await {
        // (That it is open is no news before the TV that shows it.)
        let said = if matches!(tool.as_str(), "open_jai_view" | "configure_interface") { say("It is on the TV.", "On the TV, Sir.") } else { did.output };
        return Some(Ok((Some(Film::View(id)), said)));
    }
    for _ in 0..25 {
        if let Some(title) = titles().into_iter().find(|title| !before.contains(title)) {
            // (It unfolds first.)
            tokio::time::sleep(Duration::from_millis(600)).await;
            return Some(Ok((recorder::of_his(&title).map(Film::Live), did.output)));
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Some(Ok((None, did.output)))
}

/// A film of something of his own, as the page is told of it.
fn his_own() -> Value {
    json!({ "kind": "film", "live": true, "his": true })
}

async fn show(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    // ("Set a timer for ten minutes on the TV": that first.)
    let mut args = args.clone();
    let named = args["first"].is_string();
    if let Some((tool, call)) = args["first"].take().as_str().and_then(crate::examples::call_of).filter(|(tool, _)| tool != crate::tv::TOOL) {
        let did = Box::pin(ctx.execute(&tool, &call)).await;
        if !did.success {
            return Err(did.output);
        }
    }
    let args = &args;
    let (mut what, of) = (args["what"].as_str().unwrap_or(""), args["of"].as_str().unwrap_or(""));
    if what == "countdown" {
        let today = Local::now();
        what = if (today.month(), today.day()) >= (12, 30) || timer(ctx, "").is_none() { "new_year" } else { "timer" };
    }
    let mut answer = None;
    // (What can't be shown is said before the TV is woken for it.)
    let (mut value, mut film, pictures, line) = match what {
        "turn" => {
            crate::tv::tell(&json!({ "turn": args["by"].as_i64().unwrap_or(1) }));
            return Ok(say("Done.", "Done, Sir."));
        }
        "nothing" => {
            if crate::tv_player::stop().await {
                return Ok(say("Taken off the TV.", "Done, Sir."));
            }
            if lyrics() {
                let back = args["back"] == true;
                crate::party_lyrics::off_tv(back);
                return Ok(if back { say("The party lyrics are back on your PC.", "They're back on your PC, Sir.") } else { say("The party lyrics are off the TV.", "Done, Sir.") });
            }
            if let Some(id) = view().filter(|_| args["back"] == true) {
                crate::gui::far::home(&id);
                clear();
                return Ok(say("It is back on your PC.", "It's back on your PC, Sir."));
            }
            if stands() {
                take_away();
                return Ok(say("Taken off the TV.", "Done, Sir."));
            }
            // (Else it is one of the TV's own apps.)
            if crate::tv::is_open() || !crate::tv::is_on().await {
                return Ok(say("Nothing of mine stands on the TV.", "There's nothing of mine on the TV, Sir."));
            }
            return Box::pin(crate::tv::run(ctx, &json!({ "action": "press", "key": "exit" }))).await;
        }
        "window" | "music" => {
            if let Some(offer) = recorder::lacking(ctx, crate::tv::TOOL, args).await? {
                return Ok(offer);
            }
            // (A film of their window had the shape of its monitor.)
            if what == "window" && LYRICS.is_match(of.to_lowercase().trim()) {
                if lyrics() && crate::party_lyrics::on_tv() {
                    if args["move"] == true {
                        crate::party_lyrics::left_here();
                    }
                    return Ok(say("The party lyrics are on the TV.", "They're on the TV, Sir."));
                }
                (his_own(), Some(Film::Lyrics), Vec::new(), String::new())
            } else if let Some(id) = args["view"].as_str().map(str::to_string).or_else(|| crate::gui::far::meant(of).filter(|_| !of.is_empty()).map(|(id, _)| id)) {
                // (The count to midnight the TV runs itself, to the second: a film of it comes some seconds late.)
                if id == "fireworks" {
                    crate::gui::far::home(&id);
                    let what = if crate::fireworks::last_day(chrono::Local::now().date_naive()) { "new_year" } else { "fireworks" };
                    return Box::pin(show(ctx, &json!({ "action": "show", "what": what }))).await;
                }
                (his_own(), Some(Film::View(id)), Vec::new(), "On the TV, Sir.".to_string())
            } else if what == "music" {
                let cover = args["cover"] == true;
                // (Where nothing plays yet, his player starts; not where only its cover comes or goes.)
                let sounds = matches!(kind().as_str(), Some("music" | "cover")) && crate::tv::is_open();
                if !(sounds && args["cover"].is_boolean()) && args["again"] != true && !crate::music::now_playing().await.is_some_and(|p| p.playing) {
                    let did = Box::pin(ctx.execute("control_music", &json!({ "action": "play" }))).await;
                    if !did.success {
                        return Err(did.output);
                    }
                }
                // (With one of his views on it, that stays: the song sounds from there already. So do the party lyrics for a song Sir
                // names; "my music" alone is the music without them.)
                let his = lock().what["his"] == true;
                if his && (named || !lyrics()) && crate::tv::is_open() {
                    return Ok(say("The music sounds from the TV.", "It comes from the TV, Sir."));
                }
                // (A countdown stays, and the music sounds beneath it.)
                if lock().what["kind"] == "count" && crate::tv::is_open() {
                    let mut show = lock();
                    show.film.get_or_insert_with(|| (Film::Live(recorder::Target::Sound), Arc::default()));
                    show.what["music"] = json!(true);
                    drop(show);
                    crate::tv::tell(&now());
                    return Ok(say("Your music is on the TV.", "Your music is on the TV, Sir."));
                }
                // (Without his page there: the TV's own player.)
                if !cover && !crate::tv::page_there() && crate::tv_player::start(ctx).await? {
                    return Ok(say("Your music is on the TV.", "Your music is on the TV, Sir."));
                }
                let line = if args["cover"] == false { "Just the sound, Sir." } else { "Your music is on the TV, Sir." };
                (json!({ "kind": "music", "cover": cover }), Some(Film::Live(recorder::Target::Sound)), Vec::new(), line.to_string())
            } else {
                let of_this_pc = matches!(of, "" | "screen" | "window") || of.ends_with(" monitor");
                let his = if of_this_pc { None } else { crate::own_windows::find(of).and_then(|w| recorder::of_his(&w.title)) };
                let own = his.is_some();
                let same = args["window"].as_str().map(|id| recorder::that_window(id).ok_or_else(|| "That window is closed, Sir.".to_string()));
                let found = his.map(|target| Ok((target, of.to_string()))).or(same).unwrap_or_else(|| if args["his"] == true { Err(String::new()) } else { recorder::target(of) });
                let live = |target, his: bool| (json!({ "kind": "film", "live": true, "his": his }), Some(Film::Live(target)), Vec::new());
                match found {
                    Ok((target, name)) => {
                        let (value, film, pictures) = live(target, own);
                        (value, film, pictures, format!("{} is on the TV, Sir.", capital(&name)))
                    }
                    Err(e) if of_this_pc => return Err(e),
                    Err(_) => match opened(ctx, of).await {
                        Some(Ok((Some(film), said))) => {
                            answer = Some(said);
                            (his_own(), Some(film), Vec::new(), String::new())
                        }
                        // (Nothing to see: it is said.)
                        // (Words alone, as the weather is: they stand there in large while he says them.)
                        Some(Ok((None, said))) => {
                            let Some(words) = in_words(&said) else { return Ok(said) };
                            answer = Some(said);
                            (json!({ "kind": "sign", "text": words }), None, Vec::new(), String::new())
                        }
                        Some(Err(why)) if args["or"] != "watch" => return Err(why),
                        _ if args["or"] == "watch" => return Box::pin(watch(ctx, &json!({ "action": "watch", "topic": of }))).await,
                        _ if args["move"] == true || args["again"] == true => return Ok(say(format!("No window of {of} is open."), format!("I see no window of {of} here, Sir."))),
                        _ => {
                            ctx.focus.note_offer(crate::focus::PendingOffer { tool: crate::tv::TOOL.into(), args: json!({ "action": "watch", "topic": of }), terminate: None });
                            return Ok(say(format!("No window of {of} is open."), format!("I see no window of {of} here, Sir. Shall I play a video about it there?")));
                        }
                    },
                }
            }
        }
        "file" => {
            let path = PathBuf::from(of);
            let line = format!("{} is on the TV, Sir.", path.file_stem().unwrap_or_default().to_string_lossy());
            let from = args["from"].as_f64().filter(|at| *at > 5.0);
            (json!({ "kind": "film", "from": from }), Some(Film::File(path)), Vec::new(), line)
        }
        "pictures" => {
            let query = args["query"].as_str().unwrap_or("");
            let kept: Vec<PathBuf> = args["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).map(PathBuf::from).filter(|path| path.is_file()).collect();
            let found = match pictures(ctx, of, query).await {
                _ if !kept.is_empty() => kept,
                Ok(found) => found,
                // (None of his own: those he finds.)
                Err(_) if !query.is_empty() => return Box::pin(show(ctx, &json!({ "action": "show", "what": "window", "of": format!("pictures of {query}") }))).await,
                Err(e) => return Err(e),
            };
            let line = if found.len() == 1 { "The picture is on the TV, Sir.".to_string() } else { format!("{} pictures, Sir. They take turns on the TV.", found.len()) };
            (json!({ "kind": "pictures", "count": found.len() }), None, found, line)
        }
        "sign" => (json!({ "kind": "sign", "text": args["text"], "alert": args["alert"] == true }), None, Vec::new(), "It's on the TV, Sir.".to_string()),
        "timer" => {
            let (at, title) = timer(ctx, of).ok_or("There's no timer running, Sir.")?;
            (json!({ "kind": "count", "at": at, "label": title }), None, Vec::new(), "The timer is on the TV, Sir.".to_string())
        }
        "clock" => (json!({ "kind": "clock" }), None, Vec::new(), "The time is on the TV, Sir.".to_string()),
        "fireworks" => (json!({ "kind": "fireworks" }), None, Vec::new(), "Enjoy, Sir.".to_string()),
        "new_year" => {
            let year = Local::now().year() + 1;
            // (The count that stood there ended while he was away.)
            if args["year"].as_i64().is_some_and(|counted| counted != i64::from(year)) {
                return Err("That midnight is over, Sir.".into());
            }
            let at = Local.with_ymd_and_hms(year, 1, 1, 0, 0, 0).earliest().ok_or("The clock knows no such midnight, Sir.")?;
            (json!({ "kind": "count", "at": at.timestamp_millis(), "year": year, "label": format!("until {year}") }), None, Vec::new(), "The countdown is on the TV, Sir.".to_string())
        }
        other => return Err(format!("unknown show '{other}'")),
    };
    // (The music there goes on beneath what has no sound of its own: a countdown, the time, pictures.)
    if film.is_none() && (crate::tv_player::on() || matches!(lock().film, Some((Film::Live(recorder::Target::Sound) | Film::Lyrics, _)))) {
        value["music"] = json!(true);
        film = Some(Film::Live(recorder::Target::Sound));
    }
    if args["held"] == true {
        value["held"] = json!(true);
    }
    let comes = crate::tv::come(ctx, args).await;
    let his = if let Some(Film::View(id)) = &film { Some(id.clone()) } else { None };
    if let Some(id) = &his {
        // (A TV that does not answer: the view stays with him, or comes up there.)
        if comes.is_ok() && crate::tv::is_open() { crate::gui::far::to_the_tv(id) } else if crate::gui::far::seat_of(id) == Some(crate::gui::far::Seat::Tv) { crate::gui::far::home(id) }
    }
    let instead = comes?;
    if crate::tv::is_open() {
        let theirs = matches!(film, Some(Film::Lyrics));
        if theirs {
            crate::party_lyrics::to_tv();
        }
        // (Now it comes from his page.)
        if value["music"] == true {
            crate::tv_player::stop().await;
        }
        let turn = put(value, film, pictures);
        lock().asked = of.to_string();
        tokio::spawn(follow(ctx.clone(), what.to_string(), of.to_string(), turn));
        info!("[TV] Shows {what} {turn}");
        if theirs {
            if args["move"] == true {
                crate::party_lyrics::left_here();
            }
            // (With his playlist, where nothing plays; but music that Sir had paused stays so.)
            if args["again"] != true {
                answer = Some(Box::pin(crate::party_lyrics::run(ctx, &json!({ "action": "start", "tv": true }))).await?);
            }
        }
    }
    Ok(instead.or(answer).unwrap_or_else(|| say(&line, &line)))
}

fn capital(s: &str) -> String {
    s.chars().take(1).flat_map(char::to_uppercase).chain(s.chars().skip(1)).collect()
}

/// When the running timer of that name (or the one that ends first) is over, and its name.
fn timer(ctx: &ToolContext, name: &str) -> Option<(i64, String)> {
    let now = crate::widgets::now_ms();
    let all = ctx.widgets.widgets();
    let left = |w: &crate::widgets::DynamicWidgetSpec| crate::widgets::timer_state(&w.kind, now)?.1.filter(|left| *left > 0);
    let running: Vec<(i64, String)> = all.iter().filter_map(|w| Some((now + left(w)?, w.title.clone()))).collect();
    let named = running.iter().filter(|(_, title)| !name.is_empty() && title.to_lowercase().contains(name)).min_by_key(|(at, _)| *at);
    named.or_else(|| running.iter().min_by_key(|(at, _)| *at)).cloned()
}

/// What changes while it stands there: the timer Sir lengthens or ends, the song, the stroke of midnight.
async fn follow(ctx: ToolContext, what: String, of: String, turn: u64) {
    let mine = || lock().turn == turn;
    match what.as_str() {
        "timer" => {
            let (mut last, title) = (0, lock().what["label"].clone());
            while mine() {
                // (Another one that still runs is not this one.)
                match timer(&ctx, &of).filter(|(_, name)| title == name.as_str()) {
                    Some((at, _)) if (at - last).abs() > 1500 => {
                        last = at;
                        change(turn, "at", json!(at));
                    }
                    Some(_) => {}
                    None => {
                        // (Its last second is seen for a moment.)
                        let ran_out = last <= Utc::now().timestamp_millis() + 1500;
                        tokio::time::sleep(Duration::from_secs(if ran_out { 15 } else { 0 })).await;
                        return done(turn);
                    }
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        }
        "clock" => {
            // (The day, past midnight.)
            while mine() {
                let day = now()["show"]["label"].clone();
                change(turn, "label", day);
                tokio::time::sleep(Duration::from_secs(20)).await;
            }
        }
        "music" => songs(turn).await,
        // (With a new song his page may begin anew: `renew` there.)
        "window" if lyrics() => songs(turn).await,
        "new_year" => {
            let at = lock().what["at"].as_i64().unwrap_or(0);
            while mine() && Utc::now().timestamp_millis() < at + 2000 {
                if ((at - Utc::now().timestamp_millis()) as f32) < crate::fireworks::REHEARSED * 1000.0 {
                    crate::fireworks::rehearse(at);
                }
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            // (His window at the PC says it itself, and so does the count.)
            if mine() && !crate::fireworks::is_open() && !(crate::fireworks::greets() && crate::tv::on_stage()) {
                crate::kit_games::alert("Happy New Year, Sir.".into());
            }
            tokio::time::sleep(Duration::from_secs(600)).await;
            done(turn);
        }
        _ => {}
    }
}

/// The name of the song beside the music.
async fn songs(turn: u64) {
    while lock().turn == turn {
        let song = crate::music::now_playing().await.filter(|p| p.playing).map_or(Value::Null, |p| json!({ "title": p.title, "artist": p.artist, "app": p.app }));
        if !song.is_null() {
            change(turn, "song", song);
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// The pictures he means: the one he looks at, a folder's or a day's, or those whose name or folder holds his words.
async fn pictures(ctx: &ToolContext, which: &str, query: &str) -> Result<Vec<PathBuf>, String> {
    if which == "this" {
        let seen = crate::image_viewer::in_view().or_else(|| ctx.focus.last_file().filter(|path| crate::image_viewer::is_image_file(path)));
        return seen.map(|path| vec![path]).ok_or_else(|| "I don't know which picture, Sir.".to_string());
    }
    let (which, query) = (which.to_string(), query.to_string());
    tokio::task::spawn_blocking(move || crate::image_viewer::of_his(&which, &query)).await.map_err(|e| e.to_string())?
}

/// "Say on the TV that dinner is ready": he goes there for it, and home when it is said.
async fn announce(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let text = args["text"].as_str().filter(|text| !text.trim().is_empty()).ok_or("What shall I say there, Sir?")?.to_string();
    let (was_there, slept) = (crate::tv::on_stage(), !crate::tv::is_on().await);
    let instead = crate::tv::come(ctx, args).await?;
    let aloud = instead.is_none();
    if let Some(instead) = instead.filter(|_| !crate::tv::page_there()) {
        return Ok(instead);
    }
    // (In large as well: where the page has no sound yet, it is read.)
    let turn = (!stands()).then(|| put(json!({ "kind": "sign", "text": text }), None, Vec::new()));
    // (A written order gets a written answer: this is said all the same.)
    if aloud && !ctx.modality.aloud() {
        crate::kit_games::alert(text.clone());
    }
    let (ctx, asked) = (ctx.clone(), crate::tv::comings());
    tokio::spawn(async move {
        let (began, least) = (Instant::now(), Duration::from_secs(if aloud { 6 } else { 30 }));
        loop {
            tokio::time::sleep(Duration::from_millis(300)).await;
            // (Beside a game his voice is loaded first.)
            let silent = crate::tv::speaks_until().map_or(!aloud || began.elapsed() > Duration::from_secs(20), |until| until.elapsed() > Duration::from_millis(2500));
            if silent && began.elapsed() > least || began.elapsed() > Duration::from_secs(90) {
                break;
            }
        }
        if let Some(turn) = turn {
            done(turn);
        }
        // (Unless something else was asked of him there meanwhile.)
        if !was_there && crate::tv::comings() == asked {
            crate::tv::go_home(&ctx, slept).await;
        }
    });
    Ok(if aloud { say(format!("Said on the TV: {text}"), &text) } else { say("The TV gives me no sound yet: the words stand on its screen.", "The TV gives me no sound yet, Sir. Your words stand on its screen.") })
}

/// What he says with this answer, if it is long enough to stand on the TV by itself.
fn in_words(said: &str) -> Option<String> {
    let words = said.rsplit_once("\nSpoken: ").map_or(said, |(_, line)| line).trim();
    (words.chars().count() >= 25).then(|| words.to_string())
}

/// What a tool of his has just told Sir, and when: "show it on the TV" may mean that.
static TOLD: Mutex<Option<(Instant, String)>> = Mutex::new(None);

pub(crate) fn told(said: &str) {
    // (More than one line, and none that is spoken, is for the model.)
    let words = Some(said).filter(|said| !said.contains('\n') || said.contains("\nSpoken: ")).and_then(in_words);
    *crate::crash_guard::lock(&TOLD) = words.map(|words| (Instant::now(), words));
}

/// "Play Thunderstruck on the TV", "put this video on the TV": a video of his own on his page there, else YouTube's in
/// the TV's app.
async fn watch(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let mut topic = args["topic"].as_str().unwrap_or("").to_string();
    // ("Show it on the TV": the window of his that came up just now, or what he has just told Sir, before a video that
    // waits beside it. Else the view that stands on his phone, however long: what is to move stands somewhere, so that
    // one before the words.)
    let (mut words, mut there) = (None, None);
    if args["this"] == true && args["video"] != true {
        let lately = Duration::from_secs(if args["move"] == true { 600 } else { 120 });
        let said = crate::crash_guard::lock(&TOLD).clone().filter(|(at, _)| at.elapsed() < Duration::from_secs(60));
        let own = crate::gui::far::latest(lately).filter(|(id, at)| {
            let since = *at + Duration::from_secs(3);
            crate::gui::far::goes(id) && ctx.focus.nothing_since(since) && said.as_ref().is_none_or(|(told, _)| *told < since) && crate::gui::far::seat_of(id) != Some(crate::gui::far::Seat::Tv)
        });
        if let Some((id, _)) = own {
            return Box::pin(show(ctx, &json!({ "action": "show", "what": "window", "view": id }))).await;
        }
        there = crate::gui::far::out_there(crate::gui::far::Seat::Tv);
        words = said.map(|(_, words)| words).filter(|_| there.is_none() || args["move"] != true);
    }
    // ("Play this on my TV https://…": `links`. What is no video of YouTube's opens in the browser there.)
    if let Some(link) = args["link"].as_str() {
        match crate::hud_board::youtube_id(link) {
            Some(id) => crate::tv::send_video(ctx, &id, 0).await?,
            None => crate::tv::send_page(ctx, link).await?,
        }
        return Ok(say(format!("On the TV: {link}"), "It's on the TV, Sir."));
    }
    let (id, title, at) = if args["this"] == true {
        match playing(words.is_none() && there.is_none()).await {
            Some(found) => found,
            // (No video of YouTube's plays here: he means what he was told, else that view, else what he has before him.)
            None => {
                let what = match (words, there) {
                    (Some(words), _) => json!({ "action": "show", "what": "sign", "text": words }),
                    (_, Some(view)) => json!({ "action": "show", "what": "window", "view": view }),
                    _ => json!({ "action": "show", "what": "window", "of": "window" }),
                };
                return Box::pin(show(ctx, &what)).await;
            }
        }
    } else if topic.is_empty() {
        return crate::missing::run(&json!({ "question": "Which one, Sir?", "orders": ["play {} on the TV"], "tool": crate::tv::TOOL }));
    } else {
        if args["own"] == true {
            let wanted = topic.clone();
            let find = move || crate::kit_files::his_video(&format!("play {wanted}")).unwrap_or_else(|| (crate::file_ops::surely(&wanted, "mp4,mkv,webm,mov,avi,m4v"), None));
            let (own, name) = tokio::task::spawn_blocking(find).await.map_err(|e| e.to_string())?;
            if let Some(path) = own {
                return Box::pin(show(ctx, &json!({ "action": "show", "what": "file", "of": path.to_string_lossy() }))).await;
            }
            topic = name.unwrap_or(topic);
            // (A song he has heard here: it plays here, and sounds from there.)
            let (song, by) = topic.split_once(" by ").or_else(|| topic.split_once(" von ")).unwrap_or((&topic, ""));
            if let Some((title, artist)) = crate::music_memory::known_song(song, Some(by)) {
                return Box::pin(show(ctx, &json!({ "action": "show", "what": "music", "first": format!("play {title} by {artist}") }))).await;
            }
        }
        let found = crate::board_research::youtube_videos(&topic).await.into_iter().next();
        found.map(|(id, title)| (id, title, 0)).ok_or_else(|| format!("I find no video of {topic}, Sir."))?
    };
    crate::tv::send_video(ctx, &id, at).await?;
    if args["this"] == true {
        // (It goes on there.)
        for player in crate::music::sessions().await.iter().filter(|p| p.playing && p.title == title) {
            let _ = crate::music::pause_one(player).await;
        }
    }
    let title = title.rsplit_once(" \u{b7} ").map_or(title.as_str(), |(title, _)| title).to_string();
    Ok(say(format!("On the TV: {title}"), "It's playing on the TV, Sir."))
}

/// The video of YouTube's that plays here (or `waits`): its number, its title as its player says it, and how far it is
/// (seconds).
pub(crate) async fn playing(waits: bool) -> Option<(String, String, u32)> {
    #[cfg(target_os = "linux")]
    {
        let all = tokio::task::spawn_blocking(crate::media::mpris::all).await.ok()?;
        let video = |p: &&crate::media::mpris::Info| crate::hud_board::youtube_id(&p.uri).is_some();
        if let Some(p) = all.iter().filter(video).find(|p| p.playing).or_else(|| all.iter().find(video).filter(|_| waits)) {
            return Some((crate::hud_board::youtube_id(&p.uri)?, p.title.clone(), p.position.unwrap_or(0.0) as u32));
        }
    }
    // (Where the browser doesn't say its address: the video of that name.)
    let p = crate::music::now_playing().await.filter(|p| (waits || p.playing) && crate::situations::is_video(p))?;
    let found = crate::board_research::youtube_videos(&format!("{} {}", p.title, p.artist)).await;
    Some((found.into_iter().next()?.0, p.title, p.position.unwrap_or(0.0) as u32))
}

// ------------------------------------------------------------------------- what his page fetches ----

/// The film that stands there, to the page that asks for number `n`: until it is over, something else takes its place
/// or the page is closed. `from`: where a video goes on (s), after the line broke. `plain`: music as the sound itself.
pub async fn film(mut page: tokio::net::TcpStream, n: &str, from: f32, plain: bool) {
    let found = {
        let show = lock();
        if [show.turn, show.first].iter().any(|turn| turn.to_string() == n) { show.film.clone().map(|film| (film, show.first)) } else { None }
    };
    let Some(((film, stop), turn)) = found.filter(|((film, _), _)| !plain || matches!(film, Film::Live(recorder::Target::Sound))) else {
        let _ = page.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return;
    };
    if !plain && page.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n").await.is_err() {
        return;
    }
    let Ok(to) = page.into_std().and_then(|page| page.set_nonblocking(false).map(|()| page)) else { return };
    let ended = tokio::task::spawn_blocking(move || {
        // (A TV that sleeps with the line open takes nothing any more.)
        if !matches!(film, Film::File(_)) {
            let _ = to.set_write_timeout(Some(Duration::from_secs(30)));
        }
        match film {
            #[cfg(any(windows, target_os = "linux"))]
            _ if plain => {
                crate::gui::party_tv::plain(&to, &stop);
                Ok(None)
            }
            Film::Live(target) => recorder::live(target, recorder::LIVE, &to, &stop),
            #[cfg(any(windows, target_os = "linux"))]
            Film::Lyrics => crate::gui::party_tv::film(&to, &stop),
            #[cfg(any(windows, target_os = "linux"))]
            Film::View(id) => crate::gui::party_tv::film_of(&id, &to, &stop),
            #[cfg(not(any(windows, target_os = "linux")))]
            Film::Lyrics | Film::View(_) => Err("no screen here".to_string()),
            Film::File(path) => of_a_file(&path, from, &to, &stop),
        }
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    // (A page that was closed may come again and find it still there. One that saw a video to its end says so.)
    match ended {
        Ok(None) => info!("[TV] No film any more"),
        Ok(Some(why)) => {
            info!("[TV] The film is over: {why}");
            over(turn);
        }
        Err(e) => {
            warn!("[TV] The film broke off: {e}");
            over(turn);
        }
    }
}

/// What stands there live, as single pictures that come at once: while Sir's phone steers it. (The film goes on beneath,
/// with its sound.)
pub async fn quick(mut page: tokio::net::TcpStream, n: &str) {
    let by = steered();
    let found = {
        let show = lock();
        match &show.film {
            Some((film, stop)) if show.turn.to_string() == n => by.map(|by| (film.clone(), Arc::clone(stop), show.turn, by)),
            _ => None,
        }
    };
    let Some((film, stop, turn, by)) = found else {
        let _ = page.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return;
    };
    let head = format!("HTTP/1.1 200 OK\r\nContent-Type: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", recorder::IN_PLACE);
    if page.write_all(head.as_bytes()).await.is_err() {
        return;
    }
    let Ok(to) = page.into_std().and_then(|page| page.set_nonblocking(false).map(|()| page)) else { return };
    let _ = tokio::task::spawn_blocking(move || {
        let _ = to.set_write_timeout(Some(Duration::from_secs(5)));
        // (What waits on the way is seen late: there is room for two or three pictures.)
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            let room: libc::c_int = 128 << 10;
            // SAFETY: one valid descriptor, held open by `to`, and a number of the size that is named.
            unsafe { libc::setsockopt(to.as_raw_fd(), libc::SOL_SOCKET, libc::SO_SNDBUF, std::ptr::from_ref(&room).cast(), size_of::<libc::c_int>() as libc::socklen_t) };
        }
        let since = std::time::Instant::now();
        let goes_on = || !stop.load(Ordering::Acquire) && crate::touch::steers() == Some(by);
        let end = match &film {
            Film::Live(target) => recorder::quick(target, by == "pc", &to, goes_on),
            #[cfg(any(windows, target_os = "linux"))]
            Film::View(_) => crate::gui::party_tv::quick(&to, goes_on),
            _ => Err("nothing to steer".to_string()),
        };
        match end {
            Ok(()) => info!("[TV] Quick pictures for his fingers, {} s", since.elapsed().as_secs()),
            Err(e) => {
                warn!("[TV] No quick pictures: {e}");
                NOT_QUICK.store(turn, Ordering::Release);
            }
        }
    })
    .await;
}

/// A video of Sir's: as it is where a TV's browser can read it, else made so on the way.
fn of_a_file(path: &Path, from: f32, to: &std::net::TcpStream, stop: &AtomicBool) -> Result<Option<String>, String> {
    let ffmpeg = crate::features::find_tool("ffmpeg").ok_or("ffmpeg is missing")?;
    let quiet = |command: &mut Command| {
        crate::shell::hide_console_std(command);
        command.stdin(Stdio::null()).stderr(Stdio::null()).output().map_err(|e| e.to_string())
    };
    let about = quiet(Command::new(ffmpeg.with_file_name(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" })).args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name,pix_fmt", "-of", "csv=p=0"]).arg(path))?;
    let mut command = Command::new(&ffmpeg);
    command.args(["-hide_banner", "-loglevel", "error", "-ss", &from.max(0.0).to_string(), "-i"]).arg(path).args(["-map", "0:v:0", "-map", "0:a:0?", "-sn", "-c:v"]).stdin(Stdio::null()).stderr(Stdio::null());
    if String::from_utf8_lossy(&about.stdout).trim() == "h264,yuv420p" {
        command.arg("copy");
    } else {
        // (The graphics card's encoder where there is one.)
        let on_the_card = quiet(Command::new(&ffmpeg).args(["-v", "error", "-f", "lavfi", "-i", "nullsrc=s=256x256", "-frames:v", "1", "-c:v", "h264_nvenc", "-f", "null", "-"]))?.status.success();
        let encoder: &[&str] = if on_the_card { &["h264_nvenc", "-cq", "24"] } else { &["libx264", "-preset", "veryfast", "-crf", "23"] };
        let [w, h] = recorder::TV;
        let size = format!("scale='min({w},iw)':'min({h},ih)':force_original_aspect_ratio=decrease:force_divisible_by=2,format=yuv420p");
        command.args(encoder).args(["-g", "120", "-vf", &size]);
    }
    command.args(["-c:a", "aac", "-ac", "2", "-b:a", "192k"]).args(recorder::LIVE.split(' '));
    let (mut writer, gone) = recorder::sent(&mut command, Some(to))?;
    let end = loop {
        std::thread::sleep(Duration::from_millis(100));
        if stop.load(Ordering::Acquire) || gone.load(Ordering::Acquire) {
            break Ok(None);
        }
        match writer.try_wait() {
            Ok(None) => {}
            // (What it wrote is seen to its end first: the page tells when.)
            Ok(Some(how)) if how.success() => return Ok(None),
            _ => break Err("the video can't be read".to_string()),
        }
    };
    recorder::finish(&mut writer, Duration::ZERO);
    end
}


/// Picture `n` of those that stand there, no larger than the TV.
pub async fn picture(n: usize) -> Option<Vec<u8>> {
    let path = lock().pictures.get(n)?.clone();
    tokio::task::spawn_blocking(move || {
        let [w, h] = recorder::TV.map(|side| side as u32);
        let picture = crate::image_viewer::load_upright(&std::fs::read(path).ok()?)?;
        let picture = if picture.width() > w || picture.height() > h { picture.resize(w, h, image::imageops::FilterType::Triangle) } else { picture };
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 88).encode_image(&picture.to_rgb8()).ok()?;
        Some(jpeg)
    })
    .await
    .ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_can_stand_on_the_tv() {
        assert_eq!(in_words("Weather: 3\nSpoken: Minus 2 to 9 degrees over the week, Sir.").as_deref(), Some("Minus 2 to 9 degrees over the week, Sir."));
        assert_eq!(in_words("Rain today, and sun until Friday, Sir.").as_deref(), Some("Rain today, and sun until Friday, Sir."));
        assert_eq!(in_words("Done.\nSpoken: Done, Sir."), None, "too short to stand there by itself");
    }

    #[test]
    fn louder_on_the_phone_means_the_tv_that_sounds() {
        for (pc, tv) in [
            (json!({"action": "change_master", "delta": 10}), json!({"action": "volume", "by": 4})),
            (json!({"action": "change_master", "delta": -5}), json!({"action": "volume", "by": -2})),
            // (Never nothing: that would ask how loud it is.)
            (json!({"action": "change_master", "delta": 1}), json!({"action": "volume", "by": 1})),
            (json!({"action": "set_master", "level": 30}), json!({"action": "volume", "to": 30})),
            (json!({"action": "mute_master"}), json!({"action": "mute", "on": true})),
            (json!({"action": "unmute_master"}), json!({"action": "mute", "on": false})),
            // ("Turn the music down", "set the music to 30", "make the song louder": it sounds there.)
            (json!({"action": "change_app", "app": "music", "delta": -10}), json!({"action": "volume", "by": -4})),
            (json!({"action": "set_apps", "apps": [{"app": "music", "level": 30}]}), json!({"action": "volume", "to": 30})),
            (json!({"action": "mute_app", "app": "party lyrics"}), json!({"action": "mute", "on": true})),
            (json!({"action": "mute_app", "app": "it", "seconds": 60}), json!({"action": "mute", "on": true, "seconds": 60})),
            (json!({"action": "change_app", "app": "video", "delta": 5}), json!({"action": "volume", "by": 2})),
            (json!({"action": "volume_up"}), json!({"action": "volume", "by": 4})),
        ] {
            assert_eq!(of_the_tv(&pc), Some(tv), "{pc}");
        }
        // A program's own volume, or half as loud, is the PC's.
        assert!(of_the_tv(&json!({"action": "change_app", "app": "discord", "delta": 10})).is_none());
        assert!(of_the_tv(&json!({"action": "set_apps", "apps": [{"app": "music", "level": 30}, {"app": "discord", "level": 50}]})).is_none());
        assert!(of_the_tv(&json!({"action": "set_app", "app": "Discord", "level": 30})).is_none());
        assert!(of_the_tv(&json!({"action": "change_master", "app": null, "times": 0.5})).is_none());
        // At the PC, and with nothing on the TV, it is the PC's as ever.
        assert!(louder("control_audio_mixer", &json!({"action": "change_master", "delta": 10})).is_none());
    }

    #[test]
    fn what_stood_there_comes_back_for_five_minutes() {
        let kept = json!({"at": 1000, "orders": [{"what": "clock"}]});
        assert_eq!(lately(&kept, 1040), Some(vec![json!({"what": "clock"})]));
        assert_eq!((lately(&kept, 1400), lately(&kept, 900)), (None, None), "the next evening, or a clock set back");
        assert_eq!((lately(&json!({"at": 1000, "orders": []}), 1040), lately(&Value::Null, 1040)), (Some(Vec::new()), None), "he alone was there");
        // As what stands there says it, whatever order it came with.
        let order = |what: Value, film: Option<Film>, asked: &str| as_orders(&what, film, &[PathBuf::from("/a.png")], 61.5, asked).iter().map(|o| { assert!(o["action"] == "show" && o["again"] == true); let mut o = o.clone(); o.as_object_mut().unwrap().retain(|key, value| key != "action" && key != "again" && *value != false && !value.is_null()); o }).collect::<Vec<_>>();
        let window = || Some(Film::Live(recorder::Target::Window("{7}".into(), [800, 600])));
        assert_eq!(order(json!({"kind": "film", "live": true, "his": false}), window(), "window"), [json!({"what": "window", "window": "{7}"})]);
        assert_eq!(order(json!({"kind": "film", "live": true, "his": true}), window(), "the calculator"), [json!({"what": "window", "his": true, "of": "the calculator"})]);
        assert_eq!(order(json!({"kind": "film", "live": true, "his": true}), Some(Film::View("weather".into())), "the weather in Musterstadt"), [json!({"what": "window", "his": true, "of": "the weather in Musterstadt"})]);
        assert_eq!(order(json!({"kind": "film"}), Some(Film::File("/holiday.mp4".into())), "/holiday.mp4"), [json!({"what": "file", "of": "/holiday.mp4", "from": 61.5})]);
        assert_eq!(order(json!({"kind": "pictures", "count": 1, "music": true}), Some(Film::Live(recorder::Target::Sound)), "this"), [json!({"what": "music"}), json!({"what": "pictures", "paths": ["/a.png"]})]);
        assert_eq!(order(json!({"kind": "count", "year": 2027}), None, ""), [json!({"what": "new_year", "year": 2027})]);
        assert_eq!(order(json!({"kind": "sign", "text": "Fire", "alert": true}), None, ""), [json!({"what": "sign", "text": "Fire", "alert": true})]);
        assert!(order(Value::Null, None, "").is_empty());
        // Paused, a film waits where it was; what is live stays away, and so does the music beneath.
        assert_eq!(order(json!({"kind": "film", "held": true}), Some(Film::File("/holiday.mp4".into())), ""), [json!({"what": "file", "of": "/holiday.mp4", "from": 61.5, "held": true})]);
        assert_eq!(order(json!({"kind": "pictures", "music": true, "held": true}), Some(Film::Live(recorder::Target::Sound)), ""), [json!({"what": "pictures", "paths": ["/a.png"], "held": true})]);
        assert!(order(json!({"kind": "music", "held": true}), Some(Film::Live(recorder::Target::Sound)), "").is_empty() && order(json!({"kind": "film", "held": true}), window(), "").is_empty());
    }

    #[test]
    fn what_is_to_stand_there_is_read() {
        let window = |of: &str| json!({"action": "show", "what": "window", "of": of});
        let shown = |what: &str| json!({"action": "show", "what": what});
        let cover = || json!({"action": "show", "what": "music", "cover": true});
        let pictures = |of: &str, query: &str| json!({"action": "show", "what": "pictures", "of": of, "query": query});
        for (name, wanted) in [
            ("my screen", window("screen")),
            ("the whole desktop", window("screen")),
            ("my second monitor", window("second monitor")),
            ("meinen bildschirm", window("screen")),
            ("this window", window("window")),
            ("the party lyrics", window("party lyrics")),
            ("my music", cover()),
            ("what is playing", cover()),
            ("meine musik", cover()),
            ("the cover", cover()),
            ("the album cover of the song", cover()),
            ("the song in large", cover()),
            ("das albumcover", cover()),
            ("the clock", shown("clock")),
            ("the new years countdown", shown("new_year")),
            ("fireworks", shown("fireworks")),
            ("the timer", json!({"action": "show", "what": "timer", "of": ""})),
            ("a timer", json!({"action": "show", "what": "timer", "of": ""})),
            ("the countdown", json!({"action": "show", "what": if crate::fireworks::last_day(chrono::Local::now().date_naive()) { "new_year" } else { "countdown" }})),
            ("what you see", window("screen")),
            ("the picture of the day", window("picture of the day")),
            ("the weather", window("weather")),
            ("the pizza timer", json!({"action": "show", "what": "timer", "of": "pizza"})),
            ("this", json!({"action": "watch", "this": true})),
            ("this video", json!({"action": "watch", "this": true, "video": true})),
            ("this picture", pictures("this", "")),
            ("my pictures", pictures("pictures", "")),
            ("my holiday pictures", pictures("", "holiday")),
            ("the pictures from yesterday", pictures("", "yesterday")),
            ("the photos in my downloads", pictures("downloads", "")),
            ("my screenshots", pictures("latest_screenshot", "")),
            ("a slideshow of my holiday pictures", pictures("", "holiday")),
            ("meine urlaubsfotos", pictures("", "urlaubs")),
            ("a video about black holes", json!({"action": "watch", "topic": "black holes", "own": false})),
        ] {
            assert_eq!(asked(name, false), wanted, "{name}");
        }
        assert_eq!(asked("thunderstruck", true), json!({"action": "watch", "topic": "thunderstruck", "own": true}));
        assert_eq!(asked("the video holiday", true), json!({"action": "watch", "topic": "the video holiday", "own": true}));
        assert_eq!(asked("the newest video in my downloads", false), json!({"action": "watch", "topic": "the newest video in my downloads", "own": true}));
        assert_eq!(asked("a movie", true), json!({"action": "watch", "topic": ""}));
        for name in ["my music", "the sound of my pc", "meine musik"] {
            assert_eq!(asked(name, true), shown("music"), "{name}: heard, not seen");
        }
        assert_eq!(asked("some music on shuffle", true), json!({"action": "show", "what": "music", "first": "turn on shuffle"}));
        assert_eq!(asked("my party playlist", true), json!({"action": "show", "what": "music", "first": "play my party playlist"}));
    }

    #[test]
    fn a_message_is_said_as_one() {
        let message = |said: &str| message(said, crate::tv::VON_OBEN, crate::tv::FROM_UPSTAIRS);
        assert_eq!(message("dinner is ready"), "Dinner is ready.");
        assert_eq!(message("I'm coming down"), "A message from upstairs: I'm coming down.");
        assert_eq!(message("ich komme gleich"), "Eine Nachricht von oben: Ich komme gleich.");
        assert_eq!(message("who wants tea?"), "Who wants tea?");
    }

    #[test]
    fn what_stands_there_is_told_with_the_time_that_is_left() {
        let turn = put(json!({"kind": "count", "at": Utc::now().timestamp_millis() + 60_000, "label": "Pizza"}), None, Vec::new());
        let told = now();
        assert!(told["show"]["ms"].as_i64().is_some_and(|ms| (59_000..=60_000).contains(&ms)) && told["show"]["n"] == turn, "{told}");
        assert!(change(turn, "label", json!("Tea")) && now()["show"]["label"] == "Tea");
        over(turn + 1);
        assert!(stands(), "another one's end");
        over(turn);
        assert!(!stands() && !change(turn, "label", json!("x")) && now() == json!({"show": null}));
        // The music goes on beneath a countdown, the same film without a gap; where its line breaks, the countdown stays.
        let sound = || Some(Film::Live(recorder::Target::Sound));
        let music = put(json!({"kind": "music"}), sound(), Vec::new());
        let count = put(json!({"kind": "count", "at": 0, "music": true}), sound(), Vec::new());
        assert!(count > music && now()["show"]["film"] == music, "{}", now());
        over(music);
        assert!(now()["show"]["kind"] == "count" && now()["show"]["music"] == false && lock().film.is_none(), "{}", now());
        over(count);
        assert!(!stands());
    }
}
