//! Normal windows step aside and go back when what he shows closes. A maximised app stays
//! under a new window. Only asking for the brain reveals the desktop behind it.
//! A window goes to the nearest free spot beside it; one too big for that goes to
//! another monitor, at its size; with none to go to it is minimised. One that Sir moves
//! meanwhile stays there. (Sir, 2026-12-14: "he should make sure that i can see it", "move the
//! windows back exept if in the time the windows where moved to the side i moved them manually".)

use crate::monitors::Monitor;
use crate::crash_guard::lock;
use crate::own_windows::{gliding, list, px, xywh, GAP, GLIDE};
use eframe::egui::{self, Rect};
use std::sync::{Mutex, TryLockError};
use std::time::{Duration, Instant};

/// The core view's name among what he shows (everything else is a window of his, by its title).
pub const CORE: &str = "core view";
/// How long after Sir last spoke, typed or clicked what opens counts as opened for Sir. (What
/// comes up by itself, a timer's card, lies in front and moves no other program's window.)
const FOR_SIR: Duration = Duration::from_secs(120);
/// How long a window of his may take to show itself before it counts as never opened.
const COMES_UP: Duration = Duration::from_secs(10);

/// Another program's window: Plasma's id for it, or Windows' handle.
#[cfg(windows)]
type Handle = isize;
#[cfg(not(windows))]
type Handle = String;

#[derive(Debug, Clone, PartialEq)]
enum Who {
    /// One of his own, by its handle.
    His(isize),
    Other(Handle),
}

/// A window on the screen. (`rect`: left, top, right, bottom, as everywhere here.)
#[derive(Debug, Clone, PartialEq)]
struct Window {
    who: Who,
    rect: [i32; 4],
    maximised: bool,
    minimised: bool,
    fullscreen: bool,
    active: bool,
}

impl Window {
    fn his(hwnd: isize, rect: [i32; 4]) -> Self {
        Self { who: Who::His(hwnd), rect, maximised: false, minimised: false, fullscreen: false, active: false }
    }

    /// Whether it glides right now. (KWin's script is waited for: see `send`.)
    fn on_its_way(&self, gliding: &[isize]) -> bool {
        match &self.who {
            Who::His(hwnd) => gliding.contains(hwnd),
            #[cfg(windows)]
            Who::Other(hwnd) => gliding.contains(hwnd),
            #[cfg(not(windows))]
            Who::Other(_) => false,
        }
    }
}

/// Something he shows, and the room it takes.
#[derive(Debug, Clone)]
struct Room {
    title: String,
    rect: [i32; 4],
    since: Instant,
    /// Its window has been on the screen.
    seen: bool,
    /// Other programs' windows are still to make way for it.
    new: bool,
    /// Only an explicit request to see his brain reveals it behind maximised windows.
    reveal_brain: bool,
}

/// A window that stepped aside: as it stood, and since when.
#[derive(Debug, Clone)]
struct Away {
    window: Window,
    since: Instant,
    /// What it made way for (a room's title).
    of: String,
    /// Where it was put; None: it was minimised.
    put: Option<[i32; 4]>,
}

static ROOMS: Mutex<Vec<Room>> = Mutex::new(Vec::new());
static AWAY: Mutex<Vec<Away>> = Mutex::new(Vec::new());
static ASKED: Mutex<Option<Instant>> = Mutex::new(None);
/// Other programs' windows are moved by one hand at a time.
static AT_IT: Mutex<()> = Mutex::new(());

/// Sir asks something of him, or clicks in a window of his: what opens now is for Sir.
pub fn asked() {
    *lock(&ASKED) = Some(Instant::now());
}

/// He shows `title` at `room`: what stands there steps aside, unless Sir said "overlap the
/// windows". From the board's frame. (Other programs' windows only for Sir's own orders, and
/// never in a test or a scripted session.)
pub fn clear(title: &str, room: [i32; 4]) {
    clear_for(title, room, false);
}

pub fn clear_for(title: &str, room: [i32; 4], reveal_brain: bool) {
    if crate::hud_dock::overlap_allowed() {
        return;
    }
    let others = !crate::platform::hands_off() && !crate::live_self_tester::dry() && lock(&ASKED).is_some_and(|at| at.elapsed() < FOR_SIR);
    {
        let mut rooms = lock(&ROOMS);
        rooms.retain(|r| r.title != title);
        rooms.push(Room { title: title.to_string(), rect: room, since: Instant::now(), seen: false, new: others, reveal_brain });
    }
    let before = gliding();
    for (hwnd, from, to) in crate::own_windows::make_room(room, title, reveal_brain) {
        note(&mut lock(&AWAY), Away { window: Window::his(hwnd, ltrb(from)), since: Instant::now(), of: title.to_string(), put: Some(ltrb(to)) }, &before);
    }
    if others {
        run(make_way);
    }
}

/// He no longer shows `title` (a window of his that closes is seen: `look`).
pub fn closed(title: &str) {
    lock(&ROOMS).retain(|r| r.title != title);
}

/// From the board's frames: while any window is aside he looks, a few times a second, whether
/// what it made way for is gone.
pub fn tend() {
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    let mut last = lock(&LAST);
    if lock(&AWAY).is_empty() || last.is_some_and(|at| at.elapsed() < Duration::from_millis(250)) {
        return;
    }
    *last = Some(Instant::now());
    run(|| match AT_IT.try_lock() {
        Err(TryLockError::WouldBlock) => {}
        _one => look(),
    });
}

/// As he quits every window goes back: what they made way for goes with him.
pub fn give_back() {
    if lock(&AWAY).is_empty() {
        return;
    }
    lock(&ROOMS).clear();
    let _one = lock(&AT_IT);
    look();
    // (On Windows the board's frames move them, and they end with him.)
    #[cfg(windows)]
    std::thread::sleep(GLIDE);
}

