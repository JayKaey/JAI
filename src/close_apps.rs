//! Closing Sir's programs at once (2026-12-19): "close all my apps", "close everything except
//! Discord and Spotify", "close all but a few random ones", "clear my screen", "… including the
//! background stuff". Only programs with a window of their own on the taskbar, unless he asks
//! for the background too; never the system, his sound, lights and decks, a graphics helper,
//! an updater or J.A.I. himself. Each window is asked to close as its close button would; only
//! `force` ends what stays.

use crate::pattern::Regex;
use serde_json::{json, Value};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

pub const TOOL: &str = "close_applications";

/// Never closed, in either mode, whatever was said (a part of a process name, lower case): the
/// desktop and the session, his sound, his lights, decks, mice and keyboards, the graphics
/// drivers' helpers and every updater. (The system's own are `apps::PROTECTED`.)
const KEEP_RUNNING: &[&str] = &[
    "plasmashell", "kwin", "krunner", "ksmserver", "kded", "kglobalaccel", "kwallet", "polkit", "xdg-desktop-portal", "kactivitymanager", "powerdevil", "baloo", "xembedsniproxy",
    "gmenudbusmenuproxy", "kdeconnect", "shellexperiencehost", "startmenuexperiencehost", "searchhost", "textinputhost", "lockapp", "securityhealth", "msmpeng", "smartscreen", "audiodg",
    "nm-applet", "networkmanager", "blueman", "bluetooth", "fcitx", "ibus", "xwaylandvideobridge", "kmix",
    "pipewire", "wireplumber", "pulseaudio", "easyeffects", "jackd", "voicemeeter", "nahimic", "rtkaud", "realtek", "wavelink", "goxlr", "openxlr",
    "signalrgb", "openrgb", "icue", "corsair", "lghub", "logioptions", "razer", "synapse", "armoury", "steelseries", "streamdeck", "elgato", "opendeck", "ckb-next", "ratbag", "solaar",
    "nvcontainer", "nvidia", "nvdisplay", "radeonsoftware", "amdrsserv", "amdow", "igfx", "afterburner", "rtss",
    "update",
];

/// Whether `process` is never his to close.
fn kept_running(process: &str) -> bool {
    // (Linux cuts a process's own name at 15 letters: "xdg-desktop-por".)
    crate::apps::PROTECTED.contains(&process) || KEEP_RUNNING.iter().any(|k| process.contains(k) || (process.len() == 15 && k.starts_with(process)))
}

/// One open program.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Open {
    /// Its process, lower case, without ".exe" ("chrome", "discord", "javaw").
    pub process: String,
    /// What Sir calls it ("Chrome", "Minecraft").
    pub name: String,
    /// Its windows' titles.
    pub titles: Vec<String>,
    /// The program Sir works in.
    pub front: bool,
    /// The game that runs, whatever it is called.
    pub game: bool,
    /// Its processes.
    pub pids: Vec<u32>,
    /// Its windows as the desktop knows them (KWin's uuid; the window handle on Windows).
    pub windows: Vec<String>,
}

/// What a program is called: its name among the apps he knows, else the desktop's (KWin's
/// "org.kde.dolphin" is Dolphin), else its process. Java with Minecraft's window is Minecraft.
fn name_of(process: &str, desktop_id: &str, title: &str) -> String {
    if process.starts_with("java") && title.to_lowercase().contains("minecraft") {
        return "Minecraft".into();
    }
    // (On Linux the file manager and the editor are Dolphin and Kate, not Windows' names for them.)
    let by_windows_name = |id: &str| !cfg!(windows) && ["explorer", "notepad"].contains(&id);
    if let Some(spec) = crate::apps::APPS.iter().find(|s| s.processes.contains(&process)).filter(|s| !by_windows_name(s.id)) {
        return spec.display.to_string();
    }
    let word = desktop_id.rsplit('.').next().filter(|w| !w.is_empty()).unwrap_or(process);
    let mut chars = word.chars();
    crate::appindex::spelt(word).unwrap_or_else(|| chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default())
}

/// Adds one window to the programs found so far.
fn add(out: &mut Vec<Open>, process: String, desktop_id: &str, title: String, pid: u32, window: String, front: bool) {
    match out.iter_mut().find(|o| o.process == process) {
        Some(o) => {
            if o.name != "Minecraft" && name_of(&process, desktop_id, &title) == "Minecraft" {
                o.name = "Minecraft".into();
            }
            o.front |= front;
            if !o.pids.contains(&pid) {
                o.pids.push(pid);
            }
            o.titles.push(title);
            o.windows.push(window);
        }
        None => out.push(Open { name: name_of(&process, desktop_id, &title), process, titles: vec![title], front, pids: vec![pid], windows: vec![window], ..Default::default() }),
    }
}

