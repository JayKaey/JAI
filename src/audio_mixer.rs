//! Windows' volume mixer by voice: the master volume of the default output device and the
//! per-application audio sessions ("set Sonora to 30 % and Discord to 100 %", "mach Spotify auf
//! 20 Prozent", "mute Chrome") through Core Audio: IAudioEndpointVolume for the master,
//! IAudioSessionManager2 → IAudioSessionEnumerator → IAudioSessionControl2 → ISimpleAudioVolume
//! for every app on every active output device.
//!
//! Three layers, so a volume request never silently fails:
//! 1. Core Audio COM on the Win32 worker thread, with COM (re)initialised on the calling thread
//!    first (`CoInitializeEx` — a thread without it fails with CO_E_NOTINITIALIZED) and the
//!    console endpoint falling back to the multimedia one. Every session of a matching app is
//!    changed (Discord and Chrome run several audio processes), matched by executable, session
//!    display name and session identifier, then by window title and a close spelling.
//! 2. The same endpoint calls from a hidden PowerShell with inline C# (CREATE_NO_WINDOW) when COM
//!    fails inside JAI.
//! 3. The keyboard's volume keys (2 % per step) as the last resort for the master volume.

use crate::tools::{bool_arg, str_arg};
use serde_json::{json, Value};
use tracing::warn;

/// One application's audio session.
#[derive(Debug, Clone, PartialEq)]
pub struct AppSession {
    /// The process' executable name without ".exe" ("Discord", "chrome"), or the session's
    /// display name.
    pub name: String,
    pub pid: u32,
    /// 0.0-1.0.
    pub level: f32,
    pub muted: bool,
    /// Other names of the session: its display name and the executable in its session
    /// identifier (protected processes hide their path from `OpenProcess`).
    pub labels: Vec<String>,
}

/// One output device and what plays on it.
#[derive(Debug, Clone, PartialEq)]
pub struct OutputDevice {
    /// The system's own id of it (Core Audio's endpoint id, PipeWire's sink name).
    pub id: String,
    pub name: String,
    /// Windows' default output: where an app plays that was told nothing else.
    pub default: bool,
    /// 0.0-1.0.
    pub level: f32,
    pub muted: bool,
    /// The device's own meter right now (0-1): above silence, sound is leaving through it.
    pub peak: f32,
    /// The apps with a live session on it.
    pub apps: Vec<String>,
}

/// One fader of the HUD's Mixer block.
#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    /// What the mixer knows it by ("master", "discord").
    pub target: String,
    /// What the block calls it.
    pub label: String,
    pub percent: u8,
    pub muted: bool,
}

/// The name the master volume goes by.
const MASTER: &str = "master";

impl Channel {
    pub fn is_master(&self) -> bool {
        self.target == MASTER
    }
}

/// Names Sir uses for an app, and the executables they mean (lower case, no ".exe").
const ALIASES: &[(&str, &[&str])] = &[
    ("sonora", &["sonora"]),
    ("spotify", &["spotify"]),
    ("discord", &["discord", "discordptb", "discordcanary"]),
    ("chrome", &["chrome"]),
    ("google chrome", &["chrome"]),
    ("firefox", &["firefox"]),
    ("edge", &["msedge"]),
    ("microsoft edge", &["msedge"]),
    ("brave", &["brave"]),
    ("opera", &["opera", "opera_gx"]),
    ("opera gx", &["opera"]),
    ("browser", &["chrome", "msedge", "firefox", "brave", "opera"]),
    ("youtube", &["chrome", "msedge", "firefox", "brave", "opera"]),
    ("the browser", &["chrome", "msedge", "firefox", "brave", "opera"]),
    ("music", &["sonora", "spotify"]),
    ("musik", &["sonora", "spotify"]),
    ("the music", &["sonora", "spotify"]),
    ("song", &["sonora", "spotify"]),
    ("track", &["sonora", "spotify"]),
    ("lied", &["sonora", "spotify"]),
    ("lyrics", &["sonora", "spotify"]),
    ("party lyrics", &["sonora", "spotify"]),
    ("video", FILMS),
    ("film", FILMS),
    ("movie", FILMS),
    ("steam", &["steam", "steamwebhelper"]),
    ("vlc", &["vlc"]),
    ("teams", &["ms-teams", "teams"]),
    ("obs", &["obs64", "obs"]),
    ("whatsapp", &["whatsapp", "whatsapp.root"]),
    ("telegram", &["telegram"]),
    ("skype", &["skype"]),
    ("minecraft", &["javaw", "minecraft"]),
    ("game", &[GAME]),
    ("spiel", &[GAME]),
    ("das spiel", &[GAME]),
    // (His session carries the program's file name.)
    ("jai", &["jai"]),
    ("jay", &["jai"]),
    ("system sounds", &["system sounds"]),
    ("systemsounds", &["system sounds"]),
];

const FILMS: &[&str] = &["chrome", "msedge", "firefox", "brave", "opera", "vlc", "mpv"];

/// "The game": no name of its own, it is what the mixer finds at that moment (`game_sessions`).
const GAME: &str = "<the game>";

/// Everyday programs with a mixer channel: whatever else has one is "the game". (So a game
/// nobody listed still counts; a routers' session never does, see `keeps_playing`.)
const NOT_GAMES: &[&str] = &[
    "firefox", "chrome", "msedge", "brave", "opera", "vivaldi", "discord", "teamspeak", "ts3client", "mumble", "guilded", "sonora", "spotify", "vlc", "itunes", "foobar2000", "ms-teams", "teams", "zoom",
    "obs", "whatsapp", "telegram", "skype", "steam", "epicgameslauncher", "battle.net", "system sounds", "explorer", "applicationframehost", "shellexperiencehost", "searchhost", "nvcontainer", "nvidia",
    "claude", "code", "audiodg",
    // The agents hardware makers leave running: a channel, and no game behind it.
    "lghub", "logi", "razer", "corsair", "icue", "armoury", "asus", "msi", "nahimic", "realtek", "rtk", "powertoys", "onedrive", "dropbox", "streamdeck", "elgato", "voicemeeter", "steelseries",
];

/// What "the game" is right now, as the mixer names it: the known games among the sessions,
/// else everything that is no everyday program.
fn game_sessions(apps: &[AppSession]) -> Vec<String> {
    let left: Vec<String> = apps.iter().map(|a| a.name.to_lowercase()).filter(|name| !keeps_playing(name) && !NOT_GAMES.iter().any(|program| name.starts_with(program))).collect();
    let known: Vec<String> = left.iter().filter(|name| crate::ears::is_game_or_voice_chat(name)).cloned().collect();
    if known.is_empty() {
        left
    } else {
        known
    }
}

fn clean(name: &str) -> String {
    name.trim()
        .to_lowercase()
        .trim_end_matches(".exe")
        .trim_start_matches("the ")
        .trim_start_matches("my ")
        .trim_end_matches(" app")
        .trim_end_matches(" volume")
        .trim()
        .to_string()
}

/// Things Sir sets "to N %" that are not apps (the HUD, the voice, simulations).
const NOT_APPS: &[&str] = &[
    "volume", "it", "sound", "the sound", "everything", "timer", "brightness", "zoom", "zoom level", "opacity", "transparency", "scale", "text",
    "font", "font size", "text size", "orb", "the orb", "background", "window", "interface", "gui", "hud", "angle", "velocity", "gravity", "height",
    "speed", "voice", "your voice", "yourself", "you", "battery", "fan", "fans", "light", "lights", "mic", "microphone", "darkness", "rounding",
    // The whole PC: the master volume, never an app.
    "system", "system volume", "master", "master volume", "pc", "computer", "rechner", "audio", "loudness", "lautstärke",
];

/// One of the names Sir uses for an app ("browser", "discord", "music").
pub fn is_alias(name: &str) -> bool {
    let n = clean(name);
    ALIASES.iter().any(|(alias, _)| *alias == n)
}

/// Whether he means the music by it ("the music", "the song", Spotify itself).
pub fn is_music(name: &str) -> bool {
    let n = clean(name);
    ALIASES.iter().any(|(alias, of)| *alias == n && of.contains(&"spotify"))
}

/// A name the mixer understands: a known alias or an installed application. (Looking a name
/// up among the installed applications costs about a millisecond; what was asked in the last
/// ten minutes is remembered, so a sentence is never parsed slower the second time.)
pub fn is_app_name(name: &str) -> bool {
    static SEEN: std::sync::Mutex<Vec<(String, bool, std::time::Instant)>> = std::sync::Mutex::new(Vec::new());
    let n = clean(name);
    if n.is_empty() || n.split_whitespace().count() > 3 || NOT_APPS.contains(&n.as_str()) {
        return false;
    }
    if ALIASES.iter().any(|(alias, _)| *alias == n) {
        return true;
    }
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    seen.retain(|(_, _, at)| at.elapsed() < std::time::Duration::from_secs(600));
    if let Some((_, known, _)) = seen.iter().find(|(asked, _, _)| *asked == n) {
        return *known;
    }
    let known = crate::appindex::is_known(&n) || crate::apps::find_spec(&n).is_some();
    if seen.len() >= 256 {
        seen.remove(0);
    }
    seen.push((n, known, std::time::Instant::now()));
    known
}

/// The apps a phrase names, one by one ("discord and spotify", "chrome, firefox").
fn parts(name: &str) -> Vec<String> {
    name.split(',').flat_map(|p| p.split(" and ")).flat_map(|p| p.split(" und ")).map(clean).filter(|p| !p.is_empty()).collect()
}

/// The executable names `name` means (several apps: all of theirs).
fn targets(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in parts(name) {
        match ALIASES.iter().find(|(alias, _)| *alias == n) {
            Some((_, exes)) => out.extend(exes.iter().map(|e| e.to_string())),
            None => out.push(n.replace(' ', "")),
        }
    }
    out
}

/// "Browser", "Discord and Spotify": the apps as Sir named them, for the answer.
fn spoken(name: &str) -> String {
    parts(name).iter().map(|p| display_name(p)).collect::<Vec<_>>().join(" and ")
}

/// Sessions "mute everything except …" never mutes: JAI's own voice, and the audio routers
/// whose one session carries every other app's sound to the headphones (muting Wave Link's
/// session would silence the app that was to stay).
fn keeps_playing(session: &str) -> bool {
    let s = session.to_lowercase();
    matches!(s.as_str(), "jai" | "jai.exe") || ["wavelink", "elgato", "voicemeeter", "sonar", "goxlr", "audiorelay", "vb-audio"].iter().any(|k| s.contains(k))
}

/// A change to a volume: a level (0-1), a step from where it is (a signed fraction) and/or a
/// mute state. The default changes nothing (and still writes what is there: the write path's
/// check).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Change {
    pub level: Option<f32>,
    pub step: Option<f32>,
    pub mute: Option<bool>,
}

impl Change {
    /// The (level, muted) a volume is left in. Raising it ends a mute; lowering never does.
    pub fn on(&self, (level, muted): (f32, bool)) -> (f32, bool) {
        let next = (self.level.unwrap_or(level) + self.step.unwrap_or(0.0)).clamp(0.0, 1.0);
        let raised = self.level.is_some_and(|l| l > 0.0) || self.step.is_some_and(|s| s > 0.0);
        (next, self.mute.unwrap_or(muted && !raised))
    }
}

/// A volume before and after a change.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Applied {
    pub name: String,
    pub before: (f32, bool),
    pub after: (f32, bool),
}

/// A pretend mixer that takes Core Audio's place while it is set: the tests and the self-test
/// run every volume scenario against it, so no real level is touched and nothing is heard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bench {
    pub master: (f32, bool),
    pub apps: Vec<AppSession>,
}

static BENCH: std::sync::Mutex<Option<Bench>> = std::sync::Mutex::new(None);

fn bench_lock() -> std::sync::MutexGuard<'static, Option<Bench>> {
    BENCH.lock().unwrap_or_else(|e| e.into_inner())
}

/// Puts a pretend mixer in Core Audio's place (None: the real one again); what was there.
pub fn set_bench(bench: Option<Bench>) -> Option<Bench> {
    std::mem::replace(&mut *bench_lock(), bench)
}

/// The pretend mixer as it stands.
pub fn bench() -> Option<Bench> {
    bench_lock().clone()
}

fn bench_master(change: Change) -> Option<Applied> {
    let mut guard = bench_lock();
    let bench = guard.as_mut()?;
    let before = bench.master;
    bench.master = change.on(before);
    Some(Applied { name: "Master".into(), before, after: bench.master })
}

/// The sessions of `wanted` (or, with `others`, every other session that may be muted).
fn bench_apply(wanted: &[String], others: bool, change: Change) -> Option<Vec<Applied>> {
    let mut guard = bench_lock();
    let bench = guard.as_mut()?;
    let mut out = Vec::new();
    for s in bench.apps.iter_mut().filter(|s| if others { !session_matches(s, wanted) && !keeps_playing(&s.name) } else { session_matches(s, wanted) }) {
        let before = (s.level, s.muted);
        (s.level, s.muted) = change.on(before);
        out.push(Applied { name: s.name.clone(), before, after: (s.level, s.muted) });
    }
    Some(out)
}

/// What a volume request is about.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
enum Target {
    Master,
    /// An app (or several) as Sir named it: "browser", "discord and spotify".
    App(String),
}

/// How long "it" still means what the last volume request was about.
const PRONOUN_WINDOW: std::time::Duration = std::time::Duration::from_secs(180);

/// What the mixer remembers of its own changes.
struct Memory {
    /// What the last request was about ("make it louder").
    last: Option<(Target, std::time::Instant)>,
    /// Each level as it was before the mixer first changed it: what "make everything loud
    /// again" puts back.
    before: Vec<(Target, f32, bool)>,
    /// The sessions "mute everything except …" muted (their levels were left alone): what an
    /// unmute, or the undo, lets play again.
    silenced: Vec<String>,
}

static MEMORY: std::sync::Mutex<Memory> = std::sync::Mutex::new(Memory { last: None, before: Vec::new(), silenced: Vec::new() });

fn memory() -> std::sync::MutexGuard<'static, Memory> {
    MEMORY.lock().unwrap_or_else(|e| e.into_inner())
}

/// The last change alone, volume by volume, as each was just before it: what "undo that" puts
/// back. (One step; the memory's `before` is every level before its *first* change, which is
/// what "make everything loud again" restores.)
static LAST_CHANGE: std::sync::Mutex<Vec<Applied>> = std::sync::Mutex::new(Vec::new());

fn last_change() -> std::sync::MutexGuard<'static, Vec<Applied>> {
    LAST_CHANGE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A change was carried out: the volumes it really moved are the step an undo takes back.
fn note_change(hit: &[Applied]) {
    let moved: Vec<Applied> = hit.iter().filter(|h| h.before != h.after).cloned().collect();
    // (A request that moved nothing, "raise it" at 100 %, leaves the last real change standing.)
    if !moved.is_empty() {
        CHANGES.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        owed().retain(|one| !moved.iter().any(|m| one["name"] == m.name.as_str()));
        *last_change() = moved;
    }
}

/// How many changes the mixer has carried out so far ("undo that" sees a volume request by
/// this count moving, whichever tool it came through).
static CHANGES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn changes() -> u64 {
    CHANGES.load(std::sync::atomic::Ordering::Acquire)
}

/// Whether the last volume change can still be taken back.
pub fn can_undo() -> bool {
    !last_change().is_empty()
}

/// The last volume change as it was asked for: what "more", "less" and "same for Firefox" go on
/// from, right after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Step {
    /// An app's own volume, not the master.
    pub app: bool,
    pub delta: Option<i64>,
    pub level: Option<i64>,
    pub mute: Option<bool>,
}

/// How long after a volume change a bare "more" still means the volume.
const STEP_WINDOW: std::time::Duration = std::time::Duration::from_secs(30);

static LAST_STEP: std::sync::Mutex<Option<(Step, std::time::Instant, std::thread::ThreadId)>> = std::sync::Mutex::new(None);

fn last_step_slot() -> std::sync::MutexGuard<'static, Option<(Step, std::time::Instant, std::thread::ThreadId)>> {
    LAST_STEP.lock().unwrap_or_else(|e| e.into_inner())
}

fn note_step(app: bool, change: Change) {
    let points = |share: f32| (share * 100.0).round() as i64;
    *last_step_slot() = Some((Step { app, delta: change.step.map(points), level: change.level.map(points), mute: change.mute }, std::time::Instant::now(), std::thread::current().id()));
}

/// The change a short follow-up is about, while it is fresh. (In a test only on the thread
/// that made it: the volume scenarios' changes turned another test's "lauter" into "more of
/// that app".)
pub fn last_step() -> Option<Step> {
    last_step_slot().filter(|(_, at, by)| at.elapsed() < STEP_WINDOW && (!cfg!(test) || *by == std::thread::current().id())).map(|(step, ..)| step)
}

/// Any other request: "more" means something else from here on.
pub fn forget_step() {
    *last_step_slot() = None;
}

/// Forgets what was changed and what "it" means (a new bench starts clean).
pub fn forget() {
    let mut m = memory();
    m.last = None;
    m.before.clear();
    m.silenced.clear();
    drop(m);
    timed_mutes().clear();
    faded().clear();
    FADE_RUN.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    last_change().clear();
    forget_step();
}

/// The sessions "mute everything except …" muted play again (and are forgotten).
async fn unsilence() {
    let silenced = std::mem::take(&mut memory().silenced);
    if !silenced.is_empty() {
        let wanted: Vec<String> = silenced.iter().map(|s| s.to_lowercase()).collect();
        let _ = apps_apply(wanted, false, Change { mute: Some(false), ..Change::default() }).await;
    }
}

/// The master volume, or an app's session by its own name ("firefox", whether Sir said
/// "browser" or "Firefox"), was changed from `before`: its first state is kept for the undo.
fn remember(target: Target, before: (f32, bool)) {
    let mut m = memory();
    if !m.before.iter().any(|(t, _, _)| *t == target) {
        m.before.push((target, before.0, before.1));
    }
}

/// What "it" means from now on.
fn about(target: Target) {
    memory().last = Some((target, std::time::Instant::now()));
}

/// Whom a request is about: the master volume, the app Sir named, or, for "it", what the last
/// request was about (the master volume when that is long ago).
fn target_of(app: Option<&str>) -> Target {
    let Some(named) = app.map(clean).filter(|a| !a.is_empty()) else { return Target::Master };
    if matches!(named.as_str(), "it" | "that" | "this" | "them" | "those" | "es" | "das" | "last") {
        return memory().last.clone().filter(|(_, at)| at.elapsed() < PRONOUN_WINDOW).map_or(Target::Master, |(t, _)| t);
    }
    if NOT_APPS.contains(&named.as_str()) {
        return Target::Master;
    }
    Target::App(named)
}

/// Whether a request is about what one hears at large, and not about one program: the whole PC, the music, the film (or
/// "it", where the last request was about that).
pub fn at_large(app: Option<&str>) -> bool {
    let Target::App(named) = target_of(app) else { return true };
    let music = targets("music");
    matches!(named.as_str(), "video" | "film" | "movie") || targets(&named).iter().all(|program| music.contains(program))
}

/// Whether a session belongs to an app Sir named.
fn matches_target(session: &str, wanted: &[String]) -> bool {
    let s = session.to_lowercase().replace(' ', "");
    wanted.iter().any(|w| {
        let w = w.replace(' ', "");
        s == w || (w.len() >= 4 && (s.starts_with(&w) || s.contains(&w))) || (s.len() >= 4 && w.starts_with(&s))
    })
}

/// A session Sir named by its executable, display name or session identifier.
fn session_matches(session: &AppSession, wanted: &[String]) -> bool {
    matches_target(&session.name, wanted) || session.labels.iter().any(|l| matches_target(l, wanted))
}

/// The second pass, when no session matched by name: a window of the session's process whose
/// title names the app ("YouTube – Google Chrome"), or a close spelling of the executable
/// ("dicsord", "sonoraa"; Jaro-Winkler ≥ 0.88 with the same first letter).
fn session_matches_loosely(session: &AppSession, wanted: &[String], titles: &[String]) -> bool {
    let exe = session.name.to_lowercase().replace(' ', "");
    titles.iter().any(|t| {
        let t = t.to_lowercase();
        wanted.iter().any(|w| w.len() >= 4 && t.contains(w.as_str()))
    }) || wanted.iter().any(|w| {
        let w = w.replace(' ', "");
        w.len() >= 4 && exe.chars().next() == w.chars().next() && strsim::jaro_winkler(&exe, &w) >= 0.88
    })
}

/// The executable named in a session identifier ("…|\Device\HarddiskVolume3\…\Spotify.exe%b{…}"
/// → "Spotify").
#[cfg_attr(not(windows), allow(dead_code))]
fn exe_in_identifier(identifier: &str) -> Option<String> {
    let path = identifier.split('|').nth(1)?;
    let file = path.rsplit(['\\', '/']).next()?;
    let file = file.split('%').next()?;
    let stem = file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file);
    (!stem.is_empty()).then(|| stem.to_string())
}

