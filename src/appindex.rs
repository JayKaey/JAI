//! Installed-application index, built in the background at start-up so "open <anything
//! installed>" resolves instantly and fuzzily (`strsim`), not just for the built-in aliases.
//!
//! Windows: Start-Menu shortcuts (`%ProgramData%` and `%AppData%`), registry App Paths (HKLM and
//! HKCU) and the program folders (`%LocalAppData%\Programs`, `Program Files`, `Program Files
//! (x86)`). Linux: `.desktop` entries (system, Flatpak, Snap, user) and executables on `$PATH`.

use crate::apps::normalize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock};
use std::time::{Duration, Instant};
use strsim::{jaro_winkler, normalized_levenshtein};
use tracing::{debug, info};

/// Rebuilt on a miss when older than this (new installs show up without a restart).
const MAX_AGE: Duration = Duration::from_secs(300);
const MIN_SCORE: f64 = 0.88;
const NEAREST_SCORE: f64 = 0.8;
/// How alike two names must sound (`intent_engine::sound_similarity`) to be offered.
const SOUNDS_ALIKE: f32 = 0.75;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    /// `.lnk` / `.url` shortcut.
    #[cfg_attr(not(windows), allow(dead_code))]
    Shortcut,
    /// Registry App Paths executable.
    #[cfg_attr(not(windows), allow(dead_code))]
    AppPath,
    /// Executable found in a program folder.
    #[cfg_attr(not(windows), allow(dead_code))]
    Program,
    /// Linux `.desktop` entry.
    #[cfg_attr(windows, allow(dead_code))]
    Desktop,
    /// Executable on `$PATH` (Linux).
    PathBin,
}

#[derive(Debug, Clone)]
pub struct AppEntry {
    /// Display name ("Visual Studio Code", "obs64").
    pub name: String,
    /// What gets launched: shortcut, executable or `.desktop` file.
    pub target: PathBuf,
    pub kind: EntryKind,
    /// `normalize`d name, plus the folder name for program-folder executables.
    pub keys: Vec<String>,
    /// What its menu entry says it is for ("roblox": Sober). Linux only.
    pub about: Vec<String>,
}

#[derive(Default)]
struct Index {
    entries: Vec<AppEntry>,
    built: Option<Instant>,
}

static INDEX: LazyLock<RwLock<Index>> = LazyLock::new(|| RwLock::new(Index::default()));

/// Builds the index on a background thread.
pub fn start() {
    let spawned = std::thread::Builder::new().name("jai-appindex".into()).spawn(|| {
        crate::platform::lower_thread_priority();
        rebuild();
    });
    if let Err(e) = spawned {
        tracing::warn!("[APPS] Could not start the application indexer: {e}");
    }
}

/// Scans every source again (blocking, typically 50–300 ms).
pub fn rebuild() {
    let started = Instant::now();
    let mut entries = scan();
    // Same target reachable twice (shortcut + App Path): keep the first, i.e. the shortcut.
    let mut seen = HashSet::new();
    entries.retain(|e| seen.insert((e.keys[0].clone(), e.kind == EntryKind::PathBin)));
    let count = entries.len();
    *INDEX.write().unwrap_or_else(|e| e.into_inner()) = Index { entries, built: Some(Instant::now()) };
    info!("[APPS] Indexed {count} installed applications in {} ms", started.elapsed().as_millis());
    // His voice learns how to say their titles, and his games'.
    crate::pronunciation_lexicon::learn_titles(names().into_iter().chain(crate::kit_games::library().into_iter().map(|g| g.name)));
}

