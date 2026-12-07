//! KDE Plasma's own services over the session bus, for J.A.I. on Linux: KWin's screenshots and
//! window shortcuts, global keys (KGlobalAccel), the screens' brightness (PowerDevil), the lock
//! screen and notifications. A missing service (another desktop, a test container) is an error
//! for the caller to report, never a panic.

use std::collections::HashMap;
use std::sync::OnceLock;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const KGLOBALACCEL: &str = "org.kde.kglobalaccel";

/// The session bus, opened once.
pub fn bus() -> Result<&'static Connection, String> {
    static BUS: OnceLock<Result<Connection, String>> = OnceLock::new();
    BUS.get_or_init(|| Connection::session().map_err(|e| format!("no session bus: {e}"))).as_ref().map_err(Clone::clone)
}

/// One method call on the session bus: `call::<_, R>(service, path, interface, method, &(args,))`.
pub fn call<B, R>(service: &str, path: &str, interface: &str, method: &str, body: &B) -> Result<R, String>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    let reply = bus()?.call_method(Some(service), path, Some(interface), method, body).map_err(|e| e.to_string())?;
    reply.body().deserialize::<R>().map_err(|e| e.to_string())
}

/// One property of an object on the session bus.
pub fn property<T>(service: &str, path: &str, interface: &str, name: &str) -> Result<T, String>
where
    T: TryFrom<OwnedValue>,
    T::Error: Into<zbus::Error>,
{
    Proxy::new(bus()?, service, path, interface).and_then(|p| p.get_property(name)).map_err(|e| e.to_string())
}

/// Holds `name` on the session bus, or lets go of it. A name he holds is his while he lives:
/// the bus takes it back by itself when he ends, however he ends. (An error: another program
/// holds it, or there is no bus.)
pub fn hold(name: &str, held: bool) -> Result<(), String> {
    let bus = bus()?;
    if held { bus.request_name(name) } else { bus.release_name(name).map(drop) }.map_err(|e| e.to_string())
}

/// Whether another program holds `name` on the session bus.
pub fn held_elsewhere(name: &str) -> bool {
    let Ok(bus) = bus() else { return false };
    let owner = call::<_, String>("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetNameOwner", &(name,));
    owner.is_ok_and(|owner| bus.unique_name().is_none_or(|mine| mine.as_str() != owner))
}

/// Blocking work (a bus call, a process) off the async runtime: `win32::call`'s Linux twin.
pub async fn blocking<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
    tokio::task::spawn_blocking(f).await.map_err(|e| e.to_string())
}

// ------------------------------------------------------------------------------ shortcuts ----

/// Runs one of KWin's own shortcuts by its name ("Window Quick Tile Left", "Window to Next
/// Screen", "Window Close"): each acts on the window in front.
pub fn kwin_shortcut(name: &str) -> Result<(), String> {
    call::<_, ()>(KGLOBALACCEL, "/component/kwin", "org.kde.kglobalaccel.Component", "invokeShortcut", &(name,))
}

/// A key as Qt numbers it: `Alt+J`, `Ctrl+Alt+K`, `F9` … (KGlobalAccel's own coding). None for
/// a name it does not know.
pub fn qt_key(text: &str) -> Option<i32> {
    let mut code = 0;
    for part in text.split('+').map(str::trim) {
        code |= match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "strg" => 0x0400_0000,
            "alt" => 0x0800_0000,
            "shift" => 0x0200_0000,
            "win" | "super" | "meta" => 0x1000_0000,
            "space" => 0x20,
            "enter" | "return" => 0x0100_0004,
            "insert" => 0x0100_0006,
            "pause" => 0x0100_0008,
            "home" => 0x0100_0010,
            "end" => 0x0100_0011,
            "pageup" => 0x0100_0016,
            "pagedown" => 0x0100_0017,
            "scrolllock" => 0x0100_0026,
            // (The number pad's digits: Qt's KeypadModifier with the digit.)
            key if key.len() == 4 && key.starts_with("num") && key.as_bytes()[3].is_ascii_digit() => 0x2000_0000 | i32::from(key.as_bytes()[3]),
            key if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() => key.to_ascii_uppercase().as_bytes()[0] as i32,
            key => match key.strip_prefix('f').and_then(|n| n.parse::<i32>().ok()) {
                Some(n @ 1..=24) => 0x0100_0030 + n - 1,
                _ => return None,
            },
        };
    }
    (code & 0x01FF_FFFF != 0).then_some(code)
}