/// The programs open on the desktop now, his own and the desktop's never among them.
fn open_now() -> Vec<Open> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        let front = crate::win32::user_window().map(|w| w.hwnd);
        for w in crate::win32::app_windows() {
            if crate::win32::is_jai_window(&w) || matches!(w.class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
                continue;
            }
            let process = w.process.to_lowercase().trim_end_matches(".exe").to_string();
            // (File Explorer's own windows are folders; the rest of explorer is the desktop.)
            if (process == "explorer" && w.class != "CabinetWClass") || (process != "explorer" && kept_running(&process)) {
                continue;
            }
            add(&mut out, process, "", w.title, w.pid, w.hwnd.to_string(), Some(w.hwnd) == front);
        }
    }
    #[cfg(not(windows))]
    {
        let own = std::process::id();
        let shown: Vec<(String, crate::plasma::Window)> = crate::plasma::windows()
            .into_iter()
            .filter(|w| w.pid != own && !w.is(crate::plasma::state::SKIP_TASKBAR) && !w.title.trim().is_empty())
            .map(|w| (w.program().to_lowercase(), w))
            .filter(|(process, _)| !process.is_empty() && !kept_running(process))
            .collect();
        // (The one in front, else the topmost, as on Windows: while Sir types to him, his own is in front.)
        let front = shown.iter().find(|(_, w)| w.is(crate::plasma::state::ACTIVE)).or(shown.first()).map(|(_, w)| w.uuid.clone());
        for (process, w) in shown {
            let at_front = front.as_deref() == Some(w.uuid.as_str());
            add(&mut out, process, &w.app_id, w.title, w.pid, w.uuid, at_front);
        }
    }
    out
}

/// The words that stand for a kind of program, and the programs of that kind.
const KINDS: &[(&[&str], &[&str])] = &[
    (&["browser", "browsers", "web browser", "internet", "browser windows"], &["chrome", "msedge", "firefox", "brave", "opera", "zen", "zen-bin", "vivaldi", "librewolf", "chromium", "floorp", "waterfox", "arc", "thorium"]),
    (&["music", "musik", "music player", "player", "songs"], &["sonora", "spotify", "musicbee", "foobar2000", "vlc", "elisa", "strawberry", "rhythmbox", "tidal", "deezer", "itunes", "applemusic"]),
    (&["code", "editor", "code editor", "ide", "coding"], &["code", "code-oss", "codium", "cursor", "idea64", "idea", "rustrover64", "rustrover", "clion64", "clion", "pycharm64", "pycharm", "webstorm64", "webstorm", "sublime_text", "notepad++", "zed", "kate", "devenv"]),
    (&["terminal", "terminals", "console", "shell", "command line"], &["windowsterminal", "wt", "powershell", "pwsh", "cmd", "openconsole", "konsole", "kitty", "alacritty", "wezterm-gui", "foot", "ghostty", "gnome-terminal-", "xterm"]),
    (&["chat", "messenger", "messages"], &["discord", "vesktop", "whatsapp", "telegram", "telegram-desktop", "signal", "signal-desktop", "teams", "ms-teams", "slack", "element"]),
    (&["files", "file manager", "file explorer", "folders", "dateien", "ordner"], &["explorer", "dolphin", "nautilus", "thunar", "nemo"]),
    (&["mail", "email", "e mail", "emails"], &["thunderbird", "betterbird", "outlook", "olk", "kmail", "evolution"]),
];

/// "This one", "what I'm using", "dieses": the program in front.
static FRONT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:this|that|current|active|focused|front)(?: one| app| program| window)?$|^(?:one|what|app|program|window) (?:im|i am) (?:using|on|in|working (?:in|on|with)|looking at)(?: right)?$|^(?:dieses?|diese|das hier|das da|das aktuelle|das was ich (?:gerade )?(?:benutze|nutze))$").expect("front pattern")
});


/// The program Sir works in.
pub async fn in_front() -> Option<String> {
    crate::aside::off_the_window(open_now).await.ok()?.into_iter().find(|o| o.front).map(|o| o.name)
}

/// "Which programs are open?": each with a window, the one he works in first. `on`: only what
/// stands on that monitor of his.
pub async fn told_open(on: Option<&Value>) -> Result<String, String> {
    let monitors = crate::monitors::list();
    let place = match on {
        Some(on) => Some(crate::monitors::resolve(on, crate::wallpaper::monitor_in_use(&monitors).map(|m| m.index), &monitors).ok_or("I don't see that monitor, Sir.")?),
        None => None,
    };
    let open = crate::aside::off_the_window(move || {
        let mut open = open_now();
        if let Some(place) = place {
            let there = crate::aside::standing_on(&monitors, place);
            open.iter_mut().for_each(|o| o.windows.retain(|id| there.contains(id)));
            open.retain(|o| !o.windows.is_empty());
        }
        open.sort_by_key(|o| !o.front);
        open
    })
    .await?;
    Ok(tell_open(&open, place))
}

fn tell_open(open: &[Open], place: Option<usize>) -> String {
    let on = place.map(|n| format!(" on Monitor {n}")).unwrap_or_default();
    let named: Vec<String> = open.iter().map(|o| if o.windows.len() > 1 { format!("{} with {} windows", o.name, o.windows.len()) } else { o.name.clone() }).collect();
    match named.as_slice() {
        [] => format!("No program has a window open{on}, Sir."),
        [one] => format!("Only {one}{on}, Sir."),
        _ => format!("{} programs{on}, Sir: {}.", named.len(), list(&named)),
    }
}

/// Whether `o` is what Sir called `said` (already normalised: `apps::normalize`).
fn is_called(o: &Open, said: &str) -> bool {
    if said.is_empty() {
        return false;
    }
    if FRONT.is_match(said) {
        return o.front;
    }
    if crate::winctl::the_game(said) {
        return o.game;
    }
    if let Some((_, programs)) = KINDS.iter().find(|(words, _)| words.contains(&said)) {
        return programs.iter().any(|p| o.process == *p || (p.ends_with('-') && o.process.starts_with(p)));
    }
    let name = crate::apps::normalize(&o.name);
    let squashed = said.replace(' ', "");
    if name == said || o.process == squashed || crate::apps::find_spec(said).is_some_and(|s| s.processes.contains(&o.process.as_str()) || crate::apps::normalize(s.display) == name) {
        return true;
    }
    if said.chars().count() < 4 {
        return false;
    }
    // A part of its name or a window's title ("the Rust window"), or Whisper's spelling of it
    // ("dischord", "spotifiy").
    o.process.starts_with(&squashed)
        || name.starts_with(said)
        || o.titles.iter().any(|t| t.to_lowercase().contains(said))
        || strsim::jaro_winkler(said, &name) >= 0.88
        || strsim::jaro_winkler(&squashed, &o.process) >= 0.88
}