/// "Discord" for "discord", "Sonora" for "sonora.exe".
fn display_name(exe: &str) -> String {
    const SPOKEN: &[(&str, &str)] = &[("javaw", "Minecraft"), ("lghub_agent", "Logitech G Hub"), ("lghub", "Logitech G Hub"), ("msedge", "Microsoft Edge"), ("steamwebhelper", "Steam")];
    if let Some((_, name)) = SPOKEN.iter().find(|(known, _)| exe.eq_ignore_ascii_case(known)) {
        return (*name).to_string();
    }
    let spaced = exe.replace('_', " ");
    let mut c = spaced.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

#[cfg(windows)]
mod imp {
    use super::AppSession;
    use windows::core::Interface;
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
    use windows::Win32::Media::Audio::{
        eCapture, eConsole, eRender, EDataFlow, AudioSessionStateActive, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDevice,
        IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};
    use windows::Win32::Media::Audio::eMultimedia;

    fn err(e: windows::core::Error) -> String {
        e.message().to_string()
    }

    /// COM on the calling thread. The Win32 worker initialised it already (the call then returns
    /// S_FALSE or RPC_E_CHANGED_MODE, both harmless); any other thread gets it here, so no call
    /// fails with CO_E_NOTINITIALIZED (0x800401F0).
    fn ensure_com() {
        // SAFETY: plain per-thread initialisation; repeated calls only report the existing state.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    }

    /// A UTF-16 string the API allocated, copied and freed.
    unsafe fn take_string(p: windows::core::PWSTR) -> String {
        if p.is_null() {
            return String::new();
        }
        // SAFETY: `p` is a valid, NUL-terminated CoTaskMem string from the audio API.
        let s = unsafe { p.to_string() }.unwrap_or_default();
        // SAFETY: the API requires the caller to free it with CoTaskMemFree.
        unsafe { CoTaskMemFree(Some(p.0 as *const _)) };
        s
    }

    fn master() -> Result<IAudioEndpointVolume, String> {
        ensure_com();
        // SAFETY: COM is initialised on this thread (above).
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err)?;
            // The console endpoint, else the multimedia one (some drivers only expose that role).
            let device = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia))
                .map_err(err)?;
            device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).map_err(err)
        }
    }

    pub fn master_state() -> Result<(f32, bool), String> {
        let ep = master()?;
        // SAFETY: valid interface from `master`.
        unsafe { Ok((ep.GetMasterVolumeLevelScalar().map_err(err)?, ep.GetMute().map_err(err)?.as_bool())) }
    }

    /// Writes the master volume's level and mute state where they differ from `before` (with
    /// `all`, both whatever they are: the write path's check, which changes nothing).
    pub fn master_write(before: (f32, bool), (level, muted): (f32, bool), all: bool) -> Result<(), String> {
        let ep = master()?;
        // SAFETY: valid interface; a null event context is allowed.
        unsafe {
            if all || (level - before.0).abs() > 1e-4 {
                ep.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null()).map_err(err)?;
            }
            if all || muted != before.1 {
                ep.SetMute(BOOL::from(muted), std::ptr::null()).map_err(err)?;
            }
        }
        Ok(())
    }

    /// Mutes or unmutes every active output `pick` (its id, its name, whether it is muted now)
    /// chooses. The ids of those it changed.
    pub fn outputs_mute(muted: bool, pick: &dyn Fn(&str, &str, bool) -> bool) -> Result<Vec<String>, String> {
        let mut changed = Vec::new();
        for device in render_devices()? {
            // SAFETY: the device comes from the enumeration, its id string is freed by
            // `take_string`, and a null event context is allowed.
            unsafe {
                let id = device.GetId().map(|p| take_string(p)).unwrap_or_default();
                let name = friendly_name(&device).unwrap_or_default();
                let Ok(ep) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else { continue };
                let now = ep.GetMute().map(|b| b.as_bool()).unwrap_or(muted);
                if pick(&id, &name, now) && ep.SetMute(BOOL::from(muted), std::ptr::null()).is_ok() {
                    changed.push(id);
                }
            }
        }
        Ok(changed)
    }

    /// Sets the level (0-1) of each output by its id; its mute stays as it is.
    pub fn set_output_levels(levels: &[(String, f32)]) -> Result<(), String> {
        for device in render_devices()? {
            // SAFETY: as in `outputs_mute`.
            unsafe {
                let id = device.GetId().map(|p| take_string(p)).unwrap_or_default();
                let Some((_, level)) = levels.iter().find(|(want, _)| *want == id) else { continue };
                if let Ok(ep) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    ep.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null()).map_err(err)?;
                }
            }
        }
        Ok(())
    }

    /// Every active output device (a headset and speakers each have their own sessions).
    fn render_devices() -> Result<Vec<IMMDevice>, String> {
        endpoints(eRender)
    }

    /// Every active device of one direction (outputs or microphones).
    fn endpoints(flow: EDataFlow) -> Result<Vec<IMMDevice>, String> {
        ensure_com();
        // SAFETY: COM is initialised on this thread; indices come from GetCount.
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err)?;
            let collection = enumerator.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE).map_err(err)?;
            let count = collection.GetCount().map_err(err)?;
            Ok((0..count).filter_map(|i| collection.Item(i).ok()).collect())
        }
    }

    /// Every live session with its volume control.
    fn sessions() -> Result<Vec<(AppSession, ISimpleAudioVolume)>, String> {
        let mut out = Vec::new();
        for device in render_devices()? {
            // SAFETY: interfaces come from the enumerations above; strings the API allocates are
            // freed with CoTaskMemFree (`take_string`).
            unsafe {
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = manager.GetSessionEnumerator() else { continue };
                let count = list.GetCount().unwrap_or(0);
                for i in 0..count {
                    let Ok(control) = list.GetSession(i) else { continue };
                    if control.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) {
                        continue;
                    }
                    let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
                    let Ok(volume) = control.cast::<ISimpleAudioVolume>() else { continue };
                    let pid = control2.GetProcessId().unwrap_or(0);
                    let system = control2.IsSystemSoundsSession().0 == 0;
                    let display = control2.GetDisplayName().map(|p| take_string(p)).unwrap_or_default();
                    let identifier = control2.GetSessionIdentifier().map(|p| take_string(p)).unwrap_or_default();
                    let in_identifier = super::exe_in_identifier(&identifier).unwrap_or_default();
                    let name = if system {
                        "System sounds".to_string()
                    } else {
                        let exe = crate::win32::process_path(pid)
                            .and_then(|p| std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_string()))
                            .unwrap_or_default();
                        [exe, in_identifier.clone(), display.clone()].into_iter().find(|n| !n.is_empty()).unwrap_or_default()
                    };
                    if name.is_empty() {
                        continue;
                    }
                    let labels: Vec<String> = [display, in_identifier].into_iter().filter(|l| !l.is_empty() && !l.starts_with('@') && *l != name).collect();
                    let level = volume.GetMasterVolume().unwrap_or(1.0);
                    let muted = volume.GetMute().map(|b| b.as_bool()).unwrap_or(false);
                    out.push((AppSession { name, pid, level, muted, labels }, volume));
                }
            }
        }
        Ok(out)
    }

    /// The friendly name of an output device ("Voice chat (Elgato Virtual Audio)").
    unsafe fn friendly_name(device: &IMMDevice) -> Option<String> {
        use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
        use windows::Win32::System::Com::STGM_READ;
        use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
        // PKEY_Device_FriendlyName.
        let key = PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
        // SAFETY: the device comes from the enumerator; the returned string is CoTaskMem-owned.
        unsafe {
            let store = device.OpenPropertyStore(STGM_READ).ok()?;
            let value = store.GetValue(&key).ok()?;
            let text = PropVariantToStringAlloc(&value).ok()?;
            Some(take_string(text)).filter(|s| !s.is_empty())
        }
    }

    /// The output device `app` (a process name like "Discord") plays to: the device holding its
    /// active session, else any of its sessions. Read-only: nothing is moved or changed.
    pub fn output_device_of(app: &str) -> Result<Option<String>, String> {
        device_of(app, eRender)
    }

    /// The microphone `app` records from (only while it records: Discord in a call).
    pub fn input_device_of(app: &str) -> Result<Option<String>, String> {
        device_of(app, eCapture)
    }

    /// Windows' default microphone: (name, level, muted, peak right now). Read only.
    pub fn microphone_state() -> Result<Option<super::MicState>, String> {
        ensure_com();
        // SAFETY: COM is initialised on this thread; the interfaces come from the enumerator.
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err)?;
            let Ok(device) = enumerator.GetDefaultAudioEndpoint(eCapture, eConsole).or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eMultimedia)) else { return Ok(None) };
            let volume = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).map_err(err)?;
            let peak = device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok().and_then(|m| m.GetPeakValue().ok()).unwrap_or(0.0);
            Ok(Some(super::MicState {
                name: friendly_name(&device).unwrap_or_else(|| "the default microphone".to_string()),
                level: volume.GetMasterVolumeLevelScalar().map_err(err)?,
                muted: volume.GetMute().map_err(err)?.as_bool(),
                peak,
            }))
        }
    }

    /// The programs recording from a microphone right now (an active capture session), each with
    /// its session's volume.
    fn recording() -> Result<Vec<(AppSession, ISimpleAudioVolume)>, String> {
        let mut out = Vec::new();
        for device in endpoints(eCapture)? {
            // SAFETY: interfaces come from the enumerations above.
            unsafe {
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = manager.GetSessionEnumerator() else { continue };
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(control) = list.GetSession(i) else { continue };
                    if control.GetState().map(|s| s != AudioSessionStateActive).unwrap_or(true) {
                        continue;
                    }
                    let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
                    let pid = control2.GetProcessId().unwrap_or(0);
                    let name = crate::win32::process_path(pid).and_then(|p| std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_string())).unwrap_or_default();
                    let Ok(volume) = control.cast::<ISimpleAudioVolume>() else { continue };
                    if !name.is_empty() {
                        let muted = volume.GetMute().map(|m| m.as_bool()).unwrap_or(false);
                        out.push((AppSession { name, pid, level: 1.0, muted, labels: Vec::new() }, volume));
                    }
                }
            }
        }
        Ok(out)
    }

    pub fn recorders() -> Result<Vec<AppSession>, String> {
        Ok(recording()?.into_iter().map(|(session, _)| session).collect())
    }

    /// Mutes or unmutes what `app` records. (Windows keeps no name to forget it by: None.)
    pub fn mute_recording(app: &str, muted: bool) -> Result<Option<String>, String> {
        for (_, volume) in recording()?.iter().filter(|(s, _)| s.name.eq_ignore_ascii_case(app)) {
            // SAFETY: the volume comes from the enumeration above, on this same thread.
            unsafe { volume.SetMute(BOOL::from(muted), std::ptr::null()) }.map_err(err)?;
        }
        Ok(None)
    }

    pub fn forget_mute(_known: &str) -> Result<(), String> {
        Err("Windows keeps it until the program records again".into())
    }

    fn device_of(app: &str, flow: EDataFlow) -> Result<Option<String>, String> {
        let mut fallback: Option<String> = None;
        for device in endpoints(flow)? {
            // SAFETY: interfaces come from the enumerations above.
            unsafe {
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = manager.GetSessionEnumerator() else { continue };
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(control) = list.GetSession(i) else { continue };
                    let state = control.GetState().unwrap_or(AudioSessionStateExpired);
                    if state == AudioSessionStateExpired {
                        continue;
                    }
                    let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
                    let pid = control2.GetProcessId().unwrap_or(0);
                    let exe = crate::win32::process_path(pid)
                        .and_then(|p| std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_string()))
                        .unwrap_or_default();
                    if !exe.eq_ignore_ascii_case(app) {
                        continue;
                    }
                    if state == AudioSessionStateActive {
                        return Ok(friendly_name(&device));
                    }
                    if fallback.is_none() {
                        fallback = friendly_name(&device);
                    }
                }
            }
        }
        Ok(fallback)
    }

    /// Every active output device: its level, whether sound is leaving through it right now,
    /// and the apps that play on it. Read-only.
    pub fn outputs() -> Result<Vec<super::OutputDevice>, String> {
        ensure_com();
        let mut out = Vec::new();
        // SAFETY: COM is initialised on this thread; every interface comes from the enumerator,
        // and strings the API allocates are freed with CoTaskMemFree (`take_string`).
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(err)?;
            let default_id = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia))
                .ok()
                .and_then(|d| d.GetId().ok())
                .map(|p| take_string(p))
                .unwrap_or_default();
            let collection = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).map_err(err)?;
            for i in 0..collection.GetCount().map_err(err)? {
                let Ok(device) = collection.Item(i) else { continue };
                let id = device.GetId().map(|p| take_string(p)).unwrap_or_default();
                let (level, muted) = match device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    Ok(ep) => (ep.GetMasterVolumeLevelScalar().unwrap_or(0.0), ep.GetMute().map(|b| b.as_bool()).unwrap_or(false)),
                    Err(_) => (0.0, false),
                };
                let peak = device.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).ok().and_then(|m| m.GetPeakValue().ok()).unwrap_or(0.0);
                let mut apps: Vec<String> = Vec::new();
                if let Ok(list) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).and_then(|m| m.GetSessionEnumerator()) {
                    for n in 0..list.GetCount().unwrap_or(0) {
                        let Ok(control) = list.GetSession(n) else { continue };
                        if control.GetState().map(|s| s == AudioSessionStateExpired).unwrap_or(true) {
                            continue;
                        }
                        let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
                        let name = if control2.IsSystemSoundsSession().0 == 0 {
                            "System sounds".to_string()
                        } else {
                            crate::win32::process_path(control2.GetProcessId().unwrap_or(0))
                                .and_then(|p| std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_string()))
                                .or_else(|| control2.GetSessionIdentifier().ok().map(|p| take_string(p)).and_then(|id| super::exe_in_identifier(&id)))
                                .unwrap_or_default()
                        };
                        if !name.is_empty() && !apps.iter().any(|a| a.eq_ignore_ascii_case(&name)) {
                            apps.push(name);
                        }
                    }
                }
                out.push(super::OutputDevice { name: friendly_name(&device).unwrap_or_else(|| "Unnamed output".to_string()), default: !id.is_empty() && id == default_id, id, level, muted, peak, apps });
            }
        }
        Ok(out)
    }

    pub fn list() -> Result<Vec<AppSession>, String> {
        let mut seen: Vec<AppSession> = Vec::new();
        for (s, _) in sessions()? {
            // One row per app (Chrome has a session per tab process and per device).
            if !seen.iter().any(|x| x.name.eq_ignore_ascii_case(&s.name)) {
                seen.push(s);
            }
        }
        Ok(seen)
    }

    /// (process name, pid) of every app whose audio is playing right now: an active session with
    /// a peak above silence on any output device (system sounds excluded).
    pub fn audible() -> Result<Vec<(String, u32)>, String> {
        let mut out: Vec<(String, u32)> = Vec::new();
        for device in render_devices()? {
            // SAFETY: interfaces come from the enumerations above; COM is initialised on the
            // Win32 worker thread these functions run on.
            unsafe {
                let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(list) = manager.GetSessionEnumerator() else { continue };
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(control) = list.GetSession(i) else { continue };
                    if control.GetState().map(|s| s != AudioSessionStateActive).unwrap_or(true) {
                        continue;
                    }
                    let Ok(control2) = control.cast::<IAudioSessionControl2>() else { continue };
                    // S_OK (0) means this is the system sounds session.
                    if control2.IsSystemSoundsSession().0 == 0 {
                        continue;
                    }
                    let Ok(meter) = control.cast::<IAudioMeterInformation>() else { continue };
                    if meter.GetPeakValue().unwrap_or(0.0) < 0.001 {
                        continue;
                    }
                    let pid = control2.GetProcessId().unwrap_or(0);
                    let name = crate::win32::process_path(pid)
                        .and_then(|p| std::path::Path::new(&p).file_stem().map(|s| s.to_string_lossy().to_string()))
                        .unwrap_or_default();
                    if pid != 0 && !name.is_empty() && !out.iter().any(|(_, p)| *p == pid) {
                        out.push((name, pid));
                    }
                }
            }
        }
        Ok(out)
    }

    /// Applies `change` to every session of the wanted apps (all of them: Discord and Chrome
    /// play through several processes) or, with `others`, to every other session that may be
    /// muted. One entry per app: how it was and how it is now.
    pub fn apply(wanted: &[String], others: bool, change: super::Change) -> Result<Vec<super::Applied>, String> {
        let all = sessions()?;
        let mut chosen: Vec<&(AppSession, ISimpleAudioVolume)> = if others {
            all.iter().filter(|(s, _)| !super::session_matches(s, wanted) && !super::keeps_playing(&s.name)).collect()
        } else {
            all.iter().filter(|(s, _)| super::session_matches(s, wanted)).collect()
        };
        if chosen.is_empty() && !others {
            // No executable or session name matched: window titles and close spellings.
            let windows = crate::win32::app_windows();
            chosen = all
                .iter()
                .filter(|(s, _)| {
                    let titles: Vec<String> = windows.iter().filter(|w| w.pid == s.pid && s.pid != 0).map(|w| w.title.clone()).collect();
                    super::session_matches_loosely(s, wanted, &titles)
                })
                .collect();
        }
        let touch = change == super::Change::default();
        let mut hit: Vec<super::Applied> = Vec::new();
        let mut failure: Option<String> = None;
        for (s, volume) in chosen {
            let before = (s.level, s.muted);
            let after = change.on(before);
            // SAFETY: valid ISimpleAudioVolume; a null event context is allowed.
            let result = unsafe {
                let mut r = Ok(());
                if touch || (after.0 - before.0).abs() > 1e-4 {
                    r = volume.SetMasterVolume(after.0, std::ptr::null());
                }
                if r.is_ok() && (touch || after.1 != before.1) {
                    r = volume.SetMute(BOOL::from(after.1), std::ptr::null());
                }
                r
            };
            // One stubborn session (a protected process) never stops the others.
            match result {
                Ok(()) => {
                    if !hit.iter().any(|h| h.name.eq_ignore_ascii_case(&s.name)) {
                        hit.push(super::Applied { name: s.name.clone(), before, after });
                    }
                }
                Err(e) => failure = Some(format!("{}: {}", s.name, err(e))),
            }
        }
        match (hit.is_empty(), failure) {
            (true, Some(why)) => Err(why),
            _ => Ok(hit),
        }
    }
}

#[cfg(windows)]
async fn com<R: Send + 'static>(f: impl FnOnce() -> Result<R, String> + Send + 'static) -> Result<R, String> {
    crate::win32::call(f).await?
}

#[cfg(not(windows))]
async fn com<R: Send + 'static>(f: impl FnOnce() -> Result<R, String> + Send + 'static) -> Result<R, String> {
    crate::kde::blocking(f).await?
}

#[cfg(target_os = "linux")]
pub use imp::{new_stream_on, own_streams, Set};

/// PipeWire's PulseAudio layer through `pactl`: its sink inputs are the apps' sessions.
#[cfg(not(windows))]
mod imp {
    use super::{AppSession, Applied, Change, MicState, OutputDevice};
    use serde_json::Value;
    use std::process::Command;
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    /// What `pactl` answered since the sound last changed (`sound_events`), by what it was asked.
    pub(super) struct Known {
        /// Whether somebody listens for changes: else nothing is kept.
        pub listening: bool,
        /// Counts the changes: an answer one of them overtook is not kept.
        round: u64,
        said: Vec<(String, Instant, String)>,
        /// When the server last took no connection (it is gone, or full): it is left alone for a moment.
        refused: Option<Instant>,
    }

    /// A change nobody told of is seen after this at the latest.
    const KEPT: Duration = Duration::from_secs(20);

    impl Known {
        pub const fn new() -> Self {
            Self { listening: false, round: 0, said: Vec::new(), refused: None }
        }

        pub fn changed(&mut self) {
            self.round += 1;
            self.said.clear();
        }

        pub fn get(&self, asked: &str, now: Instant) -> Option<String> {
            self.said.iter().find(|(of, at, _)| of == asked && now.saturating_duration_since(*at) < KEPT).map(|(.., said)| said.clone())
        }

        pub fn keep(&mut self, round: u64, asked: String, now: Instant, said: &str) {
            if self.listening && round == self.round {
                self.said.retain(|(of, ..)| *of != asked);
                self.said.push((asked, now, said.to_string()));
            }
        }

        pub fn round(&self) -> u64 {
            self.round
        }
    }

    static KNOWN: Mutex<Known> = Mutex::new(Known::new());

    pub(super) fn known() -> MutexGuard<'static, Known> {
        KNOWN.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether `args` only ask: such an answer holds until something changes.
    /// (Not who the server's clients are: nobody tells of those coming and going.)
    pub(super) fn asks(args: &[&str]) -> bool {
        args.contains(&"list") && !args.contains(&"clients") || args.first().is_some_and(|a| a.starts_with("get-"))
    }

