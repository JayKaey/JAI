//! Zero-VRAM standby, and which game runs.
//!
//! The RTX card belongs to Sir's games. The language model is never on it (it answers on the
//! processor: `runtime`); what JAI may hold there are his ears and his voice. Whenever Sir puts
//! him to sleep or signs off, or he has been idle for 30 minutes, the Whisper and Kokoro
//! workers drop their engines (`Option::take` → `Drop` frees every whisper.cpp / ONNX Runtime
//! buffer, CPU or GPU) on their next idle tick. In a standby he falls into by himself his small
//! ear and his voice stay in the PC's memory while there is plenty, beside a game too (`STAYS`).
//!
//! While dormant only the light Silero VAD and a global hotkey (`Alt+J`; a KDE shortcut on
//! Linux) are alive. A hotkey, the standby button (HUD, orb, tray) or Sir talking to JAI wakes
//! him: the workers re-create their engines on the fly.
//!
//! The watchdog also notes which game runs (`game_now`: a listed program or one started from a
//! launcher's game folder), for his notes, his game library and what he knows of the moment.

use crate::config::JaiConfig;
use crate::ears::AudioControls;
use chrono::Timelike;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
#[cfg(not(target_os = "linux"))]
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate};
use tracing::info;

/// A worker that served a job while dormant (Sir spoke in standby) keeps its engine this long
/// before dropping it again, so a conversation does not reload Whisper on every sentence.
const DORMANT_LINGER: Duration = Duration::from_secs(30);
/// The PC must have this much memory free for his small ear and his voice to be loaded in a
/// standby of his own.
const AMPLE: u64 = 8 << 30;

/// Whether they are loaded, or stay: down to half of `AMPLE`, beside a game to five eighths. (Until 3.92 a
/// game sent them away. On 2026-12-28 he was called thirty times beside one, and each time his answer
/// waited two to five seconds for the voice to load, which takes a game more than its memory does.)
fn room(stays: bool, game: bool, free: u64) -> bool {
    free >= match (stays, game) {
        (false, _) => AMPLE,
        (true, false) => AMPLE / 2,
        (true, true) => AMPLE / 8 * 5,
    }
}

/// Whether they stay or come back, asked every `secs` seconds. Once they had to go beside a game, they wait until
/// there has been room for ten minutes: what took it comes and goes (builds beside a game had his voice loaded
/// nineteen times in six hours, four seconds of the processor each, 2026-12-29).
fn stays_on(stays: bool, fits: bool, game: bool, secs: u32, waited: &mut Option<u32>) -> bool {
    match waited {
        _ if !fits => *waited = Some(0),
        Some(calm) if game && !stays && *calm < 600 => *calm += secs,
        _ => *waited = None,
    }
    waited.is_none()
}

/// After a failed re-load a worker waits this long before trying again on its own.
pub const RELOAD_BACKOFF: Duration = Duration::from_secs(30);
/// While JAI is awake his ears and his voice stay loaded this long after the last word:
/// consecutive sentences always meet warm engines.
pub const RESIDENT_SECS: u64 = 30 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VramPowerState {
    /// Engines resident, Sir is talking to JAI.
    ActiveReady,
    /// Engines resident; they leave the GPU at this instant unless something happens.
    IdleCountdown(Instant),
    /// Nothing of JAI is on the GPU.
    ZeroVramDormant,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VramGuardConfig {
    pub enabled: bool,
    /// Seconds without an interaction before his ears and voice leave the GPU.
    pub idle_secs: u64,
    /// How often the game/idle check runs.
    pub poll_secs: u64,
    /// Executables that count as a game (case-insensitive, with or without `.exe`).
    pub game_processes: Vec<String>,
    /// Global wake hotkeys ("Alt+J", "Ctrl+Shift+Space" …).
    pub hotkeys: Vec<String>,
    /// While dormant, speech the VAD hears still reaches Whisper (re-loaded on the CPU).
    pub dormant_voice_wake: bool,
}

impl Default for VramGuardConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            idle_secs: RESIDENT_SECS,
            poll_secs: 5,
            game_processes: [
                "javaw.exe",
                "Minecraft.Windows.exe",
                "FortniteClient-Win64-Shipping.exe",
                "GTA5.exe",
                "BatmanAK.exe",
                "cs2.exe",
                "valorant.exe",
                "VALORANT-Win64-Shipping.exe",
                "r5apex.exe",
                "eldenring.exe",
            ]
            .map(String::from)
            .to_vec(),
            // Ctrl+Space is left out by default: a global registration would take it from every
            // IDE's autocomplete. Add it to `vram_guard.hotkeys` to use it.
            hotkeys: vec!["Alt+J".into()],
            dormant_voice_wake: true,
        }
    }
}

pub struct VramGuardState {
    pub power: VramPowerState,
    pub last_user_interaction: Instant,
    /// JAI spoke or ran a turn.
    pub last_jai_activity: Instant,
    /// The running game's title ("Grand Theft Auto V", "Minecraft"), if any, and since when.
    pub game: Option<String>,
    pub game_since: Option<Instant>,
    /// When and why the GPU was last cleared.
    pub last_flush: Option<(Instant, String)>,
    pub stt_loaded: bool,
    pub tts_loaded: bool,
    pub flushes: u64,
    /// The standby is one he fell into by himself (idle), not one Sir asked for.
    by_himself: bool,
    pub config: VramGuardConfig,
}