/// Whether `process` (small letters) is a terminal.
#[cfg(not(windows))]
pub fn is_terminal(process: &str) -> bool {
    is_called(&Open { process: process.to_string(), ..Default::default() }, "terminal")
}

/// What a call closes and keeps, by index into the programs open.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub close: Vec<usize>,
    /// Kept because Sir named them.
    pub named: Vec<usize>,
    /// Kept at random.
    pub random: Vec<usize>,
    /// Names he gave that are no program open.
    pub unknown: Vec<String>,
}

/// "A few": two of a handful, three of more; never all of them.
fn few(left: usize) -> usize {
    (if left <= 5 { 2 } else { 3 }).min(left.saturating_sub(1))
}

/// Which of `open` close: all but those `keep` names and `random` more picked by `seed`
/// (`Some(n)`: that many, at most all that are left; None: "a few").
pub fn plan(open: &[Open], keep: &[String], random: Option<usize>, seed: u64) -> Plan {
    let mut plan = Plan::default();
    for said in keep {
        let said = crate::apps::normalize(said);
        let found: Vec<usize> = (0..open.len()).filter(|i| is_called(&open[*i], &said)).collect();
        if found.is_empty() {
            plan.unknown.push(said);
        }
        for i in found {
            if !plan.named.contains(&i) {
                plan.named.push(i);
            }
        }
    }
    let mut rest: Vec<usize> = (0..open.len()).filter(|i| !plan.named.contains(i)).collect();
    let wanted = random.map_or_else(|| few(rest.len()), |n| n.min(rest.len()));
    if wanted > 0 {
        use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
        let order = BuildHasherDefault::<DefaultHasher>::default();
        rest.sort_by_key(|i| order.hash_one((seed, &open[*i].process)));
        plan.random = rest.drain(..wanted).collect();
        rest.sort_unstable();
    }
    plan.close = rest;
    plan
}

/// The names a call gives, from a list or one string ("Discord and Spotify").
fn names(v: &Value) -> Vec<String> {
    let split = |s: &str| -> Vec<String> {
        let s = format!(" {} ", s.to_lowercase());
        let s = [" and ", " und ", " or ", " oder ", " as well as ", " plus ", "&", ",", ";"].iter().fold(s, |s, sep| s.replace(sep, "|"));
        s.split('|').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
    };
    match v {
        Value::Array(list) => list.iter().filter_map(Value::as_str).flat_map(split).collect(),
        Value::String(s) => split(s),
        _ => Vec::new(),
    }
}

/// The names as `names` takes them apart, and "discord spotify and steam": its comma is gone by the time a rule reads it.
pub(crate) fn apart(said: &str) -> Vec<String> {
    let known = |words: &[&str]| crate::intents::known_app(&words.join(" "));
    let each = |name: String| {
        let words: Vec<&str> = name.split(' ').collect();
        if words.iter().all(|word| known(&[*word])) {
            return words.iter().map(|word| word.to_string()).collect();
        }
        let (mut at, mut out) = (0, Vec::new());
        while at < words.len() {
            let Some(to) = (at + 1..=words.len()).rev().find(|to| known(&words[at..*to])) else { return vec![name] };
            out.push(words[at..to].join(" "));
            at = to;
        }
        out
    };
    names(&json!(said)).into_iter().flat_map(each).collect()
}

