//! "Close that", "put that over there": the window Sir's finger points at as he says so. The way
//! his hand sends the pointer is kept for a few seconds: "that" is where it rested at the word,
//! "there" where it rests at the end. "Copy that", "translate that" and "what's that?" are about
//! what stands there (`room_reads`).
use super::lock;
use crate::pattern::{re, Regex};
use crate::winctl::{self, WindowAction, WindowTarget};
use crate::{focus, monitors};
use eframe::egui::Vec2;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub(super) use screen::{hide, in_use, panes, pointer};

type Trail = VecDeque<(Instant, Vec2)>;

/// Where the pointer stood after each way the hand sent it, from a start of its own (points).
static TRAIL: Mutex<Trail> = Mutex::new(VecDeque::new());
/// Where that start is on the desktop, and the monitors: a pointer sent past them stays at their
/// edge, and so does the trail.
static START: Mutex<Option<(Vec2, Vec<[i32; 4]>)>> = Mutex::new(None);
/// When the last thing he heard began and ended.
static HEARD: Mutex<Option<(Instant, Instant)>> = Mutex::new(None);
/// A long sentence, and the moment until it is understood.
const KEPT: Duration = Duration::from_secs(12);
/// The finger rests while the pointer stays this near ...
const NEAR: f32 = 90.;
/// ... for this long.
const RESTS: Duration = Duration::from_millis(250);
/// Where a sentence says "that" ("Jay, put that over there"), how late a finger may be, and how
/// long before the sentence it may have left "that".
const THAT: f32 = 0.45;
const LATE: Duration = Duration::from_millis(300);
const EARLY: Duration = Duration::from_secs(2);

/// The hand begins to push the pointer about: where is it now?
pub(super) fn begins() {
    *lock(&START) = None;
    std::thread::spawn(|| {
        let Ok(at) = screen::pointer() else { return };
        let monitors = super::grip::screens().iter().map(|m| m.rect).collect();
        let gone = lock(&TRAIL).back().map_or(Vec2::ZERO, |(_, at)| *at);
        *lock(&START) = Some((at - gone, monitors));
    });
}

/// Where a pointer comes to be that is sent to `at`: there, else at the edge nearest to it.
fn held(at: Vec2, monitors: &[[i32; 4]]) -> Vec2 {
    let on = |[l, t, r, b]: &[i32; 4]| at.clamp(Vec2::new(*l as f32, *t as f32), Vec2::new((r - 1) as f32, (b - 1) as f32));
    monitors.iter().map(on).min_by(|a, b| (*a - at).length().total_cmp(&(*b - at).length())).unwrap_or(at)
}

/// So far the pointer keeps out of an outer corner of the desktop, and so long: KDE opens its
/// overview there, and a hand in passing does not ask for that. One that stays does.
const CORNER: f32 = 3.;
const STAYS: Duration = Duration::from_millis(700);

/// Where a pointer goes that the hand sends to `at`, `since` it stands in a corner.
fn aside(at: Vec2, monitors: &[[i32; 4]], since: &mut Option<Instant>, now: Instant) -> Vec2 {
    let on = |at: Vec2| monitors.iter().any(|[l, t, r, b]| (*l as f32..*r as f32).contains(&at.x) && (*t as f32..*b as f32).contains(&at.y));
    // (The way out: away from the side where the desktop ends.)
    let out = |way: Vec2| [way, -way].into_iter().find(|way| !on(at - *way * CORNER));
    let (Some(x), Some(y)) = (out(Vec2::X), out(Vec2::Y)) else {
        *since = None;
        return at;
    };
    if now.duration_since(*since.get_or_insert(now)) < STAYS { at + (x + y) * CORNER } else { at }
}

/// Since when the hand holds the pointer in a corner.
static CORNERED: Mutex<Option<Instant>> = Mutex::new(None);

/// The place on the desktop the hand sends the pointer to, but for a corner in passing.
pub(super) fn beside_the_corner(at: Vec2) -> Vec2 {
    let monitors: Vec<[i32; 4]> = super::grip::screens().iter().map(|m| m.rect).collect();
    aside(at, &monitors, &mut lock(&CORNERED), Instant::now())
}

