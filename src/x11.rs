//! His own windows on X11: XWayland under KDE Plasma, where a program may place, raise and pin its
//! windows (Wayland lets no program do that). J.A.I.'s windows run on X11 wherever there is one
//! (`gui::on_x11`), so each of them is an X11 window here, its id the handle Windows' code
//! calls `hwnd`. The names follow `win32` and `win32_desktop`; other programs' windows are
//! KWin's business (`plasma`). Every call is a no-op or None without an X server.

use std::sync::OnceLock;
use x11rb::connection::Connection;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask, KeyButMask, MapState, PropMode, StackMode};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        UTF8_STRING,
        WM_TRANSIENT_FOR,
        _GTK_FRAME_EXTENTS,
        _KDE_NET_WM_SKIP_CLOSE_ANIMATION,
        _KDE_NET_WM_STATE_SKIP_SWITCHER,
        _MOTIF_WM_HINTS,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST_STACKING,
        _NET_CLOSE_WINDOW,
        _NET_RESTACK_WINDOW,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_ABOVE,
        _NET_WM_STATE_BELOW,
        _NET_WM_STATE_FULLSCREEN,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_SKIP_PAGER,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_USER_TIME,
        _NET_WM_OPAQUE_REGION,
        _NET_WM_WINDOW_OPACITY,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WORKAREA,
    }
}

struct X {
    conn: RustConnection,
    root: u32,
    atoms: Atoms,
}

fn x() -> Option<&'static X> {
    static X11: OnceLock<Option<X>> = OnceLock::new();
    X11.get_or_init(|| {
        let (conn, screen) = RustConnection::connect(None).ok()?;
        let root = conn.setup().roots.get(screen)?.root;
        let atoms = Atoms::new(&conn).ok()?.reply().ok()?;
        Some(X { conn, root, atoms })
    })
    .as_ref()
}

/// Runs `f` on a thread of its own (the X calls block for a reply).
pub fn run_detached(f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name("jai-x11".into()).spawn(f);
}

fn window(hwnd: isize) -> u32 {
    hwnd as u32
}

fn property32(x: &X, win: u32, atom: u32) -> Vec<u32> {
    x.conn.get_property(false, win, atom, AtomEnum::ANY, 0, 1024).ok().and_then(|c| c.reply().ok()).and_then(|r| r.value32().map(Iterator::collect)).unwrap_or_default()
}

fn title_of(x: &X, win: u32) -> String {
    let utf8 = x.conn.get_property(false, win, x.atoms._NET_WM_NAME, x.atoms.UTF8_STRING, 0, 1024).ok().and_then(|c| c.reply().ok()).map(|r| r.value).unwrap_or_default();
    let bytes = if utf8.is_empty() { x.conn.get_property(false, win, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 1024).ok().and_then(|c| c.reply().ok()).map(|r| r.value).unwrap_or_default() } else { utf8 };
    String::from_utf8_lossy(&bytes).into_owned()
}

/// left, top, right, bottom on the screen.
fn rect_of(x: &X, win: u32) -> Option<[i32; 4]> {
    let size = x.conn.get_geometry(win).ok()?.reply().ok()?;
    let at = x.conn.translate_coordinates(win, x.root, 0, 0).ok()?.reply().ok()?;
    let (l, t) = (i32::from(at.dst_x), i32::from(at.dst_y));
    Some([l, t, l + i32::from(size.width), t + i32::from(size.height)])
}

/// A message to the window manager about `win` (EWMH: `_NET_WM_STATE`, `_NET_ACTIVE_WINDOW` …).
fn tell_wm(x: &X, win: u32, kind: u32, data: [u32; 5]) {
    let event = ClientMessageEvent::new(32, win, kind, data);
    let _ = x.conn.send_event(false, x.root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, event);
    let _ = x.conn.flush();
}

fn wm_state(hwnd: isize, state: u32, on: bool) {
    if let Some(x) = x() {
        // (1 add, 0 remove; 2: the request comes from a pager-like tool, which KWin obeys.)
        tell_wm(x, window(hwnd), x.atoms._NET_WM_STATE, [u32::from(on), state, 0, 2, 0]);
    }
}

// ------------------------------------------------------------------------- his windows ----

/// One of this process's own windows on the screen.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnWindow {
    pub hwnd: isize,
    pub title: String,
    /// left, top, right, bottom.
    pub rect: [i32; 4],
}

/// This process's own shown windows that carry a title, from the top down.
pub fn own_windows() -> Vec<OwnWindow> {
    let Some(x) = x() else { return Vec::new() };
    let me = std::process::id();
    let mut list: Vec<OwnWindow> = property32(x, x.root, x.atoms._NET_CLIENT_LIST_STACKING)
        .into_iter()
        .rev()
        .filter(|w| property32(x, *w, x.atoms._NET_WM_PID).first() == Some(&me))
        .filter(|w| x.conn.get_window_attributes(*w).ok().and_then(|c| c.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE))
        .filter_map(|w| Some(OwnWindow { hwnd: w as isize, title: title_of(x, w), rect: rect_of(x, w)? }))
        .collect();
    list.retain(|w| !w.title.is_empty());
    list
}

/// This process's window titled `title`.
pub fn own_window(title: &str) -> Option<isize> {
    let x = x()?;
    let me = std::process::id();
    property32(x, x.root, x.atoms._NET_CLIENT_LIST_STACKING).into_iter().find(|w| property32(x, *w, x.atoms._NET_WM_PID).first() == Some(&me) && title_of(x, *w) == title).map(|w| w as isize)
}

/// This process's window titled `title` that was never shown: X's list of the screen's windows
/// (`own_window`) names only those on it.
fn hidden_window(x: &X, title: &str) -> Option<isize> {
    let me = std::process::id();
    let all = x.conn.query_tree(x.root).ok()?.reply().ok()?.children;
    // (Whose each is, asked in one go: the screen's top windows are a few hundred.)
    let asked: Vec<_> = all.iter().map(|w| x.conn.get_property(false, *w, x.atoms._NET_WM_PID, AtomEnum::CARDINAL, 0, 1)).collect();
    let mine: Vec<u32> = all.iter().zip(asked).filter_map(|(w, whose)| (whose.ok()?.reply().ok()?.value32()?.next() == Some(me)).then_some(*w)).collect();
    mine.into_iter().find(|w| title_of(x, *w) == title).map(|w| w as isize)
}