fn run(job: fn()) {
    #[cfg(windows)]
    crate::win32::run_detached(job);
    #[cfg(not(windows))]
    crate::x11::run_detached(job);
}

/// Other programs' windows make way for what has just opened.
fn make_way() {
    let _one = lock(&AT_IT);
    // (A report's cards open in one frame: the windows make way for all of them at once.)
    #[cfg(not(windows))]
    std::thread::sleep(Duration::from_millis(40));
    let his = list();
    let rooms = {
        let mut rooms = lock(&ROOMS);
        look_over(&mut rooms, &his);
        let now = rooms.clone();
        rooms.iter_mut().for_each(|r| r.new = false);
        now
    };
    if !rooms.iter().any(|r| r.new) {
        return;
    }
    // (A window of his that is stepping aside itself counts where it is going.)
    let his: Vec<[i32; 4]> = his.iter().map(|w| lock(&AWAY).iter().find(|a| a.window.who == Who::His(w.hwnd)).and_then(|a| a.put).unwrap_or(w.rect)).collect();
    let moves = plan(&rooms, &his, &others(false), &crate::monitors::recent());
    if moves.is_empty() {
        return;
    }
    tracing::info!("[HUD] {} window(s) step aside for what I show ({})", moves.len(), rooms.iter().filter(|r| r.new).map(|r| r.title.as_str()).collect::<Vec<_>>().join(", "));
    let before = gliding();
    for away in &moves {
        note(&mut lock(&AWAY), away.clone(), &before);
    }
    send(&moves.iter().map(|a| (a.window.clone(), a.put)).collect::<Vec<_>>());
    // (Where each came to rest is where it was put: some programs take only certain sizes.)
    let (now, gliding) = (others(false), gliding());
    for away in lock(&AWAY).iter_mut().filter(|a| moves.iter().any(|m| m.window.who == a.window.who)) {
        if let (Some(put), Some(at)) = (&mut away.put, now.iter().find(|w| w.who == away.window.who && !w.on_its_way(&gliding))) {
            *put = at.rect;
        }
    }
}

/// Looks whether something he showed is gone, and sends back the windows that made way for it.
fn look() {
    let his = list();
    let back = {
        let mut rooms = lock(&ROOMS);
        look_over(&mut rooms, &his);
        free_again(&rooms, &mut lock(&AWAY))
    };
    if back.is_empty() {
        return;
    }
    let (monitors, gliding) = (crate::monitors::recent(), gliding());
    // (A window on another of Sir's virtual desktops goes back as well, but not to the front there:
    // that would take him with it.)
    let here = others(false);
    let now: Vec<Window> = others(true).into_iter().chain(his.iter().map(|w| Window::his(w.hwnd, w.rect))).collect();
    // (One that Sir minimised meanwhile goes back as it is: only one he minimised comes up again.)
    let home: Vec<(Window, Option<[i32; 4]>)> = back
        .iter()
        .filter(|a| monitors.iter().any(|m| meets(a.window.rect, m.rect)))
        .filter_map(|a| {
            let w = now.iter().find(|w| w.who == a.window.who && (untouched(a, w) || w.on_its_way(&gliding)))?;
            Some((Window { minimised: a.put.is_none(), active: a.window.active && here.iter().any(|h| h.who == w.who), ..w.clone() }, Some(a.window.rect)))
        })
        .collect();
    tracing::info!("[HUD] {} of {} window(s) go back to where they were", home.len(), back.len());
    for (window, to) in &home {
        if let (Who::His(hwnd), Some(to)) = (&window.who, to) {
            crate::own_windows::glide(*hwnd, xywh(px(window.rect)), xywh(px(*to)));
        }
    }
    send(&home);
}

/// Brings `rooms` up to date with `his` windows: one that has gone takes its room with it, and
/// one that Sir moved has its room where it stands now.
fn look_over(rooms: &mut Vec<Room>, his: &[crate::own_windows::OwnWindow]) {
    rooms.retain_mut(|r| match his.iter().find(|w| w.title == r.title) {
        Some(window) => {
            (r.seen, r.rect) = (true, window.rect);
            true
        }
        None => r.title == CORE || (!r.seen && r.since.elapsed() < COMES_UP),
    });
}

/// `gone` steps aside. One that was aside already, where he put it or on its way there, keeps
/// the place it came from and what it made way for first.
fn note(away: &mut Vec<Away>, mut gone: Away, gliding: &[isize]) {
    if let Some(at) = away.iter().position(|a| a.window.who == gone.window.who) {
        let before = away.remove(at);
        if untouched(&before, &gone.window) || gone.window.on_its_way(gliding) {
            gone = Away { put: gone.put, ..before };
        }
    }
    away.push(gone);
}

/// Whether `now`, a window he put aside, is still as he left it. (A breath is no move: KWin
/// places some windows between two pixels.)
fn untouched(away: &Away, now: &Window) -> bool {
    match away.put {
        Some(put) => now.maximised == away.window.maximised && !now.fullscreen && (0..4).all(|i| (now.rect[i] - put[i]).abs() <= 2),
        None => now.minimised,
    }
}

/// Takes out of `away` the windows that can go back: what they made way for is gone, and nothing
/// he has shown since stands where they stood (then they wait for that).
fn free_again(rooms: &[Room], away: &mut Vec<Away>) -> Vec<Away> {
    let mut back = Vec::new();
    away.retain_mut(|a| {
        if rooms.iter().any(|r| r.title == a.of) {
            return true;
        }
        let next = rooms.iter().find(|r| r.since > a.since && (!a.window.maximised || r.reveal_brain) && meets(a.window.rect, r.rect));
        match next {
            Some(room) => a.of = room.title.clone(),
            None => back.push(a.clone()),
        }
        next.is_some()
    });
    back
}

// ------------------------------------------------------------------------- where to go ----