pub(crate) fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub async fn run(args: &Value) -> Result<String, String> {
    let background = args["scope"].as_str().is_some_and(|s| s.contains("background"));
    let force = crate::tools::bool_arg(args, "force").unwrap_or(false);
    let keep = names(&args["exclude_names"]);
    // ("A few" is a word, not a number: None.)
    let random = match &args["exclude_random_count"] {
        Value::Number(n) => Some(n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0).round() as u64)).unwrap_or(0) as usize),
        Value::String(s) => s.trim().parse().ok(),
        _ => Some(0),
    };
    let open = tokio::task::spawn_blocking(|| {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
        let mut sys = System::new();
        sys.refresh_processes_specifics(ProcessesToUpdate::All, ProcessRefreshKind::new());
        let up = lineage(&sys);
        let mut open = open_now();
        open.retain(|o| !o.pids.iter().any(|p| up.contains(&sysinfo::Pid::from_u32(*p))));
        let game = crate::vram_guard::game_now().map(|(game, _)| crate::apps::normalize(&game));
        for o in &mut open {
            o.game = o.pids.iter().any(|pid| crate::vram_guard::is_game_process(*pid)) || game.as_ref() == Some(&crate::apps::normalize(&o.name));
        }
        open
    })
    .await
    .map_err(|e| e.to_string())?;
    let seed = std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), Instant::now());
    let mut plan = plan(&open, &keep, random, seed);
    let names_of = |idx: &[usize]| -> Vec<String> { idx.iter().map(|i| open[*i].name.clone()).collect() };
    let (closing, mut named, kept_random) = (names_of(&plan.close), names_of(&plan.named), names_of(&plan.random));
    tracing::info!("[CLOSE APPS] closing {closing:?}, kept {named:?} and at random {kept_random:?}, unknown {:?}, background {background}, force {force}", plan.unknown);
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(report(&closing, &[], &named, &kept_random, &plan.unknown, None));
    }
    // (What he cannot find may be the very program that is to stay, misheard: he asks before anything closes. One that
    // lives in the tray alone stays anyway.)
    if !plan.unknown.is_empty() && !plan.close.is_empty() {
        let said = plan.unknown.clone();
        let there = tokio::task::spawn_blocking(move || self::background(&[], &said).1).await.unwrap_or_default();
        if let Some(name) = plan.unknown.iter().find(|said| !there.iter().any(|(known, _)| known == *said)) {
            let name = if crate::winctl::the_game(name) { "a game".to_string() } else { crate::audio_mixer::called(name) };
            return crate::missing::run(&json!({ "question": format!("I don't see {name} open, Sir, and I have closed nothing. What is to stay?"), "orders": ["close everything except {}"], "tool": "close_applications" }));
        }
    }
    let targets: Vec<Open> = plan.close.iter().map(|i| open[*i].clone()).collect();
    let kept: Vec<String> = plan.named.iter().chain(&plan.random).map(|i| open[*i].process.clone()).collect();
    let refused = close_all(targets, force).await;
    let gone: Vec<String> = closing.iter().filter(|n| !refused.contains(n)).cloned().collect();
    let behind = if background {
        // (One he named may live in the tray alone: it stays as well.)
        let (ended, stayed, spared) = close_background(&kept, &plan.unknown, force).await;
        plan.unknown.retain(|said| !spared.iter().any(|(s, _)| s == said));
        named.extend(spared.into_iter().map(|(_, name)| name));
        Some((ended, stayed))
    } else {
        None
    };
    let said = report(&gone, &refused, &named, &kept_random, &plan.unknown, behind);
    // ("There's way too much stuff open": he named none to stay.)
    Ok(if keep.iter().all(|name| name == "this one") { said.replace(" stayed, as you asked.", " stayed: you are using it.") } else { said })
}

/// His line on what closed and what stayed; `background`: what ended there and what kept running.
fn report(closed: &[String], refused: &[String], named: &[String], random: &[String], unknown: &[String], background: Option<(Vec<String>, Vec<String>)>) -> String {
    let mut line = match (closed.is_empty(), refused.is_empty()) {
        (true, true) => "There was nothing to close, Sir.".to_string(),
        (false, _) => format!("Done, Sir. Closed {}.", list(closed)),
        (true, false) => "Nothing has closed yet, Sir.".to_string(),
    };
    if !refused.is_empty() {
        line += &format!(" {} {} still open; it may be asking to save.", list(refused), if refused.len() == 1 { "is" } else { "are" });
    }
    if !named.is_empty() {
        line += &format!(" {} stayed, as you asked.", list(named));
    }
    if !random.is_empty() {
        line += &format!(" Kept at random: {}.", list(random));
    }
    if !unknown.is_empty() {
        line += &format!(" I found nothing open called {}.", list(unknown));
    }
    if let Some((ended, stayed)) = background {
        if ended.is_empty() && stayed.is_empty() {
            line += " No background programs needed closing.";
        }
        if !ended.is_empty() {
            line += &format!(" In the background: {}.", list(&ended));
        }
        if !stayed.is_empty() {
            line += &format!(" {} kept running in the background.", list(&stayed));
        }
    }
    line
}

/// Asks every window of `targets` to close; after up to three seconds, ends what still has a
/// window open if `force`. The names that are still open.
async fn close_all(targets: Vec<Open>, force: bool) -> Vec<String> {
    if targets.is_empty() {
        return Vec::new();
    }
    let asked = targets.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let windows: Vec<String> = asked.into_iter().flat_map(|o| o.windows).collect();
        #[cfg(windows)]
        for hwnd in windows.iter().filter_map(|w| w.parse::<isize>().ok()) {
            crate::win32::close_window(hwnd);
        }
        #[cfg(not(windows))]
        crate::plasma::close_each(&windows);
    })
    .await;
    let started = Instant::now();
    let still = loop {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let now = tokio::task::spawn_blocking(open_now).await.unwrap_or_default();
        let still: Vec<Open> = targets.iter().filter(|t| now.iter().any(|o| o.process == t.process)).cloned().collect();
        if still.is_empty() || started.elapsed() > Duration::from_secs(3) {
            break still;
        }
    };
    if !force || still.is_empty() {
        return still.into_iter().map(|o| o.name).collect();
    }
    // (File Explorer's windows close, explorer itself never ends.)
    let pids: Vec<u32> = still.iter().filter(|o| o.process != "explorer").flat_map(|o| o.pids.clone()).collect();
    let _ = tokio::task::spawn_blocking(move || end(&pids, true)).await;
    still.into_iter().filter(|o| o.process == "explorer").map(|o| o.name).collect()
}

/// Ends the processes `pids` (never his own or a protected one): `hard` at once, else asked
/// as the system asks (SIGTERM; `taskkill` without /F on Windows).
fn end(pids: &[u32], hard: bool) {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let wanted: Vec<Pid> = pids.iter().map(|p| Pid::from_u32(*p)).collect();
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&wanted), ProcessRefreshKind::new());
    let own = std::process::id();
    for pid in wanted.iter().filter(|p| p.as_u32() != own) {
        let Some(p) = sys.process(*pid) else { continue };
        if kept_running(&p.name().to_string_lossy().to_lowercase().trim_end_matches(".exe").to_string()) {
            continue;
        }
        if hard {
            let _ = p.kill();
            continue;
        }
        #[cfg(windows)]
        {
            let mut cmd = std::process::Command::new("taskkill");
            cmd.args(["/PID", &pid.as_u32().to_string()]);
            crate::shell::hide_console_std(&mut cmd);
            let _ = cmd.status();
        }
        #[cfg(not(windows))]
        let _ = p.kill_with(sysinfo::Signal::Term);
    }
}