const ACCEL_API: &str = "org.kde.KGlobalAccel";

/// Registers J.A.I.'s global key `action` with KDE (it then shows in System Settings › Shortcuts,
/// where Sir may give it other keys too) with the keys `codes` (Qt numbers; none: no key), by
/// KGlobalAccel's `flags` in turn, and says whether KDE gave them (it refuses a key another
/// program has).
pub fn set_global_key(action: &str, friendly: &str, codes: &[i32], flags: &[u32]) -> Result<bool, String> {
    let id = key_name(action, friendly);
    call::<_, ()>(KGLOBALACCEL, "/kglobalaccel", ACCEL_API, "doRegister", &(&id,))?;
    let sequence: Vec<(Vec<i32>,)> = codes.iter().map(|code| (vec![*code],)).collect();
    let mut given = Vec::new();
    for flag in flags {
        given = call::<_, Vec<(Vec<i32>,)>>(KGLOBALACCEL, "/kglobalaccel", ACCEL_API, "setShortcutKeys", &(&id, &sequence, *flag))?;
    }
    Ok(codes.is_empty() || !given.is_empty())
}

/// An action's name as KGlobalAccel takes it: a list of strings ("as" on the bus). (A Rust array
/// of four is a struct of four there, "(ssss)": KDE knew no such method, and he had no global
/// key on Linux.)
fn key_name<'a>(action: &'a str, friendly: &'a str) -> Vec<&'a str> {
    vec!["jai", action, "J.A.I.", friendly]
}

/// Holds back every global key (while the Hotkeys window waits for a new one, as KDE's own
/// key fields do), or gives them back.
pub fn block_global_keys(block: bool) -> Result<(), String> {
    call::<_, ()>(KGLOBALACCEL, "/kglobalaccel", ACCEL_API, "blockGlobalShortcuts", &(block,))
}

/// Calls `pressed` with the action's name each time one of J.A.I.'s global keys is pressed
/// (`set_global_key` registered them first), on a thread of its own.
pub fn listen_global_keys(pressed: impl Fn(&str) + Send + 'static) -> Result<(), String> {
    let component: OwnedObjectPath = call(KGLOBALACCEL, "/kglobalaccel", ACCEL_API, "getComponent", &("jai",))?;
    let proxy = Proxy::new(bus()?, KGLOBALACCEL, component, "org.kde.kglobalaccel.Component").map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("jai-keys".into())
        .spawn(move || {
            let Ok(signals) = proxy.receive_signal("globalShortcutPressed") else { return };
            for signal in signals {
                if let Ok((_, action, _)) = signal.body().deserialize::<(String, String, i64)>() {
                    pressed(&action);
                }
            }
        })
        .map(drop)
        .map_err(|e| e.to_string())
}

// ----------------------------------------------------------------------------- screenshots ----

/// What a screenshot takes.
#[derive(Debug, Clone, PartialEq)]
pub enum Shot {
    /// Every monitor, as they stand side by side.
    Workspace,
    /// One monitor by its output name ("DP-1").
    Screen(String),
    /// The window in front.
    ActiveWindow,
}

/// A screenshot through KWin (his own windows left out), else through Spectacle.
pub fn screenshot(shot: &Shot) -> Result<image::RgbaImage, String> {
    kwin_shot(shot, true).or_else(|kwin| spectacle(shot).map_err(|spectacle| format!("{kwin}; {spectacle}")))
}

/// Every monitor as KWin composes it, his own windows in the picture. Where KWin draws nothing,
/// the picture is clear.
pub fn composed() -> Result<image::RgbaImage, String> {
    kwin_shot(&Shot::Workspace, false).or_else(|kwin| spectacle(&Shot::Workspace).map_err(|spectacle| format!("{kwin}; {spectacle}")))
}