impl VramGuardState {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            power: VramPowerState::ActiveReady,
            last_user_interaction: now,
            last_jai_activity: now,
            game: None,
            game_since: None,
            last_flush: None,
            stt_loaded: true,
            tts_loaded: true,
            flushes: 0,
            by_himself: false,
            config: VramGuardConfig::default(),
        }
    }

    /// Seconds until the automatic eviction, while his engines are resident.
    pub fn seconds_to_clear(&self) -> Option<u64> {
        if self.power == VramPowerState::ZeroVramDormant || !self.config.enabled {
            return None;
        }
        Some(self.config.idle_secs.saturating_sub(self.last_user_interaction.elapsed().as_secs()))
    }
}

/// The guard, shared by the brain, the ears, STT, TTS and the HUD.
pub static GUARD: LazyLock<Arc<Mutex<VramGuardState>>> = LazyLock::new(|| Arc::new(Mutex::new(VramGuardState::new())));
/// Fast flags for the audio workers (no lock on their hot paths).
static DORMANT: AtomicBool = AtomicBool::new(false);
/// In this standby his small ear and his voice stay loaded: only the card is given back, and his
/// first answer waits for nothing.
static STAYS: AtomicBool = AtomicBool::new(false);
static FLUSH_EPOCH: AtomicU64 = AtomicU64::new(0);
/// His ears or his voice came or went: what that left lying about goes back to the PC at the next look.
static LEFT_OVER: AtomicBool = AtomicBool::new(false);

/// The running game and how long it has run.
pub fn game_now() -> Option<(String, Duration)> {
    let g = guard();
    Some((g.game.clone()?, g.game_since.map(|t| t.elapsed()).unwrap_or_default()))
}

fn guard() -> std::sync::MutexGuard<'static, VramGuardState> {
    GUARD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Starts the idle/game watchdog, once (the wake keys are `hotkeys`').
pub fn start(cfg: &JaiConfig, controls: Arc<AudioControls>) {
    static STARTED: AtomicBool = AtomicBool::new(false);
    guard().config = cfg.vram_guard.clone();
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let config = cfg.vram_guard.clone();
    if config.enabled {
        info!("[VRAM] Guard armed: his ears and voice leave the GPU after {} s idle.", config.idle_secs);
    }
    // (A voice on the card has nothing to stay for.)
    tokio::spawn(watchdog(controls, config, !(cfg!(windows) && cfg.tts_gpu)));
}

/// The morning warm-up: Sir's first word of each day is kept (minutes after midnight); ten
/// minutes before the usual one (the middle of the last week's) his engines load, once a day.
fn note_first_use() {
    static NOTED: Mutex<String> = Mutex::new(String::new());
    let now = chrono::Local::now();
    let day = now.format("%Y-%m-%d").to_string();
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    if *noted == day || crate::platform::hands_off() {
        return;
    }
    *noted = day.clone();
    if crate::kit::get("first_use", &day).is_none() {
        let _ = crate::kit::put("first_use", &day, &json!(now.hour() * 60 + now.minute()));
    }
}

/// The usual first minute of his day: the middle of the week before `today` (three days at least).
fn usual_first_use(days: &[(String, Value, String)], today: chrono::NaiveDate) -> Option<u32> {
    let mut minutes: Vec<u32> = days
        .iter()
        .filter_map(|(day, minute, _)| {
            let ago = (today - chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?).num_days();
            (1..=7).contains(&ago).then(|| minute.as_u64().map(|m| m as u32)).flatten()
        })
        .collect();
    minutes.sort_unstable();
    (minutes.len() >= 3).then(|| minutes[minutes.len() / 2])
}

/// Whether to load the model now: no word from him yet today, from ten minutes before his usual
/// first one until half an hour after it, once (the database is read once a minute at most).
fn morning_due() -> bool {
    static SEEN: Mutex<(String, u32)> = Mutex::new((String::new(), u32::MAX));
    let now = chrono::Local::now();
    let (day, minute) = (now.format("%Y-%m-%d").to_string(), now.hour() * 60 + now.minute());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.0 == day || seen.1 == minute {
        return false;
    }
    seen.1 = minute;
    let days = crate::kit::list("first_use");
    let due = !days.iter().any(|(d, _, _)| *d == day) && usual_first_use(&days, now.date_naive()).is_some_and(|usual| (usual.saturating_sub(10)..usual + 30).contains(&minute));
    if due {
        seen.0 = day;
    }
    due
}

/// Sir interacted with JAI (a spoken or typed turn): wakes him from standby.
pub fn touch() {
    note_first_use();
    let dormant = {
        let mut g = guard();
        let now = Instant::now();
        g.last_user_interaction = now;
        g.last_jai_activity = now;
        g.power == VramPowerState::ZeroVramDormant
    };
    if dormant {
        wake("conversation");
    } else {
        guard().power = VramPowerState::ActiveReady;
    }
}

pub fn is_dormant() -> bool {
    DORMANT.load(Ordering::Acquire)
}

pub fn flush_epoch() -> u64 {
    FLUSH_EPOCH.load(Ordering::Acquire)
}

/// Whether speech heard while dormant may reach Whisper.
pub fn voice_wake_allowed() -> bool {
    !is_dormant() || guard().config.dormant_voice_wake
}

pub fn report_stt(loaded: bool) {
    guard().stt_loaded = loaded;
    LEFT_OVER.store(true, Ordering::Release);
    if loaded {
        crate::startup_sequence::up(1);
    }
}

pub fn report_tts(loaded: bool) {
    guard().tts_loaded = loaded;
    LEFT_OVER.store(true, Ordering::Release);
    if loaded {
        crate::startup_sequence::up(2);
    }
}

/// What an audio worker should do with its engine on an idle tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerAction {
    Keep,
    /// Drop the engine (`Option` → `None`).
    Unload,
    /// Re-create the engine (JAI was woken).
    Reload,
}