/// An orb's window (the corner orb's, the floating one's) as KWin is to keep it. Before it is
/// first shown (KWin reads these as it takes a window on, and X's list of the screen's windows
/// has none that is not on it): over every window if `above`, off the task manager, the pager
/// and the switcher, never the keyboard (on every virtual desktop it is by KWin's window list:
/// `plasma`). Always: clicks at `clicks` alone (left, top, width, height from its corner), so
/// what lies under its see-through rest keeps the pointer. Says whether it is shown; None
/// while there is no such window. (Until 2026-12-05 it was looked for in X's list alone, so it
/// was never found and never shown: on KDE he had no orb.)
pub fn tend_orb(title: &str, above: bool, clicks: &[[i32; 4]]) -> Option<bool> {
    use x11rb::protocol::xproto::{ClipOrdering, Rectangle};
    let x = x()?;
    let shown = own_window(title);
    let win = window(shown.or_else(|| hidden_window(x, title))?);
    if shown.is_none() {
        let a = &x.atoms;
        let mut states = vec![a._NET_WM_STATE_SKIP_TASKBAR, a._NET_WM_STATE_SKIP_PAGER, a._KDE_NET_WM_STATE_SKIP_SWITCHER];
        states.extend(above.then_some(a._NET_WM_STATE_ABOVE));
        let _ = x.conn.change_property32(PropMode::REPLACE, win, a._NET_WM_STATE, AtomEnum::ATOM, &states);
        let _ = x.conn.change_property32(PropMode::REPLACE, win, AtomEnum::WM_HINTS, AtomEnum::WM_HINTS, &[1, 0, 0, 0, 0, 0, 0, 0, 0]);
    }
    let rects: Vec<Rectangle> = clicks.iter().map(|&[l, t, w, h]| Rectangle { x: l as i16, y: t as i16, width: w.max(0) as u16, height: h.max(0) as u16 }).collect();
    let _ = x.conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, &rects);
    let _ = x.conn.flush();
    Some(shown.is_some_and(is_visible))
}

/// Makes his window titled `title` a window of `owner` (WM_TRANSIENT_FOR): KWin keeps it above
/// the owner, as Windows keeps an owned window. False while there is no such window.
pub fn own_window_titled(title: &str, owner: isize) -> bool {
    let (Some(x), Some(win)) = (x(), own_window(title)) else { return false };
    if win == owner {
        return false;
    }
    // (Owner 0: a window of no one's again.)
    let _ = if owner == 0 { x.conn.delete_property(window(win), x.atoms.WM_TRANSIENT_FOR).map(drop) } else { x.conn.change_property32(PropMode::REPLACE, window(win), x.atoms.WM_TRANSIENT_FOR, AtomEnum::WINDOW, &[window(owner)]).map(drop) };
    let _ = x.conn.flush();
    true
}

/// Tells KWin that his window titled `title`, not shown yet, draws its own frame
/// (`_GTK_FRAME_EXTENTS`, its last row of pixels): KWin's effects then leave it as it is. (Sir's
/// glass effect rounded every frameless window and put a grey rim round it, his cards too.
/// Seen 2026-12-15. KWin reads it as it takes the window on.)
pub fn frames_itself(title: &str) {
    let Some(x) = x() else { return };
    if let Some(win) = hidden_window(x, title) {
        let _ = x.conn.change_property32(PropMode::REPLACE, window(win), x.atoms._GTK_FRAME_EXTENTS, AtomEnum::CARDINAL, &[0, 0, 0, 1]);
        let _ = x.conn.flush();
    }
}

/// A zero user time before the window is mapped tells KWin to leave the keyboard
/// where it is. Unlike an orb's WM_HINTS, this still allows a click to focus it.
pub fn open_inactive(title: &str) {
    let Some(x) = x() else { return };
    if let Some(win) = hidden_window(x, title) {
        if let Ok(change) = x.conn.change_property32(PropMode::REPLACE, window(win), x.atoms._NET_WM_USER_TIME, AtomEnum::CARDINAL, &[0]) {
            let _ = change.check();
        }
    }
}

/// Ask KWin directly. Winit's X11 fullscreen command also calls SetInputFocus.
pub fn fullscreen_inactive(title: &str) -> Option<bool> {
    let x = x()?;
    let hwnd = own_window(title)?;
    let fullscreen = x.atoms._NET_WM_STATE_FULLSCREEN;
    let there = property32(x, window(hwnd), x.atoms._NET_WM_STATE).contains(&fullscreen);
    if !there {
        wm_state(hwnd, fullscreen, true);
    }
    Some(there)
}

/// His window in front, if one of his is.
pub fn foreground_own() -> Option<isize> {
    let x = x()?;
    let active = *property32(x, x.root, x.atoms._NET_ACTIVE_WINDOW).first()?;
    (active != 0 && property32(x, active, x.atoms._NET_WM_PID).first() == Some(&std::process::id())).then_some(active as isize)
}

/// Moves and sizes a window to (x, y, w, h).
pub fn place(hwnd: isize, [l, t, w, h]: [i32; 4]) {
    if let Some(x) = x() {
        let _ = x.conn.configure_window(window(hwnd), &ConfigureWindowAux::new().x(l).y(t).width(w.max(1) as u32).height(h.max(1) as u32));
        let _ = x.conn.flush();
    }
}

/// Puts a window back at remembered bounds (x, y, w, h), unless they are off every monitor now.
pub fn restore_placement(hwnd: isize, [x, y, w, h]: [i32; 4]) {
    let (cx, cy) = (x + w / 2, y + h / 2);
    if w >= 200 && h >= 150 && displays().iter().any(|d| (d.rect[0]..d.rect[2]).contains(&cx) && (d.rect[1]..d.rect[3]).contains(&cy)) {
        place(hwnd, [x, y, w, h]);
    }
}

/// `place`, as `win32::set_window_rect` (the orb).
pub fn set_window_rect(hwnd: isize, rect: [i32; 4]) -> Result<(), String> {
    x().ok_or("no X11 display")?;
    place(hwnd, rect);
    Ok(())
}

/// Keeps a window above every other (or no longer).
pub fn topmost(hwnd: isize, on: bool) {
    if let Some(x) = x() {
        wm_state(hwnd, x.atoms._NET_WM_STATE_ABOVE, on);
    }
}

/// Keeps a window below every other (the desktop background), or no longer.
pub fn keep_below(hwnd: isize, on: bool) {
    if let Some(x) = x() {
        wm_state(hwnd, x.atoms._NET_WM_STATE_BELOW, on);
    }
}

/// Leaves a window off the task manager (or puts it back).
pub fn skip_taskbar(hwnd: isize, on: bool) {
    if let Some(x) = x() {
        wm_state(hwnd, x.atoms._NET_WM_STATE_SKIP_TASKBAR, on);
    }
}

fn restack(hwnd: isize, mode: StackMode) {
    if let Some(x) = x() {
        tell_wm(x, window(hwnd), x.atoms._NET_RESTACK_WINDOW, [2, 0, u32::from(mode), 0, 0]);
    }
}