/// The hand sends the pointer so far on, and so far it goes. (None: to a new place, so where it
/// was is of no use.)
pub(super) fn went(by: Option<Vec2>) -> Vec2 {
    let (mut trail, now) = (lock(&TRAIL), Instant::now());
    if by.is_none() {
        trail.clear();
        *lock(&START) = None;
    }
    let was = trail.back().map_or(Vec2::ZERO, |(_, at)| *at);
    let mut by = by.unwrap_or_default();
    let mut at = was + by;
    if let Some((start, monitors)) = lock(&START).as_ref() {
        let stands = held(*start + at, monitors);
        let aside = aside(stands, monitors, &mut lock(&CORNERED), now);
        at = aside - *start;
        if aside != stands {
            by = at - was;
        }
    }
    trail.push_back((now, at));
    while trail.get(1).is_some_and(|(then, _)| now.duration_since(*then) > KEPT) {
        trail.pop_front();
    }
    by
}

/// Where the pointer stands, as far as the hand has sent it.
pub(super) fn here() -> Option<Vec2> {
    let gone = lock(&TRAIL).back().map(|(_, at)| *at)?;
    lock(&START).as_ref().map(|(start, _)| *start + gone)
}

/// The hand took hold again: where its finger pointed before is over.
pub(super) fn forget() {
    lock(&TRAIL).clear();
}

/// Somebody spoke from `began` to `ended`.
pub fn heard(began: Instant, ended: Instant) {
    *lock(&HEARD) = Some((began, ended));
}

/// His finger points at the screen, or did until just now.
pub fn pointing() -> bool {
    lock(&TRAIL).back().is_some_and(|(last, _)| super::remote::HELD.load(Ordering::Acquire) || last.elapsed() < Duration::from_secs(4))
}

/// Where his finger rested as he spoke, seen from the pointer: at "that", and at the end if that
/// was somewhere else. (Typed orders have no sentence: where he points now.)
fn meant() -> (Vec2, Option<Vec2>) {
    let now = Instant::now();
    let heard = lock(&HEARD).filter(|(_, ended)| ended.elapsed() < Duration::from_secs(10)).unwrap_or((now - Duration::from_secs(2), now));
    places(&lock(&TRAIL), heard)
}

/// The place on the screen he points at, if he does. Blocking.
pub(super) fn pointed() -> Option<Vec2> {
    let (that, end) = pointing().then(meant)?;
    Some(screen::pointer().ok()? + end.unwrap_or(that))
}

struct Rest {
    since: Instant,
    until: Instant,
    from: Vec2,
    /// Where it stood on the whole, seen from where the pointer is now.
    at: Vec2,
}

/// Where the finger rested between two moments, first to last.
fn rests(trail: &Trail, began: Instant, ended: Instant) -> Vec<Rest> {
    let Some(&(_, now)) = trail.back() else { return Vec::new() };
    let mut rests: Vec<Rest> = Vec::new();
    for (i, &(since, at)) in trail.iter().enumerate() {
        let until = trail.get(i + 1).map_or(ended.max(since + RESTS), |(next, _)| *next);
        match rests.last_mut().filter(|rest| (rest.from - at).length() < NEAR) {
            // (How it came and how it left hardly count beside how long it stood.)
            Some(rest) => {
                rest.at += (at - now - rest.at) * (until - since).div_duration_f32((until - rest.since).max(Duration::from_millis(1)));
                rest.until = until;
            }
            None => rests.push(Rest { since, until, from: at, at: at - now }),
        }
    }
    rests.retain(|rest| rest.until.duration_since(rest.since) >= RESTS && rest.since <= ended && rest.until + EARLY >= began);
    // (Two so near each other are one: the finger settles.)
    rests.dedup_by(|next, rest| {
        let same = (next.at - rest.at).length() < 2.5 * NEAR;
        if same {
            (rest.until, rest.at) = (next.until, next.at);
        }
        same
    });
    rests
}

/// Where he pointed at "that", and at the end of the sentence if that was somewhere else.
fn places(trail: &Trail, (began, ended): (Instant, Instant)) -> (Vec2, Option<Vec2>) {
    let rests = rests(trail, began, ended + LATE);
    let Some(last) = rests.len().checked_sub(1) else { return (Vec2::ZERO, None) };
    let word = began + ended.duration_since(began).mul_f32(THAT);
    // (Who is there already as he says "that" pointed at it before.)
    let that = rests.iter().position(|rest| rest.until >= word).unwrap_or(last).min(last.saturating_sub(1));
    (rests[that].at, (that < last).then(|| rests[last].at))
}

