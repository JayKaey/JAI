//! "Tell me when …": JAI keeps an eye on something and speaks up once it happens.
//!
//! * download: what is downloading finishes: the browser's in the Downloads folder (Chrome and
//!   Edge `.crdownload`, Firefox `.part`, Safari `.download`, Opera `.opdownload`, `.partial`) and
//!   Steam's; with a target, that Steam game.
//! * closes / starts: an application exits ("tell me when Blender is done": a render, an export,
//!   a game's update) or starts; work: the build or the installation that runs.
//! * online: a website answers again ("tell me when GitHub is back up").
//! * over: the song or film that plays ends; played: he has closed his game.
//!
//! A watch speaks once and ends (eight at a time, twelve hours at most). While Sir is away its
//! line also reaches his phone (`away_mode` relays every alert). Watching only reads: the folder,
//! the process list, one request to the site every 30 seconds.
//!
//! An order can wait for the same things ("when the download is done, shut down the PC"): `later`
//! reads the sentence with `happening`, keeps the order, and carries it out once the watch says
//! that it has `happened`.

use crate::crash_guard::lock;
use crate::kit_games::{self, Game};
use crate::music::NowPlaying;
use crate::pattern::{re, Regex};
use crate::printer_link;
use crate::tools::str_arg;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio_util::sync::CancellationToken;
use tracing::info;

pub const TOOL: &str = "watch_and_tell";
const MAX_WATCHES: usize = 8;
const MAX_AGE: Duration = Duration::from_secs(12 * 3600);
/// … and one an order waits for: as long as an order may lie ahead (`later`).
const MAX_AGE_OF_ORDERS: Duration = Duration::from_secs(7 * 86_400);
const PARTIAL: &[&str] = &[".crdownload", ".part", ".partial", ".download", ".opdownload"];
const ONLINE_EVERY: Duration = Duration::from_secs(30);
/// How often everything watched is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(3);
/// A partial file untouched this long is not downloading (stalled, or a leftover).
const STALE: Duration = Duration::from_secs(10 * 60);

/// What people call an application → its process ("OBS" → obs64.exe).
const ALIASES: &[(&str, &str)] = &[
    ("obs", if cfg!(windows) { "obs64" } else { "obs" }),
    ("obsstudio", if cfg!(windows) { "obs64" } else { "obs" }),
    ("word", "winword"),
    ("powerpoint", "powerpnt"),
    ("minecraft", if cfg!(windows) { "javaw" } else { "java" }),
    ("vscode", "code"),
    ("visualstudiocode", "code"),
    ("visualstudio", "devenv"),
    ("edge", "msedge"),
    ("premiere", "adobepremierepro"),
    ("premierepro", "adobepremierepro"),
    ("aftereffects", "afterfx"),
    ("davinci", "resolve"),
    ("davinciresolve", "resolve"),
    ("epic", "epicgameslauncher"),
    ("epicgames", "epicgameslauncher"),
];

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
enum Kind {
    /// The partial files seen when the watch began, and the games Steam was fetching.
    Download { dir: PathBuf, waiting: HashSet<PathBuf>, since: SystemTime, games: Vec<Game> },
    /// One game of Steam's.
    Steam(Game),
    Closes { process: String },
    Starts { process: String },
    Online { url: String },
    /// What plays now: its player and its title, and how many more after it.
    Over { app: String, title: String, more: u8 },
    /// The game he is in.
    Played,
    /// The call he is in.
    Call,
    /// Sir himself, once he was away from the PC.
    Back { gone: bool },
    /// What his 3D printer prints.
    Print,
    /// The program his installer puts in.
    Installs,
    /// A reading of this PC's that crosses a bound.
    Level(Level),
}

/// "My graphics card is over 80 degrees": which reading, and which bound.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Level {
    /// "graphics card", "processor", "memory", "graphics memory".
    part: std::borrow::Cow<'static, str>,
    /// Its temperature (°C), not its load (%).
    heat: bool,
    over: bool,
    bound: f32,
}

impl Level {
    /// `words` as said behind "tell me when" ("my gpu gets hotter than 80 degrees").
    fn of(words: &str) -> Option<Level> {
        static LEVEL: LazyLock<Regex> = LazyLock::new(|| {
            const PART: &str = r"(?P<part>gpu|graphics card|video card|grafikkarte|cpu|processor|prozessor|ram|memory|arbeitsspeicher|vram|graphics memory|grafikspeicher)";
            re(&format!(
                r"^(?:(?:the|my|this|die|der|das|den|meine?r?) )?(?:(?:temperature|temp|heat|load|usage|temperatur|auslastung) (?:of|von|in) )?(?:(?:the|my|die|der|dem|das|den|meine[rm]?) )?(?:pcs )?{PART}s?(?: (?:temperature|temp|load|usage|temperatur|auslastung))?(?P<how>(?: [a-zäöüß]+){{1,5}}?) (?P<bound>\d{{1,3}}) ?(?P<unit>degrees?|grad|°c?|celsius|percent|prozent|%)(?P<end>(?: [a-zäöüß]+){{0,3}})$"
            ))
        });
        /// (All that may stand about the number; anything else is another matter: "my gpu is worth 80 percent".)
        const FILL: &[&str] = &[
            "is", "gets", "goes", "rises", "climbs", "hits", "reaches", "drops", "falls", "sinks", "cools", "down", "up", "to", "at", "than", "of", "has", "hotter", "warmer", "cooler", "colder", "over", "above", "beyond", "past", "more",
            "under", "below", "less", "back", "again", "hot", "warm", "full", "used", "celsius", "or", "wird", "ist", "steigt", "fällt", "sinkt", "geht", "hat", "erreicht", "heißer", "wärmer", "kälter", "kühler", "als", "über", "unter",
            "mehr", "weniger", "auf", "heiß", "voll", "wieder", "von", "kommt",
        ];
        const UNDER: &[&str] = &["drops", "falls", "sinks", "cools", "cooler", "colder", "under", "below", "less", "fällt", "sinkt", "kälter", "kühler", "unter", "weniger"];
        let c = LEVEL.captures(words)?;
        let about: Vec<&str> = c["how"].split_whitespace().chain(c["end"].split_whitespace()).collect();
        let heat = !matches!(&c["unit"], "percent" | "prozent" | "%");
        let part = match &c["part"] {
            "gpu" | "graphics card" | "video card" | "grafikkarte" => "graphics card",
            "cpu" | "processor" | "prozessor" => "processor",
            "vram" | "graphics memory" | "grafikspeicher" if !heat => "graphics memory",
            _ if !heat => "memory",
            _ => return None,
        };
        let bound = c["bound"].parse().ok().filter(|n| (1.0..=if heat { 110.0 } else { 100.0 }).contains(n))?;
        about.iter().all(|word| FILL.contains(word)).then(|| Level { part: part.into(), heat, over: !about.iter().any(|word| UNDER.contains(word)), bound })
    }

    fn now(&self) -> Option<f32> {
        if self.part == "processor" && self.heat {
            crate::telemetry::watch_cpu_temperature();
        }
        let pc = crate::telemetry::newest();
        match (&*self.part, self.heat) {
            ("processor", true) => pc.cpu_temp_c,
            ("processor", false) => Some(pc.cpu_usage_pct),
            ("graphics card", true) => pc.gpu?.temperature_c,
            ("graphics card", false) => pc.gpu?.utilization_pct,
            ("graphics memory", _) => pc.gpu.and_then(|gpu| Some(gpu.vram_used_mb? as f32 / gpu.vram_total_mb? as f32 * 100.0)),
            _ => Some(pc.ram_usage_pct),
        }
    }

    fn crossed(&self, now: f32) -> bool {
        if self.over { now >= self.bound } else { now <= self.bound }
    }

    fn unit(&self) -> &'static str {
        if self.heat { "degrees" } else { "percent" }
    }

    /// "your graphics card is over 80 degrees".
    fn words(&self) -> String {
        format!("your {} is {} {} {}", self.part, if self.over { "over" } else { "under" }, self.bound, self.unit())
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Watch {
    id: u64,
    kind: Kind,
    /// "your download", "Blender", "github.com", "this song".
    label: String,
    #[serde(with = "crate::goes_on::clock")]
    since: Instant,
    /// Online: when the site was last asked. Over: when its player was first not found.
    #[serde(skip)]
    last_try: Option<Instant>,
    /// He asked to be told ("tell me when …").
    tell: bool,
    /// The orders that wait for it, by their keys (`later`).
    orders: Vec<String>,
}

impl Watch {
    fn is_old(&self) -> bool {
        self.since.elapsed() > if self.orders.is_empty() { MAX_AGE } else { MAX_AGE_OF_ORDERS }
    }
}

/// What one look at a watch finds, with the line that tells it.
#[derive(Debug, PartialEq)]
enum Seen {
    NotYet,
    Done(String),
    /// It does not go on, and may yet.
    Stuck(String),
    /// It will not happen any more.
    Gone(String),
}

static WATCHES: Mutex<Vec<Watch>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);
/// Taken up after a restart, they are looked at once he knows again what runs (a game, a call, the players).
static KNOWS_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// For his next start (`goes_on`).
pub fn stands() -> Option<Value> {
    let watches = lock(&WATCHES);
    (!watches.is_empty()).then(|| json!(*watches))
}