    fn pactl(args: &[&str]) -> Result<String, String> {
        let (asked, now) = (args.join(" "), Instant::now());
        let round = {
            let known = known();
            if let Some(said) = known.get(&asked, now) {
                return Ok(said);
            }
            if known.refused.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_secs(2)) {
                return Err("The sound server takes no connection.".into());
            }
            known.round()
        };
        let out = Command::new("pactl").args(args).output().map_err(|e| format!("pactl: {e} (install it with: sudo pacman -S libpulse)"))?;
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        match (out.status.success(), asks(args)) {
            (false, _) => {
                let why = String::from_utf8_lossy(&out.stderr);
                if why.contains("Connection failure") {
                    known().refused = Some(now);
                }
                return Err(format!("pactl failed: {}", why.trim()));
            }
            (true, true) => known().keep(round, asked, now, &said),
            // (What he changed himself is known to be old before the server tells of it.)
            (true, false) => known().changed(),
        }
        Ok(said)
    }

    fn items(kind: &str) -> Result<Vec<Value>, String> {
        match serde_json::from_str(&pactl(&["-f", "json", "list", kind])?) {
            Ok(Value::Array(a)) => Ok(a),
            _ => Err(format!("pactl: no {kind} list")),
        }
    }

    /// The loudest channel of a `volume` object, 0.0-1.0 (louder than 100 % reads as 1).
    fn level_of(volume: &Value) -> f32 {
        let loudest = volume.as_object().into_iter().flat_map(|c| c.values()).filter_map(|c| c["value_percent"].as_str()?.trim_end_matches('%').parse::<f32>().ok()).fold(0.0, f32::max);
        (loudest / 100.0).min(1.0)
    }

    /// "Volume: front-left: 26214 /  40% / -23.94 dB, …" → 0.4.
    pub(super) fn level_in_text(text: &str) -> Option<f32> {
        Some((text.split('/').nth(1)?.trim().trim_end_matches('%').parse::<f32>().ok()? / 100.0).min(1.0))
    }

    /// One app's stream: the session and where it plays (a sink, or for a recorder a source).
    pub(super) struct Stream {
        pub session: AppSession,
        pub index: u64,
        pub device: u64,
        pub corked: bool,
        /// How long what it hands over takes to sound (s), where it counts that as played.
        pub delay: Option<f32>,
    }

    /// The streams of a `list sink-inputs` / `list source-outputs` answer.
    pub(super) fn streams(items: &[Value], device_key: &str) -> Vec<Stream> {
        items
            .iter()
            .filter_map(|i| {
                let p = &i["properties"];
                let text = |k: &str| p[k].as_str().filter(|s| !s.is_empty()).map(str::to_string);
                let (app, pid) = (text("application.name"), p["application.process.id"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0));
                // (A player built on cpal names no program, only "cpal-pulseaudio-2720", or "Sonora"
                // since its 0.54. Its music was never found, and the default output listened to in
                // its place.)
                let cpal = app.is_some() && text("application.process.binary").is_none();
                let program = || cpal.then(|| std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()).flatten().map(|name| name.trim().to_string());
                let name = text("application.process.binary").or_else(program).or_else(|| app.clone())?;
                let labels = [app, text("media.name")].into_iter().flatten().filter(|l| *l != name).collect();
                let session = AppSession { name, pid, level: level_of(&i["volume"]), muted: i["mute"].as_bool().unwrap_or(false), labels };
                // (Such a player counts what it has handed over as played: its buffer and one
                // block of the server's lie between that and the sound. 128 ms for Sonora, and
                // 110 to 140 measured, Sir's PC 2026-12-16.)
                let delay = cpal.then(|| buffered(i, p)).flatten();
                Some(Stream { session, index: i["index"].as_u64()?, device: i[device_key].as_u64().unwrap_or(u64::MAX), corked: i["corked"].as_bool().unwrap_or(false), delay })
            })
            .collect()
    }

    /// A stream's buffer and the server's block (s): "32768" bytes of "float32le 2ch 48000Hz",
    /// and "2048/48000".
    fn buffered(stream: &Value, properties: &Value) -> Option<f32> {
        let sample = stream["sample_specification"].as_str()?;
        let mut parts = sample.split_whitespace();
        let bits: f32 = parts.next()?.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok()?;
        let channels: f32 = parts.next()?.trim_end_matches("ch").parse().ok()?;
        let rate: f32 = parts.next()?.trim_end_matches("Hz").parse().ok()?;
        let held: f32 = properties["pulse.attr.tlength"].as_str()?.parse().ok()?;
        let (block, per) = properties["node.latency"].as_str().and_then(|l| l.split_once('/')).unwrap_or(("0", "1"));
        let delay = held / (bits / 8.0 * channels * rate) + block.parse::<f32>().ok()? / per.parse::<f32>().ok()?;
        (0.0..1.0).contains(&delay).then_some(delay)
    }

    pub fn delay_of(app: &str) -> Option<f32> {
        inputs().ok()?.into_iter().find(|s| s.session.name.eq_ignore_ascii_case(app)).and_then(|s| s.delay)
    }

    fn inputs() -> Result<Vec<Stream>, String> {
        Ok(streams(&items("sink-inputs")?, "sink"))
    }

    /// His own streams, by the server's number.
    #[cfg(target_os = "linux")]
    pub fn own_streams() -> Vec<u64> {
        let (Ok(streams), Ok(clients)) = (items("sink-inputs"), items("clients")) else { return Vec::new() };
        played_by(&streams, &clients, &std::process::id().to_string()).iter().filter_map(|s| s["index"].as_u64()).collect()
    }

    /// The stream he has just opened (none of `before`) plays on the output called `output`, else
    /// on the default one. The server lists it a moment after it was opened, and remembers its place.
    #[cfg(target_os = "linux")]
    pub fn new_stream_on(output: Option<String>, before: Vec<u64>) {
        std::thread::spawn(move || {
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(100));
                let Some(new) = own_streams().into_iter().find(|s| !before.contains(s)) else { continue };
                let sink = match &output {
                    None => Some("@DEFAULT_SINK@".to_string()),
                    Some(name) => items("sinks").ok().and_then(|all| all.iter().find(|d| d["description"].as_str() == Some(name)).and_then(|d| d["name"].as_str().map(str::to_string))),
                };
                match sink.ok_or("it is gone".to_string()).and_then(|sink| pactl(&["move-sink-input", &new.to_string(), &sink])) {
                    Ok(_) => tracing::info!("[TTS] His voice plays on '{}'", output.as_deref().unwrap_or("the default output")),
                    Err(e) => tracing::warn!("[TTS] His voice could not be put on '{}': {e}", output.as_deref().unwrap_or("the default output")),
                }
                return;
            }
        });
    }

    fn mute_arg(on: bool) -> &'static str {
        if on { "1" } else { "0" }
    }

    pub fn master_state() -> Result<(f32, bool), String> {
        let level = level_in_text(&pactl(&["get-sink-volume", "@DEFAULT_SINK@"])?).ok_or("could not read pactl's volume")?;
        Ok((level, pactl(&["get-sink-mute", "@DEFAULT_SINK@"])?.contains("yes")))
    }

    /// Writes the level and mute state where they differ from `before` (with `all`, both).
    pub fn master_write(before: (f32, bool), (level, muted): (f32, bool), all: bool) -> Result<(), String> {
        if all || (level - before.0).abs() > 1e-4 {
            pactl(&["set-sink-volume", "@DEFAULT_SINK@", &format!("{:.0}%", level.clamp(0.0, 1.0) * 100.0)])?;
        }
        if all || muted != before.1 {
            pactl(&["set-sink-mute", "@DEFAULT_SINK@", mute_arg(muted)])?;
        }
        Ok(())
    }

    /// Mutes or unmutes every output `pick` (its id, its description, whether it is muted now)
    /// chooses. The ids (sink names) of those it changed.
    pub fn outputs_mute(muted: bool, pick: &dyn Fn(&str, &str, bool) -> bool) -> Result<Vec<String>, String> {
        let picked: Vec<String> = items("sinks")?
            .iter()
            .filter_map(|d| Some((d["name"].as_str()?, d["description"].as_str().unwrap_or(""), d["mute"].as_bool().unwrap_or(false))))
            .filter(|(id, name, now)| pick(id, name, *now))
            .map(|(id, ..)| id.to_string())
            .collect();
        let done = set_sinks(picked.iter().map(|id| (id.clone(), Set::Mute(muted))).collect());
        Ok(picked.into_iter().zip(done).filter(|(_, done)| *done).map(|(id, _)| id).collect())
    }

    /// Sets the level (0-1) of each output by its sink name; its mute stays as it is.
    pub fn set_output_levels(levels: &[(String, f32)]) -> Result<(), String> {
        let done = set_sinks(levels.iter().map(|(id, level)| (id.clone(), Set::Level(*level))).collect());
        if done.contains(&false) { Err("an output kept its level".into()) } else { Ok(()) }
    }

    /// What is set on an output.
    pub enum Set {
        Mute(bool),
        Level(f32),
    }

    /// Sets outputs, by their sink names, all in one breath: whether each took it. (A `pactl` for
    /// each took a quarter of a second for the twenty of an audio router, five times over while a
    /// mute fades, and the server turned some of so many away: Sir's PC, 2026-12-26.)
    fn set_sinks(changes: Vec<(String, Set)>) -> Vec<bool> {
        #[cfg(target_os = "linux")]
        match crate::sound_events::set(&changes) {
            Ok(done) => {
                known().changed();
                return done;
            }
            Err(e) => tracing::debug!("[MIXER] The sound server took nothing at once, so each by itself: {e}"),
        }
        let one = |(id, set): &(String, Set)| match set {
            Set::Mute(muted) => pactl(&["set-sink-mute", id, mute_arg(*muted)]),
            Set::Level(level) => pactl(&["set-sink-volume", id, &format!("{:.0}%", level.clamp(0.0, 1.0) * 100.0)]),
        };
        changes.iter().map(|change| one(change).is_ok()).collect()
    }

    fn device_name(devices: &[Value], index: u64) -> Option<String> {
        devices.iter().find(|d| d["index"].as_u64() == Some(index)).and_then(|d| d["description"].as_str()).map(str::to_string)
    }

    /// The sound server's own name for an output known by its description ("OpenXLR Music" →
    /// "OpenXLR_ch_music"): what PipeWire's recorder is pointed at.
    pub fn sink_node(device: &str) -> Option<String> {
        items("sinks").ok()?.iter().find(|d| d["description"] == device || d["name"] == device).and_then(|d| d["name"].as_str()).map(str::to_string)
    }

    /// The sink `app` plays to (its running stream first), read-only.
    pub fn output_device_of(app: &str) -> Result<Option<String>, String> {
        let mut mine: Vec<Stream> = inputs()?.into_iter().filter(|s| s.session.name.eq_ignore_ascii_case(app)).collect();
        mine.sort_by_key(|s| s.corked);
        Ok(mine.first().and_then(|s| device_name(&items("sinks").ok()?, s.device)))
    }

    /// The microphone `app` records from (a recording stream exists only while it records).
    pub fn input_device_of(app: &str) -> Result<Option<String>, String> {
        let recorders = streams(&items("source-outputs")?, "source");
        Ok(recorders.iter().find(|s| s.session.name.eq_ignore_ascii_case(app)).and_then(|s| device_name(&items("sources").ok()?, s.device)))
    }

    /// Whether a source is a sink's monitor (what the loudspeakers play): no microphone. (By its
    /// name and class too: `pactl` has written the sink it listens to under more than one key.)
    fn is_monitor(source: &Value) -> bool {
        let text = |v: &Value| v.as_str().unwrap_or("").to_string();
        text(&source["name"]).ends_with(".monitor") || text(&source["properties"]["device.class"]) == "monitor" || ["monitor_of_sink", "monitor_source"].iter().any(|key| !matches!(text(&source[*key]).as_str(), "" | "n/a"))
    }

    /// What makes Sir heard where nothing lets him choose a microphone before he is (J.A.I.OS:
    /// its desktop has no sound settings in reach of someone who is not heard): `pactl`'s
    /// arguments, in order. The default source stays when it is a microphone with something in
    /// its jack; else the first such one becomes it, one on USB (a headset) before the board's
    /// own. It is unmuted, and turned up when it stands under a third.
    pub(super) fn heard_by(default: &str, sources: &[Value]) -> Vec<Vec<String>> {
        let name = |s: &Value| s["name"].as_str().unwrap_or("").to_string();
        let empty_jack = |s: &Value| s["ports"].as_array().into_iter().flatten().any(|p| p["name"] == s["active_port"] && p["availability"].as_str() == Some("not available"));
        let mut microphones: Vec<&Value> = sources.iter().filter(|s| !is_monitor(s) && !empty_jack(s)).collect();
        microphones.sort_by_key(|s| s["properties"]["device.bus"].as_str() != Some("usb"));
        let Some(microphone) = microphones.iter().find(|s| name(s) == default.trim()).or(microphones.first()) else { return Vec::new() };
        let step = |args: &[&str]| args.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let (it, mut steps) = (name(microphone), Vec::new());
        if it != default.trim() {
            steps.push(step(&["set-default-source", &it]));
        }
        if microphone["mute"].as_bool() == Some(true) {
            steps.push(step(&["set-source-mute", &it, "0"]));
        }
        if level_of(&microphone["volume"]) < 0.34 {
            steps.push(step(&["set-source-volume", &it, "100%"]));
        }
        steps
    }

    /// Carries `heard_by` out; what was done, for the log.
    pub fn make_heard() -> Result<Vec<String>, String> {
        let steps = heard_by(&pactl(&["get-default-source"])?, &items("sources")?);
        for step in &steps {
            pactl(&step.iter().map(String::as_str).collect::<Vec<_>>())?;
        }
        Ok(steps.into_iter().map(|step| step.join(" ")).collect())
    }

    /// The default source (never a sink's monitor): its name, level and mute. `peak` stays 0.
    pub fn microphone_state() -> Result<Option<MicState>, String> {
        let default = pactl(&["get-default-source"])?;
        let sources = items("sources")?;
        let Some(source) = sources.iter().find(|s| s["name"].as_str() == Some(default.trim()) && !is_monitor(s)) else { return Ok(None) };
        Ok(Some(MicState { name: source["description"].as_str().unwrap_or("the default microphone").to_string(), level: level_of(&source["volume"]), muted: source["mute"].as_bool().unwrap_or(false), peak: 0.0 }))
    }

    /// Every output: its level, whether it is running (sound leaving: peak 1) and its apps.
    pub fn outputs() -> Result<Vec<OutputDevice>, String> {
        let default = pactl(&["get-default-sink"])?;
        let inputs = inputs()?;
        Ok(items("sinks")?
            .iter()
            .map(|d| {
                let index = d["index"].as_u64();
                let mut apps: Vec<String> = Vec::new();
                for s in inputs.iter().filter(|s| Some(s.device) == index) {
                    let name = super::display_name(&s.session.name);
                    if !apps.contains(&name) {
                        apps.push(name);
                    }
                }
                OutputDevice {
                    id: d["name"].as_str().unwrap_or_default().to_string(),
                    name: d["description"].as_str().unwrap_or("Unnamed output").to_string(),
                    default: d["name"].as_str() == Some(default.trim()),
                    level: level_of(&d["volume"]),
                    muted: d["mute"].as_bool().unwrap_or(false),
                    peak: if d["state"].as_str() == Some("RUNNING") { 1.0 } else { 0.0 },
                    apps,
                }
            })
            .collect())
    }

    pub fn list() -> Result<Vec<AppSession>, String> {
        let mut seen: Vec<AppSession> = Vec::new();
        for s in inputs()? {
            if !seen.iter().any(|x| x.name.eq_ignore_ascii_case(&s.session.name)) {
                seen.push(s.session);
            }
        }
        Ok(seen)
    }

    /// The programs recording from a microphone right now (a source output that is not paused).
    pub fn recorders() -> Result<Vec<AppSession>, String> {
        Ok(recording_in(&items("source-outputs")?))
    }

    pub(super) fn recording_in(outputs: &[Value]) -> Vec<AppSession> {
        streams(outputs, "source").into_iter().filter(|s| !s.corked).map(|s| s.session).collect()
    }

    /// The recordings (their numbers) of J.A.I.'s own sound by itself, as a screen share makes them: each
    /// is aimed at his stream, not at an output.
    pub fn record_him() -> Result<Vec<u64>, String> {
        let recordings = items("source-outputs")?;
        Ok(recorded(&recordings, &items("sink-inputs")?, &items("clients")?, &std::process::id().to_string()))
    }

    /// Whether Discord's screen share records a program's stream.
    pub fn discord_shares() -> Result<bool, String> {
        Ok(items("source-outputs")?.iter().any(|r| r["properties"]["application.name"] == "discord_capture"))
    }

    fn number(v: &Value) -> String {
        v["index"].as_u64().unwrap_or(u64::MAX).to_string()
    }

    /// The streams the process `pid` plays. (One that came through ALSA names no process itself:
    /// its client does.)
    fn played_by<'a>(streams: &'a [Value], clients: &[Value], pid: &str) -> Vec<&'a Value> {
        let of = |v: &Value| v["properties"]["application.process.id"].as_str() == Some(pid);
        streams.iter().filter(|s| of(s) || clients.iter().any(|c| of(c) && s["client"].as_str() == Some(&number(c)))).collect()
    }

    pub(super) fn recorded(recordings: &[Value], streams: &[Value], clients: &[Value], pid: &str) -> Vec<u64> {
        let his: Vec<String> = played_by(streams, clients, pid).into_iter().map(number).collect();
        let of_him = |r: &&Value| r["properties"]["target.object"].as_str().is_some_and(|aim| his.iter().any(|own| own == aim));
        recordings.iter().filter(of_him).filter_map(|r| r["index"].as_u64()).collect()
    }

    /// Mutes or unmutes what `app` records. What the sound server knows the recording by
    /// (`forget_mute`), where it has such a name.
    pub fn mute_recording(app: &str, muted: bool) -> Result<Option<String>, String> {
        let outputs = items("source-outputs")?;
        let mut known = None;
        for s in streams(&outputs, "source").iter().filter(|s| s.session.name.eq_ignore_ascii_case(app)) {
            pactl(&["set-source-output-mute", &s.index.to_string(), mute_arg(muted)])?;
            let p = outputs.iter().find(|o| o["index"].as_u64() == Some(s.index)).map(|o| &o["properties"]);
            known = known.or(p.and_then(|p| ["application.id", "application.name"].iter().find_map(|k| Some(format!("{k}={}", p[*k].as_str()?)))));
        }
        Ok(known)
    }

    /// WirePlumber keeps a recording's mute for the next one of the same name, so a call muted
    /// here would leave Sir silent in the next one, with nothing to show for it. A recording of
    /// that name (`known`), thrown away and gone in half a second, is unmuted in its place.
    pub fn forget_mute(known: &str) -> Result<(), String> {
        let mut stand_in = Command::new("parecord").arg(format!("--property={known}")).args(["--raw", "/dev/null"]).spawn().map_err(|e| format!("parecord: {e}"))?;
        let pid = stand_in.id().to_string();
        let index = (0..20).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            items("source-outputs").ok()?.iter().find(|o| o["properties"]["application.process.id"].as_str() == Some(pid.as_str())).and_then(|o| o["index"].as_u64())
        });
        let done = index.ok_or_else(|| "the stand-in recording did not start".to_string()).and_then(|i| pactl(&["set-source-output-mute", &i.to_string(), "0"]));
        std::thread::sleep(std::time::Duration::from_millis(400));
        let _ = stand_in.kill();
        let _ = stand_in.wait();
        done.map(|_| ())
    }

    /// (process name, pid) of every app whose stream is playing (not paused) right now.
    pub fn audible() -> Result<Vec<(String, u32)>, String> {
        let mut out: Vec<(String, u32)> = Vec::new();
        for s in inputs()?.into_iter().filter(|s| !s.corked && !s.session.muted) {
            if !out.iter().any(|(n, _)| *n == s.session.name) {
                out.push((s.session.name, s.session.pid));
            }
        }
        Ok(out)
    }

    /// `change` on every stream of the wanted apps (or, with `others`, of every other app that may
    /// be muted); one entry per app.
    pub fn apply(wanted: &[String], others: bool, change: Change) -> Result<Vec<Applied>, String> {
        let all = inputs()?;
        let mut chosen: Vec<&Stream> = if others {
            all.iter().filter(|s| !super::session_matches(&s.session, wanted) && !super::keeps_playing(&s.session.name)).collect()
        } else {
            all.iter().filter(|s| super::session_matches(&s.session, wanted)).collect()
        };
        if chosen.is_empty() && !others {
            chosen = all.iter().filter(|s| super::session_matches_loosely(&s.session, wanted, &[])).collect();
        }
        let touch = change == Change::default();
        let mut hit: Vec<Applied> = Vec::new();
        let mut failure = None;
        for s in chosen {
            let before = (s.session.level, s.session.muted);
            let after = change.on(before);
            let index = s.index.to_string();
            let mut result = Ok(String::new());
            if touch || (after.0 - before.0).abs() > 1e-4 {
                result = pactl(&["set-sink-input-volume", &index, &format!("{:.0}%", after.0 * 100.0)]);
            }
            if result.is_ok() && (touch || after.1 != before.1) {
                result = pactl(&["set-sink-input-mute", &index, mute_arg(after.1)]);
            }
            match result {
                Ok(_) if !hit.iter().any(|h| h.name.eq_ignore_ascii_case(&s.session.name)) => hit.push(Applied { name: s.session.name.clone(), before, after }),
                Ok(_) => {}
                Err(e) => failure = Some(format!("{}: {e}", s.session.name)),
            }
        }
        match (hit.is_empty(), failure) {
            (true, Some(why)) => Err(why),
            _ => Ok(hit),
        }
    }
}

/// 30, "30", "30%" → 0.3 (whole numbers are always per cent, so 1 is 1 %); 0.3 → 0.3.
fn level_of(v: &Value) -> Option<f32> {
    let (x, whole) = match v {
        Value::Number(n) if n.is_u64() || n.is_i64() => (n.as_f64()? as f32, true),
        Value::Number(n) => (n.as_f64()? as f32, false),
        Value::String(s) => {
            let t = s.trim().trim_end_matches('%').trim().trim_end_matches("percent").trim();
            (t.parse().ok()?, !t.contains('.') && !t.contains(','))
        }
        _ => return None,
    };
    Some(if whole || x > 1.0 { x / 100.0 } else { x }.clamp(0.0, 1.0))
}

fn pct(level: f32) -> String {
    format!("{:.0} %", level * 100.0)
}

/// Layers 2 and 3 for the master volume: the endpoint from a hidden PowerShell with inline C#,
/// then the keyboard's volume keys.
#[cfg(windows)]
mod fallback {
    use base64::Engine;
    use std::path::PathBuf;
    use std::time::Duration;

    /// IAudioEndpointVolume through COM interop: the same calls as layer 1, in another process.
    const CSHARP: &str = r#"using System;
using System.Runtime.InteropServices;
[Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioEndpointVolume {
  int f(); int g(); int h(); int i();
  int SetMasterVolumeLevelScalar(float fLevel, Guid pguidEventContext);
  int j();
  int GetMasterVolumeLevelScalar(out float pfLevel);
  int k(); int l(); int m(); int n();
  int SetMute([MarshalAs(UnmanagedType.Bool)] bool bMute, Guid pguidEventContext);
  int GetMute(out bool pbMute);
}
[Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
  int Activate(ref Guid id, int clsCtx, int activationParams, out IAudioEndpointVolume aev);
}
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
  int f();
  int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice endpoint);
}
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorComObject { }
public class JaiAudio {
  static IAudioEndpointVolume Vol() {
    var enumerator = new MMDeviceEnumeratorComObject() as IMMDeviceEnumerator;
    IMMDevice dev = null;
    if (enumerator.GetDefaultAudioEndpoint(0, 0, out dev) != 0) { Marshal.ThrowExceptionForHR(enumerator.GetDefaultAudioEndpoint(0, 1, out dev)); }
    IAudioEndpointVolume epv = null;
    var epvid = typeof(IAudioEndpointVolume).GUID;
    Marshal.ThrowExceptionForHR(dev.Activate(ref epvid, 23, 0, out epv));
    return epv;
  }
  public static void SetVolume(float v) { Marshal.ThrowExceptionForHR(Vol().SetMasterVolumeLevelScalar(Math.Max(0f, Math.Min(1f, v)), Guid.Empty)); }
  public static void SetMute(bool m) { Marshal.ThrowExceptionForHR(Vol().SetMute(m, Guid.Empty)); }
  public static float GetVolume() { float v = -1; Marshal.ThrowExceptionForHR(Vol().GetMasterVolumeLevelScalar(out v)); return v; }
  public static bool GetMute() { bool m; Marshal.ThrowExceptionForHR(Vol().GetMute(out m)); return m; }
}"#;

    fn powershell() -> PathBuf {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
    }

    /// Runs `commands` after loading the interop class; returns "level|muted" read afterwards.
    async fn run(commands: &str) -> Result<(f32, bool), String> {
        let script = format!(
            "$ErrorActionPreference = 'Stop'\nAdd-Type -TypeDefinition @'\n{CSHARP}\n'@\n{commands}\n[Console]::Out.Write(([JaiAudio]::GetVolume()).ToString([Globalization.CultureInfo]::InvariantCulture) + '|' + [JaiAudio]::GetMute())"
        );
        let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let encoded = base64::engine::general_purpose::STANDARD.encode(utf16);
        let args = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", encoded.as_str()];
        let out = crate::shell::run_helper(&powershell(), args, None, &[], Duration::from_secs(20)).await.map_err(|e| format!("PowerShell could not start: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !out.success() {
            let why = String::from_utf8_lossy(&out.stderr).lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
            return Err(if why.is_empty() { format!("PowerShell ended with code {:?}", out.code) } else { why });
        }
        let (level, muted) = text.rsplit_once('|').ok_or_else(|| format!("unexpected PowerShell output '{text}'"))?;
        Ok((level.trim().parse().map_err(|_| format!("unexpected volume '{level}'"))?, muted.trim().eq_ignore_ascii_case("true")))
    }

    pub async fn set(level: Option<f32>, mute: Option<bool>, delta: Option<f32>) -> Result<(f32, bool), String> {
        let mut commands = String::new();
        if let Some(d) = delta {
            commands.push_str(&format!("[JaiAudio]::SetVolume([JaiAudio]::GetVolume() + ({:.4}))\n", d / 100.0));
        }
        if let Some(l) = level {
            commands.push_str(&format!("[JaiAudio]::SetVolume({:.4})\n", l.clamp(0.0, 1.0)));
            if l > 0.0 && mute.is_none() {
                commands.push_str("[JaiAudio]::SetMute($false)\n");
            }
        }
        if let Some(m) = mute {
            commands.push_str(if m { "[JaiAudio]::SetMute($true)\n" } else { "[JaiAudio]::SetMute($false)\n" });
        }
        run(&commands).await
    }

    /// The last resort: volume keys (each step is 2 % on Windows). An absolute level goes to
    /// zero first; mute can only be toggled.
    pub async fn keys(level: Option<f32>, mute: Option<bool>, delta: Option<f32>) -> Result<String, String> {
        use crate::win32::{tap_key, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP};
        crate::win32::call(move || -> Result<String, String> {
            let taps = |key, n: u32| -> Result<(), String> {
                for _ in 0..n {
                    tap_key(key)?;
                    std::thread::sleep(Duration::from_millis(4));
                }
                Ok(())
            };
            if let Some(l) = level {
                taps(VK_VOLUME_DOWN, 50)?;
                taps(VK_VOLUME_UP, (l.clamp(0.0, 1.0) * 50.0).round() as u32)?;
                return Ok(format!("Master volume set to about {:.0} % with the volume keys.", l * 100.0));
            }
            if let Some(d) = delta {
                taps(if d >= 0.0 { VK_VOLUME_UP } else { VK_VOLUME_DOWN }, (d.abs() / 2.0).round().max(1.0) as u32)?;
                return Ok(format!("Master volume {} by about {:.0} % with the volume keys.", if d >= 0.0 { "raised" } else { "lowered" }, d.abs()));
            }
            if let Some(m) = mute {
                taps(VK_VOLUME_MUTE, 1)?;
                return Ok(format!("Toggled the mute key (meant to {}).", if m { "mute" } else { "unmute" }));
            }
            Ok("Nothing to change.".into())
        })
        .await?
    }
}

/// A Core Audio call, asked up to three times: a wireless headset's driver answers a call now
/// and then with "a device attached to the system is not functioning" and takes the next one.
fn retrying<R>(call: impl Fn() -> Result<R, String>) -> Result<R, String> {
    let mut last = call();
    for _ in 0..2 {
        if last.is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
        last = call();
    }
    last
}

/// The master volume changed through Core Audio (or on the bench): how it was and is.
async fn master_apply(change: Change) -> Result<Applied, String> {
    if let Some(done) = bench_master(change) {
        return Ok(done);
    }
    let done = com(move || {
        let before = retrying(imp::master_state)?;
        retrying(|| imp::master_write(before, change.on(before), change == Change::default()))?;
        Ok(Applied { name: "Master".into(), before, after: retrying(imp::master_state)? })
    })
    .await?;
    ALL_MUTED.store(done.after.1, std::sync::atomic::Ordering::Relaxed);
    Ok(done)
}

/// Whether the PC's sound is muted, as the mixer last set or saw it (never the pretend mixer's):
/// the core's mute mark.
static ALL_MUTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn all_muted() -> bool {
    ALL_MUTED.load(std::sync::atomic::Ordering::Relaxed)
}

/// An app's sessions changed (or, with `others`, every other app's): how each was and is.
async fn apps_apply(wanted: Vec<String>, others: bool, change: Change) -> Result<Vec<Applied>, String> {
    // "The game" is only known to the mixer, at this moment.
    let wanted = if wanted.iter().any(|w| w == GAME) {
        let game = game_sessions(&list_audio_apps().await?);
        if game.is_empty() {
            return Err("No game has a mixer channel right now.".to_string());
        }
        wanted.into_iter().filter(|w| w != GAME).chain(game).collect()
    } else {
        wanted
    };
    if let Some(done) = bench_apply(&wanted, others, change) {
        return Ok(done);
    }
    com(move || retrying(|| imp::apply(&wanted, others, change))).await
}

/// A master-volume change through the three layers; `describe` phrases the result of layer 1
/// or 2 from the level and mute state afterwards.
async fn master_change(level: Option<f32>, mute: Option<bool>, delta: Option<f32>, describe: fn(f32, bool) -> String) -> Result<String, String> {
    let change = Change { level, step: delta.map(|d| d / 100.0), mute };
    match master_apply(change).await {
        Ok(done) => {
            remember(Target::Master, done.before);
            about(Target::Master);
            note_change(std::slice::from_ref(&done));
            // (A mute of everything leaves nothing for "more" or "same for Firefox" to go on from.)
            if level.is_some() || delta.is_some() {
                note_step(false, change);
            }
            let (now, muted) = done.after;
            // The Dynamic-Island volume bar shows where it landed.
            crate::dynamic_popups::volume("Master", (now * 100.0).round() as u8, muted);
            // (A step with nowhere left to go moved nothing, and "done" would be a claim.)
            if delta.is_some() && (now - done.before.0).abs() < 0.005 && muted == done.before.1 {
                return Ok(format!("The master volume is already at {}.", pct(now)));
            }
            Ok(describe(now, muted))
        }
        Err(error) => master_fallback(level, mute, delta, describe, error).await,
    }
}

/// Layers 2 and 3 after Core Audio failed with `error`.
#[cfg(windows)]
async fn master_fallback(level: Option<f32>, mute: Option<bool>, delta: Option<f32>, describe: fn(f32, bool) -> String, error: String) -> Result<String, String> {
    warn!("[MIXER] Core Audio failed ({error}); trying the PowerShell endpoint");
    match fallback::set(level, mute, delta).await {
        Ok((now, muted)) => return Ok(describe(now, muted)),
        Err(e) => warn!("[MIXER] PowerShell endpoint failed ({e}); using the volume keys"),
    }
    fallback::keys(level, mute, delta).await.map_err(|e| format!("{error}; the volume keys failed too ({e})"))
}

#[cfg(not(windows))]
async fn master_fallback(_: Option<f32>, _: Option<bool>, _: Option<f32>, _: fn(f32, bool) -> String, error: String) -> Result<String, String> {
    Err(error)
}

pub async fn set_master_volume(level: f32) -> Result<String, String> {
    master_change(Some(level.clamp(0.0, 1.0)), None, None, |now, _| format!("Master volume set to {}.", pct(now))).await
}

/// `delta` in volume points (-100..100).
pub async fn change_master_volume(delta: f32) -> Result<String, String> {
    let unmute = (delta > 0.0).then_some(false);
    master_change(None, unmute, Some(delta), |now, _| format!("Master volume now {}.", pct(now))).await
}

/// Mutes that end by themselves ("mute Discord for 10 minutes"): whom, the timer that counts, and when it ends (Unix
/// time in ms). A later mute or unmute of the same target takes the timer's job away.
static TIMED_MUTES: std::sync::Mutex<Vec<(String, u64, i64)>> = std::sync::Mutex::new(Vec::new());
static MUTE_TIMERS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn timed_mutes() -> std::sync::MutexGuard<'static, Vec<(String, u64, i64)>> {
    TIMED_MUTES.lock().unwrap_or_else(|e| e.into_inner())
}

/// The name a target goes by in the mixer's own lists.
fn target_key(target: &Target) -> String {
    match target {
        Target::Master => "Master".to_string(),
        Target::App(app) => clean(app),
    }
}