/// What is to happen to the window.
#[derive(Debug, Clone, PartialEq)]
enum Deed {
    Act(WindowAction),
    /// Onto this monitor.
    Monitor(Value),
    /// To where he points in the end.
    There,
}

/// "Put that over there" and "close that" while his finger points, and "bring Discord over here".
pub fn command(text: &str) -> Option<(&'static str, Value)> {
    let said = crate::intents::normalize_phrase(text);
    let placed = there(&said);
    if pointing() {
        return placed.or_else(|| to_that(&said)).or_else(|| words_there(&said));
    }
    // (No finger: "here" is the monitor he works on, and "over there" is told that it is nowhere.
    // "Put that there" pastes.)
    static CLEAR: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:over there|right there|da hin|dahin|dorthin|da rüber|nach da|da drüben|dort drüben)\b"));
    placed.filter(|(_, args)| if args["target_monitor"] == "here" { args["app_or_window_name"] != "that" } else { CLEAR.is_match(&said) })
}

fn there(s: &str) -> Option<(&'static str, Value)> {
    static THERE: LazyLock<Regex> = LazyLock::new(|| {
        re(concat!(
            r"^(?:jay |jai |please |bitte |now |jetzt |and |und |okay |ok )*(?:",
            r"(?:put|move|bring|drag|send|throw|place|set|stick|drop|pull|push|shift|take|get) (?:the |my )?(.{2,30}?)(?: right| straight| back| up| down| over)* (?:there|(here))",
            r"|(?:stelle?|lege?|schiebe?|packe?|tu|setze?|verschiebe?|bewege?|bringe?|hole?|ziehe?|wirf|mache?|hänge?) (?:den |die |das )?(.{2,30}?)(?: mal| bitte| jetzt| doch| genau)*",
            r"(?:(?: nach)?(?: da| dort| drüben| rüber| hin| dahin| dorthin| hinüber| darüber){1,3}|(?: hier| her| rüber| hierhin| hierher){1,3}())",
            r")(?: please| bitte| now| jetzt)*$"
        ))
    });
    let c = THERE.captures(s)?;
    let what = c.get(1).or_else(|| c.get(3))?.as_str();
    // ("Stell das da hin", "leg das hier hin": the article is the window, and the rest the place.)
    const THAT_ONE: [&str; 11] = ["that thing", "this thing", "thing", "den", "die", "da", "dort", "hier", "fenster", "programm", "ding"];
    let window = if focus::is_pronoun(what) || THAT_ONE.contains(&what) { "that" } else { what };
    let place = if what == "hier" || c.get(2).or_else(|| c.get(4)).is_some() { "here" } else { "there" };
    Some(("move_window_to_monitor", json!({ "app_or_window_name": window, "target_monitor": place })))
}

/// "Close that", "hide this", "mach das groß": what else reads as an order only while he points.
fn to_that(s: &str) -> Option<(&'static str, Value)> {
    static DEEDS: LazyLock<[(Regex, &str); 6]> = LazyLock::new(|| {
        [
            (r"(?:close|shut|get rid of) THAT|(?:schließe?|schliesse?) THAT|mache? THAT (?:zu|weg)", "close"),
            (r"(?:hide|put away|verstecke?|minimiere?) THAT|put THAT away", "minimize"),
            (r"make THAT (?:big|huge)|(?:maximiere?) THAT|mache? THAT (?:groß|gross)", "maximize"),
            (r"make THAT (?:a bit |a little |even )?(?:bigger|larger)|mache? THAT (?:etwas |ein bisschen |noch )?(?:größer|groesser)", "bigger"),
            (r"make THAT (?:a bit |a little |even )?smaller|mache? THAT (?:etwas |ein bisschen |noch )?kleiner", "smaller"),
            (r"bring THAT (?:to the front|forward)|hole? THAT nach vorne", "focus"),
        ]
        .map(|(said, deed)| {
            let that = r"(?:that|this|it|das|dies|es|den|die|dieses|diese|diesen)(?: da)?(?: one| thing| window| app| program| fenster| programm| ding)?";
            (re(&format!("^(?:jay |jai |please |bitte |now |jetzt |and |und |okay |ok )*(?:{})(?: please| bitte| now| jetzt)*$", said.replace("THAT", that))), deed)
        })
    });
    match DEEDS.iter().find(|(said, _)| said.is_match(s))?.1 {
        "close" => Some(("close_native_window", json!({ "id": "last" }))),
        deed => Some(("window_management", json!({ "action": deed }))),
    }
}