/// How alike two names are; 0 where their lengths alone keep them under `floor`: both measures
/// are capped by r = shorter / longer (Jaro-Winkler at 0.8 + 0.2·r, Levenshtein at r). A
/// sentence scored in full against every app here took 1 ms (`is_known`, 247 apps).
fn score(query: &str, key: &str, floor: f64) -> f64 {
    if key == query {
        return 1.0;
    }
    fn compact(s: &str) -> impl Iterator<Item = char> + '_ {
        s.chars().filter(|c| !matches!(c, ' ' | '-' | '.'))
    }
    if compact(key).eq(compact(query)) {
        return 0.99;
    }
    // "obs" → "obs studio", "code" → "visual studio code" (whole words only).
    if key.split_whitespace().any(|w| w == query) || key.strip_prefix(query).is_some_and(|rest| rest.starts_with(' ')) {
        return 0.93;
    }
    let (q, k) = (query.chars().count() as f64, key.chars().count() as f64);
    if 0.8 + 0.2 * q.min(k) / q.max(k) < floor {
        return 0.0;
    }
    jaro_winkler(query, key).max(normalized_levenshtein(query, key))
}

fn best<'a>(entries: impl IntoIterator<Item = &'a AppEntry>, query: &str, threshold: f64) -> Option<(f64, AppEntry)> {
    let mut best: Option<(f64, &AppEntry)> = None;
    for e in entries {
        let s = e.keys.iter().map(|k| score(query, k, threshold)).fold(0.0, f64::max);
        // (A program of the command line only by its very name: no guess starts one.)
        if e.kind == EntryKind::PathBin && s < 0.99 {
            continue;
        }
        // Prefer shortcuts and App Paths over raw executables at equal scores.
        let s = s - if matches!(e.kind, EntryKind::Program | EntryKind::PathBin) { 0.005 } else { 0.0 };
        if s >= threshold && best.is_none_or(|(b, _)| s > b) {
            best = Some((s, e));
        }
    }
    best.map(|(s, e)| (s, e.clone()))
}

/// Best installed match for `name` (rebuilding a stale index once on a miss).
pub fn lookup(name: &str) -> Option<AppEntry> {
    let query = normalize(name);
    if query.len() < 2 {
        return None;
    }
    let (hit, stale) = {
        let index = INDEX.read().unwrap_or_else(|e| e.into_inner());
        (best(&index.entries, &query, MIN_SCORE), index.built.is_none_or(|t| t.elapsed() > MAX_AGE))
    };
    if hit.is_none() && stale {
        rebuild();
        let index = INDEX.read().unwrap_or_else(|e| e.into_inner());
        return best(&index.entries, &query, MIN_SCORE).map(|(_, e)| e);
    }
    if let Some((s, e)) = &hit {
        debug!("[APPS] '{query}' → {} ({:?}, score {s:.2})", e.name, e.kind);
    }
    hit.map(|(_, e)| e)
}

/// The suggestion when no app has that name: the closest shortcut name, if it is close ("spotfy").
pub fn nearest(name: &str) -> Option<AppEntry> {
    closest(&INDEX.read().unwrap_or_else(|e| e.into_inner()).entries, &normalize(name))
}

fn closest(entries: &[AppEntry], query: &str) -> Option<AppEntry> {
    use crate::intent_engine::{sound_key, sound_similarity};
    let named: Vec<AppEntry> = entries.iter().filter(|e| !matches!(e.kind, EntryKind::Program | EntryKind::PathBin)).cloned().collect();
    if query.len() < 3 {
        return None;
    }
    // (By its letters, else by its sound: "load" and "clod" for Claude.)
    best(&named, query, NEAREST_SCORE).map(|(_, e)| e).or_else(|| {
        let key = sound_key(query);
        named.into_iter().map(|e| (sound_similarity(&key, &sound_key(&e.keys[0])), e)).filter(|(alike, _)| *alike >= SOUNDS_ALIKE).max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, e)| e)
    })
}

/// The one app or game with a telling word of that name, however the rest of it was heard
/// ("pearly parable": The Stanley Parable). None when several have it.
pub fn with_word(name: &str) -> Option<String> {
    word_in(names().into_iter().chain(crate::kit_games::library().into_iter().map(|g| g.name)), name)
}

