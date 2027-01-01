//! Sir's monitors and what stands on them (2026-11-13): their real brightness by voice ("dim
//! the side monitors", "brightness 40 percent"), desk layouts ("save this layout as study",
//! "study layout": every window back on its monitor and place), and the dashboard for an
//! upright monitor (`desktop_backdrop` draws it).
//!
//! Brightness goes over DDC/CI, the monitors' own control channel (`dxva2`): it is what the
//! buttons on the monitor set, not a dark veil over the picture. A monitor that does not
//! answer on that channel says so. A test and a scripted session read at most, and set nothing.

use crate::dark_screens;
use crate::kit::say;
use crate::monitors::Monitor;
use crate::tools::ToolContext;
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::sync::{LazyLock, Mutex};

#[cfg(windows)]
use crate::win32::call as off_thread;
#[cfg(not(windows))]
use crate::kde::blocking as off_thread;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// -------------------------------------------------------------------------- brightness ----

/// Which monitors an order is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    All,
    /// Every monitor but the main one.
    Side,
    Main,
    Left,
    Right,
    /// Those that stand upright.
    Upright,
    /// By its number (1 = the first in Windows' order, as everywhere in J.A.I.).
    Number(usize),
}

impl Which {
    fn of(text: &str) -> Which {
        // ("upright" ends as "right" does.)
        let t = text.to_lowercase().replace("upright", "portrait").replace("bright", "");
        let number = t.split(|c: char| !c.is_ascii_digit()).find_map(|d| d.parse::<usize>().ok()).filter(|n| (1..=8).contains(n));
        let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
        match number {
            Some(n) => Which::Number(n),
            _ if has(&["but ", "except"]) => Which::Side,
            _ if has(&["left", "link"]) => Which::Left,
            _ if has(&["right", "recht"]) => Which::Right,
            _ if has(&["side", "other", "secondary", "neben", "seiten", "anderen"]) => Which::Side,
            _ if has(&["second"]) => Which::Number(2),
            _ if has(&["main", "primary", "middle", "haupt", "mittler"]) => Which::Main,
            _ if has(&["portrait", "vertical"]) => Which::Upright,
            _ => Which::All,
        }
    }

    fn name(self) -> String {
        match self {
            Which::All => "all".to_string(),
            Which::Side => "side".to_string(),
            Which::Main => "main".to_string(),
            Which::Left => "left".to_string(),
            Which::Right => "right".to_string(),
            Which::Upright => "upright".to_string(),
            Which::Number(n) => n.to_string(),
        }
    }

    /// Their numbers among the monitors that are `there`.
    fn picks(self, there: &[Monitor]) -> Vec<usize> {
        let from = |m: &&Monitor| m.rect[0];
        let (left, right) = (there.iter().min_by_key(from).map(|m| m.index), there.iter().max_by_key(from).map(|m| m.index));
        let takes = |m: &&Monitor| match self {
            Which::All => true,
            Which::Side => !m.primary,
            Which::Main => m.primary,
            Which::Left => Some(m.index) == left,
            Which::Right => Some(m.index) == right,
            Which::Upright => m.height() > m.width(),
            Which::Number(n) => m.index == n,
        };
        there.iter().filter(takes).map(|m| m.index).collect()
    }

    fn words(self) -> String {
        match self {
            Which::All => "your monitors".to_string(),
            Which::Side => "the side monitors".to_string(),
            Which::Main => "the main monitor".to_string(),
            Which::Left => "the left monitor".to_string(),
            Which::Right => "the right monitor".to_string(),
            Which::Upright => "the upright monitor".to_string(),
            Which::Number(n) => format!("monitor {n}"),
        }
    }
}

/// Which monitors, as he says it.
const SCREENS: &str = concat!(
    r"(?:(?:the\s+|my\s+|all\s+(?:the\s+|my\s+)?|every\s+|den\s+|die\s+|meinen?\s+|alle\s+)?",
    r"(?:left\s+|right\s+|side\s+|other\s+|second(?:ary)?\s+|main\s+|primary\s+|middle\s+|portrait\s+|upright\s+|vertical\s+|linken?\s+|rechten?\s+|anderen?\s+|mittleren?\s+)?",
    r"(?:(?:monitors?|screens?|displays?)(?:\s+\d)?|(?:neben|seiten|haupt)?(?:bildschirme?|monitore?))",
    r"(?:\s+(?:on|to)\s+(?:the|my)\s+(?:left|right)|\s+(?:links|rechts)|\s+(?:but|except)\s+(?:for\s+)?(?:the\s+|my\s+)?(?:main|middle|primary)(?:\s+(?:one|monitor|screen|display))?)?)"
);

/// A level in figures or in words ("40", "forty five").
const LEVEL: &str = r"\d{1,3}|[a-zäöüß]+(?:[\s-][a-zäöüß]+)?";
static BRIGHT_SET: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:set\s+|put\s+|turn\s+|stell\s+)?(?:the\s+|my\s+|die\s+)?(?:monitor\s+|screen\s+|display\s+)?(?:brightness|helligkeit)(?:\s+(?:of|on|for|von)\s+(?P<which>{SCREENS}))?\s+(?:to\s+|at\s+|auf\s+)?(?P<n>{LEVEL})(?:\s*(?:percent|prozent|%))?$|^(?:set\s+|put\s+|turn\s+)?(?P<which2>{SCREENS})\s+(?:to|at|auf)\s+(?P<n2>{LEVEL})(?:\s*(?:percent|prozent|%))?(?:\s+brightness)?$|^(?:dim|darken|lower|turn\s+down|brighten|raise|turn\s+up|dimme?)\s+(?P<which3>{SCREENS})\s+(?:down\s+|up\s+)?(?:to|auf)\s+(?P<n3>{LEVEL})(?:\s*(?:percent|prozent|%))?$"
    ))
});
static BRIGHT_DIM: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:(?P<dim>dim|darken|dimme?)|(?P<bright>brighten|light\s+up))\s+(?P<which>{SCREENS})$")));
static BRIGHT_STEP: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^(?:make\s+|turn\s+|mach\s+)?(?P<which>{SCREENS})\s+(?:(?P<up>brighter|up|heller)|(?P<down>darker|dimmer|down|dunkler))$|^(?:(?:monitor|screen)\s+)?(?:brightness|helligkeit)\s+(?:(?P<up2>up|higher|hoch|rauf)|(?P<down2>down|lower|runter))$|^(?:turn\s+)?(?:(?P<up3>up)|(?P<down3>down))\s+the\s+brightness$"
    ))
});
static BRIGHT_FULL: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:full|maximum|max)\s+(?:monitor\s+|screen\s+)?brightness$|^volle\s+helligkeit$"));
static BRIGHT_STATUS: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:what(?:s|\s+is)\s+(?:the\s+|my\s+)?)?(?:monitor\s+|screen\s+)?brightness$|^how\s+bright\s+(?:are|is)\s+(?:my\s+|the\s+)?(?:monitors?|screens?)$|^wie\s+hell\s+(?:sind|ist)\s+(?:meine\s+|der\s+|die\s+)?(?:bildschirme?|monitore?)$"));

