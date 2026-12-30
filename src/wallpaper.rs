//! J.A.I. as the desktop's background (Sir, 2026-11-13: "I want Jay to basically only be my PC
//! background and all the windows he can create should … be detached windows … when I talk to
//! JAI but he isn't visible his orb should detach from the background and move to the left down
//! corner of the monitor I am using … and when he isn't used the orb should move back to the
//! background after 5 seconds. But he shouldn't teleport windows and his orb around").
//!
//! The board's own window, spread over the monitors, is handed to the desktop as the layer
//! between its wallpaper and its icons: it is the board across every monitor, drawn by the very
//! same code. The desktop lets no click through to it, so a mouse hook passes the pointer on
//! while it is over the bare desktop: a press on one of his keys is his alone, every other
//! click stays the desktop's. Nothing here draws: `gui` does, and asks this module where things
//! stand.

use eframe::egui::{self, pos2, vec2, Rect};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the background stands.
#[derive(Debug, Clone, PartialEq)]
pub enum Standing {
    /// He is the board, in a window.
    Off,
    /// The window is being made plain and put in place; the desktop is asked next.
    Arriving,
    /// The desktop has it behind its icons.
    On,
    /// The desktop would not take it (why). It is asked again every `ASK_AGAIN`.
    #[cfg_attr(not(windows), allow(dead_code))]
    Refused(String),
}

struct State {
    standing: Standing,
    since: Instant,
    /// The desktop was asked (once per arrival, and again when the rect changes).
    #[cfg_attr(not(windows), allow(dead_code))]
    asked: bool,
    hwnd: isize,
    /// Where it stands on the screen: left, top, right, bottom.
    rect: [i32; 4],
    looked: Instant,
    ppp: f32,
    /// The pointer over the desktop, as the board is to see it in its next frame.
    events: Vec<egui::Event>,
    over: bool,
    /// The buttons whose press was his (their release is his too).
    held: u8,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// What came of asking the desktop (from the Win32 worker).
#[cfg(windows)]
static ASKED: Mutex<Option<Result<(), String>>> = Mutex::new(None);
/// Read by the mouse hook without a lock: he is the background; one of his keys is under the
/// pointer.
static ON: AtomicBool = AtomicBool::new(false);
static HOT: AtomicBool = AtomicBool::new(false);
/// A game is on a screen.
static GAME: AtomicBool = AtomicBool::new(false);
/// Another program's window hides the background's emblem (`hidden_now`).
static HIDDEN: AtomicBool = AtomicBool::new(false);
/// Nothing of the emblem is in sight: windows cover all of it (`OUT_OF_SIGHT_FROM`).
static OUT_OF_SIGHT: AtomicBool = AtomicBool::new(false);
/// Nothing of the whole home screen (his strips, the lines under the emblem) is in sight.
static HOME_COVERED: AtomicBool = AtomicBool::new(false);

/// How long the window is given to become plain and stand in place before the desktop is asked.
const SETTLE: Duration = Duration::from_millis(350);
/// How often its place in the desktop is looked at.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// How long after a refusal the desktop is asked again (Explorer may have been starting).
#[cfg(windows)]
const ASK_AGAIN: Duration = Duration::from_secs(30);
/// The emblem counts as hidden when one window covers more than this share of it, and as
/// seen again once less than `SEEN_BELOW` of it is covered. (Between the two it stays what it
/// was: a window half over it does not send the orb to and fro.)
const HIDDEN_FROM: f32 = 0.3;
const SEEN_BELOW: f32 = 0.12;
/// Nobody sees the emblem once windows together cover this share of it (the gap of a few
/// pixels between two tiled windows shows nothing of it). Until then he draws it for Sir:
/// half covered it still turns in plain sight (Sir, 2026-12-12: "really laggy").
const OUT_OF_SIGHT_FROM: f32 = 0.97;

/// Whether the emblem is hidden, with the `share` of it (0 to 1) that a window covers now.
fn hidden_now(was: bool, share: f32) -> bool {
    share > HIDDEN_FROM || (was && share >= SEEN_BELOW)
}

/// The rect (left, top, right, bottom) the background covers: the box around every monitor, or
/// Sir's first one. None without a monitor.
pub fn rect_for(all: bool, monitors: &[crate::monitors::Monitor]) -> Option<[i32; 4]> {
    if all {
        crate::monitors::virtual_bounds(monitors).map(|[x, y, w, h]| [x, y, x + w, y + h])
    } else {
        crate::monitors::primary(monitors).map(|m| m.rect)
    }
}

/// Whether the background is asked for or standing (the board is no window then).
pub fn in_use() -> bool {
    lock(&STATE).as_ref().is_some_and(|s| matches!(s.standing, Standing::Arriving | Standing::On))
}

/// One step, from every frame of the board. `want`: the rect the background is to cover (None:
/// he is the board); `ppp`: the window's pixels per point; `gaming`: a game is in front (its
/// mouse is left alone). Returns where the background stands; `gui` sends the window's own
/// commands when that changes.
#[cfg(windows)]
pub fn tick(hwnd: isize, want: Option<[i32; 4]>, ppp: f32, gaming: bool) -> Standing {
    use crate::win32_desktop as desk;
    GAME.store(crate::hud_feel::game_on_screen(), Ordering::Release);
    let mut guard = lock(&STATE);
    let now = Instant::now();
    let s = guard.get_or_insert_with(|| State { standing: Standing::Off, since: now, asked: false, hwnd, rect: [0; 4], looked: now, ppp, events: Vec::new(), over: false, held: 0 });
    s.ppp = ppp.max(0.1);
    s.hwnd = hwnd;
    let Some(rect) = want.filter(|_| hwnd != 0) else {
        if matches!(s.standing, Standing::On | Standing::Arriving) {
            let was_on = s.standing == Standing::On;
            ON.store(false, Ordering::Release);
            HOT.store(false, Ordering::Release);
            desk::mouse_hook(false);
            s.events.clear();
            (s.over, s.held) = (false, 0);
            if was_on {
                // Back out of the desktop, on the window's own thread: a plain window on Sir's
                // first monitor, which `gui` then gives its shape.
                // (A scripted session's: on that session's own monitor, never on Sir's.)
                let monitors = crate::monitors::list();
                let own = crate::gui::test_session_monitor().and_then(|n| monitors.iter().find(|m| m.index == n));
                let to = own.or_else(|| crate::monitors::primary(&monitors)).map_or([80, 60, 1280, 720], |m| {
                    let inset = (m.width().min(m.height()) / 8).max(40);
                    [m.rect[0] + inset, m.rect[1] + inset, m.width() - 2 * inset, m.height() - 2 * inset]
                });
                match desk::detach(hwnd, to) {
                    Ok(()) => tracing::info!("[DESKTOP] He is the board again: his window has left the desktop"),
                    Err(e) => tracing::warn!("[DESKTOP] His window could not leave the desktop: {e}"),
                }
            }
        }
        (s.standing, s.since, s.asked) = (Standing::Off, now, false);
        return Standing::Off;
    };
    match s.standing.clone() {
        Standing::Off => {
            (s.standing, s.since, s.asked, s.rect) = (Standing::Arriving, now, false, rect);
            *lock(&ASKED) = None;
            tracing::info!("[DESKTOP] He becomes the desktop's background: {}×{} at {},{}", rect[2] - rect[0], rect[3] - rect[1], rect[0], rect[1]);
        }
        Standing::Arriving => {
            if !s.asked && s.since.elapsed() > SETTLE {
                s.asked = true;
                s.rect = rect;
                ask(hwnd, rect);
            }
            match lock(&ASKED).take() {
                Some(Ok(())) => {
                    // (Looked at again soon: at the start the window library shows the window
                    // once more after its first frame, and writes its styles anew as it does.)
                    (s.standing, s.since, s.looked) = (Standing::On, now, now.checked_sub(LOOK_EVERY - Duration::from_millis(400)).unwrap_or(now));
                    ON.store(true, Ordering::Release);
                    tracing::info!("[DESKTOP] The desktop took him behind its icons ({})", crate::win32::backdrop_standing(hwnd));
                }
                Some(Err(why)) => {
                    tracing::warn!("[DESKTOP] The desktop would not take him: {why}");
                    (s.standing, s.since) = (Standing::Refused(why), now);
                }
                None => {}
            }
        }
        Standing::On => {
            desk::mouse_hook(!gaming);
            // (An answer to a second asking: a refusal now is only logged, he stays.)
            if let Some(Err(why)) = lock(&ASKED).take() {
                tracing::warn!("[DESKTOP] His place behind the icons could not be put right: {why}");
            }
            if rect != s.rect {
                // The monitors changed, or he is to cover all of them (or one) from now on.
                tracing::info!("[DESKTOP] The background now covers {}×{} at {},{}", rect[2] - rect[0], rect[3] - rect[1], rect[0], rect[1]);
                s.rect = rect;
                ask(hwnd, rect);
            } else if s.looked.elapsed() > LOOK_EVERY {
                s.looked = now;
                crate::win32::run_detached(move || {
                    desk::learn_desktop();
                    match desk::standing(hwnd) {
                        // (Gone with the desktop: `gui` opens the window anew.)
                        None => {}
                        Some((true, true, at)) if at == rect => {
                            if let Ok(true) = crate::win32::keep_behind_desktop_icons(hwnd) {
                                tracing::info!("[DESKTOP] Something had come between the icons and him; he is right under them again");
                            }
                        }
                        Some((hung, styled, at)) => {
                            tracing::info!("[DESKTOP] His window had left its place in the desktop (in it: {hung}, as the desktop needs it: {styled}, at {at:?}): put back");
                            *lock(&ASKED) = Some(crate::win32::attach_behind_desktop_icons(hwnd, rect));
                        }
                    }
                });
            }
        }
        // He is always the background: the desktop is asked again until it takes him.
        Standing::Refused(_) => match lock(&ASKED).take() {
            Some(Ok(())) => {
                (s.standing, s.since, s.looked) = (Standing::On, now, now.checked_sub(LOOK_EVERY).unwrap_or(now));
                ON.store(true, Ordering::Release);
                tracing::info!("[DESKTOP] The desktop took him behind its icons after all ({})", crate::win32::backdrop_standing(hwnd));
            }
            Some(Err(why)) => tracing::warn!("[DESKTOP] Asked again, the desktop would still not take him: {why}"),
            None if s.since.elapsed() > ASK_AGAIN => {
                (s.since, s.rect) = (now, rect);
                ask(hwnd, rect);
            }
            None => {}
        },
    }
    s.standing.clone()
}

/// KDE (his windows are X11 ones, under XWayland; Sir, 2026-12-05: "i want him to be the real
/// background. I should still be able to put app icons in front"). His board is a window of the
/// desktop's own type (`under_icons`), and Plasma's desktop gets his wallpaper (`plasma`), which
/// leaves it clear: he lies beneath it then, its icons, their selection and its menu in front of
/// him and Sir's as ever, and a clear layer over the desktop takes the pointer over his keys
/// alone (`x11::show_keys`). Until the desktop is clear (Plasma not up yet, a scripted session,
/// the wallpaper to show through his black) he stands over it, under every other window.
#[cfg(not(windows))]
pub fn tick(hwnd: isize, want: Option<[i32; 4]>, ppp: f32, _gaming: bool) -> Standing {
    GAME.store(crate::hud_feel::game_on_screen(), Ordering::Release);
    let mut guard = lock(&STATE);
    let now = Instant::now();
    let s = guard.get_or_insert_with(|| State { standing: Standing::Off, since: now, asked: false, hwnd, rect: [0; 4], looked: now, ppp, events: Vec::new(), over: false, held: 0 });
    (s.ppp, s.hwnd) = (ppp.max(0.1), hwnd);
    // (Asked before he is put in place: a desktop given back is no longer clear for this frame's look.)
    plasma::wish(want.filter(|_| matches!(s.standing, Standing::On) && hwnd != 0 && plasma::desktop_window(hwnd) && !crate::gui::wallpaper_shows() && !behind_shell()));
    let Some(rect) = want.filter(|_| hwnd != 0) else {
        if matches!(s.standing, Standing::On | Standing::Arriving) {
            // (Back as a window: `gui` gives it its place and shape.)
            stand_board(s, None);
            tracing::info!("[DESKTOP] He is the board again: his window is a window again");
        }
        (s.standing, s.since) = (Standing::Off, now);
        return Standing::Off;
    };
    // Beneath the desktop as soon as it is clear, over it as soon as it is not.
    let moved = plasma::CLEAR.load(Ordering::Acquire) != ON.load(Ordering::Acquire);
    match s.standing.clone() {
        Standing::Off => {
            (s.standing, s.since, s.rect) = (Standing::Arriving, now, rect);
            tracing::info!("[DESKTOP] He becomes the desktop's background: {}×{} at {},{}", rect[2] - rect[0], rect[3] - rect[1], rect[0], rect[1]);
        }
        Standing::Arriving if s.since.elapsed() > SETTLE => {
            stand_board(s, Some(rect));
            (s.standing, s.since, s.rect, s.looked) = (Standing::On, now, rect, now);
            tracing::info!("[DESKTOP] He stands under every window as the desktop's background");
        }
        // Put in place again every look: the monitors change, and KWin takes no state of a
        // window it does not show yet (at the start it may not).
        Standing::On if rect != s.rect || s.looked.elapsed() > LOOK_EVERY || moved => {
            if rect != s.rect {
                tracing::info!("[DESKTOP] The background now covers {}×{} at {},{}", rect[2] - rect[0], rect[3] - rect[1], rect[0], rect[1]);
            }
            (s.rect, s.looked) = (rect, now);
            stand_board(s, Some(rect));
        }
        _ => {}
    }
    s.standing.clone()
}

/// His window under every other one and off the task manager, over `rect` (left, top, right,
/// bottom); None undoes that.
#[cfg(not(windows))]
pub fn stand(hwnd: isize, rect: Option<[i32; 4]>) {
    use crate::x11 as wm;
    let on = rect.is_some();
    wm::keep_below(hwnd, on);
    wm::skip_taskbar(hwnd, on);
    if let Some([l, t, r, b]) = rect {
        wm::place(hwnd, [l, t, r - l, b - t]);
        wm::sink(hwnd);
    }
}

/// The board over `rect` as the background (`stand`, None undoes it). A window of the desktop's
/// type lies beneath Plasma's desktop while that is clear, his keys' layer over it, and stands
/// over it otherwise (the first of its kind, under every other window).
#[cfg(not(windows))]
fn stand_board(s: &mut State, rect: Option<[i32; 4]>) {
    use crate::x11 as wm;
    let hwnd = s.hwnd;
    let desktop = rect.is_some() && plasma::desktop_window(hwnd);
    // Beneath the desktop only with his keys' layer over it. Without it no click reaches his
    // keys, and a desktop that stands alone on a screen KWin may show as it is, clear, on a
    // plane of its own (the layer, a window KWin composes, keeps it drawing him).
    let beneath = wm::show_keys(rect.filter(|_| desktop && plasma::CLEAR.load(Ordering::Acquire)), heard);
    match rect {
        Some([l, t, r, b]) if desktop => {
            // (Kept below too, though his kind lies under every window anyway: that is how his
            // background is told among the windows, `covered_share`.)
            wm::keep_below(hwnd, true);
            wm::skip_taskbar(hwnd, true);
            wm::place(hwnd, [l, t, r - l, b - t]);
            if beneath {
                wm::sink(hwnd);
            } else {
                wm::raise(hwnd);
            }
        }
        _ => stand(hwnd, rect),
    }
    if ON.swap(beneath, Ordering::AcqRel) != beneath {
        tracing::info!("[DESKTOP] {}", if beneath { "I lie beneath Plasma's desktop: its icons are in front of me, my keys still take their clicks" } else { "I stand over Plasma's desktop, under every window" });
        // (Nothing of the pointer over his keys is left for a frame that no longer takes it.)
        (s.events, s.over, s.held) = (Vec::new(), false, 0);
    }
}

/// What the pointer did over his keys' layer (on its thread): the board's own pointer input.
#[cfg(not(windows))]
fn heard(what: crate::x11::KeyPointer, x: i32, y: i32) {
    let woke = lock(&STATE).as_mut().is_some_and(|s| on_keys(s, what, x, y));
    if woke {
        wake();
    }
}

/// One event of the pointer over his keys' layer, at a point on the screen, as the board's
/// pointer input: whether his board is to draw.
#[cfg(not(windows))]
fn on_keys(s: &mut State, what: crate::x11::KeyPointer, x: i32, y: i32) -> bool {
    use crate::x11::KeyPointer;
    let kind = match what {
        KeyPointer::Move | KeyPointer::Gone => MouseKind::Move,
        KeyPointer::Button(b, true) => MouseKind::Down(b),
        KeyPointer::Button(b, false) => MouseKind::Up(b),
        KeyPointer::Wheel(notches) => MouseKind::Wheel(notches),
    };
    // (The layer is there only over his keys: anything over it is over one of them.)
    let over = what != KeyPointer::Gone;
    took(s, kind, local(s.rect, s.ppp, x, y), over, over).1
}

/// Whether his board is to be a window of the desktop's own type, to lie beneath Plasma's
/// desktop: a KDE session where his windows are X11 ones (XWayland), not a scripted one (it
/// never touches Sir's desktop; `JAI_TAKE_DESKTOP` lets one in a nested Plasma do it). `gui`
/// asks before the window is made: KWin reads a window's type once.
#[cfg(not(windows))]
pub fn under_icons() -> bool {
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|part| part.eq_ignore_ascii_case("KDE")));
    kde && std::env::var_os("DISPLAY").is_some() && (!crate::platform::in_test_session() || std::env::var_os("JAI_TAKE_DESKTOP").is_some())
}