fn word_in(names: impl Iterator<Item = String>, name: &str) -> Option<String> {
    let words = |name: &str| -> Vec<String> { name.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(str::to_string).collect() };
    let said: Vec<String> = words(name).into_iter().filter(|w| w.chars().count() >= 5).collect();
    let mut fit: Vec<String> = names.filter(|name| words(name).iter().any(|w| said.contains(w))).collect();
    fit.dedup_by_key(|name| words(name));
    fit.pop().filter(|last| fit.iter().all(|name| words(name) == words(last)))
}

/// The game of the menu that he names (Linux: its entry says it is one).
pub fn game(said: &str) -> Option<String> {
    let index = INDEX.read().unwrap_or_else(|e| e.into_inner());
    index.entries.iter().find(|e| e.about.iter().any(|about| about == "game") && crate::kit_games::clearly(said, &e.name)).map(|e| e.name.clone())
}

/// The one app whose menu entry says it is for `name` ("start Roblox" is Sober). None when
/// several say so ("game").
pub fn made_for(name: &str) -> Option<AppEntry> {
    let query = normalize(name);
    let index = INDEX.read().unwrap_or_else(|e| e.into_inner());
    let mut found = index.entries.iter().filter(|e| e.about.contains(&query));
    found.next().filter(|_| found.next().is_none()).cloned()
}

/// What the installed applications are called (their shortcuts and registered programs: the
/// names Sir would say).
pub fn names() -> Vec<String> {
    INDEX.read().unwrap_or_else(|e| e.into_inner()).entries.iter().filter(|e| !matches!(e.kind, EntryKind::Program | EntryKind::PathBin)).map(|e| e.name.clone()).collect()
}

/// In-memory check used by the intent parser: an installed app with (nearly) this exact name.
pub fn is_known(name: &str) -> bool {
    known_in(&INDEX.read().unwrap_or_else(|e| e.into_inner()).entries, name)
}

/// Whether an installed app is called exactly that ("Discover" is itself, no mumbled Discord).
pub fn is_called(name: &str) -> bool {
    let query = normalize(name);
    INDEX.read().unwrap_or_else(|e| e.into_inner()).entries.iter().any(|e| e.kind != EntryKind::PathBin && e.keys.contains(&query))
}

/// A program's name as its own menu entry writes it ("kwrite" is KWrite).
pub fn spelt(name: &str) -> Option<String> {
    spelt_in(&INDEX.read().unwrap_or_else(|e| e.into_inner()).entries, &normalize(name))
}

fn spelt_in(entries: &[AppEntry], query: &str) -> Option<String> {
    let entry = entries.iter().find(|e| e.kind != EntryKind::PathBin && e.keys.first().is_some_and(|key| key == query))?;
    entry.name.contains(char::is_uppercase).then(|| entry.name.clone())
}

/// Not every program on Linux's PATH: "cat", "date" or "sort" is no app name Sir says (CI,
/// 2026-11-26: "make me a drawing of a cat" was no picture on Linux).
fn known_in(entries: &[AppEntry], name: &str) -> bool {
    let query = normalize(name);
    query.len() >= 3 && best(entries.iter().filter(|e| e.kind != EntryKind::PathBin), &query, 0.97).is_some()
}

fn entry(name: &str, target: PathBuf, kind: EntryKind, extra_key: Option<&str>) -> Option<AppEntry> {
    let key = normalize(name);
    if key.len() < 2 {
        return None;
    }
    let mut keys = vec![key];
    if let Some(extra) = extra_key.map(normalize).filter(|k| k.len() >= 2) {
        if !keys.contains(&extra) {
            keys.push(extra);
        }
    }
    Some(AppEntry { name: name.to_string(), target, kind, keys, about: Vec::new() })
}