/// The mute just made ends at `ends` (Unix time in ms), without a word and without touching what "it" means.
fn unmute_at(target: Target, ends: i64) {
    let key = target_key(&target);
    let id = MUTE_TIMERS.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    let timer = (key, id, ends);
    timed_mutes().push(timer.clone());
    let on_bench = bench().is_some();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis((ends - chrono::Utc::now().timestamp_millis()).max(0) as u64)).await;
        // (A program that plays nothing at that moment has no channel, and the sound server mutes it again with its next
        // one: it is tried until it has one, for half a day. A timer started on the pretend mixer never reaches the real one,
        // and one that a word of his has ended is gone.)
        for _ in 0..1440 {
            if bench().is_some() != on_bench || !timed_mutes().iter().any(|(_, timer, _)| *timer == id) {
                break;
            }
            // (All the sound comes back as "unmute" brings it: every output "mute" silenced too.)
            let done = match &target {
                // (It ends the timer first, as a word of his does: one that did not get through goes on.)
                Target::Master => set_master_mute(false).await.inspect_err(|_| timed_mutes().push(timer.clone())).is_ok(),
                Target::App(app) => apps_apply(targets(app), false, Change { mute: Some(false), ..Change::default() }).await.is_ok_and(|hit| !hit.is_empty()),
            };
            if done {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
        timed_mutes().retain(|(_, timer, _)| *timer != id);
    });
}

/// For his next start (`goes_on`), however long he was gone: the mutes that end by themselves, and the outputs "unmute"
/// has to bring back.
pub fn mutes_stand() -> Option<Value> {
    let timed: Vec<(String, i64)> = timed_mutes().iter().map(|(key, _, ends)| (key.clone(), *ends)).collect();
    let outputs = SILENCED_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    (!timed.is_empty() || !outputs.is_empty()).then(|| json!({ "timed": timed, "outputs": outputs }))
}

pub fn mutes_take_up(was: Value) {
    *SILENCED_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner()) = serde_json::from_value(was["outputs"].clone()).unwrap_or_default();
    for (key, ends) in serde_json::from_value::<Vec<(String, i64)>>(was["timed"].clone()).unwrap_or_default() {
        // (Over by now, it ends once the sound server has answered him.)
        unmute_at(if key == "Master" { Target::Master } else { Target::App(key) }, ends.max(chrono::Utc::now().timestamp_millis() + 5000));
    }
}

/// … and after a moment's absence: what "make everything loud again" and "fade it back in" go back to.
pub fn volumes_stand() -> Option<Value> {
    let (before, silenced) = {
        let m = memory();
        (m.before.clone(), m.silenced.clone())
    };
    let (faded, last, owed) = (faded().clone(), last_change().clone(), owed().clone());
    (!before.is_empty() || !silenced.is_empty() || !faded.is_empty() || !last.is_empty() || !owed.is_empty()).then(|| json!({ "before": before, "silenced": silenced, "faded": faded, "last": last, "owed": owed }))
}

pub fn volumes_take_up(was: Value) {
    {
        let mut m = memory();
        m.before = serde_json::from_value(was["before"].clone()).unwrap_or_default();
        m.silenced = serde_json::from_value(was["silenced"].clone()).unwrap_or_default();
    }
    *faded() = serde_json::from_value(was["faded"].clone()).unwrap_or_default();
    *last_change() = serde_json::from_value(was["last"].clone()).unwrap_or_default();
    *owed() = serde_json::from_value(was["owed"].clone()).unwrap_or_default();
}

/// "10 minutes", "a minute", "half an hour", as a mute's length is said.
fn span(seconds: u64) -> String {
    match seconds {
        1 => "a second".to_string(),
        60 => "a minute".to_string(),
        1800 => "half an hour".to_string(),
        3600 => "an hour".to_string(),
        s if s % 3600 == 0 => format!("{} hours", s / 3600),
        s if s % 60 == 0 => format!("{} minutes", s / 60),
        s => format!("{s} seconds"),
    }
}

/// How long a fade takes, and in how many steps.
const FADE_TIME: std::time::Duration = std::time::Duration::from_secs(5);
const FADE_STEPS: u32 = 25;
/// From here on (s) a fade is one to fall asleep to: no volume card at every step, and music that
/// has gone silent is paused and as loud as before when it goes on.
const LONG_FADE: u64 = 30;

/// The fade that counts: any other, an undo or "loud again" ends one that is still running.
static FADE_RUN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A fade as it goes: the volumes, when it began (Unix time in ms), how long it takes, in how many steps, and whether it
/// ends in a pause (a long one into silence).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Fade {
    plan: Vec<Applied>,
    began: i64,
    takes: u64,
    steps: u32,
    pauses: bool,
}

/// The long fade that goes, by its run and the changes it has seen: with either of them gone on, it is over.
static FADING: std::sync::Mutex<Option<(u64, u64, Fade)>> = std::sync::Mutex::new(None);

/// For his next start (`goes_on`): "fade the music out over thirty minutes" sinks on.
pub fn fade_stands() -> Option<Value> {
    let fading = FADING.lock().unwrap_or_else(|e| e.into_inner());
    fading.as_ref().filter(|(run, seen, _)| FADE_RUN.load(std::sync::atomic::Ordering::Acquire) == *run && changes() == *seen).map(|(.., fade)| json!(fade))
}

pub fn fade_takes_up(was: Value) {
    if let Ok(fade) = serde_json::from_value(was) {
        go_on_fading(fade);
    }
}

/// Carries a fade on from where it is by the clock.
fn go_on_fading(fade: Fade) {
    let run = FADE_RUN.fetch_add(1, std::sync::atomic::Ordering::AcqRel) + 1;
    let (seen, long) = (changes(), fade.takes >= LONG_FADE);
    *FADING.lock().unwrap_or_else(|e| e.into_inner()) = long.then(|| (run, seen, fade.clone()));
    let Fade { plan, began, takes, steps, pauses } = fade;
    let gone = (chrono::Utc::now().timestamp_millis() - began).max(0) as f32 / (takes.max(1) * 1000) as f32;
    tokio::spawn(async move {
        for along in fade_points(steps).filter(|along| *along > gone || *along >= 1.0) {
            tokio::time::sleep(std::time::Duration::from_secs(takes) / steps).await;
            if FADE_RUN.load(std::sync::atomic::Ordering::Acquire) != run || changes() != seen || bench().is_some() {
                return;
            }
            for p in &plan {
                let level = p.before.0 + (p.after.0 - p.before.0) * along;
                if let Err(error) = set_in_passing(&p.name, Change { level: Some(level), step: None, mute: Some(p.after.1) }).await {
                    warn!("[MIXER] A fade stopped: {error}");
                    FADING.lock().unwrap_or_else(|e| e.into_inner()).take_if(|(fading, ..)| *fading == run);
                    return;
                }
            }
            if let Some(p) = plan.first().filter(|_| !long) {
                let level = p.before.0 + (p.after.0 - p.before.0) * along;
                crate::dynamic_popups::volume(&display_name(&p.name), (level * 100.0).round() as u8, p.after.1);
            }
        }
        FADING.lock().unwrap_or_else(|e| e.into_inner()).take_if(|(fading, ..)| *fading == run);
        for p in plan.iter().filter(|p| pauses && p.name != "Master") {
            let player = p.name.to_lowercase();
            let playing = crate::music::lyric_player(player.clone()).await.filter(|now| now.playing && now.app.to_lowercase().contains(&player));
            let Some(now) = playing else { continue };
            if crate::music::pause_one(&now).await {
                if let Err(error) = set_in_passing(&p.name, Change { level: Some(p.before.0), step: None, mute: Some(p.before.1) }).await {
                    warn!("[MIXER] The volume stays down after a fade: {error}");
                }
            }
        }
    });
}

/// Where each volume stood before it was faded out: what "fade it back in" goes to.
static FADED: std::sync::Mutex<Vec<(String, f32)>> = std::sync::Mutex::new(Vec::new());

fn faded() -> std::sync::MutexGuard<'static, Vec<(String, f32)>> {
    FADED.lock().unwrap_or_else(|e| e.into_inner())
}

/// One volume set in passing, with nothing remembered: a step of a fade.
async fn set_in_passing(name: &str, change: Change) -> Result<(), String> {
    if name == "Master" {
        master_apply(change).await.map(|_| ())
    } else {
        apps_apply(vec![name.to_lowercase()], false, change).await.map(|_| ())
    }
}

/// How far along a fade is at each of its steps, the last one all the way.
fn fade_points(steps: u32) -> impl Iterator<Item = f32> {
    (1..=steps).map(move |step| step as f32 / steps as f32)
}

/// "Fade the music out", "fade it back in", "turn it down slowly" (`delta`, in volume points):
/// the volume moves over a few seconds, in the background. One step for "undo that", and a volume
/// change he asks for meanwhile ends it. On the pretend mixer nobody is listening: it arrives at
/// once. "Turn the volume to 30 over ten minutes": to `level`.
async fn fade(target: Target, way: &str, delta: Option<f32>, level: Option<f32>, takes: Option<u64>) -> Result<String, String> {
    let (name, volumes): (String, Vec<(String, f32, bool)>) = match &target {
        Target::Master => {
            let (level, muted) = master_state().await?;
            ("The sound".to_string(), vec![("Master".to_string(), level, muted)])
        }
        Target::App(app) => (spoken(app), sessions_of(app).await?.into_iter().map(|s| (s.name, s.level, s.muted)).collect()),
    };
    if volumes.is_empty() {
        return Err(format!("{name} is not playing any audio right now, so it has no mixer channel to fade."));
    }
    let rising = match (level, delta) {
        (Some(to), _) => volumes.iter().any(|(_, now, _)| to > *now),
        (_, Some(d)) => d > 0.0,
        _ => way == "in",
    };
    let named = level.is_some() || delta.is_some();
    let plan: Vec<Applied> = volumes
        .iter()
        .map(|(volume, now, muted)| {
            let to = match (level, delta) {
                (Some(to), _) => to.clamp(0.0, 1.0),
                (_, Some(d)) => (now + d / 100.0).clamp(0.0, 1.0),
                // Nothing to go back to: an app's own level is full by nature, the master's is not.
                _ if rising => faded().iter().find(|(faded, _)| faded == volume).map_or(if volume == "Master" { 0.5 } else { 1.0 }, |(_, level)| *level),
                _ => 0.0,
            };
            Applied { name: volume.clone(), before: (*now, *muted), after: (to, *muted && !rising) }
        })
        .collect();
    if plan.iter().all(|p| (p.after.0 - p.before.0).abs() < 0.005) {
        return Ok(format!("{name} is already at {}.", pct(plan[0].after.0)));
    }
    if !named && !rising {
        let mut kept = faded();
        kept.retain(|(volume, _)| !plan.iter().any(|p| p.name == *volume));
        kept.extend(plan.iter().map(|p| (p.name.clone(), p.before.0)));
    }
    note_change(&plan);
    for p in &plan {
        remember(if p.name == "Master" { Target::Master } else { Target::App(p.name.to_lowercase()) }, p.before);
    }
    about(target);
    forget_step();
    let said = match (level, named, rising) {
        (Some(to), ..) => format!("Bringing {} to {} slowly.", lowered_name(&name), pct(to)),
        (_, true, true) => format!("Bringing {} up slowly.", lowered_name(&name)),
        (_, true, false) => format!("Turning {} down slowly.", lowered_name(&name)),
        (_, false, true) => format!("Fading {} in.", lowered_name(&name)),
        (_, false, false) => format!("Fading {} out.", lowered_name(&name)),
    };
    let said = takes.map_or(said.clone(), |secs| format!("{} over {}.", said.trim_end_matches('.').trim_end_matches(" slowly"), span(secs)));
    if bench().is_some() {
        FADE_RUN.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        for p in &plan {
            set_in_passing(&p.name, Change { level: Some(p.after.0), step: None, mute: Some(p.after.1) }).await?;
        }
        return Ok(said);
    }
    let (takes, steps) = takes.map_or((FADE_TIME.as_secs(), FADE_STEPS), |secs| (secs, (secs / 2).clamp(u64::from(FADE_STEPS), 600) as u32));
    go_on_fading(Fade { plan, began: chrono::Utc::now().timestamp_millis(), takes, steps, pauses: takes >= LONG_FADE && !rising && !named });
    Ok(said)
}

/// "The sound", "the music", "the game" inside a sentence; a program's name stays as it is.
fn lowered_name(name: &str) -> String {
    match name {
        "The sound" => "the sound".to_string(),
        "Music" | "Musik" => "the music".to_string(),
        "Game" => "the game".to_string(),
        name => name.to_string(),
    }
}

/// The outputs besides the default one that "mute" silenced, for "unmute" to bring back.
static SILENCED_OUTPUTS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Whether "mute" or "unmute" switches an output (`now`: muted now): "mute" every one not muted
/// yet, "unmute" only those "mute" silenced, never one Sir muted himself. A microphone's own
/// output (Wave Link has one per microphone) is never touched: muted, it could leave him deaf to
/// "unmute".
fn switches(muted: bool, now: bool, (id, name): (&str, &str), silenced: &[String]) -> bool {
    let name = name.to_lowercase();
    if ["microphone", "mikrofon"].iter().any(|m| name.contains(m)) {
        return false;
    }
    if muted { !now } else { now && silenced.iter().any(|s| s == id) }
}

/// The outputs "mute" leaves alone: the one his own voice plays on (he still answers, an alarm
/// still rings) and the audio router's own (Wave Link feeds the microphone through one).
fn kept_outputs(outputs: Vec<OutputDevice>) -> Vec<String> {
    outputs.into_iter().filter(|d| d.apps.iter().any(|a| keeps_playing(a))).map(|d| d.name).collect()
}

/// Whether the sound is off: the default output muted, or outputs "mute" silenced.
pub async fn is_muted() -> bool {
    !SILENCED_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner()).is_empty() || master_state().await.is_ok_and(|(_, muted)| muted)
}

/// Every output follows the default one's mute. "Mute" is all the sound (Sir, 2026-12-02: "when
/// i say Mute than Jai should mute all audio"): behind an audio router such as Wave Link the
/// apps play on its own outputs, which the default output's mute never reached.
async fn every_output_mute(muted: bool) {
    if bench().is_some() {
        return;
    }
    let silenced = SILENCED_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let kept = if muted { kept_outputs(com(imp::outputs).await.unwrap_or_default()) } else { Vec::new() };
    match com(move || imp::outputs_mute(muted, &|id, name, now| !kept.iter().any(|k| k == name) && switches(muted, now, (id, name), &silenced))).await {
        Ok(changed) => {
            let mut kept = SILENCED_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner());
            kept.retain(|id| !changed.contains(id));
            if muted {
                kept.extend(changed);
            }
        }
        Err(e) => warn!("[MIXER] Could not mute every output: {e}"),
    }
}

/// The master volume put back as it was, and every output a mute of his had silenced with it.
async fn master_back(change: Change) -> Result<Applied, String> {
    let done = master_apply(change).await?;
    if !done.after.1 || done.after.1 != done.before.1 {
        every_output_mute(done.after.1).await;
    }
    Ok(done)
}

/// How long "mute" takes the sound down before the mute, and "unmute" brings it back up.
const MUTE_FADE: std::time::Duration = std::time::Duration::from_millis(200);
const MUTE_FADE_STEPS: u32 = 5;

/// One mute or unmute at a time: the next one waits for the fade of the one before.
static MUTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The outputs a mute (or unmute) fades, by id, at the level each keeps: the default one and
/// every one `every_output_mute` switches, as long as it has a level to fade. Where real ones
/// are among them, those alone: what an audio router's channels play is heard through them.
/// (Twenty channels in ten steps took twelve seconds, Sir, 2026-12-14.)
fn fading_outputs(outputs: &[OutputDevice], muted: bool, silenced: &[String]) -> Vec<(String, f32)> {
    let kept = if muted { kept_outputs(outputs.to_vec()) } else { Vec::new() };
    let mut fading: Vec<&OutputDevice> = outputs
        .iter()
        .filter(|d| d.muted != muted && d.level > 0.005)
        .filter(|d| d.default || (!kept.contains(&d.name) && switches(muted, d.muted, (&d.id, &d.name), silenced)))
        .collect();
    let real = |d: &OutputDevice| ["alsa_output.", "bluez_output."].iter().any(|kind| d.id.starts_with(kind));
    if fading.iter().any(|d| real(d)) {
        fading.retain(|d| d.default || real(d));
    }
    fading.into_iter().map(|d| (d.id.clone(), d.level)).collect()
}

/// The fading outputs brought down (or `up`) in `MUTE_FADE`. Each step has its own moment, so
/// what the calls take is part of the fade, not added to it.
async fn fade_outputs(fading: &[(String, f32)], up: bool) {
    let start = tokio::time::Instant::now();
    for along in fade_points(MUTE_FADE_STEPS) {
        fade_step(fading, if up { along } else { 1.0 - along }, Some(start + MUTE_FADE.mul_f32(along))).await;
    }
}

/// The fading outputs at `share` of their own levels, their mutes left alone, not before `due`.
/// (On the pretend mixer the master stands for them all, and nothing waits.)
async fn fade_step(fading: &[(String, f32)], share: f32, due: Option<tokio::time::Instant>) {
    let levels: Vec<(String, f32)> = fading.iter().map(|(id, level)| (id.clone(), level * share)).collect();
    let on_bench = {
        let mut bench = bench_lock();
        if let (Some(bench), Some((_, level))) = (bench.as_mut(), levels.first()) {
            bench.master.0 = *level;
        }
        bench.is_some()
    };
    if on_bench || levels.is_empty() {
        return;
    }
    if let Some(due) = due {
        tokio::time::sleep_until(due).await;
    }
    if let Err(e) = com(move || imp::set_output_levels(&levels)).await {
        warn!("[MIXER] A mute's fade went wrong: {e}");
    }
}

/// "Mute" takes the sound down in a moment, then mutes and puts each level back under the
/// mute; "unmute" unmutes at zero and brings it back up to where it was. Never a cut (Sir,
/// 2026-12-03). The undo and "loud again" see the volumes as they were, not on their way down.
pub async fn set_master_mute(muted: bool) -> Result<String, String> {
    timed_mutes().retain(|(key, ..)| key != "Master");
    let _one = MUTING.lock().await;
    let before = master_state().await.ok();
    let fading = match bench() {
        Some(bench) => fading_outputs(&[OutputDevice { id: "Master".into(), name: "Master".into(), default: true, level: bench.master.0, muted: bench.master.1, peak: 0.0, apps: Vec::new() }], muted, &[]),
        None => {
            let silenced = SILENCED_OUTPUTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
            fading_outputs(&com(imp::outputs).await.unwrap_or_default(), muted, &silenced)
        }
    };
    if let Some(before) = before {
        remember(Target::Master, before);
    }
    if muted {
        fade_outputs(&fading, false).await;
    } else {
        fade_step(&fading, 0.0, None).await;
    }
    let seen = changes();
    let out = master_change(None, Some(muted), None, |_, m| if m { "All sound muted.".into() } else { "Sound unmuted.".into() }).await;
    every_output_mute(muted).await;
    if muted {
        fade_step(&fading, 1.0, None).await;
    } else {
        fade_outputs(&fading, true).await;
    }
    if let Some(before) = before.filter(|_| changes() != seen && !fading.is_empty()) {
        if let Some(master) = last_change().iter_mut().find(|a| a.name == "Master") {
            master.before = before;
        }
        crate::dynamic_popups::volume("Master", (before.0 * 100.0).round() as u8, muted);
    }
    let out = out?;
    if !muted {
        // "Unmute" also ends "mute everything except …": the apps it silenced play again.
        unsilence().await;
    }
    Ok(out)
}

/// The master volume (0.0-1.0) and mute state, through Core Audio or the PowerShell endpoint.
pub async fn master_state() -> Result<(f32, bool), String> {
    if let Some(bench) = bench() {
        return Ok(bench.master);
    }
    let error = match com(|| retrying(imp::master_state)).await {
        Ok(state) => return Ok(state),
        Err(e) => e,
    };
    #[cfg(windows)]
    let state = {
        warn!("[MIXER] Core Audio failed ({error}); reading the master volume through PowerShell");
        fallback::set(None, None, None).await
    };
    #[cfg(not(windows))]
    let state = Err(error);
    state
}

/// A change to an app's own volume (every session of it), remembered for the undo and "it".
/// None of its sessions: the app plays nothing, which is said as it is.
async fn app_change(app: &str, change: Change) -> Result<Vec<Applied>, String> {
    let hit = apps_apply(targets(app), false, change).await?;
    if hit.is_empty() {
        return Err(format!("{} is not playing any audio right now, so it has no mixer channel to set.", spoken(app)));
    }
    for h in &hit {
        remember(Target::App(h.name.to_lowercase()), h.before);
    }
    about(Target::App(clean(app)));
    note_change(&hit);
    note_step(true, change);
    let (level, muted) = hit[0].after;
    crate::dynamic_popups::volume(&spoken(app), (level * 100.0).round() as u8, muted);
    Ok(hit)
}

/// The music's session and its own level (0-1), while one is there and can be heard.
pub(crate) async fn musics_level() -> Option<(String, f32)> {
    let wanted = targets("music");
    list_audio_apps().await.ok()?.into_iter().find(|s| session_matches(s, &wanted) && !s.muted).map(|s| (s.name, s.level))
}

/// A level nothing is said or shown of, and "undo that" knows nothing of (`voice_duck`).
pub(crate) async fn set_silently(app: &str, level: f32) -> bool {
    apps_apply(vec![app.to_string()], false, Change { level: Some(level), ..Change::default() }).await.is_ok_and(|hit| !hit.is_empty())
}

/// "Discord, Firefox": the sessions a change reached, as the mixer names them.
fn names(hit: &[Applied]) -> String {
    hit.iter().map(|h| display_name(&h.name)).collect::<Vec<_>>().join(", ")
}

pub async fn set_app_volume(app: &str, level: f32) -> Result<String, String> {
    let level = level.clamp(0.0, 1.0);
    let hit = app_change(app, Change { level: Some(level), ..Change::default() }).await?;
    Ok(format!("{} set to {}.", names(&hit), pct(level)))
}

/// The app volumes Sir keeps ("keep Discord at 30 percent"), in the kit's store: by the app as
/// he named it, in percent.
const KEPT_VOLUMES: &str = "app_volume";

/// The app volumes Sir keeps: (the app as he named it, 0-1), oldest first.
fn kept_volumes() -> Vec<(String, f32)> {
    crate::kit::list(KEPT_VOLUMES).into_iter().filter_map(|(app, percent, _)| Some((app, percent.as_f64()? as f32 / 100.0))).collect()
}

/// "Keep Discord at 30 percent", "Discord immer auf 30 Prozent": set now if it plays, and again
/// whenever it starts to play (`start_keeper`). Never his own voice or an audio router's mix.
async fn keep_app_volume(app: &str, level: f32) -> Result<String, String> {
    let level = level.clamp(0.0, 1.0);
    let apps = parts(app);
    if let Some(router) = apps.iter().find(|a| keeps_playing(a) || targets(a).iter().any(|t| keeps_playing(t))) {
        return Err(format!("{} carries my voice or the mix of other apps, Sir: I leave its volume alone.", display_name(router)));
    }
    if apps.is_empty() {
        return Err("keep_app needs app.".into());
    }
    for a in &apps {
        crate::kit::put(KEPT_VOLUMES, a, &json!((level * 100.0).round()))?;
    }
    let now = if app_change(app, Change { level: Some(level), ..Change::default() }).await.is_ok() { "set now, and " } else { "" };
    Ok(format!("{} stays at {}: {now}again whenever it starts to play.", spoken(app), pct(level)))
}

/// "Forget Discord's volume": no longer kept; it stays where it is.
fn forget_app_volume(app: &str) -> Result<String, String> {
    let gone: Vec<String> = parts(app).into_iter().filter(|a| crate::kit::remove(KEPT_VOLUMES, a)).collect();
    if gone.is_empty() {
        return Err(format!("I keep no volume for {}, Sir.", spoken(app)));
    }
    Ok(format!("I no longer keep the volume of {}.", spoken(&gone.join(" and "))))
}

/// "Which volumes do you keep?"
fn kept_apps() -> String {
    let kept: Vec<String> = kept_volumes().iter().map(|(app, level)| format!("{} at {}", display_name(app), pct(*level))).collect();
    if kept.is_empty() {
        return "I keep no app's volume, Sir.".to_string();
    }
    format!("I keep {}.", kept.join(", "))
}

/// Sets each kept volume as its app's session appears (as JAI starts, for those already
/// playing), and lets the core's mute mark follow a mute or unmute made by hand. Not in a test
/// or a scripted session.
pub fn start_keeper(stop: tokio_util::sync::CancellationToken) {
    if cfg!(test) || crate::platform::in_test_session() {
        return;
    }
    tokio::spawn(async move {
        let mut seen: Vec<(String, u32)> = Vec::new();
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(3));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = stop.cancelled() => return,
                _ = tick.tick() => {}
            }
            if let Ok((_, muted)) = com(imp::master_state).await {
                ALL_MUTED.store(muted, std::sync::atomic::Ordering::Relaxed);
            }
            let kept = kept_volumes();
            if kept.is_empty() {
                seen.clear();
            }
            if kept.is_empty() && owed().is_empty() {
                continue;
            }
            // (A failed look is no app gone: it would set them all again.)
            let Ok(sessions) = list_audio_apps().await else { continue };
            let plays = |one: &Value| sessions.iter().any(|s| one["name"].as_str().is_some_and(|name| s.name.eq_ignore_ascii_case(name)));
            let again: Vec<Value> = {
                let mut owed = owed();
                let (again, waits) = owed.drain(..).partition(plays);
                *owed = waits;
                again
            };
            if !again.is_empty() {
                let _ = put_levels(again).await;
            }
            for (fresh, level) in newly_playing(&kept, &sessions, &seen) {
                let names = fresh.join(", ");
                if apps_apply(fresh, false, Change { level: Some(level), ..Change::default() }).await.is_ok() {
                    tracing::info!("[MIXER] {names} started to play: set to the {} Sir keeps.", pct(level));
                }
            }
            seen = sessions.into_iter().map(|s| (s.name, s.pid)).collect();
        }
    });
}