/// `seen_epoch` is the worker's own copy of the flush counter; `retry_at` a back-off after a
/// failed re-load.
pub fn worker_action(loaded: bool, seen_epoch: &mut u64, last_job: Instant, retry_at: Option<Instant>) -> WorkerAction {
    let epoch = flush_epoch();
    let fresh_flush = epoch != *seen_epoch;
    *seen_epoch = epoch;
    let dormant = is_dormant() && !STAYS.load(Ordering::Acquire);
    if loaded && dormant && (fresh_flush || last_job.elapsed() >= DORMANT_LINGER) {
        WorkerAction::Unload
    } else if !loaded && !dormant && retry_at.is_none_or(|t| Instant::now() >= t) {
        WorkerAction::Reload
    } else {
        WorkerAction::Keep
    }
}

/// Carries out a worker action on an engine slot: `Unload` sets it to `None` (its `Drop` frees
/// every buffer), `Reload` re-creates it with `load`. True when the slot changed.
pub fn apply_worker_action<T>(slot: &mut Option<T>, action: WorkerAction, load: impl FnOnce() -> Option<T>) -> bool {
    match action {
        WorkerAction::Unload if slot.is_some() => {
            *slot = None;
            true
        }
        WorkerAction::Reload if slot.is_none() => {
            *slot = load();
            slot.is_some()
        }
        _ => false,
    }
}

/// A standby he fell into by himself, with no game about: nothing else asks for the card.
pub fn rests_alone() -> bool {
    is_dormant() && {
        let g = guard();
        g.by_himself && g.game.is_none()
    }
}

/// Evicts everything JAI holds on the GPU right now.
pub fn flush_all_vram_now() {
    flush_with_reason("requested by Sir");
}

pub fn flush_with_reason(reason: &str) {
    STAYS.store(false, Ordering::Release);
    stand_by(reason, false);
}

fn stand_by(reason: &str, by_himself: bool) {
    {
        let mut g = guard();
        g.by_himself = by_himself;
        g.power = VramPowerState::ZeroVramDormant;
        g.last_flush = Some((Instant::now(), reason.to_string()));
        g.flushes += 1;
    }
    // The STT/TTS workers drop their engines on their next idle tick (≤ 250 ms).
    DORMANT.store(true, Ordering::Release);
    FLUSH_EPOCH.fetch_add(1, Ordering::AcqRel);
    info!("[VRAM] Zero-VRAM standby ({reason}): Whisper and Kokoro leave the GPU{}.", if STAYS.load(Ordering::Acquire) { "; the small ear and the voice stay in memory" } else { "" });
    crate::gui::refresh();
}

/// Leaves standby: the workers re-load their engines.
pub fn wake(source: &str) {
    let was_dormant = {
        let mut g = guard();
        let now = Instant::now();
        g.last_user_interaction = now;
        g.last_jai_activity = now;
        let standby = std::mem::replace(&mut g.power, VramPowerState::ActiveReady) == VramPowerState::ZeroVramDormant;
        DORMANT.swap(false, Ordering::AcqRel) || standby
    };
    if was_dormant {
        info!("[VRAM] Waking from zero-VRAM standby ({source}): re-loading Whisper and Kokoro.");
    }
    crate::gui::refresh();
}

/// Where launchers install games: any program started from one of these folders is a game.
const GAME_FOLDERS: &[&str] = &[
    "\\steamapps\\common\\",
    "\\epic games\\",
    "\\epicgames\\",
    "\\games\\heroic\\",
    "\\xboxgames\\",
    "\\ea games\\",
    "\\ubisoft game launcher\\games\\",
    "\\riot games\\",
    "\\gog galaxy\\games\\",
    "\\gog games\\",
];
/// Programs in those folders that are no game (launchers, helpers, wallpapers, VR, tools).
const NOT_GAMES: &[&str] = &[
    "wallpaper", "steamvr", "vrserver", "vrmonitor", "vrcompositor", "vrdashboard", "launcher", "crashhandler", "crash_handler", "crashpad", "crashsender", "setup", "redist", "unins",
    "helper", "anticheat", "beservice", "riotclient", "leagueclient", "overlay", "lossless", "obs", "soundpad", "updater", "installer",
    "service", "cef", "report", "eosbootstrapper", "ue4prereq",
];

/// The game a process is, by its listed name or the folder it was started from: the install
/// folder's name where there is one ("Grand Theft Auto V"), else the program's ("Minecraft").
pub fn game_title(exe_path: &str, name: &str, listed: &[String]) -> Option<String> {
    let stem = name.to_ascii_lowercase();
    let stem = stem.trim_end_matches(".exe");
    if stem == "savagewind" {
        return Some("Savage Wind".into());
    }
    let path = exe_path.replace('/', "\\");
    let lower = path.to_ascii_lowercase();
    // (On Linux Roblox is Sober, whose process is named after a thread: "Main".)
    if matches!(stem, "sober" | "robloxplayerbeta") || lower.ends_with("\\bin\\sober") {
        return Some("Roblox".into());
    }
    // (`to_ascii_lowercase` keeps byte offsets, so a hit in `lower` cuts `path` at the same place.)
    let folder = GAME_FOLDERS
        .iter()
        .find_map(|f| lower.find(f).map(|at| at + f.len()))
        .and_then(|from| path[from..].split('\\').next().filter(|s| !s.is_empty() && from + s.len() < path.len()).map(str::to_string));
    let is_listed = listed.iter().any(|g| {
        let g = g.trim();
        let base = g.rsplit_once('.').filter(|(_, ext)| ext.eq_ignore_ascii_case("exe")).map_or(g, |(base, _)| base);
        base.eq_ignore_ascii_case(stem)
    });
    // (On Linux Minecraft's program is "java", run from its launcher's own runtime: jai.log
    // 2026-12-07, LabyMod's window read as Sir played.)
    let minecraft = stem == "java" && ["minecraft", "labymod", "lunarclient", "prismlauncher", "multimc", "modrinth"].iter().any(|l| lower.contains(l));
    // (Wallpaper Engine's or SteamVR's own folder holds no game, whatever its programs are called.)
    if !is_listed && !minecraft && (folder.as_deref().is_none_or(|f| crate::kit_games::not_a_game(&f.replace('_', " "))) || NOT_GAMES.iter().any(|n| stem.contains(n))) {
        return None;
    }
    Some(folder.unwrap_or_else(|| match stem {
        "javaw" | "java" | "minecraft.windows" => "Minecraft".to_string(),
        _ => name.trim_end_matches(".exe").trim_end_matches(".EXE").to_string(),
    }))
}