static LIGHT: LazyLock<Regex> = LazyLock::new(|| {
    let ways = [
        r"(?:turn|switch|shut|power)\s+off\s+SCREENS",
        r"(?:turn|switch|shut|power)\s+SCREENS\s+off",
        r"SCREENS\s+(?:off|aus(?:schalten|machen)?)",
        r"(?:put|send)\s+SCREENS\s+to\s+sleep",
        r"(?:schalte?|mache?)\s+SCREENS\s+(?:aus|schwarz|dunkel)",
        r"black\s+out\s+SCREENS",
        r"make\s+SCREENS\s+(?:black|dark)",
        r"(?P<on1>turn|switch|power)\s+on\s+SCREENS(?:\s+again)?",
        r"(?P<on2>turn|switch|power)\s+SCREENS\s+(?:back\s+)?on(?:\s+again)?",
        r"SCREENS\s+(?P<on3>(?:back\s+)?on(?:\s+again)?|(?:wieder\s+)?an(?:schalten|machen)?)",
        r"(?P<on4>wake)\s+(?:up\s+)?SCREENS",
        r"(?P<on5>schalte?|mache?)\s+SCREENS\s+(?:wieder\s+)?an",
    ];
    let ways: Vec<String> = ways.iter().enumerate().map(|(i, way)| way.replace("SCREENS", &format!("(?P<which{i}>{SCREENS})"))).collect();
    re(&format!("^(?:{})$", ways.join("|")))
});

/// "Turn off the screens", "monitors off", "schalte die Bildschirme wieder an".
fn light_command(s: &str) -> Option<Value> {
    // ("Turn on mass screens" was heard on 2026-12-28, with all of them dark.)
    static MY: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:mass|mess|miss|mice|mine|mai|may|most|must|mash|moss|nice)\s+(screens?|monitors?|displays?)\b"));
    let s = MY.replace(s, "my $1");
    let c = LIGHT.captures(&s)?;
    let on = (1..=5).any(|i| c.name(&format!("on{i}")).is_some());
    let which = Which::of((0..12).find_map(|i| c.name(&format!("which{i}")))?.as_str());
    Some(json!({"action": if on { "on" } else { "off" }, "monitors": which.name()}))
}

/// Switches the monitors' light off or on. KDE and Windows do that for all of them, which come
/// back by themselves once Sir touches the mouse or a key; while others stay lit, one is only
/// made dark (`dark_screens`).
async fn light(on: bool, which: &str) -> Result<String, String> {
    if crate::platform::hands_off() {
        return Err("A test session leaves Sir's monitors as they are.".to_string());
    }
    let (which, there) = (Which::of(which), crate::monitors::list());
    let numbers = which.picks(&there);
    let (meant, others): (Vec<Monitor>, Vec<Monitor>) = there.into_iter().partition(|m| numbers.contains(&m.index));
    if meant.is_empty() {
        return Err(format!("I see no monitor that is {}, Sir.", which.words()));
    }
    let told = |state: &str| match which {
        Which::All => say(format!("The monitors' light: {state}"), format!("Screens {state}, Sir.")),
        _ => say(format!("{}: {state}", capitalised(&which.words())), format!("{} {} {state}, Sir.", capitalised(&which.words()), if which == Which::Side { "are" } else { "is" })),
    };
    if on {
        off_thread(move || match which {
            // (With one that was unplugged meanwhile.)
            Which::All => dark_screens::give_back(),
            _ => dark_screens::light(&meant.into_iter().map(|m| m.name).collect::<Vec<_>>()),
        })
        .await?;
    } else if others.iter().any(|m| !dark_screens::is(m)) {
        off_thread(move || dark_screens::darken(meant)).await?;
        return Ok(told("off"));
    }
    let state = if on { "on" } else { "off" };
    #[cfg(not(windows))]
    {
        let done = crate::shell::run_helper(std::path::Path::new("kscreen-doctor"), &["--dpms", state], None, &[], std::time::Duration::from_secs(10)).await;
        if !done.is_ok_and(|done| done.success()) {
            return Err("KDE left the monitors as they were, Sir.".to_string());
        }
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::Input::KeyboardAndMouse::{mouse_event, MOUSEEVENTF_MOVE};
        use windows::Win32::UI::WindowsAndMessaging::{SendNotifyMessageW, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND};
        // SAFETY: a documented broadcast without pointers, which every window hands to Windows; and
        // a mouse that moves there and back, since Windows wakes the monitors for input alone.
        unsafe {
            if on {
                [1, -1].into_iter().for_each(|by| mouse_event(MOUSEEVENTF_MOVE, by, 0, 0, 0));
            } else {
                SendNotifyMessageW(HWND_BROADCAST, WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2)).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(told(state))
}

/// "Brightness 40 percent", "dim the side monitors", "make the screens brighter", "how bright
/// are my monitors".
pub fn brightness_command(s: &str) -> Option<Value> {
    if let Some(light) = light_command(s) {
        return Some(light);
    }
    if BRIGHT_STATUS.is_match(s) {
        return Some(json!({"action": "status"}));
    }
    if BRIGHT_FULL.is_match(s) {
        return Some(json!({"action": "set", "level": 100, "monitors": "all"}));
    }
    // ("Turn the brightness up by 10", "make the screen 20 percent darker": by so much. It went to 10.)
    static BY: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"\b(?:brightness|helligkeit|screens?|monitors?|displays?|bildschirme?|monitore?)\b.*?(?:\b(?:by|um) (?P<n>\d{1,2})\b|\b(?P<n2>\d{1,2}) ?(?:percent|prozent|%) (?:brighter|lighter|darker|dimmer|heller|dunkler)\b|\b(?:up|down|hoch|runter) (?P<n3>\d{1,2})(?: ?(?:percent|prozent|%))?$)",
            r"|\b(?:dim|brighten)\b.* by (?P<n4>\d{1,2})\b"
        ))
    });
    static UP: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:up|brighter|brighten|lighter|higher|raise|increase|heller|höher|hoch|rauf|erhöhe?)\b"));
    static DOWN: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:down|darker|dimmer|dim|lower|reduce|decrease|dunkler|runter|niedriger|senke?)\b"));
    let figures = crate::calc::as_digits(s);
    if let Some(by) = BY.captures(&figures).and_then(|c| ["n", "n2", "n3", "n4"].iter().find_map(|n| c.name(n))?.as_str().parse::<i64>().ok()).filter(|_| UP.is_match(s) != DOWN.is_match(s)) {
        return Some(json!({"action": "step", "by": if UP.is_match(s) { by } else { -by }, "monitors": Which::of(&figures.replace(&by.to_string(), "")).name()}));
    }
    let level_of = |c: &regex::Captures| {
        let said = c.name("n").or(c.name("n2")).or(c.name("n3"))?.as_str();
        said.parse().ok().or_else(|| crate::intents::spoken_level(said))
    };
    if let Some((c, level)) = BRIGHT_SET.captures(s).and_then(|c| level_of(&c).map(|level: u64| (c, level))) {
        let which = c.name("which").or(c.name("which2")).or(c.name("which3")).map_or(Which::All, |m| Which::of(m.as_str()));
        return (level <= 100).then(|| json!({"action": "set", "level": level, "monitors": which.name()}));
    }
    if let Some(c) = BRIGHT_DIM.captures(s) {
        let which = Which::of(c.name("which")?.as_str());
        return Some(json!({"action": "set", "level": if c.name("dim").is_some() { 20 } else { 100 }, "monitors": which.name()}));
    }
    let c = BRIGHT_STEP.captures(s)?;
    let up = c.name("up").or(c.name("up2")).or(c.name("up3")).is_some();
    let which = c.name("which").map_or(Which::All, |m| Which::of(m.as_str()));
    Some(json!({"action": "step", "by": if up { 15 } else { -15 }, "monitors": which.name()}))
}