/// "Copy that", "read that to me", "what's that?" of what stands where he points.
fn words_there(s: &str) -> Option<(&'static str, Value)> {
    static COPY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:jay |jai |please |bitte |now |jetzt |and |und |okay |ok )*(?:copy (?:that|this|it)(?: text| down)?|(?:kopiere?|kopier) (?:das|dies|den text)(?: da| hier)?)(?: please| bitte| now| jetzt)*$"));
    if COPY.is_match(s) {
        return Some(("inspect_screen_or_selection", json!({ "mode": "copy_that" })));
    }
    if super::words::reads_out(s) {
        return Some(("read_aloud", json!({ "action": "start", "from": "selection" })));
    }
    super::words::points_out(s).then(|| (super::TOOL, json!({ "action": "on_screen" })))
}

/// "Translate that", "was heißt das?" as they are said of a text he has marked: "translate this".
pub fn as_marked(said: &str) -> String {
    let words: Vec<&str> = said.split_whitespace().collect();
    let of_it = |i: usize| match words[i] {
        "that" => "this",
        "das" | "dies" if !matches!(words.get(i + 1), Some(&("hier" | "markierte"))) => "das hier",
        "da" if i > 0 && matches!(words[i - 1], "das" | "dies") => "",
        word => word,
    };
    (0..words.len()).map(of_it).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// What a call asks for of a window, and the window if it names one.
fn deed(tool: &str, args: &Value) -> Option<(Deed, Option<String>)> {
    let named = |keys: &[&str]| keys.iter().find_map(|key| args[*key].as_str()).filter(|name| *name != "last" && !focus::is_pronoun(name)).map(str::to_string);
    let (deed, window) = match tool {
        "close_native_window" => (Deed::Act(WindowAction::Close), named(&["id", "window_id", "title"])),
        "close_application" => (Deed::Act(WindowAction::Close), named(&["app_name", "name", "app", "application"])),
        "window_management" => (Deed::Act(args["action"].as_str().and_then(WindowAction::parse).filter(|act| !act.is_global())?), named(&["target_window", "app_name", "window", "target"])),
        "move_window_to_monitor" => {
            let to = &args["target_monitor"];
            let place = to == "there" || to == "here";
            (if place { Deed::There } else { Deed::Monitor(to.clone()) }, named(&["app_or_window_name", "app_name", "window", "target_window", "name", "window_id"]))
        }
        _ => return None,
    };
    // (A window with a name needs his finger only for the place.)
    (window.is_none() || deed == Deed::There).then_some((deed, window))
}

/// The window a call means and the place, and whether they are two.
type Meant = (Found, Vec2, bool);
/// What his finger meant by the call at hand.
static MEANT: Mutex<Option<(Deed, Result<Meant, String>)>> = Mutex::new(None);

/// Whether a call is about the window his finger points at. (`at_his_finger` carries it out, or
/// says that there is none; meanwhile his finger may go where it likes.)
pub async fn points_at(tool: &str, args: &Value) -> bool {
    *lock(&MEANT) = None;
    let Some((deed, named)) = deed(tool, args) else { return false };
    let there = deed == Deed::There;
    if !pointing() {
        if there && args["target_monitor"] == "there" {
            *lock(&MEANT) = Some((deed, Err(if super::watching() { "I don't see your finger, Sir." } else { super::OFF }.into())));
        }
        return false;
    }
    let found = tokio::task::spawn_blocking(move || {
        let (that, end) = meant();
        let (pointer, last) = (screen::pointer()?, end.unwrap_or(that));
        let window = match &named {
            Some(name) => screen::called(name)?,
            None => under(pointer + if there { that } else { last }).ok_or("There is no window where you pointed, Sir.")?,
        };
        Ok((window, pointer + last, end.is_some() || named.is_some()))
    });
    let found = found.await.map_err(|e| e.to_string()).and_then(|found| found);
    match &found {
        Ok((window, ..)) => tracing::info!("[camera] Sir's finger means '{}' ({deed:?})", window.title),
        Err(e) => tracing::info!("[camera] Sir's finger: {e} ({deed:?})"),
    }
    let is_there = found.is_ok();
    *lock(&MEANT) = Some((deed, found));
    is_there
}

/// Carries out what `points_at` found for this call.
pub async fn at_his_finger(tool: &str, args: &Value) -> Option<Result<String, String>> {
    let (deed, meant) = lock(&MEANT).take().filter(|(meant, _)| deed(tool, args).is_some_and(|(deed, _)| deed == *meant))?;
    let (window, place, moved) = match meant {
        Ok(meant) => meant,
        Err(e) => return Some(Err(e)),
    };
    let target = WindowTarget::Handle { id: window.handle, title: window.title.clone(), process: window.program.clone() };
    Some(match deed {
        Deed::Act(action) => winctl::manage(action, target).await,
        Deed::Monitor(monitor) => monitors::move_app(target, monitor).await,
        Deed::There if !moved => Err("You pointed at one place only, Sir.".into()),
        Deed::There => match super::grip::screens().into_iter().find(|m| m.contains(place.x as i32, place.y as i32)) {
            None => Err("There is no monitor where you pointed, Sir.".into()),
            // (One that fills its monitor fills the other one.)
            Some(on) if window.fills => monitors::move_app(target, json!(on.index)).await,
            Some(on) => tokio::task::spawn_blocking(move || {
                if window.his {
                    crate::own_windows::by_hand(&window.title);
                }
                screen::put(&window, about(place, window.rect, on.work));
                format!("Moved '{}' to Monitor {}.", window.title, on.index)
            })
            .await
            .map_err(|e| e.to_string()),
        },
    })
}

/// A window (left, top, right, bottom) with its middle at `at`, as far as there is room.
fn about(at: Vec2, [l, t, r, b]: [i32; 4], [left, top, right, bottom]: [i32; 4]) -> [i32; 4] {
    let (w, h) = ((r - l).min(right - left), (b - t).min(bottom - top));
    let (x, y) = ((at.x as i32 - w / 2).clamp(left, right - w), (at.y as i32 - h / 2).clamp(top, bottom - h));
    [x, y, x + w, y + h]
}

/// A window of the screen, anybody's.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Found {
    pub handle: isize,
    #[cfg(not(windows))]
    pub id: String,
    pub title: String,
    pub program: String,
    /// One of J.A.I.'s.
    pub his: bool,
    pub rect: [i32; 4],
    /// Maximised or in full screen.
    pub fills: bool,
    /// Nobody may move it (a game or a film in full screen).
    pub stays: bool,
}