/// The tool that builds a mod, by a word of its command: it runs on the Java of Sir's launcher,
/// too. (2026-12-27: Gradle's daemon on LabyMod's Java was "Minecraft" to him for as long as it
/// stood ready, and beside a game Sir's hands had no say.)
fn builds(arg: &str) -> bool {
    ["org.gradle.", "worker.org.gradle.", "org.jetbrains.kotlin.daemon.", "org.codehaus.plexus.classworlds."].iter().any(|tool| arg.starts_with(tool)) || arg.ends_with("gradle-wrapper.jar")
}

/// Whether process `pid` is Java that builds. (Asked of Java alone: elsewhere than on Linux a
/// command takes a look of its own.)
#[cfg(not(target_os = "linux"))]
fn is_a_build(pid: u32) -> bool {
    let (mut sys, pid) = (sysinfo::System::new(), sysinfo::Pid::from_u32(pid));
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), ProcessRefreshKind::new().with_cmd(sysinfo::UpdateKind::Always));
    sys.process(pid).is_some_and(|java| java.cmd().iter().any(|arg| builds(&arg.to_string_lossy())))
}

#[cfg(not(target_os = "linux"))]
type GameScan = sysinfo::System;

/// The running game, if any: a listed program or one started from a game folder.
#[cfg(not(target_os = "linux"))]
fn detect_game(sys: &mut GameScan, games: &[String]) -> Option<String> {
    let kind = ProcessRefreshKind::new().with_exe(sysinfo::UpdateKind::OnlyIfNotSet);
    sys.refresh_processes_specifics(ProcessesToUpdate::All, if cfg!(unix) { kind.with_cmd(sysinfo::UpdateKind::OnlyIfNotSet) } else { kind });
    sys.processes().values().find_map(|p| {
        let path = p.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
        let name = p.name().to_string_lossy();
        let game = game_title(&path, &name, games);
        if game.is_some() && name.eq_ignore_ascii_case("java.exe") && is_a_build(p.pid().as_u32()) {
            return None;
        }
        game.or_else(|| {
            let cmd = p.cmd().first()?.to_string_lossy().into_owned();
            game_title(&cmd, wine_program(&cmd)?, games)
        })
    })
}

// On Linux sysinfo also visits every thread. Recheck the game we found first, and
// only walk the process leaders when it exits. Never trust a reused pid by itself.
#[cfg(target_os = "linux")]
type GameScan = Option<u32>;

/// The game process `pid` is, if it is one.
#[cfg(target_os = "linux")]
fn game_of(pid: u32, games: &[String]) -> Option<String> {
    let dir = std::path::PathBuf::from(format!("/proc/{pid}"));
    let name = std::fs::read_to_string(dir.join("comm")).ok()?;
    let exe = std::fs::read_link(dir.join("exe")).unwrap_or_default();
    if name.trim() == "java" && std::fs::read(dir.join("cmdline")).is_ok_and(|args| args.split(|&b| b == 0).any(|arg| builds(&String::from_utf8_lossy(arg)))) {
        return None;
    }
    game_title(&exe.to_string_lossy(), name.trim(), games).or_else(|| {
        let program = exe.file_name().unwrap_or_default().to_string_lossy();
        if !program.is_empty() && !program.starts_with("wine") && program != "java" && !program.ends_with(".exe") {
            return None;
        }
        let args = std::fs::read(dir.join("cmdline")).ok()?;
        linux_command(&program, &args, games)
    })
}