/// His own process and every one above it: the terminal he was started from would take him
/// with it.
fn lineage(sys: &sysinfo::System) -> std::collections::HashSet<sysinfo::Pid> {
    let mut tree = std::collections::HashSet::new();
    let mut at = sysinfo::get_current_pid().ok();
    while let Some(pid) = at.filter(|p| tree.insert(*p)) {
        at = sys.process(pid).and_then(|p| p.parent());
    }
    tree
}

/// The processes with an icon in the system tray (KDE; Windows does not tell).
pub(crate) fn in_tray() -> Vec<u32> {
    #[cfg(windows)]
    return Vec::new();
    #[cfg(not(windows))]
    crate::kde::property::<Vec<String>>("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher", "org.kde.StatusNotifierWatcher", "RegisteredStatusNotifierItems")
        .unwrap_or_default()
        .iter()
        .filter_map(|item| crate::kde::call::<_, u32>("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixProcessID", &(item.split('/').next().unwrap_or(item),)).ok())
        .collect()
}

/// The programs running in the background (KDE: those in the system tray; Windows: Sir's own
/// processes outside the system's folder that he or his login started), by name and processes,
/// his own, the protected ones and `keep` never among them; and those Sir named to stay
/// (`said`, normalised): the name he gave and what the program is called.
#[allow(clippy::type_complexity)]
fn background(keep: &[String], said: &[String]) -> (Vec<(String, Vec<u32>)>, Vec<(String, String)>) {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, ProcessRefreshKind::new().with_exe(UpdateKind::OnlyIfNotSet).with_user(UpdateKind::OnlyIfNotSet));
    let tree = lineage(&sys);
    let me = sysinfo::get_current_pid().ok().and_then(|p| sys.process(p)).and_then(|p| p.user_id().cloned());
    #[cfg(not(windows))]
    let tray = in_tray();
    let mut out: Vec<(String, Vec<u32>)> = Vec::new();
    let mut spared: Vec<(String, String)> = Vec::new();
    for (pid, p) in crate::diagnostics::programs(&sys) {
        let name = p.name().to_string_lossy().to_lowercase().trim_end_matches(".exe").to_string();
        // (A script's process is its interpreter's file: its own name counts as well.)
        let file = p.exe().and_then(|e| e.file_stem()).map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        if tree.contains(pid) || [&name, &file].iter().any(|n| kept_running(n) || keep.contains(*n)) || p.user_id().cloned() != me {
            continue;
        }
        #[cfg(not(windows))]
        let wanted = tray.contains(&pid.as_u32());
        // (What Sir or his login started, outside the system's folder: a helper is its program's,
        // even one Sir keeps, and a scheduled task or an updater the system's.)
        #[cfg(windows)]
        let wanted = p.exe().is_some_and(|e| !e.to_string_lossy().to_lowercase().contains("\\windows\\")) && p.parent().and_then(|pp| sys.process(pp)).is_none_or(|pp| pp.name().eq_ignore_ascii_case("explorer.exe"));
        if !wanted {
            continue;
        }
        if let Some(found) = spared_by(&name, said) {
            if !spared.contains(&found) {
                spared.push(found);
            }
            continue;
        }
        match out.iter_mut().find(|(n, _)| *n == name) {
            Some((_, pids)) => pids.push(pid.as_u32()),
            None => out.push((name, vec![pid.as_u32()])),
        }
    }
    (out, spared)
}

/// The name among `said` (normalised) that means the background program `process`, and what
/// that program is called.
fn spared_by(process: &str, said: &[String]) -> Option<(String, String)> {
    let program = Open { process: process.to_string(), name: name_of(process, "", ""), ..Default::default() };
    let said = said.iter().find(|said| is_called(&program, said))?;
    Some((said.clone(), program.name))
}

/// Closes the background programs (`background`): the names of those that ended and of those
/// still running (asked, a program may say no), and what Sir named to stay (`background`).
async fn close_background(keep: &[String], said: &[String], force: bool) -> (Vec<String>, Vec<String>, Vec<(String, String)>) {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
    let (keep, said) = (keep.to_vec(), said.to_vec());
    tokio::task::spawn_blocking(move || {
        let (found, spared) = background(&keep, &said);
        if found.is_empty() {
            return (Vec::new(), Vec::new(), spared);
        }
        end(&found.iter().flat_map(|(_, p)| p.clone()).collect::<Vec<u32>>(), force);
        std::thread::sleep(Duration::from_millis(1500));
        let pids: Vec<Pid> = found.iter().flat_map(|(_, p)| p.iter().map(|p| Pid::from_u32(*p))).collect();
        let mut sys = System::new();
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), ProcessRefreshKind::new());
        let (stayed, ended): (Vec<_>, Vec<_>) = found.into_iter().partition(|(_, p)| p.iter().any(|p| sys.process(Pid::from_u32(*p)).is_some()));
        let named = |v: Vec<(String, Vec<u32>)>| v.into_iter().map(|(name, _)| name_of(&name, "", "")).collect::<Vec<_>>();
        (named(ended), named(stayed), spared)
    })
    .await
    .unwrap_or_default()
}