pub fn take_up(was: Value) {
    let mut kept: Vec<Watch> = serde_json::from_value(was).unwrap_or_default();
    // (An installation ended with him, and his installer says so.)
    kept.retain(|w| w.kind != Kind::Installs);
    kept.iter_mut().for_each(|w| w.id = NEXT.fetch_add(1, Ordering::Relaxed));
    *lock(&KNOWS_AT) = Some(Instant::now() + Duration::from_secs(20));
    lock(&WATCHES).extend(kept);
}

/// Whether he looks out for what the order `key` waits for (`later`).
pub fn waits_for(key: &str) -> bool {
    lock(&WATCHES).iter().any(|w| w.orders.iter().any(|order| order == key))
}

fn spoken(display: impl AsRef<str>, line: impl AsRef<str>) -> String {
    format!("{}\nSpoken: {}", display.as_ref(), line.as_ref())
}

fn norm(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    stem.chars().filter(|c| c.is_alphanumeric()).collect()
}

fn strip_article(name: &str) -> &str {
    let mut n = name.trim();
    for lead in ["the ", "my ", "mein ", "meine ", "der ", "die ", "das "] {
        n = n.strip_prefix(lead).unwrap_or(n);
    }
    n.trim()
}

/// The application Sir named as a process stem.
fn wanted(name: &str) -> String {
    let n = norm(strip_article(name));
    ALIASES.iter().find(|(a, _)| *a == n).map(|(_, p)| p.to_string()).unwrap_or(n)
}

/// The process is the application Sir named: the same name, the name with more after it
/// ("handbrake" → HandBrake.Worker.exe), or his name with a version after it ("Blender 4.2").
fn matches_process(process: &str, wanted: &str) -> bool {
    let p = norm(process);
    let versioned = p.len() >= 4 && wanted.strip_prefix(p.as_str()).is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()));
    !wanted.is_empty() && (p == wanted || (wanted.len() >= 4 && p.starts_with(wanted)) || versioned)
}

fn running(programs: &[String], wanted: &str) -> bool {
    programs.iter().any(|name| matches_process(name, wanted))
}

/// "blender" → "Blender", "obs" → "OBS".
fn pretty(name: &str) -> String {
    let n = strip_article(name);
    if n.chars().count() <= 3 { n.to_uppercase() } else { capitalised(n) }
}

pub(crate) fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

fn is_partial(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    PARTIAL.iter().any(|s| name.ends_with(s))
}

fn partials(dir: &Path) -> HashSet<PathBuf> {
    std::fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok).map(|e| e.path()).filter(|p| is_partial(p)).collect()
}

/// A partial file written to within the last ten minutes (a growing file's write time moves with
/// every write): a download in progress, not last week's leftover or one that stalled.
fn fresh(path: &Path) -> bool {
    match std::fs::metadata(path).and_then(|m| m.modified()) {
        Ok(at) => at.elapsed().map_or(true, |age| age < STALE),
        Err(_) => false,
    }
}

/// The downloads in progress.
fn active(dir: &Path) -> HashSet<PathBuf> {
    partials(dir).into_iter().filter(|p| fresh(p)).collect()
}

/// The newest finished (non-empty) file written since the watch began.
/// A size as he says it: "14 bytes", "340 kilobytes", "4.2 megabytes", "1.5 gigabytes".
pub fn size_phrase(bytes: u64) -> String {
    let (kb, mb, gb) = (1024.0, 1024.0 * 1024.0, 1024.0 * 1024.0 * 1024.0);
    let b = bytes as f64;
    let one = |v: f64, unit: &str| if v >= 10.0 { format!("{v:.0} {unit}") } else { format!("{v:.1} {unit}") };
    if b < kb {
        format!("{bytes} bytes")
    } else if b < mb {
        format!("{:.0} kilobytes", b / kb)
    } else if b < gb {
        one(b / mb, "megabytes")
    } else {
        one(b / gb, "gigabytes")
    }
}

fn newest_since(dir: &Path, since: SystemTime) -> Option<(String, u64)> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| !is_partial(&e.path()))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let modified = meta.modified().ok()?;
            (meta.is_file() && meta.len() > 0 && modified >= since).then(|| (modified, e.file_name().to_string_lossy().into_owned(), meta.len()))
        })
        .max_by_key(|(t, _, _)| *t)
        .map(|(_, name, len)| (name, len))
}

fn download_done(dir: &Path, waiting: &HashSet<PathBuf>, since: SystemTime) -> Seen {
    // Still going: a file it waits for is still being written, or a partial file appeared since
    // (Chrome renames "Unconfirmed 123.crdownload" once it knows the name; a second download).
    if waiting.iter().any(|p| fresh(p)) || active(dir).iter().any(|p| !waiting.contains(p)) {
        return Seen::NotYet;
    }
    match newest_since(dir, since) {
        // (Another file came, but one it waits for lies there half: only the stuck one is told.)
        _ if waiting.iter().any(|p| p.exists()) => Seen::Stuck("Your download seems stuck, Sir: nothing has arrived for ten minutes.".into()),
        Some((file, len)) => Seen::Done(format!("Your download is finished, Sir: {file}, {}.", size_phrase(len))),
        None => Seen::Gone("Your download has stopped, Sir, but there's no finished file; it may have been cancelled.".into()),
    }
}

/// Steam's side of it: every one of `games` is there, or no longer wanted.
fn games_done(games: &[Game]) -> Seen {
    let states: Vec<(&Game, Option<bool>)> = games.iter().map(|g| (g, kit_games::downloaded(g))).collect();
    if states.iter().any(|(_, state)| *state == Some(false)) {
        return Seen::NotYet;
    }
    let there: Vec<String> = states.iter().filter(|(_, state)| *state == Some(true)).map(|(g, _)| kit_games::plain(&g.name)).collect();
    if there.is_empty() {
        return Seen::Gone("The download in Steam was cancelled, Sir.".into());
    }
    Seen::Done(format!("{} {} finished downloading, Sir.", crate::briefing::join_and(&there), if there.len() == 1 { "has" } else { "have" }))
}

/// The browser's downloads and Steam's together: both are waited for.
fn downloads_done(dir: &Path, waiting: &HashSet<PathBuf>, since: SystemTime, games: &[Game]) -> Seen {
    let browser = || download_done(dir, waiting, since);
    if games.is_empty() {
        return browser();
    }
    match games_done(games) {
        Seen::NotYet => Seen::NotYet,
        steam if waiting.is_empty() => steam,
        _ => browser(),
    }
}

/// When what plays (`title` when the watch began) ends: within the next look, or it has (zero).
/// None: it goes on. Paused in the middle it is not over, paused at its end it is.
fn ends_in(now: &NowPlaying, title: &str) -> Option<Duration> {
    let plays = now.title.trim();
    if plays != title {
        return (!plays.is_empty()).then_some(Duration::ZERO);
    }
    let rate = now.rate.filter(|r| *r > 0.0).unwrap_or(1.0);
    let since = now.position_at.filter(|_| now.playing).map_or(0.0, |at| at.elapsed().as_secs_f32());
    let left = (now.length.filter(|l| *l > 0.0)? - now.position? - since * rate).max(0.0) / rate;
    if !now.playing {
        return (left < 1.5).then_some(Duration::ZERO);
    }
    // (A breath before the end: what comes next does not begin first.)
    (left <= LOOK_EVERY.as_secs_f32() + 0.5).then(|| Duration::from_secs_f32((left - 0.4).max(0.0)))
}

/// A website Sir named: (address, how to say it). "github" → github.com.
fn url_of(target: &str) -> Option<(String, String)> {
    let t = strip_article(target).trim_end_matches('/').to_lowercase();
    if t.is_empty() {
        return None;
    }
    if let Some(rest) = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")) {
        return Some((t.clone(), rest.split('/').next().unwrap_or(rest).to_string()));
    }
    if t.contains(' ') && !t.contains('.') {
        return None;
    }
    let host = if t.contains('.') { t.replace(' ', "") } else { format!("{t}.com") };
    host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')).then(|| (format!("https://{host}"), host))
}

async fn reachable(url: &str) -> bool {
    let Ok(client) = reqwest::Client::builder().timeout(Duration::from_secs(10)).build() else { return false };
    client.get(url).send().await.is_ok_and(|r| r.status().as_u16() < 500)
}