#[cfg(windows)]
fn game_of(pid: u32, games: &[String]) -> Option<String> {
    let path = crate::win32::process_path(pid)?;
    let name = path.rsplit('\\').next().unwrap_or_default();
    game_title(&path, name, games).filter(|_| !name.eq_ignore_ascii_case("java.exe") || !is_a_build(pid))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn game_of(_: u32, _: &[String]) -> Option<String> {
    None
}

/// The game process `pid` (a window's) belongs to.
pub fn game_of_process(pid: u32) -> Option<String> {
    let games = guard().config.game_processes.clone();
    game_of(pid, &games)
}

/// Whether process `pid` is a game's.
pub fn is_game_process(pid: u32) -> bool {
    game_of_process(pid).is_some()
}

#[cfg(target_os = "linux")]
fn detect_game(last: &mut GameScan, games: &[String]) -> Option<String> {
    let check = |pid| Some((pid, game_of(pid, games)?));
    let (pid, title) = last.take().and_then(check).or_else(|| {
        std::fs::read_dir("/proc").ok()?.flatten().filter_map(|entry| entry.file_name().to_str()?.parse::<u32>().ok()).find_map(check)
    })?;
    *last = Some(pid);
    Some(title)
}

#[cfg(any(target_os = "linux", test))]
fn linux_command(program: &str, args: &[u8], games: &[String]) -> Option<String> {
    let mut args = args.split(|&b| b == 0);
    let cmd = String::from_utf8_lossy(args.next()?);
    // Sandboxed launchers can expose argv while /proc/<pid>/exe is unreadable.
    let java = program == "java" || (program.is_empty() && cmd.rsplit('/').next() == Some("java"));
    if java && args.any(|arg| arg == b"net.minecraft.client.main.Main") {
        return Some("Minecraft".into());
    }
    game_title(&cmd, wine_program(&cmd)?, games)
}

/// The Windows program a Wine or Proton process runs, from its command's first word: Linux
/// shows only the loader for it, named after a thread (2026-12-08: Fortnite was "GameThread",
/// its program unreadable, so it counted as no game and the workshop could take the card).
fn wine_program(cmd: &str) -> Option<&str> {
    cmd.rsplit(['\\', '/']).next().filter(|name| name.to_ascii_lowercase().ends_with(".exe"))
}

/// Once a second: notes when JAI speaks; every `poll_secs`: the game and idle checks.
/// Input idle this long is "away" (the PC locked, a walk to the kitchen).
const AWAY_SECS: u64 = 300;

/// (away now, back this moment): away once input rests `AWAY_SECS`, back when the idle time
/// falls again (input came).
fn came_back(away: bool, last_idle: u64, idle: u64) -> (bool, bool) {
    match (away, idle >= AWAY_SECS) {
        (_, true) => (true, false),
        (true, false) => (false, idle < last_idle),
        (false, false) => (false, false),
    }
}

async fn watchdog(controls: Arc<AudioControls>, config: VramGuardConfig, may_stay: bool) {
    let mut sys = GameScan::default();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let poll = config.poll_secs.max(1);
    // The first tick looks at once.
    let mut n: u64 = poll - 1;
    let (mut away, mut last_idle, mut give_at, mut waited) = (false, 0u64, 0, None);
    loop {
        tick.tick().await;
        n += 1;
        let busy = controls.is_speaking.load(Ordering::Acquire) || controls.turn_active.load(Ordering::Acquire);
        if busy {
            guard().last_jai_activity = Instant::now();
        }
        if !n.is_multiple_of(poll) {
            continue;
        }
        let games = config.game_processes.clone();
        let (found, back) = tokio::task::spawn_blocking(move || (detect_game(&mut sys, &games), sys)).await.unwrap_or_default();
        sys = back;
        let (decision, changed) = {
            let mut g = guard();
            let mut changed = None;
            if g.game != found {
                match (&g.game, &found) {
                    (_, Some(game)) => info!("[GAME] Game detected: {game}"),
                    (Some(game), None) => info!("[GAME] Game closed: {game}"),
                    _ => {}
                }
                g.game_since = found.as_ref().map(|_| Instant::now());
                changed = Some((g.game.take(), found.clone()));
                g.game = found.clone();
            }
            let decision = if !g.config.enabled || g.power == VramPowerState::ZeroVramDormant || busy {
                None
            } else if g.last_user_interaction.elapsed() >= Duration::from_secs(g.config.idle_secs) {
                Some(format!("{} s idle", g.config.idle_secs))
            } else {
                let left = g.seconds_to_clear().unwrap_or(0);
                g.power = VramPowerState::IdleCountdown(Instant::now() + Duration::from_secs(left));
                None
            };
            (decision, changed)
        };
        if decision.is_some() || (is_dormant() && guard().by_himself) {
            let stays = STAYS.load(Ordering::Acquire);
            STAYS.store(stays_on(stays, may_stay && room(stays, found.is_some(), free_memory()), found.is_some(), poll as u32, &mut waited), Ordering::Release);
        } else {
            waited = None;
        }
        // What he has freed goes back to the PC: once his models have come or gone (a gigabyte lay
        // about in standby, 2026-12-28), every ten minutes besides, and as a game begins.
        if (!busy && (LEFT_OVER.swap(false, Ordering::AcqRel) || n >= give_at)) || matches!(changed, Some((_, Some(_)))) {
            give_at = n + 600;
            tokio::task::spawn_blocking(give_memory_back);
        }
        if let Some((was, now)) = changed {
            crate::kit_games::on_change(was, now);
        }
        crate::kit_games::poll();
        if is_dormant() && !crate::platform::in_test_session() && morning_due() {
            wake("the morning warm-up");
        }
        // Back at the PC after a while away (an unlock, a hand on the mouse): his ears and voice
        // load while he sits down, not when he first speaks.
        let idle = crate::platform::idle_seconds().unwrap_or(0);
        let back;
        (away, back) = came_back(away, last_idle, idle);
        last_idle = idle;
        if back && is_dormant() && !crate::platform::in_test_session() {
            wake("Sir is back at the PC");
        }
        if let Some(reason) = decision {
            stand_by(&reason, true);
        }
    }
}

/// The memory the PC has free (bytes).
pub(crate) fn free_memory() -> u64 {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    system.available_memory()
}

/// Hands the memory J.A.I. has freed back to the PC: glibc keeps it for what he may ask for next.
/// (Windows takes it back by itself.)
fn give_memory_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        let started = Instant::now();
        // SAFETY: glibc's own call, with its own locks, from any thread.
        unsafe { libc::malloc_trim(0) };
        tracing::debug!("[MEM] Freed memory handed back in {} ms", started.elapsed().as_millis());
    }
}