/// Where the mouse pointer is, and the monitor it is on.
pub fn pointer_and_screen() -> Result<(Vec2, [i32; 4]), String> {
    let at = screen::pointer()?;
    let screens = super::grip::screens();
    let on = screens.iter().find(|m| m.contains(at.x as i32, at.y as i32)).or(screens.first()).ok_or("I can't see your monitors, Sir.")?;
    Ok((at, on.rect))
}

/// The topmost window there.
fn under(at: Vec2) -> Option<Found> {
    let there = |[l, t, r, b]: [i32; 4]| (l..r).contains(&(at.x as i32)) && (t..b).contains(&(at.y as i32));
    panes().into_iter().find(|w| there(w.rect))
}

#[cfg(not(windows))]
mod screen {
    use super::*;
    use crate::plasma::{self, state, Window};

    pub fn pointer() -> Result<Vec2, String> {
        crate::room_camera::grip::pointer()
    }

    fn found(w: Window) -> Found {
        let [x, y, width, height] = w.geometry;
        let stays = w.is(state::FULLSCREEN) || !w.is(state::MOVABLE);
        Found { handle: w.handle(), program: w.program(), his: w.pid == std::process::id(), rect: [x, y, x + width, y + height], fills: w.is(state::MAXIMIZED | state::FULLSCREEN), stays, title: w.title, id: w.uuid }
    }

    /// The windows on this desktop, the topmost first (never the desktop, a panel or one of his
    /// layers).
    pub fn panes() -> Vec<Found> {
        let here = plasma::desktop();
        plasma::windows().into_iter().filter(|w| !w.is(state::MINIMIZED | state::KEEP_BELOW | state::SKIP_TASKBAR) && !w.his_layer() && w.on_desktop(&here)).map(found).filter(|w| !w.his || !crate::own_windows::laid_over(&w.title)).collect()
    }