fn kwin_shot(shot: &Shot, without_me: bool) -> Result<image::RgbaImage, String> {
    use std::os::fd::{FromRawFd, OwnedFd};
    let mut ends = [0; 2];
    // SAFETY: pipe2 fills two descriptors on success; each is owned exactly once below.
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    // SAFETY: both were just opened by pipe2 and are owned by nothing else.
    let (read, write) = unsafe { (OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1])) };
    // (A window with its title bar and no shadow: the frame the window list places, so what is
    // read on it can be marked where it stands.)
    let options: HashMap<&str, Value> = HashMap::from([
        ("native-resolution", true.into()),
        ("include-cursor", false.into()),
        ("hide-caller-windows", without_me.into()),
        ("include-decoration", true.into()),
        ("include-shadow", false.into()),
    ]);
    let pipe = zbus::zvariant::Fd::from(&write);
    let (service, path, api) = ("org.kde.KWin.ScreenShot2", "/org/kde/KWin/ScreenShot2", "org.kde.KWin.ScreenShot2");
    let results: HashMap<String, OwnedValue> = match shot {
        Shot::Workspace => call(service, path, api, "CaptureWorkspace", &(&options, pipe)),
        Shot::Screen(name) => call(service, path, api, "CaptureScreen", &(name.as_str(), &options, pipe)),
        Shot::ActiveWindow => call(service, path, api, "CaptureActiveWindow", &(&options, pipe)),
    }?;
    // (KWin writes the pixels after its answer; the copy kept here would hold the pipe open.)
    drop(write);
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::fs::File::from(read), &mut bytes).map_err(|e| e.to_string())?;
    let number = |key: &str| results.get(key).and_then(|v| u32::try_from(v.try_clone().ok()?).ok()).ok_or_else(|| format!("KWin's screenshot has no {key}"));
    raw_image(&bytes, number("width")?, number("height")?, number("stride")?, number("format")?)
}

/// KWin's raw pixels (a QImage's format number) as RGBA.
fn raw_image(bytes: &[u8], width: u32, height: u32, stride: u32, format: u32) -> Result<image::RgbaImage, String> {
    // QImage: 4 RGB32, 5 ARGB32, 6 ARGB32 premultiplied (B G R A in memory); 16 RGBX8888,
    // 17 RGBA8888, 18 RGBA8888 premultiplied (R G B A in memory).
    let bgra = match format {
        4..=6 => true,
        16..=18 => false,
        other => return Err(format!("KWin's screenshot came in an unknown format ({other})")),
    };
    let opaque = matches!(format, 4 | 16);
    let (w, h, stride) = (width as usize, height as usize, stride as usize);
    if stride < w * 4 || bytes.len() < stride * h.saturating_sub(1) + w * 4 {
        return Err("KWin's screenshot came short".into());
    }
    let mut out = Vec::with_capacity(w * h * 4);
    for row in bytes.chunks(stride).take(h) {
        for px in row[..w * 4].chunks_exact(4) {
            let (r, b) = if bgra { (px[2], px[0]) } else { (px[0], px[2]) };
            out.extend_from_slice(&[r, px[1], b, if opaque { 255 } else { px[3] }]);
        }
    }
    image::RgbaImage::from_raw(width, height, out).ok_or_else(|| "KWin's screenshot did not fit its size".into())
}

/// Spectacle, KDE's screenshot program, without its window or notification.
fn spectacle(shot: &Shot) -> Result<image::RgbaImage, String> {
    let file = std::env::temp_dir().join(format!("jai-shot-{}.png", std::process::id()));
    let what = match shot {
        Shot::ActiveWindow => "--activewindow",
        Shot::Screen(_) => "--current",
        _ => "--fullscreen",
    };
    let ran = std::process::Command::new("spectacle").args(["--background", "--nonotify", what, "--output"]).arg(&file).status();
    let picture = match ran {
        Ok(status) if status.success() => image::open(&file).map(|p| p.to_rgba8()).map_err(|e| format!("Spectacle's picture: {e}")),
        Ok(_) => Err("Spectacle could not take the picture".into()),
        Err(_) => Err("no screenshot service (KWin or Spectacle)".into()),
    };
    let _ = std::fs::remove_file(&file);
    picture
}

// ---------------------------------------------------------------------------- brightness ----

/// A screen PowerDevil dims: its bus name, label ("Built-in screen", the monitor's model),
/// whether it is the laptop's own, and its brightness out of its maximum.
#[derive(Debug, Clone, PartialEq)]
pub struct Screen {
    pub name: String,
    pub label: String,
    pub internal: bool,
    pub value: i32,
    pub max: i32,
}

const BRIGHTNESS: &str = "org.kde.ScreenBrightness";