fn ltrb([x, y, w, h]: [i32; 4]) -> [i32; 4] {
    [x, y, x + w, y + h]
}

/// Whether one stands on the other. (Edge to edge is beside it.)
fn meets(a: [i32; 4], b: [i32; 4]) -> bool {
    px(a).intersects(px(b).shrink(1.0))
}

/// Those of `windows` (the topmost first) that stand on a new one of `rooms`, and where each
/// goes: off everything he shows, off his own windows (`his`) and off each other while there is
/// room for that, else at least off what is new. A window that fills its screen (a game, a film)
/// is left alone, and nothing is put on that monitor.
fn plan(rooms: &[Room], his: &[[i32; 4]], windows: &[Window], monitors: &[Monitor]) -> Vec<Away> {
    let fills = |w: &Window, m: &Monitor| !w.minimised && meets(w.rect, m.rect) && (w.fullscreen || !w.maximised && px(w.rect).contains_rect(px(m.rect)));
    let free: Vec<&Monitor> = monitors.iter().filter(|m| !windows.iter().any(|w| fills(w, m))).collect();
    let new: Vec<&Room> = rooms.iter().filter(|r| r.new && free.iter().any(|m| meets(r.rect, m.rect))).collect();
    let [shown, opening]: [Vec<Rect>; 2] = [rooms.iter().map(|r| px(r.rect)).collect(), new.iter().map(|r| px(r.rect)).collect()];
    let mut taken: Vec<Rect> = shown.iter().copied().chain(his.iter().map(|r| px(*r))).collect();
    let mut moves = Vec::new();
    for window in windows.iter().filter(|w| !w.minimised && !monitors.iter().any(|m| fills(w, m))) {
        let Some(room) = new.iter().find(|r| (!window.maximised || r.reveal_brain) && meets(window.rect, r.rect)) else { continue };
        let put = [&taken, &shown, &opening].into_iter().find_map(|taken| spot(window.rect, window.maximised, taken, &free));
        taken.extend(put.map(px));
        moves.push(Away { window: window.clone(), since: Instant::now(), of: room.title.clone(), put });
    }
    moves
}

/// Where a window at `rect` goes to stand on none of `taken`: the nearest such spot on its own
/// monitor, else on another one of `monitors`, the nearest it fits on, at the same place there
/// (two halves of the screen stay side by side) or near it. A maximised one fills
/// another. None: there is no such spot.
pub fn spot(rect: [i32; 4], maximised: bool, taken: &[Rect], monitors: &[&Monitor]) -> Option<[i32; 4]> {
    let window = px(rect);
    let on = monitors.iter().find(|m| m.contains(window.center().x as i32, window.center().y as i32));
    let clear = |at: Rect| !taken.iter().any(|t| at.intersects(t.shrink(1.0)));
    let within = |m: &Monitor, want: Rect| crate::holo_stage::settle(px(m.work).shrink(GAP as f32), want, taken, GAP as f32, crate::gui::WINDOW_TITLE_ROW);
    if let Some(at) = on.filter(|_| !maximised).map(|m| within(m, window)).filter(|at| clear(*at) && at.size() == window.size()) {
        return Some(ltrb(xywh(at)));
    }
    let mut others: Vec<&&Monitor> = monitors.iter().filter(|m| on.is_none_or(|on| on.index != m.index)).collect();
    others.sort_by_key(|m| {
        let room = px(m.work).expand(GAP as f32);
        (room.width() < window.width() || room.height() < window.height(), (px(m.rect).center() - window.center()).length() as i32)
    });
    others.into_iter().find_map(|m| {
        let work = px(m.work);
        let part = on.map_or(egui::Vec2::splat(0.5), |on| (window.center() - px(on.work).min) / px(on.work).size());
        let same = Rect::from_center_size(work.min + part * work.size(), window.size());
        let at = if maximised { work } else if work.contains_rect(same) && clear(same) { same } else { within(m, same) };
        clear(at).then(|| ltrb(xywh(at)))
    })
}

// ---------------------------------------------------------------- other programs' windows ----

/// Other programs' windows on the virtual desktop Sir sees (`everywhere`: on all of them), the
/// topmost first.
// shortcut: KWin's and XWayland's coordinates are taken as one, as in `wallpaper::covered_share`
// (true without display scaling); upgrade with the outputs' scale.
#[cfg(not(windows))]
fn others(everywhere: bool) -> Vec<Window> {
    use crate::plasma::state;
    let here = crate::plasma::desktop();
    crate::plasma::windows()
        .into_iter()
        .filter(|w| w.pid != std::process::id() && !w.is(state::KEEP_BELOW) && !w.is(state::SKIP_TASKBAR) && (everywhere || w.on_desktop(&here)))
        .map(|w| Window { rect: ltrb(w.geometry), maximised: w.is(state::MAXIMIZED), minimised: w.is(state::MINIMIZED), fullscreen: w.is(state::FULLSCREEN), active: w.is(state::ACTIVE), who: Who::Other(w.uuid) })
        .collect()
}

#[cfg(windows)]
fn others(_: bool) -> Vec<Window> {
    let fills = |hwnd, maximised: bool, minimised: bool| !maximised && !minimised && crate::win32::covers_monitor(hwnd);
    let front = crate::win32::foreground();
    crate::win32_desktop::other_windows().into_iter().map(|(hwnd, rect, maximised, minimised)| Window { who: Who::Other(hwnd), rect, maximised, minimised, fullscreen: fills(hwnd, maximised, minimised), active: hwnd == front }).collect()
}

// KWin can leave the keyboard with the desktop after showing the brain.
// Return it only to the original app, and only while our desktop has it.
#[cfg(not(windows))]
fn give_focus_back(window: &Window, front: &crate::plasma::Window) -> bool {
    window.active && window.minimised && front.pid == std::process::id() && front.is(crate::plasma::state::KEEP_BELOW)
}

