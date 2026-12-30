//! Window management: focus / minimise / maximise / restore / full screen / close / snap / show
//! desktop. Windows uses native Win32; Linux uses KDE Plasma's own window list and KWin's
//! shortcuts (`plasma`, `kde`), else Hyprland (`hyprctl`) or X11 (`wmctrl` + `xdotool`).
//!
//! JAI's own windows are never a target unless Sir names JAI: without a name an action goes
//! to the app the conversation is about or the window Sir was working in (see `focus`).

use crate::apps;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    Focus,
    Minimize,
    Maximize,
    Restore,
    /// True full screen: maximised, then the app's own full-screen hotkey (F11 for browsers).
    Fullscreen,
    ExitFullscreen,
    Close,
    /// Ctrl+W: the browser tab JAI just opened, not the whole window.
    CloseTab,
    SnapLeft,
    SnapRight,
    SnapTop,
    SnapBottom,
    SnapTopLeft,
    SnapTopRight,
    SnapBottomLeft,
    SnapBottomRight,
    /// "Make it bigger / smaller": the window grows or shrinks by a fifth around its centre.
    Bigger,
    Smaller,
    /// A little further (`window_shape`), another size, or above every other window from now on.
    NudgeLeft,
    NudgeRight,
    NudgeUp,
    NudgeDown,
    Half,
    Double,
    Wider,
    Narrower,
    Taller,
    Shorter,
    OnTop,
    NotOnTop,
    MinimizeAll,
    ShowDesktop,
}

impl WindowAction {
    pub fn parse(raw: &str) -> Option<Self> {
        let a = raw.trim().to_lowercase().replace([' ', '-'], "_");
        Some(match a.as_str() {
            "focus" | "activate" | "switch" | "switch_to" | "bring_to_front" | "fokus" => Self::Focus,
            "minimize" | "minimise" | "hide" | "minimieren" => Self::Minimize,
            "maximize" | "maximise" | "maximieren" => Self::Maximize,
            "fullscreen" | "full_screen" | "go_fullscreen" | "enter_fullscreen" | "vollbild" => Self::Fullscreen,
            "exit_fullscreen" | "leave_fullscreen" | "unfullscreen" | "exit_full_screen" | "end_fullscreen" | "vollbild_beenden" => {
                Self::ExitFullscreen
            }
            "restore" | "unminimize" | "wiederherstellen" => Self::Restore,
            "close" | "close_window" | "schliessen" | "schließen" => Self::Close,
            "close_tab" | "tab_schliessen" | "tab_schließen" => Self::CloseTab,
            "snap_left" | "left" | "links" => Self::SnapLeft,
            "snap_right" | "right" | "rechts" => Self::SnapRight,
            "snap_top" | "top" | "up" | "oben" => Self::SnapTop,
            "snap_bottom" | "bottom" | "down" | "unten" => Self::SnapBottom,
            "snap_top_left" | "top_left" | "oben_links" => Self::SnapTopLeft,
            "snap_top_right" | "top_right" | "oben_rechts" => Self::SnapTopRight,
            "snap_bottom_left" | "bottom_left" | "unten_links" => Self::SnapBottomLeft,
            "snap_bottom_right" | "bottom_right" | "unten_rechts" => Self::SnapBottomRight,
            "bigger" | "larger" | "grow" | "enlarge" | "make_bigger" | "größer" | "groesser" | "vergrößern" => Self::Bigger,
            "smaller" | "shrink" | "make_smaller" | "kleiner" | "verkleinern" => Self::Smaller,
            "nudge_left" => Self::NudgeLeft,
            "nudge_right" => Self::NudgeRight,
            "nudge_up" => Self::NudgeUp,
            "nudge_down" => Self::NudgeDown,
            "half" => Self::Half,
            "double" => Self::Double,
            "wider" => Self::Wider,
            "narrower" => Self::Narrower,
            "taller" => Self::Taller,
            "shorter" => Self::Shorter,
            "on_top" | "keep_on_top" => Self::OnTop,
            "not_on_top" => Self::NotOnTop,
            "minimize_all" | "minimise_all" | "minimize_all_windows" => Self::MinimizeAll,
            "show_desktop" | "desktop" | "toggle_desktop" => Self::ShowDesktop,
            _ => return None,
        })
    }

    /// The half or quarter of the screen a snap takes: KWin's word for it, and the part in halves (x, y, width, height).
    fn part(self) -> Option<(&'static str, [i32; 4])> {
        Some(match self {
            Self::SnapLeft => ("Left", [0, 0, 1, 2]),
            Self::SnapRight => ("Right", [1, 0, 1, 2]),
            Self::SnapTop => ("Top", [0, 0, 2, 1]),
            Self::SnapBottom => ("Bottom", [0, 1, 2, 1]),
            Self::SnapTopLeft => ("Top Left", [0, 0, 1, 1]),
            Self::SnapTopRight => ("Top Right", [1, 0, 1, 1]),
            Self::SnapBottomLeft => ("Bottom Left", [0, 1, 1, 1]),
            Self::SnapBottomRight => ("Bottom Right", [1, 1, 1, 1]),
            _ => return None,
        })
    }