/// Brings a window above the other programs' windows without the focus.
pub fn raise(hwnd: isize) {
    restack(hwnd, StackMode::ABOVE);
}

/// Puts a window behind every other one.
pub fn sink(hwnd: isize) {
    restack(hwnd, StackMode::BELOW);
}

/// His window closes with its own exit only: KWin's closing effects leave it out.
pub fn own_exit(hwnd: isize) {
    if let Some(x) = x() {
        let _ = x.conn.change_property32(PropMode::REPLACE, window(hwnd), x.atoms._KDE_NET_WM_SKIP_CLOSE_ANIMATION, AtomEnum::CARDINAL, &[1]);
        let _ = x.conn.flush();
    }
}

/// A window painted edge to edge, even though its X visual has an alpha channel.
/// Let KWin skip the windows underneath. Update the region if the window changed size.
pub(crate) fn opaque(w: &OwnWindow) {
    let Some(x) = x() else { return };
    let (win, atom) = (window(w.hwnd), x.atoms._NET_WM_OPAQUE_REGION);
    let [l, t, r, b] = w.rect;
    let area = [0, 0, (r - l) as u32, (b - t) as u32];
    if property32(x, win, atom) != area {
        let _ = x.conn.change_property32(PropMode::REPLACE, win, atom, AtomEnum::CARDINAL, &area);
        let _ = x.conn.flush();
    }
}

/// How much of what is under a window shows through it (of 255: 255 nothing), as KWin draws it.
pub fn opacity(hwnd: isize, alpha: u8) {
    if let Some(x) = x() {
        let _ = x.conn.change_property32(PropMode::REPLACE, window(hwnd), x.atoms._NET_WM_WINDOW_OPACITY, AtomEnum::CARDINAL, &[u32::from(alpha) * 0x0101_0101]);
        let _ = x.conn.flush();
    }
}

/// Closes a window as its close key would.
pub fn close(hwnd: isize) {
    if let Some(x) = x() {
        tell_wm(x, window(hwnd), x.atoms._NET_CLOSE_WINDOW, [0, 2, 0, 0, 0]);
    }
}

/// Lets clicks pass through a window to what is under it (or catches them again).
pub fn click_through(hwnd: isize, on: bool) -> Result<(), String> {
    let x = x().ok_or("no X11 display")?;
    let done = if on {
        x.conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, x11rb::protocol::xproto::ClipOrdering::UNSORTED, window(hwnd), 0, 0, &[]).map(drop)
    } else {
        x.conn.shape_mask(shape::SO::SET, shape::SK::INPUT, window(hwnd), 0, 0, x11rb::NONE).map(drop)
    };
    done.and_then(|_| x.conn.flush()).map_err(|e| e.to_string())
}

/// Whether a window is of the desktop's own type: his board as the background, made so before it
/// was first shown (KWin reads a window's type once, when it takes the window on).
pub fn desktop_type(hwnd: isize) -> bool {
    x().is_some_and(|x| property32(x, window(hwnd), x.atoms._NET_WM_WINDOW_TYPE).contains(&x.atoms._NET_WM_WINDOW_TYPE_DESKTOP))
}

// ----------------------------------------------------------- his keys over the desktop ----

/// What the pointer did over his keys' layer (`show_keys`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyPointer {
    Move,
    /// It left his keys.
    Gone,
    /// A button (0 the left, 1 the right, 2 the middle) pressed (true) or let go.
    Button(u8, bool),
    /// Notches of the wheel (away from Sir is positive).
    Wheel(f32),
}

/// A clear window over Plasma's desktop and its icons, under every other window, that takes the
/// pointer over his keys alone (its input shape is their rects; every other click falls through
/// to the desktop): his board lies beneath the desktop, where no click reaches it. It has a
/// connection of its own, whose thread hands on what the pointer did there.
struct Keys {
    conn: RustConnection,
    /// What its windows are made of: the visual with alpha, and its colours.
    visual: u32,
    colormap: u32,
    /// Where it is to stand (left, top, right, bottom), its window while it is shown there
    /// (else 0), and where on it his keys are.
    at: std::sync::Mutex<(Option<[i32; 4]>, u32, Vec<x11rb::protocol::xproto::Rectangle>)>,
}

static KEYS: OnceLock<Option<Keys>> = OnceLock::new();

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn open_keys() -> Result<Keys, String> {
    use x11rb::protocol::xproto::{ColormapAlloc, VisualClass};
    x().ok_or("no X11 display")?;
    let (conn, screen) = RustConnection::connect(None).map_err(text)?;
    let screen = conn.setup().roots.get(screen).ok_or("no screen")?;
    let visual = screen.allowed_depths.iter().filter(|d| d.depth == 32).flat_map(|d| &d.visuals).find(|v| v.class == VisualClass::TRUE_COLOR).ok_or("no 32-bit visual")?.visual_id;
    let colormap = conn.generate_id().map_err(text)?;
    conn.create_colormap(ColormapAlloc::NONE, colormap, screen.root, visual).map_err(text)?;
    Ok(Keys { conn, visual, colormap, at: std::sync::Mutex::new((None, 0, Vec::new())) })
}

/// A window for the layer over `rect` (left, top, right, bottom), asked to be shown, that takes
/// the pointer at `keys` alone. What it is before it is shown (KWin reads it then): under every
/// window; off the task manager, the pager and the switcher; never the focus (WM_HINTS); no
/// frame (Motif); its own size where it is put (WM_NORMAL_HINTS: the least and the most the
/// same, else KWin maximised a window as large as the screen, and Plasma's panel stopped
/// floating). (On every virtual desktop it is by KWin's window list: `plasma`.)
fn keys_window(k: &Keys, [l, t, r, b]: [i32; 4], keys: &[x11rb::protocol::xproto::Rectangle]) -> Result<u32, String> {
    use x11rb::protocol::xproto::{ClipOrdering, CreateWindowAux, WindowClass};
    let x = x().ok_or("no X11 display")?;
    let atoms = &x.atoms;
    let states = [atoms._NET_WM_STATE_BELOW, atoms._NET_WM_STATE_SKIP_TASKBAR, atoms._NET_WM_STATE_SKIP_PAGER, atoms._KDE_NET_WM_STATE_SKIP_SWITCHER];
    let (w, h) = ((r - l).max(1) as u32, (b - t).max(1) as u32);
    let (c, win) = (&k.conn, k.conn.generate_id().map_err(text)?);
    let heard = EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE | EventMask::POINTER_MOTION | EventMask::LEAVE_WINDOW;
    let clear = CreateWindowAux::new().background_pixel(0).border_pixel(0).colormap(k.colormap).event_mask(heard);
    c.create_window(32, win, x.root, l as i16, t as i16, w as u16, h as u16, 0, WindowClass::INPUT_OUTPUT, k.visual, &clear).map_err(text)?;
    c.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, win, 0, 0, keys).map_err(text)?;
    c.change_property32(PropMode::REPLACE, win, atoms._NET_WM_STATE, AtomEnum::ATOM, &states).map_err(text)?;
    c.change_property32(PropMode::REPLACE, win, AtomEnum::WM_HINTS, AtomEnum::WM_HINTS, &[1, 0, 0, 0, 0, 0, 0, 0, 0]).map_err(text)?;
    c.change_property32(PropMode::REPLACE, win, atoms._MOTIF_WM_HINTS, atoms._MOTIF_WM_HINTS, &[2, 0, 0, 0, 0]).map_err(text)?;
    c.change_property32(PropMode::REPLACE, win, AtomEnum::WM_NORMAL_HINTS, AtomEnum::WM_SIZE_HINTS, &[1 | 2 | 16 | 32, l as u32, t as u32, w, h, w, h, w, h, 0, 0, 0, 0, 0, 0, 0, 0, 0]).map_err(text)?;
    c.map_window(win).map_err(text)?;
    Ok(win)
}