/// Plasma's desktop with his wallpaper (`org.jai.background`): it draws nothing and leaves the
/// desktop clear, so he shows through it, beneath its icons. Sir's own wallpaper stays in the
/// desktop's settings, its plugin beside his as `Before`, and is given back when he quits, and
/// while the wallpaper is to show through his black (Opacity under 100: Plasma's desktop is
/// wallpaper and icons in one, so it can stand only over him or under him). The desktops of the
/// screens his board covers are his, in the activity in use; the D-Bus calls run on a thread
/// of their own.
///
/// A clear desktop is not yet one KWin draws him beneath. Its window was made opaque, and Qt
/// never takes back what it told KWin then: KWin leaves out all that lies beneath it, and the
/// screen keeps whatever it showed there last (Sir, 2026-12-05: "really really bad graphic
/// bugs"). So KWin gets a script first (`script`): Plasma's desktop windows on his screens are
/// a breath less than opaque as a whole, and those KWin blends over him. Afterwards KWin's own
/// picture is looked at (`drawn`); where he is not in it, the desktop gets its wallpaper back
/// and he stands over it.
///
/// His wallpaper is clear only while he holds `org.jai.Desktop` on the session bus, a name the
/// bus takes back when its holder ends, however it ends. A desktop left with his wallpaper (a
/// logout quicker than his goodbye, a crash) is black until he is back, and no hole. (A Plasma
/// without the service watcher for QML shows it clear at all times, as before.)
#[cfg(not(windows))]
mod plasma {
    use super::lock;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Mutex, OnceLock};
    use std::time::{Duration, Instant};

    pub const PLUGIN: &str = "org.jai.background";
    /// What Plasma's own wallpaper is.
    const PLASMAS_OWN: &str = "org.kde.image";
    /// The name KWin knows his script by.
    const SCRIPT: &str = "jai-desktop";
    /// How often the desktops are looked at while he lies beneath them (a monitor plugged in gets
    /// a desktop of its own, with Plasma's wallpaper).
    const LOOK_AGAIN: Duration = Duration::from_secs(10);
    /// How long his board has to lie down beneath a desktop just made clear, and KWin to draw
    /// it there, before KWin's picture is looked at.
    const LIES_BY: Duration = Duration::from_secs(3);
    const DRAWN_BY: Duration = Duration::from_millis(700);
    /// How long the end waits for Plasma to take its wallpapers back (it loads a picture before
    /// it answers the next call: a second a screen on a busy PC, after what its worker is at).
    const BACK_BY: Duration = Duration::from_secs(8);
    /// Why he stands over the desktop once KWin's picture showed nothing of him beneath it.
    const UNDRAWN: &str = "KWin draws nothing of me beneath it";
    /// The name he holds on the session bus while a desktop is his. His wallpaper is clear only
    /// while someone holds it (`PACKAGE`): a desktop left with it, however he ended, is black
    /// as Plasma made it, never a hole that nothing is drawn into.
    pub const HELD: &str = "org.jai.Desktop";

    /// Plasma's desktop is clear (his wallpaper) on every screen under his board.
    pub static CLEAR: AtomicBool = AtomicBool::new(false);
    /// He is to lie beneath it; he ever was in this run (only then is it given back at the end).
    static WANT: AtomicBool = AtomicBool::new(false);
    static WANTED: AtomicBool = AtomicBool::new(false);
    /// He is ending: the desktop has its wallpaper back for good. (His board still draws a few
    /// frames after that, and each of them wished it clear again: it stayed his, and black.)
    static ENDED: AtomicBool = AtomicBool::new(false);
    /// KWin's picture showed nothing of him beneath a clear desktop: he stands over it for the
    /// rest of this run.
    static UNSEEN: AtomicBool = AtomicBool::new(false);
    /// The script KWin holds from this run of his.
    static SCRIPTED: Mutex<Option<String>> = Mutex::new(None);

    enum Job {
        /// (The board's rect on the screen.)
        Take([i32; 4]),
        /// (Its sender is told when the wallpapers are back.)
        GiveBack(Option<Sender<()>>),
    }

    /// Whether the board's window is of the desktop's type (a window's never changes, once made).
    pub fn desktop_window(hwnd: isize) -> bool {
        static KNOWN: Mutex<Option<(isize, bool)>> = Mutex::new(None);
        let mut known = lock(&KNOWN);
        match *known {
            Some((window, desktop)) if window == hwnd => desktop,
            _ => {
                let desktop = crate::x11::desktop_type(hwnd);
                *known = Some((hwnd, desktop));
                desktop
            }
        }
    }

    /// From every frame of the board: the rect it covers while he is to lie beneath the desktop.
    pub fn wish(board: Option<[i32; 4]>) {
        static ASKED: Mutex<Option<(Instant, [i32; 4])>> = Mutex::new(None);
        let board = board.filter(|_| !ENDED.load(Ordering::Acquire));
        let was = WANT.swap(board.is_some(), Ordering::AcqRel);
        let mut asked = lock(&ASKED);
        match board {
            Some(board) => {
                if !was || asked.is_none_or(|(at, over)| over != board || at.elapsed() > LOOK_AGAIN) {
                    *asked = Some((Instant::now(), board));
                    WANTED.store(true, Ordering::Release);
                    send(Job::Take(board));
                }
            }
            None if was => {
                // He stands over the desktop first (this frame's look), then it gets its wallpaper.
                *asked = None;
                CLEAR.store(false, Ordering::Release);
                send(Job::GiveBack(None));
            }
            None => {}
        }
    }

    /// At the end: Sir's wallpapers back where his lie (if he ever took them in this run), waited
    /// for a moment at most.
    pub fn give_back_now() {
        ENDED.store(true, Ordering::Release);
        if !WANTED.load(Ordering::Acquire) {
            return;
        }
        WANT.store(false, Ordering::Release);
        CLEAR.store(false, Ordering::Release);
        let (done, back) = channel();
        send(Job::GiveBack(Some(done)));
        if back.recv_timeout(BACK_BY).is_err() {
            tracing::warn!("[DESKTOP] Plasma did not answer in time; its wallpapers are given back at my next end");
        }
    }

    fn send(job: Job) {
        static WORKER: OnceLock<Option<Sender<Job>>> = OnceLock::new();
        let worker = WORKER.get_or_init(|| {
            let (tx, rx) = channel::<Job>();
            std::thread::Builder::new()
                .name("jai-plasma".into())
                .spawn(move || {
                    let mut said = String::new();
                    // (KWin's picture is still to be looked at: he lies beneath a desktop taken in
                    // this run, and nothing of it was to be seen yet.)
                    let mut unlooked = false;
                    for job in rx {
                        match job {
                            // (No longer wanted, at his end above all: what was still asked
                            // for would take the desktops again before they are given back.)
                            Job::Take(_) if !WANT.load(Ordering::Acquire) => {}
                            Job::Take(board) => {
                                let took = take(board);
                                let why = took.as_ref().err().cloned().unwrap_or_default();
                                if why != said && !why.is_empty() {
                                    tracing::warn!("[DESKTOP] Plasma's desktop stays over me ({why}): I stand over it, under every window");
                                }
                                said = why;
                                CLEAR.store(took.is_ok() && WANT.load(Ordering::Acquire), Ordering::Release);
                                crate::gui::refresh();
                                unlooked = took.is_ok() && (unlooked || took == Ok(true));
                                match unlooked.then(|| seen(board)).flatten() {
                                    None => {}
                                    Some(true) => unlooked = false,
                                    Some(false) => {
                                        // He stands over the desktop first, then it gets its wallpaper.
                                        UNSEEN.store(true, Ordering::Release);
                                        CLEAR.store(false, Ordering::Release);
                                        crate::gui::refresh();
                                        tracing::warn!("[DESKTOP] Plasma's desktop is clear, but {UNDRAWN}: it gets its wallpaper back, and I stand over it, under every window");
                                        (said, unlooked) = (UNDRAWN.into(), false);
                                        give_back();
                                    }
                                }
                            }
                            Job::GiveBack(done) => {
                                give_back();
                                if let Some(done) = done {
                                    let _ = done.send(());
                                }
                            }
                        }
                    }
                })
                .ok()
                .map(|_| tx)
        });
        if let Some(worker) = worker {
            let _ = worker.send(job);
        }
    }

    /// The screens to look at: as many as there are monitors (Plasma numbers its from 0).
    fn screens() -> u32 {
        (crate::monitors::recent().len() as u32).clamp(1, 16)
    }

    /// His monitors' rects on the screen (left, top, right, bottom).
    fn monitors() -> Vec<[i32; 4]> {
        crate::monitors::recent().iter().map(|m| m.rect).collect()
    }

    /// The desktops of the screens under `board` get his wallpaper, KWin his script first. Ok
    /// once each of them has it: true where something of it was done just now.
    fn take(board: [i32; 4]) -> Result<bool, String> {
        if UNSEEN.load(Ordering::Acquire) {
            return Err(UNDRAWN.into());
        }
        if on_planes(std::env::var("KWIN_USE_OVERLAYS").ok().as_deref(), &lit_drivers()) {
            return Err("with this graphics driver KWin shows a desktop on a plane of its own, without what lies beneath it".into());
        }
        let home = install()?;
        let screens = crate::kde::plasma_screens()?;
        let under = covered(board, &monitors(), &screens);
        if under.is_empty() {
            return Err("none of its screens lies under me".into());
        }
        let mut new = false;
        // (Another of him holds the desktops: KWin has one script for the two of them.)
        if crate::kde::held_elsewhere(HELD) {
            return Err("another J.A.I. lies beneath Plasma's desktops".into());
        }
        // KWin first: a desktop made clear before KWin sees through it keeps old pictures.
        let text = script(true);
        let mut scripted = lock(&SCRIPTED);
        if scripted.as_deref() != Some(text.as_str()) || !crate::kde::kwin_script_loaded(SCRIPT) {
            run(&home, &text)?;
            *scripted = Some(text);
            new = true;
        }
        drop(scripted);
        // Then his name: with it his wallpaper is clear, where a desktop already has it.
        crate::kde::hold(HELD, true).map_err(|e| format!("the name {HELD} is not mine on the session bus: {e}"))?;
        for (screen, plugin, _) in &screens {
            let (screen, his) = (*screen, plugin == PLUGIN);
            if !under.contains(&screen) {
                // (A screen his board no longer covers: its desktop is Sir's again.)
                if his {
                    back(screen)?;
                }
                continue;
            }
            if his {
                continue;
            }
            if !WANT.load(Ordering::Acquire) {
                return Err("no longer wanted".into());
            }
            crate::kde::set_plasma_wallpaper(PLUGIN, &[("Before", plugin.as_str())], screen)?;
            match crate::kde::plasma_wallpaper(screen)? {
                Some((now, _)) if now == PLUGIN => tracing::info!("[DESKTOP] Plasma's desktop on screen {screen} has my wallpaper now (it had '{plugin}'): I show through it, beneath its icons"),
                _ => return Err(format!("its screen {screen} kept its wallpaper")),
            }
            new = true;
        }
        Ok(new)
    }

    /// Every screen's desktop with his wallpaper gets back the one it had, and KWin lets go of
    /// his script: Plasma's desktops are whole again. His name goes first, so they are black
    /// meanwhile and never a hole. (Not where another of him holds them: they are his.)
    fn give_back() {
        if crate::kde::held_elsewhere(HELD) {
            return;
        }
        let _ = crate::kde::hold(HELD, false);
        let scripted = lock(&SCRIPTED).take().is_some() || crate::kde::kwin_script_loaded(SCRIPT);
        crate::kde::kwin_unload(SCRIPT);
        for screen in 0..screens() {
            if let Err(e) = back(screen) {
                return tracing::warn!("[DESKTOP] Plasma's wallpapers could not be given back ({e})");
            }
        }
        if scripted {
            // (The script once more, for no desktop of his: every one is opaque again, and
            // KWin lets go of it itself. Let go of from here it might not have run yet.)
            if let Err(e) = install().and_then(|home| run(&home, &script(false))) {
                tracing::warn!("[DESKTOP] Plasma's desktops stay a breath less than opaque ({e})");
            }
        }
    }

    /// Screen `screen`'s desktop gets back the wallpaper it had, where it has his (an error:
    /// Plasma does not answer).
    fn back(screen: u32) -> Result<(), String> {
        let Some((plugin, before)) = crate::kde::plasma_wallpaper(screen)? else { return Ok(()) };
        if plugin == PLUGIN {
            let before = before.filter(|b| !b.is_empty() && b != PLUGIN).unwrap_or_else(|| PLASMAS_OWN.into());
            match crate::kde::set_plasma_wallpaper(&before, &[], screen) {
                Ok(()) => tracing::info!("[DESKTOP] Plasma's desktop on screen {screen} has its wallpaper '{before}' back"),
                Err(e) => tracing::warn!("[DESKTOP] Plasma's desktop on screen {screen} kept mine ({e})"),
            }
        }
        Ok(())
    }

    /// Has KWin run his script `text` (kept in his package, where KWin reads it from).
    fn run(home: &std::path::Path, text: &str) -> Result<(), String> {
        let file = home.join("contents").join("code").join("desktop.js");
        std::fs::create_dir_all(file.parent().unwrap_or(home)).and_then(|()| std::fs::write(&file, text)).map_err(|e| format!("{}: {e}", file.display()))?;
        crate::kde::kwin_script(SCRIPT, &file)
    }

    /// KWin's script: while he lies beneath one of Plasma's desktops (`his`) every one of its
    /// desktop windows is a breath less than opaque as a whole, those it makes later too; else
    /// every one is opaque again, and KWin lets go of the script once it has run it. Every one,
    /// not those at his screens' places: as the monitors wake one may drop out and come back,
    /// and a desktop Plasma then made anew at a place the script was not told of stayed opaque
    /// over his clear wallpaper, the screen keeping old pictures (2026-12-05). One that wears a
    /// wallpaper of Plasma's looks as ever. (KWin's own format.)
    pub fn script(his: bool) -> String {
        format!(
            r#"// J.A.I. lies beneath Plasma's desktop, where its wallpaper is his and clear. Such a window
// still tells KWin that it hides what lies beneath it, and KWin would draw nothing there. A
// breath less than opaque as a whole, KWin blends it over him.
const his = {his};
function through(w) {{
    if (!w || !w.desktopWindow || String(w.resourceClass).indexOf("plasmashell") < 0) {{
        return;
    }}
    w.opacity = his ? 0.99 : 1;
}}
workspace.windowList().forEach(through);
if (his) {{
    workspace.windowAdded.connect(through);
}} else {{
    // No desktop is his any more: KWin lets go of this script itself, whenever it got to run it.
    callDBus("org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", "{SCRIPT}");
}}
"#
        )
    }

    /// The rect around these (left, top, right, bottom).
    fn around(rects: impl Iterator<Item = [f64; 4]>) -> Option<[f64; 4]> {
        rects.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
    }

    /// Plasma's screens (`kde::plasma_screens`) that `board` covers: those whose middle lies in
    /// it. `board` and `monitors` are in screen pixels, Plasma's places in its own units: the
    /// same picture, at another scale where the screens are scaled.
    pub fn covered(board: [i32; 4], monitors: &[[i32; 4]], screens: &[(u32, String, [f64; 4])]) -> Vec<u32> {
        let pixels = around(monitors.iter().map(|m| m.map(f64::from)));
        let plasmas = around(screens.iter().map(|(.., [x, y, w, h])| [*x, *y, x + w, y + h]));
        let (Some(pixels), Some(plasmas)) = (pixels, plasmas) else { return Vec::new() };
        let scale = (pixels[2] - pixels[0]) / (plasmas[2] - plasmas[0]).max(1.0);
        let within = |from: i32, to: i32, at: f64| f64::from(from) <= at && at < f64::from(to);
        screens
            .iter()
            .filter(|(.., [x, y, w, h])| within(board[0], board[2], pixels[0] + (x + w / 2.0 - plasmas[0]) * scale) && within(board[1], board[3], pixels[1] + (y + h / 2.0 - plasmas[1]) * scale))
            .map(|(screen, ..)| *screen)
            .collect()
    }

    /// Whether he is in KWin's picture beneath the desktop made clear, looked at where no window
    /// covers it. None while nothing of the desktop is to be seen (a window over every monitor,
    /// or he does not lie beneath it yet): it is looked at again later.
    fn seen(board: [i32; 4]) -> Option<bool> {
        let monitors = monitors();
        let points = open_points(&monitors, board, &windows_over());
        if points.is_empty() {
            return None;
        }
        let since = Instant::now();
        while !super::ON.load(Ordering::Acquire) {
            if since.elapsed() > LIES_BY || !CLEAR.load(Ordering::Acquire) {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        std::thread::sleep(DRAWN_BY);
        if !CLEAR.load(Ordering::Acquire) || !super::ON.load(Ordering::Acquire) {
            return None;
        }
        match crate::kde::as_shown(&crate::kde::Shot::Workspace).map(|picture| drawn(&picture, &monitors, &points)) {
            Ok(Some(true)) => tracing::info!("[DESKTOP] KWin's picture of the screen shows me beneath Plasma's desktop"),
            Ok(Some(false)) => return Some(false),
            // (Nothing to tell by, now or later: no picture is asked for again.)
            Ok(None) => tracing::info!("[DESKTOP] KWin's picture of the screen does not tell whether I am drawn beneath Plasma's desktop"),
            Err(why) => tracing::info!("[DESKTOP] No picture of the screen to see myself in ({why})"),
        }
        Some(true)
    }

    /// The rects (left, top, right, bottom) of the windows over the desktop, as KWin lists them:
    /// all but the minimized ones and those kept below (his board, his keys' layer). Empty where
    /// KWin lends no list: the whole desktop counts as open then.
    // shortcut: KWin's and XWayland's coordinates are taken as one, as in `covered_share`.
    fn windows_over() -> Vec<[i32; 4]> {
        use crate::plasma::state;
        let over = |w: &crate::plasma::Window| !w.is(state::MINIMIZED) && !w.is(state::KEEP_BELOW);
        crate::plasma::windows().iter().filter(|w| over(w)).map(|w| w.geometry).map(|[x, y, width, height]| [x, y, x + width, y + height]).collect()
    }

    /// Where KWin's picture is looked at: a grid of points over each monitor `board` covers,
    /// without those under a window (`over`).
    pub fn open_points(monitors: &[[i32; 4]], board: [i32; 4], over: &[[i32; 4]]) -> Vec<(i32, i32)> {
        /// (Points along each side of a monitor.)
        const GRID: i32 = 12;
        let within = |r: &[i32; 4], (x, y): (i32, i32)| r[0] <= x && x < r[2] && r[1] <= y && y < r[3];
        monitors
            .iter()
            .filter(|m| board[0] <= m[0] && board[1] <= m[1] && m[2] <= board[2] && m[3] <= board[3])
            .flat_map(|m| (1..GRID).flat_map(move |i| (1..GRID).map(move |j| (m[0] + (m[2] - m[0]) * i / GRID, m[1] + (m[3] - m[1]) * j / GRID))))
            .filter(|point| !over.iter().any(|window| within(window, *point)))
            .collect()
    }

    /// Whether KWin's picture of every monitor shows something at these points of the screen.
    /// Where KWin draws nothing (a clear desktop, what lies beneath it left out) its picture is
    /// clear. None where the picture does not tell (it is not one of these monitors).
    pub fn drawn(picture: &image::RgbaImage, monitors: &[[i32; 4]], points: &[(i32, i32)]) -> Option<bool> {
        let all = around(monitors.iter().map(|m| m.map(f64::from)))?;
        let scale = f64::from(picture.width()) / (all[2] - all[0]).max(1.0);
        if (f64::from(picture.height()) - (all[3] - all[1]) * scale).abs() > 2.0 {
            return None;
        }
        let at = |&(x, y): &(i32, i32)| picture.get_pixel_checked(((f64::from(x) - all[0]) * scale) as u32, ((f64::from(y) - all[1]) * scale) as u32);
        let mut pixels = points.iter().filter_map(at).peekable();
        pixels.peek()?;
        Some(pixels.all(|pixel| pixel[3] >= 128))
    }

    /// Whether KWin may show a window on a hardware plane of its own beside what it composes:
    /// what `KWIN_USE_OVERLAYS` says (a number, as KWin reads it), else KWin's own rule, Intel's
    /// drivers alone. A desktop that calls itself opaque goes on such a plane as it is, clear,
    /// and what lies beneath it is left out whatever his script says: he does not lie there.
    pub fn on_planes(told: Option<&str>, drivers: &[String]) -> bool {
        match told {
            Some(told) => told.trim().parse::<i64>().unwrap_or(0) != 0,
            None => drivers.iter().any(|d| d == "i915" || d == "xe"),
        }
    }

    /// The kernel drivers of the graphics cards a screen is plugged into ("nvidia", "amdgpu").
    fn lit_drivers() -> Vec<String> {
        let mut drivers = Vec::new();
        for entry in std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // ("card1-DP-2" is a socket of card1.)
            let Some((card, _)) = name.split_once('-') else { continue };
            if !std::fs::read_to_string(entry.path().join("status")).is_ok_and(|s| s.trim() == "connected") {
                continue;
            }
            let driver = std::fs::read_link(format!("/sys/class/drm/{card}/device/driver")).ok().and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()));
            drivers.extend(driver.filter(|d| !drivers.contains(d)));
        }
        drivers
    }

    /// His wallpaper as a Plasma package (`~/.local/share/plasma/wallpapers/org.jai.background`):
    /// a desktop window made clear, and the one setting it keeps (`Before`). Written only when it
    /// differs from what is there. (Where the package lies.)
    fn install() -> Result<std::path::PathBuf, String> {
        let home = crate::installer::data_home().ok_or("no home folder")?.join("plasma").join("wallpapers").join(PLUGIN);
        for (file, text) in PACKAGE {
            let path = home.join(file);
            if std::fs::read_to_string(&path).is_ok_and(|now| now == *text) {
                continue;
            }
            std::fs::create_dir_all(path.parent().unwrap_or(&home)).and_then(|()| std::fs::write(&path, text)).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(home)
    }

    /// The package's files. (Plasma's own format; Qt draws the desktop.)
    pub const PACKAGE: [(&str, &str); 3] = [
        (
            "metadata.json",
            r#"{
    "KPackageStructure": "Plasma/Wallpaper",
    "KPlugin": {
        "Id": "org.jai.background",
        "Name": "J.A.I.",
        "Description": "J.A.I. draws the background himself, behind the icons",
        "License": "GPL-2.0-or-later",
        "Version": "1"
    },
    "X-Plasma-API-Minimum-Version": "6.0"
}
"#,
        ),
        (
            "contents/ui/main.qml",
            r#"import QtQuick
import QtQuick.Window
import org.kde.plasma.plasmoid

// J.A.I. draws the desktop's background himself, in a window beneath this one. While he is
// there (he holds org.jai.Desktop on the session bus) the desktop is clear where its wallpaper
// would be, so he shows through behind the icons. Without him it is black, as Plasma made it:
// never a hole that nothing is drawn into.
WallpaperItem {
    id: root
    // The watcher of his name. Null where this Plasma has none for QML: clear at all times then.
    property QtObject his: null
    property bool asked: false
    readonly property bool clear: asked && (his === null || his.registered)
    Component.onCompleted: {
        try {
            his = Qt.createQmlObject('import org.kde.plasma.workspace.dbus as DBus; DBus.DBusServiceWatcher { busType: DBus.BusType.Session; watchedService: "org.jai.Desktop" }', root)
        } catch (e) {
            his = null
        }
        asked = true
    }
    Binding {
        target: root.Window.window
        property: "color"
        value: root.clear ? "transparent" : "black"
        when: root.Window.window !== null
    }
}
"#,
        ),
        (
            "contents/config/main.xml",
            r#"<?xml version="1.0" encoding="UTF-8"?>
<kcfg xmlns="http://www.kde.org/standards/kcfg/1.0"
      xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
      xsi:schemaLocation="http://www.kde.org/standards/kcfg/1.0 http://www.kde.org/standards/kcfg/1.0/kcfg.xsd">
  <kcfgfile name=""/>
  <group name="General">
    <entry name="Before" type="String">
      <label>The wallpaper the desktop had before J.A.I.'s</label>
      <default>org.kde.image</default>
    </entry>
  </group>
</kcfg>
"#,
        ),
    ];
}