/// Begins a watch, for Sir to be told or for an order that waits (its key).
fn add(kind: Kind, label: &str, order: Option<&str>) -> Result<u64, String> {
    let mut watches = lock(&WATCHES);
    watches.retain(|w| !w.is_old());
    // One download watch covers every download (asked twice, it would speak twice).
    let at = match watches.iter().position(|w| w.kind == kind || matches!((&w.kind, &kind), (Kind::Download { .. }, Kind::Download { .. }))) {
        Some(at) => at,
        None if watches.len() >= MAX_WATCHES => return Err("I'm already keeping an eye on eight things for you, Sir. Shall I drop one?".into()),
        None => {
            info!("[WATCH] {label}");
            watches.push(Watch { id: NEXT.fetch_add(1, Ordering::Relaxed), kind, label: label.to_string(), since: Instant::now(), last_try: None, tell: false, orders: Vec::new() });
            watches.len() - 1
        }
    };
    match order {
        Some(key) => watches[at].orders.push(key.to_string()),
        None => watches[at].tell = true,
    }
    Ok(watches[at].id)
}

/// A watch that has ended, as it stands by now.
fn take(id: u64) -> Option<Watch> {
    let mut watches = lock(&WATCHES);
    let at = watches.iter().position(|w| w.id == id)?;
    Some(watches.remove(at))
}

/// The orders of these keys wait no longer: nobody looks for them.
pub fn forget(keys: &[String]) {
    let mut watches = lock(&WATCHES);
    for w in watches.iter_mut() {
        w.orders.retain(|key| !keys.contains(key));
    }
    watches.retain(|w| w.tell || !w.orders.is_empty());
}

fn describe(w: &Watch) -> String {
    match &w.kind {
        Kind::Download { .. } => "your download to finish".into(),
        Kind::Steam(_) => format!("{} to finish downloading", w.label),
        Kind::Closes { .. } if w.label.starts_with("the ") => format!("{} to finish", w.label),
        Kind::Closes { .. } => format!("{} to close", w.label),
        Kind::Starts { .. } => format!("{} to start", w.label),
        Kind::Online { .. } => format!("{} to come back up", w.label),
        Kind::Over { .. } => format!("{} to end", w.label),
        Kind::Played => "your game to end".into(),
        Kind::Call => "your call to end".into(),
        Kind::Back { .. } => "you to come back".into(),
        Kind::Print => "your print to finish".into(),
        Kind::Installs => format!("{} to be installed", w.label),
        Kind::Level(level) => format!("the moment {}", level.words()),
    }
}

/// How many downloads run (a shutdown would cut them short).
pub fn downloads_running() -> usize {
    active(&crate::features::user_folder("Downloads")).len() + kit_games::downloading().len()
}

/// The model's live context while something is watched.
pub fn live_context() -> String {
    let watches = lock(&WATCHES);
    if watches.is_empty() {
        return String::new();
    }
    format!("Watching for Sir (watch_and_tell): {}.\n", watches.iter().map(describe).collect::<Vec<_>>().join("; "))
}

/// One look at every watch; the lines of those that happened.
async fn check() -> Vec<String> {
    let watches = lock(&WATCHES).clone();
    if watches.is_empty() || lock(&KNOWS_AT).is_some_and(|at| Instant::now() < at) {
        return Vec::new();
    }
    let programs = if watches.iter().any(|w| matches!(w.kind, Kind::Closes { .. } | Kind::Starts { .. })) { crate::platform::programs() } else { Vec::new() };
    let mut said = Vec::new();
    for w in watches {
        if w.is_old() {
            crate::later::called_off(&take(w.id).map(|w| w.orders).unwrap_or_default());
            continue;
        }
        let when = |happened: bool, line: String| if happened { Seen::Done(line) } else { Seen::NotYet };
        let tried = |at: Option<Instant>| {
            if let Some(x) = lock(&WATCHES).iter_mut().find(|x| x.id == w.id) {
                x.last_try = at;
            }
        };
        let seen = match &w.kind {
            Kind::Download { dir, waiting, since, games } => downloads_done(dir, waiting, *since, games),
            Kind::Steam(game) => games_done(std::slice::from_ref(game)),
            Kind::Closes { process } if w.label.starts_with("the ") => when(!running(&programs, process), format!("{} is done, Sir.", capitalised(&w.label))),
            Kind::Closes { process } => when(!running(&programs, process), format!("{} has closed, Sir.", w.label)),
            Kind::Starts { process } => when(running(&programs, process), format!("{} is running now, Sir.", w.label)),
            Kind::Online { .. } | Kind::Print if w.last_try.is_some_and(|t| t.elapsed() < ONLINE_EVERY) => Seen::NotYet,
            Kind::Online { url } => {
                tried(Some(Instant::now()));
                when(reachable(url).await, format!("{} is back up, Sir.", w.label))
            }
            // ("After three songs": the next of them has begun.)
            Kind::Over { app, title, more } if *more > 0 => {
                if let Some(now) = crate::music::session_of(app).await.map(|now| now.title.trim().to_string()).filter(|now| !now.is_empty() && now != title) {
                    if let Some(x) = lock(&WATCHES).iter_mut().find(|x| x.id == w.id) {
                        x.kind = Kind::Over { app: app.clone(), title: now, more: more - 1 };
                    }
                }
                Seen::NotYet
            }
            Kind::Over { app, title, .. } => {
                let now = crate::music::session_of(app).await;
                let left = match &now {
                    Some(now) => ends_in(now, title),
                    // (One answer that did not come is no end of the film: the next look decides.)
                    None => w.last_try.map(|_| Duration::ZERO),
                };
                tried(now.is_none().then(Instant::now));
                if let Some(left) = left {
                    tokio::time::sleep(left).await;
                }
                when(left.is_some(), format!("{} is over, Sir.", capitalised(&w.label)))
            }
            Kind::Played => when(kit_games::playing().is_none(), "Your game is over, Sir.".into()),
            Kind::Call => when(!crate::call_mode::in_call(), "Your call is over, Sir.".into()),
            Kind::Back { gone } => {
                let idle = crate::platform::idle_seconds().unwrap_or(0);
                if let Some(x) = lock(&WATCHES).iter_mut().find(|x| x.id == w.id).filter(|_| !gone && idle >= 60) {
                    x.kind = Kind::Back { gone: true };
                }
                when(*gone && idle < 10, "Welcome back, Sir.".into())
            }
            // (How it went the installer tells itself.)
            Kind::Installs => match crate::github_install::view(|v| v.state) {
                crate::github_install::State::Working => Seen::NotYet,
                crate::github_install::State::Done => Seen::Done(String::new()),
                _ => Seen::Gone(format!("{} isn't installed, Sir.", w.label)),
            },
            Kind::Level(level) => match level.now().filter(|now| level.crossed(*now)) {
                // (A load leaps about: it is to stand there for two looks.)
                Some(_) if !level.heat && w.last_try.is_none() => {
                    tried(Some(Instant::now()));
                    Seen::NotYet
                }
                Some(now) => Seen::Done(format!("Your {} is at {now:.0} {}, Sir.", level.part, level.unit())),
                None => {
                    tried(None);
                    Seen::NotYet
                }
            },
            Kind::Print => {
                tried(Some(Instant::now()));
                match tokio::task::spawn_blocking(printer_link::look).await {
                    Ok(printer_link::Look::Done) => Seen::Done("Your print is done, Sir.".into()),
                    Ok(printer_link::Look::Stopped(line)) => Seen::Gone(line),
                    // (Out of filament, say: told, and watched on.)
                    Ok(printer_link::Look::Paused(line)) => {
                        said.extend(w.tell.then_some(line));
                        Seen::NotYet
                    }
                    _ => Seen::NotYet,
                }
            }
        };
        match seen {
            Seen::NotYet => {}
            Seen::Done(line) => {
                info!("[WATCH] Done: {}", describe(&w));
                let Some(w) = take(w.id) else { continue };
                crate::later::happened(&w.orders, matches!(w.kind, Kind::Over { .. }), chrono::Local::now());
                said.extend(w.tell.then_some(line).filter(|line| !line.is_empty()));
            }
            // (Told once; an order goes on waiting: it may go on.)
            Seen::Stuck(line) => {
                let mut watches = lock(&WATCHES);
                if let Some(x) = watches.iter_mut().find(|x| x.id == w.id) {
                    said.extend(std::mem::take(&mut x.tell).then_some(line));
                }
                watches.retain(|x| x.tell || !x.orders.is_empty());
            }
            Seen::Gone(line) => {
                info!("[WATCH] Gone: {}", describe(&w));
                let orders = crate::later::called_off(&take(w.id).map(|w| w.orders).unwrap_or_default());
                if !orders.is_empty() {
                    said.push(format!("{line} What waited for it is called off: {}.", orders.join("; ")));
                } else if w.tell {
                    said.push(line);
                }
            }
        }
    }
    said
}