/// The sessions of the apps Sir keeps a volume for that were not there at the last look (a
/// restarted app has a new process): their names, and the level each goes to.
fn newly_playing(kept: &[(String, f32)], sessions: &[AppSession], seen: &[(String, u32)]) -> Vec<(Vec<String>, f32)> {
    kept.iter()
        .filter_map(|(app, level)| {
            let wanted = targets(app);
            let fresh: Vec<String> = sessions.iter().filter(|s| session_matches(s, &wanted) && !keeps_playing(&s.name) && !seen.contains(&(s.name.clone(), s.pid))).map(|s| s.name.to_lowercase()).collect();
            (!fresh.is_empty()).then_some((fresh, *level))
        })
        .collect()
}

/// `delta` in volume points (-100..100), from where the app's volume is.
pub async fn change_app_volume(app: &str, delta: f32) -> Result<String, String> {
    let hit = app_change(app, Change { step: Some(delta / 100.0), ..Change::default() }).await?;
    let (before, after) = (hit[0].before.0, hit[0].after.0);
    Ok(if (after - before).abs() < 0.005 {
        format!("{} is already at {}.", names(&hit), pct(after))
    } else {
        format!("{} {} to {}.", names(&hit), if after > before { "raised" } else { "lowered" }, pct(after))
    })
}

pub async fn set_app_mute(app: &str, muted: bool) -> Result<String, String> {
    let key = clean(app);
    timed_mutes().retain(|(timed, ..)| *timed != key);
    // ("The game" is an alias here, so it is known by the error, not by the name.)
    let hit = app_change(app, Change { mute: Some(muted), ..Change::default() }).await.map_err(|e| if e.starts_with("No game") { e } else { format!("{} has no audio session right now.", spoken(app)) })?;
    Ok(format!("{} {}.", names(&hit), if muted { "muted" } else { "unmuted" }))
}

/// "Mute everything except Discord": every other app's own volume is muted. The master
/// volume, JAI's voice and an audio router's session stay as they are.
pub async fn mute_others(keep: &str) -> Result<String, String> {
    let hit = apps_apply(targets(keep), true, Change { mute: Some(true), ..Change::default() }).await?;
    let newly: Vec<&Applied> = hit.iter().filter(|h| !h.before.1).collect();
    note_change(&hit);
    {
        let mut m = memory();
        for h in &newly {
            if !m.silenced.iter().any(|s| s.eq_ignore_ascii_case(&h.name)) {
                m.silenced.push(h.name.clone());
            }
        }
    }
    Ok(if newly.is_empty() {
        format!("Nothing but {} is playing.", spoken(keep))
    } else {
        format!("Everything but {} is muted: {}.", spoken(keep), newly.iter().map(|h| display_name(&h.name)).collect::<Vec<_>>().join(", "))
    })
}

/// "Make everything a bit quieter except the music": every other app's own volume, by so much.
pub async fn change_others(keep: &str, delta: f32) -> Result<String, String> {
    let hit = apps_apply(targets(keep), true, Change { step: Some(delta / 100.0), ..Change::default() }).await?;
    if hit.is_empty() {
        return Ok(format!("Nothing but {} is playing.", spoken(keep)));
    }
    note_change(&hit);
    Ok(format!("Everything but {} is {}: {}.", spoken(keep), if delta < 0.0 { "quieter" } else { "louder" }, names(&hit)))
}

/// "Make everything loud again": every level the mixer changed goes back to what it was
/// before its first change. With nothing to put back, at least nothing stays muted.
pub async fn restore() -> Result<String, String> {
    // Everything goes back: there is no single step left to undo after it.
    last_change().clear();
    FADE_RUN.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    let silenced = !memory().silenced.is_empty();
    unsilence().await;
    let before = std::mem::take(&mut memory().before);
    if before.is_empty() && silenced {
        return Ok("Everything plays again.".to_string());
    }
    if before.is_empty() {
        let master = master_back(Change { mute: Some(false), ..Change::default() }).await?;
        return Ok(format!("Nothing had been turned down by me. The master volume is at {}.", pct(master.after.0)));
    }
    let mut back: Vec<String> = Vec::new();
    for (target, level, muted) in before {
        let change = Change { level: Some(level), step: None, mute: Some(muted) };
        match target {
            Target::Master => {
                master_back(change).await?;
                back.push(format!("master volume {}", pct(level)));
            }
            Target::App(session) => {
                // An app that has stopped playing since has no level left to put back.
                if apps_apply(vec![session.clone()], false, change).await.is_ok_and(|hit| !hit.is_empty()) {
                    back.push(format!("{} {}", display_name(&session), pct(level)));
                }
            }
        }
    }
    memory().last = None;
    Ok(if back.is_empty() { "Nothing of it is playing any more.".to_string() } else { format!("Back as it was: {}.", back.join(", ")) })
}

/// "Make Discord loud again": that app's sessions go back to what they were before his first
/// change to them, and the rest stays as it stands. With nothing of his to put back, at least
/// it is not muted.
async fn restore_app(app: &str) -> Result<String, String> {
    let wanted = targets(app);
    let taken: Vec<(String, f32, bool)> = {
        let mut m = memory();
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut m.before).into_iter().partition(|(target, _, _)| matches!(target, Target::App(session) if matches_target(session, &wanted)));
        m.before = rest;
        m.silenced.retain(|session| !matches_target(session, &wanted));
        mine.into_iter().filter_map(|(target, level, muted)| if let Target::App(session) = target { Some((session, level, muted)) } else { None }).collect()
    };
    if taken.is_empty() {
        let hit = app_change(app, Change { mute: Some(false), ..Change::default() }).await?;
        return Ok(format!("{} is at {}. I had not turned it down.", names(&hit), pct(hit[0].after.0)));
    }
    let mut moved: Vec<Applied> = Vec::new();
    let mut back: Vec<String> = Vec::new();
    for (session, level, muted) in taken {
        let change = Change { level: Some(level), step: None, mute: Some(muted) };
        if let Ok(hit) = apps_apply(vec![session.clone()], false, change).await {
            if !hit.is_empty() {
                back.push(format!("{} {}", display_name(&session), pct(level)));
                moved.extend(hit);
            }
        }
    }
    note_change(&moved);
    Ok(if back.is_empty() { format!("{} is not playing any more.", spoken(app)) } else { format!("Back as it was: {}.", back.join(", ")) })
}

/// "Undo that" after a volume request: every volume the last change moved goes back to what
/// it was just before it, mute state included. One step: what was changed before that stays
/// changed ("make everything loud again" takes all of it back).
pub async fn undo_last() -> Result<String, String> {
    let last = std::mem::take(&mut *last_change());
    if last.is_empty() {
        return Err("There is no volume change of mine left to take back.".to_string());
    }
    put_back(last).await
}

/// The volumes the last change moved, as they were before it: what an order "for half an
/// hour" puts back when the time is over (`later`), whatever the mixer changed meanwhile.
/// (Of each only what it changed, and how it made it: of "20 percent" and "mute" at a time each end takes back its own.)
pub fn last_levels() -> Value {
    let level = |moved: &Applied| ((moved.before.0 - moved.after.0).abs() > 0.005).then_some(moved.before.0);
    let muted = |moved: &Applied| (moved.before.1 != moved.after.1).then_some(moved.before.1);
    Value::Array(last_change().iter().map(|moved| json!({"name": moved.name, "level": level(moved), "muted": muted(moved), "made": moved.after})).collect())
}

/// What is to go back to its level and plays nothing by now: the sound server keeps the level for its next sound, so it is
/// put back then (`start_keeper`).
static OWED: std::sync::Mutex<Vec<Value>> = std::sync::Mutex::new(Vec::new());

fn owed() -> std::sync::MutexGuard<'static, Vec<Value>> {
    OWED.lock().unwrap_or_else(|e| e.into_inner())
}

/// `levels` (`last_levels`) as they were, as far as they still are as that order made them: what Sir changed since stays.
async fn put_levels(levels: Vec<Value>) -> Result<String, String> {
    let sessions = list_audio_apps().await?;
    let (mut back, mut waits) = (Vec::new(), Vec::new());
    for one in levels {
        let name = one["name"].as_str().unwrap_or_default();
        let now = if name == "Master" { Some(master_state().await?) } else { sessions.iter().find(|s| s.name.eq_ignore_ascii_case(name)).map(|s| (s.level, s.muted)) };
        let Some(now) = now else {
            waits.push(one);
            continue;
        };
        let level = one["level"].as_f64().filter(|_| one["made"][0].as_f64().is_none_or(|made| (made as f32 - now.0).abs() < 0.015));
        let muted = one["muted"].as_bool().filter(|_| one["made"][1].as_bool().is_none_or(|made| made == now.1));
        if level.is_some() || muted.is_some() {
            let was = (level.map_or(now.0, |level| level as f32), muted.unwrap_or(now.1));
            back.push(Applied { name: name.to_string(), before: was, after: was });
        }
    }
    let waiting = !waits.is_empty();
    owed().extend(waits);
    if back.is_empty() {
        return Err(if waiting { "it plays nothing: put back with its next sound" } else { "it was changed since, and stays as it is" }.to_string());
    }
    put_back(back).await
}

/// Every volume of `levels` back at its level and mute state before the change.
async fn put_back(levels: Vec<Applied>) -> Result<String, String> {
    FADE_RUN.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    let mut back: Vec<String> = Vec::new();
    for moved in levels {
        let (level, muted) = moved.before;
        let put = Change { level: Some(level), step: None, mute: Some(muted) };
        let said = |name: &str| format!("{name} {}{}", pct(level), if muted { " (muted)" } else { "" });
        if moved.name == "Master" {
            master_back(put).await?;
            back.push(said("master volume"));
        } else if apps_apply(vec![moved.name.to_lowercase()], false, put).await.is_ok_and(|hit| !hit.is_empty()) {
            // (An app that has stopped playing since has no level left to put back.)
            back.push(said(&display_name(&moved.name)));
            // A session "mute everything except …" had silenced plays again: it is no longer
            // one the next unmute has to look after.
            if !muted {
                memory().silenced.retain(|s| !s.eq_ignore_ascii_case(&moved.name));
            }
        }
    }
    Ok(if back.is_empty() { "Nothing of it is playing any more.".to_string() } else { format!("Back as it was: {}.", back.join(", ")) })
}

/// The mixer's sessions of an app Sir named.
async fn sessions_of(app: &str) -> Result<Vec<AppSession>, String> {
    let sessions = list_audio_apps().await?;
    let mut wanted = targets(app);
    if wanted.iter().any(|w| w == GAME) {
        wanted = game_sessions(&sessions);
    }
    Ok(sessions.into_iter().filter(|s| session_matches(s, &wanted)).collect())
}

/// Whether a program is muted in the mixer.
pub async fn app_muted(app: &str) -> Result<bool, String> {
    let all = sessions_of(app).await?;
    if all.is_empty() {
        return Err(format!("{} is not playing any audio right now, Sir.", spoken(app)));
    }
    Ok(all.iter().all(|s| s.muted))
}

/// "Make Firefox as loud as Discord", "make it quieter than Discord": `app` goes to the level the
/// other app has (`offset`: volume points from it).
async fn match_app(app: &str, other: &str, offset: f32) -> Result<String, String> {
    let level = sessions_of(other).await?.first().map(|s| s.level).ok_or_else(|| format!("{} is not playing any audio right now, so it has no mixer channel to go by.", spoken(other)))?;
    set_app_volume(app, level + offset / 100.0).await
}

/// "Set all apps to 100 %": every app's own level, the master volume left where it is. JAI's
/// voice and an audio router's session stay as they are.
async fn set_all_apps(level: f32) -> Result<String, String> {
    let level = level.clamp(0.0, 1.0);
    let hit = apps_apply(Vec::new(), true, Change { level: Some(level), ..Change::default() }).await?;
    if hit.is_empty() {
        return Err("No app has a mixer channel right now.".to_string());
    }
    for h in &hit {
        remember(Target::App(h.name.to_lowercase()), h.before);
    }
    note_change(&hit);
    forget_step();
    Ok(format!("Every app set to {}.", pct(level)))
}

/// "How loud is Discord?", "is my browser muted?": one row per app, read off the mixer.
async fn read_app(app: &str) -> Result<String, String> {
    let mut rows: Vec<String> = Vec::new();
    for session in &sessions_of(app).await? {
        let row = format!("{} is at {}{}", display_name(&session.name), pct(session.level), if session.muted { ", muted" } else { "" });
        if !rows.contains(&row) {
            rows.push(row);
        }
    }
    if rows.is_empty() {
        // ("Is a game running?": none to be found is an answer, not a failure.)
        if targets(app).iter().any(|wanted| wanted == GAME) {
            return Ok("I can't see a game on the mixer, Sir.".to_string());
        }
        return Err(format!("{} is not playing any audio right now, so it has no mixer channel to read.", spoken(app)));
    }
    Ok(format!("{}.", rows.join("; ")))
}

/// Below this a volume counts as off when Sir says he hears nothing.
const NEARLY_OFF: f32 = 0.05;

/// "I can't hear anything", "there's no sound", "I can't hear Discord": whatever stands in the
/// way on the mixer is put right, as one change ("undo that" takes it back), and said. With
/// nothing in the way, what the devices show is said as it is (no app making a sound, sound that
/// never reaches the default output, sound that leaves it), never a guess.
async fn find_the_sound(app: Option<&str>) -> Result<String, String> {
    let (level, muted) = master_state().await?;
    let sessions = list_audio_apps().await?;
    let named: Option<Vec<String>> = app.map(|app| {
        let wanted = targets(app);
        if wanted.iter().any(|w| w == GAME) {
            game_sessions(&sessions)
        } else {
            wanted
        }
    });
    let mut moved: Vec<Applied> = Vec::new();
    let mut found: Vec<String> = Vec::new();
    if muted || level < NEARLY_OFF {
        let done = master_apply(Change { level: (level < NEARLY_OFF).then_some(0.3), step: None, mute: Some(false) }).await?;
        remember(Target::Master, done.before);
        about(Target::Master);
        found.push(format!("The master volume was {}; it is at {} now.", if muted { "muted" } else { "nearly off" }, pct(done.after.0)));
        crate::dynamic_popups::volume("Master", (done.after.0 * 100.0).round() as u8, false);
        moved.push(done);
    }
    let mine: Vec<&AppSession> = sessions.iter().filter(|s| named.as_ref().is_none_or(|wanted| session_matches(s, wanted))).collect();
    let mut seen: Vec<String> = Vec::new();
    for session in &mine {
        // Nearly off counts for the app he named; a quiet app among many may be meant to be.
        let quiet = named.is_some() && session.level < NEARLY_OFF;
        let name = session.name.to_lowercase();
        if !(session.muted || quiet) || seen.contains(&name) {
            continue;
        }
        seen.push(name.clone());
        let hit = apps_apply(vec![name.clone()], false, Change { level: quiet.then_some(0.5), step: None, mute: Some(false) }).await?;
        for h in &hit {
            remember(Target::App(h.name.to_lowercase()), h.before);
        }
        memory().silenced.retain(|s| !s.eq_ignore_ascii_case(&name));
        if let Some(h) = hit.first() {
            found.push(format!("{} was {}; it plays at {} now.", display_name(&h.name), if session.muted { "muted" } else { "nearly off" }, pct(h.after.0)));
        }
        moved.extend(hit);
    }
    note_change(&moved);
    if !found.is_empty() {
        return Ok(format!("Found it, Sir. {}", found.join(" ")));
    }
    if let (Some(app), true) = (app, mine.is_empty()) {
        return Ok(format!("{} is not playing any audio right now, Sir, so the mixer has nothing to turn up.", spoken(app)));
    }
    // Nothing of the mixer's. What the devices show, as it is (read-only).
    let outputs = if cfg!(test) { Vec::new() } else { output_devices().await.unwrap_or_default() };
    let mut playing: Vec<String> = if cfg!(test) { Vec::new() } else { audible_apps().await.into_iter().map(|(name, _)| name).filter(|name| !keeps_playing(name)).map(|name| display_name(&name)).collect() };
    playing.sort();
    playing.dedup();
    let levels = match mine.first().filter(|_| app.is_some()) {
        Some(session) => format!("{} is at {} and the master volume at {}", display_name(&session.name), pct(session.level), pct(level)),
        None => format!("the master volume is at {}", pct(level)),
    };
    let default = outputs.iter().find(|d| d.default);
    let who = names_are(&playing);
    // The app he named has a channel, all open, and sends nothing through it.
    let idle = mine.first().filter(|_| app.is_some()).map(|session| display_name(&session.name)).filter(|name| !playing.contains(name));
    Ok(match default {
        _ if idle.is_some() => format!("Nothing is muted, Sir, and {levels}. {} is not sending any sound right now.", idle.unwrap_or_default()),
        _ if playing.is_empty() => format!("Nothing is muted, Sir, and {levels}. No app is making a sound right now."),
        Some(device) if device.peak > 0.001 => format!("Nothing is muted, Sir, and {levels}. {who} playing, and the sound is leaving through {}. That leaves the device itself: its own volume, its power, its connection.", device.name),
        Some(device) => format!("Nothing is muted, Sir, and {levels}. {who} playing, but nothing is reaching {}. That points at the routing: Wave Link's mix or the app's output device.", device.name),
        None => format!("Nothing is muted, Sir, and {levels}, but Windows has no default output device right now."),
    })
}

/// "Discord is", "Discord and Sonora are", "Discord, Sonora and Firefox are".
fn names_are(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => format!("{one} is"),
        [first @ .., last] => format!("{} and {last} are", first.join(", ")),
    }
}

/// "Is anything muted?": what is, or that nothing is. (An audio router and his own voice are no
/// apps of Sir's.)
async fn read_muted() -> Result<String, String> {
    let (_, master) = master_state().await?;
    let mut apps: Vec<String> = list_audio_apps().await?.iter().filter(|a| a.muted && !keeps_playing(&a.name)).map(|a| display_name(&a.name)).collect();
    apps.sort();
    apps.dedup();
    Ok(match (master, apps.is_empty()) {
        (false, true) => "Nothing is muted, Sir.".to_string(),
        (true, true) => "The master volume is muted, Sir.".to_string(),
        (false, false) => format!("{} muted, Sir.", names_are(&apps)),
        (true, false) => format!("The master volume is muted, Sir, and {} muted too.", names_are(&apps)),
    })
}

/// "Save this mix as gaming": the master volume and every app of Sir's as they stand now.
/// (An audio router and JAI's own voice are no part of a mix.)
async fn save_mix(name: &str) -> Result<String, String> {
    let name = crate::audio_mixes::clean_name(name).ok_or("A mix needs a short name.")?;
    let master = master_state().await?;
    let mut apps: Vec<crate::audio_mixes::Channel> = Vec::new();
    for session in list_audio_apps().await?.into_iter().filter(|s| !keeps_playing(&s.name)) {
        // (Discord and browsers run several sessions: one channel each.)
        if !apps.iter().any(|c| c.app.eq_ignore_ascii_case(&session.name)) {
            apps.push(crate::audio_mixes::Channel { app: session.name, level: session.level, muted: session.muted });
        }
    }
    let rows: Vec<String> = apps.iter().map(|c| format!("{} {}{}", display_name(&c.app), pct(c.level), if c.muted { " (muted)" } else { "" })).collect();
    let said = format!("The {name} mix is saved: master {}{}{}.", pct(master.0), if master.1 { " (muted)" } else { "" }, if rows.is_empty() { String::new() } else { format!(", {}", rows.join(", ")) });
    crate::audio_mixes::store(crate::audio_mixes::Mix { name, master, apps });
    Ok(said)
}

/// "Load my gaming mix": every level of it in place, as one change ("undo that" takes all of
/// it back). An app of the mix that has no session now is said, its level waits in the mix.
async fn load_mix(name: &str) -> Result<String, String> {
    let Some(mix) = crate::audio_mixes::find(name) else {
        let known = crate::audio_mixes::names();
        let wanted = crate::audio_mixes::clean_name(name).unwrap_or_else(|| name.to_string());
        return Err(if known.is_empty() { format!("There is no mix called {wanted}: none is saved yet.") } else { format!("There is no mix called {wanted}. Saved: {}.", known.join(", ")) });
    };
    let mut moved = vec![master_apply(Change { level: Some(mix.master.0), step: None, mute: Some(mix.master.1) }).await?];
    remember(Target::Master, moved[0].before);
    let mut waiting: Vec<String> = Vec::new();
    for channel in &mix.apps {
        let put = Change { level: Some(channel.level), step: None, mute: Some(channel.muted) };
        match apps_apply(vec![channel.app.to_lowercase()], false, put).await {
            Ok(hit) if !hit.is_empty() => {
                for h in &hit {
                    remember(Target::App(h.name.to_lowercase()), h.before);
                }
                moved.extend(hit);
            }
            _ => waiting.push(display_name(&channel.app)),
        }
    }
    note_change(&moved);
    crate::dynamic_popups::volume("Master", (mix.master.0 * 100.0).round() as u8, mix.master.1);
    Ok(if waiting.is_empty() { format!("The {} mix is on.", mix.name) } else { format!("The {} mix is on. Not playing right now, so left out: {}.", mix.name, waiting.join(", ")) })
}

/// "Which mixes do I have?"
fn list_mixes() -> String {
    let known = crate::audio_mixes::names();
    if known.is_empty() {
        "No mix is saved yet.".to_string()
    } else {
        format!("Saved mixes: {}.", known.join(", "))
    }
}

/// A level stated with a sign ("+30", "-50", -50) is a step from where the volume is, in
/// volume points, never a level: "-50" was once read as the level 0 and silenced the PC.
pub fn signed_step(v: &Value) -> Option<f32> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| *x < 0.0).map(|x| x as f32),
        Value::String(s) => {
            let t = s.trim().trim_end_matches('%').trim().trim_end_matches("percent").trim();
            (t.starts_with('+') || t.starts_with('-')).then(|| t.parse::<f32>().ok()).flatten()
        }
        _ => None,
    }
}

/// The music player's own volume, as `control_music` states it: a level, or a signed step.
/// The player's mixer channel when it has one, else the master volume.
pub async fn player_volume(level: &Value) -> Result<String, String> {
    let playing = list_audio_apps().await.unwrap_or_default().iter().any(|a| session_matches(a, &targets("music")));
    match (signed_step(level), level_of(level), playing) {
        (Some(step), _, true) => change_app_volume("music", step).await,
        (Some(step), _, false) => change_master_volume(step).await,
        (None, Some(l), true) => set_app_volume("music", l).await,
        (None, Some(l), false) => set_master_volume(l).await,
        (None, None, _) => Err("set_volume needs 'level': 0-100, or a step such as \"+10\" or \"-10\".".into()),
    }
}

/// A slider's changes, the latest only: a drag makes a hundred a second, and each is a call to
/// the device's driver. One call runs at a time; what arrives meanwhile replaces what waits.
pub async fn slide(target: &str, percent: u8) {
    static WAITING: std::sync::Mutex<Vec<(String, u8)>> = std::sync::Mutex::new(Vec::new());
    static RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    {
        let mut waiting = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        waiting.retain(|(t, _)| t != target);
        waiting.push((target.to_string(), percent));
    }
    if RUNNING.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    loop {
        loop {
            let next = WAITING.lock().unwrap_or_else(|e| e.into_inner()).pop();
            let Some((target, percent)) = next else { break };
            let level = percent as f32 / 100.0;
            let done = match target_of(Some(&target)) {
                Target::Master => set_master_volume(level).await,
                Target::App(app) => set_app_volume(&app, level).await,
            };
            if let Err(e) = done {
                warn!("[MIXER] The slider could not set {target}: {e}");
            }
        }
        RUNNING.store(false, std::sync::atomic::Ordering::Release);
        // A change that arrived just as the last one finished is not left waiting.
        if WAITING.lock().unwrap_or_else(|e| e.into_inner()).is_empty() || RUNNING.swap(true, std::sync::atomic::Ordering::AcqRel) {
            break;
        }
    }
}

pub async fn list_audio_apps() -> Result<Vec<AppSession>, String> {
    if let Some(bench) = bench() {
        return Ok(bench.apps);
    }
    com(imp::list).await
}