    /// Another place or size about where it stands (`aside::reshape`).
    fn shapes(self) -> bool {
        matches!(self, Self::NudgeLeft | Self::NudgeRight | Self::NudgeUp | Self::NudgeDown | Self::Half | Self::Double | Self::Wider | Self::Narrower | Self::Taller | Self::Shorter)
    }

    /// Acts on the whole desktop, not on one window.
    pub fn is_global(self) -> bool {
        matches!(self, Self::MinimizeAll | Self::ShowDesktop)
    }

    pub fn past_tense(&self) -> &'static str {
        match self {
            Self::Focus => "focused",
            Self::Minimize => "minimised",
            Self::Maximize => "maximised",
            Self::Restore => "restored",
            Self::Fullscreen => "put in full screen",
            Self::ExitFullscreen => "took out of full screen",
            Self::Close => "closed",
            Self::CloseTab => "closed the tab in",
            Self::SnapLeft => "snapped to the left",
            Self::SnapRight => "snapped to the right",
            Self::SnapTop => "snapped to the top",
            Self::SnapBottom => "snapped to the bottom",
            Self::SnapTopLeft => "put in the top left corner:",
            Self::SnapTopRight => "put in the top right corner:",
            Self::SnapBottomLeft => "put in the bottom left corner:",
            Self::SnapBottomRight => "put in the bottom right corner:",
            Self::Bigger => "enlarged",
            Self::Smaller => "made smaller",
            Self::NudgeLeft | Self::NudgeRight | Self::NudgeUp | Self::NudgeDown => "moved",
            Self::Half | Self::Double | Self::Wider | Self::Narrower | Self::Taller | Self::Shorter => "resized",
            Self::OnTop => "kept on top from now on:",
            Self::NotOnTop => "no longer kept on top:",
            Self::MinimizeAll => "minimised everything",
            Self::ShowDesktop => "toggled the desktop",
        }
    }
}

/// Which window an action is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowTarget {
    /// Sir named it ("minimise Spotify"): every matching window for minimise, restore and close.
    Named(String),
    /// The app the conversation is about ("full screen" right after "open Discord"): its top
    /// window only.
    Focus(String),
    /// A window captured earlier: the one Sir was working in right before he spoke or typed.
    /// `id` is the native handle (0 where there is none, e.g. Linux).
    Handle { id: isize, title: String, process: String },
    /// The window Sir is working in now (never one of JAI's own).
    Active,
}

impl WindowTarget {
    /// "Spotify", "the window 'YouTube - Google Chrome'", "the active window".
    pub fn describe(&self) -> String {
        match self {
            Self::Named(t) | Self::Focus(t) => apps::display_name(t),
            Self::Handle { title, .. } => format!("the window '{}'", short_title(title)),
            Self::Active => "the active window".into(),
        }
    }

    fn names_jai(&self) -> bool {
        matches!(self, Self::Named(t) | Self::Focus(t) if crate::tools::names_jai(t))
    }
}

fn short_title(title: &str) -> String {
    title.chars().take(60).collect()
}

/// How well a window is the one `target` names: 3 it is that program, 2 its program is called
/// something like it, 1 its title says it ("close YouTube"), 0 it is not.
fn fit(target: &str, process: &str, title: &str) -> u8 {
    fit_beside(target, process, title, crate::appindex::is_called)
}

fn fit_beside(target: &str, process: &str, title: &str, installed: impl Fn(&str) -> bool) -> u8 {
    let t = apps::normalize(target);
    let (process, compact) = (process.to_lowercase(), t.replace(' ', ""));
    if t.is_empty() {
        0
    } else if process == compact || process.replace(['-', '_'], "") == compact || apps::find_spec(&t).is_some_and(|spec| spec.processes.iter().any(|p| process == *p)) {
        3
    } else if says(&process, &compact) {
        2
    } else {
        // (A browser's tab on Steam is no window of the Steam he has. A web app in a window of its
        // own is one: "chrome-agimnkij…-default".)
        let web_app = process.starts_with("crx_") || process.contains("-default") || process.contains("-profile");
        u8::from(says(&title.to_lowercase(), &t) && (web_app || !(crate::read_later::is_browser(&process) && installed(&t))))
    }
}

/// Whether `text` holds a name: a short one only as a word of its own ("obs" is not "obsidian").
fn says(text: &str, name: &str) -> bool {
    name.len() > 3 && text.contains(name) || text.split(|c: char| !c.is_alphanumeric()).any(|word| word == name)
}

/// Of `windows` those that fit best: "minimise Spotify" is Spotify, not the browser whose tab
/// is about it too.
fn best<W>(windows: impl IntoIterator<Item = W>, fit: impl Fn(&W) -> u8) -> Vec<W> {
    let fitting: Vec<(u8, W)> = windows.into_iter().map(|w| (fit(&w), w)).collect();
    let most = fitting.iter().map(|(fit, _)| *fit).max().unwrap_or(0);
    fitting.into_iter().filter(|(fit, _)| *fit == most && most > 0).map(|(_, w)| w).collect()
}

/// The hotkey that toggles an app's own full screen: F11 for browsers, editors, file managers and
/// most apps; Discord uses Ctrl+Shift+F.
fn uses_ctrl_shift_f(process: &str) -> bool {
    matches!(process, "discord" | "discordcanary" | "discordptb")
}