    /// The window in use.
    pub fn in_use() -> Option<Found> {
        plasma::active().filter(|w| !w.is(state::KEEP_BELOW)).map(found)
    }

    pub fn called(name: &str) -> Result<Found, String> {
        winctl::kde_windows(&WindowTarget::Named(name.to_string())).map(|mut all| found(all.remove(0)))
    }

    pub fn put(window: &Found, to: [i32; 4]) {
        let _ = plasma::set_state(&window.id, state::ACTIVE, true);
        crate::aside::put(window.id.clone(), window.rect, to);
    }

    /// Out of sight, or back.
    pub fn hide(window: &Found, hidden: bool) {
        let _ = plasma::set_state(&window.id, if hidden { state::MINIMIZED } else { state::ACTIVE }, true);
    }
}

#[cfg(windows)]
mod screen {
    use super::*;
    use crate::win32::{self, WindowInfo};

    pub fn pointer() -> Result<Vec2, String> {
        crate::win32_desktop::cursor().map(|(x, y)| Vec2::new(x as f32, y as f32)).ok_or_else(|| "Windows does not tell where the pointer is.".into())
    }

    fn found(w: WindowInfo) -> Option<Found> {
        let ([x, y, width, height], maximised, minimised) = win32::window_state(w.hwnd)?;
        let rect = [x, y, x + width, y + height];
        // (One that fills its monitor without being maximised is a game or a film.)
        let stays = !maximised && monitors::recent().iter().any(|m| m.rect == rect);
        (!minimised).then_some(Found { handle: w.hwnd, title: w.title, program: w.process, his: w.pid == std::process::id(), rect, fills: maximised, stays })
    }

    pub fn panes() -> Vec<Found> {
        win32::app_windows().into_iter().filter(|w| w.hwnd != crate::gui::hud_hwnd()).filter_map(found).filter(|w| !w.his || !crate::own_windows::laid_over(&w.title)).collect()
    }

    pub fn in_use() -> Option<Found> {
        let front = win32::foreground();
        panes().into_iter().find(|w| w.handle == front)
    }

    pub fn called(name: &str) -> Result<Found, String> {
        winctl::find_windows(&WindowTarget::Named(name.to_string()))?.into_iter().find_map(found).ok_or_else(|| format!("No open window matches '{name}'."))
    }

    pub fn put(window: &Found, to: [i32; 4]) {
        crate::aside::put(window.handle, window.rect, to);
        win32::focus(window.handle);
    }

    pub fn hide(window: &Found, hidden: bool) {
        win32::show_window(window.handle, if hidden { win32::WindowCmd::Minimize } else { win32::WindowCmd::Restore });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A finger's way: at which moment (ms) the pointer had gone where. It ends at `now`.
    fn trail(began: Instant, way: &[(u64, f32, f32)]) -> Trail {
        way.iter().map(|(ms, x, y)| (began + Duration::from_millis(*ms), Vec2::new(*x, *y))).collect()
    }

    /// From one place to another, step by step, as the pointer goes.
    fn goes(from: u64, to: u64, a: (f32, f32), b: (f32, f32)) -> Vec<(u64, f32, f32)> {
        (from..to).step_by(8).chain([to]).map(|ms| ((ms - from) as f32 / (to - from) as f32, ms)).map(|(k, ms)| (ms, a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)).collect()
    }

    #[test]
    fn that_and_there_are_where_the_finger_rested() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let near = |there: Vec2, x: f32, y: f32| (there - Vec2::new(x, y)).length() < 10.;
        // He points at a window, says "Jay, put that over there" from 1000 to 2400 and goes over
        // meanwhile, from 1700 to 2200; or a little later than his words, or before them.
        for (leaves, arrives) in [(1700, 2200), (2000, 2600), (1300, 1800), (600, 950)] {
            let mut way = vec![(0, 0., 0.), (100, 300., 200.)];
            way.extend(goes(leaves, arrives, (300., 200.), (1900., 700.)));
            let (that, there) = places(&trail(start, &way), (at(1000), at(2400)));
            assert!(near(that, -1600., -500.) && there.is_some_and(|there| near(there, 0., 0.)), "{leaves}: {that:?} {there:?}");
        }
        // One place only: he pointed at nothing else.
        assert_eq!(places(&trail(start, &[(500, 300., 200.)]), (at(1000), at(2400))), (Vec2::ZERO, None));
        // A finger that trembles rests all the same, and is where it ended.
        let mut way: Vec<_> = (0..200).map(|i| (i * 8, 300. + (i % 3) as f32 * 20., 200.)).collect();
        way.extend(goes(1700, 2100, (300., 200.), (-900., 200.)));
        let (that, there) = places(&trail(start, &way), (at(900), at(2300)));
        assert!((that.x - 1200.).abs() <= 40. && there.is_some_and(|there| near(there, 0., 0.)), "{that:?} {there:?}");
        // A finger that settles, first a little short of the place, is at one place there.
        let mut way = vec![(0, 0., 0.), (500, 300., 200.)];
        way.extend(goes(1300, 1700, (300., 200.), (1800., 700.)));
        way.push((2050, 1900., 700.));
        let (that, there) = places(&trail(start, &way), (at(1000), at(2400)));
        assert!(near(that, -1600., -500.) && there == Some(Vec2::ZERO), "{that:?} {there:?}");
        // On its way the whole time: where it is now.
        let (that, there) = places(&trail(start, &goes(0, 2400, (0., 0.), (6000., 0.))), (at(1000), at(2300)));
        assert!(near(that, 0., 0.) && there.is_none(), "{that:?} {there:?}");
        assert_eq!(places(&Trail::new(), (at(0), at(1))), (Vec2::ZERO, None));
    }