/// Names that are never what Sir means by "open X".
fn is_noise(name: &str) -> bool {
    let l = name.to_lowercase();
    [
        "uninstall", "deinstall", "readme", "help", "website", "documentation", "release notes", "license", "updater", "update",
        "crashpad", "crash handler", "crashreporter", "setup", "installer", "helper", "elevate", "notification_helper", "squirrel",
        "unins0", "vc_redist", "dotnet", "report", "bugreport", "telemetry",
    ]
    .iter()
    .any(|w| l.contains(w))
}

fn walk(dir: &Path, depth: usize, visit: &mut dyn FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else { continue };
        if kind.is_dir() {
            if depth > 0 {
                walk(&path, depth - 1, visit);
            }
        } else {
            visit(&path);
        }
    }
}

/// The three sources are scanned in parallel (the program folders are the slow part).
#[cfg(windows)]
fn scan() -> Vec<AppEntry> {
    std::thread::scope(|scope| {
        let jobs = [scope.spawn(scan_shortcuts), scope.spawn(scan_app_paths), scope.spawn(scan_program_folders)];
        jobs.into_iter().flat_map(|job| job.join().unwrap_or_default()).collect()
    })
}

#[cfg(windows)]
fn env(key: &str) -> Option<PathBuf> {
    std::env::var_os(key).map(PathBuf::from)
}

/// 1. Start-Menu shortcuts (what Windows search shows).
#[cfg(windows)]
fn scan_shortcuts() -> Vec<AppEntry> {
    let mut out = Vec::new();
    for base in ["ProgramData", "APPDATA"].iter().filter_map(|k| env(k)) {
        walk(&base.join("Microsoft\\Windows\\Start Menu\\Programs"), 4, &mut |path| {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
            if ext != "lnk" && ext != "url" {
                return;
            }
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if !is_noise(stem) {
                out.extend(entry(stem, path.to_path_buf(), EntryKind::Shortcut, None));
            }
        });
    }
    out
}

/// 2. Registry App Paths ("chrome.exe" → full path).
#[cfg(windows)]
fn scan_app_paths() -> Vec<AppEntry> {
    let mut out = Vec::new();
    for (name, path) in registry_app_paths() {
        let stem = name.trim_end_matches(".exe").trim_end_matches(".EXE");
        if !is_noise(stem) {
            out.extend(entry(stem, path, EntryKind::AppPath, None));
        }
    }
    out
}

/// 3. Program folders: executables in an app's folder (or its bin/), named after the exe and
///    the folder ("obs-studio\bin\64bit\obs64.exe" answers to "obs64" and "obs studio").
#[cfg(windows)]
fn scan_program_folders() -> Vec<AppEntry> {
    let mut out = Vec::new();
    let roots: Vec<PathBuf> = [env("LOCALAPPDATA").map(|p| p.join("Programs")), env("ProgramFiles"), env("ProgramFiles(x86)"), env("LOCALAPPDATA")]
        .into_iter()
        .flatten()
        .collect();
    for root in roots {
        let Ok(apps) = std::fs::read_dir(&root) else { continue };
        for app in apps.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())) {
            let folder = app.file_name().to_string_lossy().to_string();
            if is_noise(&folder) || folder.starts_with('.') || matches!(folder.as_str(), "Microsoft" | "Packages" | "Temp" | "Common Files" | "WindowsApps") {
                continue;
            }
            let mut found = 0;
            walk(&app.path(), 2, &mut |path| {
                if found >= 6 || !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
                    return;
                }
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if is_noise(stem) {
                    return;
                }
                found += 1;
                out.extend(entry(stem, path.to_path_buf(), EntryKind::Program, Some(&folder)));
            });
        }
    }
    out
}