#[cfg(windows)]
pub async fn manage(action: WindowAction, target: WindowTarget) -> Result<String, String> {
    use crate::win32::{self, WindowCmd};

    crate::win32::call(move || {
        match action {
            WindowAction::MinimizeAll => return win32::taskbar_command(419).map(|_| "Minimised all windows.".to_string()),
            WindowAction::ShowDesktop => return win32::taskbar_command(407).map(|_| "Toggled the desktop.".to_string()),
            _ => {}
        }
        let mut chosen = find_windows(&target)?;
        // A name Sir said covers all of its windows for these; everything else is the top one.
        let all = matches!(target, WindowTarget::Named(_)) && matches!(action, WindowAction::Minimize | WindowAction::Restore | WindowAction::Close);
        if !all {
            chosen.truncate(1);
        }
        let mut note = None;
        for w in &chosen {
            match action {
                WindowAction::Focus => win32::focus(w.hwnd),
                WindowAction::Minimize => win32::show_window(w.hwnd, WindowCmd::Minimize),
                WindowAction::Maximize => {
                    win32::show_window(w.hwnd, WindowCmd::Maximize);
                    win32::focus(w.hwnd);
                }
                WindowAction::Restore => win32::show_window(w.hwnd, WindowCmd::Restore),
                WindowAction::Fullscreen => note = Some(fullscreen(w)?),
                WindowAction::ExitFullscreen => note = Some(exit_fullscreen(w)?),
                WindowAction::Close => {
                    if !win32::close_window(w.hwnd) {
                        return Err("That window waits for an answer of yours first, Sir.".into());
                    }
                }
                WindowAction::CloseTab => {
                    bring_to_front(w)?;
                    win32::send_chord(&[win32::VK_CONTROL], win32::VK_W)?;
                }
                how if how.part().is_some() => win32::snap(w.hwnd, how.part().unwrap_or_default().1)?,
                WindowAction::Bigger => win32::place(w.hwnd, win32::Placement::Scale(1.25))?,
                WindowAction::Smaller => win32::place(w.hwnd, win32::Placement::Scale(0.8))?,
                WindowAction::OnTop | WindowAction::NotOnTop => win32::keep_on_top(w.hwnd, action == WindowAction::OnTop)?,
                how if how.shapes() => crate::aside::reshape(w.hwnd, how)?,
                _ => {}
            }
        }
        if let Some(note) = note {
            return Ok(note);
        }
        let title = short_title(&chosen[0].title);
        Ok(if chosen.len() > 1 {
            format!("{} {} windows (e.g. '{title}').", capitalize(action.past_tense()), chosen.len())
        } else {
            format!("{} '{title}'.", capitalize(action.past_tense()))
        })
    })
    .await?
}

/// The windows a target means, top of the Z-order first (JAI's own only when he is named).
/// Synchronous: call it on the Win32 worker thread.
#[cfg(windows)]
pub fn find_windows(target: &WindowTarget) -> Result<Vec<crate::win32::WindowInfo>, String> {
    use crate::win32;
    let allow_jai = target.names_jai();
    let candidates = || win32::app_windows().into_iter().filter(move |w| allow_jai || !win32::is_jai_window(w));
    let chosen: Vec<win32::WindowInfo> = match target {
        WindowTarget::Named(t) | WindowTarget::Focus(t) if the_game(t) => best(candidates(), |w| of_the_game(w.pid, &w.process, &w.title)),
        WindowTarget::Named(t) | WindowTarget::Focus(t) => best(candidates(), |w| fit(t, &w.process, &w.title)),
        // (One by its handle: his own too, when Sir's finger is on it.)
        WindowTarget::Handle { id, .. } if win32::is_window(*id) => win32::app_windows().into_iter().filter(|w| w.hwnd == *id).collect(),
        WindowTarget::Handle { .. } => Vec::new(),
        WindowTarget::Active => win32::user_window().into_iter().collect(),
    };
    if chosen.is_empty() {
        return Err(none_open(target));
    }
    Ok(chosen)
}

/// Whether a window of this program stands on the screen (one that is minimised does not).
#[cfg(windows)]
pub async fn shown(program: &str) -> bool {
    let target = WindowTarget::Named(program.to_string());
    let seen = move || find_windows(&target).is_ok_and(|all| all.iter().any(|w| crate::win32::window_state(w.hwnd).is_some_and(|(_, _, minimised)| !minimised)));
    crate::win32::call(seen).await.unwrap_or(false)
}

/// Whether `name` is the game that runs, whatever it is called.
pub fn the_game(name: &str) -> bool {
    let name = apps::normalize(name);
    let bare = ["dem ", "das ", "meinem ", "mein ", "my ", "this ", "current "].iter().find_map(|word| name.strip_prefix(word)).unwrap_or(&name);
    matches!(bare, "game" | "running game" | "game im playing" | "game i am playing" | "spiel" | "laufende spiel" | "laufenden spiel" | "aktuelle spiel" | "aktuellen spiel")
}

/// How well a window is the running game's: by its process, else by the game's name.
fn of_the_game(pid: u32, process: &str, title: &str) -> u8 {
    if crate::vram_guard::is_game_process(pid) {
        return 4;
    }
    crate::vram_guard::game_now().map_or(0, |(game, _)| fit(&game, process, title))
}