/// An X button as the pointer's: 1 the left, 2 the middle, 3 the right; 4 and 5 the wheel (its
/// press alone). None for the others.
fn key_button(detail: u8, pressed: bool) -> Option<KeyPointer> {
    match detail {
        1 => Some(KeyPointer::Button(0, pressed)),
        2 => Some(KeyPointer::Button(2, pressed)),
        3 => Some(KeyPointer::Button(1, pressed)),
        4 if pressed => Some(KeyPointer::Wheel(1.0)),
        5 if pressed => Some(KeyPointer::Wheel(-1.0)),
        _ => None,
    }
}

/// The layer's thread: what the pointer does over his keys goes to `heard`, at its point on the
/// screen. (An entry is not passed on: XWayland knows the pointer only while it is over one of
/// its windows, and a window shown under where it last saw it is entered though nothing moved.)
fn listen(k: &'static Keys, heard: fn(KeyPointer, i32, i32)) {
    use x11rb::protocol::{xproto::NotifyMode, Event};
    while let Ok(event) = k.conn.wait_for_event() {
        let (what, x, y) = match event {
            Event::MotionNotify(e) => (Some(KeyPointer::Move), e.root_x, e.root_y),
            // (Not when a grab begins or ends: the pointer did not move then.)
            Event::LeaveNotify(e) if e.mode == NotifyMode::NORMAL => (Some(KeyPointer::Gone), e.root_x, e.root_y),
            Event::ButtonPress(e) => (key_button(e.detail, true), e.root_x, e.root_y),
            Event::ButtonRelease(e) => (key_button(e.detail, false), e.root_x, e.root_y),
            _ => (None, 0, 0),
        };
        if let Some(what) = what {
            heard(what, x.into(), y.into());
        }
    }
}

/// Shows his keys' layer over `rect` (left, top, right, bottom on the screen), or hides it
/// (None): whether it is shown. `heard` is told what the pointer does there, on the layer's
/// own thread.
pub fn show_keys(rect: Option<[i32; 4]>, heard: fn(KeyPointer, i32, i32)) -> bool {
    if rect.is_none() && KEYS.get().is_none() {
        return false;
    }
    let Some(k) = KEYS.get_or_init(|| open_keys().map_err(|e| tracing::warn!("[DESKTOP] No layer for my keys over the desktop: {e}")).ok()).as_ref() else { return false };
    static LISTENING: std::sync::Once = std::sync::Once::new();
    LISTENING.call_once(|| {
        let _ = std::thread::Builder::new().name("jai-keys".into()).spawn(move || listen(k, heard));
    });
    let mut at = k.at.lock().unwrap_or_else(|e| e.into_inner());
    if at.0 != rect {
        // A new place is a new window: KWin reads a window's size and states as it takes it on.
        // (The one window, taken off the screen and shown again at once, came back as a plain
        // window over all of Sir's, and his panel hid from it, whenever the monitors changed or
        // woke: KWin clears a window's states as it lets go of it, after they were set anew,
        // 2026-12-05.)
        if at.1 != 0 {
            let _ = k.conn.destroy_window(at.1);
        }
        let win = match rect.map(|rect| keys_window(k, rect, &at.2)) {
            Some(Ok(win)) => win,
            Some(Err(e)) => {
                tracing::warn!("[DESKTOP] My keys over the desktop could not be shown: {e}");
                0
            }
            None => 0,
        };
        (at.0, at.1) = (rect, win);
    }
    // Its place again, behind the request to show it and at every look after. KWin keeps a
    // window larger than a monitor inside the one its middle is on as it takes it, whatever
    // place it asked for, and when the monitors change: over Sir's three monitors the layer
    // stood a monitor to the right of his keys, and they took no click.
    if let (Some([l, t, ..]), win @ 1..) = (at.0, at.1) {
        let _ = k.conn.configure_window(win, &ConfigureWindowAux::new().x(l).y(t));
    }
    let _ = k.conn.flush();
    at.1 != 0
}

/// Where the layer's corner is on the screen, as the X server has it. None until KWin has
/// taken the layer on and shows it: only then has KWin put it where it keeps it.
#[cfg(test)]
pub fn keys_corner() -> Option<(i32, i32)> {
    let k = KEYS.get()?.as_ref()?;
    let win = k.at.lock().unwrap_or_else(|e| e.into_inner()).1;
    let shown = k.conn.get_window_attributes(win).ok()?.reply().ok()?.map_state == MapState::VIEWABLE;
    let at = k.conn.translate_coordinates(win, x()?.root, 0, 0).ok()?.reply().ok()?;
    shown.then_some((at.dst_x.into(), at.dst_y.into()))
}

/// Whether KWin keeps the layer under every window (its own word on the window).
#[cfg(test)]
pub fn keys_below() -> bool {
    let (Some(Some(k)), Some(x)) = (KEYS.get(), x()) else { return false };
    let win = k.at.lock().unwrap_or_else(|e| e.into_inner()).1;
    property32(x, win, x.atoms._NET_WM_STATE).contains(&x.atoms._NET_WM_STATE_BELOW)
}