    #[test]
    fn a_pointer_sent_past_the_screens_stays_at_their_edge() {
        // A tall one, the main one and one that stands lower beside it.
        let desk = [[0, 0, 1080, 1920], [1080, 240, 3640, 1680], [3640, 300, 6200, 1740]];
        for (sent, comes) in [
            ((2000., 900.), (2000., 900.)),
            ((2000., -300.), (2000., 240.)),
            ((7000., 900.), (6199., 900.)),
            ((-50., 2500.), (0., 1919.)),
            ((3700., 280.), (3700., 300.)),
        ] {
            assert_eq!(held(sent.into(), &desk), Vec2::from(comes), "{sent:?}");
        }
        assert_eq!(held(Vec2::new(5., 5.), &[]), Vec2::new(5., 5.));
        // (Where the desktop ends on two sides KDE has its hot corners: a hand in passing is kept
        // out of them, one that stays there gets in.)
        for (sent, comes) in [((0., 0.), (3., 3.)), ((0., 500.), (0., 500.)), ((1080., 240.), (1080., 240.)), ((6199., 300.), (6196., 303.)), ((1., 1919.), (4., 1916.)), ((900., 900.), (900., 900.))] {
            let (mut since, now) = (None, Instant::now());
            assert_eq!(aside(sent.into(), &desk, &mut since, now), Vec2::from(comes), "{sent:?}");
            assert_eq!(aside(sent.into(), &desk, &mut since, now + STAYS), Vec2::from(sent), "{sent:?} for good");
        }
    }

    #[test]
    fn his_words_for_there() {
        for (said, window, place) in [
            ("Put that over there.", "that", "there"),
            ("Jay, move this here", "that", "here"),
            ("Please put that window right there", "that", "there"),
            ("Bring Discord over here", "discord", "here"),
            ("Put my browser there", "browser", "there"),
            ("Stell das mal da hin", "that", "there"),
            ("Leg das hier hin", "that", "here"),
            ("Schieb das Fenster da rüber", "that", "there"),
            ("Pack Spotify nach da drüben", "spotify", "there"),
            ("Leg das dorthin", "that", "there"),
            ("Hol Discord hierher", "discord", "here"),
        ] {
            let call = there(&crate::intents::normalize_phrase(said));
            assert_eq!(call, Some(("move_window_to_monitor", json!({ "app_or_window_name": window, "target_monitor": place }))), "{said}");
        }
        for said in ["What is there?", "Put a timer on ten minutes", "Is somebody there?", "I was there", "Move that to my left monitor", "Bring mir was mit", "Stell den Wecker auf acht"] {
            assert_eq!(there(&crate::intents::normalize_phrase(said)), None, "{said}");
        }
        // Without his finger: "here" is where he works, "over there" is told that it is nowhere,
        // and "put that there" stays what it was.
        assert_eq!(command("Put that there").or(command("Move this here")).or(command("Close that")), None);
        assert!(command("Put that over there").is_some() && command("Bring Discord over here").is_some());
    }