/// What JAI says when no window is what `target` means.
fn none_open(target: &WindowTarget) -> String {
    match target {
        WindowTarget::Named(t) | WindowTarget::Focus(t) => format!("No open window matches '{}'.", apps::display_name(t)),
        WindowTarget::Handle { title, .. } => format!("The window '{}' is no longer open.", short_title(title)),
        WindowTarget::Active => "There is no window to act on (only JAI's own are open).".to_string(),
    }
}

/// Focuses a window and checks it really is in front before a key is sent to it, so a hotkey
/// can never land in another app (or in JAI's HUD).
#[cfg(windows)]
pub(crate) fn bring_to_front(w: &crate::win32::WindowInfo) -> Result<(), String> {
    use std::time::Duration;
    for wait in [120, 250] {
        crate::win32::focus(w.hwnd);
        std::thread::sleep(Duration::from_millis(wait));
        if crate::win32::is_foreground(w.hwnd) {
            return Ok(());
        }
    }
    Err(format!("Windows would not bring '{}' to the front, so I did not send it a key.", short_title(&w.title)))
}

#[cfg(windows)]
fn is_true_fullscreen(hwnd: isize) -> bool {
    let maximised = crate::win32::window_placement(hwnd).is_some_and(|(_, m)| m);
    crate::win32::covers_monitor(hwnd) && !maximised
}

#[cfg(windows)]
fn send_fullscreen_hotkey(w: &crate::win32::WindowInfo) -> Result<(), String> {
    use crate::win32::{send_chord, VK_CONTROL, VK_F, VK_F11, VK_SHIFT};
    if uses_ctrl_shift_f(&w.process) {
        send_chord(&[VK_CONTROL, VK_SHIFT], VK_F)
    } else {
        send_chord(&[], VK_F11)
    }
}

#[cfg(windows)]
fn fullscreen(w: &crate::win32::WindowInfo) -> Result<String, String> {
    use crate::win32::{self, WindowCmd};
    let title = short_title(&w.title);
    if is_true_fullscreen(w.hwnd) {
        win32::focus(w.hwnd);
        return Ok(format!("'{title}' is already in full screen."));
    }
    win32::show_window(w.hwnd, WindowCmd::Maximize);
    bring_to_front(w)?;
    send_fullscreen_hotkey(w)?;
    std::thread::sleep(std::time::Duration::from_millis(350));
    Ok(if win32::covers_monitor(w.hwnd) {
        format!("Put '{title}' in full screen.")
    } else {
        format!("Maximised '{title}' (it did not switch to full screen on its hotkey).")
    })
}

/// The window with this number, back in full screen.
#[cfg(windows)]
pub(crate) fn fill_screen(hwnd: isize) {
    if let Some(w) = crate::win32::app_windows().iter().find(|w| w.hwnd == hwnd) {
        let _ = fullscreen(w);
    }
}