/// One monitor's brightness as its own control channel reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct Level {
    /// Its number (1-based, Windows' order).
    pub index: usize,
    pub primary: bool,
    /// Its brightness in percent of its own range, or why it cannot be read.
    pub percent: Result<u32, String>,
}

/// Brightness as KWin has it for each monitor by its name, the one X11 has for it too (a laptop's
/// panel, and monitors over DDC/CI), same API as the Windows channel below.
#[cfg(not(windows))]
pub(crate) mod ddc {
    use super::{Level, Monitor, Value};

    fn kscreen(args: &[String]) -> Result<Vec<u8>, String> {
        let out = std::process::Command::new("kscreen-doctor").args(args).output();
        out.ok().filter(|out| out.status.success()).map(|out| out.stdout).ok_or_else(|| "KDE did not answer about it".to_string())
    }

    /// The monitors that are `there`, each with its brightness in what KDE `told` (0 to 1).
    pub fn levels(told: &[u8], there: Vec<Monitor>) -> Vec<(Monitor, Result<u32, String>)> {
        let told: Value = serde_json::from_slice(told).unwrap_or_default();
        let level = |name: &str| Some((told["outputs"].as_array()?.iter().find(|o| o["name"] == name)?["brightness"].as_f64()? * 100.).round() as u32);
        there.into_iter().map(|m| { let percent = level(&m.name).ok_or_else(|| "KDE has no brightness for it".to_string()); (m, percent) }).collect()
    }

    fn now() -> Vec<(Monitor, Result<u32, String>)> {
        let there = crate::monitors::list();
        match kscreen(&["-j".to_string()]) {
            Ok(told) => levels(&told, there),
            Err(why) => there.into_iter().map(|m| (m, Err(why.clone()))).collect(),
        }
    }

    pub fn read() -> Vec<Level> {
        now().into_iter().map(|(m, percent)| Level { index: m.index, primary: m.primary, percent }).collect()
    }

    /// Sets the monitors of these `numbers` to `to(their percent now)`; each one's percent before
    /// and after, or why not.
    pub fn set(numbers: &[usize], to: impl Fn(u32) -> u32) -> Vec<(usize, Result<(u32, u32), String>)> {
        let mut args = Vec::new();
        let mut done: Vec<(usize, Result<(u32, u32), String>)> = now()
            .into_iter()
            .filter(|(m, _)| numbers.contains(&m.index))
            .map(|(m, percent)| {
                (m.index, percent.map(|before| {
                    let wanted = to(before).min(100);
                    args.push(format!("output.{}.brightness.{wanted}", m.name));
                    (before, wanted)
                }))
            })
            .collect();
        if let Err(why) = if args.is_empty() { Ok(Vec::new()) } else { kscreen(&args) } {
            done.iter_mut().for_each(|(_, one)| *one = Err(why.clone()));
        }
        done
    }
}