/// The HUD header badge: (text, hover detail, dormant).
pub fn badge() -> (String, String, bool) {
    let g = guard();
    let wake = crate::hotkeys::first(crate::hotkeys::Act::Wake).map(|key| format!("CLICK OR PRESS {} TO WAKE", key.to_uppercase())).unwrap_or_else(|| "CLICK TO WAKE".into());
    let parts = format!(
        "Whisper {} · Kokoro {} · language model on the processor{}",
        if g.stt_loaded { "loaded" } else { "unloaded" },
        if g.tts_loaded { "loaded" } else { "unloaded" },
        g.game.as_ref().map(|game| format!(" · game: {game}")).unwrap_or_default()
    );
    match g.power {
        VramPowerState::ZeroVramDormant => {
            let why = g.last_flush.as_ref().map(|(at, why)| format!("\nCleared {} s ago ({why}).", at.elapsed().as_secs())).unwrap_or_default();
            (format!("VRAM: 0 MB (STANDBY — {wake})"), format!("{parts}{why}"), true)
        }
        _ => {
            let left = g.seconds_to_clear().map(|s| format!(" (AUTO-CLEAR IN {s}s)")).unwrap_or_default();
            (format!("VRAM: ACTIVE{left}"), format!("{parts}\nClick to clear the GPU now."), false)
        }
    }
}

/// A spoken/LLM summary of the guard.
pub fn status_line() -> String {
    let g = guard();
    let state = match g.power {
        VramPowerState::ActiveReady => "active".to_string(),
        VramPowerState::IdleCountdown(_) => format!("active, auto-clear in {} s", g.seconds_to_clear().unwrap_or(0)),
        VramPowerState::ZeroVramDormant => "zero-VRAM standby".to_string(),
    };
    format!(
        "VRAM guard: {state}. The language model answers on the processor and holds no VRAM. Whisper {}, Kokoro {}.{} {} evictions so far.",
        if g.stt_loaded { "loaded" } else { "unloaded" },
        if g.tts_loaded { "loaded" } else { "unloaded" },
        g.game.as_ref().map(|game| format!(" Game running: {game}.")).unwrap_or_default(),
        g.flushes
    )
}

pub fn is_tool(name: &str) -> bool {
    name == "manage_vram"
}

pub fn definitions() -> Vec<Value> {
    vec![json!({"type": "function", "function": {
        "name": "manage_vram",
        "description": "Zero-VRAM standby: 'flush' takes Whisper and Kokoro off the GPU right now (0 MB; the language model is never on it), 'wake' loads them again, 'status' reports what is resident and whether a game runs.",
        "parameters": {"type": "object", "properties": {
            "action": {"type": "string", "enum": ["status", "flush", "wake"]}
        }, "required": ["action"]}
    }})]
}