/// At the end (KDE): Plasma's desktop gets Sir's wallpaper back, before the board goes.
#[cfg(not(windows))]
pub fn give_back_desktop() {
    plasma::give_back_now();
}

/// Asks the desktop to take window `hwnd` behind its icons at `rect` (on the Win32 worker: the
/// desktop is sent a message there and may take its time). The answer lands in `ASKED`.
#[cfg(windows)]
fn ask(hwnd: isize, rect: [i32; 4]) {
    use crate::win32_desktop as desk;
    crate::win32::run_detached(move || {
        desk::before_attach(hwnd);
        let result = crate::win32::attach_behind_desktop_icons(hwnd, rect);
        desk::learn_desktop();
        *lock(&ASKED) = Some(result);
        crate::gui::refresh();
    });
}

/// He starts as the desktop's background: the desktop is asked at once, before the window is
/// first shown, so the board never lies over Sir's windows on its way there. (Under KDE `tick`
/// puts the window in place once it is on the screen.)
pub fn arrive(hwnd: isize, rect: [i32; 4], ppp: f32) {
    let now = Instant::now();
    *lock(&STATE) = Some(State { standing: Standing::Arriving, since: now, asked: true, hwnd, rect, looked: now, ppp: ppp.max(0.1), events: Vec::new(), over: false, held: 0 });
    tracing::info!("[DESKTOP] He starts as the desktop's background: {}×{} at {},{}", rect[2] - rect[0], rect[3] - rect[1], rect[0], rect[1]);
    #[cfg(windows)]
    {
        *lock(&ASKED) = None;
        ask(hwnd, rect);
    }
}