/// Where his keys are on the layer (left, top, width, height in pixels from its corner): only
/// there does it take the pointer.
pub fn shape_keys(rects: &[[i32; 4]]) {
    use x11rb::protocol::xproto::{ClipOrdering, Rectangle};
    let Some(Some(k)) = KEYS.get() else { return };
    let mut at = k.at.lock().unwrap_or_else(|e| e.into_inner());
    at.2 = rects
        .iter()
        .map(|&[x, y, w, h]| Rectangle { x: x.clamp(i16::MIN.into(), i16::MAX.into()) as i16, y: y.clamp(i16::MIN.into(), i16::MAX.into()) as i16, width: w.clamp(0, u16::MAX.into()) as u16, height: h.clamp(0, u16::MAX.into()) as u16 })
        .collect();
    if at.1 != 0 {
        let _ = k.conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, ClipOrdering::UNSORTED, at.1, 0, 0, &at.2);
        let _ = k.conn.flush();
    }
}

// --------------------------------------------------------------- the screen's refreshes ----

/// Now on the monotonic clock, in microseconds: the clock of the X server's times (`refreshes`).
pub fn now_us() -> u64 {
    let mut now = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime writes the timespec it is given.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    now.tv_sec as u64 * 1_000_000 + now.tv_nsec as u64 / 1_000
}

/// The screen's refreshes under window `hwnd` as the X server counts them (Present; XWayland counts
/// a window's refreshes by the compositor's frames for it), which come `rate` apart on its monitor
/// (µs): the last one's number, when it was (`now_us`'s clock) and how far apart they are, in
/// microseconds. None until two have been counted. A thread of its own counts them, for one
/// window at a time.
pub fn refreshes(hwnd: isize, rate: f64) -> Option<(u64, u64, f64)> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static WATCHED: AtomicU32 = AtomicU32::new(0);
    RATE.store(rate.to_bits(), Ordering::Relaxed);
    let win = window(hwnd);
    if win == 0 {
        return None;
    }
    if WATCHED.swap(win, Ordering::AcqRel) != win {
        *REFRESHES.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let _ = std::thread::Builder::new().name("jai-refresh".into()).spawn(move || {
            if let Err(e) = count_refreshes(win, || WATCHED.load(Ordering::Acquire) == win) {
                tracing::debug!("[HUD] The screen's refreshes are not counted under window {win:#x}: {e}");
            }
        });
    }
    *REFRESHES.lock().unwrap_or_else(|e| e.into_inner())
}

static REFRESHES: std::sync::Mutex<Option<(u64, u64, f64)>> = std::sync::Mutex::new(None);
static RATE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// When each picture of a program's window was shown (µs), listened to for `length`: of the
/// biggest window whose process and title `is` takes, and of what it draws into (Wine's games
/// draw in a window inside theirs). None without such a window, or where it draws none this way.
pub fn pictures(is: impl Fn(u32, &str) -> bool, length: std::time::Duration) -> Option<Vec<u64>> {
    use x11rb::protocol::present::{self, ConnectionExt as _};
    use x11rb::protocol::Event;
    let x = x()?;
    let area = |w: u32| rect_of(x, w).map_or(0, |[l, t, r, b]| (r - l) * (b - t));
    let game = |w: &u32| is(property32(x, *w, x.atoms._NET_WM_PID).first().copied().unwrap_or(0), &title_of(x, *w));
    let mut windows = vec![property32(x, x.root, x.atoms._NET_CLIENT_LIST_STACKING).into_iter().filter(game).max_by_key(|w| area(*w))?];
    let (conn, _) = RustConnection::connect(None).ok()?;
    conn.present_query_version(1, 2).ok()?.reply().ok()?;
    let mut at = 0;
    while let Some(&w) = windows.get(at) {
        windows.extend(conn.query_tree(w).ok()?.reply().map(|t| t.children).unwrap_or_default());
        conn.present_select_input(conn.generate_id().ok()?, w, present::EventMask::COMPLETE_NOTIFY).ok()?;
        at += 1;
    }
    conn.flush().ok()?;
    let mut shown: std::collections::HashMap<u32, Vec<u64>> = std::collections::HashMap::new();
    let over = std::time::Instant::now() + length;
    while std::time::Instant::now() < over {
        match conn.poll_for_event().ok()? {
            Some(Event::PresentCompleteNotify(e)) if e.kind == present::CompleteKind::PIXMAP => shown.entry(e.window).or_default().push(e.ust),
            Some(_) => {}
            None => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
    shown.into_values().max_by_key(Vec::len)
}

/// Asks the X server for word of each next refresh under `win` while `watched`, and keeps its
/// number, when it came and the refreshes' mean distance in `REFRESHES`.
pub(crate) fn count_refreshes(win: u32, watched: impl Fn() -> bool) -> Result<(), String> {
    use x11rb::protocol::present::{self, ConnectionExt as _};
    use x11rb::protocol::xproto::ChangeWindowAttributesAux;
    use x11rb::protocol::Event;
    let (conn, _) = RustConnection::connect(None).map_err(text)?;
    conn.present_query_version(1, 2).map_err(text)?.reply().map_err(text)?;
    let eid = conn.generate_id().map_err(text)?;
    conn.present_select_input(eid, win, present::EventMask::COMPLETE_NOTIFY).map_err(text)?;
    // (Word of the window's end too: a refresh asked for of a window that is gone is never told.)
    conn.change_window_attributes(win, &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY)).map_err(text)?;
    let (mut serial, mut last, mut each, mut odd, mut count) = (0u32, None::<(u64, u64)>, 0.0f64, 0u32, 0u64);
    while watched() {
        serial = serial.wrapping_add(1);
        // (The one after the last told, by its number plus two: XWayland 24.1 answers a refresh
        // early, so asked for the next one it answered at once with the one that is, and he
        // asked 135,000 times a second, until 2026-12-05.)
        conn.present_notify_msc(win, serial, last.map_or(0, |(_, msc)| msc + 2), 0, 0).map_err(text)?;
        conn.flush().map_err(text)?;
        let (ust, msc) = loop {
            match conn.wait_for_event().map_err(text)? {
                Event::PresentCompleteNotify(e) if e.kind == present::CompleteKind::NOTIFY_MSC && e.serial == serial => break (e.ust, e.msc),
                Event::Error(e) => return Err(format!("{:?}", e.error_kind)),
                Event::DestroyNotify(_) => return Ok(()),
                // (The window's own frames are told too.)
                _ => {}
            }
        };
        // (Not once another window is watched: its count is its own.)
        if let Some((ust0, msc0)) = last.filter(|&(u, m)| ust > u && msc > m && watched()) {
            let rate = f64::from_bits(RATE.load(std::sync::atomic::Ordering::Relaxed));
            let steps;
            (each, odd, steps) = step_period(each, odd, (ust - ust0) as f64, msc - msc0, rate);
            count += steps;
            *REFRESHES.lock().unwrap_or_else(|e| e.into_inner()) = Some((count, ust, each));
        }
        last = Some((ust, msc));
    }
    Ok(())
}

/// One more step of the count, `gap` µs and `counted` of the X server's numbers long, on a monitor
/// whose refreshes come `rate` apart: the refreshes' mean distance after it (`each` before it,
/// `odd` the steps in a row that lay far from it) and how many refreshes it was. XWayland does not
/// count a refresh that brought no new frame of his (it counts the compositor's frames for the
/// window), so by its numbers his count stepped back after each frame late, he took the rate for
/// changed, and his windows drew by a clock of their own at a phase where every second frame of
/// his went uncounted (Fairy's film at 180 Hz, 2026-12-19: seconds on end at 90). A step is as
/// many refreshes as its time holds, and a new rate three steps in a row far from the old.
fn step_period(each: f64, odd: u32, gap: f64, counted: u64, rate: f64) -> (f64, u32, u64) {
    let steps = if rate > 0.0 { counted.max((gap / rate).round() as u64) } else { counted };
    let now = gap / steps as f64;
    let (each, odd) = if each > 0.0 && (now / each - 1.0).abs() < 0.2 {
        (each * 0.9 + now * 0.1, 0)
    } else if each > 0.0 && odd < 2 {
        (each, odd + 1)
    } else {
        (now, 0)
    };
    (each, odd, steps)
}

/// The window is shown.
pub fn is_visible(hwnd: isize) -> bool {
    x().and_then(|x| x.conn.get_window_attributes(window(hwnd)).ok()?.reply().ok()).is_some_and(|a| a.map_state == MapState::VIEWABLE)
}

/// A window's bounds (left, top, width, height) and whether it is maximised, minimised.
pub fn window_state(hwnd: isize) -> Option<([i32; 4], bool, bool)> {
    let x = x()?;
    let [l, t, r, b] = rect_of(x, window(hwnd))?;
    let states = property32(x, window(hwnd), x.atoms._NET_WM_STATE);
    let maximised = states.contains(&x.atoms._NET_WM_STATE_MAXIMIZED_VERT) && states.contains(&x.atoms._NET_WM_STATE_MAXIMIZED_HORZ);
    Some(([l, t, r - l, b - t], maximised, states.contains(&x.atoms._NET_WM_STATE_HIDDEN)))
}

// ----------------------------------------------------------------------------- monitors ----

/// One monitor as X11 reports it (pixels, left/top/right/bottom), as `win32::DisplayInfo`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayInfo {
    pub rect: [i32; 4],
    pub work: [i32; 4],
    pub primary: bool,
    /// The output's name ("DP-1").
    pub device: String,
}