/// The screens whose brightness KDE controls (the laptop's own and, over DDC/CI, monitors).
pub fn screens() -> Result<Vec<Screen>, String> {
    let names: Vec<String> = property(BRIGHTNESS, "/org/kde/ScreenBrightness", BRIGHTNESS, "DisplaysDBusNames")?;
    names
        .into_iter()
        .map(|name| {
            let path = format!("/org/kde/ScreenBrightness/{name}");
            let api = "org.kde.ScreenBrightness.Display";
            Ok(Screen {
                label: property(BRIGHTNESS, &path, api, "Label")?,
                internal: property(BRIGHTNESS, &path, api, "IsInternal")?,
                value: property(BRIGHTNESS, &path, api, "Brightness")?,
                max: property(BRIGHTNESS, &path, api, "MaxBrightness")?,
                name,
            })
        })
        .collect()
}

/// Sets one screen's brightness (0 ..= its maximum) without KDE's on-screen indicator.
pub fn set_brightness(name: &str, value: i32) -> Result<(), String> {
    call::<_, ()>(BRIGHTNESS, &format!("/org/kde/ScreenBrightness/{name}"), "org.kde.ScreenBrightness.Display", "SetBrightness", &(value, 1u32))
}

// ----------------------------------------------------------------- Plasma's wallpaper ----