/// Looks every three seconds while anything is watched.
pub fn start(stop: CancellationToken) {
    if cfg!(test) {
        return;
    }
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(LOOK_EVERY);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = stop.cancelled() => return,
                _ = tick.tick() => {}
            }
            for line in check().await {
                crate::announcements::say(line);
            }
        }
    });
}

// ------------------------------------------------------------- an order that waits ----

/// "The download is done", "the downloads have finished", "it has finished downloading", "der
/// Download fertig ist"; after "after" and "nach" the download alone.
static DOWNLOAD_DONE: LazyLock<Regex> = LazyLock::new(|| {
    const ALL: &str = "(?: (?:all|both|finally|completely|fully))*";
    re(&format!(
        r"^(?:when|once|after|if|as soon as) (?:(?:the|my|this|that|these|those|all|both) )*(?:(?:steam |browser )?downloads?|downloading)(?: (?:is|are|has|have))?{ALL}(?: been)? (?:done|finished|completed?|over|ready|through|finishes|finish|completes|ends|end)$|^(?:when|once|after|if|as soon as) (?:(?:the|my|this|that|these|those|all|both) )*(?:files?|everything|it|its|they|theyre|that|thats|movies?|films?|videos?|games?|updates?)(?: (?:is|are|has|have))?{ALL}(?: been)? (?:downloaded|(?:done|finished) downloading|finishes downloading)$|^(?:when|once|after) (?:youre|you are|im|i am) (?:done|finished) downloading$|^after (?:(?:the|my|this|that|these|those|all) )*downloads?$|^(?:wenn|sobald|nachdem|falls) (?:(?:der|die|mein|meine|dieser|diese|alle|beide) )*downloads? (?:(?:komplett|ganz|endlich|vollständig|alle) )*(?:fertig|abgeschlossen|durch|beendet|vorbei|komplett|vollständig)(?: (?:ist|sind|hat|haben))?$|^(?:wenn|sobald|nachdem|falls) (?:(?:der|die|das|mein|meine|alle) )*(?:datei|dateien|alles|er|es|sie|film|video|spiel|spiele|update) (?:(?:fertig|komplett|ganz|vollständig) )*(?:heruntergeladen|runtergeladen|gedownloadet|geladen)(?: (?:ist|sind|hat|haben|wurde|wurden))?$|^nach (?:dem|meinem|den|meinen|diesem) downloads?$"
    ))
});
/// "The print is done", "my printer has finished", "der Druck fertig ist"; after "after" the
/// print alone.
static PRINT_DONE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:when|once|after|if|as soon as) (?:(?:the|my|this|that) )*(?:3 ?d )?(?:print|print job|printing|printer)(?: (?:is|has|has been))?(?: (?:all|finally|completely))? (?:done|finished|finishes|complete|completed|over|ready|through)$|^after (?:(?:the|my|this|that) )+(?:3 ?d )?print$|^(?:wenn|sobald|nachdem|falls) (?:(?:der|mein|dieser) )+(?:3 ?d )?(?:druck|drucker) (?:fertig|durch|vorbei)(?: ist)?$")
});
/// "The build is done", "the installation has finished", "das Update fertig ist".
static WORK_DONE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:when|once|after|if|as soon as|wenn|sobald|nachdem|falls) (?:(?:the|my|this|der|die|das|mein|meine|dieser|dieses|diese|system) )*(?P<what>build|compile|compiling|compilation|installation|install|update|updates|kompilieren|aktualisierung) (?:is |are |has |have )?(?:done|finished|completed?|over|ready|through|finishes|completes|fertig(?: ist| sind)?|durch(?: ist)?|abgeschlossen(?: ist)?)$")
});
/// "This song is over", "the film ends", "das Lied vorbei ist"; after "after" and "nach" the
/// song alone.
static OVER: LazyLock<Regex> = LazyLock::new(|| {
    const EN: &str = "song|track|tune|video|clip|film|movie|episode|show|podcast";
    const DE: &str = "lied|song|titel|track|video|clip|film|folge|episode|podcast|serie";
    re(&format!(
        r"^(?:when|once|after|if|as soon as) (?:(?:this|the|that|current) )+(?P<en>{EN}|one) (?:is (?:over|done|finished|through)|has (?:ended|finished)|ends|finishes|stops)$|^after (?:(?:this|the|that|current) )+(?P<en2>{EN}|one)$|^(?:wenn|sobald|nachdem|falls) (?:(?:dieses|dieser|diese|das|der|die|aktuelle|laufende) )+(?P<de>{DE}) (?:(?:vorbei|zu ende|aus|fertig|durch|rum)(?: ist)?|endet|aufhört)$|^nach (?:(?:diesem|dieser|dem|der|aktuellen|laufenden) )+(?P<de2>{DE})$"
    ))
});
/// "I'm done playing", "I stop playing", "after this game", "ich fertig gespielt habe".
static PLAYED: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:when|once|after|if|as soon as) (?:i am |im |ive |i have |i )(?:done|finished|finish|through|stop|stopped|quit)(?: with)?(?: (?:playing|gaming|the game|this game|my game))(?: .{2,30})?$|^(?:when|once|after|if|as soon as) i (?:close|closed|quit|leave|exit) (?:the|this|my) game$|^(?:when|once|after|if|as soon as) (?:the|this|my) game (?:is (?:over|done|finished|closed)|ends|closes|has (?:ended|closed|finished))$|^after (?:(?:the|this|my) game|gaming|playing)$|^(?:wenn|sobald|nachdem|falls) ich (?:fertig gespielt habe|fertig gezockt habe|mit (?:dem )?(?:spielen|zocken|spiel) fertig bin|aufhöre zu (?:spielen|zocken)|(?:das|mein) spiel (?:schließe|beende|zumache))$|^(?:wenn|sobald|nachdem|falls) (?:das|mein|dieses) spiel (?:(?:vorbei|zu ende|aus|zu|fertig|beendet|geschlossen)(?: ist)?|endet)$|^nach (?:dem|diesem|meinem) (?:spiel|spielen|zocken)$")
});
/// "The call is over", "I hang up", "nach dem Telefonat".
static CALL_OVER: LazyLock<Regex> = LazyLock::new(|| {
    const EN: &str = "(?:(?:phone |discord |video |voice |zoom |teams )?(?:call|chat|meeting|conference)|phone conversation)";
    const DE: &str = "(?:anruf|telefonat|gespräch|telefongespräch|call|meeting|videoanruf|konferenz)";
    re(&format!(
        r"^(?:when|once|after|if|as soon as) (?:the|my|this|that|our) {EN} (?:is (?:over|done|finished|through)|has (?:ended|finished)|ends|finishes)$|^(?:when|once|after|if|as soon as) (?:im|i am|i|ive|i have) (?:done with (?:the|my|this) {EN}|off the (?:phone|call)|(?:hang|hung) up|(?:leave|left) (?:the|my|this) {EN}|(?:done|finished) (?:talking|calling)|(?:get|got) off the (?:phone|call))$|^after (?:the|my|this|that) {EN}$|^(?:wenn|sobald|nachdem|falls) (?:der|die|das|mein|dieser|dieses|unser) {DE} (?:vorbei|zu ende|beendet|fertig) ist$|^(?:wenn|sobald|nachdem|falls) ich (?:auflege|aufgelegt habe|fertig telefoniert habe)$|^nach (?:dem|diesem|meinem|der|dieser) {DE}$"
    ))
});
/// "Elden Ring is downloaded", "Hades has finished installing", "Hades heruntergeladen ist".
static NAMED_DOWNLOAD: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:when|once|after|if|as soon as) (?P<en>.{2,50}?) (?:is |has |has been |is done |is finished |has finished |finishes )(?:downloaded|installed|downloading|installing)$|^(?:when|once|after|if|as soon as) (?:the )?(?P<en2>.{2,50}?) download (?:is |has )?(?:done|finished|over|complete|completed|finishes)$|^(?:wenn|sobald|nachdem|falls) (?P<de>.{2,50}?) (?:fertig )?(?:heruntergeladen|runtergeladen|gedownloadet|geladen|installiert)(?: ist| hat| wurde)?$")
});
/// "The timer is done", "my pasta timer rings", "der Timer abgelaufen ist": a timer of his.
static TIMER: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:when|once|after|if|as soon as) (?:the|my|this|that) (?:(?P<en>\w+(?: \w+)?) )?(?:timer|countdown) (?:is (?:done|over|up|finished|through|out)|(?:has )?(?:ends|ended|rings|rang|finishes|finished|expires|expired|runs out|run out|goes off))$|^after (?:the|my|this|that) (?:(?P<en2>\w+(?: \w+)?) )?(?:timer|countdown)$|^(?:wenn|sobald|nachdem|falls) (?:der|mein|dieser) (?:(?P<de>\w+)[ -])?(?:timer|countdown) (?:(?:abgelaufen|fertig|vorbei|durch|um|aus|zu ende)(?: ist)?|klingelt|abläuft|endet)$|^nach (?:dem|meinem|diesem) (?:(?P<de2>\w+)[ -])?(?:timer|countdown)$")
});
/// "The pizza is done", "Blender is done" while no Blender runs: something he cannot watch.
static OTHER_DONE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:when|once|after|if|as soon as) (?P<en>\S+(?: \S+){0,6}?) is (?:done|finished|over|ready|complete)$|^(?:wenn|sobald|nachdem|falls) (?P<de>\S+(?: \S+){0,6}?) (?:fertig|vorbei|zu ende|durch) ist$")
});