/// Every monitor (RandR): the primary first, then left to right.
pub fn displays() -> Vec<DisplayInfo> {
    let Some(x) = x() else { return Vec::new() };
    let Some(reply) = x.conn.randr_get_monitors(x.root, true).ok().and_then(|c| c.reply().ok()) else { return Vec::new() };
    // (X11 has one work area for the whole desktop: each monitor's is its share of it.)
    let area = property32(x, x.root, x.atoms._NET_WORKAREA);
    let mut list: Vec<DisplayInfo> = reply
        .monitors
        .iter()
        .map(|m| {
            let rect = [i32::from(m.x), i32::from(m.y), i32::from(m.x) + i32::from(m.width), i32::from(m.y) + i32::from(m.height)];
            let device = x.conn.get_atom_name(m.name).ok().and_then(|c| c.reply().ok()).map(|n| String::from_utf8_lossy(&n.name).into_owned()).unwrap_or_default();
            DisplayInfo { rect, work: work_of(rect, &area), primary: m.primary, device }
        })
        .collect();
    list.sort_by_key(|d| (!d.primary, d.rect[0], d.rect[1]));
    list
}

/// The refresh rate (Hz) of the lit monitor at a place on the screen (`at`), or else the highest
/// among them all (RandR: the mode each CRTC shows).
pub fn refresh_hz(at: Option<[i32; 2]>) -> Option<f64> {
    let x = x()?;
    let res = x.conn.randr_get_screen_resources_current(x.root).ok()?.reply().ok()?;
    let within = |v: i32, from: i16, long: u16| (i32::from(from)..i32::from(from) + i32::from(long)).contains(&v);
    res.crtcs
        .iter()
        .filter_map(|crtc| x.conn.randr_get_crtc_info(*crtc, res.config_timestamp).ok()?.reply().ok())
        .filter(|crtc| at.is_none_or(|[px, py]| within(px, crtc.x, crtc.width) && within(py, crtc.y, crtc.height)))
        .filter_map(|crtc| res.modes.iter().find(|m| crtc.mode != 0 && m.id == crtc.mode))
        .filter(|m| m.htotal > 0 && m.vtotal > 0)
        .map(|m| f64::from(m.dot_clock) / (f64::from(m.htotal) * f64::from(m.vtotal)))
        .max_by(f64::total_cmp)
}

/// A monitor's work area: its rect cut by the desktop's (`_NET_WORKAREA`: x, y, w, h), or the
/// whole of it when they do not meet.
fn work_of(rect: [i32; 4], area: &[u32]) -> [i32; 4] {
    let Some(&[x, y, w, h]) = area.get(..4) else { return rect };
    let (x, y) = (x as i32, y as i32);
    let work = [rect[0].max(x), rect[1].max(y), rect[2].min(x + w as i32), rect[3].min(y + h as i32)];
    if work[0] < work[2] && work[1] < work[3] {
        work
    } else {
        rect
    }
}

/// Work areas (left, top, width, height) of all monitors, the primary first.
pub fn monitor_work_areas() -> Vec<[i32; 4]> {
    displays().into_iter().map(|d| [d.work[0], d.work[1], d.work[2] - d.work[0], d.work[3] - d.work[1]]).collect()
}

/// The primary monitor: (width, height, scale), the scale from Xft.dpi as KDE sets it for X11
/// programs that scale themselves.
pub fn primary_screen() -> (i32, i32, f32) {
    let (w, h) = displays().first().map_or((1920, 1080), |d| (d.rect[2] - d.rect[0], d.rect[3] - d.rect[1]));
    let dpi = x().and_then(|x| x11rb::resource_manager::new_from_default(&x.conn).ok()).and_then(|db| db.get_string("Xft.dpi", "").and_then(|v| v.trim().parse::<f32>().ok()));
    (w, h, (dpi.unwrap_or(96.0) / 96.0).clamp(0.5, 4.0))
}