#[cfg(windows)]
pub(crate) mod ddc {
    use super::Level;
    use windows::Win32::Foundation::{BOOL, HANDLE, LPARAM, RECT, TRUE};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};

    /// `PHYSICAL_MONITOR` of physicalmonitorenumerationapi.h (packed to one byte there).
    #[repr(C, packed)]
    #[derive(Clone, Copy)]
    struct PhysicalMonitor {
        handle: HANDLE,
        description: [u16; 128],
    }

    #[link(name = "dxva2")]
    extern "system" {
        fn GetNumberOfPhysicalMonitorsFromHMONITOR(monitor: HMONITOR, count: *mut u32) -> BOOL;
        fn GetPhysicalMonitorsFromHMONITOR(monitor: HMONITOR, count: u32, monitors: *mut PhysicalMonitor) -> BOOL;
        fn GetMonitorBrightness(monitor: HANDLE, min: *mut u32, current: *mut u32, max: *mut u32) -> BOOL;
        fn SetMonitorBrightness(monitor: HANDLE, level: u32) -> BOOL;
        fn DestroyPhysicalMonitors(count: u32, monitors: *const PhysicalMonitor) -> BOOL;
    }

    /// Every monitor's handle, where it stands and whether it is the main one, left to right as
    /// `monitors::list` numbers them.
    fn handles() -> Vec<(usize, bool, HMONITOR)> {
        unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, lparam: LPARAM) -> BOOL {
            // SAFETY: lparam is the &mut Vec passed below and outlives EnumDisplayMonitors.
            let found = unsafe { &mut *(lparam.0 as *mut Vec<(HMONITOR, RECT, bool)>) };
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            // SAFETY: a plain query on the handle the enumeration gave.
            if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
                found.push((monitor, info.rcMonitor, info.dwFlags & 1 != 0));
            }
            TRUE
        }
        let mut found: Vec<(HMONITOR, RECT, bool)> = Vec::new();
        // SAFETY: the callback only touches `found` through the pointer it is given.
        unsafe {
            let _ = EnumDisplayMonitors(HDC(0), None, Some(each), LPARAM(&mut found as *mut Vec<(HMONITOR, RECT, bool)> as isize));
        }
        let known = crate::monitors::list();
        found
            .into_iter()
            .enumerate()
            .map(|(k, (handle, rect, primary))| {
                let index = known.iter().find(|m| m.rect == [rect.left, rect.top, rect.right, rect.bottom]).map_or(k + 1, |m| m.index);
                (index, primary, handle)
            })
            .collect()
    }

    /// Runs `f` on the first physical monitor behind a display handle.
    fn with_physical<R>(monitor: HMONITOR, f: impl FnOnce(HANDLE) -> Result<R, String>) -> Result<R, String> {
        let mut count = 0u32;
        // SAFETY: `count` is a valid out pointer; the array below has exactly `count` entries
        // and is released with DestroyPhysicalMonitors.
        unsafe {
            if !GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).as_bool() || count == 0 {
                return Err("it has no control channel (DDC/CI)".to_string());
            }
            let mut physical = vec![PhysicalMonitor { handle: HANDLE(0), description: [0; 128] }; count as usize];
            if !GetPhysicalMonitorsFromHMONITOR(monitor, count, physical.as_mut_ptr()).as_bool() {
                return Err("its control channel did not open".to_string());
            }
            let handle = physical[0].handle;
            let result = f(handle);
            let _ = DestroyPhysicalMonitors(count, physical.as_ptr());
            result
        }
    }

    fn range(handle: HANDLE) -> Result<(u32, u32, u32), String> {
        let (mut min, mut now, mut max) = (0u32, 0u32, 0u32);
        // SAFETY: three valid out pointers and a handle from GetPhysicalMonitorsFromHMONITOR.
        if unsafe { GetMonitorBrightness(handle, &mut min, &mut now, &mut max) }.as_bool() && max > min {
            Ok((min, now, max))
        } else {
            Err("it does not answer on its control channel (DDC/CI may be switched off in its menu)".to_string())
        }
    }

    pub fn read() -> Vec<Level> {
        handles()
            .into_iter()
            .map(|(index, primary, monitor)| Level { index, primary, percent: with_physical(monitor, |h| range(h).map(|(min, now, max)| ((now.saturating_sub(min)) * 100 + (max - min) / 2) / (max - min))) })
            .collect()
    }

    /// Sets the monitors of these `numbers` to `to(their percent now)`; each one's percent before
    /// and after, or why not.
    pub fn set(numbers: &[usize], to: impl Fn(u32) -> u32) -> Vec<(usize, Result<(u32, u32), String>)> {
        handles()
            .into_iter()
            .filter(|(index, ..)| numbers.contains(index))
            .map(|(index, _, monitor)| {
                let done = with_physical(monitor, |h| {
                    let (min, now, max) = range(h)?;
                    let before = ((now.saturating_sub(min)) * 100 + (max - min) / 2) / (max - min);
                    let wanted = to(before).min(100);
                    let raw = min + (wanted * (max - min) + 50) / 100;
                    // SAFETY: the handle is the one `range` just read from.
                    if unsafe { SetMonitorBrightness(h, raw) }.as_bool() { Ok((before, wanted)) } else { Err("it refused the new brightness".to_string()) }
                });
                (index, done)
            })
            .collect()
    }
}

/// What the monitors stood at before the last change (for "undo that").
static BEFORE: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());

/// For his next start (`goes_on`).
pub fn stands() -> Option<Value> {
    let before = lock(&BEFORE);
    (!before.is_empty()).then(|| json!(*before))
}

pub fn take_up(was: Value) {
    *lock(&BEFORE) = serde_json::from_value(was).unwrap_or_default();
}

/// Puts the monitors back where they stood before the last brightness order. Whether there
/// was anything to put back.
pub async fn brightness_back() -> bool {
    let before: Vec<(usize, u32)> = std::mem::take(&mut *lock(&BEFORE));
    if before.is_empty() || crate::platform::hands_off() {
        return false;
    }
    for (index, level) in before {
        let _ = off_thread(move || ddc::set(&[index], |_| level)).await;
    }
    true
}