/// The wallpaper of Plasma's desktop on screen `screen` (Plasma's numbering, in the activity in
/// use): its plugin, and the setting `Before` (his own plugin keeps Sir's wallpaper there). None
/// where Plasma has no such screen.
pub fn plasma_wallpaper(screen: u32) -> Result<Option<(String, Option<String>)>, String> {
    let settings: HashMap<String, OwnedValue> = call("org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "wallpaper", &(screen,))?;
    let text = |key: &str| settings.get(key).and_then(|v| <&str>::try_from(v).ok()).map(str::to_string);
    Ok(text("wallpaperPlugin").filter(|p| !p.is_empty()).map(|plugin| (plugin, text("Before"))))
}

/// Gives Plasma's desktop on screen `screen` the wallpaper `plugin`, with these of its settings
/// (the others, and every other wallpaper's, stay as they are).
pub fn set_plasma_wallpaper(plugin: &str, settings: &[(&str, &str)], screen: u32) -> Result<(), String> {
    let settings: HashMap<&str, Value> = settings.iter().map(|&(key, value)| (key, Value::from(value))).collect();
    call::<_, ()>("org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "setWallpaper", &(plugin, settings, screen))
}

/// Plasma's screens with a desktop in the activity in use, as Plasma numbers them: each with
/// its wallpaper's plugin and its place (x, y, width, height, in Plasma's own units).
pub fn plasma_screens() -> Result<Vec<(u32, String, [f64; 4])>, String> {
    // (Plasma's own console language: the one way it tells where its screens are.)
    const ASK: &str = r#"print(desktops().filter(d => d.screen >= 0).map(d => { const g = screenGeometry(d.screen); return [d.screen, d.wallpaperPlugin, g.x, g.y, g.width, g.height].join(" "); }).join("\n"))"#;
    call::<_, String>("org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "evaluateScript", &(ASK,)).map(|told| screens_told(&told))
}

/// What Plasma printed for `plasma_screens`: a screen a line, "number plugin x y width height".
fn screens_told(told: &str) -> Vec<(u32, String, [f64; 4])> {
    let mut screens: Vec<(u32, String, [f64; 4])> = Vec::new();
    for line in told.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let &[number, plugin, x, y, w, h] = words.as_slice() else { continue };
        let place = [x, y, w, h].map(|n| n.parse::<f64>().ok().filter(|n| n.is_finite()));
        if let (Ok(number), [Some(x), Some(y), Some(w), Some(h)]) = (number.parse::<u32>(), place) {
            if w > 0.0 && h > 0.0 && screens.iter().all(|(known, ..)| *known != number) {
                screens.push((number, plugin.to_string(), [x, y, w, h]));
            }
        }
    }
    screens
}

// ------------------------------------------------------------------------ KWin's scripts ----

const KWIN: &str = "org.kde.KWin";
const SCRIPTING: &str = "org.kde.kwin.Scripting";

/// Has KWin run the script in `file` under the name `name` (one of that name it still holds
/// goes first); it stays, with what it listens to, until `kwin_unload`. KWin numbers a script
/// by how many it holds, and a program runs and stops its script under that number: with one
/// let go of, the next gets the number of one KWin still holds. So where his number is
/// another's, `start` runs his script (with every other not running yet), and where a script
/// before his has gone at once, his is loaded anew: its number would be the next script's,
/// and that one's owner would stop his. (OpenDeck loads a script every second: his `run` was
/// one of theirs, for a file long gone, so he stood over the desktop when the monitors woke
/// and left it a breath see-through as he quit, 2026-12-05.)
pub fn kwin_script(name: &str, file: &std::path::Path) -> Result<(), String> {
    /// (Longer than a program takes to load a script, run it and let go of it.)
    const SETTLED: std::time::Duration = std::time::Duration::from_millis(120);
    let objects = || call::<_, String>(KWIN, "/Scripting", "org.freedesktop.DBus.Introspectable", "Introspect", &()).unwrap_or_default();
    for _ in 0..3 {
        kwin_unload(name);
        let taken = objects();
        let id: i32 = call(KWIN, "/Scripting", SCRIPTING, "loadScript", &(file.to_string_lossy().as_ref(), name))?;
        if id < 0 {
            return Err(format!("KWin did not take the script {}", file.display()));
        }
        // (Those before his, told before and after KWin took his: one may have come in between.)
        let before = format!("{taken}{}", objects());
        if numbered(&taken, id) || call::<_, ()>(KWIN, &format!("/Scripting/Script{id}"), "org.kde.kwin.Script", "run", &()).is_err() {
            // (`start` reads KWin's settings anew, a moment of its one thread: only here.)
            return call(KWIN, "/Scripting", SCRIPTING, "start", &());
        }
        std::thread::sleep(SETTLED);
        if !went_before(&before, &objects(), id) {
            break;
        }
    }
    Ok(())
}

/// Whether KWin's objects (`/Scripting`, as it tells them) hold a script under the number `id`.
fn numbered(objects: &str, id: i32) -> bool {
    objects.contains(&format!("<node name=\"Script{id}\"/>"))
}

/// Whether a script numbered below `id` in `before` is gone in `now`: one KWin held before his.
fn went_before(before: &str, now: &str, id: i32) -> bool {
    (0..id).any(|n| numbered(before, n) && !numbered(now, n))
}

/// Whether KWin still holds the script `name`.
pub fn kwin_script_loaded(name: &str) -> bool {
    call(KWIN, "/Scripting", SCRIPTING, "isScriptLoaded", &(name,)).unwrap_or(false)
}

/// KWin lets go of the script `name` and of what it listened to.
pub fn kwin_unload(name: &str) {
    let _ = call::<_, bool>(KWIN, "/Scripting", SCRIPTING, "unloadScript", &(name,));
}

// ------------------------------------------------------------------------- the session ----

/// Whether the screen is locked (KDE's screen locker answers on the freedesktop name).
pub fn screen_locked() -> Option<bool> {
    call("org.freedesktop.ScreenSaver", "/ScreenSaver", "org.freedesktop.ScreenSaver", "GetActive", &()).ok()
}

/// A desktop notification from J.A.I. (KDE shows it in its corner and keeps it in the history).
pub fn notify(summary: &str, body: &str) -> Result<(), String> {
    let hints: HashMap<&str, Value> = HashMap::new();
    let none: Vec<&str> = Vec::new();
    call::<_, u32>("org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications", "Notify", &("J.A.I.", 0u32, "", summary, body, none, hints, -1i32)).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_gone_before_his_is_told_by_kwins_numbers() {
        let objects = |ids: &[i32]| ids.iter().map(|n| format!("  <node name=\"Script{n}\"/>\n")).collect::<String>();
        assert!(numbered(&objects(&[0, 2]), 2) && !numbered(&objects(&[0, 12]), 1) && !numbered("", 0));
        assert!(went_before(&objects(&[0, 1]), &objects(&[0, 2]), 2), "the one before his is gone: the next script gets his number");
        assert!(!went_before(&objects(&[0]), &objects(&[0, 1]), 1), "his own is new, none is gone");
        assert!(!went_before(&objects(&[0, 3]), &objects(&[0]), 2), "one after his is none of his concern");
        assert!(!went_before("", "", 5), "KWin told nothing: nothing is known to be gone");
    }

    #[test]
    fn keys_are_coded_the_way_kde_codes_them() {
        assert_eq!(qt_key("Alt+J"), Some(0x0800_004A));
        assert_eq!(qt_key("Ctrl+Alt+K"), Some(0x0C00_004B));
        assert_eq!(qt_key("ctrl + shift + f9"), Some(0x0600_0000 | 0x0100_0038));
        assert_eq!(qt_key("Alt"), None, "a modifier alone is no key");
        assert_eq!(qt_key("Alt+Banana"), None);
        assert_eq!(qt_key("Pause"), Some(0x0100_0008));
        assert_eq!(qt_key("Alt+PageDown"), Some(0x0800_0000 | 0x0100_0017));
        assert_eq!(qt_key("Ctrl+Num5"), Some(0x0400_0000 | 0x2000_0000 | 0x35));
        // Every key the Hotkeys window can keep has its number here.
        for vk in 0..=0xFF {
            if let Some(name) = crate::hotkeys::spec(crate::hotkeys::CTRL, vk) {
                assert!(qt_key(&name).is_some(), "{name}");
            }
        }
    }

    #[test]
    fn kwins_raw_pixels_become_rgba_in_either_order() {
        // Two pixels a row, stride padded to 12 bytes: red then half-transparent green.
        let bgra = [0, 0, 255, 255, 0, 255, 0, 128, 9, 9, 9, 9];
        let picture = raw_image(&bgra, 2, 1, 12, 6).unwrap();
        assert_eq!(picture.get_pixel(0, 0).0, [255, 0, 0, 255]);
        assert_eq!(picture.get_pixel(1, 0).0, [0, 255, 0, 128]);
        let rgbx = [255, 0, 0, 7, 0, 255, 0, 7];
        assert_eq!(raw_image(&rgbx, 2, 1, 8, 16).unwrap().get_pixel(0, 0).0, [255, 0, 0, 255], "RGBX is opaque");
        assert!(raw_image(&rgbx, 2, 2, 8, 16).is_err(), "too few bytes for two rows");
        assert!(raw_image(&rgbx, 2, 1, 8, 13).is_err(), "RGB888 is not read");
    }

    /// KGlobalAccel takes an action's name as a list of strings. (He sent a struct of four, KDE
    /// knew no such method, and none of his global keys worked on Linux.)
    #[test]
    fn a_global_keys_name_goes_to_kde_as_a_list_of_strings() {
        use zbus::zvariant::DynamicType;
        let id = key_name("mic", "Microphone on / off");
        assert_eq!(id, ["jai", "mic", "J.A.I.", "Microphone on / off"]);
        assert_eq!((&id,).dynamic_signature().to_string(), "(as)", "doRegister takes as");
        let sequence: Vec<(Vec<i32>,)> = vec![(vec![0x0C00_004A],)];
        assert_eq!((&id, &sequence, 4u32).dynamic_signature().to_string(), "(asa(ai)u)", "setShortcutKeys takes as, a(ai), u");
    }

    #[test]
    fn plasmas_screens_are_read_a_line_each() {
        // (Sir's three: the first in the middle, one to its right, one upright on the left.)
        let told = "0 org.kde.image 1080 187 2560 1440\n1 org.kde.image 3640 187 2560 1440\n2 org.jai.background 0 0 1080 1920\n";
        assert_eq!(
            screens_told(told),
            vec![(0, "org.kde.image".to_string(), [1080.0, 187.0, 2560.0, 1440.0]), (1, "org.kde.image".to_string(), [3640.0, 187.0, 2560.0, 1440.0]), (2, "org.jai.background".to_string(), [0.0, 0.0, 1080.0, 1920.0])]
        );
        // A scaled screen counts in fractions; a screen named twice (two activities) counts once.
        assert_eq!(screens_told("0 org.kde.image 0 0 1706.67 960\n0 org.kde.color 0 0 1706.67 960"), vec![(0, "org.kde.image".to_string(), [0.0, 0.0, 1706.67, 960.0])]);
        // What is no such line is left out: an error's text, a desktop with no wallpaper, no size.
        assert_eq!(screens_told("Error: desktops is not defined\n0  0 0 1920 1080\n1 org.kde.image 0 0 0 0\n2 org.kde.image a b c d\n"), vec![]);
    }
}