/// Makes `picture` (`side` pixels square: red, green, blue and alpha, the alpha multiplied in) the
/// mouse pointer over a window of his, its middle the tip. The compositor moves it, never late.
pub fn pointer_picture(hwnd: isize, side: u16, picture: &[u8]) -> Option<()> {
    use x11rb::protocol::render::{ConnectionExt as _, PictType};
    use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ImageFormat};
    let X { conn, .. } = x()?;
    let win = window(hwnd);
    let formats = conn.render_query_pict_formats().ok()?.reply().ok()?.formats;
    let argb = formats.iter().find(|f| f.type_ == PictType::DIRECT && f.depth == 32 && (f.direct.alpha_shift, f.direct.alpha_mask, f.direct.red_shift, f.direct.blue_shift) == (24, 0xff, 16, 0))?.id;
    let bgra: Vec<u8> = picture.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    let [pixels, gc, source, cursor] = [conn.generate_id().ok()?, conn.generate_id().ok()?, conn.generate_id().ok()?, conn.generate_id().ok()?];
    conn.create_pixmap(32, pixels, win, side, side).ok()?;
    conn.create_gc(gc, pixels, &Default::default()).ok()?;
    conn.put_image(ImageFormat::Z_PIXMAP, pixels, gc, side, side, 0, 0, 0, 32, &bgra).ok()?;
    conn.render_create_picture(source, pixels, argb, &Default::default()).ok()?;
    conn.render_create_cursor(cursor, source, side / 2, side / 2).ok()?;
    let given = conn.change_window_attributes(win, &ChangeWindowAttributesAux::new().cursor(cursor)).ok()?.check();
    // (The window keeps the pointer for as long as it wears it.)
    let _ = (conn.free_cursor(cursor).map(drop), conn.render_free_picture(source).map(drop), conn.free_gc(gc).map(drop), conn.free_pixmap(pixels).map(drop), conn.flush());
    given.ok()
}

/// Where the pointer is on the screen and whether its left button is held, as XWayland knows
/// it (true over his own windows, which are X11's).
pub fn pointer() -> Option<(i32, i32, bool)> {
    let x = x()?;
    let p = x.conn.query_pointer(x.root).ok()?.reply().ok()?;
    Some((i32::from(p.root_x), i32::from(p.root_y), u16::from(p.mask) & u16::from(KeyButMask::BUTTON1) != 0))
}

/// The bounds (left, top, right, bottom) of the monitor the middle of a window is on.
pub fn window_display_rect(hwnd: isize) -> Option<[i32; 4]> {
    let [l, t, r, b] = rect_of(x()?, window(hwnd))?;
    let (cx, cy) = ((l + r) / 2, (t + b) / 2);
    let all = displays();
    all.iter().find(|d| (d.rect[0]..d.rect[2]).contains(&cx) && (d.rect[1]..d.rect[3]).contains(&cy)).or(all.first()).map(|d| d.rect)
}

/// The window covers its whole monitor.
pub fn covers_monitor(hwnd: isize) -> bool {
    let (Some(x), Some(m)) = (x(), window_display_rect(hwnd)) else { return false };
    rect_of(x, window(hwnd)).is_some_and(|r| r[0] <= m[0] && r[1] <= m[1] && r[2] >= m[2] && r[3] >= m[3])
}

/// Stretches a window over its whole monitor.
pub fn cover_monitor(hwnd: isize) -> Result<(), String> {
    let [l, t, r, b] = window_display_rect(hwnd).ok_or("could not read the window's monitor")?;
    set_window_rect(hwnd, [l, t, r - l, b - t])
}

/// Where a window goes on its monitor (`win32::place` and `win32::snap`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
    /// Its size times this, round its middle.
    Scale(f32),
}

/// The bounds (x, y, w, h) a window of bounds `now` takes at `spot` on monitor `[l, t, r, b]`: a
/// half of it, a corner 16 px in, the middle, or another size; always inside the monitor.
pub fn spot_in(spot: Spot, [l, t, r, b]: [i32; 4], [x, y, ow, oh]: [i32; 4]) -> [i32; 4] {
    let (mw, mh, margin) = (r - l, b - t, 16);
    let (w, h) = match spot {
        Spot::Scale(f) => (((ow as f32 * f) as i32).clamp(320.min(mw), mw), ((oh as f32 * f) as i32).clamp(240.min(mh), mh)),
        Spot::Left | Spot::Right => (mw / 2, mh),
        _ => (ow.min(mw), oh.min(mh)),
    };
    match spot {
        Spot::Left => [l, t, w, h],
        Spot::Right => [r - w, t, w, h],
        Spot::TopLeft => [l + margin, t + margin, w, h],
        Spot::TopRight => [r - margin - w, t + margin, w, h],
        Spot::BottomLeft => [l + margin, b - margin - h, w, h],
        Spot::BottomRight => [r - margin - w, b - margin - h, w, h],
        Spot::Center => [l + (mw - w) / 2, t + (mh - h) / 2, w, h],
        Spot::Scale(_) => [(x + (ow - w) / 2).clamp(l, r - w), (y + (oh - h) / 2).clamp(t, b - h), w, h],
    }
}

/// Puts a window of his at `spot` on its monitor.
pub fn arrange(hwnd: isize, spot: Spot) -> Result<(), String> {
    let (now, ..) = window_state(hwnd).ok_or("the window is gone")?;
    let monitor = window_display_rect(hwnd).ok_or("could not read the window's monitor")?;
    set_window_rect(hwnd, spot_in(spot, monitor, now))
}

#[cfg(test)]
mod tests {
    use super::{spot_in, step_period, work_of, Spot};

    /// A refresh the compositor missed is passed over; a rate that has changed is taken.
    #[test]
    fn a_missed_refresh_is_no_new_rate() {
        let rate = 1e6 / 180.0;
        let (each, odd, steps) = step_period(0.0, 0, 2.0 * rate, 2, rate);
        assert!((each / rate - 1.0).abs() < 1e-9 && (odd, steps) == (0, 2), "the first step is the rate: {each} {odd} {steps}");
        // (Two of XWayland's numbers 3 refreshes apart: one refresh brought no new frame of his.)
        let (each, odd, steps) = step_period(each, odd, 3.0 * rate, 2, rate);
        assert!((each / rate - 1.0).abs() < 1e-9 && (odd, steps) == (0, 3), "a refresh it did not count is counted: {each} {odd} {steps}");
        let (mut each, mut odd, steps) = step_period(each, odd, 2.04 * rate, 2, rate);
        assert!((each / rate - 1.002).abs() < 1e-9 && (odd, steps) == (0, 2), "a step near it is averaged in: {each} {odd} {steps}");
        // (The window on a monitor of 60 Hz.)
        let slow = 1e6 / 60.0;
        for _ in 0..2 {
            (each, odd, _) = step_period(each, odd, 2.0 * slow, 2, slow);
        }
        assert!((each / rate - 1.002).abs() < 1e-9, "two in a row are still passed over: {each}");
        (each, odd, _) = step_period(each, odd, 2.0 * slow, 2, slow);
        assert_eq!((each, odd), (slow, 0), "the third in a row is a new rate");
    }