/// The window is gone (the desktop took it down with it, as when Explorer starts again):
/// nothing of it stands any more.
#[cfg(windows)]
pub fn lost() {
    ON.store(false, Ordering::Release);
    HOT.store(false, Ordering::Release);
    crate::win32_desktop::mouse_hook(false);
    *lock(&STATE) = None;
    *lock(&ASKED) = None;
}

// ------------------------------------------------------------------------- the pointer ----

/// A screen point as the board's window sees it (points from its own corner).
fn local(rect: [i32; 4], ppp: f32, x: i32, y: i32) -> egui::Pos2 {
    pos2((x - rect[0]) as f32 / ppp, (y - rect[1]) as f32 / ppp)
}

/// What the mouse did, as the hook sees it (screen pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MouseKind {
    Move,
    /// 0 the left button, 1 the right, 2 the middle.
    Down(u8),
    Up(u8),
    /// Notches of the wheel (away from Sir is positive).
    Wheel(f32),
}

#[cfg(windows)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mouse {
    pub kind: MouseKind,
    pub x: i32,
    pub y: i32,
}

/// What the mouse did, from the hook's thread. True when the event is his alone (a press on
/// one of his keys, and its release): it then goes no further. Never waits for anything.
#[cfg(windows)]
pub fn on_mouse(m: Mouse) -> bool {
    // (A game in front has the hook taken off: `tick`. One beside it leaves him his keys.)
    if !ON.load(Ordering::Relaxed) {
        return false;
    }
    let over = crate::win32_desktop::desktop_at(m.x, m.y);
    let Ok(mut guard) = STATE.try_lock() else { return false };
    let Some(s) = guard.as_mut() else { return false };
    let (ours, woke) = took(s, m.kind, local(s.rect, s.ppp, m.x, m.y), over, HOT.load(Ordering::Relaxed));
    drop(guard);
    if woke {
        wake();
    }
    ours
}

/// What one event of the mouse means for the board: (it is his alone, his board is to draw).
fn took(s: &mut State, kind: MouseKind, at: egui::Pos2, over: bool, hot: bool) -> (bool, bool) {
    use egui::{Event, Modifiers, PointerButton};
    let button = |b: u8| match b {
        0 => PointerButton::Primary,
        1 => PointerButton::Secondary,
        _ => PointerButton::Middle,
    };
    match kind {
        // Over the bare desktop, or while one of his keys is held (a drag may leave it).
        MouseKind::Move if over || s.held != 0 => {
            // (Many moves between two frames are one move to the frame.)
            if matches!(s.events.last(), Some(Event::PointerMoved(_))) {
                s.events.pop();
            }
            s.events.push(Event::PointerMoved(at));
            s.over = true;
            (false, true)
        }
        MouseKind::Move if s.over => {
            s.events.push(Event::PointerGone);
            s.over = false;
            (false, true)
        }
        MouseKind::Move => (false, false),
        MouseKind::Down(b) if over && hot => {
            s.held |= 1 << b;
            s.events.push(Event::PointerMoved(at));
            s.events.push(Event::PointerButton { pos: at, button: button(b), pressed: true, modifiers: Modifiers::NONE });
            (true, true)
        }
        MouseKind::Up(b) if s.held & (1 << b) != 0 => {
            s.held &= !(1 << b);
            s.events.push(Event::PointerMoved(at));
            s.events.push(Event::PointerButton { pos: at, button: button(b), pressed: false, modifiers: Modifiers::NONE });
            (true, true)
        }
        MouseKind::Wheel(notches) if over && hot => {
            s.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, notches), modifiers: Modifiers::NONE });
            (true, true)
        }
        _ => (false, false),
    }
}

/// A scripted session's stand-in for Sir's mouse over the desktop (`JAI_DEMO=desk-click`): the
/// way the hook's events take from `took` on, without the hook and as if the bare desktop
/// were under the point. `step` 0 moves the pointer to the screen point, 1 presses the left
/// button, 2 lets it go. For a press: whether it was his (one of his keys was under it).
pub fn demo_mouse(step: u8, x: i32, y: i32) -> Option<bool> {
    let mut guard = lock(&STATE);
    let s = guard.as_mut()?;
    let kind = match step {
        0 => MouseKind::Move,
        1 => MouseKind::Down(0),
        _ => MouseKind::Up(0),
    };
    let (ours, _) = took(s, kind, local(s.rect, s.ppp, x, y), true, HOT.load(Ordering::Acquire));
    (step == 1).then_some(ours)
}

/// Asks the board for a frame, from the hook's thread (KDE: his keys' layer's), without ever
/// waiting: a thread of its own does the asking, at most every few milliseconds.
fn wake() {
    static WAKER: std::sync::OnceLock<Option<std::sync::mpsc::Sender<()>>> = std::sync::OnceLock::new();
    let waker = WAKER.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        std::thread::Builder::new()
            .name("jai-desk-wake".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    while rx.try_recv().is_ok() {}
                    crate::gui::refresh();
                    std::thread::sleep(Duration::from_millis(7));
                }
            })
            .ok()
            .map(|_| tx)
    });
    if let Some(tx) = waker {
        let _ = tx.send(());
    }
}

/// The pointer over the desktop becomes the board's own pointer input (`eframe`'s raw input
/// hook, as the window drill's clicks do).
pub fn feed(raw: &mut egui::RawInput) {
    if raw.viewport_id != egui::ViewportId::ROOT || !ON.load(Ordering::Acquire) {
        return;
    }
    if let Some(s) = lock(&STATE).as_mut() {
        raw.events.append(&mut s.events);
    }
}

/// After each frame of the board as the background: is one of his keys (anything that takes a
/// click or a drag) under the pointer? Only then is a press his and not the desktop's.
pub fn after_frame(ctx: &egui::Context) {
    if !ON.load(Ordering::Acquire) {
        return;
    }
    let (held, hovered): (bool, Vec<egui::Id>) = ctx.interaction_snapshot(|s| (s.dragged.is_some(), s.hovered.iter().copied().collect()));
    // (Behind the media alone, whole mode, his keys are not there to be pressed.)
    let shown = crate::bg_media::board_shown();
    let hot = shown && (held || hovered.into_iter().any(|id| ctx.read_response(id).is_some_and(|r| r.sense.click || r.sense.drag)));
    HOT.store(hot, Ordering::Release);
    // KDE: his keys' layer over the desktop takes the pointer where his keys are now.
    #[cfg(not(windows))]
    {
        static SHAPED: Mutex<Vec<[i32; 4]>> = Mutex::new(Vec::new());
        let keys = if shown { key_rects(ctx) } else { Vec::new() };
        let mut shaped = lock(&SHAPED);
        if *shaped != keys {
            crate::x11::shape_keys(&keys);
            *shaped = keys;
        }
    }
}