/// A window out of its full screen, if it is in one (it takes the program a moment).
#[cfg(windows)]
pub(crate) fn leave_fullscreen(w: &crate::win32::WindowInfo) {
    if is_true_fullscreen(w.hwnd) && exit_fullscreen(w).is_ok() {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
}

#[cfg(windows)]
fn exit_fullscreen(w: &crate::win32::WindowInfo) -> Result<String, String> {
    let title = short_title(&w.title);
    if !is_true_fullscreen(w.hwnd) {
        return Ok(format!("'{title}' is not in full screen."));
    }
    bring_to_front(w)?;
    send_fullscreen_hotkey(w)?;
    Ok(format!("Took '{title}' out of full screen."))
}

#[cfg(not(windows))]
pub async fn manage(action: WindowAction, target: WindowTarget) -> Result<String, String> {
    tokio::task::spawn_blocking(move || linux::manage(action, &target))
        .await
        .map_err(|e| e.to_string())?
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(not(windows))]
pub use linux::{kde_front, kde_program, kde_windows, to_front};

/// Whether a window of this program stands on the screen (one that is minimised does not).
#[cfg(not(windows))]
pub async fn shown(program: &str) -> bool {
    let target = WindowTarget::Named(program.to_string());
    let seen = move || kde_windows(&target).is_ok_and(|all| all.iter().any(|w| !w.is(crate::plasma::state::MINIMIZED)));
    tokio::task::spawn_blocking(seen).await.unwrap_or(false)
}

#[cfg(not(windows))]
mod linux {
    use super::{best, capitalize, fit, none_open, short_title, uses_ctrl_shift_f, WindowAction, WindowTarget};
    use crate::apps::which;
    use crate::plasma::{self, state, Window};
    use std::process::Command;
    use std::time::Duration;

    /// The windows a target means under KDE Plasma, the topmost first (J.A.I.'s own only when he
    /// is named; panels and the desktop never).
    pub fn kde_windows(target: &WindowTarget) -> Result<Vec<Window>, String> {
        let me = std::process::id();
        let candidates = plasma::windows().into_iter().filter(|w| !w.is(state::SKIP_TASKBAR) && (w.pid != me || target.names_jai()));
        let chosen: Vec<Window> = match target {
            // (The window Sir works in: the active one, or while JAI's own has the focus the
            // topmost of the others.)
            WindowTarget::Active => candidates.filter(|w| !w.is(state::MINIMIZED)).min_by_key(|w| !w.is(state::ACTIVE)).into_iter().collect(),
            // (One by its handle: his own too, when Sir's finger is on it.)
            WindowTarget::Handle { id, .. } if *id != 0 => plasma::windows().into_iter().filter(|w| w.handle() == *id).collect(),
            WindowTarget::Named(t) | WindowTarget::Focus(t) if super::the_game(t) => best(candidates, |w| super::of_the_game(w.pid, &w.program(), &w.title)),
            _ => best(candidates, |w| {
                let program = w.app_id.rsplit('.').next().unwrap_or_default().to_string();
                [w.program(), program, w.resource_name.clone()].iter().filter(|name| !name.is_empty()).map(|name| picks(target, name, &w.title)).max().unwrap_or(0)
            }),
        };
        if chosen.is_empty() {
            return Err(none_open(target));
        }
        Ok(chosen)
    }

    /// Whether a window's class is that of the program called `name`: all of it or a word of it
    /// ("libreoffice-writer" is LibreOffice, "obsidian" is no OBS).
    pub(super) fn is_of(name: &str, class: &str) -> bool {
        let (class, compact) = (class.to_lowercase(), crate::apps::normalize(name).replace(' ', ""));
        fit(name, &class, "") == 3 || !compact.is_empty() && class.split(|c: char| !c.is_alphanumeric()).any(|word| word == compact)
    }

    /// The windows of the program called that, not those whose title only says it.
    pub fn kde_program(name: &str) -> Vec<Window> {
        let own = |w: &Window| {
            let program = w.app_id.rsplit('.').next().unwrap_or_default();
            [w.program().as_str(), program, w.resource_name.as_str()].iter().any(|class| is_of(name, class))
        };
        plasma::windows().into_iter().filter(|w| !w.is(state::SKIP_TASKBAR) && w.pid != std::process::id() && own(w)).collect()
    }

    /// The window Sir works in under KDE (never one of JAI's own), as `win32::user_window`.
    pub fn kde_front() -> Option<Window> {
        kde_windows(&WindowTarget::Active).ok()?.into_iter().next()
    }

    /// Brings a window to the front and checks it is there before a key is sent to it, so a key
    /// never lands in another program (or in JAI's own window).
    pub fn to_front(w: &Window) -> Result<(), String> {
        // (Mostly there at the first look; beside a game or a build it may take half a second.)
        for _ in 0..2 {
            if w.is(state::MINIMIZED) {
                plasma::set_state(&w.uuid, state::MINIMIZED, false)?;
            }
            plasma::set_state(&w.uuid, state::ACTIVE, true)?;
            for _ in 0..12 {
                std::thread::sleep(Duration::from_millis(40));
                if plasma::active().is_some_and(|a| a.uuid == w.uuid) {
                    return Ok(());
                }
            }
        }
        Err(format!("KDE would not bring '{}' to the front, so I did not send it a key.", short_title(&w.title)))
    }

    /// Full screen on (`on`) or off: the program's own (a browser's has no tabs or bars), else
    /// KWin's.
    fn fullscreen(w: &Window, on: bool) -> Result<String, String> {
        let title = short_title(&w.title);
        if w.is(state::FULLSCREEN) == on {
            return Ok(if on { format!("'{title}' is already in full screen.") } else { format!("'{title}' is not in full screen.") });
        }
        to_front(w)?;
        plasma::press(if uses_ctrl_shift_f(&w.program().to_lowercase()) { "Ctrl+Shift+F" } else { "F11" })?;
        std::thread::sleep(Duration::from_millis(350));
        if plasma::windows().into_iter().find(|now| now.uuid == w.uuid).is_some_and(|now| now.is(state::FULLSCREEN) != on) {
            plasma::set_state(&w.uuid, state::FULLSCREEN, on)?;
        }
        Ok(if on { format!("Put '{title}' in full screen.") } else { format!("Took '{title}' out of full screen.") })
    }

    /// KDE Plasma: its own window list (Wayland's and X11's windows alike) and KWin's shortcuts.
    fn kde(action: WindowAction, target: &WindowTarget) -> Result<String, String> {
        match action {
            WindowAction::ShowDesktop => return crate::kde::kwin_shortcut("Show Desktop").map(|_| "Toggled the desktop.".to_string()),
            WindowAction::MinimizeAll => {
                for w in plasma::windows().iter().filter(|w| w.pid != std::process::id() && !w.is(state::SKIP_TASKBAR) && !w.is(state::MINIMIZED)) {
                    plasma::set_state(&w.uuid, state::MINIMIZED, true)?;
                }
                return Ok("Minimised all windows.".into());
            }
            _ => {}
        }
        let mut chosen = kde_windows(target)?;
        // A name Sir said covers all of its windows for these; everything else is the top one.
        if !(matches!(target, WindowTarget::Named(_)) && matches!(action, WindowAction::Minimize | WindowAction::Restore | WindowAction::Close)) {
            chosen.truncate(1);
        }
        let mut note = None;
        for w in &chosen {
            let set = |mask: u32, on: bool| plasma::set_state(&w.uuid, mask, on);
            match action {
                WindowAction::Focus => {
                    set(state::MINIMIZED, false)?;
                    set(state::ACTIVE, true)?;
                }
                WindowAction::Minimize => set(state::MINIMIZED, true)?,
                WindowAction::Maximize => {
                    set(state::MAXIMIZED, true)?;
                    set(state::ACTIVE, true)?;
                }
                WindowAction::Restore => {
                    set(if w.is(state::MINIMIZED) { state::MINIMIZED } else { state::MAXIMIZED }, false)?;
                    set(state::ACTIVE, true)?;
                }
                WindowAction::Fullscreen => note = Some(fullscreen(w, true)?),
                WindowAction::ExitFullscreen => note = Some(fullscreen(w, false)?),
                WindowAction::Close => {
                    plasma::close_each(&chosen.iter().map(|w| w.uuid.clone()).collect::<Vec<_>>());
                    break;
                }
                WindowAction::CloseTab => {
                    to_front(w)?;
                    plasma::press("Ctrl+W")?;
                }
                how if how.part().is_some() => {
                    to_front(w)?;
                    crate::kde::kwin_shortcut(&format!("Window Quick Tile {}", how.part().unwrap_or_default().0))?;
                }
                WindowAction::Bigger | WindowAction::Smaller => {
                    to_front(w)?;
                    let how = if action == WindowAction::Bigger { "Grow" } else { "Shrink" };
                    for way in ["Horizontal", "Vertical"] {
                        crate::kde::kwin_shortcut(&format!("Window {how} {way}"))?;
                    }
                }
                WindowAction::OnTop | WindowAction::NotOnTop => set(state::KEEP_ABOVE, action == WindowAction::OnTop)?,
                how if how.shapes() => crate::aside::reshape(w.uuid.clone(), how)?,
                _ => {}
            }
        }
        if let Some(note) = note {
            return Ok(note);
        }
        let title = short_title(&chosen[0].title);
        Ok(if chosen.len() > 1 {
            format!("{} {} windows (e.g. '{title}').", capitalize(action.past_tense()), chosen.len())
        } else {
            format!("{} '{title}'.", capitalize(action.past_tense()))
        })
    }

    fn run(program: &str, args: &[&str]) -> Result<String, String> {
        let out = Command::new(program).args(args).output().map_err(|e| format!("{program}: {e}"))?;
        if out.status.success() {
            Ok(String::from_utf8_lossy(&out.stdout).to_string())
        } else {
            Err(format!("{program} failed: {}", String::from_utf8_lossy(&out.stderr).trim()))
        }
    }

    fn is_jai(class: &str, title: &str) -> bool {
        class.eq_ignore_ascii_case("jai") || title.contains("J.A.I.")
    }

    /// (process/class, title) a target has to match; `None` = the active window.
    fn wanted(target: &WindowTarget) -> Option<(String, String)> {
        match target {
            WindowTarget::Named(t) | WindowTarget::Focus(t) => Some((t.clone(), String::new())),
            WindowTarget::Handle { title, process, .. } => Some((process.clone(), title.clone())),
            WindowTarget::Active => None,
        }
    }

    /// How well a window is the one `target` means (`fit`).
    fn picks(target: &WindowTarget, class: &str, title: &str) -> u8 {
        match wanted(target) {
            _ if is_jai(class, title) && !target.names_jai() => 0,
            Some((_, exact_title)) if !exact_title.is_empty() && title == exact_title => 3,
            Some((name, _)) => fit(&name, class, title),
            None => 3,
        }
    }

    pub fn manage(action: WindowAction, target: &WindowTarget) -> Result<String, String> {
        if plasma::available() {
            return kde(action, target);
        }
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() && which("hyprctl").is_some() {
            return hyprland(action, target);
        }
        if std::env::var_os("DISPLAY").is_some() && which("wmctrl").is_some() {
            return x11(action, target);
        }
        Err("No supported window manager interface found. Install 'wmctrl' and 'xdotool' (X11) or run under Hyprland.".into())
    }

    fn hyprland(action: WindowAction, target: &WindowTarget) -> Result<String, String> {
        let dispatch = |args: &[&str]| run("hyprctl", &[&["dispatch"], args].concat()).map(|_| ());
        if action.is_global() {
            dispatch(&["togglespecialworkspace", "minimized"])?;
            return Ok("Toggled the minimised workspace.".into());
        }
        let clients: serde_json::Value = serde_json::from_str(&run("hyprctl", &["clients", "-j"])?).map_err(|e| e.to_string())?;
        let mut list: Vec<&serde_json::Value> = clients.as_array().map(|a| a.iter().collect()).unwrap_or_default();
        // Most recently focused first.
        list.sort_by_key(|c| c["focusHistoryID"].as_i64().unwrap_or(i64::MAX));
        let client = best(list, |c| picks(target, c["class"].as_str().unwrap_or(""), c["title"].as_str().unwrap_or("")))
            .into_iter()
            .next()
            .ok_or_else(|| format!("No open window matches {}.", target.describe()))?;
        let address = client["address"].as_str().ok_or("The window has no address.")?;
        let is_fullscreen = client["fullscreen"].as_bool().unwrap_or(false) || client["fullscreen"].as_i64().unwrap_or(0) > 0;
        let sel = format!("address:{address}");
        match action {
            WindowAction::Focus | WindowAction::Restore => dispatch(&["focuswindow", &sel])?,
            WindowAction::Minimize => dispatch(&["movetoworkspacesilent", &format!("special:minimized,{sel}")])?,
            WindowAction::Maximize => {
                dispatch(&["focuswindow", &sel])?;
                dispatch(&["fullscreen", "1"])?;
            }
            WindowAction::Fullscreen | WindowAction::ExitFullscreen => {
                dispatch(&["focuswindow", &sel])?;
                if is_fullscreen == (action == WindowAction::ExitFullscreen) {
                    dispatch(&["fullscreen", "0"])?;
                }
            }
            WindowAction::Close => dispatch(&["closewindow", &sel])?,
            WindowAction::CloseTab => dispatch(&["sendshortcut", "CTRL,W", &sel])?,
            WindowAction::SnapLeft | WindowAction::SnapRight | WindowAction::SnapTop | WindowAction::SnapBottom => {
                dispatch(&["focuswindow", &sel])?;
                let dir = match action {
                    WindowAction::SnapLeft => "l",
                    WindowAction::SnapRight => "r",
                    WindowAction::SnapTop => "u",
                    _ => "d",
                };
                dispatch(&["movewindow", dir])?;
            }
            WindowAction::Bigger | WindowAction::Smaller => {
                dispatch(&["focuswindow", &sel])?;
                dispatch(&["resizeactive", if action == WindowAction::Bigger { "120 80" } else { "-120 -80" }])?;
            }
            _ => return Err(NOT_HERE.into()),
        }
        Ok(format!("{} '{}'.", capitalize(action.past_tense()), client["title"].as_str().unwrap_or("the window")))
    }

    const NOT_HERE: &str = "That works on KDE Plasma only, Sir.";

    fn x11(action: WindowAction, target: &WindowTarget) -> Result<String, String> {
        if action.is_global() {
            run("wmctrl", &["-k", "on"])?;
            return Ok("Showing the desktop.".into());
        }
        // `wmctrl -lx`: <id> <desktop> <wm_class> <host> <title...>
        let listing = run("wmctrl", &["-lx"])?;
        let windows: Vec<(String, String, String)> = listing
            .lines()
            .filter_map(|l| {
                let mut parts = l.split_whitespace();
                let id = parts.next()?.to_string();
                let _desktop = parts.next()?;
                let class = parts.next()?.split('.').next().unwrap_or("").to_string();
                let _host = parts.next()?;
                Some((id, class, parts.collect::<Vec<_>>().join(" ")))
            })
            .collect();
        let (id, _, title) = match target {
            WindowTarget::Active => {
                let active = run("xdotool", &["getactivewindow"])?;
                let id = format!("0x{:08x}", active.trim().parse::<u64>().map_err(|e| e.to_string())?);
                let found = windows.iter().find(|(w, _, _)| u64::from_str_radix(w.trim_start_matches("0x"), 16).ok() == u64::from_str_radix(id.trim_start_matches("0x"), 16).ok());
                match found {
                    Some((_, class, title)) if is_jai(class, title) => return Err("Only JAI's own window is active.".into()),
                    Some((_, class, title)) => (id, class.clone(), title.clone()),
                    None => (id, String::new(), String::new()),
                }
            }
            _ => best(windows.iter().rev(), |(_, class, title)| picks(target, class, title))
                .into_iter()
                .next()
                .cloned()
                .ok_or_else(|| format!("No open window matches {}.", target.describe()))?,
        };
        let geometry = || -> Result<(i64, i64), String> {
            let g = run("xdotool", &["getdisplaygeometry"])?;
            let mut it = g.split_whitespace().filter_map(|v| v.parse::<i64>().ok());
            Ok((it.next().unwrap_or(1920), it.next().unwrap_or(1080)))
        };
        match action {
            WindowAction::Focus => {
                run("wmctrl", &["-i", "-a", &id])?;
            }
            WindowAction::Minimize => {
                run("xdotool", &["windowminimize", &id])?;
            }
            WindowAction::Maximize => {
                run("wmctrl", &["-i", "-r", &id, "-b", "add,maximized_vert,maximized_horz"])?;
                run("wmctrl", &["-i", "-a", &id])?;
            }
            WindowAction::Fullscreen => {
                run("wmctrl", &["-i", "-r", &id, "-b", "add,fullscreen"])?;
                run("wmctrl", &["-i", "-a", &id])?;
            }
            WindowAction::ExitFullscreen => {
                run("wmctrl", &["-i", "-r", &id, "-b", "remove,fullscreen"])?;
            }
            WindowAction::Restore => {
                run("wmctrl", &["-i", "-r", &id, "-b", "remove,maximized_vert,maximized_horz"])?;
                run("wmctrl", &["-i", "-a", &id])?;
            }
            WindowAction::Close => {
                run("wmctrl", &["-i", "-c", &id])?;
            }
            WindowAction::CloseTab => {
                run("xdotool", &["windowactivate", "--sync", &id, "key", "ctrl+w"])?;
            }
            how if how.part().is_some() => {
                let ((w, h), [px, py, pw, ph]) = (geometry()?, how.part().unwrap_or_default().1.map(i64::from));
                let (x, y) = (w * px / 2, h * py / 2);
                run("wmctrl", &["-i", "-r", &id, "-b", "remove,maximized_vert,maximized_horz"])?;
                run("wmctrl", &["-i", "-r", &id, "-e", &format!("0,{x},{y},{},{}", w * (px + pw) / 2 - x, h * (py + ph) / 2 - y)])?;
                run("wmctrl", &["-i", "-a", &id])?;
            }
            WindowAction::Bigger | WindowAction::Smaller => {
                let g = run("xdotool", &["getwindowgeometry", "--shell", &id])?;
                let get = |k: &str| g.lines().find_map(|l| l.strip_prefix(k)).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(0);
                let f = if action == WindowAction::Bigger { 1.25 } else { 0.8 };
                let (w, h) = ((get("WIDTH=") as f64 * f) as i64, (get("HEIGHT=") as f64 * f) as i64);
                run("xdotool", &["windowsize", &id, &w.to_string(), &h.to_string()])?;
            }
            WindowAction::OnTop | WindowAction::NotOnTop => {
                run("wmctrl", &["-i", "-r", &id, "-b", if action == WindowAction::OnTop { "add,above" } else { "remove,above" }])?;
            }
            _ => return Err(NOT_HERE.into()),
        }
        Ok(format!("{} '{}'.", capitalize(action.past_tense()), if title.is_empty() { "the window" } else { &title }))
    }
}

#[cfg(test)]
mod tests {
    /// "Move Steam to my second monitor" took the browser whose tab was about Steam.
    #[test]
    fn a_browsers_tab_is_no_window_of_a_program_he_has() {
        let fits = |target: &str, class: &str, title: &str, his: &str| super::fit_beside(target, class, title, |name| name == his);
        assert_eq!(fits("Steam", "firefox", "Steam Community — Mozilla Firefox", "steam"), 0);
        assert_eq!(fits("YouTube", "firefox", "Some Song - YouTube — Mozilla Firefox", "steam"), 1, "no program of that name: the tab is meant");
        assert_eq!(fits("Minecraft Launcher", "minecraft-launc", "Minecraft Launcher", "minecraft launcher"), 1, "another program's title counts");
        assert_eq!(fits("LibreOffice Writer", "libreoffice-writer", "Untitled 1 — LibreOffice Writer", ""), 3);
        assert_eq!((fits("OBS", "obsidian", "Notes - Obsidian v1.8", ""), fits("Steam", "steamwebhelper", "Friends", "steam")), (0, 3));
        assert_eq!(fits("X", "firefox", "Home / X — Mozilla Firefox", ""), 1);
        assert_eq!(fits("YouTube", "chrome-agimnkijcaahngcdmfeangaknmldooml-default", "YouTube", "youtube"), 1, "a web app in a window of its own");
        #[cfg(not(windows))]
        for (name, class, his) in [("OBS", "obsidian", false), ("OBS", "obs", true), ("LibreOffice", "libreoffice-writer", true), ("LibreOffice Writer", "libreoffice-writer", true), ("Steam", "steamwebhelper", true), ("Code", "codeblocks", false)] {
            assert_eq!(super::linux::is_of(name, class), his, "{name}: {class}");
        }
    }

    use super::*;

    #[test]
    fn parses_action_synonyms() {
        assert_eq!(WindowAction::parse("Snap Left"), Some(WindowAction::SnapLeft));
        assert_eq!(WindowAction::parse("minimise"), Some(WindowAction::Minimize));
        assert_eq!(WindowAction::parse("show-desktop"), Some(WindowAction::ShowDesktop));
        assert_eq!(WindowAction::parse("fullscreen"), Some(WindowAction::Fullscreen), "full screen is not just maximise");
        assert_eq!(WindowAction::parse("maximize"), Some(WindowAction::Maximize));
        assert_eq!(WindowAction::parse("exit fullscreen"), Some(WindowAction::ExitFullscreen));
        assert_eq!(WindowAction::parse("close_tab"), Some(WindowAction::CloseTab));
        assert_eq!(WindowAction::parse("explode"), None);
    }

    #[test]
    fn target_matching_uses_process_aliases_and_titles() {
        assert_eq!(fit("vs code", "code", "main.rs - jai - Visual Studio Code"), 3);
        assert_eq!(fit("spotify", "spotify", "Spotify Premium"), 3);
        assert_eq!(fit("browser", "chrome", "YouTube - Google Chrome"), 3, "the browser alias covers every browser");
        assert_eq!(fit_beside("jai", "msedge", "J.A.I. – jai HUD", |_| false), 1);
        assert_eq!(fit("discord", "chrome", "YouTube"), 0);
        // The program itself goes before one whose name or title only holds the word.
        let open = [("firefox", "Spotify - Wikipedia"), ("obsidian", "Notes"), ("spotify", "Judas Priest"), ("obs", "OBS Studio"), ("firefox", "YouTube")];
        let chosen = |target: &str| best(open, |(process, title)| fit(target, process, title));
        assert_eq!(chosen("Spotify"), [("spotify", "Judas Priest")]);
        assert_eq!(chosen("OBS"), [("obs", "OBS Studio")]);
        assert_eq!(chosen("YouTube"), [("firefox", "YouTube")]);
        assert_eq!(chosen("Firefox").len(), 2);
        assert!(chosen("Discord").is_empty());
        assert!(uses_ctrl_shift_f("discord") && !uses_ctrl_shift_f("chrome"));
    }

    #[test]
    fn jai_is_only_a_target_when_named() {
        assert!(WindowTarget::Named("yourself".into()).names_jai());
        assert!(WindowTarget::Focus("JAI".into()).names_jai());
        assert!(!WindowTarget::Focus("browser".into()).names_jai());
        assert!(!WindowTarget::Active.names_jai());
    }
}