/// The Mixer block's faders: the master first, then one per app in the order of their names (an
/// app with several sessions is one fader, at its loudest, muted when all of them are). The
/// audio routers and JAI's own session are not there to be pulled down by accident.
pub async fn channels() -> Result<Vec<Channel>, String> {
    let percent = |level: f32| (level.clamp(0.0, 1.0) * 100.0).round() as u8;
    let (level, muted) = master_state().await?;
    let mut apps: Vec<Channel> = Vec::new();
    for session in list_audio_apps().await?.into_iter().filter(|s| !keeps_playing(&s.name)) {
        let target = session.name.to_lowercase();
        match apps.iter_mut().find(|c| c.target == target) {
            Some(channel) => {
                channel.percent = channel.percent.max(percent(session.level));
                channel.muted &= session.muted;
            }
            None => apps.push(Channel { label: crate::apps::display_name(&session.name), target, percent: percent(session.level), muted: session.muted }),
        }
    }
    apps.sort_by_key(|c| c.label.to_lowercase());
    apps.insert(0, Channel { target: MASTER.to_string(), label: "Master".to_string(), percent: percent(level), muted });
    Ok(apps)
}

/// Every output device with what plays on it (read-only).
pub async fn output_devices() -> Result<Vec<OutputDevice>, String> {
    com(imp::outputs).await
}

/// A dedicated music output. If Sir touched the fader in the meantime, leave it alone.
pub(crate) async fn music_level(id: String, from: f32, to: f32) -> Result<(), String> {
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Err("The mixer is left alone in a test.".into());
    }
    com(move || {
        let at = |level: f32| imp::outputs().is_ok_and(|devices| devices.iter().any(|d| d.id == id && !d.muted && (d.level - level).abs() < 0.011));
        if !at(from) { return Err("The music fader has changed, Sir.".into()); }
        imp::set_output_levels(&[(id.clone(), to)])?;
        at(to).then_some(()).ok_or_else(|| "The music fader didn't move, Sir.".into())
    }).await
}

/// The output device an app plays to ("Discord" → "Voice chat (Elgato Virtual Audio)"), if it
/// has an audio session.
pub async fn app_output_device(app: &str) -> Option<String> {
    let app = app.to_string();
    com(move || imp::output_device_of(&app)).await.ok().flatten()
}

/// How long what an app hands over takes to sound (s), where it counts that as played
/// (`imp::streams`); None where it doesn't, or nobody can tell.
pub async fn app_delay(app: &str) -> Option<f32> {
    #[cfg(windows)]
    {
        let _ = app;
        None
    }
    #[cfg(not(windows))]
    {
        let app = app.to_string();
        com(move || Ok(imp::delay_of(&app))).await.ok().flatten()
    }
}

/// The microphone an app records from ("Discord" → "Chat Mix (Elgato Virtual Audio)") while it
/// records.
pub async fn app_input_device(app: &str) -> Option<String> {
    let app = app.to_string();
    com(move || imp::input_device_of(&app)).await.ok().flatten()
}

/// The programs recording from a microphone right now (None when unknown).
pub async fn recorders() -> Option<Vec<AppSession>> {
    com(imp::recorders).await.ok()
}

/// Of `recorders`, the one Sir named.
pub fn named_among<'a>(recorders: &'a [AppSession], app: &str) -> Option<&'a AppSession> {
    let wanted = targets(app);
    recorders.iter().find(|s| session_matches(s, &wanted))
}

/// How a program is called aloud.
pub fn called(session: &str) -> String {
    display_name(session)
}

/// Mutes or unmutes what `app` records, for it alone; what `forget_mute` knows it by.
pub async fn mute_recording(app: &str, muted: bool) -> Result<Option<String>, String> {
    let app = app.to_string();
    com(move || imp::mute_recording(&app, muted)).await
}

/// The mute goes with the recording it was made for, not over to the program's next one.
pub async fn forget_mute(known: String) -> Result<(), String> {
    com(move || imp::forget_mute(&known)).await
}

/// Windows' default microphone as the mixer reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct MicState {
    pub name: String,
    /// 0-1, the device's own level slider.
    pub level: f32,
    pub muted: bool,
    /// 0-1, what it hears right now (0 while nothing records from it).
    pub peak: f32,
}

pub async fn microphone_state() -> Option<MicState> {
    com(imp::microphone_state).await.ok().flatten()
}

/// J.A.I.OS: the sound server's default microphone is one Sir can be heard by (`imp::heard_by`).
/// What was changed, as `pactl`'s arguments.
#[cfg(not(windows))]
pub async fn make_heard() -> Result<Vec<String>, String> {
    com(imp::make_heard).await
}

/// Something about the sound changed (what `pactl` said is old), or nobody hears of such changes
/// any more (`listening` false: it is asked each time).
#[cfg(target_os = "linux")]
pub fn sound_changed(listening: bool) {
    let mut known = imp::known();
    known.listening = listening;
    known.changed();
}

/// The recordings a screen share makes of his own stream (`imp::record_him`; None: the server does not say).
#[cfg(target_os = "linux")]
pub fn record_him() -> Option<Vec<u64>> {
    imp::record_him().ok()
}

/// Whether Discord shares the programs' sound (None: the server does not say).
#[cfg(target_os = "linux")]
pub fn discord_shares() -> Option<bool> {
    imp::discord_shares().ok()
}

/// The sound server's name for an output known by its description (`imp::sink_node`).
#[cfg(target_os = "linux")]
pub fn sink_node(device: &str) -> Option<String> {
    imp::sink_node(device)
}

/// (process name, pid) of every app making sound right now (empty when unknown).
pub async fn audible_apps() -> Vec<(String, u32)> {
    com(imp::audible).await.unwrap_or_default()
}

/// `control_audio_mixer`.
pub async fn tool(args: &Value) -> Result<String, String> {
    let action = str_arg(args, &["action", "command"]).unwrap_or("list").to_lowercase().replace([' ', '-'], "_");
    let app = str_arg(args, &["app", "app_name", "application", "target"]);
    let raw_level = args.get("level").or_else(|| args.get("volume")).or_else(|| args.get("value"));
    let level = raw_level.and_then(level_of);
    // A step, in volume points: `delta`, or a level stated with a sign ("-50" is never a level).
    let step = args
        .get("delta")
        .or_else(|| args.get("step"))
        .and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().trim_end_matches('%').trim().parse().ok()))
        .map(|d| d as f32)
        .or_else(|| raw_level.and_then(signed_step));
    // Whom it is about: an app Sir named, "it" (what the last request was about), the master.
    let about = target_of(app);
    match action.as_str() {
        "set_master" | "set_volume" | "master" | "set_app" | "set_app_volume" | "app_volume" | "set" => match (&about, raw_level.and_then(signed_step)) {
            (Target::Master, Some(step)) => change_master_volume(step).await,
            (Target::App(app), Some(step)) => change_app_volume(app, step).await,
            (Target::Master, None) if action.contains("app") && app.is_none() => Err("set_app needs app.".into()),
            (Target::Master, None) => set_master_volume(level.ok_or("set_master needs level (0-100).")?).await,
            (Target::App(app), None) => set_app_volume(app, level.ok_or("set_app needs level (0-100).")?).await,
        },
        "change_master" | "volume_up" | "volume_down" | "change" | "change_app" | "change_app_volume" | "app_volume_up" | "app_volume_down" => {
            let delta = step.unwrap_or(10.0);
            let delta = if action.ends_with("down") { -delta.abs() } else { delta };
            if let Some(times) = args["times"].as_f64() {
                return match &about {
                    Target::Master => set_master_volume(master_state().await?.0 * times as f32).await,
                    Target::App(app) => {
                        let level = sessions_of(app).await?.first().map(|s| s.level).ok_or_else(|| format!("{app} is not playing any audio right now, Sir."))?;
                        set_app_volume(app, level * times as f32).await
                    }
                };
            }
            match &about {
                Target::Master => change_master_volume(delta).await,
                Target::App(app) => change_app_volume(app, delta).await,
            }
        }
        "mute_master" | "mute" | "mute_app" | "unmute_master" | "unmute" | "unmute_app" => {
            let muted = !action.starts_with("unmute");
            let said = match &about {
                Target::Master if action.ends_with("app") && app.is_none() => Err(format!("{action} needs app.")),
                Target::Master => set_master_mute(muted).await,
                Target::App(app) => set_app_mute(app, muted).await,
            }?;
            // "Mute Discord for 10 minutes": it ends by itself.
            Ok(match args.get("seconds").and_then(Value::as_u64).filter(|seconds| muted && *seconds > 0) {
                Some(seconds) => {
                    unmute_at(about.clone(), chrono::Utc::now().timestamp_millis() + seconds as i64 * 1000);
                    format!("{} for {}.", said.trim_end_matches('.'), span(seconds))
                }
                None => said,
            })
        }
        // "Fade the music out", "turn it down slowly".
        "fade" => fade(about, str_arg(args, &["way", "direction"]).unwrap_or("out"), step, level, args.get("seconds").and_then(Value::as_u64)).await,
        // "Make Firefox as loud as Discord".
        "match_app" => {
            let other = str_arg(args, &["to", "like", "as"]).ok_or("match_app needs to (the app to go by).")?;
            match_app(app.ok_or("match_app needs app.")?, other, args.get("offset").and_then(Value::as_f64).unwrap_or(0.0) as f32).await
        }
        "set_all_apps" => set_all_apps(level.ok_or("set_all_apps needs level (0-100).")?).await,
        // "Keep Discord at 30 percent": kept, set whenever it starts to play; and forgotten.
        "keep_app" | "keep_volume" => keep_app_volume(app.ok_or("keep_app needs app.")?, level.ok_or("keep_app needs level (0-100).")?).await,
        "forget_app" | "forget_volume" => forget_app_volume(app.ok_or("forget_app needs app.")?),
        "kept_apps" | "kept_volumes" => Ok(kept_apps()),
        // "Turn the music down while I talk."
        "duck" => crate::voice_duck::set(args),
        // "Which audio device am I using?": the one, not the list.
        "device" | "output_device" => {
            let now = output_devices().await?.into_iter().find(|d| d.default).map(|d| d.name);
            Ok(now.map_or("No output device is active, Sir.".to_string(), |device| format!("The sound is leaving through {device}, Sir.")))
        }
        "microphone" => Ok(match microphone_state().await {
            Some(mic) => format!("I hear you through {}, Sir.{}", mic.name, if mic.muted { " It is muted." } else { "" }),
            None => "I see no microphone, Sir.".to_string(),
        }),
        // Which device plays is Windows' and the audio router's to say, not his.
        "switch_device" => {
            let now = output_devices().await.ok().and_then(|devices| devices.into_iter().find(|d| d.default)).map(|d| d.name);
            Ok(match now {
                Some(device) => format!("I can't switch the output device myself, Sir. The sound is leaving through {device}."),
                None => "I can't switch the output device myself, Sir.".to_string(),
            })
        }
        "mute_others" | "mute_all_except" | "solo" => mute_others(app.ok_or("mute_others needs app (the one that keeps playing).")?).await,
        "change_others" => change_others(app.ok_or("change_others needs app (the one that stays as it is).")?, args["delta"].as_f64().unwrap_or(-15.0) as f32).await,
        "restore" | "undo" | "reset" => match &about {
            Target::App(app) => restore_app(app).await,
            Target::Master => restore().await,
        },
        // One step back ("undo that" right after a volume request).
        "undo_last" | "undo_last_change" | "put_back" => undo_last().await,
        // (The levels an order "for half an hour" moved: `last_levels`.)
        "put_levels" => put_levels(args["levels"].as_array().cloned().unwrap_or_default()).await,
        // What a volume is at ("how loud is Discord?").
        "get_master" | "master_level" => {
            let (level, muted) = master_state().await?;
            Ok(format!("The master volume is at {}{}.", pct(level), if muted { ", muted" } else { "" }))
        }
        "get_app" | "app_level" => read_app(app.ok_or("get_app needs app.")?).await,
        // "Is anything muted?": that alone, not the whole mixer.
        "muted" | "list_muted" => read_muted().await,
        // "Make it quiet": down to that level, never up to it; "make it loud" the other way round.
        "quiet" | "loud" => {
            let up = action == "loud";
            let wanted = level.unwrap_or(if up { 0.8 } else { 0.2 });
            let (now, _) = master_state().await?;
            let said = if (up && now >= wanted) || (!up && now <= wanted) { Ok(format!("The master volume is already at {}.", pct(now))) } else { set_master_volume(wanted).await };
            // These have a way, unlike a level: "more" after "make it quiet" is quieter still.
            if said.is_ok() {
                note_step(false, Change { step: Some(if up { 0.1 } else { -0.1 }), ..Change::default() });
            }
            said
        }
        // "I can't hear anything": found and put right where it is the mixer's to.
        "no_sound" | "cant_hear" | "find_sound" => find_the_sound(app).await,
        // Named mixes ("save this mix as gaming").
        "save_mix" => save_mix(str_arg(args, &["name", "mix"]).ok_or("save_mix needs name.")?).await,
        "load_mix" | "apply_mix" => load_mix(str_arg(args, &["name", "mix"]).ok_or("load_mix needs name.")?).await,
        "delete_mix" | "remove_mix" => {
            let name = str_arg(args, &["name", "mix"]).ok_or("delete_mix needs name.")?;
            if crate::audio_mixes::remove(name) {
                Ok(format!("The {} mix is gone.", crate::audio_mixes::clean_name(name).unwrap_or_default()))
            } else {
                Err(format!("There is no mix called {}.", crate::audio_mixes::clean_name(name).unwrap_or_else(|| name.to_string())))
            }
        }
        "list_mixes" | "mixes" => Ok(list_mixes()),
        "set_apps" => {
            let items = args.get("apps").and_then(Value::as_array).ok_or("set_apps needs apps: [{app, level}].")?;
            let mut done = Vec::new();
            let mut failed = Vec::new();
            for item in items {
                let (Some(name), Some(l)) = (str_arg(item, &["app", "name"]), item.get("level").and_then(level_of)) else { continue };
                match set_app_volume(name, l).await {
                    Ok(out) => done.push(out),
                    Err(e) => failed.push(e),
                }
            }
            if done.is_empty() {
                return Err(if failed.is_empty() { "No app volumes given.".into() } else { failed.join(" ") });
            }
            Ok([done.join(" "), failed.join(" ")].join(" ").trim().to_string())
        }
        "devices" | "outputs" | "output_devices" => {
            let rows: Vec<String> = output_devices()
                .await?
                .iter()
                .map(|d| format!("{}{} {}{}{}", d.name, if d.default { " (the default output)" } else { "" }, pct(d.level), if d.muted { " muted" } else { "" }, if d.apps.is_empty() { String::new() } else { format!(": {}", d.apps.join(", ")) }))
                .collect();
            Ok(if rows.is_empty() { "No output device is active.".to_string() } else { format!("Output devices: {}.", rows.join("; ")) })
        }
        "list" | "list_apps" | "status" => {
            let (master, muted) = master_state().await?;
            let apps = list_audio_apps().await?;
            // What is making sound this moment, and what merely has a channel in the mixer (a
            // paused player, Steam). JAI's own voice and an audio router's mix are no apps
            // of Sir's.
            // (Asked of the real mixer even while the levels are a copy: it only reads.)
            let audible: Vec<String> = if cfg!(test) { Vec::new() } else { audible_apps().await.into_iter().map(|(name, _)| name.to_lowercase()).collect() };
            let (playing, quiet): (Vec<&AppSession>, Vec<&AppSession>) = apps.iter().filter(|a| !keeps_playing(&a.name)).partition(|a| audible.contains(&a.name.to_lowercase()));
            let rows = |list: &[&AppSession]| list.iter().map(|a| format!("{} {}{}", display_name(&a.name), pct(a.level), if a.muted { " (muted)" } else { "" })).collect::<Vec<_>>().join(", ");
            let head = format!("Master {}{}.", pct(master), if muted { " (muted)" } else { "" });
            Ok(match (playing.is_empty(), quiet.is_empty()) {
                (true, true) => format!("{head} No app has a mixer channel right now."),
                (true, false) => format!("{head} Nothing is playing audio right now. In the mixer: {}.", rows(&quiet)),
                (false, true) => format!("{head} Apps playing audio: {}.", rows(&playing)),
                (false, false) => format!("{head} Apps playing audio: {}. Silent, but in the mixer: {}.", rows(&playing), rows(&quiet)),
            })
        }
        other => Err(format!("Unknown mixer action '{other}' (set_master, change_master, mute_master, unmute_master, set_app, set_apps, change_app, mute_app, unmute_app, mute_others, restore, undo_last, get_master, get_app, muted, quiet, loud, fade, match_app, set_all_apps, keep_app, forget_app, kept_apps, no_sound, save_mix, load_mix, delete_mix, list_mixes, list, devices, switch_device).")),
    }
}

/// A silent scripted session's mixer: a copy of the real one as it stands now. Every volume
/// request of the session is carried out on the copy; the real levels are read once and never
/// written (Sir may be listening to something while a script asks for "volume 10").
pub async fn work_on_a_copy() {
    let master = com(|| retrying(imp::master_state)).await.unwrap_or((0.8, false));
    let apps = com(imp::list).await.unwrap_or_default();
    set_bench(Some(Bench { master, apps }));
    forget();
}

/// The pretend mixer the volume scenarios start from: Sir's desk on an ordinary evening (the
/// browser, Discord and the music play; Wave Link's session carries their mix to the headset).
pub fn scenario_bench() -> Bench {
    let app = |name: &str, level: f32| AppSession { name: name.to_string(), pid: 1, level, muted: false, labels: Vec::new() };
    Bench { master: (0.8, false), apps: vec![app("firefox", 1.0), app("Discord", 1.0), app("sonora", 0.6), app("steam", 1.0), app("System sounds", 1.0), app("Elgato.WaveLink", 1.0), app("jai", 1.0)] }
}

/// One volume request carried out as JAI carries it out: the sentence through the fast
/// path's parser, its tool call through the mixer (or the media tool's volume half).
async fn say(sentence: &str) -> Result<String, String> {
    // (In the order he asks: the quick commands, "more" among them, come first.)
    if let Some(action) = crate::intents::silent_quick_command(sentence).filter(|a| a.tool == "control_audio_mixer") {
        return tool(&action.args).await;
    }
    match crate::intents::parse(sentence) {
        Some(crate::intents::Intent::Tool { name: "control_audio_mixer", args }) => tool(&args).await,
        Some(crate::intents::Intent::Tool { name: "media_and_volume_control", args }) => {
            let action = str_arg(&args, &["action"]).unwrap_or("");
            let level = args.get("level").and_then(Value::as_i64);
            match crate::media::MediaAction::parse(action, level) {
                Some(a) => crate::media::execute(a).await,
                None => Err(format!("the media tool does not know '{action}'")),
            }
        }
        other => Err(format!("not routed to the mixer: {other:?}")),
    }
}