/// What the words of a condition wait for, as this module's arguments ("when the download is
/// done", "after this song", "sobald GitHub wieder online ist"); None: they are no condition, or
/// one that has a rule of its own ("when Discord closes, …" is for every time).
pub fn happening(words: &str) -> Option<Value> {
    if let Some(rest) = ["when ", "once ", "if ", "as soon as ", "wenn ", "sobald ", "falls "].iter().find_map(|lead| words.strip_prefix(lead)).filter(|rest| Level::of(rest).is_some()) {
        return Some(json!({"watch": "level", "target": rest}));
    }
    if DOWNLOAD_DONE.is_match(words) {
        return Some(json!({"watch": "download"}));
    }
    if PRINT_DONE.is_match(words) {
        return Some(json!({"watch": "print"}));
    }
    if ["when its installed", "when it is installed", "once its installed", "once it is installed", "wenn es installiert ist", "sobald es installiert ist"].contains(&words) {
        return Some(json!({"watch": "work", "target": "installed"}));
    }
    if WORK_DONE.is_match(words) {
        return Some(json!({"watch": "work", "target": WORK_DONE.captures(words)?["what"].to_string()}));
    }
    if let Some(c) = OVER.captures(words) {
        let en = c.name("en").or(c.name("en2")).map(|m| m.as_str().replace("one", "song"));
        let what = en.or_else(|| Some(match c.name("de").or(c.name("de2"))?.as_str() { "lied" | "titel" => "song", "folge" | "serie" => "episode", other => other }.to_string()))?;
        return Some(json!({"watch": "over", "target": what}));
    }
    // ("After three songs", "nach drei Liedern".)
    static SONGS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:after|in|nach) (?:the next |another |den nächsten )?(\S+) (?:more |weiteren )?(?:songs|tracks|liedern|titeln)$"));
    if let Some(songs) = SONGS.captures(words).and_then(|c| c[1].parse::<u32>().ok().or_else(|| crate::listening_lock::number_word(&c[1]).map(|n| n as u32))).filter(|n| (2..=30).contains(n)) {
        return Some(json!({"watch": "over", "target": format!("{songs} songs")}));
    }
    if PLAYED.is_match(words) {
        return Some(json!({"watch": "played"}));
    }
    if CALL_OVER.is_match(words) {
        return Some(json!({"watch": "call"}));
    }
    if let Some(c) = TIMER.captures(words) {
        let name = ["en", "en2", "de", "de2"].iter().find_map(|n| c.name(n)).map_or("", |m| m.as_str());
        return Some(json!({"watch": "timer", "target": name}));
    }
    if let Some(c) = NAMED_DOWNLOAD.captures(words) {
        let name = c.name("en").or(c.name("en2")).or(c.name("de"))?.as_str();
        // (Steam's, by its name; else whatever the browser fetches.)
        return Some(match kit_games::find(strip_article(name)).filter(|g| g.manifest.is_some()) {
            Some(game) => json!({"watch": "download", "target": kit_games::plain(&game.name)}),
            None => json!({"watch": "download"}),
        });
    }
    let rest = ["when ", "once ", "after ", "if ", "as soon as ", "wenn ", "sobald ", "nachdem ", "falls "].iter().find_map(|lead| words.strip_prefix(lead))?;
    if let Some(site) = back_online(rest) {
        return Some(json!({"watch": "online", "target": site}));
    }
    // ("When Discord closes" is a rule for every time: `kit_notes`.)
    if let Some(app) = finished_program(rest).filter(|_| !rest.ends_with(" closes") && !rest.ends_with(" quits") && !rest.ends_with(" exits") && !rest.ends_with(" is closed") && !rest.ends_with(" beendet ist") && !rest.ends_with(" geschlossen ist")) {
        return Some(json!({"watch": "closes", "target": app}));
    }
    let c = OTHER_DONE.captures(words)?;
    let what = c.name("en").or(c.name("de"))?.as_str();
    // (An alarm is asked for by its own name.)
    (!["alarm", "wecker"].iter().any(|word| what.contains(word))).then(|| json!({"watch": "unknown", "target": what}))
}

/// "GitHub is back up" → "github".
fn back_online(rest: &str) -> Option<&str> {
    const TAILS: &[&str] = &[" is back up", " is back online", " is up again", " is online again", " is reachable again", " works again", " is working again", " wieder online ist", " wieder erreichbar ist", " wieder geht", " wieder funktioniert"];
    TAILS.iter().find_map(|tail| rest.strip_suffix(tail)).map(strip_article).filter(|name| url_of(name).is_some())
}

/// "Blender is done" → "blender", while a program of that name runs ("the pizza is done" is a
/// timer).
fn finished_program(rest: &str) -> Option<&str> {
    const TAILS: &[&str] = &[" is done", " is finished", " finishes", " is closed", " closes", " exits", " quits", " has closed", " has finished", " is done rendering", " finished rendering", " is done exporting", " fertig ist", " zu ist", " beendet ist", " geschlossen ist", " sich schließt"];
    TAILS.iter().find_map(|tail| rest.strip_suffix(tail)).map(strip_article).filter(|name| !name.is_empty() && name.split_whitespace().count() <= 3 && running(&crate::platform::programs(), &wanted(name)))
}

/// Something to be watched, found where it stands: its words for an order that waits, and what
/// "it" is in that order ("when Hades is downloaded, start it").
#[derive(Debug)]
pub struct Wait {
    kind: Kind,
    label: String,
    /// "when your download is done".
    pub told: String,
    pub it: Option<String>,
}

/// Why there is nothing to wait for, as he says it (without the "Sir").
#[derive(Debug, PartialEq)]
pub enum Nothing {
    /// It has happened already.
    Already(String),
    No(String),
}