/// Sir's words for closing his programs at once: the call's arguments. `s` is the fast path's
/// normalised sentence (lower case, no apostrophes or commas).
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim();
    // ("Mach alle Fenster kleiner" closes nothing.)
    if s.starts_with("mach ") && !s.split(' ').any(|word| word == "zu") {
        return None;
    }
    // ("Clear my screen", "close all the other apps": the one he works in stays.)
    let (mut rest, keep_front) = if let Some(c) = ALL.captures(s) {
        let rest = c.name("rest").or(c.name("rest2")).map_or("", |m| m.as_str());
        (rest.to_string(), s[..s.len() - rest.len()].split_whitespace().any(|w| matches!(w, "other" | "remaining" | "anderen")))
    } else if CLEAR.is_match(s) {
        (String::new(), true)
    } else {
        return None;
    };
    let mut args = json!({});
    if s.starts_with("kill ") || s.starts_with("terminate ") {
        args["force"] = json!(true);
    }
    if let Some(c) = BACKGROUND.captures(&rest) {
        args["scope"] = json!("include_background_tasks");
        rest = rest.replacen(&c[0], " ", 1);
    }
    if let Some(c) = FORCE.captures(&rest) {
        args["force"] = json!(true);
        rest = rest.replacen(&c[0], " ", 1);
    }
    if let Some(c) = RANDOM.captures(&rest) {
        args["exclude_random_count"] = match c.name("n").map(|n| n.as_str()) {
            Some("a" | "one" | "1") => json!(1),
            Some("two" | "2" | "couple" | "a couple") => json!(2),
            Some("three" | "3") => json!(3),
            Some("four" | "4") => json!(4),
            Some("five" | "5") => json!(5),
            _ => json!("a few"),
        };
        rest = rest.replacen(&c[0], " ", 1);
    }
    if let Some(c) = EXCEPT.captures(&rest) {
        let kept = c.name("keep").map_or("", |m| m.as_str()).trim();
        let kept = kept.trim_end_matches(" open").trim_end_matches(" running").trim_end_matches(" offen").trim_end_matches(" zu").trim();
        // ("… but a few": how many, not a program called so.)
        let count = match kept {
            "a few" | "few" | "some" | "ein paar" | "einige" => Some(json!("a few")),
            "one" | "a single one" => Some(json!(1)),
            "a couple" | "couple" | "two" => Some(json!(2)),
            "three" => Some(json!(3)),
            _ => None,
        };
        match count {
            Some(n) => args["exclude_random_count"] = n,
            None if !kept.is_empty() => args["exclude_names"] = json!(apart(kept)),
            None => {}
        }
        rest = rest.replacen(&c[0], " ", 1);
    }
    if keep_front {
        let mut kept = args["exclude_names"].as_array().cloned().unwrap_or_default();
        kept.push(json!("this one"));
        args["exclude_names"] = json!(kept);
    }
    // Words left over that are no part of such an order: it is another one.
    let left: Vec<&str> = rest.split_whitespace().filter(|w| !matches!(*w, "open" | "running" | "for" | "me" | "now" | "too" | "as" | "well" | "please" | "right" | "away" | "jetzt" | "auch" | "bitte" | "zu" | "and" | "but" | "except" | "keep" | "leave")).collect();
    left.is_empty().then_some(args)
}

/// "Close all my apps …", "close everything …", "quit all programs …", "schließ alle Programme …".
static ALL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:close|quit|exit|kill|end|terminate)\s+(?:(?:all|every|each)\s+(?:of\s+)?(?:(?:my|the|these|those|open|opened|running|other|remaining|current|active|your)\s+)*(?:apps?|applications?|programs?|programmes?|software|windows|things|stuff)?|everything|(?:my|the)\s+(?:open\s+)?(?:apps|applications|programs))(?P<rest>(?:\s.*)?)$|^(?:schließ|schließe|schliess|schliesse|beende|mach)\s+(?:alle|alles)(?:\s+(?:meine|offenen|die|meinen|deine|anderen))*(?:\s+(?:apps|programme|anwendungen|fenster))?(?P<rest2>(?:\s.*)?)$")
        .expect("close-all pattern")
});

/// "Clear my screen", "there's too much stuff open", "räum meinen Bildschirm auf".
static CLEAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:clear|clean up|clean|declutter|empty)\s+(?:up\s+)?(?:my|the)\s+screens?$|^(?:there is|theres|i have|ive got|i got|i have got)\s+(?:way\s+)?too (?:much stuff|many (?:apps|programs|windows|things)) open$|^(?:way\s+)?too (?:much stuff|many (?:apps|programs|windows)) (?:is |are )?open$|^(?:räum|räume|raeum)\s+(?:meinen|den)\s+bildschirm\s+auf$|^zu viele? (?:zeug|programme|fenster|apps) (?:offen|auf)$").expect("clear-screen pattern")
});

/// "… except Discord and Spotify", "… but not the browser", "… außer Discord".
static EXCEPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|\s)(?:except(?:\s+for)?|but(?:\s+not)?|besides|apart from|other than|save for|aside from|excluding|without|außer|ausser|bis auf|nur nicht|leave|keep)\s+(?P<keep>.+?)(?:\s+(?:open|running|alone|on|offen|auf))?$").expect("except pattern")
});