#[cfg(windows)]
fn registry_app_paths() -> Vec<(String, PathBuf)> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
    };
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let base = wide("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths");
    let mut out = Vec::new();
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        // SAFETY: registry handles are opened and closed here; buffers are sized and outlive the calls.
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(base.as_ptr()), 0, KEY_READ, &mut key) != ERROR_SUCCESS {
                continue;
            }
            for i in 0..2000u32 {
                let mut name = [0u16; 260];
                let mut len = name.len() as u32;
                if RegEnumKeyExW(key, i, windows::core::PWSTR(name.as_mut_ptr()), &mut len, None, windows::core::PWSTR::null(), None, None)
                    != ERROR_SUCCESS
                {
                    break;
                }
                let sub_name = String::from_utf16_lossy(&name[..len as usize]);
                let mut sub = HKEY::default();
                let sub_w = wide(&sub_name);
                if RegOpenKeyExW(key, PCWSTR(sub_w.as_ptr()), 0, KEY_READ, &mut sub) != ERROR_SUCCESS {
                    continue;
                }
                let mut buf = [0u16; 1024];
                let mut size = (buf.len() * 2) as u32;
                let ok = RegQueryValueExW(sub, PCWSTR::null(), None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut size)) == ERROR_SUCCESS;
                let _ = RegCloseKey(sub);
                if !ok {
                    continue;
                }
                let chars = (size as usize / 2).min(buf.len());
                let raw = String::from_utf16_lossy(&buf[..chars]);
                let path = raw.trim_matches(char::from(0)).trim().trim_matches('"').to_string();
                let path = PathBuf::from(expand_env(&path));
                if path.is_file() {
                    out.push((sub_name, path));
                }
            }
            let _ = RegCloseKey(key);
        }
    }
    out
}

#[cfg(windows)]
fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let var = &after[..end];
                out.push_str(&std::env::var(var).unwrap_or_else(|_| format!("%{var}%")));
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The folders the menu entries lie in.
#[cfg(not(windows))]
pub(crate) fn menu_folders() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/snapd/desktop/applications"),
    ];
    if let Some(home) = crate::apps::home_dir() {
        roots.push(home.join(".local/share/applications"));
        roots.push(home.join(".local/share/flatpak/exports/share/applications"));
    }
    roots
}

#[cfg(not(windows))]
fn scan() -> Vec<AppEntry> {
    let mut out = Vec::new();
    for root in menu_folders() {
        walk(&root, 2, &mut |path| {
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                return;
            }
            out.extend(std::fs::read_to_string(path).ok().and_then(|text| desktop_entry(path, &text)));
        });
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let Ok(files) = std::fs::read_dir(&dir) else { continue };
            for f in files.flatten() {
                let name = f.file_name().to_string_lossy().to_string();
                // (Nothing that turns the PC off is started by its name.)
                if name.contains('.') || name.len() < 3 || matches!(name.as_str(), "shutdown" | "poweroff" | "reboot" | "halt" | "init" | "telinit") {
                    continue;
                }
                use std::os::unix::fs::PermissionsExt;
                if f.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) {
                    out.extend(entry(&name, f.path(), EntryKind::PathBin, None));
                }
            }
        }
    }
    out
}