pub async fn brightness(args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("status");
    if matches!(action, "on" | "off") {
        return light(action == "on", args["monitors"].as_str().unwrap_or("all")).await;
    }
    {
        if action == "back" {
            return if brightness_back().await { Ok(say("The monitors are as bright as they were.", "As it was, Sir.")) } else { Err("There is no change of brightness to take back, Sir.".to_string()) };
        }
        if action == "status" {
            if cfg!(test) {
                return Err("A test reads no monitors.".to_string());
            }
            let levels = off_thread(ddc::read).await.map_err(|e| e.to_string())?;
            let lines: Vec<String> = levels
                .iter()
                .map(|l| match &l.percent {
                    Ok(p) => format!("Monitor {}{}: {p} %", l.index, if l.primary { " (main)" } else { "" }),
                    Err(why) => format!("Monitor {}{}: {why}", l.index, if l.primary { " (main)" } else { "" }),
                })
                .collect();
            let known: Vec<String> = levels.iter().filter_map(|l| l.percent.as_ref().ok().map(|p| format!("monitor {} at {p} percent", l.index))).collect();
            let spoken = if known.is_empty() { "None of your monitors tells me its brightness, Sir. Their control channel may be switched off in their menus.".to_string() } else { format!("{}, Sir.", capitalised(&known.join(", "))) };
            return Ok(say(lines.join("\n"), spoken));
        }
        if crate::platform::hands_off() {
            return Err("A test session leaves Sir's monitors as they are.".to_string());
        }
        let (which, there) = (Which::of(args["monitors"].as_str().unwrap_or("all")), crate::monitors::list());
        let numbers = which.picks(&there);
        // (One that is dark is lit first: he wants to see it.)
        let dark: Vec<String> = there.into_iter().filter(|m| numbers.contains(&m.index) && dark_screens::is(m)).map(|m| m.name).collect();
        if !dark.is_empty() {
            off_thread(move || dark_screens::light(&dark)).await?;
        }
        let (level, by) = (args["level"].as_u64().map(|l| l.min(100) as u32), args["by"].as_i64().unwrap_or(0));
        let done = off_thread(move || {
            ddc::set(&numbers, |now| match level {
                Some(level) => level,
                None => (now as i64 + by).clamp(5, 100) as u32,
            })
        })
        .await
        .map_err(|e| e.to_string())?;
        if done.is_empty() {
            return Err(format!("I see no monitor that is {}, Sir.", which.words()));
        }
        let changed: Vec<(usize, u32, u32)> = done.iter().filter_map(|(i, r)| r.as_ref().ok().map(|(before, after)| (*i, *before, *after))).collect();
        let refused: Vec<String> = done.iter().filter_map(|(i, r)| r.as_ref().err().map(|why| format!("Monitor {i}: {why}"))).collect();
        if changed.is_empty() {
            return Err(format!("{} would not take it, Sir: {}.", capitalised(&which.words()), refused.join("; ")));
        }
        *lock(&BEFORE) = changed.iter().map(|(i, before, _)| (*i, *before)).collect();
        tracing::info!("[BRIGHTNESS] {}", changed.iter().map(|(i, b, a)| format!("monitor {i}: {b} % to {a} %")).collect::<Vec<_>>().join(", "));
        let to = changed[0].2;
        let mut lines: Vec<String> = changed.iter().map(|(i, b, a)| format!("Monitor {i}: {b} % → {a} %")).collect();
        lines.extend(refused);
        Ok(say(lines.join("\n"), format!("{} at {to} percent, Sir.", capitalised(&which.words()))))
    }
}

fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or(String::new(), |first| first.to_uppercase().chain(c).collect())
}

// ------------------------------------------------------------------------ desk layouts ----

const LAYOUT: &str = "layout";

static LAYOUT_RESTORE: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:restore|load|apply|bring\s+back|set\s+up)\s+(?:the\s+|my\s+)?(?:layout|desk)\s+(.+)$|^(?:restore|load|apply|bring\s+back|set\s+up|give\s+me)\s+(?:the\s+|my\s+)?(.+?)\s+(?:layout|desk)$|^arrange\s+(?:my\s+)?windows\s+(?:like|as|for)\s+(.+)$|^stell\s+(?:das\s+)?layout\s+(.+?)\s+wieder\s+her$")
});
/// "Restore the desk layout standard": asked for as a desk layout in so many words.
static LAYOUT_DESK: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:restore|load|apply|bring\s+back|set\s+up)\s+(?:the\s+|my\s+)?desk\s+layout\s+(.+)$"));
/// "Switch to my standard layout", "use the study layout": his once he has kept one of that name.
static LAYOUT_SWITCH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:switch\s+to|go\s+to|change\s+to|use|activate)\s+(?:the\s+|my\s+)?(.+?)\s+(?:desk\s+)?layout$"));
static LAYOUT_BARE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:the\s+|my\s+)?(.+?)\s+layout$|^layout\s+(?P<first>.+)$"));
static LAYOUT_LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:list|show)\s+(?:me\s+)?(?:my\s+|the\s+|all\s+)?(?:desk\s+|window\s+)?layouts$|^what\s+layouts\s+do\s+i\s+have$|^(?:zeig\s+(?:mir\s+)?)?meine\s+layouts$"));
static LAYOUT_DELETE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:delete|remove|forget)\s+(?:the\s+|my\s+)?(?:desk\s+)?layout\s+(.+)$|^(?:delete|remove|forget)\s+(?:the\s+|my\s+)?(.+?)\s+(?:desk\s+)?layout$|^lösche?\s+das\s+layout\s+(.+)$"));

fn first<'a>(c: &'a regex::Captures) -> Option<&'a str> {
    (1..c.len()).find_map(|k| c.get(k)).map(|m| m.as_str().trim())
}

fn layout_key(name: &str) -> String {
    crate::ear::words(name).join(" ")
}

/// A protocol that puts windows in their places is a desk layout.
fn is_layout(protocol: &crate::protocols::Protocol) -> bool {
    protocol.steps.iter().any(|s| s.tool == "place_application_window")
}

/// The names of Sir's desk layouts, kept where the fast path can see them ("study layout" is
/// only an order for one that exists; "compact layout" is the HUD's own). Called now and then
/// off the HUD's thread: a layout is saved as a protocol (`manage_stark_protocol`).
pub fn sync_layouts(tools: &ToolContext) {
    let names: Vec<String> = tools.protocols.list().iter().filter(|p| is_layout(p)).map(|p| layout_key(&p.name)).collect();
    let known: Vec<String> = crate::kit::list(LAYOUT).into_iter().map(|(key, _, _)| key).collect();
    for name in names.iter().filter(|n| !known.contains(n)) {
        let _ = crate::kit::put(LAYOUT, name, &json!({"name": name}));
    }
    for gone in known.iter().filter(|k| !names.contains(k)) {
        crate::kit::remove(LAYOUT, gone);
    }
}