/// How a window of one of Sir's programs stands: what "undo that" puts back.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Stands {
    id: Handle,
    rect: [i32; 4],
    maximised: bool,
    minimised: bool,
    fullscreen: bool,
    active: bool,
}

impl Stands {
    /// The monitor its middle stands on (from 1).
    fn on(&self, monitors: &[Monitor]) -> Option<usize> {
        let [l, t, r, b] = self.rect;
        crate::monitors::monitor_at(monitors, (l + r) / 2, (t + b) / 2)
    }

    fn alike(&self, other: &Self) -> bool {
        let there = self.rect.iter().zip(other.rect).all(|(a, b)| (a - b).abs() <= 2);
        self.minimised && other.minimised || there && (self.maximised, self.minimised) == (other.maximised, other.minimised)
    }
}

/// The windows of Sir's programs on the desktop he sees, the topmost first.
pub fn standing() -> Vec<Stands> {
    if crate::platform::hands_off() {
        return Vec::new();
    }
    let stands = |Window { who, rect, maximised, minimised, fullscreen, active }| match who {
        Who::Other(id) => Some(Stands { id, rect, maximised, minimised, fullscreen, active }),
        Who::His(_) => None,
    };
    others(false).into_iter().filter_map(stands).collect()
}

/// The windows on monitor `n`, as the desktop knows them.
pub fn standing_on(monitors: &[Monitor], n: usize) -> Vec<String> {
    standing().into_iter().filter(|w| !w.minimised && w.on(monitors) == Some(n)).map(|w| w.id.to_string()).collect()
}

/// Those of `was` that stand otherwise `now`. One that is gone is left alone, and so is one that
/// fills its screen now or did then (a game, a film), unless it went away or left its full screen.
pub(crate) fn changed(was: &[Stands], now: &[Stands]) -> Vec<Stands> {
    // (Windows knows no full screen of a game that is minimised.)
    let moved = |w: &Stands, n: &Stands| if w.fullscreen || n.fullscreen { w.minimised != n.minimised || w.fullscreen && !n.fullscreen } else { !n.alike(w) };
    was.iter().filter(|w| now.iter().any(|n| n.id == w.id && moved(w, n))).cloned().collect()
}

/// The window an order put in full screen or took out of it, by its number
/// (`winctl::WindowTarget::Handle`).
pub(crate) fn switched(was: &[Stands], left: &[Stands]) -> Option<isize> {
    let window = left.iter().find(|n| !n.minimised && was.iter().any(|w| w.id == n.id && w.fullscreen != n.fullscreen))?;
    #[cfg(windows)]
    return Some(window.id);
    #[cfg(not(windows))]
    Some(crate::plasma::Window::handle_of(&window.id))
}

/// Whether one of Sir's programs is in front and fills its screen.
pub fn front_fills() -> bool {
    standing().iter().any(|w| w.active && w.fullscreen)
}

/// Those an order changed (`left`: how it left them) that still stand as it left them. What Sir
/// has moved since is his.
fn to_put_back(was: &[Stands], left: &[Stands], now: &[Stands]) -> Vec<Stands> {
    let of = |all: &[Stands], id: &Handle| all.iter().find(|w| w.id == *id).cloned();
    changed(was, left).into_iter().filter(|w| of(left, &w.id).zip(of(now, &w.id)).is_some_and(|(left, now)| left.alike(&now))).collect()
}

/// "Minimise everything except Discord" ("it": the window in front). How many went.
pub async fn leave_only(name: String) -> Result<usize, String> {
    off_the_window(move || {
        let found: Vec<_> = name.split(", ").map(windows_of).collect();
        let kept = if found.iter().any(Result::is_ok) { found.into_iter().flatten().flatten().collect() } else { found.into_iter().next().ok_or("Which one, Sir?")?? };
        let away: Vec<Stands> = standing().into_iter().filter(|w| !w.minimised && !kept.contains(&w.id)).map(|w| Stands { minimised: true, ..w }).collect();
        arrange(&away);
        Ok(away.len())
    })
    .await?
}

/// "Undo that": the windows as they stood before the order (`left`: as it left them). How many
/// went back.
pub async fn put_back(was: Vec<Stands>, left: Vec<Stands>) -> Result<usize, String> {
    off_the_window(move || {
        let now = standing();
        let back = to_put_back(&was, &left, &now);
        if back.is_empty() {
            return Err("the windows were moved since, and stay where they are".to_string());
        }
        // (One the order took out of its full screen fills it again, on the monitor it filled.)
        let (fills, others): (Vec<Stands>, Vec<Stands>) = back.iter().cloned().partition(|w| w.fullscreen && left.iter().any(|n| n.id == w.id && !n.fullscreen && !n.minimised));
        arrange(&others);
        let monitors = crate::monitors::recent();
        for w in &fills {
            if let Some(there) = w.on(&monitors).and_then(|n| monitors.get(n - 1)) {
                let _ = go_to(&w.id, there);
            }
            #[cfg(windows)]
            crate::winctl::fill_screen(w.id);
            #[cfg(not(windows))]
            let _ = crate::plasma::set_state(&w.id, crate::plasma::state::FULLSCREEN, true);
        }
        #[cfg(not(windows))]
        if let Some(front) = was.iter().find(|w| w.active && left.iter().find(|w| w.active).map(|w| &w.id) == now.iter().find(|w| w.active).map(|w| &w.id)) {
            let _ = crate::plasma::set_state(&front.id, crate::plasma::state::ACTIVE, true);
        }
        Ok(back.len())
    })
    .await?
}