/// A `.desktop` file's entry: it answers to its name, to its file's and to the command it starts
/// ("obs"), so the app in the menu is taken before the bare command.
#[cfg(not(windows))]
fn desktop_entry(path: &Path, text: &str) -> Option<AppEntry> {
    if text.lines().any(|l| matches!(l.trim(), "NoDisplay=true" | "Hidden=true")) {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    let line = |key: &str| text.lines().find_map(|l| l.strip_prefix(key));
    let name = line("Name=").unwrap_or(stem);
    if is_noise(name) {
        return None;
    }
    let mut found = entry(name, path.to_path_buf(), EntryKind::Desktop, stem.rsplit('.').next())?;
    // (A command that is given something more is not that app: a game's is "steam steam://…".)
    if let [program] = crate::apps::exec_args(line("Exec=").unwrap_or_default()).as_slice() {
        found.keys.extend(Path::new(program).file_name().and_then(|n| n.to_str()).map(normalize));
    }
    found.about = line("Keywords=").unwrap_or_default().split(';').map(normalize).filter(|w| w.len() >= 4).collect();
    if line("Categories=").unwrap_or_default().split(';').any(|kind| kind == "Game") && !found.about.iter().any(|about| about == "game") {
        found.about.push("game".into());
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(name: &str, kind: EntryKind, folder: Option<&str>) -> AppEntry {
        entry(name, PathBuf::from(format!("C:/x/{name}")), kind, folder).unwrap()
    }

    #[test]
    fn fuzzy_lookup_prefers_close_names() {
        let entries = vec![
            e("Visual Studio Code", EntryKind::Shortcut, None),
            e("obs64", EntryKind::Program, Some("obs-studio")),
            e("Blender 4.2", EntryKind::Shortcut, None),
            e("GIMP 2.10", EntryKind::Shortcut, None),
        ];
        let find = |q: &str| best(&entries, &normalize(q), MIN_SCORE).map(|(_, e)| e.name);
        assert_eq!(find("blender").as_deref(), Some("Blender 4.2"));
        assert_eq!(find("blendr").as_deref(), Some("Blender 4.2"), "mumbled");
        assert_eq!(find("obs studio").as_deref(), Some("obs64"), "folder name");
        assert_eq!(find("gimp").as_deref(), Some("GIMP 2.10"));
        assert_eq!(find("code").as_deref(), Some("Visual Studio Code"));
        assert_eq!(find("photoshop"), None);
        assert!(is_noise("Uninstall Blender"));
        // The retry when nothing has that name: the closest shortcut, if it is close.
        let near = |q: &str| closest(&entries, &normalize(q)).map(|e| e.name);
        assert_eq!((find("gimpy"), near("gimpy").as_deref()), (None, Some("GIMP 2.10")));
        assert_eq!(near("photoshop"), None);
        assert_eq!(near("obs studios"), None, "only names Sir would say, not raw executables");
        // By its sound (his "open Claude" of 2026-12-19, heard as "open, load").
        let apps = [e("Claude", EntryKind::Desktop, None), e("Discord", EntryKind::Desktop, None), e("Steam", EntryKind::Desktop, None), e("Spotify", EntryKind::Desktop, None)];
        let near = |q: &str| closest(&apps, &normalize(q)).map(|e| e.name);
        assert_eq!(near("load").as_deref(), Some("Claude"));
        assert_eq!((near("photoshop"), near("weather")), (None, None));
        // A program on Linux's PATH is no app name of his: "cat" stays a cat.
        let linux = [e("cat", EntryKind::PathBin, None), e("Firefox", EntryKind::Desktop, None)];
        assert!(!known_in(&linux, "cat") && known_in(&linux, "firefox") && known_in(&entries, "visual studio code"));
    }

    /// Sir, 2026-12-11: "I asked him to open claude and he said he did but nothing happend". The
    /// command-line program of that name had been started, unseen; the app in the menu is meant.
    #[test]
    #[cfg(not(windows))]
    fn the_app_in_the_menu_comes_before_the_bare_command() {
        let desktop = |file: &str, text: &str| desktop_entry(Path::new(file), text).unwrap();
        let entries = [
            e("claude", EntryKind::PathBin, None),
            e("obs", EntryKind::PathBin, None),
            e("steam", EntryKind::PathBin, None),
            e("htop", EntryKind::PathBin, None),
            desktop("com.anthropic.Claude.desktop", "[Desktop Entry]\nName=Claude\nExec=claude-desktop %U\n"),
            desktop("com.obsproject.Studio.desktop", "[Desktop Entry]\nName=OBS Studio\nExec=/usr/bin/obs\n"),
            desktop("Some Game.desktop", "[Desktop Entry]\nName=Some Game\nExec=steam steam://rungameid/1\n"),
        ];
        let find = |q: &str| best(&entries, &normalize(q), MIN_SCORE).map(|(_, e)| (e.name, e.kind));
        assert_eq!(find("Claude"), Some(("Claude".into(), EntryKind::Desktop)));
        assert_eq!(find("obs"), Some(("OBS Studio".into(), EntryKind::Desktop)), "by the command it starts");
        assert_eq!(find("steam"), Some(("steam".into(), EntryKind::PathBin)), "a game's entry is not Steam");
        assert_eq!((find("htop"), find("htops")), (Some(("htop".into(), EntryKind::PathBin)), None), "a command only by its very name");
        assert!(desktop_entry(Path::new("x.desktop"), "Name=X\nNoDisplay=true").is_none());
        assert_eq!(desktop("org.vinegarhq.Sober.desktop", "Name=Sober\nKeywords=roblox;vinegar;game;app;\n").about, ["roblox", "vinegar", "game"]);
    }

    /// Repro 2026-11-26 (`--exhaustive`, matrix A): "When can I see the ISS?" took 1.97 ms to
    /// route, most of it two `is_known` calls that scored the words in full against every app
    /// of this PC (247). A pair whose lengths cannot reach the floor is skipped; nothing else changes.
    #[test]
    fn a_name_far_longer_than_any_app_is_not_scored_against_them_all() {
        let names = ["Steam", "Spotify", "Visual Studio Code", "obs64", "Blender 4.2", "Discord", "Firefox", "7-Zip File Manager", "Microsoft Edge", "Notepad++"];
        for q in ["steam", "spotfy", "code", "blender", "firefox", "7zip", "the iss", "see the iss", "when can i see the iss", "visual studio cod", "microsoft edge browser"] {
            for k in names.map(normalize) {
                let full = score(q, &k, 0.0);
                for floor in [NEAREST_SCORE, MIN_SCORE, 0.97] {
                    let fast = score(q, &k, floor);
                    assert!(if full >= floor { fast == full } else { fast < floor }, "{q} / {k} at {floor}: {fast} against {full}");
                }
            }
        }
        let entries: Vec<AppEntry> = (0..250).map(|i| e(&format!("{} {i}", names[i % names.len()]), EntryKind::Shortcut, None)).collect();
        let took = (0..20)
            .map(|_| {
                let at = Instant::now();
                std::hint::black_box(known_in(&entries, "when can i see the international space station"));
                at.elapsed()
            })
            .min()
            .unwrap_or_default();
        assert!(took < Duration::from_micros(if cfg!(debug_assertions) { 5_000 } else { 200 }), "{took:?}");
    }

    #[test]
    fn a_nearest_name_is_only_suggested() {
        // "open teams" with no Teams installed launched Steam (0.867): now it names Steam and starts nothing.
        let entries = vec![e("Steam", EntryKind::Shortcut, None), e("Spotify", EntryKind::Shortcut, None)];
        let near = |q: &str| closest(&entries, &normalize(q)).map(|e| e.name);
        assert_eq!(near("teams").as_deref(), Some("Steam"));
        assert_eq!(near("spotfy").as_deref(), Some("Spotify"));
        let reply = crate::apps::not_found("Teams", near("teams").as_deref());
        assert!(reply.starts_with("No Teams here, Sir. The closest is Steam."), "{reply}");
        assert!(!reply.to_lowercase().contains("opened"), "nothing was started: {reply}");
        assert_eq!(crate::apps::suggested(&reply), Some("Steam"));
        assert_eq!(crate::apps::suggested(&crate::apps::not_found("Teams", None)), None);
        // One word of its name is enough where no other has it.
        let all = || ["Among Us", "The Stanley Parable: Ultra Deluxe", "The Stanley Parable: Ultra Deluxe", "Photo Viewer", "Photo Editor"].into_iter().map(str::to_string);
        assert_eq!(word_in(all(), "Pearly Parable").as_deref(), Some("The Stanley Parable: Ultra Deluxe"));
        assert_eq!(word_in(all(), "photo album"), None, "two have it");
        assert_eq!(word_in(all(), "us"), None, "a small word says nothing");
    }
}