/// Where his keys are in this frame of the board (anything that takes a click or a drag), in the
/// window's pixels from its corner: left, top, width, height.
#[cfg(not(windows))]
fn key_rects(ctx: &egui::Context) -> Vec<[i32; 4]> {
    let (ppp, screen) = (ctx.pixels_per_point(), ctx.screen_rect());
    let mut keys: Vec<[i32; 4]> = ctx.viewport(|v| {
        v.this_pass.widgets.layers().flat_map(|(_, widgets)| widgets).filter(|w| w.enabled && (w.sense.click || w.sense.drag)).map(|w| w.interact_rect.intersect(screen)).filter(|r| r.is_positive()).map(|r| pixels(r, ppp)).collect()
    });
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// A rect of points as whole pixels that hold it (left, top, width, height).
#[cfg(not(windows))]
fn pixels(r: Rect, ppp: f32) -> [i32; 4] {
    let (l, t) = ((r.left() * ppp).floor() as i32, (r.top() * ppp).floor() as i32);
    let (right, bottom) = ((r.right() * ppp).ceil() as i32, (r.bottom() * ppp).ceil() as i32);
    [l, t, right - l, bottom - t]
}

// ---------------------------------------------------------------- is he seen? the orb ----

/// Looks (on the Win32 worker) how much of the background's emblem, at `emblem` on the screen
/// (left, top, right, bottom), and of its `home` screen other programs' windows cover. A few
/// times a second is plenty.
#[cfg(windows)]
pub fn look_at(emblem: [i32; 4], home: [i32; 4]) {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = lock(&LAST);
    if last.is_some_and(|at| at.elapsed() < Duration::from_millis(300)) {
        return;
    }
    *last = Some(Instant::now());
    crate::win32::run_detached(move || look(emblem, home, &crate::win32_desktop::covering()));
}

#[cfg(not(windows))]
pub fn look_at(emblem: [i32; 4], home: [i32; 4]) {
    look(emblem, home, &crate::plasma::covering());
}

/// Keeps what the `windows` lying on the `emblem` (each left, top, right, bottom) make of it:
/// hidden for the orb once one of them covers a good part, out of sight once nothing shows.
fn look(emblem: [i32; 4], home: [i32; 4], windows: &[[i32; 4]]) {
    HIDDEN.store(hidden_now(HIDDEN.load(Ordering::Acquire), most_covered(emblem, windows)), Ordering::Release);
    OUT_OF_SIGHT.store(all_covered(emblem, windows) >= OUT_OF_SIGHT_FROM, Ordering::Release);
    HOME_COVERED.store(all_covered(home, windows) >= 1.0, Ordering::Release);
}

/// Nobody looks at what lies on the emblem (the orb is switched off, or he is no background):
/// it counts as seen, not as what the last look found. (Covered at that moment, he drew two
/// frames a second from then on, whatever lay on it later.)
pub fn look_away() {
    HIDDEN.store(false, Ordering::Release);
    OUT_OF_SIGHT.store(false, Ordering::Release);
    HOME_COVERED.store(false, Ordering::Release);
}

/// The share (0 to 1) of `rect` that the one of the `windows` covering most of it covers (all
/// left, top, right, bottom).
fn most_covered(rect: [i32; 4], windows: &[[i32; 4]]) -> f32 {
    let [l, t, r, b] = rect;
    let most = windows.iter().map(|w| (r.min(w[2]) - l.max(w[0])).max(0) as i64 * (b.min(w[3]) - t.max(w[1])).max(0) as i64).max().unwrap_or(0);
    most as f32 / ((r - l).max(1) as i64 * (b - t).max(1) as i64) as f32
}

/// The share (0 to 1) of `rect` that the `windows` cover together.
fn all_covered(rect: [i32; 4], windows: &[[i32; 4]]) -> f32 {
    let [l, t, r, b] = rect;
    let on: Vec<[i32; 4]> = windows.iter().map(|w| [w[0].max(l), w[1].max(t), w[2].min(r), w[3].min(b)]).filter(|w| w[0] < w[2] && w[1] < w[3]).collect();
    // (Between two neighbouring edges of theirs a piece is covered wholly or not at all.)
    let cuts = |side: usize, from: i32, to: i32| {
        let mut at: Vec<i32> = on.iter().flat_map(|w| [w[side], w[side + 2]]).chain([from, to]).collect();
        at.sort_unstable();
        at.dedup();
        at
    };
    let (xs, ys) = (cuts(0, l, r), cuts(1, t, b));
    let mut covered = 0i64;
    for x in xs.windows(2) {
        for y in ys.windows(2) {
            if on.iter().any(|w| w[0] <= x[0] && x[1] <= w[2] && w[1] <= y[0] && y[1] <= w[3]) {
                covered += (x[1] - x[0]) as i64 * (y[1] - y[0]) as i64;
            }
        }
    }
    covered as f32 / ((r - l).max(1) as i64 * (b - t).max(1) as i64) as f32
}

/// The share (0 to 1) of the screen rect (left, top, right, bottom) that the one window covering
/// most of it covers: another program's, or one of his own that carries a name, never the orb.
#[cfg(windows)]
pub fn covered_share(rect: [i32; 4]) -> f32 {
    crate::win32_desktop::covered_share(rect)
}

// shortcut: KWin's and XWayland's coordinates are taken as one (true without display scaling)
// and windows on other virtual desktops count too; upgrade with the outputs' scale and Plasma's
// virtual-desktop list.
#[cfg(not(windows))]
pub fn covered_share(rect: [i32; 4]) -> f32 {
    most_covered(rect, &crate::plasma::covering())
}

/// The corner orb's window, by its title.
pub const ORB_TITLE: &str = "J.A.I. // orb";

/// Whether J.A.I.OS's shell draws the desktop, with his core on it: his own board then stands
/// behind it, unseen.
pub fn behind_shell() -> bool {
    #[cfg(target_os = "linux")]
    return crate::os_link::shell_has_desktop();
    #[cfg(not(target_os = "linux"))]
    false
}

/// Whether the background's emblem is hidden: behind a window, or behind J.A.I.OS's shell.
pub fn hidden() -> bool {
    behind_shell() || HIDDEN.load(Ordering::Acquire)
}

/// Whether nobody sees the background's emblem: windows cover all of it, or J.A.I.OS's shell
/// does. (Not `hidden`: half covered it is hidden for the orb, and still turns in plain sight.)
pub fn out_of_sight() -> bool {
    behind_shell() || OUT_OF_SIGHT.load(Ordering::Acquire)
}

/// The desktop can stay visible on another monitor while a game has the focus.
/// Use the last frame's observation here, also from the audio and event threads.
pub(crate) fn game_covers_emblem() -> bool {
    GAME.load(Ordering::Acquire) && OUT_OF_SIGHT.load(Ordering::Acquire)
}

/// A game's window covers the emblem and all of the home screen: nothing drawn there is seen.
pub(crate) fn game_covers_home() -> bool {
    game_covers_emblem() && HOME_COVERED.load(Ordering::Acquire)
}

/// Whether the orb is called out of the background: its emblem is `covered` and he listens.
/// Not listening he does not show himself either (Sir, 2026-11-16): every noise is still
/// transcribed then, and that read as him thinking.
pub fn orb_called(covered: bool) -> bool {
    covered && !crate::listening_lock::is_locked()
}

/// Whether the orb is out of the background right now (in its corner, or on its way): then
/// "make the orb smaller" means that one.
static ORB_OUT: AtomicBool = AtomicBool::new(false);

pub fn orb_out() -> bool {
    ORB_OUT.load(Ordering::Acquire)
}

pub fn set_orb_out(out: bool) {
    ORB_OUT.store(out, Ordering::Release);
}

/// The monitor Sir is using: the one the window in front is on (another program's), else the
/// one under the pointer, else his first.
pub fn monitor_in_use(monitors: &[crate::monitors::Monitor]) -> Option<crate::monitors::Monitor> {
    // (A scripted session knows one monitor only, its own: nothing of it ever goes where Sir
    // works. Without one of its own it has none.)
    if let Some(own) = crate::gui::test_session_monitor() {
        return monitors.iter().find(|m| m.index == own).cloned();
    }
    let in_use = in_front(monitors).or_else(|| crate::monitors::primary(monitors));
    // A game fills that monitor: his orb waits on another one until it closes.
    let other = in_use.filter(|_| crate::hud_feel::game_in_front()).and_then(|game| monitors.iter().find(|m| m.index != game.index));
    other.or(in_use).cloned()
}

/// The monitor the window in front is on (another program's), else the one under the pointer.
pub(crate) fn in_front(monitors: &[crate::monitors::Monitor]) -> Option<&crate::monitors::Monitor> {
    #[cfg(windows)]
    let at = crate::win32_desktop::foreground_rect().map(|[l, t, r, b]| ((l + r) / 2, (t + b) / 2)).or_else(crate::win32_desktop::cursor);
    // (KDE: Wayland tells no program where the pointer is.)
    #[cfg(not(windows))]
    let at = crate::plasma::active().filter(|w| w.pid != std::process::id()).map(|w| (w.geometry[0] + w.geometry[2] / 2, w.geometry[1] + w.geometry[3] / 2));
    at.and_then(|(x, y)| monitors.iter().find(|m| m.contains(x, y)))
}

/// Where (the screen's pixels) and when Sir last pressed a mouse button in a window of J.A.I.'s.
static CLICKED: Mutex<Option<(Instant, (i32, i32))>> = Mutex::new(None);
/// How long after such a press a window that opens counts as opened by it.
const CLICK_COUNTS: Duration = Duration::from_secs(3);

/// The monitor Sir named in the order going on ("show the news on my second monitor"), and since when.
static NAMED: Mutex<Option<(Instant, serde_json::Value)>> = Mutex::new(None);
/// How long after such an order (a search, pictures to be fetched) a window that opens counts as opened by it.
const ORDER_COUNTS: Duration = Duration::from_secs(30);

/// What opens from now on stands on this monitor (None: where it always does).
pub fn open_on(monitor: Option<serde_json::Value>) {
    *lock(&NAMED) = monitor.map(|monitor| (Instant::now(), monitor));
}

/// Notes a press in a window of his (every window's first pass looks: `gui::pace_by_the_screen`).
pub fn note_click() {
    #[cfg(windows)]
    let at = crate::win32_desktop::cursor();
    #[cfg(not(windows))]
    let at = crate::x11::pointer().map(|(x, y, _)| (x, y));
    // (What he clicks open is no part of the order before it.)
    open_on(None);
    if let Some(at) = at {
        *lock(&CLICKED) = Some((Instant::now(), at));
    }
}

/// The monitor a window of his opens on (Sir, 2026-12-03: "always on my main monitor or the
/// monitor where the menu item like 'console' is clicked"): where he pressed in a window of
/// J.A.I.'s a moment ago, else his main monitor; while a game is in front, never the game's.
/// (Not the window in front: his browser on the second monitor drew the console there.)
pub fn monitor_for_windows(monitors: &[crate::monitors::Monitor]) -> Option<crate::monitors::Monitor> {
    if let Some(own) = crate::gui::test_session_monitor() {
        return monitors.iter().find(|m| m.index == own).cloned();
    }
    let named = lock(&NAMED).as_ref().filter(|(when, _)| when.elapsed() < ORDER_COUNTS).map(|(_, monitor)| monitor.clone());
    if let Some(on) = named.and_then(|named| crate::monitors::resolve(&named, crate::monitors::primary(monitors).map(|m| m.index), monitors)) {
        return monitors.iter().find(|m| m.index == on).cloned();
    }
    let clicked = (*lock(&CLICKED)).filter(|(when, _)| when.elapsed() < CLICK_COUNTS).map(|(_, at)| at);
    let game = crate::hud_feel::game_in_front().then(|| in_front(monitors)).flatten();
    window_monitor(monitors, clicked, game).cloned()
}

fn window_monitor<'a>(monitors: &'a [crate::monitors::Monitor], clicked: Option<(i32, i32)>, game: Option<&crate::monitors::Monitor>) -> Option<&'a crate::monitors::Monitor> {
    let on = clicked.and_then(|(x, y)| monitors.iter().find(|m| m.contains(x, y))).or_else(|| crate::monitors::primary(monitors))?;
    match game {
        Some(game) if game.index == on.index => monitors.iter().find(|m| m.index != game.index).or(Some(on)),
        _ => Some(on),
    }
}

/// Whether Sir holds the left mouse button down right now.
pub fn button_down() -> bool {
    #[cfg(windows)]
    return crate::win32_desktop::left_button_down();
    #[cfg(not(windows))]
    crate::x11::pointer().is_some_and(|(_, _, held)| held)
}

/// How long the orb takes from the background to its corner (and back).
pub const FLIGHT: Duration = Duration::from_millis(520);
/// How long it stays in the corner once nothing is going on. (Sir: "after 5 seconds".)
pub const LINGER: Duration = Duration::from_secs(5);
/// How far it keeps from the edges of the screen.
const CORNER_MARGIN: i32 = 26;

/// Where the orb rests on a monitor (its work area `work`: left, top, right, bottom): the spot
/// Sir dragged it to there (`spot`: its corner as a share of the work area), else the lower
/// right corner. Always wholly on that monitor.
pub fn corner(work: [i32; 4], size: i32, spot: Option<[f32; 2]>) -> Rect {
    let (w, h) = ((work[2] - work[0]).max(size), (work[3] - work[1]).max(size));
    let (x, y) = match spot {
        Some([fx, fy]) => (work[0] + (fx.clamp(0.0, 1.0) * (w - size) as f32).round() as i32, work[1] + (fy.clamp(0.0, 1.0) * (h - size) as f32).round() as i32),
        None => (work[2] - CORNER_MARGIN - size, work[3] - CORNER_MARGIN - size),
    };
    let (x, y) = (x.clamp(work[0], work[0] + w - size), y.clamp(work[1], work[1] + h - size));
    Rect::from_min_size(pos2(x as f32, y as f32), vec2(size as f32, size as f32))
}

/// The share of a monitor's work area at which an orb at `at` (its corner, screen pixels)
/// stands: what `corner` takes as `spot`.
pub fn spot_of(work: [i32; 4], size: i32, at: egui::Pos2) -> [f32; 2] {
    let (w, h) = ((work[2] - work[0] - size).max(1) as f32, (work[3] - work[1] - size).max(1) as f32);
    [((at.x - work[0] as f32) / w).clamp(0.0, 1.0), ((at.y - work[1] as f32) / h).clamp(0.0, 1.0)]
}

/// Slow, fast, slow.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

fn between(a: Rect, b: Rect, t: f32) -> Rect {
    Rect::from_min_max(a.min + (b.min - a.min) * t, a.max + (b.max - a.max) * t)
}

/// Where the orb is in its life.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OrbPhase {
    /// In the background (no window of its own).
    Home,
    /// On its way to the corner.
    Leaving,
    /// In the corner, in front of everything.
    Out,
    /// On its way back into the background.
    Returning,
}

/// The orb that leaves the background for a corner of the monitor Sir is using, and goes back.
#[derive(Debug, Clone)]
pub struct Orb {
    phase: OrbPhase,
    since: Instant,
    from: Rect,
    /// How far out of the background it was as this flight began.
    from_out: f32,
    to: Rect,
    /// Since when nothing is going on (while it is out).
    quiet: Option<Instant>,
    /// Sir has hold of it, or has just let go (`grabbed`, `let_go`).
    in_hand: bool,
    /// Where Windows last said its window stands, while it is in his hand.
    seen_at: Option<egui::Pos2>,
}

/// One frame of the orb: where its window stands on the screen (pixels), and how far out of
/// the background it is (0 at home, 1 in the corner).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbFrame {
    pub rect: Rect,
    pub out: f32,
    pub phase: OrbPhase,
}

impl Default for Orb {
    fn default() -> Self {
        Self { phase: OrbPhase::Home, since: Instant::now(), from: Rect::NOTHING, from_out: 0.0, to: Rect::NOTHING, quiet: None, in_hand: false, seen_at: None }
    }
}

impl Orb {
    pub fn is_home(&self) -> bool {
        self.phase == OrbPhase::Home
    }

    /// The corner it goes to, rests in or comes back from.
    pub fn spot(&self) -> Rect {
        self.to
    }

    /// Where it has got to, and how far out of the background it is there.
    fn at(&self, now: Instant, home: Rect) -> (Rect, f32) {
        let t = ease(now.saturating_duration_since(self.since).as_secs_f32() / FLIGHT.as_secs_f32());
        match self.phase {
            OrbPhase::Leaving => (between(self.from, self.to, t), self.from_out + (1.0 - self.from_out) * t),
            OrbPhase::Returning => (between(self.from, home, t), self.from_out * (1.0 - t)),
            OrbPhase::Home | OrbPhase::Out => (self.to, 1.0),
        }
    }

    /// One step at `now`. `busy`: he listens, thinks, speaks or works; `hidden`: the emblem on
    /// the background cannot be seen; `home`: where it leaves that emblem and goes back into it
    /// (pixels); `corner`: where the orb rests on the monitor Sir is using (asked only when it
    /// sets out). None: it is at home, part of the background.
    pub fn step(&mut self, now: Instant, busy: bool, hidden: bool, home: Rect, corner: impl FnOnce() -> Rect) -> Option<OrbFrame> {
        let landed = now.saturating_duration_since(self.since) >= FLIGHT;
        let (here, out) = self.at(now, home);
        match self.phase {
            OrbPhase::Home => {
                if !(busy && hidden) {
                    return None;
                }
                (self.phase, self.since, self.from, self.from_out, self.to, self.quiet) = (OrbPhase::Leaving, now, home, 0.0, corner(), None);
            }
            // (The emblem is seen again: back to it at once, from where it is, busy or not. Sir,
            // 2026-11-14: "the orb should only move to the corner when the big orb is blocked by
            // something. If not then it should show the original big orb." Not out of his hand.)
            OrbPhase::Leaving | OrbPhase::Out if !hidden && !self.in_hand => {
                (self.phase, self.since, self.from, self.from_out) = (OrbPhase::Returning, now, here, out);
            }
            OrbPhase::Leaving if landed => (self.phase, self.since, self.quiet) = (OrbPhase::Out, now, None),
            OrbPhase::Out if busy => self.quiet = None,
            OrbPhase::Out => {
                if now.saturating_duration_since(*self.quiet.get_or_insert(now)) >= LINGER {
                    (self.phase, self.since, self.from, self.from_out) = (OrbPhase::Returning, now, here, out);
                }
            }
            // Called again on the way back: it turns round where it is.
            OrbPhase::Returning if busy && hidden => {
                (self.phase, self.since, self.from, self.from_out, self.quiet) = (OrbPhase::Leaving, now, here, out, None);
            }
            OrbPhase::Returning if landed => {
                self.phase = OrbPhase::Home;
                return None;
            }
            OrbPhase::Leaving | OrbPhase::Returning => {}
        }
        let (rect, out) = self.at(now, home);
        Some(OrbFrame { rect, out, phase: self.phase })
    }