/// "Study layout", "restore the study layout", "list my layouts", "delete the study layout".
/// (Saving one is the older order "save this layout as study": it captures the workspace.)
pub fn layout_command(s: &str) -> Option<Value> {
    if LAYOUT_LIST.is_match(s) {
        return Some(json!({"action": "list"}));
    }
    if let Some(name) = LAYOUT_DELETE.captures(s).as_ref().and_then(first).filter(|name| crate::kit::get(LAYOUT, &layout_key(name)).is_some()) {
        return Some(json!({"action": "delete", "name": name}));
    }
    // ("Restore the default layout", "give me the compact layout" are the HUD's own: a name
    // of its layouts is no desk layout unless Sir saved one under it.)
    const THE_HUDS: &[&str] = &["default", "compact", "full", "orb", "normal", "standard", "minimal", "zen", "previous", "last", "old", "original", "usual", "same"];
    // ("Apply the desk layout standard": he says whose layout it is, so the name is his own
    // whatever the HUD calls its layouts. Sir, 2026-11-13.)
    if let Some(name) = LAYOUT_DESK.captures(s).as_ref().and_then(first).filter(|name| layout_key(name).split(' ').count() <= 3) {
        return Some(json!({"action": "restore", "name": name}));
    }
    if let Some(name) = LAYOUT_RESTORE.captures(s).as_ref().and_then(first).filter(|name| !THE_HUDS.contains(&layout_key(name).as_str()) || crate::kit::get(LAYOUT, &layout_key(name)).is_some()) {
        return Some(json!({"action": "restore", "name": name}));
    }
    // "Switch to my standard layout": a layout he has kept under that name (until he has, it
    // is the HUD's own "standard" as it always was).
    if let Some(name) = LAYOUT_SWITCH.captures(s).as_ref().and_then(first).filter(|name| crate::kit::get(LAYOUT, &layout_key(name)).is_some()) {
        return Some(json!({"action": "restore", "name": name}));
    }
    // The bare "<name> layout": only for a layout that exists ("compact layout" is the HUD's).
    let c = LAYOUT_BARE.captures(s)?;
    let name = first(&c)?;
    if crate::kit::get(LAYOUT, &layout_key(name)).is_some() {
        return Some(json!({"action": "restore", "name": name}));
    }
    // "Layout standard", the name last (2026-11-13: the language model made a protocol called
    // "jay_layout_standard" of it): a desk layout by its name, kept or not; he says so when
    // there is none. The HUD's own layouts keep their meaning ("layout compact"), all but
    // "standard", which is what Sir calls his desk. (One word: "layout study laden" and
    // "layout of the page" are no names.)
    let key = layout_key(name);
    let the_huds_own = key != "standard" && (crate::interface::HudLayout::parse(&key).is_some() || THE_HUDS.contains(&key.as_str()));
    (c.name("first").is_some() && !the_huds_own && !key.contains(' ') && key.chars().count() >= 2).then(|| json!({"action": "restore", "name": name}))
}

pub async fn layout(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let name = args["name"].as_str().unwrap_or("").trim();
    let found = |name: &str| ctx.protocols.list().into_iter().find(|p| is_layout(p) && layout_key(&p.name) == layout_key(name));
    match args["action"].as_str().unwrap_or("list") {
        "restore" => {
            let Some(protocol) = found(name) else {
                return Err(format!("I have no layout called \"{name}\", Sir."));
            };
            let outcome = Box::pin(ctx.execute("manage_stark_protocol", &json!({"action": "execute_protocol", "protocol_name": protocol.name}))).await;
            if !outcome.success {
                return Err(outcome.output.trim_start_matches("Error: ").to_string());
            }
            let windows = protocol.steps.iter().filter(|s| s.tool == "place_application_window").count();
            Ok(say(format!("Layout \"{}\": {windows} windows put back. {}", protocol.name, outcome.output.lines().next().unwrap_or("")), format!("Your {} layout, Sir.", protocol.name)))
        }
        "delete" => {
            let Some(protocol) = found(name) else { return Err(format!("I have no layout called \"{name}\", Sir.")) };
            ctx.protocols.delete(&protocol.name);
            crate::kit::remove(LAYOUT, &layout_key(&protocol.name));
            Ok(say(format!("Layout \"{}\" deleted.", protocol.name), "Deleted, Sir."))
        }
        _ => {
            sync_layouts(ctx);
            let all: Vec<crate::protocols::Protocol> = ctx.protocols.list().into_iter().filter(is_layout).collect();
            if all.is_empty() {
                return Ok(say("No layouts yet.", "You have no layouts yet, Sir."));
            }
            let lines: Vec<String> = all.iter().map(|p| format!("{}  \u{00B7}  {} windows", p.name, p.steps.iter().filter(|s| s.tool == "place_application_window").count())).collect();
            crate::kit::show_text("kit_layouts", "Desk layouts // your windows, by name", &lines.join("\n"), [480.0, 300.0]);
            Ok(say(lines.join("\n"), format!("{} layout{}, Sir. On the board.", all.len(), if all.len() == 1 { "" } else { "s" })))
        }
    }
}

// ------------------------------------------------------------------ portrait dashboard ----

static DASH_ON: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:show|open|start|turn\s+on|switch\s+on)\s+)?(?:the\s+|my\s+)?(?:portrait|upright|vertical|side)\s+dashboard(?:\s+on)?$|^dashboard\s+on\s+(?:my\s+|the\s+)?(?:portrait|upright|vertical|third)\s+(?:monitor|screen)$|^(?:hochkant|seiten)\s*dashboard(?:\s+an)?$")
});
static DASH_OFF: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:(?:hide|close|stop|turn\s+off|switch\s+off)\s+)(?:the\s+|my\s+)?(?:portrait|upright|vertical|side)\s+dashboard$|^(?:portrait|upright|vertical|side)\s+dashboard\s+off$|^(?:hochkant|seiten)\s*dashboard\s+aus$"));

/// "Portrait dashboard", "dashboard on my upright monitor", "portrait dashboard off".
pub fn dashboard_command(s: &str) -> Option<Value> {
    if DASH_OFF.is_match(s) {
        return Some(json!({"on": false}));
    }
    DASH_ON.is_match(s).then(|| json!({"on": true}))
}

pub fn dashboard(ctx: &ToolContext, args: &Value) -> Result<String, String> {
    let on = args["on"].as_bool().unwrap_or(true);
    if on && !crate::monitors::recent().iter().any(|m| m.height() > m.width()) {
        return Err("None of your monitors stands upright, Sir. The dashboard is made for one that does.".to_string());
    }
    ctx.config.update(|c| c.interface.portrait_dashboard = on);
    crate::gui::refresh();
    Ok(if on {
        say("The dashboard stands on your upright monitor, behind your windows: the clock, what plays, your notes, the day so far.", "On your upright monitor, Sir, behind your windows.")
    } else {
        say("The dashboard is off.", "The dashboard is off, Sir.")
    })
}

/// What the dashboard shows beside the clock, gathered off the HUD's thread every few seconds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dash {
    /// The song that plays ("Title — Artist"), if one does.
    pub playing: Option<String>,
    /// The newest notes, newest first.
    pub notes: Vec<String>,
    /// Today's screen time: the day's total and the apps that took most of it.
    pub day: Option<(String, Vec<(String, String)>)>,
    /// The reminders that come next.
    pub next: Vec<String>,
    /// The sleep timer, whom he answers to, and other short states.
    pub states: Vec<String>,
    /// The newest notifications.
    pub notices: Vec<String>,
}

static DASH: Mutex<Option<Dash>> = Mutex::new(None);

pub fn dash() -> Dash {
    lock(&DASH).clone().unwrap_or_default()
}