/// Looks for what `watch` and `target` name (`happening`).
pub async fn look(watch: &str, target: &str) -> Result<Wait, Nothing> {
    let no = |line: String| Err(Nothing::No(line));
    // ("When everything is done": the downloads that run, else the build or the installation.)
    let (watch, target) = match (watch, target) {
        ("unknown", "it" | "that" | "everything" | "es" | "das") | ("work", "installation" | "install" | "installed") if crate::github_install::running() => ("install", ""),
        ("unknown", "everything" | "all" | "it" | "that" | "this" | "alles" | "es" | "das") => (if downloads_running() > 0 { "download" } else { "work" }, ""),
        named => named,
    };
    let wait = |kind: Kind, label: &str, told: String, it: Option<String>| Ok(Wait { kind, label: label.to_string(), told, it });
    match watch {
        "download" if !target.is_empty() => {
            let Some(game) = kit_games::find(target).filter(|g| g.manifest.is_some()) else { return no(format!("I can't find a Steam download of {target}")) };
            let name = kit_games::plain(&game.name);
            if kit_games::downloaded(&game) == Some(true) {
                return Err(Nothing::Already(format!("{name} is installed already")));
            }
            wait(Kind::Steam(game), &name, format!("when {name} is downloaded"), Some(name.clone()))
        }
        "download" => {
            let dir = crate::features::user_folder("Downloads");
            let (waiting, games) = (active(&dir), kit_games::downloading());
            let (label, are) = match (waiting.len(), games.as_slice()) {
                (0, []) => return no("I see no download in progress, neither in your Downloads folder nor in Steam".into()),
                (1, []) | (0, [_]) => ("your download", "is"),
                _ => ("your downloads", "are"),
            };
            let it = match games.as_slice() {
                [] => Some("my last download".to_string()),
                [one] if waiting.is_empty() => Some(kit_games::plain(&one.name)),
                _ => None,
            };
            wait(Kind::Download { dir, waiting, since: SystemTime::now() - Duration::from_secs(5), games }, label, format!("when {label} {are} done"), it)
        }
        "install" => {
            let name = crate::github_install::view(|v| v.title.clone());
            wait(Kind::Installs, &name, format!("when {name} is installed"), Some(name.clone()))
        }
        "work" => {
            let programs = crate::platform::programs();
            let Some((process, what)) = crate::ask_first::busy_with(&programs) else {
                return no(if target.is_empty() { "I see nothing running that I could wait for".into() } else { format!("I see no {target} running") });
            };
            let label = what.replacen("a ", "the ", 1).replacen("an ", "the ", 1);
            wait(Kind::Closes { process: process.to_string() }, &label, format!("when {label} is done"), None)
        }
        "closes" | "starts" => {
            let (process, label) = (wanted(target), pretty(target));
            if process.is_empty() {
                return no("I did not catch which application".into());
            }
            match (watch, running(&crate::platform::programs(), &process)) {
                ("closes", false) => no(format!("{label} isn't running")),
                ("closes", true) => wait(Kind::Closes { process }, &label, format!("when {label} has closed"), Some(label.clone())),
                (_, true) => Err(Nothing::Already(format!("{label} is already running"))),
                (_, false) => wait(Kind::Starts { process }, &label, format!("when {label} starts"), Some(label.clone())),
            }
        }
        "online" => {
            let Some((url, host)) = url_of(target) else { return no("I did not catch which website".into()) };
            if reachable(&url).await {
                return Err(Nothing::Already(format!("{host} is up right now")));
            }
            wait(Kind::Online { url }, &host, format!("when {host} is back up"), Some(host.clone()))
        }
        "over" => {
            // ("3 songs": this one and two more.)
            let songs = target.strip_suffix(" songs").and_then(|n| n.parse::<u8>().ok()).unwrap_or(1).max(1);
            let what = if target.is_empty() || songs > 1 { "song" } else { target };
            match crate::music::playing_now(matches!(what, "song" | "track" | "tune")).await {
                Some(now) => {
                    let kind = Kind::Over { app: now.app.clone(), title: now.title.trim().to_string(), more: songs - 1 };
                    let (label, when) = if songs > 1 { (format!("these {songs} songs"), format!("after {songs} songs, this one included")) } else { (format!("this {what}"), format!("when this {what} is over")) };
                    wait(kind, &label, when, None)
                }
                None => no("Nothing is playing".into()),
            }
        }
        "played" => match kit_games::playing() {
            Some(_) => wait(Kind::Played, "your game", "when you are done playing".into(), None),
            None => no("No game is running".into()),
        },
        "call" if crate::call_mode::in_call() => wait(Kind::Call, "your call", "when your call is over".into(), None),
        "call" => no("I see no call going on".into()),
        "back" => wait(Kind::Back { gone: false }, "you", "when you are back".into(), None),
        "level" => {
            let Some(level) = Level::of(target) else { return no("I did not catch which reading".into()) };
            match level.now() {
                None => no(format!("I can't read your {}'s {}", level.part, if level.heat { "temperature" } else { "load" })),
                Some(now) if level.heat && level.crossed(now) => Err(Nothing::Already(format!("Your {} is at {now:.0} degrees already", level.part))),
                Some(_) => wait(Kind::Level(level.clone()), &level.part, format!("when {}", level.words()), None),
            }
        }
        "print" => match tokio::task::spawn_blocking(printer_link::prints).await {
            Ok(Err(line)) => no(line.split(" Shall I").next().unwrap_or_default().replace(", Sir", "").trim_end_matches('.').to_string()),
            _ => wait(Kind::Print, "your print", "when your print is done".into(), None),
        },
        _ => no(format!("I can't tell when {target} is done")),
    }
}

/// Watches it for an order that waits (`later`: its key).
pub fn wait(found: Wait, order: &str) -> Result<(), String> {
    add(found.kind, &found.label, Some(order)).map(drop)
}

// ---------------------------------------------------------------------- tool ----

pub fn is_tool(name: &str) -> bool {
    name == TOOL
}

pub fn definitions() -> Vec<Value> {
    vec![json!({"type": "function", "function": {
        "name": TOOL,
        "description": "Keeps an eye on something and tells Sir once it happens. download: the download in his browser or in Steam finishes (`target`: one Steam game). closes: the application `target` exits (a render, an export, a game's update). work: the build or installation that runs is done. starts: `target` starts. level: the graphics card, processor or memory crosses a bound (`target`: gpu is over 80 degrees). online: the website `target` answers again. over: the song or film that plays ends. played: his game ends. call: the call he is in ends. list: what is being watched. cancel: stop watching (`target`, or everything).",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["download", "closes", "work", "starts", "online", "over", "played", "call", "print", "level", "list", "cancel"]},
            "target": {"type": "string", "description": "the application, website or game"}
        }, "required": ["action"]}
    }})]
}

/// "Tell me when my download is done", "tell me when Blender is finished" (only while it runs),
/// "sag mir wenn GitHub wieder online ist".
pub fn intent(s: &str) -> Option<Value> {
    // ("Stop watching my graphics card".)
    static NO_MORE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop|quit) watching (?P<en>(?:(?:my|the) )?[a-z ]+)$|^(?:beobachte|überwache) (?P<de>(?:(?:meine?n?|die|den) )?[a-zäöü]+) nicht mehr$"));
    if let Some(level) = NO_MORE.captures(s).and_then(|c| Level::of(&format!("{} is over 50 percent", c.name("en").or(c.name("de"))?.as_str()))) {
        return Some(json!({ "action": "cancel", "target": level.part }));
    }
    // ("Warn me if my GPU gets hotter than 80 degrees".)
    static LEVEL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:warn|alert|tell|notify|ping|remind) me (?:when|if|once|as soon as|whenever) (?P<en>.+)$|^let me know (?:when|if|once|as soon as|whenever) (?P<en2>.+)$|^(?:warne? mich|sag(?:e)? mir(?: bescheid)?|sag(?:e)? bescheid|gib (?:mir )?bescheid|melde dich|erinnere? mich) (?:wenn|sobald|falls) (?P<de>.+)$"));
    if let Some(level) = LEVEL.captures(s).and_then(|c| Some(["en", "en2", "de"].iter().find_map(|n| c.name(n))?.as_str().to_string())).filter(|words| Level::of(words).is_some()) {
        return Some(json!({ "action": "level", "target": level }));
    }
    const LEADS: &[&str] = &["remind me when ", "erinnere mich wenn ", "tell me when ", "let me know when ", "notify me when ", "ping me when ", "alert me when ", "sag mir wenn ", "sag mir bescheid wenn ", "gib mir bescheid wenn ", "sag bescheid wenn ", "gib bescheid wenn ", "melde dich wenn "];
    let Some(rest) = LEADS.iter().find_map(|l| s.find(l).map(|i| s[i + l.len()..].trim())) else {
        // "When the download is done, tell me."
        let (what, _) = crate::later::once(s).filter(|(what, rest)| what["watch"] != "unknown" && crate::kit_notes::is_tell_me(rest))?;
        return Some(json!({ "action": what["watch"], "target": what["target"] }));
    };
    let rest = rest.trim_end_matches(" jai").trim();
    // ("Remind me when I'm back to check the download": what he is to be reminded of is no happening.)
    let rest = if ["remind me when ", "erinnere mich wenn "].iter().any(|lead| s.contains(lead)) {
        if crate::reminders::parse_back(s).is_some() {
            return None;
        }
        rest.split(" to ").next().unwrap_or(rest)
    } else {
        rest
    };
    if ["download", "herunterladen", "heruntergeladen", "runtergeladen"].iter().any(|w| rest.contains(w)) {
        return Some(json!({ "action": "download" }));
    }
    if let Some(site) = back_online(rest) {
        return Some(json!({ "action": "online", "target": site }));
    }
    // ("… when this song is over", "… wenn der Build fertig ist".)
    let happens = happening(&format!("when {rest}")).or_else(|| happening(&format!("wenn {rest}"))).filter(|what| what["watch"] != "unknown");
    // (A print is no program, though one that begins so may run.)
    if let Some(app) = finished_program(rest).filter(|_| happens.as_ref().is_none_or(|what| what["watch"] != "print")) {
        return Some(json!({ "action": "closes", "target": app }));
    }
    happens.map(|what| json!({ "action": what["watch"], "target": what["target"] }))
}