    #[test]
    fn that_alone_is_an_order_while_he_points() {
        for (said, deed) in [
            ("Close that", "close"),
            ("Jay, close this one.", "close"),
            ("Get rid of that window", "close"),
            ("Mach das zu", "close"),
            ("Schließ das Fenster", "close"),
            ("Hide this", "minimize"),
            ("Mach das groß", "maximize"),
            ("Make that a bit bigger", "bigger"),
            ("Mach das kleiner", "smaller"),
            ("Bring that to the front", "focus"),
        ] {
            let (tool, args) = to_that(&crate::intents::normalize_phrase(said)).unwrap_or_else(|| panic!("{said}"));
            assert!(if deed == "close" { tool == "close_native_window" } else { args["action"] == deed }, "{said}: {tool} {args}");
            assert!(super::deed(tool, &args).is_some_and(|(_, window)| window.is_none()), "{said}");
        }
        for said in ["Close Discord", "Close the door", "Make it louder", "Hide the desktop icons", "Mach das Licht aus", "Bring that up tomorrow"] {
            assert_eq!(to_that(&crate::intents::normalize_phrase(said)), None, "{said}");
        }
    }

    #[test]
    fn the_words_and_pictures_where_he_points() {
        for (said, tool, args) in [
            ("Copy that", "inspect_screen_or_selection", json!({ "mode": "copy_that" })),
            ("Jay, copy this please", "inspect_screen_or_selection", json!({ "mode": "copy_that" })),
            ("Kopier das da", "inspect_screen_or_selection", json!({ "mode": "copy_that" })),
            ("What does that say?", "read_aloud", json!({ "action": "start", "from": "selection" })),
            ("Lies das vor", "read_aloud", json!({ "action": "start", "from": "selection" })),
            ("What's that?", "room_camera", json!({ "action": "on_screen" })),
            ("Was ist das?", "room_camera", json!({ "action": "on_screen" })),
        ] {
            assert_eq!(words_there(&crate::intents::normalize_phrase(said)), Some((tool, args)), "{said}");
        }
        for said in ["Copy that file to my desktop", "What's that song?", "What's the time?", "Copy the text of this window"] {
            assert_eq!(words_there(&crate::intents::normalize_phrase(said)), None, "{said}");
        }
        for (said, marked) in [
            ("translate that", "translate this"),
            ("translate that into german", "translate this into german"),
            ("what does that mean", "what does this mean"),
            ("explain this to me", "explain this to me"),
            ("was heißt das", "was heißt das hier"),
            ("was bedeutet das da", "was bedeutet das hier"),
            ("erkläre mir das hier", "erkläre mir das hier"),
        ] {
            assert_eq!(as_marked(said), marked);
            assert!(crate::kit_voice::selection_ask(marked).is_some(), "{marked}");
        }
    }

    /// The calls the everyday orders already make are about the window under his finger, unless
    /// they name one.
    #[test]
    fn the_calls_his_finger_completes() {
        let deed = |tool: &str, args: Value| deed(tool, &args);
        for said in ["Close that window", "Minimise that", "Maximize it", "Make that full screen", "Move that to my second monitor"] {
            let (tool, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said}"));
            assert!(deed(&tool, args.clone()).is_some_and(|(_, window)| window.is_none()), "{said}: {tool} {args}");
        }
        for said in ["Close Discord", "Move Spotify to my second monitor", "Minimise all windows"] {
            let (tool, args) = crate::phrasings::route(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!(deed(&tool, args.clone()), None, "{said}: {tool} {args}");
        }
        assert_eq!(deed("move_window_to_monitor", json!({"app_or_window_name": "discord", "target_monitor": "there"})), Some((Deed::There, Some("discord".into()))));
        assert_eq!(deed("set_volume", json!({})), None);
    }

    #[test]
    fn a_window_stands_about_the_finger_inside_its_monitor() {
        let work = [2560, 0, 5120, 1400];
        assert_eq!(about(Vec2::new(3800., 700.), [100, 100, 900, 700], work), [3400, 400, 4200, 1000]);
        assert_eq!(about(Vec2::new(5100., 10.), [100, 100, 900, 700], work), [4320, 0, 5120, 600]);
        assert_eq!(about(Vec2::new(3800., 700.), [0, 0, 4000, 3000], work), work, "larger than the monitor");
    }
}