/// The volume scenarios, on the pretend mixer (no real level is touched, nothing is heard):
/// each request as Sir says it, and what the mixer must look like afterwards. One entry per
/// scenario: its name and what went wrong, if anything.
pub async fn scenarios() -> Vec<(String, Result<(), String>)> {
    let earlier = set_bench(Some(scenario_bench()));
    forget();
    let mut out: Vec<(String, Result<(), String>)> = Vec::new();
    let level = |name: &str| bench().and_then(|b| b.apps.iter().find(|a| a.name.eq_ignore_ascii_case(name)).map(|a| ((a.level * 100.0).round() as i32, a.muted)));
    let master = || bench().map(|b| ((b.master.0 * 100.0).round() as i32, b.master.1));
    // (sentence, the app or "master" to look at, the level and mute state it must have, words
    // the answer must contain; an expected refusal starts with '!'.)
    let script: [(&str, &str, (i32, bool), &str); 32] = [
        ("Lower my browser's volume by 50%", "firefox", (50, false), "lowered to 50 %"),
        ("No, don't, don't mute it, make it 50% louder.", "firefox", (100, false), "raised to 100 %"),
        ("And you make discords, volume 50%.", "Discord", (50, false), "set to 50 %"),
        ("Make it 20 percent louder", "Discord", (70, false), "raised to 70 %"),
        ("Mute it", "Discord", (70, true), "muted"),
        ("Unmute it", "Discord", (70, false), "unmuted"),
        ("Makes system volume one hundred percent.", "master", (100, false), "100 %"),
        ("Volume 40", "master", (40, false), "40"),
        ("Louder", "master", (50, false), "50"),
        ("Mute", "master", (50, true), "muted"),
        ("a little quieter", "master", (45, true), "45 %"),
        ("Unmute", "master", (45, false), "unmuted"),
        ("Mute all audio", "master", (45, true), "muted"),
        ("Unmute everything", "master", (45, false), "unmuted"),
        ("Turn down the music a bit", "sonora", (55, false), "lowered to 55 %"),
        ("browser volume thirty percent", "firefox", (30, false), "set to 30 %"),
        ("Set Discord and Spotify to 40 percent", "Discord", (40, false), "set to 40 %"),
        ("Raise Discord by 90", "Discord", (100, false), "raised to 100 %"),
        ("Raise Discord by 10", "Discord", (100, false), "already at 100 %"),
        ("Mute my browser", "firefox", (30, true), "muted"),
        ("Unmute my browser", "firefox", (30, false), "unmuted"),
        ("Mute everything except Discord", "sonora", (55, true), "Everything but Discord is muted"),
        ("Mute everything except Discord", "Discord", (100, false), "Nothing but Discord"),
        ("Mute everything except Discord", "Elgato.WaveLink", (100, false), ""),
        ("Mute everything except Discord", "jai", (100, false), ""),
        ("Unmute", "sonora", (55, false), "unmuted"),
        ("Mute Spotify", "master", (45, false), "!no audio session"),
        ("Raise Chrome by 20", "firefox", (30, false), "!not playing any audio"),
        ("Lower the volume by 5%", "master", (40, false), "40 %"),
        ("Make everything loud again", "firefox", (100, false), "Back as it was"),
        ("Make everything loud again", "master", (80, false), "Nothing had been turned down"),
        ("Full volume", "master", (100, false), "100"),
    ];
    for (sentence, look_at, wanted, words) in script {
        let answer = say(sentence).await;
        let now = if look_at == "master" { master() } else { level(look_at) };
        let result = match (&answer, words.strip_prefix('!')) {
            (Err(why), Some(refusal)) if why.contains(refusal) && now == Some(wanted) => Ok(()),
            (Ok(said), None) if said.contains(words) && now == Some(wanted) => Ok(()),
            _ => Err(format!("{look_at} is at {now:?} (wanted {wanted:?}); he answered {answer:?} (wanted \"{words}\")")),
        };
        out.push((format!("\"{sentence}\" ({look_at})"), result));
    }
    // After the undo the whole mixer is as it was found, the master's later level aside.
    let mut left = bench().unwrap_or_default();
    left.master = scenario_bench().master;
    out.push(("the undo leaves every app as it was found".to_string(), if left == scenario_bench() { Ok(()) } else { Err(format!("left as {left:?}")) }));
    // A level with a sign is a step, whichever tool states it: "-50" never becomes the level 0.
    set_bench(Some(scenario_bench()));
    forget();
    let seen = |name: &str, answer: Result<String, String>, look_at: &str, wanted: (i32, bool)| {
        let now = if look_at == "master" { master() } else { level(look_at) };
        (name.to_string(), if answer.is_ok() && now == Some(wanted) { Ok(()) } else { Err(format!("{look_at} is at {now:?} (wanted {wanted:?}); answered {answer:?}")) })
    };
    let answer = player_volume(&json!("-50")).await;
    out.push(seen("the music tool's set_volume \"-50\" lowers the player by 50", answer, "sonora", (10, false)));
    let answer = player_volume(&json!("+30")).await;
    out.push(seen("the music tool's set_volume \"+30\" raises the player by 30", answer, "sonora", (40, false)));
    let answer = player_volume(&json!(20)).await;
    out.push(seen("the music tool's set_volume 20 sets the player, not the PC", answer, "sonora", (20, false)));
    out.push(seen("the music tool's volume leaves the master volume alone", Ok(String::new()), "master", (80, false)));
    let answer = tool(&json!({"action": "set_master", "level": "-50"})).await;
    out.push(seen("the mixer's set_master \"-50\" is a step down", answer, "master", (30, false)));
    let answer = tool(&json!({"action": "set_app", "app": "browser", "level": -20})).await;
    out.push(seen("the mixer's set_app -20 for the browser is a step down", answer, "firefox", (80, false)));
    // "It" means the last request only for a while; later it is the master volume again.
    memory().last = std::time::Instant::now().checked_sub(PRONOUN_WINDOW + std::time::Duration::from_secs(5)).map(|at| (Target::App("browser".into()), at));
    out.push(("\"it\" long after the last request is the master volume".to_string(), if target_of(Some("it")) == Target::Master { Ok(()) } else { Err("still the browser".to_string()) }));
    // A slider's drag: the last level it sent is the one that stands.
    for percent in [10u8, 35, 62, 48, 51] {
        slide("Master", percent).await;
    }
    out.push(("a slider's drag ends on its last level".to_string(), if master() == Some((51, false)) { Ok(()) } else { Err(format!("the master volume is at {:?}", master())) }));
    // With no player running the music tool's volume is the master's.
    set_bench(Some(Bench { master: (0.6, false), apps: Vec::new() }));
    let answer = player_volume(&json!("-50")).await;
    out.push(("without a player the music tool's \"-50\" lowers the master volume by 50".to_string(), if answer.is_ok() && master() == Some((10, false)) { Ok(()) } else { Err(format!("the master volume is at {:?}; answered {answer:?}", master())) }));
    // "Undo that": the last change and nothing before it, once; a request that moved nothing
    // leaves the last real change standing.
    set_bench(Some(scenario_bench()));
    forget();
    let undo = json!({"action": "undo_last"});
    let _ = say("Volume 40").await;
    let _ = say("Lower my browser's volume by 50%").await;
    let _ = say("Raise Discord by 10").await;
    let answer = tool(&undo).await;
    out.push(seen("\"undo that\" takes the browser's change back", answer, "firefox", (100, false)));
    out.push(seen("\"undo that\" leaves the change before it standing", Ok(String::new()), "master", (40, false)));
    let answer = tool(&undo).await;
    out.push(("a second \"undo that\" finds nothing, it never redoes".to_string(), if answer.is_err() && level("firefox") == Some((100, false)) { Ok(()) } else { Err(format!("firefox is at {:?}; answered {answer:?}", level("firefox"))) }));
    let _ = say("Mute everything except Discord").await;
    let answer = tool(&undo).await;
    out.push(seen("\"undo that\" after muting the others plays them again", answer, "sonora", (60, false)));
    let answer = say("Unmute").await;
    out.push(seen("they are no longer the next unmute's to look after", answer, "master", (40, false)));
    let _ = say("Mute").await;
    let answer = tool(&undo).await;
    out.push(seen("\"undo that\" after a mute unmutes the master", answer, "master", (40, false)));
    // Named mixes: saved as they stand, back in one go, taken back in one go; an app of the
    // mix that is gone is left out, the routers and JAI are no part of one.
    set_bench(Some(scenario_bench()));
    forget();
    let _ = say("Set Discord to 30 percent").await;
    let _ = say("Mute my browser").await;
    let _ = say("Volume 40").await;
    let answer = say("Save this mix as scenario test").await;
    let kept = crate::audio_mixes::find("scenario test");
    out.push(("the mix keeps Sir's apps as they stand and nothing else".to_string(), match &kept {
        Some(mix) if answer.is_ok() && mix.master == (0.4, false) && mix.apps.iter().any(|c| c.app == "Discord" && (c.level - 0.3).abs() < 0.01 && !c.muted) && mix.apps.iter().any(|c| c.app == "firefox" && c.muted) && !mix.apps.iter().any(|c| keeps_playing(&c.app)) => Ok(()),
        other => Err(format!("kept {other:?}; answered {answer:?}")),
    }));
    let _ = say("Full volume").await;
    let _ = say("Set Discord to 90 percent").await;
    let _ = say("Unmute my browser").await;
    let answer = say("Load my scenario test mix").await;
    out.push(seen("the mix brings Discord back", answer, "Discord", (30, false)));
    out.push(seen("the mix brings the mute back", Ok(String::new()), "firefox", (100, true)));
    out.push(seen("the mix brings the master volume back", Ok(String::new()), "master", (40, false)));
    let answer = tool(&undo).await;
    out.push(seen("\"undo that\" takes a whole mix back: the master", answer, "master", (100, false)));
    out.push(seen("\"undo that\" takes a whole mix back: Discord", Ok(String::new()), "Discord", (90, false)));
    out.push(seen("\"undo that\" takes a whole mix back: the browser", Ok(String::new()), "firefox", (100, false)));
    let answer = say("Scenario test mix").await;
    out.push(seen("the mix's name alone loads it", answer, "Discord", (30, false)));
    if let Some(mut bench) = bench() {
        bench.apps.retain(|a| a.name != "Discord");
        set_bench(Some(bench));
    }
    let answer = say("Load my scenario test mix").await;
    out.push(("an app that has gone is said to be left out".to_string(), if answer.as_ref().is_ok_and(|said| said.contains("left out") && said.contains("Discord")) { Ok(()) } else { Err(format!("answered {answer:?}")) }));
    let answer = say("Which mixes do I have").await;
    out.push(("the saved mixes are listed".to_string(), if answer.as_ref().is_ok_and(|said| said.contains("scenario test")) { Ok(()) } else { Err(format!("answered {answer:?}")) }));
    let answer = say("Delete the scenario test mix").await;
    let again = say("Load my scenario test mix").await;
    out.push(("a deleted mix is gone".to_string(), if answer.is_ok() && again.as_ref().is_err_and(|why| why.contains("no mix called scenario test")) { Ok(()) } else { Err(format!("answered {answer:?}, then {again:?}")) }));
    // "The game": what has a channel and is no everyday program, listed or not.
    let session = |name: &str| AppSession { name: name.to_string(), pid: 2, level: 1.0, muted: false, labels: Vec::new() };
    for game in ["javaw", "BatmanAK"] {
        let mut desk = scenario_bench();
        desk.apps.push(session(game));
        set_bench(Some(desk));
        forget();
        let answer = say("Turn the game down by 30 percent").await;
        out.push(seen(&format!("\"the game\" is {game}"), answer, game, (70, false)));
        out.push(seen(&format!("\"the game\" ({game}) leaves Discord alone"), Ok(String::new()), "Discord", (100, false)));
        let answer = say("Mute everything except the game").await;
        out.push(seen(&format!("\"everything except the game\" keeps {game}"), answer, game, (70, false)));
        out.push(seen(&format!("\"everything except the game\" ({game}) silences Discord"), Ok(String::new()), "Discord", (100, true)));
    }
    set_bench(Some(scenario_bench()));
    forget();
    let answer = say("Mute the game").await;
    out.push(("without a game, \"mute the game\" says so and changes nothing".to_string(), if answer.as_ref().is_err_and(|e| e.starts_with("No game")) && bench() == Some(scenario_bench()) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    let answer = say("Mute everything except the game").await;
    out.push(("without a game, nothing is muted for its sake".to_string(), if answer.is_err() && bench() == Some(scenario_bench()) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    // What a volume is at, read and said, nothing moved.
    let _ = say("Set Discord to 30 percent").await;
    let _ = say("Mute my browser").await;
    for (sentence, words) in [("What's my volume?", "master volume is at 80 %"), ("How loud is Discord?", "Discord is at 30 %"), ("Is my browser muted?", "Firefox is at 100 %, muted"), ("Is anything muted?", "muted")] {
        let answer = say(sentence).await;
        out.push((format!("\"{sentence}\" is read off the mixer"), if answer.as_ref().is_ok_and(|said| said.contains(words)) { Ok(()) } else { Err(format!("answered {answer:?} (wanted \"{words}\")")) }));
    }
    let answer = say("How loud is the game?").await;
    out.push(("without a game, its volume is not made up".to_string(), if answer.as_ref().is_ok_and(|said| said.contains("can't see a game")) { Ok(()) } else { Err(format!("answered {answer:?}")) }));
    // "Is anything muted?" names what is, and only that.
    let answer = say("Is anything muted?").await;
    out.push(("\"is anything muted?\" says what is, not the whole mixer".to_string(), if answer.as_deref() == Ok("Firefox is muted, Sir.") { Ok(()) } else { Err(format!("answered {answer:?}")) }));
    set_bench(Some(scenario_bench()));
    forget();
    let answer = say("Is anything muted?").await;
    out.push(("with nothing muted, he says so".to_string(), if answer.as_deref() == Ok("Nothing is muted, Sir.") { Ok(()) } else { Err(format!("answered {answer:?}")) }));
    // "Make it quiet" goes down to a level and never up to it.
    let answer = say("Make it quiet").await;
    out.push(("\"make it quiet\" goes down to a quiet level".to_string(), if bench().is_some_and(|b| (b.master.0 - 0.2).abs() < 0.005) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    let _ = say("Volume 10").await;
    let answer = say("Make it quiet").await;
    out.push(("below that level, \"make it quiet\" raises nothing".to_string(), if bench().is_some_and(|b| (b.master.0 - 0.1).abs() < 0.005) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    let answer = say("Make it loud").await;
    out.push(("\"make it loud\" goes up to a loud level".to_string(), if bench().is_some_and(|b| (b.master.0 - 0.8).abs() < 0.005) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    let _ = say("Volume 90").await;
    let answer = say("Make it loud").await;
    out.push(("above that level, \"make it loud\" lowers nothing".to_string(), if bench().is_some_and(|b| (b.master.0 - 0.9).abs() < 0.005) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    // Right after a change a bare direction is the volume's; after anything else it is nobody's.
    let _ = say("Volume 50").await;
    let answer = say("Up a bit").await;
    out.push(("\"up a bit\" right after a change goes on from it".to_string(), if bench().is_some_and(|b| (b.master.0 - 0.55).abs() < 0.005) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    let answer = say("Down").await;
    out.push(("\"down\" right after a change goes on from it".to_string(), if bench().is_some_and(|b| (b.master.0 - 0.45).abs() < 0.005) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    // Two orders for a while at a time: each end takes back its own, and what he changed since stays.
    set_bench(Some(scenario_bench()));
    forget();
    let _ = say("Volume 20").await;
    let lower = last_levels();
    let _ = say("Mute").await;
    let mute = last_levels();
    let answer = tool(&json!({ "action": "put_levels", "levels": lower })).await;
    out.push(seen("the end of \"volume 20 for a while\" leaves the mute alone", answer, "master", (80, true)));
    let answer = tool(&json!({ "action": "put_levels", "levels": mute })).await;
    out.push(seen("and the end of the mute leaves the volume alone", answer, "master", (80, false)));
    let _ = say("Volume 20").await;
    let lower = last_levels();
    let _ = say("Volume 60").await;
    let answer = tool(&json!({ "action": "put_levels", "levels": lower })).await;
    out.push(seen("a volume he has set since stays", answer.or(Ok(String::new())), "master", (60, false)));
    // (A player that is paused by then has no channel: its level goes back with its next sound.)
    let _ = say("Set Discord to 20 percent").await;
    let lower = last_levels();
    let quiet = bench().map(|mut b| {
        b.apps.retain(|s| s.name != "Discord");
        b
    });
    set_bench(quiet);
    let answer = tool(&json!({ "action": "put_levels", "levels": lower })).await;
    out.push(("a program that plays nothing is owed its level".to_string(), if answer.is_err() && owed().len() == 1 { Ok(()) } else { Err(format!("answered {answer:?}, owed {:?}", owed())) }));
    owed().clear();
    // A mute for a while ends by itself; one he ends himself takes the timer's job away.
    set_bench(Some(scenario_bench()));
    forget();
    let answer = say("Mute Discord for 10 minutes").await;
    out.push(seen("\"mute Discord for 10 minutes\" mutes it", answer.clone(), "Discord", (100, true)));
    out.push(("and says for how long".to_string(), if answer.as_ref().is_ok_and(|said| said.ends_with("for 10 minutes.")) { Ok(()) } else { Err(format!("answered {answer:?}")) }));
    // (Started anew within the time: the mute still ends by itself, and there is still something to make loud again.)
    let (mutes, volumes) = (mutes_stand(), volumes_stand());
    forget();
    mutes_take_up(mutes.clone().unwrap_or_default());
    volumes_take_up(volumes.clone().unwrap_or_default());
    let stands = mutes.is_some() && volumes.is_some() && mutes_stand() == mutes && volumes_stand() == volumes;
    out.push(("and a restart in between changes nothing".to_string(), if stands { Ok(()) } else { Err(format!("{mutes:?} became {:?}, {volumes:?} became {:?}", mutes_stand(), volumes_stand())) }));
    let answer = say("Unmute Discord").await;
    out.push(seen("\"unmute Discord\" within the time plays it again", answer, "Discord", (100, false)));
    out.push(("and ends the timer".to_string(), if timed_mutes().is_empty() { Ok(()) } else { Err(format!("timers left: {:?}", timed_mutes())) }));
    let answer = tool(&json!({ "action": "mute_app", "app": "discord", "seconds": 1 })).await;
    out.push(seen("a timed mute mutes", answer, "Discord", (100, true)));
    tokio::time::sleep(std::time::Duration::from_millis(1300)).await;
    out.push(seen("and ends by itself", Ok(String::new()), "Discord", (100, false)));
    // "Mute for 10 minutes" ends as "unmute" does: what "mute everything except …" silenced
    // plays again too (and every output "mute" silenced).
    let _ = say("Mute everything except Discord").await;
    let answer = tool(&json!({ "action": "mute_master", "seconds": 1 })).await;
    tokio::time::sleep(std::time::Duration::from_millis(1300)).await;
    out.push(seen("a timed mute of all the sound ends as \"unmute\" does", answer, "sonora", (60, false)));
    out.push(("and the master plays again".to_string(), if bench().is_some_and(|b| !b.master.1) { Ok(()) } else { Err(format!("the mixer is {:?}", bench())) }));
    // A fade arrives (on the pretend mixer, at once), comes back, and is one step for the undo.
    let _ = say("Discord to 60 percent").await;
    let answer = say("Fade out Discord").await;
    out.push(seen("\"fade out Discord\" goes to silence", answer, "Discord", (0, false)));
    let answer = say("Fade Discord back in").await;
    out.push(seen("\"fade Discord back in\" goes back to where it was", answer, "Discord", (60, false)));
    let _ = say("Fade out Discord").await;
    let answer = tool(&undo).await;
    out.push(seen("\"undo that\" takes a fade back in one step", answer, "Discord", (60, false)));
    let answer = say("Turn Discord down slowly").await;
    out.push(seen("\"turn Discord down slowly\" is a step", answer, "Discord", (40, false)));
    // Against another app's level, and every app's own level.
    set_bench(Some(scenario_bench()));
    forget();
    let _ = say("Discord to 60 percent").await;
    let answer = say("Make Firefox as loud as Discord").await;
    out.push(seen("\"as loud as Discord\" is Discord's level", answer, "Firefox", (60, false)));
    let answer = say("Make Firefox quieter than Discord").await;
    out.push(seen("\"quieter than Discord\" is below it", answer, "Firefox", (50, false)));
    let answer = say("Set all apps to 70 percent").await;
    out.push(seen("\"all apps\" are the apps", answer, "Discord", (70, false)));
    out.push(("and not the master".to_string(), if bench().is_some_and(|b| (b.master.0 - scenario_bench().master.0).abs() < 0.005) { Ok(()) } else { Err(format!("the mixer is {:?}", bench())) }));
    // Questions never move anything.
    set_bench(Some(scenario_bench()));
    forget();
    let _ = say("Mute").await;
    let answer = say("Is the sound on?").await;
    out.push(("\"is the sound on?\" unmutes nothing".to_string(), if bench().is_some_and(|b| b.master.1) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    set_bench(Some(scenario_bench()));
    forget();
    // "Make it quiet" has a way, and "more" goes on along it.
    let _ = say("Volume 60").await;
    let _ = say("Make it quiet").await;
    let answer = say("More").await;
    out.push(("\"more\" after \"make it quiet\" is quieter still".to_string(), if bench().is_some_and(|b| (b.master.0 - 0.1).abs() < 0.005) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    let _ = say("Make it loud").await;
    let answer = say("A bit more").await;
    out.push(("\"a bit more\" after \"make it loud\" is louder still".to_string(), if bench().is_some_and(|b| (b.master.0 - 0.85).abs() < 0.005) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    set_bench(Some(scenario_bench()));
    forget();
    // A vendor's agent with a channel of its own is no game (Logitech's made "mute the game" hit it).
    let mut agents = scenario_bench();
    agents.apps.push(AppSession { name: "lghub_agent".to_string(), pid: 2, level: 1.0, muted: false, labels: Vec::new() });
    set_bench(Some(agents.clone()));
    forget();
    let answer = say("Mute the game").await;
    out.push(("a hardware maker's agent is no game".to_string(), if answer.is_err() && bench() == Some(agents) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    // Sound in loose words: no number, often no "volume" either.
    set_bench(Some(scenario_bench()));
    forget();
    let loose: [(&str, &str, (i32, bool)); 24] = [
        ("Too loud", "master", (70, false)),
        ("It's way too loud", "master", (50, false)),
        ("Too quiet", "master", (60, false)),
        // "Too loud" after a request about the browser is about the browser.
        ("Lower my browser's volume by 50%", "firefox", (50, false)),
        ("Too loud", "firefox", (40, false)),
        ("Discord is too loud", "Discord", (90, false)),
        ("Discord to half", "Discord", (50, false)),
        ("Put Discord at max", "Discord", (100, false)),
        ("Set Discord to 30", "Discord", (30, false)),
        ("Turn it all the way up", "Discord", (100, false)),
        ("Turn it all the way down", "Discord", (0, false)),
        ("Turn the volume all the way up", "master", (100, false)),
        ("Turn off the sound", "master", (100, true)),
        ("Turn the sound back on", "master", (100, false)),
        ("Lower everything by 10 percent", "master", (90, false)),
        ("Everything to 50 percent", "master", (50, false)),
        ("Turn everything up", "master", (60, false)),
        ("Mach den Ton aus", "master", (60, true)),
        ("Mach den Ton wieder an", "master", (60, false)),
        ("Das ist viel zu laut", "master", (40, false)),
        ("Dreh die Musik auf", "sonora", (70, false)),
        ("Mach die Musik ganz leise", "sonora", (10, false)),
        ("Discord auf Maximum", "Discord", (100, false)),
        ("Stell Discord auf 50", "Discord", (50, false)),
    ];
    for (sentence, look_at, wanted) in loose {
        let answer = say(sentence).await;
        out.push(seen(&format!("\"{sentence}\" ({look_at})"), answer, look_at, wanted));
    }
    // Right after a change: the same way, back a little, past where it was, or the same to
    // another app.
    set_bench(Some(scenario_bench()));
    forget();
    let answers: [(&str, &str, (i32, bool)); 15] = [
        ("Turn Discord down", "Discord", (90, false)),
        ("More", "Discord", (80, false)),
        ("A bit more", "Discord", (75, false)),
        ("Less", "Discord", (80, false)),
        ("Same for the music", "sonora", (65, false)),
        ("Volume 40", "master", (40, false)),
        ("More", "master", (50, false)),
        ("A bit less", "master", (45, false)),
        ("The other way", "master", (55, false)),
        ("Noch mehr", "master", (65, false)),
        ("Set Discord to 30", "Discord", (30, false)),
        ("And the music too", "sonora", (30, false)),
        ("Mute Discord", "Discord", (30, true)),
        ("Firefox too", "firefox", (100, true)),
        ("Make Discord loud again", "Discord", (100, false)),
    ];
    for (sentence, look_at, wanted) in answers {
        let answer = say(sentence).await;
        out.push(seen(&format!("\"{sentence}\" right after a change ({look_at})"), answer, look_at, wanted));
    }
    // Only his own change goes back: the browser stays muted, the music where it is.
    out.push(seen("\"make Discord loud again\" leaves the browser", Ok(String::new()), "firefox", (100, true)));
    out.push(seen("\"make Discord loud again\" leaves the music", Ok(String::new()), "sonora", (30, false)));
    let answer = tool(&undo).await;
    out.push(seen("\"undo that\" takes Discord's way back back", answer, "Discord", (30, true)));
    // Any other request ends it: "more" is not the volume's any more.
    let before = bench();
    crate::intent_engine::forget_follow_up();
    let answer = say("More").await;
    out.push(("after anything else, \"more\" moves no volume".to_string(), if answer.is_err() && bench() == before { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    // "I can't hear anything": what is in the way is put right as one change; with nothing in
    // the way nothing moves, and that is what he hears.
    let mut blocked = scenario_bench();
    blocked.master = (0.45, true);
    blocked.apps.iter_mut().filter(|a| a.name == "Discord").for_each(|a| a.muted = true);
    set_bench(Some(blocked.clone()));
    forget();
    let answer = say("I can't hear anything").await;
    out.push(seen("\"I can't hear anything\" unmutes the master volume", answer.clone(), "master", (45, false)));
    out.push(seen("\"I can't hear anything\" unmutes an app too", Ok(String::new()), "Discord", (100, false)));
    out.push(("what was in the way is said".to_string(), if answer.as_ref().is_ok_and(|said| said.contains("master volume was muted") && said.contains("Discord was muted")) { Ok(()) } else { Err(format!("answered {answer:?}")) }));
    let answer = tool(&undo).await;
    out.push(("\"undo that\" takes the whole fix back".to_string(), if answer.is_ok() && bench() == Some(blocked) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    set_bench(Some(scenario_bench()));
    forget();
    let answer = say("There's no sound").await;
    out.push(("with nothing in the way nothing moves, and he says so".to_string(), if answer.as_ref().is_ok_and(|said| said.contains("Nothing is muted")) && bench() == Some(scenario_bench()) { Ok(()) } else { Err(format!("answered {answer:?}; the mixer is {:?}", bench())) }));
    let mut low = scenario_bench();
    low.master = (0.02, false);
    set_bench(Some(low));
    forget();
    let answer = say("Ich höre nichts").await;
    out.push(seen("a master volume nearly at zero comes up to where it can be heard", answer, "master", (30, false)));
    let mut quiet = scenario_bench();
    quiet.apps.iter_mut().for_each(|a| match a.name.as_str() {
        "Discord" => a.level = 0.01,
        "firefox" => a.muted = true,
        _ => {}
    });
    set_bench(Some(quiet));
    forget();
    let answer = say("I can't hear Discord").await;
    out.push(seen("\"I can't hear Discord\" brings Discord up", answer, "Discord", (50, false)));
    out.push(seen("\"I can't hear Discord\" leaves the muted browser alone", Ok(String::new()), "firefox", (100, true)));
    let answer = say("I can't hear Spotify").await;
    out.push(("an app that plays nothing is said to play nothing".to_string(), if answer.as_ref().is_ok_and(|said| said.contains("not playing any audio")) { Ok(()) } else { Err(format!("answered {answer:?}")) }));
    // The Mixer block: the master first, an app once however many sessions it has, and no fader
    // for what must keep playing.
    let mut sessions = scenario_bench();
    sessions.apps.push(AppSession { name: "Discord".to_string(), pid: 2, level: 0.4, muted: true, labels: Vec::new() });
    set_bench(Some(sessions));
    forget();
    let faders = channels().await.map(|list| list.iter().map(|c| (c.target.clone(), c.percent, c.muted)).collect::<Vec<_>>());
    let wanted = [("master", 80, false), ("discord", 100, false), ("firefox", 100, false), ("sonora", 60, false), ("steam", 100, false), ("system sounds", 100, false)].map(|(t, p, m)| (t.to_string(), p, m)).to_vec();
    out.push(("the Mixer block has a fader for every channel, and none for what must keep playing".to_string(), if faders.as_ref() == Ok(&wanted) { Ok(()) } else { Err(format!("found {faders:?}")) }));
    // A volume he keeps is set at once when the app plays (and kept for its next start, which
    // `newly_playing` sees); an audio router's mix is never one.
    set_bench(Some(scenario_bench()));
    forget();
    let answer = say("Keep Steam at 30 percent").await;
    out.push(seen("\"keep Steam at 30 percent\" sets it at once", answer, "steam", (30, false)));
    let answer = tool(&json!({"action": "keep_app", "app": "Elgato.WaveLink", "level": 10})).await;
    out.push(("an audio router's mix is never kept".to_string(), if answer.is_err() && level("Elgato.WaveLink") == Some((100, false)) { Ok(()) } else { Err(format!("answered {answer:?}")) }));
    crate::kit::remove(KEPT_VOLUMES, "steam");
    forget();
    set_bench(earlier);
    out
}

/// The real mixer's read and write paths without a change: the master volume and every app's
/// own volume are written back exactly as they stand (no level moves, nothing is heard), and
/// read again. What it reached, or what failed.
pub async fn write_path_check() -> Result<String, String> {
    if bench().is_some() {
        return Err("the pretend mixer is in Core Audio's place".into());
    }
    let (before, after) = com(|| {
        let before = retrying(imp::master_state)?;
        retrying(|| imp::master_write(before, before, true))?;
        Ok((before, retrying(imp::master_state)?))
    })
    .await?;
    if (before.0 - after.0).abs() > 0.004 || before.1 != after.1 {
        return Err(format!("the master volume moved from {before:?} to {after:?} when it was written back as it was"));
    }
    // Every app session but the routers' and JAI's own (which nothing ever writes to).
    let apps = com(|| retrying(|| imp::apply(&[], true, Change::default()))).await?;
    let now = com(imp::list).await?;
    for app in &apps {
        if let Some(live) = now.iter().find(|s| s.name.eq_ignore_ascii_case(&app.name)) {
            if (live.level - app.before.0).abs() > 0.004 || live.muted != app.before.1 {
                return Err(format!("{} moved from {:?} to ({}, {}) when it was written back as it was", app.name, app.before, live.level, live.muted));
            }
        }
    }
    let outputs = com(imp::outputs).await?;
    let default = outputs.iter().find(|d| d.default).map_or("no default output".to_string(), |d| d.name.clone());
    Ok(format!("master {} on {default} and {} app channel(s) written back unchanged; {} output device(s)", pct(after.0), apps.len(), outputs.len()))
}

/// Spoken confirmation of a mixer call (short; silent quick commands say nothing at all).
pub fn ack(args: &Value, output: &str) -> String {
    let action = str_arg(args, &["action"]).unwrap_or("");
    match action {
        "list" | "list_apps" | "status" | "list_mixes" | "mixes" | "get_master" | "get_app" | "muted" | "list_muted" | "no_sound" | "cant_hear" | "find_sound" | "microphone" | "device" | "output_device" | "devices" | "outputs" | "output_devices" | "switch_device" | "kept_apps" | "kept_volumes" => output.to_string(),
        _ if bool_arg(args, "quiet") == Some(true) => String::new(),
        // (Nothing was done, so nothing is reported as done.)
        _ if output.contains(" already at ") => output.to_string(),
        _ => format!("Done, Sir. {output}"),
    }
}

/// The `control_audio_mixer` tool schema.
pub fn tool_definition() -> Value {
    json!({"type": "function", "function": {
        "name": "control_audio_mixer",
        "description": "EVERY volume request goes here (never control_music): the PC's master volume and each app's own (browser, Discord, Sonora, Spotify, games …). \"Set Sonora to 30 % and Discord to 100 %\" → set_apps; \"lower my browser by 50 %\" → change_app browser delta -50; \"make it 20 % louder\" → change_app app it delta 20 (it = the last request's app); \"mute Chrome\" → mute_app; \"mute everything except Discord\" → mute_others discord; \"lower the volume by 5 %\" → change_master delta -5; \"make everything loud again\" → restore; save_mix / load_mix (name); \"what's playing audio\" → list; \"I can't hear anything\" → no_sound (fixes what is muted or nearly off); \"keep Discord at 30 percent\" / \"always set Spotify to 20 %\" → keep_app (set whenever it plays), \"forget Discord's volume\" → forget_app, \"which volumes do you keep\" → kept_apps. A level is 0-100 and absolute; a change is ALWAYS a delta.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["set_master", "change_master", "mute_master", "unmute_master", "set_app", "set_apps", "change_app", "mute_app", "unmute_app", "mute_others", "restore", "undo_last", "get_master", "get_app", "muted", "quiet", "loud", "fade", "match_app", "set_all_apps", "keep_app", "forget_app", "kept_apps", "duck", "no_sound", "save_mix", "load_mix", "delete_mix", "list_mixes", "list", "device", "devices", "switch_device"]},
            "seconds": {"type": "number", "description": "mute_app / mute_master: the mute ends by itself after this long; fade: it takes this long"},
            "way": {"type": "string", "enum": ["out", "in"], "description": "fade: out to silence, in back to where it was"},
            "to": {"type": "string", "description": "match_app: the app whose level to go by"},
            "offset": {"type": "number", "description": "match_app: volume points above (or below) the other app"},
            "name": {"type": "string", "description": "save_mix / load_mix / delete_mix: the mix's name (gaming, movie, late night)"},
            "app": {"type": "string", "description": "App name for set_app / change_app / mute_app / unmute_app / mute_others (the one that keeps playing) / restore (that app alone); \"it\" = the app of the last volume request"},
            "level": {"type": "number", "description": "0-100 percent, absolute"},
            "delta": {"type": "number", "description": "change_master / change_app: volume points from where it is, negative = quieter"},
            "apps": {"type": "array", "items": {"type": "object", "properties": {"app": {"type": "string"}, "level": {"type": "number"}}}}
        }, "required": ["action"]}
    }})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn what_pactl_said_holds_until_the_sound_changes() {
        let now = std::time::Instant::now();
        let mut known = imp::Known::new();
        known.keep(known.round(), "list sinks".into(), now, "old");
        assert_eq!(known.get("list sinks", now), None, "nobody listens for changes: nothing is kept");
        known.listening = true;
        known.keep(known.round(), "list sinks".into(), now, "one");
        assert_eq!(known.get("list sinks", now).as_deref(), Some("one"));
        assert_eq!(known.get("list sources", now), None);
        assert_eq!(known.get("list sinks", now + std::time::Duration::from_secs(21)), None, "a change nobody told of");
        let asked = known.round();
        known.changed();
        assert_eq!(known.get("list sinks", now), None);
        known.keep(asked, "list sinks".into(), now, "overtaken by a change");
        assert_eq!(known.get("list sinks", now), None);
        for (args, asks) in [(&["-f", "json", "list", "sinks"][..], true), (&["-f", "json", "list", "clients"], false), (&["get-sink-mute", "@DEFAULT_SINK@"], true), (&["set-sink-mute", "1", "1"], false), (&["set-default-source", "x"], false)] {
            assert_eq!(imp::asks(args), asks, "{args:?}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn a_recording_of_his_own_stream_is_told_from_one_of_an_output() {
        let recordings = |aim: &str| vec![json!({"index": 5, "properties": {"application.name": "discord_capture", "target.object": aim}}), json!({"index": 7, "properties": {}})];
        // (As pactl writes them: his stream through ALSA, and Sonora's.)
        let streams = [
            json!({"index": 55, "client": "52", "properties": {"application.name": "PipeWire ALSA [jai]", "node.name": "alsa_playback.jai"}}),
            json!({"index": 918, "client": "640", "properties": {"application.name": "Sonora", "application.process.id": "4711"}}),
        ];
        let clients = [json!({"index": 52, "properties": {"application.process.id": "12345"}}), json!({"index": 640, "properties": {"application.process.id": "4711"}})];
        for (aim, pid, wanted) in [("55", "12345", true), ("918", "4711", true), ("918", "12345", false), ("null", "12345", false), ("5", "12345", false), ("55", "1", false)] {
            assert_eq!(!imp::recorded(&recordings(aim), &streams, &clients, pid).is_empty(), wanted, "a recording of {aim}, process {pid}");
        }
        assert!(imp::recorded(&[], &streams, &clients, "12345").is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn pactl_source_outputs_name_the_programs_recording() {
        let json = r#"[{"index":3,"corked":false,"properties":{"application.name":"WEBRTC VoiceEngine","application.process.binary":"discord"}},
            {"index":4,"corked":true,"properties":{"application.process.binary":"zoom"}},
            {"index":5,"corked":false,"properties":{"application.name":"Firefox"}},
            {"index":6,"corked":false,"mute":true,"properties":{"application.process.binary":"obs"}}]"#;
        let list: Vec<serde_json::Value> = serde_json::from_str(json).unwrap();
        let found: Vec<(String, bool)> = imp::recording_in(&list).into_iter().map(|s| (s.name, s.muted)).collect();
        assert_eq!(found, [("discord".to_string(), false), ("Firefox".to_string(), false), ("obs".to_string(), true)], "a paused stream does not count");
    }

    #[cfg(not(windows))]
    #[test]
    fn pactl_sink_inputs_become_sessions() {
        let json = r#"[{"index":7,"sink":2,"mute":true,"corked":false,"volume":{"front-left":{"value_percent":"40%"},"front-right":{"value_percent":"35%"}},
            "properties":{"application.name":"Firefox","application.process.binary":"firefox","application.process.id":"4242","media.name":"Musterlied"}},
            {"index":9,"properties":{}}]"#;
        let items: Vec<Value> = serde_json::from_str(json).unwrap();
        let streams = imp::streams(&items, "sink");
        assert_eq!(streams.len(), 1);
        let s = &streams[0];
        assert_eq!((s.index, s.device, s.corked, s.session.pid, s.session.muted), (7, 2, false, 4242, true));
        assert_eq!((s.session.name.as_str(), s.session.level), ("firefox", 0.4));
        assert_eq!(s.session.labels, vec!["Firefox".to_string(), "Musterlied".to_string()]);
        // (A player built on cpal, as Sonora is: no program, and its buffer and block ahead of the sound.)
        let pid = std::process::id();
        for called in [format!("cpal-pulseaudio-{pid}"), "Sonora".to_string()] {
            let cpal = serde_json::json!([{ "index": 8, "sink": 2, "sample_specification": "float32le 2ch 48000Hz", "properties": { "application.name": called, "application.process.id": pid.to_string(), "pulse.attr.tlength": "32768", "node.latency": "2048/48000" } }]);
            let player = &imp::streams(cpal.as_array().unwrap(), "sink")[0];
            assert!(player.session.name.starts_with("jai"), "by its own program: {}", player.session.name);
            assert!((player.delay.unwrap() - 0.128).abs() < 0.001);
        }
        assert!(s.delay.is_none());
        assert_eq!(imp::level_in_text("Volume: front-left: 26214 /  40% / -23.94 dB,   front-right: 26214 /  40% / -23.94 dB"), Some(0.4));
        assert_eq!(imp::level_in_text("nonsense"), None);
    }

    /// Sir on J.A.I.OS, 2026-11-27: "JAI doesn't even hear me". Nothing there lets him choose a
    /// microphone before he is heard, so the default source is made one he can be heard by: not
    /// the loudspeakers' monitor, not a jack with nothing in it, not muted, not turned down.
    #[cfg(not(windows))]
    #[test]
    fn pactl_default_source_becomes_a_microphone_sir_is_heard_by() {
        let volume = |percent: &str| serde_json::json!({"mono": {"value_percent": percent}});
        let monitor = serde_json::json!({"name": "alsa_output.usb-Muster_Headset.analog-stereo.monitor", "mute": false, "volume": volume("100%"), "properties": {"device.class": "monitor"}});
        let board = serde_json::json!({"name": "alsa_input.pci-0000_00_1f.3.analog-stereo", "mute": false, "volume": volume("100%"), "active_port": "analog-input-mic", "properties": {"device.bus": "pci"},
            "ports": [{"name": "analog-input-mic", "availability": "not available"}]});
        let headset = serde_json::json!({"name": "alsa_input.usb-Muster_Headset.mono-fallback", "mute": true, "volume": volume("20%"), "active_port": "analog-input-mic", "properties": {"device.bus": "usb"},
            "ports": [{"name": "analog-input-mic", "availability": "availability unknown"}]});
        let said = |steps: Vec<Vec<String>>| steps.into_iter().map(|s| s.join(" ")).collect::<Vec<_>>();
        let it = "alsa_input.usb-Muster_Headset.mono-fallback";
        // The loudspeakers' monitor as the default, or the board's empty jack: the headset is.
        for default in ["alsa_output.usb-Muster_Headset.analog-stereo.monitor\n", "alsa_input.pci-0000_00_1f.3.analog-stereo\n"] {
            let sources = [monitor.clone(), board.clone(), headset.clone()];
            assert_eq!(said(imp::heard_by(default, &sources)), [format!("set-default-source {it}"), format!("set-source-mute {it} 0"), format!("set-source-volume {it} 100%")], "{default}");
        }
        // A microphone that is the default, heard and loud enough, is left as it is; with none there is nothing to do.
        let fine = serde_json::json!({"name": it, "mute": false, "volume": volume("65%"), "properties": {"device.bus": "usb"}});
        assert!(imp::heard_by(it, &[monitor.clone(), fine]).is_empty());
        assert!(imp::heard_by("", &[monitor]).is_empty());
    }

    #[test]
    fn app_names_and_targets() {
        assert!(is_app_name("Sonora"));
        assert!(is_app_name("discord"));
        assert!(is_app_name("the browser"));
        assert!(!is_app_name("volume"));
        assert!(!is_app_name("timer"));
        assert_eq!(targets("Edge"), vec!["msedge".to_string()]);
        assert!(matches_target("Discord", &targets("discord")));
        assert!(matches_target("chrome", &targets("browser")));
        assert!(!matches_target("Discord", &targets("spotify")));
        assert!(matches_target("JAI", &targets("jai")));
        assert!(!is_app_name("zoom") && !is_app_name("your voice"), "the HUD zoom and JAI's voice are not apps");
    }

    /// Reads the real mixer (nothing is changed: no sound, no volume).
    #[cfg(windows)]
    #[test]
    fn the_real_mixer_lists_its_sessions() {
        let listed = std::thread::spawn(|| {
            // SAFETY: COM for this test thread, as the Win32 worker does for itself.
            let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
            (imp::master_state(), imp::list())
        })
        .join()
        .unwrap();
        // A machine without an output device has no mixer; otherwise both reads succeed.
        if let (Ok((master, _)), Ok(apps)) = listed {
            assert!((0.0..=1.0).contains(&master));
            assert!(apps.iter().all(|a| !a.name.is_empty() && (0.0..=1.0).contains(&a.level)));
        }
    }

    /// `JAI_PRIVATE_SOUND=1` beside a sound server of the test's own with a score of outputs
    /// (never Sir's: they are all muted and turned down).
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn a_score_of_outputs_is_set_in_one_breath() {
        if std::env::var_os("JAI_PRIVATE_SOUND").is_none() {
            return;
        }
        let outputs = || {
            imp::known().changed();
            imp::outputs().unwrap()
        };
        let all = outputs().len();
        assert!(all > 20, "{all} outputs");
        for (muted, level) in [(true, 0.0), (false, 0.4), (true, 1.0), (false, 1.0)] {
            let began = std::time::Instant::now();
            assert_eq!(imp::outputs_mute(muted, &|_, _, now| now != muted).unwrap().len(), all);
            let (mutes, began) = (began.elapsed(), std::time::Instant::now());
            imp::set_output_levels(&outputs().into_iter().map(|d| (d.id, level)).collect::<Vec<_>>()).unwrap();
            println!("{all} outputs: muted {muted} in {} ms, at {level} in {} ms", mutes.as_millis(), began.elapsed().as_millis());
            assert!(outputs().iter().all(|d| d.muted == muted && (d.level - level).abs() < 0.01), "{muted} {level}");
        }
        assert_eq!(crate::sound_events::set(&[("nowhere".to_string(), Set::Mute(true))]).unwrap(), [false]);
        // (A look for microphones leaves no connection behind: the server takes 64, all programs together.)
        for look in 1..=100 {
            assert!(crate::pulse_mic::sources().is_some(), "look {look}");
        }
    }

    /// The machine's output devices as the mixer sees them (nothing is changed, no sound):
    /// `cargo test --release mixer_lab -- --ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore = "prints this machine's output devices"]
    fn mixer_lab() {
        let seen = std::thread::spawn(|| (imp::outputs(), imp::master_state(), imp::list())).join().unwrap();
        let (outputs, master, apps) = seen;
        println!("master (default endpoint): {master:?}");
        for d in outputs.unwrap_or_default() {
            println!("{}{}: {:.0} %{}, peak {:.3}, apps: {}", d.name, if d.default { " [default]" } else { "" }, d.level * 100.0, if d.muted { " muted" } else { "" }, d.peak, d.apps.join(", "));
        }
        for a in apps.unwrap_or_default() {
            println!("session {} (pid {}): {:.0} %{} labels {:?}", a.name, a.pid, a.level * 100.0, if a.muted { " muted" } else { "" }, a.labels);
        }
    }

    /// Sir, 2026-12-02: "when i say Mute than Jai should mute all audio". It muted the default
    /// output alone, and behind Wave Link the apps play on its own outputs (`mixer_lab` lists
    /// them). "Mute" is every output; "unmute" brings back those, never one Sir muted himself.
    #[test]
    fn mute_is_every_output_and_unmute_only_what_it_muted() {
        let silenced = vec!["{music}".to_string()];
        let music = ("{music}", "Music (Elgato Virtual Audio)");
        assert!(switches(true, false, ("{headset}", "Speakers (Headset)"), &[]), "a playing output is muted");
        assert!(!switches(true, true, ("{speakers}", "Speakers"), &[]), "one muted already is left as it is");
        assert!(switches(false, true, music, &silenced), "unmute brings back what mute silenced");
        assert!(!switches(false, true, ("{speakers}", "Speakers"), &silenced), "one Sir muted himself stays muted");
        assert!(!switches(false, false, music, &silenced), "nothing to bring back");
        assert!(!switches(true, false, ("{mic}", "Microphone (USB Microphone) (Elgato Virtual Audio)"), &[]), "a microphone's own output stays as it is");
        // (As the real outputs stood on 2026-12-03, by `mixer_lab`.)
        let output = |name: &str, apps: &[&str]| OutputDevice { id: format!("{{{name}}}"), name: name.into(), default: false, level: 1.0, muted: false, peak: 0.0, apps: apps.iter().map(|a| a.to_string()).collect() };
        let outputs = vec![
            output("Music (Elgato Virtual Audio)", &["steam", "System sounds", "sonora"]),
            output("Assistant (Elgato Virtual Audio)", &["steam", "System sounds", "JAI"]),
            output("Microphone (USB Microphone) (Elgato Virtual Audio)", &["System sounds", "Elgato.WaveLink"]),
            output("Browser (Elgato Virtual Audio)", &["firefox"]),
        ];
        assert_eq!(kept_outputs(outputs.clone()), ["Assistant (Elgato Virtual Audio)", "Microphone (USB Microphone) (Elgato Virtual Audio)"], "his own voice and the router's stay");
        // Sir, 2026-12-03: no cut. What the mute silences fades down first (at the level it keeps),
        // the default output among them; what the unmute brings back fades up; nothing else moves.
        let mut desk = outputs;
        desk.push(OutputDevice { id: "{headset}".into(), name: "Headset".into(), default: true, level: 0.6, muted: false, peak: 0.0, apps: Vec::new() });
        desk.push(OutputDevice { id: "{speakers}".into(), name: "Speakers".into(), default: false, level: 0.5, muted: true, peak: 0.0, apps: Vec::new() });
        desk.push(OutputDevice { id: "{quiet}".into(), name: "Monitor".into(), default: false, level: 0.0, muted: false, peak: 0.0, apps: Vec::new() });
        let ids = |fading: Vec<(String, f32)>| fading.into_iter().map(|(id, level)| format!("{id} {level}")).collect::<Vec<_>>();
        assert_eq!(ids(fading_outputs(&desk, true, &[])), ["{Music (Elgato Virtual Audio)} 1", "{Browser (Elgato Virtual Audio)} 1", "{headset} 0.6"]);
        for d in desk.iter_mut().filter(|d| d.id.starts_with("{Music") || d.default) {
            d.muted = true;
        }
        assert_eq!(ids(fading_outputs(&desk, false, &["{Music (Elgato Virtual Audio)}".to_string()])), ["{Music (Elgato Virtual Audio)} 1", "{headset} 0.6"], "Sir's own muted speakers stay muted");
        // Behind an audio router on Linux only what is heard fades: the real output (and the
        // default one). Its twenty channels are muted all the same, at once.
        let sink = |id: &str, default: bool| OutputDevice { id: id.into(), name: id.into(), default, level: 0.8, muted: false, peak: 0.0, apps: Vec::new() };
        let mut desk: Vec<OutputDevice> = (0..20).map(|k| sink(&format!("router_channel_{k}"), k == 3)).collect();
        desk.push(sink("alsa_output.usb-Muster_Headset.analog-stereo", false));
        assert_eq!(ids(fading_outputs(&desk, true, &[])), ["router_channel_3 0.8", "alsa_output.usb-Muster_Headset.analog-stereo 0.8"]);
    }

    /// Sir, 2026-12-03: "keep Discord at 30 percent". Set as the app's session appears (and for
    /// what plays as JAI starts), once, so he may still move it by hand; a restarted app is a new
    /// process. Listed when asked, forgotten on his word; never his voice or a router's mix.
    #[tokio::test]
    async fn kept_app_volumes_are_set_as_the_app_appears_listed_and_forgotten() {
        let _kit = crate::kit::test_lock();
        let session = |name: &str, pid: u32| AppSession { name: name.into(), pid, level: 1.0, muted: false, labels: Vec::new() };
        let kept = [("discord".to_string(), 0.3), ("music".to_string(), 0.2)];
        let sessions = [session("Discord", 7), session("sonora", 8), session("Elgato.WaveLink", 9), session("firefox", 10)];
        assert_eq!(newly_playing(&kept, &sessions, &[]), [(vec!["discord".to_string()], 0.3), (vec!["sonora".to_string()], 0.2)], "as JAI starts: what plays already");
        let seen: Vec<(String, u32)> = sessions.iter().map(|s| (s.name.clone(), s.pid)).collect();
        assert!(newly_playing(&kept, &sessions, &seen).is_empty(), "set once, then his to move");
        assert_eq!(newly_playing(&kept, &[session("Discord", 11)], &seen), [(vec!["discord".to_string()], 0.3)], "Discord restarted");
        assert!(keep_app_volume("Elgato.WaveLink", 0.1).await.is_err() && keep_app_volume("jai", 0.1).await.is_err(), "a router's mix and his own voice are never kept");
        // (The volume scenarios keep Steam's meanwhile, without this lock.)
        let mine = || kept_volumes().into_iter().filter(|(app, _)| app != "steam").collect::<Vec<_>>();
        crate::kit::put(KEPT_VOLUMES, "discord", &json!(30)).unwrap();
        crate::kit::put(KEPT_VOLUMES, "spotify", &json!(20)).unwrap();
        assert_eq!(mine(), [("discord".to_string(), 0.3), ("spotify".to_string(), 0.2)]);
        assert!(kept_apps().contains("I keep Discord at 30 %, Spotify at 20 %"), "{}", kept_apps());
        assert!(forget_app_volume("Discord").is_ok());
        assert!(forget_app_volume("discord").is_err(), "forgotten once");
        assert_eq!(mine(), [("spotify".to_string(), 0.2)]);
    }

    /// The kept volumes in his words, English and German, without the model; a volume set once
    /// is still set once.
    #[test]
    fn kept_volume_orders_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let road = |said: &str| crate::phrasings::route(&crate::wake::canon(said));
        let mixer = |args: Value| Some(("control_audio_mixer".to_string(), args));
        let keep = |app: &str, level: u64| mixer(json!({ "action": "keep_app", "app": app, "level": level }));
        for (said, app, level) in [
            ("Keep Discord at 30 percent", "discord", 30),
            ("Jay, keep Discord at 30 percent.", "discord", 30),
            ("always set Spotify to 20 %", "spotify", 20),
            ("Discord immer auf 30 Prozent", "discord", 30),
            ("Stell Spotify immer auf 20 Prozent", "spotify", 20),
        ] {
            assert_eq!(road(said), keep(app, level), "{said}");
        }
        for said in ["Forget Discord's volume", "Jay, forget Discord's volume.", "stop keeping Discord at 30 percent", "Vergiss die Lautstärke von Discord"] {
            assert_eq!(road(said), mixer(json!({ "action": "forget_app", "app": "discord" })), "{said}");
        }
        for said in ["Which volumes do you keep?", "Jay, which volumes do you keep?", "Welche Lautstärken merkst du dir?"] {
            assert_eq!(road(said), mixer(json!({ "action": "kept_apps" })), "{said}");
        }
        for (said, action) in [("Set Discord to 30 percent", "set_apps"), ("Mute", "mute_master"), ("Unmute", "unmute_master")] {
            assert_eq!(road(said).and_then(|(_, args)| args["action"].as_str().map(str::to_string)).as_deref(), Some(action), "{said}");
        }
    }

    /// Every volume scenario on the pretend mixer: Sir's own sentences of 2026-11-06, steps,
    /// "it", mutes, "everything except", the undo, signed levels, the slider.
    #[tokio::test]
    async fn every_volume_scenario_ends_where_it_should() {
        let results = scenarios().await;
        let failed: Vec<String> = results.iter().filter_map(|(name, r)| r.as_ref().err().map(|why| format!("{name}: {why}"))).collect();
        assert!(failed.is_empty(), "{} of {} volume scenarios failed:\n  {}", failed.len(), results.len(), failed.join("\n  "));
        assert!(results.len() >= 40, "only {} scenarios ran", results.len());
        assert_eq!(bench(), None, "the pretend mixer is put away afterwards");
    }

    #[test]
    fn a_change_raises_lowers_and_mutes_as_said() {
        let step = |points: f32| Change { step: Some(points / 100.0), ..Change::default() };
        // A step up ends a mute, a step down keeps it; both stop at the ends of the scale.
        assert_eq!(step(20.0).on((0.9, true)), (1.0, false));
        assert_eq!(step(-20.0).on((0.1, true)), (0.0, true));
        // A level above zero ends a mute; the level zero and an explicit mute do not.
        assert_eq!(Change { level: Some(0.4), ..Change::default() }.on((0.9, true)), (0.4, false));
        assert_eq!(Change { level: Some(0.0), ..Change::default() }.on((0.9, true)), (0.0, true));
        assert_eq!(Change { level: Some(0.4), mute: Some(true), ..Change::default() }.on((0.9, false)), (0.4, true));
        // The default changes nothing.
        assert_eq!(Change::default().on((0.37, true)), (0.37, true));
        // A level with a sign is a step; a plain level is none.
        assert_eq!(signed_step(&json!("-50")), Some(-50.0));
        assert_eq!(signed_step(&json!("+30%")), Some(30.0));
        assert_eq!(signed_step(&json!(-20)), Some(-20.0));
        assert_eq!(signed_step(&json!(40)), None);
        assert_eq!(signed_step(&json!("40")), None);
        // Several apps in one name, and the sessions that are never muted with "everything".
        assert_eq!(targets("Discord and Spotify"), vec!["discord", "discordptb", "discordcanary", "spotify"]);
        assert_eq!(spoken("my browser and discord"), "Browser and Discord");
        assert!(keeps_playing("Elgato.WaveLink") && keeps_playing("JAI") && !keeps_playing("firefox") && !keeps_playing("jailbreak"));
    }

    #[test]
    fn levels_in_percent_or_fraction() {
        assert_eq!(level_of(&json!(30)), Some(0.3));
        assert_eq!(level_of(&json!("30%")), Some(0.3));
        assert_eq!(level_of(&json!(0.5)), Some(0.5));
        assert_eq!(level_of(&json!(100)), Some(1.0));
        assert_eq!(level_of(&json!(1)), Some(0.01), "a whole number is per cent");
        assert_eq!(level_of(&json!(1.0)), Some(1.0), "a fraction");
        assert_eq!(level_of(&json!(250)), Some(1.0));
    }
}