/// "Swap Discord and the browser": each takes the other's place. (None: the two topmost.)
pub async fn trade(names: Option<(String, String)>) -> Result<(), String> {
    let gone = || "Those two windows are not both open, Sir.".to_string();
    off_the_window(move || {
        let now = standing();
        let (one, other) = match names {
            Some((one, other)) => {
                let find = |name: &str| windows_of(name).ok()?.iter().find_map(|id| now.iter().find(|w| w.id == *id)).cloned();
                (find(&one), find(&other))
            }
            None => {
                let mut up = now.iter().filter(|w| !w.minimised && !w.fullscreen).cloned();
                (up.next(), up.next())
            }
        };
        let (one, other) = one.zip(other).filter(|(one, other)| one.id != other.id).ok_or_else(gone)?;
        arrange(&[Stands { id: one.id.clone(), ..other.clone() }, Stands { id: other.id, ..one }]);
        Ok(())
    })
    .await?
}

/// Every window goes to the monitor `to` names for the one it stands on (numbers from 1; None:
/// it stays): "move everything to the left monitor", "swap my monitors". What fills its screen
/// stays. How many went.
pub async fn resettle(monitors: Vec<Monitor>, to: impl Fn(usize) -> Option<usize> + Send + 'static) -> Result<usize, String> {
    off_the_window(move || {
        // (The lowest first: on Windows each comes to the top as it arrives.)
        let now = standing();
        let gone = now.iter().rev().filter(|w| !w.minimised && !w.fullscreen).filter(|w| {
            w.on(&monitors).and_then(|on| to(on).filter(|n| *n != on)).and_then(|n| monitors.get(n - 1)).is_some_and(|there| go_to(&w.id, there).is_ok())
        });
        gone.count()
    })
    .await
}

/// Runs what touches other programs' windows away from the thread that asks.
#[cfg(windows)]
pub async fn off_the_window<R: Send + 'static>(job: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
    crate::win32::call(job).await
}

#[cfg(not(windows))]
pub async fn off_the_window<R: Send + 'static>(job: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
    tokio::task::spawn_blocking(job).await.map_err(|e| e.to_string())
}

/// The windows of the program called that, those on the screen first ("it": the one in front).
pub(crate) fn windows_of(name: &str) -> Result<Vec<Handle>, String> {
    use crate::winctl::WindowTarget;
    let target = if crate::focus::is_pronoun(name) { WindowTarget::Active } else { WindowTarget::Named(name.to_string()) };
    #[cfg(windows)]
    return Ok(crate::winctl::find_windows(&target)?.into_iter().map(|w| w.hwnd).collect());
    #[cfg(not(windows))]
    return crate::winctl::kde_windows(&target).map(|mut all| {
        all.sort_by_key(|w| w.is(crate::plasma::state::MINIMIZED));
        all.into_iter().map(|w| w.uuid).collect()
    });
}

#[cfg(windows)]
fn go_to(id: &Handle, there: &Monitor) -> Result<(), String> {
    crate::win32::move_to_display(*id, &crate::win32::DisplayInfo { rect: there.rect, work: there.work, primary: there.primary, device: there.name.clone() })
}

#[cfg(not(windows))]
fn go_to(id: &Handle, there: &Monitor) -> Result<(), String> {
    crate::plasma::send_to_output(id, &there.name)
}

/// Each window as `places` says it stands.
#[cfg(windows)]
fn arrange(places: &[Stands]) {
    use crate::win32::{set_window_rect, show_window, WindowCmd};
    for to in places {
        show_window(to.id, if to.minimised { WindowCmd::Minimize } else { WindowCmd::Restore });
        if !to.minimised {
            let [l, t, r, b] = to.rect;
            let _ = set_window_rect(to.id, [l, t, r - l, b - t]);
            if to.maximised {
                show_window(to.id, WindowCmd::Maximize);
            }
        }
    }
}

#[cfg(not(windows))]
fn arrange(places: &[Stands]) {
    for to in places {
        let _ = crate::plasma::set_state(&to.id, crate::plasma::state::MINIMIZED, to.minimised);
    }
    // (One that goes back into the taskbar comes up at its old place later, if it has left it.)
    let now = standing();
    let left = |to: &Stands| now.iter().any(|w| w.id == to.id && w.rect != to.rect);
    glide(places.iter().filter(|to| !to.fullscreen && (!to.minimised || left(to))).map(|Stands { id, rect: [l, t, r, b], maximised, .. }| serde_json::json!({ "id": id, "x": l, "y": t, "w": r - l, "h": b - t, "max": maximised })).collect());
}

/// Moves a window a little or gives it another size, as `how` says; it stays on its monitor.
pub fn reshape(id: Handle, how: crate::winctl::WindowAction) -> Result<(), String> {
    let monitors = crate::monitors::list();
    let stands = standing().into_iter().find(|window| window.id == id).ok_or("I can't see where that window stands, Sir.")?;
    let on = stands.on(&monitors).and_then(|n| monitors.iter().find(|monitor| monitor.index == n)).ok_or("That window stands on none of your monitors, Sir.")?;
    let [l, t, r, b] = crate::window_shape::reshaped(stands.rect, on.work, how);
    #[cfg(windows)]
    put(id, stands.rect, [l, t, r, b]);
    #[cfg(not(windows))]
    glide(vec![serde_json::json!({ "id": id, "x": l, "y": t, "w": r - l, "h": b - t, "max": false })]);
    Ok(())
}

/// Has one window glide to the place Sir chose for it (`room_that`).
pub fn put(who: Handle, rect: [i32; 4], to: [i32; 4]) {
    send(&[(Window { who: Who::Other(who), rect, maximised: false, minimised: false, fullscreen: false, active: false }, Some(to))]);
}