    #[test]
    fn a_monitors_work_area_is_its_share_of_the_desktops() {
        // Two monitors side by side, a 44 px panel along the bottom of the desktop.
        let area = [0, 0, 3840, 1036];
        assert_eq!(work_of([0, 0, 1920, 1080], &area), [0, 0, 1920, 1036]);
        assert_eq!(work_of([1920, 0, 3840, 1080], &area), [1920, 0, 3840, 1036]);
        assert_eq!(work_of([0, 0, 1920, 1080], &[]), [0, 0, 1920, 1080], "no work area told: the whole monitor");
        assert_eq!(work_of([4000, 0, 5920, 1080], &area), [4000, 0, 5920, 1080], "off the work area: the whole monitor");
    }

    #[test]
    fn a_window_goes_to_a_half_a_corner_the_middle_or_another_size_inside_its_monitor() {
        let monitor = [1920, 0, 3840, 1080];
        let window = [2000, 100, 800, 600];
        assert_eq!(spot_in(Spot::Left, monitor, window), [1920, 0, 960, 1080]);
        assert_eq!(spot_in(Spot::Right, monitor, window), [2880, 0, 960, 1080]);
        assert_eq!(spot_in(Spot::TopRight, monitor, window), [3840 - 16 - 800, 16, 800, 600]);
        assert_eq!(spot_in(Spot::BottomLeft, monitor, window), [1936, 1080 - 16 - 600, 800, 600]);
        assert_eq!(spot_in(Spot::Center, monitor, window), [1920 + 560, 240, 800, 600]);
        assert_eq!(spot_in(Spot::Scale(1.2), monitor, window), [1920, 40, 960, 720], "grown round its middle");
        let big = spot_in(Spot::Scale(10.0), monitor, window);
        assert_eq!(big[2..], [1920, 1080], "never larger than the monitor");
        let small = spot_in(Spot::Scale(0.01), monitor, window);
        assert_eq!(small[2..], [320, 240], "never smaller than 320 × 240");
        for spot in [Spot::Left, Spot::Right, Spot::TopLeft, Spot::TopRight, Spot::BottomLeft, Spot::BottomRight, Spot::Center, Spot::Scale(1.2)] {
            let [x, y, w, h] = spot_in(spot, monitor, window);
            assert!(x >= 1920 && y >= 0 && x + w <= 3840 && y + h <= 1080, "{spot:?} stays on its monitor");
        }
    }

    /// Probe (KDE): a red window of the desktop's type, sunk, stands behind Plasma's own desktop,
    /// seen through it only while that desktop is clear (his wallpaper), and his keys' layer over
    /// the desktop takes the pointer on its key (yellow, 200,200 200×120) alone: what it hears is
    /// printed. `JAI_PROBE_DESKTOP=<secs> cargo test --release probe_a_desktop_window -- --ignored
    /// --nocapture`, in a nested Plasma (the README's Tests).
    #[test]
    #[ignore]
    fn probe_a_desktop_window_behind_plasmas_desktop() {
        use x11rb::connection::Connection as _;
        use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _, CreateGCAux, CreateWindowAux, PropMode, Rectangle, WindowClass};
        use x11rb::wrapper::ConnectionExt as _;
        let Some(secs) = std::env::var("JAI_PROBE_DESKTOP").ok().and_then(|s| s.parse::<u64>().ok()) else { return };
        let x = super::x().expect("an X server");
        let screen = &x.conn.setup().roots[0];
        let (w, h) = (screen.width_in_pixels, screen.height_in_pixels);
        let win = x.conn.generate_id().unwrap();
        x.conn.create_window(screen.root_depth, win, x.root, 0, 0, w, h, 0, WindowClass::INPUT_OUTPUT, screen.root_visual, &CreateWindowAux::new().background_pixel(0x00ff_0000)).unwrap();
        x.conn.change_property32(PropMode::REPLACE, win, x.atoms._NET_WM_WINDOW_TYPE, AtomEnum::ATOM, &[x.atoms._NET_WM_WINDOW_TYPE_DESKTOP]).unwrap();
        x.conn.map_window(win).unwrap();
        x.conn.flush().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert!(super::desktop_type(win as isize));
        super::sink(win as isize);
        let key = Rectangle { x: 200, y: 200, width: 200, height: 120 };
        let gc = x.conn.generate_id().unwrap();
        x.conn.create_gc(gc, win, &CreateGCAux::new().foreground(0x00ff_d400)).unwrap();
        x.conn.poly_fill_rectangle(win, gc, &[key]).unwrap();
        x.conn.flush().unwrap();
        fn heard(what: super::KeyPointer, x: i32, y: i32) {
            println!("{what:?} at {x},{y}");
        }
        super::show_keys(Some([0, 0, i32::from(w), i32::from(h)]), heard);
        super::shape_keys(&[[200, 200, 200, 120]]);
        println!("A red desktop window {win:#x} over {w}×{h}, sunk, his key on it; {secs} s");
        std::thread::sleep(std::time::Duration::from_secs(secs));
        super::show_keys(None, heard);
        x.conn.destroy_window(win).unwrap();
        x.conn.flush().unwrap();
    }

    #[test]
    fn an_x_button_is_the_pointers_left_right_middle_or_wheel() {
        use super::{key_button, KeyPointer};
        assert_eq!(key_button(1, true), Some(KeyPointer::Button(0, true)));
        assert_eq!(key_button(1, false), Some(KeyPointer::Button(0, false)));
        assert_eq!(key_button(3, true), Some(KeyPointer::Button(1, true)), "X's third button is the right one");
        assert_eq!(key_button(2, false), Some(KeyPointer::Button(2, false)));
        assert_eq!(key_button(4, true), Some(KeyPointer::Wheel(1.0)), "the wheel turned away from Sir");
        assert_eq!(key_button(5, true), Some(KeyPointer::Wheel(-1.0)));
        assert_eq!(key_button(4, false), None, "a notch is its press alone");
        assert_eq!(key_button(8, true), None);
    }

    #[test]
    fn without_an_x_server_every_call_is_harmless() {
        // (The tests run where there may be no X server: then nothing is found and nothing fails.)
        if std::env::var_os("DISPLAY").is_some() {
            return;
        }
        assert!(super::own_windows().is_empty());
        assert_eq!(super::own_window("J.A.I."), None);
        super::open_inactive("J.A.I.");
        assert_eq!(super::fullscreen_inactive("J.A.I."), None);
        assert!(super::displays().is_empty());
        assert_eq!(super::primary_screen().2, 1.0);
        assert!(super::click_through(1, true).is_err());
        assert_eq!(super::tend_orb("J.A.I. // orb", true, &[[0, 0, 96, 96]]), None);
    }
}