/// Whom he answers to right now, in a few words (the HUD's indicator and the dashboard).
pub fn lock_state(lock_on: bool, voice_known: bool) -> String {
    if !lock_on {
        "ANSWERS TO EVERYONE".to_string()
    } else if crate::speaker_id::guests_welcome() {
        match crate::speaker_id::guests_until() {
            Some(until) => format!("GUESTS UNTIL {until}"),
            None => "GUESTS WELCOME".to_string(),
        }
    } else if voice_known {
        "ANSWERS TO YOU ALONE".to_string()
    } else {
        "LEARNING YOUR VOICE".to_string()
    }
}

/// Gathers what the dashboard shows (called every few seconds from the kit's background task).
pub fn gather(tools: &ToolContext) {
    // (For the day on the background he always is, and the dashboard on an upright monitor.)
    let playing = crate::music_lyrics::track().filter(|t| t.playing && !t.title.trim().is_empty()).map(|t| if t.artist.trim().is_empty() { t.title.clone() } else { format!("{} \u{2014} {}", t.title, t.artist) });
    let notes: Vec<String> = crate::kit::list("note").into_iter().rev().take(4).filter_map(|(_, v, _)| v["text"].as_str().map(str::to_string)).collect();
    let (apps, total) = tools.stark.features.bench.screen.today();
    let day = (total >= 60).then(|| (crate::screen_time::span(total), apps.iter().take(4).map(|(app, secs)| (app.clone(), crate::screen_time::span(*secs))).collect()));
    let mut reminders = tools.reminders.list();
    reminders.sort_by_key(|r| r.due_ms);
    let next: Vec<String> = reminders.iter().take(3).map(|r| format!("{}  {}", r.due().format("%a %H:%M"), r.text)).collect();
    let mut states = vec![lock_state(tools.config.read(|c| c.interface.voice_lock), crate::hud_feel::voice_known())];
    states.extend(crate::kit_notes::sleep_left().map(|left| left.to_uppercase()));
    if crate::kit_typing::dictating() {
        states.push("DICTATING".to_string());
    }
    let notices: Vec<String> = crate::hud_notify::recent(chrono::Local::now()).into_iter().take(3).map(|n| n.text).collect();
    *lock(&DASH) = Some(Dash { playing, notes, day, next, states, notices });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_goes_by_as_much_as_he_says() {
        for (said, by) in [("turn the brightness up by 10", 10), ("make the screen 20 percent darker", -20), ("turn the brightness down by twenty percent", -20), ("mach den bildschirm um 15 heller", 15)] {
            assert_eq!(brightness_command(said), Some(json!({"action": "step", "by": by, "monitors": "all"})), "{said}");
        }
        assert_eq!(brightness_command("set the brightness to 30 percent").unwrap()["action"], "set");
    }

    #[test]
    fn brightness_is_asked_for_by_level_step_and_monitor() {
        for (said, want) in [
            ("brightness 40", json!({"action": "set", "level": 40, "monitors": "all"})),
            ("set the brightness to 40 percent", json!({"action": "set", "level": 40, "monitors": "all"})),
            ("brightness of monitor 2 to 30", json!({"action": "set", "level": 30, "monitors": "2"})),
            ("helligkeit auf 60", json!({"action": "set", "level": 60, "monitors": "all"})),
            ("set the side monitors to 25 percent", json!({"action": "set", "level": 25, "monitors": "side"})),
            ("dim the side monitors", json!({"action": "set", "level": 20, "monitors": "side"})),
            ("dim my screens", json!({"action": "set", "level": 20, "monitors": "all"})),
            ("brighten the main monitor", json!({"action": "set", "level": 100, "monitors": "main"})),
            ("full brightness", json!({"action": "set", "level": 100, "monitors": "all"})),
            ("make the screens brighter", json!({"action": "step", "by": 15, "monitors": "all"})),
            ("monitors darker", json!({"action": "step", "by": -15, "monitors": "all"})),
            ("brightness down", json!({"action": "step", "by": -15, "monitors": "all"})),
            ("how bright are my monitors", json!({"action": "status"})),
            ("dim the left monitor", json!({"action": "set", "level": 20, "monitors": "left"})),
            ("set the left monitor to 40 percent", json!({"action": "set", "level": 40, "monitors": "left"})),
            ("set the brightness of the right monitor to 40", json!({"action": "set", "level": 40, "monitors": "right"})),
            ("make the right screen brighter", json!({"action": "step", "by": 15, "monitors": "right"})),
            ("dim the monitor on the left", json!({"action": "set", "level": 20, "monitors": "left"})),
            ("light up my portrait monitor", json!({"action": "set", "level": 100, "monitors": "upright"})),
            // (The one he names, not all of them; and a level said in words.)
            ("dim the right monitor to 40 percent", json!({"action": "set", "level": 40, "monitors": "right"})),
            ("turn down the left monitor to thirty five", json!({"action": "set", "level": 35, "monitors": "left"})),
            ("set the brightness to forty", json!({"action": "set", "level": 40, "monitors": "all"})),
            ("brightness up", json!({"action": "step", "by": 15, "monitors": "all"})),
        ] {
            assert_eq!(brightness_command(said), Some(want), "{said}");
        }
        // His HUD's own darkness, the volume and plain talk are not the monitors' brightness.
        for said in ["darker", "make it darker", "turn it up", "brightness 400", "the screen is too bright today", "dim the lights", "brighter"] {
            assert_eq!(brightness_command(said), None, "{said}");
        }
        assert_eq!((Which::of("the side monitors"), Which::of("monitor 3"), Which::of("my screens"), Which::of("the main monitor")), (Which::Side, Which::Number(3), Which::All, Which::Main));
        // Three monitors: the main one in the middle, an upright one to its left.
        let at = |index, name: &str, rect: [i32; 4]| Monitor { index, name: name.to_string(), rect, work: rect, primary: index == 1 };
        let there = [at(1, "DP-1", [1080, 187, 3640, 1627]), at(2, "HDMI-A-1", [0, 0, 1080, 1920]), at(3, "DP-2", [3640, 187, 6200, 1627])];
        for (said, want) in [("all", vec![1, 2, 3]), ("side", vec![2, 3]), ("main", vec![1]), ("left", vec![2]), ("right", vec![3]), ("upright", vec![2]), ("the upright monitor", vec![2]), ("my second monitor", vec![2]), ("all monitors but the main one", vec![2, 3]), ("5", vec![])] {
            assert_eq!(Which::of(said).picks(&there), want, "{said}");
        }
    }

    #[test]
    fn the_monitors_go_dark_and_come_back() {
        let light = |action: &str, monitors: &str| Some(json!({"action": action, "monitors": monitors}));
        for (said, want) in [
            ("turn off the screens", light("off", "all")),
            ("turn off all the screens", light("off", "all")),
            ("turn the monitors off", light("off", "all")),
            ("screens off", light("off", "all")),
            ("put my monitors to sleep", light("off", "all")),
            ("switch off my left monitor", light("off", "left")),
            ("turn off the monitor on the right", light("off", "right")),
            ("turn off monitor 2", light("off", "2")),
            ("black out the side monitors", light("off", "side")),
            ("turn off all monitors but the main one", light("off", "side")),
            ("make the left screen black", light("off", "left")),
            ("turn the left monitor back on", light("on", "left")),
            ("mach den linken bildschirm schwarz", light("off", "left")),
            ("schalte die bildschirme aus", light("off", "all")),
            ("mach den rechten monitor aus", light("off", "right")),
            ("bildschirm aus", light("off", "all")),
            ("turn the screens back on", light("on", "all")),
            ("turn on the screens again", light("on", "all")),
            ("wake up the monitors", light("on", "all")),
            ("schalte die monitore wieder an", light("on", "all")),
        ] {
            assert_eq!(brightness_command(said), want, "{said}");
        }
        for said in ["turn off screen sharing", "turn off the screen reader", "turn off the pc", "turn off the lights", "put the video on the left screen", "turn off the monitor stand light", "keep the screens on"] {
            assert_eq!(brightness_command(said), None, "{said}");
        }
    }

    /// KWin and X11 have the same names for the monitors, but not the same order.
    #[test]
    #[cfg(not(windows))]
    fn a_monitors_brightness_is_found_by_its_name() {
        let at = |index, name: &str| Monitor { index, name: name.to_string(), rect: [0, 0, 1, 1], work: [0, 0, 1, 1], primary: index == 1 };
        let told = br#"{"outputs":[{"name":"HDMI-A-1","brightness":0.4},{"name":"DP-2","brightness":1},{"name":"DP-1","brightness":0.75}]}"#;
        let read = ddc::levels(told, vec![at(1, "DP-1"), at(2, "HDMI-A-1"), at(3, "DP-2"), at(4, "eDP-1")]);
        assert_eq!(read.iter().map(|(m, level)| (m.index, level.as_ref().ok().copied())).collect::<Vec<_>>(), [(1, Some(75)), (2, Some(40)), (3, Some(100)), (4, None)]);
        assert!(ddc::levels(b"", vec![at(1, "DP-1")])[0].1.is_err());
    }

    #[test]
    fn a_layout_is_brought_back_by_name_and_the_bare_name_only_when_it_exists() {
        let _one = crate::kit::test_lock();
        // Saving one stays the older order (it captures the workspace as a protocol).
        assert_eq!(layout_command("save this layout as study"), None);
        assert!(matches!(crate::intents::parse("Save this layout as study"), Some(crate::intents::Intent::Tool { name: "manage_stark_protocol", .. })));
        assert_eq!(layout_command("list my layouts"), Some(json!({"action": "list"})));
        // Asked for in so many words: always (he says so when there is none of that name).
        assert_eq!(layout_command("restore my study layout"), Some(json!({"action": "restore", "name": "study"})));
        assert_eq!(layout_command("arrange my windows like study"), Some(json!({"action": "restore", "name": "study"})));
        // The bare name: "compact layout" is the HUD's own, "study layout" his once it exists.
        assert_eq!(layout_command("restore the default layout"), None);
        assert_eq!(layout_command("give me the compact layout"), None);
        assert_eq!(layout_command("compact layout"), None);
        assert_eq!(layout_command("study layout"), None);
        assert_eq!(layout_command("delete the study layout"), None);
        // Asked for as a desk layout in so many words, or with the name last ("Jay Layout
        // Standard", 2026-11-13): his by that name, kept or not. The HUD's own keep their meaning.
        assert_eq!(layout_command("restore the desk layout standard"), Some(json!({"action": "restore", "name": "standard"})));
        assert_eq!(layout_command("apply my desk layout work"), Some(json!({"action": "restore", "name": "work"})));
        assert_eq!(layout_command("layout standard"), Some(json!({"action": "restore", "name": "standard"})));
        assert_eq!(layout_command("layout gaming"), Some(json!({"action": "restore", "name": "gaming"})));
        for said in ["layout compact", "layout full", "layout orb", "layout default", "layout of the page", "layout study laden", "layout", "standard layout"] {
            assert_eq!(layout_command(said), None, "{said}");
        }
        crate::kit::put(LAYOUT, "study", &json!({"name": "study"})).unwrap();
        assert_eq!(layout_command("study layout"), Some(json!({"action": "restore", "name": "study"})));
        assert_eq!(layout_command("delete the study layout"), Some(json!({"action": "delete", "name": "study"})));
        assert_eq!(layout_command("compact layout"), None);
    }

    #[test]
    fn the_dashboard_is_asked_for_by_its_name_and_says_whom_he_answers_to() {
        assert_eq!(dashboard_command("portrait dashboard"), Some(json!({"on": true})));
        assert_eq!(dashboard_command("show the upright dashboard"), Some(json!({"on": true})));
        assert_eq!(dashboard_command("dashboard on my portrait monitor"), Some(json!({"on": true})));
        assert_eq!(dashboard_command("portrait dashboard off"), Some(json!({"on": false})));
        assert_eq!(dashboard_command("close the portrait dashboard"), Some(json!({"on": false})));
        assert_eq!(dashboard_command("open the dashboard"), None);
        crate::speaker_id::end_guests();
        assert_eq!(lock_state(false, true), "ANSWERS TO EVERYONE");
        assert_eq!(lock_state(true, true), "ANSWERS TO YOU ALONE");
        assert_eq!(lock_state(true, false), "LEARNING YOUR VOICE");
    }

    /// The monitors of this PC as they answer (read only: nothing is set).
    /// `cargo test --bin jai the_monitors_answer -- --ignored --nocapture`
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn the_monitors_answer_on_their_control_channel() {
        for level in ddc::read() {
            println!("monitor {}{}: {:?}", level.index, if level.primary { " (main)" } else { "" }, level.percent);
        }
    }
}