/// Sends each other program's window of `moves` (as it stands now) to its new place, gliding;
/// None: minimised. One that is minimised and has a place to go comes up there.
#[cfg(not(windows))]
fn send(moves: &[(Window, Option<[i32; 4]>)]) {
    use crate::plasma::{active, set_state, state};
    let mut glides = Vec::new();
    for (window, to) in moves {
        let Who::Other(id) = &window.who else { continue };
        if to.is_none() || window.minimised {
            let _ = set_state(id, state::MINIMIZED, to.is_none());
            if to.is_some() && active().is_some_and(|front| give_focus_back(window, &front)) {
                let _ = set_state(id, state::ACTIVE, true);
            }
        }
        if let Some([l, t, r, b]) = to {
            glides.push(serde_json::json!({ "id": id, "x": l, "y": t, "w": r - l, "h": b - t }));
        }
    }
    glide(glides);
}

/// Has KWin carry out `glides` (see `script`), and waits until they are there.
#[cfg(not(windows))]
fn glide(glides: Vec<serde_json::Value>) {
    if glides.is_empty() {
        return;
    }
    // (In Sir's own runtime folder: what KWin runs is nobody else's to write.)
    let sent = std::env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| "no runtime folder".to_string()).and_then(|dir| {
        let file = std::path::Path::new(&dir).join("jai-aside.js");
        std::fs::write(&file, script(&serde_json::json!(glides))).map_err(|e| e.to_string())?;
        crate::kde::kwin_script(SCRIPT, &file)
    });
    if let Err(e) = sent {
        tracing::warn!("[HUD] KWin did not move the windows ({e})");
    }
    std::thread::sleep(GLIDE + Duration::from_millis(120));
    crate::kde::kwin_unload(SCRIPT);
}

#[cfg(not(windows))]
const SCRIPT: &str = "jai-aside";

/// KWin's script: the windows in `glides` (`id`, `x`, `y`, `w`, `h`) glide there as his own do
/// (`own_windows::between`). Wayland lets only KWin place a window, and a maximised one stays
/// maximised this way, unless `max` says whether it is to be. (KWin's own format.)
#[cfg(not(windows))]
fn script(glides: &serde_json::Value) -> String {
    format!(
        r#"// J.A.I.: the windows in the way of what he shows step aside, or go back.
const going = [];
for (const to of {glides}) {{
  const window = workspace.windowList().find((w) => String(w.internalId) === to.id);
  if (window) {{
    if (to.max !== undefined && window.tile) window.tile = null;
    if (to.max === false && window.maximizeMode) window.setMaximize(false, false);
    const at = window.frameGeometry;
    going.push({{ window, to, x: at.x, y: at.y, w: at.width, h: at.height }});
  }}
}}
const began = Date.now();
const timer = new QTimer();
timer.interval = 8;
timer.timeout.connect(() => {{
  const t = Math.min(1, (Date.now() - began) / {glide}), s = 1 - Math.pow(1 - t, 3);
  if (t === 1) timer.stop();
  for (const {{ window, to, x, y, w, h }} of going) {{
    try {{
      // (Its new size only as it arrives: a program draws itself anew for each.)
      const size = t < 1 ? {{ w, h }} : to;
      window.frameGeometry = {{ x: Math.round(x + (to.x - x) * s), y: Math.round(y + (to.y - y) * s), width: size.w, height: size.h }};
      // (What a panel leaves of that monitor only KWin knows.)
      if (t === 1 && window.maximizeMode === 3) window.frameGeometry = workspace.clientArea(KWin.MaximizeArea, window);
      if (t === 1 && to.max && window.maximizeMode !== 3) window.setMaximize(true, true);
    }} catch (closed) {{}}
  }}
}});
timer.start();
"#,
        glide = GLIDE.as_millis()
    )
}