/// "… a few random ones", "… keep three of them", "… lass ein paar offen".
static RANDOM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|\s)(?:except(?:\s+for)?|but|leave|keep|save|außer|ausser|lass)?\s*(?:(?P<n>a couple|couple|a|one|two|three|four|five|\d)|a few|few|some|ein paar|einige)\s+(?:of\s+)?(?:random(?:ly)?\s+(?:chosen\s+)?|zufällige\s+)?(?:ones?|apps?|programs?|of them|windows|programme)(?:\s+(?:at random|randomly|zufällig))?(?:\s+(?:open|running|offen))?(?:\s+(?:at random|randomly|zufällig))?").expect("random pattern")
});

/// "… including the background tasks", "… and the tray apps too", "… auch im Hintergrund".
static BACKGROUND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|\s)(?:including|incl|plus|and|with|also|auch|und|samt)\s+(?:the\s+|all\s+|die\s+|im\s+)*(?:background(?:\s+(?:tasks?|apps?|processes|programs?|stuff))?|tray(?:\s+(?:apps?|icons?))?|hintergrund(?:prozesse|programme|apps)?)(?:\s+too)?").expect("background pattern")
});

/// "… by force", "… forcefully", "… no matter what".
static FORCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|\s)(?:by force|forcefully|forced|force|no matter what|hard|mit gewalt|erzwungen)").expect("force pattern"));

#[cfg(test)]
mod tests {
    use super::*;

    /// "Close everything except the game" closed the game: nothing is called so.
    #[test]
    fn the_game_stays_whatever_it_is_called() {
        let open = [Open { process: "discord".into(), name: "Discord".into(), ..Default::default() }, Open { process: "main".into(), name: "Sober".into(), game: true, ..Default::default() }];
        for said in ["close everything except the game", "close all apps but the game", "schließ alles außer dem spiel", "mach alle fenster außer dem spiel zu", "mach alles zu außer dem spiel"] {
            let Some(args) = command(said) else { panic!("{said}") };
            let plan = plan(&open, &names(&args["exclude_names"]), Some(0), 1);
            assert_eq!((plan.named, plan.close, plan.unknown.len()), (vec![1], vec![0], 0), "{said}: {args}");
        }
    }

    fn app(process: &str, name: &str, title: &str, front: bool) -> Open {
        Open { process: process.into(), name: name.into(), titles: vec![title.into()], front, pids: vec![1], windows: vec!["w".into()], ..Default::default() }
    }

    fn desk() -> Vec<Open> {
        vec![
            app("chrome", "Chrome", "Inbox - Mail", false),
            app("discord", "Discord", "#general - Discord", false),
            app("spotify", "Spotify", "Spotify Premium", false),
            app("code", "VS Code", "main.rs - JAI - Visual Studio Code", true),
            app("javaw", "Minecraft", "Minecraft 1.21.4", false),
            app("konsole", "Konsole", "~ : bash", false),
        ]
    }

    fn kept(plan: &Plan, open: &[Open]) -> Vec<String> {
        plan.named.iter().map(|i| open[*i].name.clone()).collect()
    }

    #[test]
    fn the_programs_sir_names_stay_open() {
        let open = desk();
        let all = plan(&open, &[], Some(0), 1);
        assert_eq!(all.close.len(), open.len());
        assert!(all.named.is_empty() && all.random.is_empty());
        for (said, stays) in [
            (vec!["Discord"], vec!["Discord"]),
            (vec!["discord", "spotify"], vec!["Discord", "Spotify"]),
            // Whisper's spellings.
            (vec!["dischord"], vec!["Discord"]),
            (vec!["spotifiy"], vec!["Spotify"]),
            // A kind of program, the one in front, a game by its window.
            (vec!["the browser"], vec!["Chrome"]),
            (vec!["my music"], vec!["Spotify"]),
            (vec!["the code editor"], vec!["VS Code"]),
            (vec!["terminal"], vec!["Konsole"]),
            (vec!["this one"], vec!["VS Code"]),
            (vec!["what i am using"], vec!["VS Code"]),
            (vec!["minecraft"], vec!["Minecraft"]),
        ] {
            let said: Vec<String> = said.into_iter().map(String::from).collect();
            let p = plan(&open, &said, Some(0), 1);
            assert_eq!(kept(&p, &open), stays, "{said:?}");
            assert_eq!(p.close.len(), open.len() - stays.len(), "{said:?}");
            assert!(p.unknown.is_empty(), "{said:?}");
        }
        let p = plan(&open, &["photoshop".to_string()], Some(0), 1);
        assert_eq!(p.unknown, vec!["photoshop".to_string()]);
        assert_eq!(p.close.len(), open.len());
        // One that lives in the tray alone stays as well.
        assert_eq!(spared_by("discord", &["photoshop".into(), "discord".into()]), Some(("discord".into(), "Discord".into())));
        assert_eq!(spared_by("steam", &["discord".into()]), None);
        #[cfg(not(windows))]
        assert!(is_terminal("konsole") && is_terminal("kitty") && !is_terminal("discord"));
    }