pub fn run_tool(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("status") {
        "flush" | "clear" | "free" | "sleep" | "hibernate" => {
            flush_all_vram_now();
            let wake = crate::hotkeys::first(crate::hotkeys::Act::Wake).map(|key| format!("Press {key}, click")).unwrap_or_else(|| "Click".into());
            Ok(format!("GPU cleared: Whisper and Kokoro are unloaded (0 MB VRAM). {wake} or talk to me to wake me."))
        }
        "wake" | "load" | "activate" => {
            wake("tool");
            Ok("Waking up: Whisper and Kokoro are loading.".into())
        }
        _ => Ok(status_line()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_is_back_when_input_comes_after_a_while_away() {
        // At the PC all along: never "back".
        assert_eq!(came_back(false, 3, 8), (false, false));
        assert_eq!(came_back(false, 8, 1), (false, false));
        // Five minutes without input: away; the hand on the mouse: back, once.
        assert_eq!(came_back(false, 299, 300), (true, false));
        assert_eq!(came_back(true, 300, 1800), (true, false));
        assert_eq!(came_back(true, 1800, 2), (false, true));
        assert_eq!(came_back(false, 2, 0), (false, false));
    }

    /// Repro 2026-11-03: every turn after a pause hit cold engines (idle eviction 90 s), and
    /// BatmanAK.exe filled the GPU without counting as a game.
    #[test]
    fn his_engines_stay_resident_for_30_minutes_and_batman_is_a_game() {
        let cfg = JaiConfig::default();
        assert!(cfg.vram_guard.idle_secs >= 1800, "idle eviction after {} s", cfg.vram_guard.idle_secs);
        assert!(cfg.vram_guard.game_processes.iter().any(|g| g.eq_ignore_ascii_case("BatmanAK.exe")));
    }

    #[test]
    fn the_morning_warm_up_knows_his_usual_first_word() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 16).unwrap();
        let day = |d: u32, minute: u32| (format!("2026-11-{d:02}"), json!(minute), String::new());
        // Today and anything older than a week don't count; the middle of the rest does.
        let days = [day(16, 300), day(15, 450), day(14, 460), day(13, 455), day(2, 100)];
        assert_eq!(usual_first_use(&days, today), Some(455));
        assert_eq!(usual_first_use(&days[..3], today), None, "two days are no habit");
    }

    /// Counts drops: the engine's buffers are freed the moment the slot becomes `None`.
    struct Probe(Arc<std::sync::atomic::AtomicUsize>);
    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.fetch_add(1, Ordering::SeqCst);
        }
    }

    #[test]
    fn flush_and_wake_cycle_drops_and_reloads_the_engines() {
        // The only test that touches the global guard.
        let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let mut stt: Option<Probe> = Some(Probe(Arc::clone(&drops)));
        let mut tts: Option<Probe> = Some(Probe(Arc::clone(&drops)));
        let (mut stt_epoch, mut tts_epoch) = (flush_epoch(), flush_epoch());
        let recent = Instant::now();
        assert_eq!(worker_action(true, &mut stt_epoch, recent, None), WorkerAction::Keep, "awake: engines stay");

        flush_with_reason("test");
        assert!(is_dormant());
        assert_eq!(guard().power, VramPowerState::ZeroVramDormant);
        assert!(badge().0.starts_with("VRAM: 0 MB (STANDBY"));
        // A fresh flush unloads at once, even right after a job.
        let a = worker_action(stt.is_some(), &mut stt_epoch, recent, None);
        let b = worker_action(tts.is_some(), &mut tts_epoch, recent, None);
        assert_eq!((a, b), (WorkerAction::Unload, WorkerAction::Unload));
        assert!(apply_worker_action(&mut stt, a, || None));
        assert!(apply_worker_action(&mut tts, b, || None));
        assert!(stt.is_none() && tts.is_none());
        assert_eq!(drops.load(Ordering::SeqCst), 2, "both engines were dropped");
        // Dormant and unloaded: nothing reloads on its own.
        assert_eq!(worker_action(false, &mut stt_epoch, recent, None), WorkerAction::Keep);

        wake("test");
        assert!(!is_dormant());
        assert_eq!(guard().power, VramPowerState::ActiveReady);
        let a = worker_action(stt.is_some(), &mut stt_epoch, recent, None);
        assert_eq!(a, WorkerAction::Reload);
        assert!(apply_worker_action(&mut stt, a, || Some(Probe(Arc::clone(&drops)))));
        assert!(stt.is_some());
        // A failed reload waits for its back-off.
        let later = Some(Instant::now() + RELOAD_BACKOFF);
        assert_eq!(worker_action(false, &mut tts_epoch, recent, later), WorkerAction::Keep);
        assert!(badge().0.starts_with("VRAM: ACTIVE"));

        // Beside a game he leaves its memory sooner than without one.
        let gb = |n: u64| n << 30;
        assert_eq!([(false, true, gb(9)), (false, true, gb(7)), (true, true, gb(6)), (true, true, gb(4)), (true, false, gb(4)), (true, false, gb(3))].map(|(stays, game, free)| room(stays, game, free)), [true, false, true, false, true, false]);
        // They stay at once, go at once, and come back after ten calm minutes.
        let mut waited = None;
        assert!(stays_on(false, true, true, 5, &mut waited) && stays_on(true, true, true, 5, &mut waited) && !stays_on(true, false, true, 5, &mut waited));
        assert!(!(0..60).any(|_| stays_on(false, true, true, 5, &mut waited)) && !stays_on(false, false, true, 5, &mut waited), "short again: from the start");
        assert!(!(0..120).any(|_| stays_on(false, true, true, 5, &mut waited)) && stays_on(false, true, true, 5, &mut waited));
        assert!(!stays_on(true, false, true, 5, &mut waited) && stays_on(false, true, false, 5, &mut waited), "without a game nothing waits");
        // A standby of his own with memory to spare: what is loaded stays, and what was sent away
        // comes back. One that Sir asks for frees all of it, also after the other.
        STAYS.store(true, Ordering::Release);
        stand_by("test", true);
        assert!(is_dormant());
        assert_eq!(worker_action(true, &mut stt_epoch, recent, None), WorkerAction::Keep);
        assert_eq!(worker_action(false, &mut stt_epoch, recent, None), WorkerAction::Reload);
        flush_with_reason("test");
        assert_eq!(worker_action(true, &mut stt_epoch, recent, None), WorkerAction::Unload);
        wake("test");
    }

    #[test]
    fn countdown_is_the_idle_window() {
        let mut s = VramGuardState::new();
        assert_eq!(s.seconds_to_clear(), Some(RESIDENT_SECS));
        s.power = VramPowerState::ZeroVramDormant;
        assert_eq!(s.seconds_to_clear(), None);
    }

    /// 2026-11-15: only ten exes counted as games; any program started from a launcher's game
    /// folder does now, and launchers, wallpapers and helpers there do not.
    #[test]
    fn games_are_found_by_name_or_folder() {
        let listed: Vec<String> = VramGuardConfig::default().game_processes;
        let t = |path: &str, name: &str| game_title(path, name, &listed);
        assert_eq!(t(r"D:\SteamLibrary\steamapps\common\Grand Theft Auto V\GTA5.exe", "GTA5.exe").as_deref(), Some("Grand Theft Auto V"));
        assert_eq!(t(r"C:\Program Files\Epic Games\BatmanArkhamKnight\Binaries\Win64\BatmanAK.exe", "BatmanAK.exe").as_deref(), Some("BatmanArkhamKnight"));
        assert_eq!(t(r"C:\XboxGames\Forza Horizon 5\Content\ForzaHorizon5.exe", "ForzaHorizon5.exe").as_deref(), Some("Forza Horizon 5"));
        assert_eq!(t(r"C:\Users\max\AppData\Roaming\.minecraft\runtime\java-runtime-gamma\bin\javaw.exe", "javaw.exe").as_deref(), Some("Minecraft"));
        assert_eq!(t("", "GTA5.exe").as_deref(), Some("GTA5"), "listed, path unreadable");
        // On Linux Minecraft is "java" from its launcher's runtime; another Java program is no game.
        assert_eq!(t("/home/max/.local/share/LabyMod/runtime/java-runtime-epsilon/bin/java", "java").as_deref(), Some("Minecraft"));
        assert_eq!(t("/usr/lib/jvm/java-21-openjdk/bin/java", "java"), None);
        // What builds a mod runs on the same Java.
        for arg in ["org.gradle.launcher.daemon.bootstrap.GradleDaemon", "worker.org.gradle.process.internal.worker.GradleWorkerMain", "org.gradle.wrapper.GradleWrapperMain", "/home/max/mod/gradle/wrapper/gradle-wrapper.jar"] {
            assert!(builds(arg), "{arg}");
        }
        for arg in ["net.minecraft.client.main.Main", "cpw.mods.bootstraplauncher.BootstrapLauncher", "-Dorg.gradle.appname=gradlew", "/home/max/.gradle/caches/neoforge-21.1.jar"] {
            assert!(!builds(arg), "{arg}");
        }
        assert_eq!(t("/opt/games/savagewind", "savagewind").as_deref(), Some("Savage Wind"));
        assert_eq!(t("", "SavageWind.EXE").as_deref(), Some("Savage Wind"));
        assert_eq!(t("", "savagewind-launcher"), None);
        assert_eq!(t("/app/bin/sober", "Main").as_deref(), Some("Roblox"));
        assert_eq!(t(r"C:\Users\max\AppData\Local\Roblox\Versions\version-1\RobloxPlayerBeta.exe", "RobloxPlayerBeta.exe").as_deref(), Some("Roblox"));
        assert_eq!(t("/usr/bin/bwrap", "bwrap"), None);
        assert_eq!(linux_command("java", b"java\0-Xmx4G\0net.minecraft.client.main.Main\0--demo", &listed).as_deref(), Some("Minecraft"));
        let hidden = b"/runtime/bin/java\0-cp\0client.jar\0net.minecraft.client.main.Main\0--demo";
        assert_eq!(linux_command("", hidden, &listed).as_deref(), Some("Minecraft"));
        assert_eq!(linux_command("", b"java\0-jar\0minecraft-tools.jar", &listed), None);
        assert_eq!(linux_command("", b"echo\0net.minecraft.client.main.Main", &listed), None);
        assert_eq!(linux_command("echo", hidden, &listed), None);
        assert_eq!(linux_command("java", b"java\0-jar\0minecraft-tools.jar", &listed), None);
        // Under Wine or Proton the program is only in the command; the process is a thread's name.
        let wine = r"Z:\run\media\max\Data\EpicGames\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe";
        assert_eq!(t("", "GameThread"), None);
        assert_eq!(wine_program(wine).and_then(|name| t(wine, name)).as_deref(), Some("Fortnite"));
        assert_eq!(linux_command("wine64", format!("{wine}\0-something").as_bytes(), &listed).as_deref(), Some("Fortnite"));
        assert_eq!(t(r"Z:\home\max\Games\Heroic\Hades\Hades.exe", "Hades.exe").as_deref(), Some("Hades"));
        assert_eq!(wine_program(r"C:\windows\system32\explorer.exe").and_then(|name| t(r"C:\windows\system32\explorer.exe", name)), None);
        assert_eq!(wine_program("/usr/bin/kwin_wayland"), None);
        assert_eq!(t("/home/max/.config/heroic/tools/wine/bin/wineserver", "wineserver"), None);
        // Not games: Wallpaper Engine lives under steamapps too; launchers, helpers, Steam itself.
        assert_eq!(t(r"C:\Program Files (x86)\Steam\steamapps\common\wallpaper_engine\wallpaper64.exe", "wallpaper64.exe"), None);
        // (jai.log 2026-11-20: Wallpaper Engine's own window, bin\ui32.exe, counted as a game.)
        assert_eq!(t(r"C:\Program Files (x86)\Steam\steamapps\common\wallpaper_engine\bin\ui32.exe", "ui32.exe"), None);
        assert_eq!(t(r"D:\SteamLibrary\steamapps\common\SteamVR\tools\lighthouse\bin\win64\lighthouse_console.exe", "lighthouse_console.exe"), None);
        // (A crash reporter is no game; a game with "crash" in its name is.)
        assert_eq!(t(r"D:\SteamLibrary\steamapps\common\Crash Bandicoot N. Sane Trilogy\CrashBandicootNSaneTrilogy.exe", "CrashBandicootNSaneTrilogy.exe").as_deref(), Some("Crash Bandicoot N. Sane Trilogy"));
        assert_eq!(t(r"D:\SteamLibrary\steamapps\common\Grand Theft Auto V\UnityCrashHandler64.exe", "UnityCrashHandler64.exe"), None);
        assert_eq!(t(r"D:\SteamLibrary\steamapps\common\Grand Theft Auto V\crashpad_handler.exe", "crashpad_handler.exe"), None);
        assert_eq!(t(r"C:\Program Files (x86)\Steam\steamapps\common\SteamVR\bin\win64\vrserver.exe", "vrserver.exe"), None);
        // (jai.log 2026-12-11: starting Steam counted as a game, by the runtime it brings on Linux.)
        assert_eq!(t("/home/max/.local/share/Steam/steamapps/common/SteamLinuxRuntime_4/pressure-vessel/bin/pv-bwrap", "pv-bwrap"), None);
        assert_eq!(t(r"C:\Program Files\Epic Games\Launcher\Portal\Binaries\Win64\EpicGamesLauncher.exe", "EpicGamesLauncher.exe"), None);
        assert_eq!(t(r"C:\Riot Games\Riot Client\RiotClientServices.exe", "RiotClientServices.exe"), None);
        assert_eq!(t(r"C:\Program Files (x86)\Steam\steam.exe", "steam.exe"), None);
        assert_eq!(t(r"C:\Program Files\Mozilla Firefox\firefox.exe", "firefox.exe"), None);
        // A file directly in a game folder is no install folder of its own.
        assert_eq!(t(r"D:\SteamLibrary\steamapps\common\readme.exe", "readme.exe"), None);
    }
}