pub async fn run(args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("list").to_lowercase();
    let target = str_arg(args, &["target", "app", "application", "name", "site", "url"]).unwrap_or("").trim().to_string();
    let action = match action.as_str() {
        "close" | "exits" => "closes",
        "start" => "starts",
        "back_up" => "online",
        other => other,
    };
    match action {
        "closes" | "starts" if target.is_empty() => Ok(spoken("Which application?", "Which application, Sir?")),
        "online" if target.is_empty() => Ok(spoken("Which website?", "Which website, Sir?")),
        "download" | "closes" | "work" | "starts" | "online" | "over" | "played" | "call" | "print" | "level" => match look(action, &target).await {
            Err(Nothing::Already(line) | Nothing::No(line)) => Ok(spoken(&line, format!("{line}, Sir."))),
            Ok(found) => {
                let told = found.told.clone();
                add(found.kind, &found.label, None)?;
                Ok(spoken(format!("Watching: {told}"), if action == "download" { "I'll tell you the moment it's done, Sir.".to_string() } else { format!("I'll tell you {told}, Sir.") }))
            }
        },
        "list" | "status" => {
            let watches = lock(&WATCHES).clone();
            if watches.is_empty() {
                return Ok(spoken("Nothing watched", "I'm not watching anything for you right now, Sir."));
            }
            let what: Vec<String> = watches.iter().map(describe).collect();
            Ok(spoken(format!("Watching: {}", what.join("; ")), format!("I'm waiting for {}, Sir.", crate::briefing::join_and(&what))))
        }
        "cancel" | "stop" => {
            // (What an order waits for is watched on: "cancel everything scheduled" drops those.)
            let mut watches = lock(&WATCHES);
            let t = norm(strip_article(&target));
            let mut dropped = 0;
            for w in watches.iter_mut().filter(|w| w.tell && (t.is_empty() || norm(&w.label).contains(&t) || (t.contains("download") && matches!(w.kind, Kind::Download { .. })))) {
                w.tell = false;
                dropped += 1;
            }
            watches.retain(|w| w.tell || !w.orders.is_empty());
            Ok(spoken(format!("Stopped {dropped} watch(es)"), if dropped == 0 { "I wasn't watching that, Sir." } else { "Very well, Sir. I've stopped watching." }))
        }
        other => Err(format!("Unknown watch action '{other}'.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reading_that_crosses_a_bound_is_watched() {
        let level = |part: &'static str, heat, over, bound| Some(Level { part: part.into(), heat, over, bound });
        for (said, want) in [
            ("my gpu is over 80 degrees", level("graphics card", true, true, 80.0)),
            ("my graphics card gets hotter than 85 degrees", level("graphics card", true, true, 85.0)),
            ("the temperature of my cpu goes above 90 degrees celsius", level("processor", true, true, 90.0)),
            ("the cpu cools down to 50 degrees", level("processor", true, false, 50.0)),
            ("the cpu usage drops below 20 percent", level("processor", false, false, 20.0)),
            ("my ram is 90 percent full", level("memory", false, true, 90.0)),
            ("the vram is over 95 %", level("graphics memory", false, true, 95.0)),
            ("meine grafikkarte über 80 grad heiß wird", level("graphics card", true, true, 80.0)),
            ("der prozessor wärmer als 90 grad wird", level("processor", true, true, 90.0)),
            ("my gpu is worth 80 percent of its price", None),
            ("my ram is over 80 degrees", None),
            ("the oven is over 80 degrees", None),
            ("my gpu is over 300 degrees", None),
        ] {
            assert_eq!(Level::of(said), want, "{said}");
        }
        for said in ["tell me when my gpu is over 80 degrees", "warn me if my gpu gets hotter than 80 degrees", "sag mir bescheid wenn meine grafikkarte über 80 grad heiß wird", "let me know if the cpu goes above 90 degrees"] {
            assert_eq!(intent(said).unwrap()["action"], "level", "{said}");
        }
        assert_eq!(happening("when my gpu is over 85 degrees").unwrap()["watch"], "level", "an order may wait for it too");
        assert_eq!(intent("stop watching my gpu"), Some(json!({ "action": "cancel", "target": "graphics card" })));
        assert_eq!(intent("stop watching the video"), None);
        let hot = Level::of("my gpu is over 80 degrees").unwrap();
        assert!(hot.crossed(80.0) && !hot.crossed(79.4) && Level::of("the cpu drops under 50 degrees").unwrap().crossed(49.0));
        assert_eq!(hot.words(), "your graphics card is over 80 degrees");
    }

    #[test]
    fn whatever_he_looks_out_for_outlives_a_restart() {
        let game = Game { name: "Example Game".into(), launch: "steam://rungameid/1".into(), appid: Some("1".into()), manifest: Some("/a/appmanifest_1.acf".into()), folder: "Example Game".into() };
        let kinds = [
            Kind::Download { dir: "/a/Downloads".into(), waiting: [PathBuf::from("/a/Downloads/b.part")].into(), since: SystemTime::now(), games: vec![game.clone()] },
            Kind::Steam(game),
            Kind::Closes { process: "blender".into() },
            Kind::Starts { process: "obs".into() },
            Kind::Online { url: "https://example.com".into() },
            Kind::Over { app: "sonora".into(), title: "A song".into(), more: 2 },
            Kind::Played,
            Kind::Call,
            Kind::Back { gone: true },
            Kind::Print,
            Kind::Installs,
            Kind::Level(Level::of("my gpu is over 80 degrees").unwrap()),
        ];
        for kind in kinds {
            let watch = Watch { id: 1, kind, label: "it".into(), since: Instant::now(), last_try: Some(Instant::now()), tell: true, orders: vec!["7".into()] };
            let back: Watch = serde_json::from_str(&json!(watch).to_string()).unwrap_or_else(|e| panic!("{watch:?}: {e}"));
            assert_eq!((&back.kind, &back.label, back.tell, &back.orders, back.last_try), (&watch.kind, &watch.label, true, &watch.orders, None));
            assert!(back.since.elapsed() < Duration::from_secs(2));
        }
    }

    #[test]
    fn applications_and_sites_are_recognised() {
        let obs = if cfg!(windows) { "obs64" } else { "obs" };
        assert_eq!(wanted("OBS"), obs);
        assert_eq!(wanted("the Blender"), "blender");
        assert!(matches_process("blender.exe", "blender"));
        assert!(matches_process("HandBrake.Worker.exe", "handbrake"));
        assert!(matches_process(obs, &wanted("obs studio")));
        assert!(!matches_process("code.exe", "codex"));
        assert!(matches_process("blender.exe", &wanted("Blender 4.2")));
        assert!(!matches_process("steam.exe", ""));
        assert_eq!(pretty("obs"), "OBS");
        assert_eq!(pretty("my blender"), "Blender");
        assert_eq!(url_of("github"), Some(("https://github.com".into(), "github.com".into())));
        assert_eq!(url_of("the status.example.org"), Some(("https://status.example.org".into(), "status.example.org".into())));
        assert_eq!(url_of("https://example.com/x/"), Some(("https://example.com/x".into(), "example.com".into())));
        assert_eq!(url_of("the big server"), None);
        assert_eq!(url_of(""), None);
    }

    #[test]
    fn tell_me_when_sentences() {
        let parsed = |s: &str| intent(s).map(|v| (v["action"].as_str().unwrap_or("").to_string(), v["target"].as_str().unwrap_or("").to_string()));
        assert_eq!(parsed("tell me when my download is done"), Some(("download".into(), String::new())));
        assert_eq!(parsed("sag mir bescheid wenn der download fertig ist"), Some(("download".into(), String::new())));
        assert_eq!(parsed("let me know when github is back up"), Some(("online".into(), "github".into())));
        assert_eq!(parsed("sag mir wenn youtube wieder online ist"), Some(("online".into(), "youtube".into())));
        // Nothing of that name runs: left to the brain (a timer, a reminder).
        assert_eq!(parsed("tell me when the pizza is done"), None);
        assert_eq!(parsed("what time is it"), None);
    }

    #[test]
    fn what_an_order_waits_for_is_read() {
        for (words, watch, target) in [
            ("when the download is done", "download", ""),
            ("when my downloads are all finished", "download", ""),
            ("once it has finished downloading", "download", ""),
            ("when youre done downloading", "download", ""),
            ("when you are done downloading", "download", ""),
            ("after the download", "download", ""),
            ("as soon as everything is downloaded", "download", ""),
            ("wenn der download fertig ist", "download", ""),
            ("sobald alles heruntergeladen ist", "download", ""),
            ("nach dem download", "download", ""),
            ("when example quest is downloaded", "download", ""),
            ("wenn example quest fertig heruntergeladen ist", "download", ""),
            ("when the build is done", "work", "build"),
            ("wenn das update fertig ist", "work", "update"),
            ("when this song is over", "over", "song"),
            ("after this one", "over", "song"),
            ("after three songs", "over", "3 songs"),
            ("nach zwei liedern", "over", "2 songs"),
            ("when this one is over", "over", "song"),
            ("nach diesem lied", "over", "song"),
            ("wenn der film vorbei ist", "over", "film"),
            ("after this episode", "over", "episode"),
            ("when im done playing", "played", ""),
            ("when i am done playing minecraft", "played", ""),
            ("after this game", "played", ""),
            ("when the game is over", "played", ""),
            ("wenn ich fertig gespielt habe", "played", ""),
            ("nach dem zocken", "played", ""),
            ("when the call is over", "call", ""),
            ("when my discord call has ended", "call", ""),
            ("after the meeting", "call", ""),
            ("when i hang up", "call", ""),
            ("wenn das telefonat vorbei ist", "call", ""),
            ("nach dem anruf", "call", ""),
            ("when github is back up", "online", "github"),
            ("sobald youtube wieder online ist", "online", "youtube"),
            ("when the timer is done", "timer", ""),
            ("when my pasta timer rings", "timer", "pasta"),
            ("nach dem timer", "timer", ""),
            ("when the pizza is done", "unknown", "the pizza"),
            ("once dinner is ready", "unknown", "dinner"),
            ("wenn die wäsche fertig ist", "unknown", "die wäsche"),
        ] {
            let read = happening(words).unwrap_or_else(|| panic!("{words}"));
            assert_eq!((read["watch"].as_str(), read["target"].as_str().unwrap_or("")), (Some(watch), target), "{words}");
        }
        // Rules for every time, timers, times, and what is no condition at all.
        for words in ["when discord closes", "when i leave the room", "when the alarm is over", "when you are done", "after ten minutes", "when the download", "once upon a time", "if the door is open", "when im back", "after school", "nach hause", "when mom messages me", "when i close spotify"] {
            assert_eq!(happening(words), None, "{words}");
        }
        // Asked to tell, the words before or behind.
        for said in ["tell me when this song is over", "when this song is over tell me", "sag mir bescheid wenn das lied vorbei ist"] {
            assert_eq!(intent(said), Some(json!({"action": "over", "target": "song"})), "{said}");
        }
        assert_eq!(intent("when the download is done let me know").map(|args| args["action"].clone()), Some(json!("download")));
    }

    #[test]
    fn a_song_is_over_at_its_end_and_not_when_it_is_paused() {
        let song = |playing: bool, position: f32| NowPlaying { app: "player".into(), title: "A Song".into(), playing, position: Some(position), position_at: Some(Instant::now()), length: Some(200.0), rate: Some(1.0), ..Default::default() };
        assert_eq!(ends_in(&song(true, 60.0), "A Song"), None, "it goes on");
        assert_eq!(ends_in(&song(false, 60.0), "A Song"), None, "paused in the middle");
        assert_eq!(ends_in(&song(false, 199.5), "A Song"), Some(Duration::ZERO), "stopped at its end");
        let soon = ends_in(&song(true, 198.0), "A Song").expect("two seconds before its end");
        assert!((1.4..1.7).contains(&soon.as_secs_f32()), "a breath before the next one begins: {soon:?}");
        assert_eq!(ends_in(&NowPlaying { title: "Another".into(), ..song(true, 1.0) }, "A Song"), Some(Duration::ZERO));
        assert_eq!(ends_in(&NowPlaying { title: String::new(), ..song(true, 1.0) }, "A Song"), None, "a player between two answers");
        assert_eq!(ends_in(&NowPlaying { length: None, ..song(true, 60.0) }, "A Song"), None, "a stream has no end");
    }

    #[test]
    fn steams_downloads_are_waited_for_too() {
        let dir = std::env::temp_dir().join(format!("jai-watch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let game = |name: &str| Game { name: name.into(), launch: String::new(), appid: None, manifest: Some(dir.join(format!("{name}.acf"))), folder: name.into() };
        let write = |name: &str, flags: u32, have: u64| std::fs::write(dir.join(format!("{name}.acf")), format!("\"AppState\"\n{{\n\t\"StateFlags\"\t\t\"{flags}\"\n\t\"BytesToDownload\"\t\t\"100\"\n\t\"BytesDownloaded\"\t\t\"{have}\"\n}}\n")).unwrap();
        let (one, two) = (game("One Example"), game("The Example Game"));
        write("One Example", 1026, 40);
        write("The Example Game", 4, 100);
        assert_eq!(games_done(&[one.clone(), two.clone()]), Seen::NotYet);
        assert_eq!(downloads_done(&dir, &HashSet::new(), SystemTime::now(), &[one.clone()]), Seen::NotYet);
        write("One Example", 4, 100);
        assert_eq!(games_done(&[one.clone(), two.clone()]), Seen::Done("One Example and The Example Game have finished downloading, Sir.".into()));
        assert_eq!(downloads_done(&dir, &HashSet::new(), SystemTime::now(), &[one.clone()]), Seen::Done("One Example has finished downloading, Sir.".into()));
        // Cancelled in Steam: its manifest is gone.
        std::fs::remove_file(dir.join("One Example.acf")).unwrap();
        assert!(matches!(games_done(&[one]), Seen::Gone(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_download_watch_ends_when_the_partial_file_is_gone() {
        let _kit = crate::kit::test_lock();
        let dir = std::env::temp_dir().join(format!("jai-watch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let partial = dir.join("setup.exe.crdownload");
        std::fs::write(&partial, b"half").unwrap();
        let waiting = partials(&dir);
        assert_eq!(waiting.len(), 1);
        let since = SystemTime::now() - Duration::from_secs(5);
        assert_eq!(download_done(&dir, &waiting, since), Seen::NotYet, "still downloading");
        std::fs::rename(&partial, dir.join("setup.exe")).unwrap();
        std::fs::write(dir.join("setup.exe"), b"the whole file").unwrap();
        assert_eq!(download_done(&dir, &waiting, since), Seen::Done("Your download is finished, Sir: setup.exe, 14 bytes.".into()));
        // Cancelled: the partial file is deleted and nothing finished appears.
        let other = dir.join("big.iso.part");
        std::fs::write(&other, b"x").unwrap();
        let waiting = partials(&dir);
        std::fs::remove_file(&other).unwrap();
        assert!(matches!(download_done(&dir, &waiting, SystemTime::now() + Duration::from_secs(60)), Seen::Gone(line) if line.contains("cancelled")));
        // The global list: one watch per thing, described for the model.
        let kind = || Kind::Download { dir: dir.clone(), waiting: waiting.clone(), since, games: Vec::new() };
        let id = add(kind(), "your download", None).unwrap();
        assert_eq!(add(kind(), "your download", None).unwrap(), id);
        assert!(live_context().contains("your download to finish"));
        assert_eq!(check().await.len(), 1, "the waited-for file is gone");
        // An order that waits is no request to be told; "stop watching" leaves it alone.
        add(kind(), "your download", Some("nobody's")).unwrap();
        add(kind(), "your download", None).unwrap();
        assert!(run(&json!({"action": "cancel"})).await.unwrap().contains("stopped watching"));
        assert!(live_context().contains("your download to finish"));
        assert_eq!(check().await, [] as [&str; 0]);
        assert_eq!(live_context(), "");
        add(kind(), "your download", Some("nobody's")).unwrap();
        forget(&["nobody's".to_string()]);
        assert_eq!(live_context(), "", "nobody waits for it any more");
        // (This very test is a program that runs; cut to 15 letters on Linux.)
        let own = std::env::current_exe().unwrap().file_stem().unwrap().to_string_lossy().chars().take(15).collect::<String>();
        assert!(running(&crate::platform::programs(), &norm(&own)) && !running(&crate::platform::programs(), "nosuchprogram"));
        assert!(live_context().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn leftovers_and_stalled_downloads_do_not_keep_a_watch_waiting() {
        let dir = std::env::temp_dir().join(format!("jai-watch-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let age = |path: &Path, secs: u64| std::fs::File::options().write(true).open(path).unwrap().set_modified(SystemTime::now() - Duration::from_secs(secs)).unwrap();
        // Last week's broken download is not "a download in progress".
        let leftover = dir.join("old.iso.part");
        std::fs::write(&leftover, b"x").unwrap();
        age(&leftover, 7 * 24 * 3600);
        assert!(active(&dir).is_empty());
        let running = dir.join("game.zip.crdownload");
        std::fs::write(&running, b"half").unwrap();
        let waiting = active(&dir);
        assert_eq!(waiting, HashSet::from([running.clone()]));
        let since = SystemTime::now() - Duration::from_secs(5);
        assert_eq!(download_done(&dir, &waiting, since), Seen::NotYet);
        // Chrome names the file once it knows the name: still the same download.
        let named = dir.join("game (1).zip.crdownload");
        std::fs::rename(&running, &named).unwrap();
        assert_eq!(download_done(&dir, &waiting, since), Seen::NotYet, "the renamed partial is still downloading");
        std::fs::rename(&named, dir.join("game.zip")).unwrap();
        assert_eq!(download_done(&dir, &waiting, since), Seen::Done("Your download is finished, Sir: game.zip, 4 bytes.".into()), "the leftover does not hold it back");
        // A download that stops growing for ten minutes is reported, not waited for all day.
        let stuck = dir.join("movie.mkv.part");
        std::fs::write(&stuck, b"x").unwrap();
        let waiting = active(&dir);
        age(&stuck, 11 * 60);
        assert_eq!(download_done(&dir, &waiting, since), Seen::Stuck("Your download seems stuck, Sir: nothing has arrived for ten minutes.".into()), "whatever else has arrived");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