#[cfg(windows)]
fn send(moves: &[(Window, Option<[i32; 4]>)]) {
    use crate::win32::{self, WindowCmd};
    for (window, to) in moves {
        let Who::Other(hwnd) = window.who else { continue };
        match to {
            None => win32::show_window(hwnd, WindowCmd::Minimize),
            Some(_) if window.minimised => win32::show_window(hwnd, WindowCmd::Restore),
            // (Windows moves a maximised window only restored, and brings it to the front: the
            // window Sir works in gets the keyboard back.)
            Some([l, t, r, b]) if window.maximised => {
                let monitors = crate::monitors::recent();
                let Some(on) = monitors.iter().find(|m| m.contains((l + r) / 2, (t + b) / 2)) else { continue };
                let before = win32::foreground();
                let _ = win32::move_to_display(hwnd, &win32::DisplayInfo { rect: on.rect, work: on.work, primary: on.primary, device: on.name.clone() });
                if before != hwnd {
                    win32::focus(before);
                }
            }
            Some(to) => crate::own_windows::glide(hwnd, xywh(px(window.rect)), xywh(px(*to))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(index: usize, rect: [i32; 4]) -> Monitor {
        Monitor { index, name: format!("DP-{index}"), rect, work: [rect[0], rect[1], rect[2], rect[3] - 44], primary: index == 1 }
    }

    /// Two wide monitors side by side and an upright one left of them.
    fn desk() -> Vec<Monitor> {
        vec![monitor(1, [1080, 187, 3640, 1627]), monitor(2, [3640, 187, 6200, 1627]), monitor(3, [0, 0, 1080, 1920])]
    }

    fn window(id: &str, rect: [i32; 4]) -> Window {
        #[cfg(windows)]
        let id = id.bytes().map(isize::from).sum();
        #[cfg(not(windows))]
        let id = id.to_string();
        Window { who: Who::Other(id), rect, maximised: false, minimised: false, fullscreen: false, active: false }
    }

    fn room(title: &str, rect: [i32; 4], new: bool) -> Room {
        Room { title: title.into(), rect, since: Instant::now(), seen: true, new, reveal_brain: title == CORE }
    }

    const BRAIN: [i32; 4] = [1512, 250, 3208, 1580];

    fn for_brain(windows: &[Window], monitors: &[Monitor]) -> Vec<Away> {
        plan(&[room(CORE, BRAIN, true)], &[], windows, monitors)
    }

    /// "Undo that" puts back what the order moved, and nothing Sir has moved since.
    #[test]
    fn only_what_the_order_moved_goes_back() {
        let stands = |id: &str, rect: [i32; 4], minimised: bool, fullscreen: bool| {
            let Window { who: Who::Other(id), .. } = window(id, rect) else { unreachable!() };
            Stands { id, rect, maximised: false, minimised, fullscreen, active: false }
        };
        let (here, there) = ([100, 100, 900, 700], [2000, 100, 2800, 700]);
        let was = [stands("chat", here, false, false), stands("editor", there, false, false), stands("game", here, false, true), stands("notes", here, false, false)];
        // "Minimise everything except the notes": the chat, the editor and the game went.
        let left = [stands("chat", here, true, false), stands("editor", there, true, false), stands("game", here, true, true), stands("notes", [101, 100, 901, 700], false, false)];
        let ids = |all: Vec<Stands>| all.into_iter().map(|w| w.id).collect::<Vec<_>>();
        let of = |at: &[usize]| at.iter().map(|i| was[*i].id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(to_put_back(&was, &left, &left)), of(&[0, 1, 2]));
        // Since then Sir brought the chat up himself, moved his notes, and closed the editor.
        let now = [stands("chat", there, false, false), stands("game", here, true, true), stands("notes", there, false, false)];
        assert_eq!(ids(to_put_back(&was, &left, &now)), of(&[2]));
        // The order changed nothing: nothing goes back, whatever he moved.
        assert_eq!(ids(to_put_back(&was, &was, &now)), of(&[]));
        // A minimised game comes back though Windows says it fills no screen any more; one that
        // was tiled out of its full screen goes back to it.
        let away = [stands("chat", here, false, false), stands("game", here, true, false)];
        assert_eq!(ids(to_put_back(&was, &away, &away)), of(&[2]));
        let window = [stands("chat", here, false, false), stands("game", here, false, false)];
        assert_eq!(ids(changed(&was, &window)), of(&[2]));
        assert!(switched(&was, &window).is_some() && switched(&was, &window) == switched(&window, &was));
        assert_eq!((switched(&was, &away), switched(&was, &was)), (None, None));
    }

    /// Sir, 2026-12-14: "Moving them to the side is better". A window that fits beside his brain
    /// goes there at its own size; one that does not keeps its size on another monitor; what
    /// stands beside it already, or on another monitor, is left where it is.
    #[test]
    fn what_stands_before_his_brain_goes_to_the_side_or_to_another_monitor() {
        let desk = desk();
        let (chat, editor) = (window("chat", [1800, 400, 2180, 1100]), window("editor", [1400, 300, 2800, 1300]));
        let (notes, player) = (window("notes", [1090, 300, 1500, 900]), window("player", [4000, 400, 5000, 1000]));
        let moves = for_brain(&[chat.clone(), editor.clone(), notes, player], &desk);
        assert_eq!(moves.iter().map(|m| &m.window).collect::<Vec<_>>(), [&chat, &editor], "only those in its way move");
        for (m, on) in moves.iter().zip([&desk[0], &desk[1]]) {
            let (from, put) = (m.window.rect, m.put.expect("a spot"));
            assert!(!meets(put, BRAIN), "{put:?} is on his brain");
            assert!(px(on.work).contains_rect(px(put)), "{put:?} is not on {}", on.name);
            assert_eq!((put[2] - put[0], put[3] - put[1]), (from[2] - from[0], from[3] - from[1]), "at its own size");
        }
        // Two halves of the screen are the two halves of the other wide monitor.
        let halves = |m: &Monitor| { let [l, t, r, b] = m.work; [[l, t, (l + r) / 2, b], [(l + r) / 2, t, r, b]] };
        let [left, right] = halves(&desk[0]);
        assert_eq!(for_brain(&[window("left", left), window("right", right)], &desk).iter().filter_map(|m| m.put).collect::<Vec<_>>(), halves(&desk[1]));
        // A maximised one fills the other wide monitor, not the upright one that is nearer.
        let browser = Window { maximised: true, ..window("browser", desk[0].work) };
        assert_eq!(for_brain(std::slice::from_ref(&browser), &desk)[0].put, Some(desk[1].work));
        // A film fills that one: nothing is put over it.
        let film = Window { fullscreen: true, ..window("film", desk[1].rect) };
        assert_eq!(for_brain(&[browser.clone(), film], &desk)[0].put, Some(desk[2].work));
        // One monitor alone: what does not fit beside it is minimised.
        assert_eq!(for_brain(&[browser], &desk[..1])[0].put, None);
        // A game over the whole screen is never touched, whether it calls itself fullscreen or not.
        for game in [Window { fullscreen: true, ..window("game", desk[0].rect) }, window("game", desk[0].rect)] {
            assert!(for_brain(&[game, window("chat", [1800, 400, 2180, 1100])], &desk).is_empty());
        }
    }

    /// What he shows beside something else he shows: the windows keep off both, and off each
    /// other and his own windows while there is room for that.
    #[test]
    fn windows_that_step_aside_do_not_pile_up_while_there_is_room() {
        let desk = desk();
        let (mixer, radar, his) = ([2000, 500, 2700, 1100], [1100, 200, 1500, 700], [3200, 200, 3620, 700]);
        let windows = [window("one", [2100, 600, 2600, 900]), window("two", [2150, 650, 2650, 950]), window("three", [2050, 520, 2450, 1000])];
        let moves = plan(&[room("Radar", radar, false), room("Mixer", mixer, true)], &[his], &windows, &desk);
        let put: Vec<[i32; 4]> = moves.iter().filter_map(|m| m.put).collect();
        assert_eq!(put.len(), 3);
        for (i, a) in put.iter().enumerate() {
            assert!([mixer, radar, his].iter().chain(&put[i + 1..]).all(|b| !meets(*a, *b)), "{a:?} of {put:?}");
        }
        // Even when every display has a window on it, a maximised app stays put.
        let (left, right) = (room("Radar", [100, 100, 900, 900], false), room("Changes", [4000, 400, 4600, 1000], false));
        let browser = Window { maximised: true, ..window("browser", desk[0].work) };
        assert!(plan(&[left, right, room("Mixer", mixer, true)], &[], &[browser], &desk).is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn closing_the_brain_hands_the_keyboard_back_unless_sir_switched_apps() {
        let mut app = window("editor", BRAIN);
        app.active = true;
        app.minimised = true;
        let mut front = crate::plasma::Window::default();
        front.pid = std::process::id();
        front.state = crate::plasma::state::KEEP_BELOW;
        assert!(give_focus_back(&app, &front));
        assert!(!give_focus_back(&Window { active: false, ..app.clone() }, &front));
        assert!(!give_focus_back(&Window { minimised: false, ..app.clone() }, &front));
        front.state = 0;
        assert!(!give_focus_back(&app, &front), "one of his views is in front");
        front.pid += 1;
        front.state = crate::plasma::state::KEEP_BELOW;
        assert!(!give_focus_back(&app, &front), "another desktop took focus");
    }

    #[test]
    fn a_maximised_app_only_stays_aside_for_an_explicit_brain_request() {
        let desk = desk();
        let app = Window { maximised: true, ..window("editor", desk[0].work) };
        let core = Room { reveal_brain: false, ..room(CORE, BRAIN, true) };
        assert!(plan(&[core], &[], std::slice::from_ref(&app), &desk).is_empty());
        let mut away = for_brain(&[app], &desk);
        assert_eq!(away.len(), 1);
        let mixer = room("Mixer", BRAIN, true);
        assert!(free_again(&[room(CORE, BRAIN, false), mixer.clone()], &mut away).is_empty());
        assert_eq!(free_again(&[mixer], &mut away).len(), 1);
    }

    #[test]
    fn new_windows_open_over_maximised_apps_and_only_the_desktop_view_can_move_them() {
        let desk = desk();
        let browser = Window { maximised: true, ..window("browser", desk[0].work) };
        let app = std::slice::from_ref(&browser);
        for monitors in [&desk[..1], &desk[..]] {
            let mixer = room("Mixer", BRAIN, true);
            assert!(plan(&[mixer.clone(), room(CORE, BRAIN, false)], &[], app, monitors).is_empty());
            let moves = plan(&[mixer, room(CORE, BRAIN, true)], &[], app, monitors);
            assert_eq!(moves.len(), 1);
            assert_eq!(moves[0].of, CORE);
            assert_eq!(moves[0].put, monitors.get(1).map(|m| m.work));
        }
        let chat = window("chat", [1800, 400, 2180, 1100]);
        let moves = plan(&[room("Earth", BRAIN, true)], &[], &[chat.clone(), browser.clone()], &desk);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].window, chat);
        assert!(for_brain(&[Window { fullscreen: true, ..browser }], &desk).is_empty());
    }

    /// "All windows that werent moved should go back": to where each first stood, however often
    /// it was sent on, and not one that Sir has moved.
    #[test]
    fn a_window_goes_back_to_where_it_first_stood_unless_sir_moved_it() {
        let (home, left, right) = ([1800, 400, 2400, 1000], [1100, 400, 1700, 1000], [4000, 400, 4600, 1000]);
        let gone = |rect, of: &str, put| Away { window: window("chat", rect), since: Instant::now(), of: of.into(), put };
        let mut away = Vec::new();
        let column = room("System", home, false);
        note(&mut away, gone(home, CORE, Some(left)), &[]);
        // Aside already, it stands in the way of the next thing he shows.
        note(&mut away, gone(left.map(|v| v + 1), "Mixer", Some(right)), &[]);
        assert_eq!((away.len(), away[0].window.rect, away[0].of.as_str()), (1, home, CORE), "its first place, for the first thing");
        assert!(untouched(&away[0], &window("chat", right.map(|v| v - 1))));
        assert!(!untouched(&away[0], &window("chat", right.map(|v| v + 100))), "Sir moved it");
        assert!(!untouched(&away[0], &Window { maximised: true, ..window("chat", right) }), "or maximised it");
        // It waits for what it made way for, and for what has come to stand in its place since; what
        // it stood over before (his system column) is no reason to wait.
        let (core, mixer) = (room(CORE, BRAIN, false), room("Mixer", home, false));
        assert!(free_again(&[column.clone(), core], &mut away).is_empty());
        assert!(free_again(&[column.clone(), mixer], &mut away).is_empty());
        assert_eq!(away[0].of, "Mixer");
        assert_eq!(free_again(&[column], &mut away).len(), 1);
        assert!(away.is_empty());
        // Moved by Sir and then in the way again, its new place is its home.
        note(&mut away, gone(home, CORE, Some(left)), &[]);
        note(&mut away, gone(right, "Mixer", Some(left)), &[]);
        assert_eq!((away.len(), away[0].window.rect, away[0].of.as_str()), (1, right, "Mixer"));
        // One of his own that is still gliding aside has not been moved by Sir.
        let his = |rect, put| Away { window: Window::his(7, rect), since: Instant::now(), of: CORE.into(), put: Some(put) };
        let mut away = vec![his(home, left)];
        note(&mut away, his([1300, 400, 1900, 1000], right), &[7]);
        assert_eq!((away[0].window.rect, away[0].put), (home, Some(right)));
        // One he minimised comes back only while it still is.
        let small = gone(BRAIN, CORE, None);
        assert!(untouched(&small, &Window { minimised: true, ..window("chat", BRAIN) }));
        assert!(!untouched(&small, &window("chat", BRAIN)), "Sir has it up again");
    }
}