    /// Its window is not on show yet: the flight out of the background waits for it, so it
    /// leaves from the emblem and does not appear half-way to its corner.
    pub fn wait(&mut self, now: Instant) {
        if self.phase == OrbPhase::Leaving {
            self.since = now;
        }
    }

    /// Sir went to another monitor while it is out: it glides to its place there (`to`), from
    /// where it rests. Not out of his hand. (His choice of 2026-11-14: "Orb follows you".)
    pub fn follow(&mut self, now: Instant, to: Rect) {
        // (A pixel of rounding is no other place.)
        let elsewhere = (to.min - self.to.min).length() > 2.0 || (to.width() - self.to.width()).abs() > 0.5;
        if self.phase == OrbPhase::Out && !self.in_hand && elsewhere {
            (self.phase, self.since, self.from, self.from_out, self.to) = (OrbPhase::Leaving, now, self.to, 1.0, to);
        }
    }

    /// Sir takes hold of the orb: where he lets go of it counts. False while it flies (then
    /// it is not his to drag).
    pub fn grabbed(&mut self) -> bool {
        if self.phase == OrbPhase::Out {
            (self.in_hand, self.seen_at, self.quiet) = (true, None, None);
        }
        self.phase == OrbPhase::Out
    }

    /// Once a frame while it is out: `reported` is where Windows says its window stands
    /// (pixels), `button_down` whether Sir holds the mouse button. Some: he moved it by hand
    /// and let go there, where it rests from now on. Only after he took hold of it, and only
    /// a place the window has come to rest at: Windows tells of a move a frame or two late,
    /// and what it tells of the orb's own flight is not Sir's hand.
    pub fn let_go(&mut self, reported: egui::Pos2, button_down: bool) -> Option<Rect> {
        if self.phase != OrbPhase::Out || !self.in_hand {
            return None;
        }
        // (In his hand it does not go back into the background.)
        self.quiet = None;
        if button_down || self.seen_at.replace(reported) != Some(reported) {
            return None;
        }
        (self.in_hand, self.seen_at) = (false, None);
        if (reported - self.to.min).length() <= 3.0 {
            return None;
        }
        self.to = Rect::from_min_size(reported, self.to.size());
        Some(self.to)
    }

    /// Where it rests while it is out.
    pub fn resting(&self) -> Option<Rect> {
        (self.phase == OrbPhase::Out).then_some(self.to)
    }

    /// It takes a new size where it rests (Sir's wheel on it: `follow`, from rest, to a place
    /// over the old one): no flight across his windows, so it stays his to press and to turn
    /// the wheel on.
    pub fn in_place(&self) -> bool {
        self.phase == OrbPhase::Leaving && self.from_out >= 1.0 && self.from.intersects(self.to)
    }
}

/// The spots Sir dragged the orb to, by monitor (its rect as a key), kept in the kit's store.
pub fn spot_on(monitor: [i32; 4]) -> Option<[f32; 2]> {
    let spots = crate::kit::get("orb", "spots")?;
    let at = spots.get(key(monitor))?;
    Some([at.get(0)?.as_f64()? as f32, at.get(1)?.as_f64()? as f32])
}

pub fn remember_spot(monitor: [i32; 4], spot: [f32; 2]) {
    let mut spots = crate::kit::get("orb", "spots").filter(|v| v.is_object()).unwrap_or_else(|| serde_json::json!({}));
    spots[key(monitor)] = serde_json::json!([spot[0], spot[1]]);
    let _ = crate::kit::put("orb", "spots", &spots);
}