    #[test]
    fn a_few_random_ones_stay_and_are_different_each_time() {
        let open = desk();
        assert_eq!(plan(&open, &[], None, 7).random.len(), 3, "a few of six");
        assert_eq!(plan(&open, &["discord".to_string()], None, 7).random.len(), 2, "a few of five");
        let small: Vec<Open> = open[..4].to_vec();
        let p = plan(&small, &[], None, 7);
        assert_eq!(p.random.len(), 2);
        assert_eq!(p.close.len(), 2);
        // Never all of them, and never one twice; an explicit count is kept as said.
        let two: Vec<Open> = open[..2].to_vec();
        assert_eq!(plan(&two, &[], None, 7).random.len(), 1);
        assert_eq!(plan(&open, &[], Some(4), 7).random.len(), 4);
        assert_eq!(plan(&open, &[], Some(40), 7).random.len(), open.len());
        let p = plan(&open, &["discord".to_string()], Some(2), 3);
        assert!(!p.random.iter().any(|i| p.named.contains(i)));
        let picks: std::collections::HashSet<Vec<usize>> = (0..40).map(|seed| plan(&open, &[], Some(2), seed).random).collect();
        assert!(picks.len() > 3, "the picks vary: {picks:?}");
    }

    #[test]
    fn the_system_his_devices_and_he_himself_are_never_closed() {
        for never in ["explorer", "svchost", "dwm", "plasmashell", "kwin_wayland", "pipewire", "wireplumber", "wavelink", "signalrgb", "streamdeck", "nvcontainer", "msedgeupdate", "openxlr", "opendeck", "jai", "llama-server", "lghub_agent", "icue"] {
            assert!(kept_running(never), "{never}");
        }
        for closes in ["chrome", "discord", "spotify", "steam", "code", "javaw", "konsole", "dolphin", "sonora"] {
            assert!(!kept_running(closes), "{closes}");
        }
        assert_eq!(name_of("javaw", "", "Minecraft 1.21"), "Minecraft");
        assert_eq!(name_of("krita", "org.kde.krita", "Untitled"), "Krita");
    }

    #[test]
    fn sirs_words_for_closing_his_programs() {
        let call = |s: &str| command(&crate::intents::normalize_phrase(s));
        assert_eq!(call("Close all my apps"), Some(json!({})));
        assert_eq!(call("close all applications"), Some(json!({})));
        assert_eq!(call("Close everything except Discord"), Some(json!({"exclude_names": ["discord"]})));
        assert_eq!(call("close all apps except discord and spotify"), Some(json!({"exclude_names": ["discord", "spotify"]})));
        assert_eq!(call("Close everything except Discord, Spotify and Steam"), Some(json!({"exclude_names": ["discord", "spotify", "steam"]})));
        for said in ["Close everything except Discord and Spotify", "Close all my apps except Discord, Spotify and Steam", "Schließ alles außer Discord und Spotify"] {
            assert_eq!(crate::compound_planner::clauses(said).len(), 1, "{said}: Spotify is to stay");
        }
        assert_eq!(crate::compound_planner::clauses("Close everything except Discord and play music").len(), 2);
        assert_eq!(call("Close everything but the browser"), Some(json!({"exclude_names": ["the browser"]})));
        assert_eq!(call("close all programs except this one"), Some(json!({"exclude_names": ["this one"]})));
        assert_eq!(call("close everything except a few random ones"), Some(json!({"exclude_random_count": "a few"})));
        assert_eq!(call("close all apps but keep three of them open"), Some(json!({"exclude_random_count": 3})));
        assert_eq!(call("close all apps including background tasks"), Some(json!({"scope": "include_background_tasks"})));
        assert_eq!(call("close everything by force"), Some(json!({"force": true})));
        assert_eq!(call("Clear my screen"), Some(json!({"exclude_names": ["this one"]})));
        assert_eq!(call("there's way too much stuff open"), Some(json!({"exclude_names": ["this one"]})));
        assert_eq!(call("Schließ alle Programme außer Discord"), Some(json!({"exclude_names": ["discord"]})));
        // "The other ones": the one he works in stays; "but a few" is how many.
        assert_eq!(call("Close all the other apps"), Some(json!({"exclude_names": ["this one"]})));
        assert_eq!(call("close all other programs except Discord"), Some(json!({"exclude_names": ["discord", "this one"]})));
        assert_eq!(call("Schließ alle anderen Programme"), Some(json!({"exclude_names": ["this one"]})));
        assert_eq!(call("close all apps except a few"), Some(json!({"exclude_random_count": "a few"})));
        assert_eq!(call("close all programs but one"), Some(json!({"exclude_random_count": 1})));
        assert_eq!(call("close all tabs"), None, "a browser's tabs are the browser's");
        for not in ["close Discord", "close all windows", "close everything", "close the board", "close all tabs in chrome", "close everything you opened", "clear my calendar", "clear the screen recording"] {
            let got = call(not);
            assert!(got.is_none() || not == "close all windows" || not == "close everything", "{not}: {got:?}");
        }
    }

    #[test]
    fn his_line_says_what_closed_and_what_stayed() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(report(&s(&["Chrome", "Steam"]), &[], &s(&["Discord"]), &[], &[], None), "Done, Sir. Closed Chrome and Steam. Discord stayed, as you asked.");
        assert_eq!(report(&s(&["Chrome"]), &s(&["Word"]), &[], &s(&["Spotify", "Discord"]), &[], None), "Done, Sir. Closed Chrome. Word is still open; it may be asking to save. Kept at random: Spotify and Discord.");
        assert_eq!(report(&[], &[], &[], &[], &[], None), "There was nothing to close, Sir.");
        assert_eq!(report(&s(&["Chrome"]), &[], &[], &[], &s(&["photoshop"]), Some(Default::default())), "Done, Sir. Closed Chrome. I found nothing open called photoshop. No background programs needed closing.");
        assert_eq!(report(&[], &[], &[], &[], &[], Some((s(&["Steam"]), s(&["Discord"])))), "There was nothing to close, Sir. In the background: Steam. Discord kept running in the background.");
    }
}