fn key([l, t, r, b]: [i32; 4]) -> String {
    format!("{l},{t},{r},{b}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(index: usize, rect: [i32; 4], primary: bool) -> crate::monitors::Monitor {
        crate::monitors::Monitor { index, name: format!("DISPLAY{index}"), rect, work: [rect[0], rect[1], rect[2], rect[3] - 48], primary }
    }

    #[test]
    fn the_background_covers_every_monitor_or_the_first() {
        let three = [monitor(1, [0, 0, 2560, 1440], true), monitor(2, [2560, 0, 5120, 1440], false), monitor(3, [-1080, -290, 0, 1630], false)];
        assert_eq!(rect_for(true, &three), Some([-1080, -290, 5120, 1630]), "the box around all of them");
        assert_eq!(rect_for(false, &three), Some([0, 0, 2560, 1440]), "his first one");
        assert_eq!(rect_for(true, &[]), None);
    }

    /// A window opens on his main monitor, or where he clicked in J.A.I. a moment ago; never on
    /// the one a game fills. (Sir's log, 2026-12-03: the console opened on the main monitor, then
    /// six seconds later on the right one, wherever the window in front stood.)
    #[test]
    fn windows_open_on_the_main_monitor_or_where_he_clicked() {
        let three = [monitor(2, [2560, 0, 5120, 1440], false), monitor(1, [0, 0, 2560, 1440], true), monitor(3, [-1080, -290, 0, 1630], false)];
        let index = |m: Option<&crate::monitors::Monitor>| m.map(|m| m.index);
        assert_eq!(index(window_monitor(&three, None, None)), Some(1), "said aloud: the main monitor");
        assert_eq!(index(window_monitor(&three, Some((3620, 376)), None)), Some(2), "clicked on the right one: there");
        assert_eq!(index(window_monitor(&three, Some((-500, 900)), None)), Some(3));
        assert_eq!(index(window_monitor(&three, Some((99_999, 0)), None)), Some(1), "a press off every monitor: the main one");
        assert_eq!(index(window_monitor(&three, None, Some(&three[1]))), Some(2), "a game on the main one: another");
        assert_eq!(index(window_monitor(&three, None, Some(&three[0]))), Some(1), "a game elsewhere changes nothing");
    }

    fn state() -> State {
        State { standing: Standing::On, since: Instant::now(), asked: true, hwnd: 1, rect: [-1080, -290, 5120, 1630], looked: Instant::now(), ppp: 1.0, events: Vec::new(), over: false, held: 0 }
    }

    /// A press is his only on one of his keys; every other click is the desktop's, and the
    /// pointer is passed on wherever the bare desktop shows.
    #[test]
    fn a_press_is_his_only_on_one_of_his_keys() {
        let mut s = state();
        let at = local(s.rect, s.ppp, 100, 50);
        assert_eq!(at, pos2(1180.0, 340.0), "from the corner of his window, which begins on the left monitor");
        // Moving over the desktop: he sees the pointer, the event goes on.
        assert_eq!(took(&mut s, MouseKind::Move, at, true, false), (false, true));
        assert!(matches!(s.events.as_slice(), [egui::Event::PointerMoved(p)] if *p == at));
        // Two moves before his next frame are one.
        took(&mut s, MouseKind::Move, at + vec2(4.0, 0.0), true, false);
        assert_eq!(s.events.len(), 1);
        // A click on the bare desktop, nothing of his under it: the desktop's.
        assert_eq!(took(&mut s, MouseKind::Down(0), at, true, false), (false, false));
        assert_eq!(took(&mut s, MouseKind::Up(0), at, true, false), (false, false));
        // On one of his keys: his alone, press and release.
        assert_eq!(took(&mut s, MouseKind::Down(0), at, true, true), (true, true));
        assert_eq!(s.held, 1);
        // (Held, the pointer may leave the desktop: he still follows it.)
        assert_eq!(took(&mut s, MouseKind::Move, at, false, false), (false, true));
        assert_eq!(took(&mut s, MouseKind::Up(0), at, false, false), (true, true));
        assert_eq!(s.held, 0);
        assert!(s.events.iter().filter(|e| matches!(e, egui::Event::PointerButton { .. })).count() == 2);
        // Off the desktop (over a window): the pointer is gone for him, once.
        s.events.clear();
        assert_eq!(took(&mut s, MouseKind::Move, at, false, false), (false, true));
        assert!(matches!(s.events.as_slice(), [egui::Event::PointerGone]));
        assert_eq!(took(&mut s, MouseKind::Move, at, false, false), (false, false));
        // A press over another program's window is never his, whatever lies under it.
        assert_eq!(took(&mut s, MouseKind::Down(0), at, false, true), (false, false));
        // The wheel over one of his lists.
        assert_eq!(took(&mut s, MouseKind::Wheel(-1.0), at, true, true), (true, true));
        assert_eq!(took(&mut s, MouseKind::Wheel(-1.0), at, true, false), (false, false));
    }

    /// KDE: beneath Plasma's desktop he hears the pointer only through his keys' layer, which is
    /// there only over his keys. What it hears is the board's pointer, at the board's own points.
    #[cfg(not(windows))]
    #[test]
    fn the_pointer_over_his_keys_layer_is_the_boards_pointer() {
        use crate::x11::KeyPointer;
        let mut s = State { ppp: 1.25, ..state() };
        let at = local(s.rect, s.ppp, 100, 50);
        assert_eq!(at, pos2(944.0, 272.0), "screen pixels to the board's points, from his window's corner");
        assert!(on_keys(&mut s, KeyPointer::Move, 100, 50));
        assert!(matches!(s.events.as_slice(), [egui::Event::PointerMoved(p)] if *p == at));
        // A click on one of his keys: pressed and let go, for him alone.
        assert!(on_keys(&mut s, KeyPointer::Button(0, true), 100, 50));
        assert_eq!(s.held, 1);
        // (Held, the pointer leaves the key and the layer: he still follows it, and the release.)
        assert!(on_keys(&mut s, KeyPointer::Gone, 400, 300));
        assert!(matches!(s.events.last(), Some(egui::Event::PointerMoved(p)) if *p == local(s.rect, s.ppp, 400, 300)));
        assert!(on_keys(&mut s, KeyPointer::Button(0, false), 400, 300));
        assert_eq!(s.held, 0);
        let buttons: Vec<bool> = s.events.iter().filter_map(|e| if let egui::Event::PointerButton { pressed, button: egui::PointerButton::Primary, .. } = e { Some(*pressed) } else { None }).collect();
        assert_eq!(buttons, [true, false]);
        // Off his keys, nothing held: the pointer is gone for him, once.
        s.events.clear();
        assert!(on_keys(&mut s, KeyPointer::Move, 100, 50));
        assert!(on_keys(&mut s, KeyPointer::Gone, 90, 50));
        assert!(matches!(s.events.last(), Some(egui::Event::PointerGone)));
        assert!(!on_keys(&mut s, KeyPointer::Gone, 90, 50), "gone is gone once");
        // The right button and the wheel over a key.
        s.events.clear();
        assert!(on_keys(&mut s, KeyPointer::Button(1, true), 100, 50));
        assert!(matches!(s.events.last(), Some(egui::Event::PointerButton { button: egui::PointerButton::Secondary, pressed: true, .. })));
        assert!(on_keys(&mut s, KeyPointer::Button(1, false), 100, 50));
        assert!(on_keys(&mut s, KeyPointer::Wheel(1.0), 100, 50));
        assert!(matches!(s.events.last(), Some(egui::Event::MouseWheel { delta, .. }) if delta.y == 1.0));
    }

    /// KDE: his keys' layer takes the pointer where the board has something to click or drag,
    /// in whole pixels round it, and nowhere else (a label, a picture, the bare canvas).
    #[cfg(not(windows))]
    #[test]
    fn his_keys_are_where_the_board_takes_a_click_or_a_drag() {
        let ctx = egui::Context::default();
        let raw = || {
            let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))), ..Default::default() };
            raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.5);
            raw
        };
        let mut keys = Vec::new();
        for _ in 0..2 {
            let _ = ctx.run(raw(), |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                    ui.interact(Rect::from_min_size(pos2(10.0, 20.0), vec2(30.0, 10.5)), egui::Id::new("key"), egui::Sense::click());
                    ui.interact(Rect::from_min_size(pos2(100.0, 100.0), vec2(50.0, 50.0)), egui::Id::new("handle"), egui::Sense::drag());
                    ui.interact(Rect::from_min_size(pos2(200.0, 200.0), vec2(80.0, 80.0)), egui::Id::new("picture"), egui::Sense::hover());
                    ui.add_enabled_ui(false, |ui| ui.interact(Rect::from_min_size(pos2(300.0, 300.0), vec2(20.0, 20.0)), egui::Id::new("off"), egui::Sense::click()));
                    ui.interact(Rect::from_min_size(pos2(790.0, 590.0), vec2(40.0, 40.0)), egui::Id::new("edge"), egui::Sense::click());
                });
                keys = key_rects(ctx);
            });
        }
        assert_eq!(keys, vec![[15, 30, 45, 16], [150, 150, 75, 75], [1185, 885, 15, 15]], "the key, the handle, and the edge's part on the screen");
        assert_eq!(pixels(Rect::from_min_max(pos2(0.4, 0.4), pos2(1.2, 1.2)), 1.0), [0, 0, 2, 2], "every pixel it touches");
    }

    /// KDE: his wallpaper's package names itself as Plasma finds it and keeps the wallpaper the
    /// desktop had. It leaves the desktop clear only while his name is held on the session bus:
    /// left alone it is black, not a hole KWin draws nothing into (Sir, 2026-12-05). Where a
    /// Plasma has no watcher for QML it still loads, clear at all times.
    #[cfg(not(windows))]
    #[test]
    fn his_plasma_wallpaper_is_clear_while_he_is_there_and_keeps_the_one_before() {
        let file = |name: &str| plasma::PACKAGE.iter().find(|(f, _)| *f == name).map(|(_, text)| *text).unwrap_or_default();
        let meta: serde_json::Value = serde_json::from_str(file("metadata.json")).expect("metadata.json is JSON");
        assert_eq!(meta["KPlugin"]["Id"], plasma::PLUGIN);
        assert_eq!(meta["KPackageStructure"], "Plasma/Wallpaper");
        let qml = file("contents/ui/main.qml");
        assert!(qml.contains(&format!("DBus.DBusServiceWatcher {{ busType: DBus.BusType.Session; watchedService: \"{}\" }}", plasma::HELD)), "it watches the name he holds");
        assert!(qml.contains("readonly property bool clear: asked && (his === null || his.registered)"), "clear while the name is held, or where there is no watcher");
        assert!(qml.contains("value: root.clear ? \"transparent\" : \"black\""));
        assert!(qml.contains("} catch (e) {\n            his = null"), "a Plasma without the watcher still loads it");
        assert!(file("contents/config/main.xml").contains("<entry name=\"Before\" type=\"String\">"));
    }

    /// Sir's three monitors as the screen has them, and as Plasma numbers and places them (the
    /// first in the middle, one to its right, one upright on the left).
    #[cfg(not(windows))]
    fn sirs_screens() -> (Vec<[i32; 4]>, Vec<(u32, String, [f64; 4])>) {
        let image = || "org.kde.image".to_string();
        (
            vec![[1080, 187, 3640, 1627], [0, 0, 1080, 1920], [3640, 187, 6200, 1627]],
            vec![(0, image(), [1080.0, 187.0, 2560.0, 1440.0]), (1, image(), [3640.0, 187.0, 2560.0, 1440.0]), (2, image(), [0.0, 0.0, 1080.0, 1920.0])],
        )
    }

    /// KDE: only the desktops of the screens his board covers become his (Sir, 2026-12-05: a
    /// board on one monitor left the two others without their wallpaper).
    #[cfg(not(windows))]
    #[test]
    fn only_the_screens_under_his_board_are_his() {
        let (monitors, screens) = sirs_screens();
        assert_eq!(plasma::covered([0, 0, 6200, 1920], &monitors, &screens), vec![0, 1, 2], "across every monitor");
        assert_eq!(plasma::covered([0, 0, 1080, 1920], &monitors, &screens), vec![2], "on the upright one alone");
        assert_eq!(plasma::covered([1080, 187, 3640, 1627], &monitors, &screens), vec![0], "on the first alone");
        assert_eq!(plasma::covered([1080, 187, 6200, 1627], &monitors, &screens), vec![0, 1]);
        // Scaled screens (150 %): Plasma counts in its own units, the screen in pixels.
        let scaled = [(0, String::new(), [0.0, 0.0, 2560.0, 1440.0]), (1, String::new(), [2560.0, 0.0, 2560.0, 1440.0])];
        let pixels = [[0, 0, 3840, 2160], [3840, 0, 7680, 2160]];
        assert_eq!(plasma::covered([3840, 0, 7680, 2160], &pixels, &scaled), vec![1]);
        assert_eq!(plasma::covered([0, 0, 7680, 2160], &pixels, &scaled), vec![0, 1]);
        // Nothing known of the monitors, or of Plasma's screens: none is taken.
        assert_eq!(plasma::covered([0, 0, 6200, 1920], &[], &screens), Vec::<u32>::new());
        assert_eq!(plasma::covered([0, 0, 6200, 1920], &monitors, &[]), Vec::<u32>::new());
    }

    /// KDE: KWin's script makes every one of Plasma's desktops a breath less than opaque (a
    /// whole per cent: older KWins round it on a change of focus) while he lies beneath one,
    /// wherever it stands: one Plasma makes anew as a monitor comes back is seen through too.
    /// Told that none is his, it makes every one opaque again.
    #[cfg(not(windows))]
    #[test]
    fn kwins_script_sees_through_the_desktops_he_lies_beneath() {
        let text = plasma::script(true);
        assert!(text.contains("const his = true;") && text.contains("w.opacity = his ? 0.99 : 1;"), "{text}");
        assert!(!text.contains("frameGeometry") && !text.contains("places"), "no desktop is known by its place: {text}");
        assert!(text.contains("w.desktopWindow") && text.contains("indexOf(\"plasmashell\")"), "Plasma's desktop windows alone, never his own board");
        assert!(text.contains("workspace.windowList().forEach(through);") && text.contains("workspace.windowAdded.connect(through);"), "those there, and those to come");
        let undo = plasma::script(false);
        assert!(undo.contains("const his = false;") && undo.contains("\"unloadScript\", \"jai-desktop\""), "with none of his KWin lets go of the script once it has run it");
        assert_eq!(text.matches('{').count(), text.matches('}').count());
    }

    /// KDE: KWin's picture tells whether he is drawn beneath a clear desktop. Where KWin left
    /// him out the picture is clear there, and he must not stay beneath it (Sir, 2026-12-05:
    /// "really really bad graphic bugs": the screen kept old pictures where KWin drew nothing).
    #[cfg(not(windows))]
    #[test]
    fn kwins_picture_tells_whether_he_is_drawn_beneath_the_desktop() {
        let (monitors, _) = sirs_screens();
        // The picture at a tenth: opaque on the monitors, clear in the corners no monitor has.
        let picture = |hole: Option<[i32; 4]>| {
            image::RgbaImage::from_fn(620, 192, |x, y| {
                let (x, y) = (x as i32 * 10 + 5, y as i32 * 10 + 5);
                let inside = |r: &[i32; 4]| r[0] <= x && x < r[2] && r[1] <= y && y < r[3];
                image::Rgba([0, 0, 0, if monitors.iter().any(inside) && !hole.as_ref().is_some_and(inside) { 255 } else { 0 }])
            })
        };
        let all = [0, 0, 6200, 1920];
        let open = |over: &[[i32; 4]]| plasma::open_points(&monitors, all, over);
        assert_eq!(open(&[]).len(), 3 * 121, "a grid over each of his monitors");
        assert_eq!(plasma::drawn(&picture(None), &monitors, &open(&[])), Some(true), "the corners no monitor has are not looked at");
        assert_eq!(plasma::drawn(&picture(Some(monitors[1])), &monitors, &open(&[])), Some(false), "nothing drawn on the upright monitor");
        assert_eq!(plasma::drawn(&picture(Some([1500, 600, 2100, 900])), &monitors, &open(&[])), Some(false), "a part of the desktop between two windows");
        assert_eq!(plasma::drawn(&picture(Some(monitors[1])), &monitors, &plasma::open_points(&monitors, monitors[0], &[])), Some(true), "a monitor his board does not cover is not his to judge");
        // Under a window nothing of the desktop is to be seen: only what is open is looked at
        // (Sir's afternoon: a window over each monitor, whole).
        assert!(open(&monitors).is_empty(), "nothing to look at yet");
        let right = open(&monitors[..2]);
        assert_eq!(right.len(), 121, "the right monitor alone is open");
        assert_eq!(plasma::drawn(&picture(Some(monitors[2])), &monitors, &right), Some(false));
        assert_eq!(plasma::drawn(&picture(Some(monitors[1])), &monitors, &right), Some(true), "(under a window the picture shows that window)");
        assert_eq!(open(&[[1080, 187, 2360, 1627]]).len(), 2 * 121 + 6 * 11, "half a monitor under a window: its other half is looked at");
        // A picture of other monitors, or no point to look at: it does not tell.
        assert_eq!(plasma::drawn(&image::RgbaImage::new(620, 300), &monitors, &open(&[])), None);
        assert_eq!(plasma::drawn(&picture(None), &monitors, &[]), None);
        assert_eq!(plasma::drawn(&picture(None), &[], &open(&[])), None);
        assert!(plasma::open_points(&monitors, [5000, 5000, 6000, 6000], &[]).is_empty(), "no monitor under such a board");
    }

    /// KDE: where KWin may put a desktop on a hardware plane of its own he does not lie beneath
    /// it: on Intel's drivers (KWin's own rule), or where `KWIN_USE_OVERLAYS` says so.
    #[cfg(not(windows))]
    #[test]
    fn he_does_not_lie_beneath_a_desktop_kwin_shows_on_a_plane_of_its_own() {
        let drivers = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert!(!plasma::on_planes(None, &drivers(&["nvidia"])));
        assert!(!plasma::on_planes(None, &drivers(&["amdgpu"])));
        assert!(!plasma::on_planes(None, &[]));
        assert!(plasma::on_planes(None, &drivers(&["i915"])));
        assert!(plasma::on_planes(None, &drivers(&["nvidia", "xe"])), "a laptop whose screen hangs on Intel's card");
        assert!(plasma::on_planes(Some("1"), &drivers(&["nvidia"])));
        assert!(!plasma::on_planes(Some("0"), &drivers(&["i915"])));
        assert!(!plasma::on_planes(Some("yes"), &drivers(&["i915"])), "KWin reads a number: anything else is 0");
    }

    #[test]
    fn the_orb_rests_in_the_lower_right_corner_or_where_sir_put_it() {
        // (Sir, 2026-11-14: "in the right down corner … on standard". Until then: the left.)
        let work = [0, 0, 2560, 1392];
        let at = corner(work, 132, None);
        assert_eq!((at.right(), at.bottom()), (2560.0 - 26.0, 1392.0 - 26.0), "the lower right corner, off the taskbar");
        assert_eq!(at.size(), vec2(132.0, 132.0));
        // The upright monitor to the left: its own corner.
        let tall = corner([-1080, -290, 0, 1582], 132, None);
        assert_eq!((tall.right(), tall.bottom()), (-26.0, 1556.0));
        // Where Sir dragged it, as a share of the screen: found again, also after the screen changed size.
        let dragged = pos2(1900.0, 300.0);
        let spot = spot_of(work, 132, dragged);
        assert!((corner(work, 132, Some(spot)).min - dragged).length() < 1.5);
        let smaller = corner([0, 0, 1920, 1040], 132, Some(spot));
        assert!(smaller.right() <= 1920.0 && smaller.bottom() <= 1040.0);
        // Never off the monitor.
        assert_eq!(corner(work, 132, Some([2.0, -1.0])).min, pos2(2560.0 - 132.0, 0.0));
    }

    /// Spoken to while the background is covered, the orb flies to the corner, stays while he
    /// is busy and five seconds more, and flies back. Nothing jumps.
    #[test]
    fn the_orb_comes_out_when_he_is_spoken_to_unseen_and_goes_back_five_seconds_after() {
        let home = Rect::from_center_size(pos2(1280.0, 720.0), vec2(320.0, 320.0));
        let rest = corner([0, 0, 2560, 1392], 132, None);
        let mut orb = Orb::default();
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        // Seen on the desktop, or idle: it stays in the background.
        assert_eq!(orb.step(ms(0), true, false, home, || rest), None);
        assert_eq!(orb.step(ms(0), false, true, home, || rest), None);
        // Spoken to while a window covers it: it sets out from where the emblem is.
        let first = orb.step(ms(0), true, true, home, || rest).unwrap();
        assert_eq!((first.rect, first.out, first.phase), (home, 0.0, OrbPhase::Leaving));
        // Half-way it is between the two, smaller than at home, larger than in the corner.
        let mid = orb.step(ms(260), true, true, home, || rest).unwrap();
        assert!(mid.rect.width() < home.width() && mid.rect.width() > rest.width());
        assert!((mid.out - 0.5).abs() < 0.05);
        // No step of the flight is a jump.
        let mut last = first.rect;
        for n in (0..=540).step_by(16) {
            let f = orb.clone().step(ms(n), true, true, home, || rest).unwrap();
            assert!((f.rect.center() - last.center()).length() < 140.0, "a jump of {} px at {n} ms", (f.rect.center() - last.center()).length());
            last = f.rect;
        }
        // Arrived: in the corner, and it stays while he is busy.
        orb.step(ms(540), true, true, home, || rest);
        let out = orb.step(ms(560), true, true, home, || rest).unwrap();
        assert_eq!((out.rect, out.out, out.phase), (rest, 1.0, OrbPhase::Out));
        assert_eq!(orb.step(ms(60_000), true, true, home, || rest).unwrap().phase, OrbPhase::Out, "busy for a minute: still out");
        // Quiet: five seconds more, then back.
        assert_eq!(orb.step(ms(60_100), false, true, home, || rest).unwrap().phase, OrbPhase::Out);
        assert_eq!(orb.step(ms(64_900), false, true, home, || rest).unwrap().phase, OrbPhase::Out);
        // (Spoken to again within the five seconds: they start anew.)
        orb.step(ms(65_000), true, true, home, || rest);
        assert_eq!(orb.step(ms(69_500), false, true, home, || rest).unwrap().phase, OrbPhase::Out);
        assert_eq!(orb.step(ms(74_600), false, true, home, || rest).unwrap().phase, OrbPhase::Returning);
        let back = orb.step(ms(74_860), false, true, home, || rest).unwrap();
        assert!(back.rect.width() > rest.width() && back.out < 1.0 && back.out > 0.0);
        // Called on the way back: it turns round where it is, it does not start from home.
        let would = orb.clone().step(ms(74_900), false, true, home, || rest).unwrap();
        let mut turned = orb.clone();
        let again = turned.step(ms(74_900), true, true, home, || rest).unwrap();
        assert_eq!(again.phase, OrbPhase::Leaving);
        assert!((again.rect.center() - would.rect.center()).length() < 1.0, "it turns round where it is");
        assert!(again.out > 0.2 && again.out < 0.5, "{}", again.out);
        // Left alone it is home again, and has no window.
        assert_eq!(orb.step(ms(75_200), false, true, home, || rest), None);
        assert!(orb.is_home());
        // While its window is not on show yet the flight waits: it leaves from the emblem.
        let mut waiting = Orb::default();
        waiting.step(ms(0), true, true, home, || rest);
        waiting.wait(ms(300));
        let still = waiting.step(ms(310), true, true, home, || rest).unwrap();
        assert!((still.rect.center() - home.center()).length() < 1.0 && still.out < 0.01, "{still:?}");
        assert_eq!(waiting.step(ms(900), true, true, home, || rest).unwrap().phase, OrbPhase::Out, "and then it flies as ever");
    }

    /// Sir, 2026-12-11: going back to the middle "he is bugging around". Its window moved and
    /// changed its size in every frame, which the screen shows as two steps. It only moves now,
    /// and what shows of it runs evenly down to nothing where it goes in.
    #[test]
    fn the_orb_keeps_its_size_all_the_way_home() {
        let rest = corner([0, 0, 2560, 1392], 168, None);
        let home = Rect::from_center_size(pos2(1280.0, 720.0), rest.size());
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut orb = Orb::default();
        orb.step(ms(0), true, true, home, || rest);
        orb.step(ms(600), true, true, home, || rest);
        let flight: Vec<OrbFrame> = (700..1_300).step_by(8).map_while(|n| orb.step(ms(n), true, false, home, || rest)).collect();
        assert!(orb.is_home() && flight.len() > 60, "{} frames", flight.len());
        assert!(flight.iter().all(|f| (f.rect.size() - rest.size()).length() < 0.01), "one size all the way");
        assert!(flight.windows(2).all(|two| two[1].out <= two[0].out && two[0].out - two[1].out < 0.06), "no jump in what shows");
        let (first, last) = (flight[0], flight[flight.len() - 1]);
        assert_eq!((first.rect, first.out), (rest, 1.0));
        assert!(last.out < 0.01 && (last.rect.center() - home.center()).length() < 3.0, "{last:?}");
    }

    /// Sir, 2026-11-14: "the orb should only move to the corner when the big orb is blocked by
    /// something. If not then it should show the original big orb" (wherever on his desktop he
    /// has put it: `home` is where it stands).
    #[test]
    fn the_orb_is_out_only_while_the_emblem_is_hidden() {
        // (The emblem where Sir dragged it: low on the right of his first monitor.)
        let home = Rect::from_center_size(pos2(1920.0, 1094.0), vec2(400.0, 400.0));
        let rest = corner([0, 0, 2560, 1392], 168, None);
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        // Spoken to while the emblem is seen: nothing leaves it, however long he is busy.
        let mut orb = Orb::default();
        assert!((0..100).all(|n| orb.step(ms(n * 100), true, false, home, || rest).is_none()));
        // A window covers it and he is spoken to: out, from where the emblem stands.
        assert_eq!(orb.step(ms(10_000), true, true, home, || rest).unwrap().rect, home);
        assert_eq!(orb.step(ms(10_600), true, true, home, || rest).unwrap().phase, OrbPhase::Out);
        // The window goes: back at once, though he is still speaking, and home again.
        let back = orb.step(ms(10_700), true, false, home, || rest).unwrap();
        assert_eq!((back.phase, back.rect), (OrbPhase::Returning, rest));
        assert!(orb.step(ms(11_300), true, false, home, || rest).is_none() && orb.is_home());
        // Uncovered while it is still on its way out: it turns back where it is.
        orb.step(ms(20_000), true, true, home, || rest);
        let mid = orb.step(ms(20_260), true, true, home, || rest).unwrap();
        let turned = orb.step(ms(20_262), true, false, home, || rest).unwrap();
        assert_eq!(turned.phase, OrbPhase::Returning);
        assert!((turned.rect.center() - mid.rect.center()).length() < 60.0, "no jump: {:?} from {:?}", turned.rect, mid.rect);
        assert!(orb.step(ms(20_900), true, false, home, || rest).is_none());
        // In his hand it is not pulled away, seen emblem or not.
        orb.step(ms(30_000), true, true, home, || rest);
        orb.step(ms(30_600), true, true, home, || rest);
        assert!(orb.grabbed());
        assert_eq!(orb.step(ms(30_700), false, false, home, || rest).unwrap().phase, OrbPhase::Out);
    }

    /// Sir, 2026-11-16: "when jai is in not listening mode his orb shouldnt show either". Under
    /// the lock every noise is still transcribed (and thrown away), which the HUD reads as busy.
    #[test]
    fn not_listening_the_orb_stays_in_the_background() {
        use crate::listening_lock::{apply, LockCommand};
        let _g = crate::listening_lock::test_lock();
        let home = Rect::from_center_size(pos2(1280.0, 720.0), vec2(400.0, 400.0));
        let rest = corner([0, 0, 2560, 1392], 168, None);
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut orb = Orb::default();
        // Out for "stop listening" itself, the emblem covered by his video...
        apply(LockCommand::Resume);
        orb.step(ms(0), true, orb_called(true), home, || rest);
        assert_eq!(orb.step(ms(600), true, orb_called(true), home, || rest).unwrap().phase, OrbPhase::Out);
        // ...the lock goes on while he still answers: back at once, and home.
        apply(LockCommand::Lock);
        assert_eq!(orb.step(ms(700), true, orb_called(true), home, || rest).unwrap().phase, OrbPhase::Returning);
        assert!(orb.step(ms(1_300), true, orb_called(true), home, || rest).is_none() && orb.is_home());
        // A minute of noises transcribed and thrown away: never out, nor under a timed pause.
        assert!((0..600).all(|n| orb.step(ms(2_000 + n * 100), true, orb_called(true), home, || rest).is_none()));
        apply(LockCommand::Pause(Duration::from_secs(600)));
        assert!((0..100).all(|n| orb.step(ms(62_000 + n * 100), true, orb_called(true), home, || rest).is_none()));
        // Listening again: out for the next word, as ever.
        apply(LockCommand::Resume);
        assert!(orb.step(ms(80_000), true, orb_called(true), home, || rest).is_some());
    }

    /// While it is out and Sir goes to another monitor, it glides to its corner there, without
    /// a jump, and rests there; never out of his hand, and not while it flies.
    #[test]
    fn the_orb_follows_sir_to_another_monitor() {
        let home = Rect::from_center_size(pos2(1280.0, 720.0), vec2(400.0, 400.0));
        let (here, there) = (corner([0, 0, 2560, 1392], 168, None), corner([2560, 0, 5120, 1392], 168, None));
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut orb = Orb::default();
        orb.step(ms(0), true, true, home, || here);
        orb.follow(ms(100), there);
        assert_eq!(orb.step(ms(600), true, true, home, || here).unwrap().rect, here, "on its way out it keeps its course");
        orb.follow(ms(700), there);
        let first = orb.step(ms(700), true, true, home, || here).unwrap();
        assert_eq!((first.phase, first.rect), (OrbPhase::Leaving, here), "it sets out from where it rested");
        assert!(!orb.in_place(), "to another monitor is a flight");
        let mut last = first.rect;
        for n in (700..=1_260).step_by(16) {
            let f = orb.clone().step(ms(n), true, true, home, || here).unwrap();
            assert!((f.rect.center() - last.center()).length() < 260.0, "a jump at {n} ms");
            last = f.rect;
        }
        let arrived = orb.step(ms(1_300), true, true, home, || here).unwrap();
        assert_eq!((arrived.phase, arrived.rect), (OrbPhase::Out, there));
        // A new size where it rests is no flight across his windows: it stays his to press.
        let bigger = corner([2560, 0, 5120, 1392], 200, None);
        orb.follow(ms(1_400), bigger);
        assert!(orb.in_place() && orb.resting().is_none(), "it grows where it stands");
        assert_eq!(orb.step(ms(2_000), true, true, home, || here).unwrap().rect, bigger);
        assert!(!orb.in_place());
        // (Out of the background is a flight, however near its corner lies.)
        let mut near = Orb::default();
        near.step(ms(0), true, true, home, || home.translate(vec2(40.0, 0.0)));
        assert!(!near.in_place());
        // In his hand it stays where he holds it.
        assert!(orb.grabbed());
        orb.follow(ms(2_100), here);
        assert_eq!(orb.resting(), Some(bigger));
    }

    /// A window half over the emblem does not send the orb to and fro: hidden from more than
    /// three tenths of it, seen again under an eighth.
    #[test]
    fn the_emblem_is_hidden_or_seen_with_room_between() {
        assert!(!hidden_now(false, 0.0) && !hidden_now(false, 0.29) && hidden_now(false, 0.31) && hidden_now(false, 1.0));
        assert!(hidden_now(true, 0.2) && hidden_now(true, 0.12), "still hidden while a good part of it is covered");
        assert!(!hidden_now(true, 0.1) && !hidden_now(true, 0.0), "seen again");
        assert!(!hidden_now(false, 0.2), "and not hidden by as much, coming from seen");
    }

    /// Sir, 2026-12-12: "when a window is covering JAI's orb a little bit then the orb
    /// animations look really laggy". Hidden for the orb is not out of sight: he draws for
    /// nobody only once the windows together leave nothing of the emblem to see.
    #[test]
    fn a_half_covered_emblem_is_still_in_sight() {
        let emblem = [1000, 500, 1400, 900];
        let unseen = |windows: &[[i32; 4]]| all_covered(emblem, windows) >= OUT_OF_SIGHT_FROM;
        // One window over its right half: hidden for the orb, and in plain sight.
        let half = [[1200, 0, 3000, 1440]];
        assert_eq!((most_covered(emblem, &half), all_covered(emblem, &half)), (0.5, 0.5));
        assert!(hidden_now(false, most_covered(emblem, &half)) && !unseen(&half));
        // A maximised window, or his settings standing right on it: nothing shows.
        assert!(unseen(&[[0, 0, 2560, 1440]]) && unseen(&[[990, 480, 1610, 1160]]));
        // Two windows tiled side by side cover it between them, with a gap of a few pixels too.
        let tiled = [[0, 0, 1198, 1440], [1202, 0, 2560, 1440]];
        assert!(most_covered(emblem, &tiled) < 0.51 && (all_covered(emblem, &tiled) - 0.99).abs() < 1e-6 && unseen(&tiled));
        // Where they overlap nothing is counted twice, and a corner left open is seen.
        let over = [[900, 400, 1300, 800], [1100, 600, 1500, 1000]];
        assert_eq!(all_covered(emblem, &over), (300.0 * 300.0 + 300.0 * 300.0 - 200.0 * 200.0) / (400.0 * 400.0));
        assert!(!unseen(&over));
        // Beside it, or none at all: nothing covered. A rect of no size is never divided by.
        assert_eq!((all_covered(emblem, &[[0, 0, 1000, 1440], [1400, 0, 2560, 400]]), all_covered(emblem, &[])), (0.0, 0.0));
        assert_eq!((all_covered([5, 5, 5, 5], &half), most_covered([5, 5, 5, 5], &half)), (0.0, 0.0));
        // (The home screen is covered to its last pixel or not at all: his lines stand anywhere on it.)
        assert_eq!(all_covered([0, 0, 2560, 1440], &[[0, 0, 1000, 1440], [1000, 0, 2560, 1440]]), 1.0);
        assert!(all_covered([0, 0, 2560, 1440], &[[0, 0, 2560, 1439]]) < 1.0);
    }

    /// 2026-11-14, Sir's own session: the flight's last frames came 59 ms apart, Windows told
    /// of the window's place a frame late, and that late word of his own flight was taken for
    /// Sir's hand: the orb hopped between two spots 5 px apart for good (and wrote each down as
    /// "where Sir put it"), and never went back into the background.
    #[test]
    fn a_late_report_of_its_own_flight_is_not_sirs_hand() {
        let home = Rect::from_center_size(pos2(1184.0, 781.0), vec2(400.0, 400.0));
        let rest = corner([2560, 0, 5120, 1392], 168, None);
        let mut orb = Orb::default();
        let t0 = Instant::now();
        // Each frame the window is put where the orb is, and Windows reports where it was put
        // the frame before (whole pixels).
        let (mut reported, mut places) = (home.min, Vec::new());
        for n in (0..7_500).step_by(59) {
            let Some(frame) = orb.step(t0 + Duration::from_millis(n), n < 1_000, true, home, || rest) else { break };
            if frame.phase == OrbPhase::Out {
                assert_eq!(orb.let_go(reported, false), None, "nobody touched it ({n} ms, reported at {reported:?})");
                places.push(orb.resting().unwrap().min);
            }
            reported = orb.resting().map_or(frame.rect.min, |r| r.min).round();
        }
        assert!(places.len() > 50 && places.iter().all(|p| *p == rest.min), "it rests in its corner and stays there");
        assert!(orb.is_home(), "five seconds after he fell silent it is back in the background");
    }

    #[test]
    fn where_sir_drags_the_orb_it_stays() {
        let home = Rect::from_center_size(pos2(1280.0, 720.0), vec2(320.0, 320.0));
        let rest = corner([0, 0, 2560, 1392], 132, None);
        let mut orb = Orb::default();
        let t0 = Instant::now();
        orb.step(t0, true, true, home, || rest);
        orb.step(t0 + Duration::from_millis(600), true, true, home, || rest);
        let put = Rect::from_min_size(pos2(2000.0, 200.0), vec2(132.0, 132.0));
        // Not in his hand: wherever its window is said to stand, it rests where it was.
        assert_eq!(orb.let_go(put.min, false), None);
        assert_eq!(orb.let_go(put.min, false), None);
        assert_eq!(orb.resting(), Some(rest));
        // He takes hold of it and drags: nothing counts while the button is down, nor while
        // its window is still on its way.
        orb.grabbed();
        assert_eq!(orb.let_go(pos2(900.0, 700.0), true), None);
        assert_eq!(orb.let_go(pos2(900.0, 700.0), true), None, "held still for a moment, the button down");
        assert_eq!(orb.let_go(pos2(1990.0, 204.0), false), None, "let go: the window's place is told late");
        assert_eq!(orb.let_go(put.min, false), None);
        // At rest where he let go: there it stays, told once.
        assert_eq!(orb.let_go(put.min, false), Some(put));
        assert_eq!(orb.let_go(put.min, false), None);
        assert_eq!(orb.resting(), Some(put));
        assert_eq!(orb.step(t0 + Duration::from_millis(700), true, true, home, || rest).unwrap().rect, put);
        // A click that moved nothing leaves it where it is.
        orb.grabbed();
        assert_eq!((orb.let_go(put.min, false), orb.let_go(put.min, false)), (None, None));
        assert_eq!(orb.resting(), Some(put));
        // While it is in his hand it does not go back into the background under it.
        orb.grabbed();
        for n in 0..200u64 {
            orb.let_go(pos2(n as f32, 0.0), true);
            assert_eq!(orb.step(t0 + Duration::from_secs(1 + n), false, true, home, || rest).unwrap().phase, OrbPhase::Out);
        }
    }
}
