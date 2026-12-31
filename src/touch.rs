//! His views, and the whole PC, by the fingers on Sir's phone (Sir, 2026-12-30: "controll everything from my phone", "zoom in
//! and out and rotate and all that with my phones touchscreen and it does that on the screen where JAi showss the earth, for
//! example my Tv").
//!
//! The page sends where the fingers are and nothing more, over one line that stays open while its touch screen shows
//! (`serve`); what they mean is read here (`Fingers`). A view of his feels them as the mouse it understands already: every
//! view that can be held says where it is (`offers`, by way of `room_remote::takes_hold`), and `feed` moves a pointer of its
//! own over it, wherever its window stands and whatever lies on top, while Sir's real pointer stays where he left it. For all
//! else on the PC they work that one, as a touchpad does.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use eframe::egui::{self, vec2, Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2, ViewportId};
use serde_json::{json, Value};
use tracing::{debug, info};

use crate::gui::far::Seat;
use crate::kit_typing::Key;
#[cfg(not(windows))]
use crate::plasma as desk;
#[cfg(windows)]
use crate::win32 as desk;
use crate::ws_client::{Message, Reader, Writer};

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(|e| e.into_inner())
}

// ------------------------------------------------------------------- the views that can be steered ----

/// A view of his that fingers can steer.
struct View {
    window: ViewportId,
    name: String,
    /// What of it they steer, where that is in the window, and how much a point of the wheel enlarges it (the logarithm).
    part: Id,
    rect: Rect,
    point: f32,
    /// It turns and leans of itself (`turns`), as the Earth does.
    turns: bool,
    /// The screen it stands on (`gui::far`). (One on the phone itself lies under the fingers.)
    seat: Seat,
    ctx: egui::Context,
    /// When it last told of itself, when its window opened, and when that was last in front.
    said: Instant,
    came: Instant,
    front: Instant,
}

static VIEWS: Mutex<Vec<View>> = Mutex::new(Vec::new());

/// This part of a window can be held and sized.
pub fn offers(response: &egui::Response, point: f32) {
    let (window, rect, now) = (response.ctx.viewport_id(), response.rect, Instant::now());
    if point <= 0. || !response.sense.drag || window == ViewportId::ROOT || rect.width() < 240. || rect.height() < 180. {
        return;
    }
    let mut views = lock(&VIEWS);
    if let Some(view) = views.iter_mut().find(|v| v.window == window) {
        // (Two of them in one window: the larger.)
        if view.part == response.id || rect.area() > view.rect.area() || now.duration_since(view.said) > Duration::from_secs(1) {
            (view.part, view.rect, view.point, view.said) = (response.id, rect, point, now);
        }
        return;
    }
    drop(views);
    // (What the window system calls it is empty on X11.)
    let title = crate::gui::far::title().or_else(|| crate::gui::own_title(&response.ctx, window)).or_else(|| response.ctx.input(|i| i.viewport().title.clone())).unwrap_or_default();
    let name = title.split(" — ").next().unwrap_or("").trim().to_string();
    lock(&VIEWS).push(View { window, name, part: response.id, rect, point, turns: false, seat: crate::gui::far::seat(), ctx: response.ctx.clone(), said: now, came: now, front: now });
}

/// This view turns and leans of itself: how far two fingers twisted (in radians, with the clock) and went down the phone (in its
/// points) since the last frame.
pub fn turns(response: &egui::Response) -> Option<(f32, f32)> {
    let window = response.ctx.viewport_id();
    if let Some(view) = lock(&VIEWS).iter_mut().find(|v| v.window == window) {
        view.turns = true;
    }
    lock(&HANDS).iter_mut().find(|hand| hand.window == window).and_then(|hand| hand.turned.take())
}

/// The names of what can be steered, the one in front first.
pub fn views() -> Vec<String> {
    let mut all: Vec<(Instant, String)> = lock(&VIEWS).iter().filter(|v| v.seat != Seat::Phone).map(|v| (v.front, v.name.clone())).collect();
    all.sort_by_key(|(front, _)| std::cmp::Reverse(*front));
    all.into_iter().map(|(_, name)| name).collect()
}

// -------------------------------------------------------------------------- what the fingers mean ----

/// What the fingers do.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    /// This button goes down, or up again.
    Hold(Option<PointerButton>),
    Move(Vec2),
    /// Larger, or smaller (the logarithm).
    Size(f32),
    Turn(f32),
    Lean(f32),
    Click(PointerButton),
    /// The page follows two fingers.
    Roll(f32),
}

/// What they steer.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Over {
    Pc,
    /// `turns`: it turns and leans of itself.
    View { turns: bool },
}

/// The fingers on the phone, from the first that comes down to the last that leaves.
#[derive(Default)]
pub struct Fingers {
    on: Vec<(i64, Pos2)>,
    /// When the first came (in milliseconds of the phone's clock), and how many there were at the most.
    began: f64,
    most: usize,
    /// They did something: this is no tap any more. One of them left: the rest means nothing.
    moved: bool,
    spent: bool,
    holds: bool,
    /// The last tap, when and where; and whether this finger came right after it.
    tapped: Option<(f64, Pos2)>,
    again: bool,
    /// How far two of them have opened, twisted and gone, and what of it is meant.
    size: f32,
    turn: f32,
    way: Vec2,
    sizes: bool,
    twists: bool,
    goes: bool,
}

impl Fingers {
    /// A finger rests, it does not move, up to here (in points of the phone).
    const STILL: f32 = 8.;
    /// A tap is shorter than this, and a second one belongs to the first (in milliseconds).
    const TAP: f64 = 300.;

    /// Some of them are down.
    pub fn busy(&self) -> bool {
        !self.on.is_empty()
    }

    /// They are here now, `t` milliseconds on the phone's clock.
    fn read(&mut self, t: f64, now: &[(i64, Pos2)], over: Over) -> Vec<Act> {
        let mut acts = Vec::new();
        if self.on.len() != now.len() || self.on.iter().zip(now).any(|(was, is)| was.0 != is.0) {
            if std::mem::take(&mut self.holds) {
                acts.push(Act::Hold(None));
            }
            if self.on.is_empty() {
                let again = self.tapped.take().is_some_and(|(at, there)| t - at < Self::TAP && there.distance(now[0].1) < 40.);
                *self = Fingers { began: t, again, ..Default::default() };
            } else if now.is_empty() {
                let tap = !self.moved && t - self.began < Self::TAP;
                match (over, self.most) {
                    _ if !tap => {}
                    (Over::Pc, 1) => acts.push(Act::Click(PointerButton::Primary)),
                    (Over::Pc, 2) => acts.push(Act::Click(PointerButton::Secondary)),
                    // (Two taps: closer.)
                    (Over::View { .. }, 1) if self.again => acts.push(Act::Size(std::f32::consts::LN_2)),
                    _ => {}
                }
                self.tapped = (tap && self.most == 1 && !(self.again && over != Over::Pc)).then(|| (t, self.on[0].1));
            } else {
                self.spent |= now.len() < self.on.len();
                (self.size, self.turn, self.way, self.sizes, self.twists, self.goes) = Default::default();
            }
            self.most = self.most.max(now.len());
            self.on = now.to_vec();
            return acts;
        }
        match (&self.on[..], now) {
            _ if self.spent => {}
            ([(_, was)], [(_, is)]) => {
                if !self.moved {
                    if was.distance(*is) < Self::STILL {
                        return acts;
                    }
                    self.moved = true;
                    // (On the PC a finger that comes right after a tap takes along what lies under the pointer.)
                    if over != Over::Pc || self.again {
                        self.holds = true;
                        acts.push(Act::Hold(Some(PointerButton::Primary)));
                    }
                } else if was != is {
                    acts.push(Act::Move(*is - *was));
                }
            }
            ([(_, a), (_, b)], [(_, c), (_, d)]) => {
                let (was, is) = (*b - *a, *d - *c);
                let size = (is.length().max(1.) / was.length().max(1.)).ln();
                // (Fingers that touch each other turn wildly.)
                let turn = if was.length().min(is.length()) < 30. { 0. } else { (is.angle() - was.angle() + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI };
                let way = ((*c - *a) + (*d - *b)) / 2.;
                (self.size, self.turn, self.way) = (self.size + size, self.turn + turn, self.way + way);
                match over {
                    // (They roll the page, or open and close: whichever shows first.)
                    Over::Pc => {
                        let open = self.size.abs() * is.length();
                        self.sizes |= !self.goes && open > 24.;
                        self.goes |= !self.sizes && self.way.y.abs() > Self::STILL.max(open);
                        // (Two that go aside, or open a little, are no tap.)
                        self.moved |= self.way.length().max(open) > Self::STILL;
                        if self.sizes {
                            acts.push(Act::Size(size));
                        } else if self.goes {
                            acts.push(Act::Roll(way.y));
                        }
                    }
                    Over::View { turns } => {
                        // (What is meant shows first; whatever else they do meanwhile has to be plainer.)
                        let plainer = |busy: bool, first: f32, then: f32| if busy { then } else { first };
                        self.sizes |= self.size.abs() > plainer(self.twists || self.goes, 0.07, 0.2);
                        self.twists |= turns && self.turn.abs() > plainer(self.sizes || self.goes, 0.14, 0.35);
                        self.goes |= if turns { !self.sizes && !self.twists && self.way.y.abs() > 14. } else { self.way.length() > plainer(self.sizes, 14., 30.) };
                        if self.sizes {
                            acts.push(Act::Size(size));
                        }
                        if self.twists {
                            acts.push(Act::Turn(turn));
                        }
                        if self.goes && turns {
                            acts.push(Act::Lean(way.y));
                        } else if self.goes {
                            if !std::mem::replace(&mut self.holds, true) {
                                acts.push(Act::Hold(Some(PointerButton::Secondary)));
                            }
                            acts.push(Act::Move(way));
                        }
                    }
                }
                self.moved |= self.sizes || self.twists || self.goes;
            }
            _ => {}
        }
        self.on = now.to_vec();
        acts
    }
}

// --------------------------------------------------------------------------------- over a view of his ----

/// The hand over a view of his: what it still has to do there.
struct Hand {
    window: ViewportId,
    acts: VecDeque<Act>,
    holds: Option<PointerButton>,
    /// It has just taken hold, and nothing went anywhere yet.
    fresh: bool,
    /// Its pointer is over the view, here.
    over: bool,
    at: Pos2,
    /// Where the fingers are, on a view that lies under them. (Else it is held by its middle.)
    between: Option<Pos2>,
    way: Vec2,
    size: f32,
    turn: f32,
    lean: f32,
    /// What a view that turns of itself takes of that in this frame.
    turned: Option<(f32, f32)>,
    drew: Option<Instant>,
}

/// One for each window that still has something of the fingers' to do.
static HANDS: Mutex<Vec<Hand>> = Mutex::new(Vec::new());

impl Hand {
    fn over(window: ViewportId) -> Self {
        Self { window, acts: VecDeque::new(), holds: None, fresh: false, over: false, at: Pos2::ZERO, between: None, way: Vec2::ZERO, size: 0., turn: 0., lean: 0., turned: None, drew: None }
    }

    /// The view's next frame begins: what its pointer does there now. Whether there is more to come.
    fn frame(&mut self, middle: Pos2, point: f32, now: Instant, events: &mut Vec<Event>) -> bool {
        /// The fingers come over the air, in jolts: the view follows them a breath behind, evenly.
        const BEHIND: f32 = 0.03;
        let since = self.drew.replace(now).map_or(1. / 60., |at| now.duration_since(at).as_secs_f32()).min(0.1);
        while let Some(act) = self.acts.pop_front() {
            match act {
                Act::Move(way) => self.way += way,
                Act::Size(size) => self.size += size,
                Act::Turn(turn) => self.turn += turn,
                Act::Lean(lean) => self.lean += lean,
                Act::Hold(_) => {
                    self.acts.push_front(act);
                    break;
                }
                Act::Click(_) | Act::Roll(_) => {}
            }
        }
        let still = self.way == Vec2::ZERO && [self.size, self.turn, self.lean].iter().all(|left| *left == 0.);
        if still && self.acts.is_empty() && self.holds.is_none() {
            if self.over {
                events.push(Event::PointerGone);
            }
            return false;
        }
        // (Sir's own pointer over the same window has to wait.)
        events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone | Event::MouseWheel { .. } | Event::Zoom(_)));
        let button = |pos: Pos2, button: PointerButton, pressed: bool| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        // (A quick flick can come whole: it goes its way first, and then it lets go.)
        let whole = self.fresh && self.way != Vec2::ZERO;
        if let (Some(Act::Hold(next)), false) = (self.acts.front().copied(), whole) {
            self.acts.pop_front();
            if let Some(held) = self.holds.take() {
                events.extend([button(self.at, held, false), Event::PointerGone]);
                self.over = false;
            }
            self.way = Vec2::ZERO;
            if let Some(next) = next {
                // (Out and back at once: egui takes it for a drag, not for a click, before anything moves.)
                events.extend([Event::PointerMoved(middle), button(middle, next, true), Event::PointerMoved(middle + vec2(24., 0.)), Event::PointerMoved(middle)]);
                (self.at, self.over) = (middle, true);
            }
            (self.holds, self.fresh) = (next, next.is_some());
            return true;
        }
        let share = if whole { 1. } else { 1. - (-since / BEHIND).exp() };
        let part = |left: &mut f32, least: f32| {
            let part = if left.abs() < least { *left } else { *left * share };
            *left -= part;
            part
        };
        if self.holds.is_some() {
            self.at += vec2(part(&mut self.way.x, 0.3), part(&mut self.way.y, 0.3));
            self.fresh &= !whole;
            events.push(Event::PointerMoved(self.at));
        }
        let size = part(&mut self.size, 0.001);
        if size != 0. {
            if self.holds.is_none() {
                (self.at, self.over) = (middle, true);
                events.push(Event::PointerMoved(middle));
            }
            events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0., size / point), modifiers: Modifiers::NONE });
        }
        let turned = (part(&mut self.turn, 0.001), part(&mut self.lean, 0.3));
        self.turned = (turned != (0., 0.)).then_some(turned);
        true
    }
}

/// The next frame of a window of his begins: what the fingers did over it comes to it as its pointer's doing.
pub fn feed(ctx: &egui::Context, raw: &mut RawInput) {
    let view = {
        let mut views = lock(&VIEWS);
        if views.is_empty() {
            return;
        }
        // (A window that was closed, or put away, is steered no more. What held it lets go as soon as it is there again:
        // else Sir's own mouse would find it held.)
        // (One on another screen is that one's.)
        views.retain(|v| v.ctx != *ctx || raw.viewports.get(&v.window).is_some_and(|info| info.minimized != Some(true)));
        for hand in lock(&HANDS).iter_mut().filter(|hand| !views.iter().any(|v| v.window == hand.window)) {
            *hand = Hand { acts: [Act::Hold(None)].into(), holds: hand.holds, over: hand.over, at: hand.at, ..Hand::over(hand.window) };
        }
        for view in views.iter_mut().filter(|v| raw.viewports.get(&v.window).is_some_and(|info| info.focused == Some(true))) {
            view.front = Instant::now();
        }
        views.iter().find(|v| v.window == raw.viewport_id).map(|v| (v.rect.center(), v.point))
    };
    let mut hands = lock(&HANDS);
    let Some(((middle, point), at)) = view.zip(hands.iter().position(|hand| hand.window == raw.viewport_id)) else { return };
    let middle = hands[at].between.unwrap_or(middle);
    let more = hands[at].frame(middle, point, Instant::now(), &mut raw.events);
    if !more {
        hands.remove(at);
    }
    drop(hands);
    if more {
        ctx.request_repaint_of(raw.viewport_id);
    }
}

// ------------------------------------------------------------------------------------ over the PC ----

/// How far Sir's pointer goes for a finger's `way` within so many seconds: exactly where it goes slowly, across the screen
/// where it is quick.
fn stride(way: Vec2, seconds: f32) -> Vec2 {
    way * (1.2 + (way.length() / seconds.max(0.004) / 600.).min(3.))
}

fn work(act: Act, seconds: f32) {
    if crate::platform::hands_off() {
        return;
    }
    let done = match act {
        Act::Move(way) => {
            let way = stride(way, seconds);
            desk::pointer(f64::from(way.x), f64::from(way.y))
        }
        Act::Hold(button) => desk::button(false, button.is_some()),
        Act::Click(button) => {
            let right = button == PointerButton::Secondary;
            desk::button(right, true).and_then(|()| desk::button(right, false))
        }
        // (The page goes with the fingers, as on the phone.)
        Act::Roll(way) => desk::wheel(f64::from(-way) / 40.),
        // (In whole steps: `Steps::sized`.)
        Act::Size(steps) if steps != 0. => desk::zoom(f64::from(-steps)),
        Act::Size(_) | Act::Turn(_) | Act::Lean(_) => Ok(()),
    };
    if let Err(e) = done {
        debug!("[TOUCH] {e}");
    }
}

/// What is done step by step: how far the fingers went, or opened, since the last one.
#[derive(Default)]
struct Steps {
    way: Vec2,
    size: f32,
    roll: f32,
    went: bool,
}

impl Steps {
    /// So many steps larger. (A program on the PC knows no others: each is about a tenth.)
    fn sized(&mut self, by: f32) -> f32 {
        const STEP: f32 = 0.12;
        self.size += by;
        let steps = (self.size / STEP).trunc();
        self.size -= steps * STEP;
        steps
    }

    /// On the TV the pad is its remote: a way is an arrow, and one more for every bit further; a tap is OK, one with two
    /// fingers goes back, and two that go up or down make it louder or quieter.
    fn keys(&mut self, act: Act) -> Vec<&'static str> {
        const FIRST: f32 = 20.;
        const NEXT: f32 = 62.;
        const LOUDER: f32 = 26.;
        let mut keys = Vec::new();
        match act {
            Act::Click(button) => keys.push(if button == PointerButton::Primary { "ok" } else { "back" }),
            Act::Move(way) => {
                self.way += way;
                loop {
                    let (across, step) = (self.way.x.abs() > self.way.y.abs(), if self.went { NEXT } else { FIRST });
                    let gone = if across { self.way.x } else { self.way.y };
                    if gone.abs() < step {
                        break;
                    }
                    keys.push(match (across, gone > 0.) {
                        (true, true) => "right",
                        (true, false) => "left",
                        (false, true) => "down",
                        (false, false) => "up",
                    });
                    // (What it went aside meanwhile is a slanted finger.)
                    let rest = gone - step * gone.signum();
                    (self.way, self.went) = (if across { vec2(rest, 0.) } else { vec2(0., rest) }, true);
                }
            }
            Act::Roll(way) => {
                self.roll += way;
                while self.roll.abs() >= LOUDER {
                    keys.push(if self.roll < 0. { "louder" } else { "quieter" });
                    self.roll -= LOUDER * self.roll.signum();
                }
            }
            _ => {}
        }
        keys
    }
}

// ------------------------------------------------------------------------------------ the phone's line ----

/// When a phone's touch screen opened or was last touched, and what it steers.
static LATELY: Mutex<Option<(Instant, Steers)>> = Mutex::new(None);

/// What Sir is steering from his phone right now: the "pc" or a "view". (The TV's own remote moves nothing of this PC's.)
pub fn steers() -> Option<&'static str> {
    match (*lock(&LATELY)).filter(|(at, _)| at.elapsed() < Duration::from_secs(30))?.1 {
        Steers::Pc => Some("pc"),
        Steers::View(_) => Some("view"),
        Steers::Tv => None,
    }
}

/// What Sir's phone steers: the PC, the TV as its remote does, or the view of this window, wherever that stands.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Steers {
    Pc,
    Tv,
    View(ViewportId),
}

/// What it steers now: what Sir chose there, a view that opened since, or the one in front.
fn steered(chosen: Option<(Steers, Instant)>) -> Steers {
    let views = lock(&VIEWS);
    let views = || views.iter().filter(|v| v.seat != Seat::Phone);
    let there = |view: &View| Steers::View(view.window);
    if let Some((what, at)) = chosen {
        if let Some(newer) = views().filter(|v| v.came > at).max_by_key(|v| v.came) {
            return there(newer);
        }
        if matches!(what, Steers::Pc | Steers::Tv) || views().any(|v| there(v) == what) {
            return what;
        }
    }
    views().max_by_key(|v| v.front).map_or(Steers::Pc, there)
}

/// What the page shows of it: what can be steered on the PC and on the TV, and what is. `tv`: there is one.
fn menu(on: Steers, tv: bool) -> Value {
    let views = lock(&VIEWS);
    let id = |view: &View| view.window.0.value().to_string();
    let now = match on {
        Steers::Pc => "pc".to_string(),
        Steers::Tv => "tv".to_string(),
        Steers::View(window) => views.iter().find(|v| v.window == window).map(id).unwrap_or_default(),
    };
    json!({ "views": views.iter().filter(|v| v.seat != Seat::Phone).map(|v| json!({ "id": id(v), "name": v.name, "turns": v.turns, "tv": v.seat == Seat::Tv })).collect::<Vec<_>>(), "on": now, "tv": tv || views.iter().any(|v| v.seat == Seat::Tv) })
}

/// Does over what is steered what the fingers did. `wide`: the points of the phone they have across.
fn act(on: Steers, acts: Vec<Act>, wide: f32, seconds: f32) {
    let window = match on {
        Steers::Pc => return acts.into_iter().for_each(|act| work(act, seconds)),
        Steers::Tv => return,
        Steers::View(window) => window,
    };
    let Some((ctx, scale)) = lock(&VIEWS).iter().find(|v| v.window == window).map(|v| (v.ctx.clone(), v.rect.width() / wide.max(200.))) else { return };
    if acts.is_empty() {
        return;
    }
    let mut hands = lock(&HANDS);
    let at = hands.iter().position(|hand| hand.window == window).unwrap_or_else(|| {
        hands.push(Hand::over(window));
        hands.len() - 1
    });
    // (Across the phone is across the view.)
    hands[at].acts.extend(acts.into_iter().map(|act| if let Act::Move(way) = act { Act::Move(way * scale) } else { act }));
    drop(hands);
    ctx.request_repaint_of(window);
}

/// Fingers on a view that lies under them, on the phone itself: what two of them do there.
pub fn over(window: ViewportId, fingers: &mut Fingers, t: f64, now: &[(i64, Pos2)], wide: f32, seconds: f32) {
    let turns = lock(&VIEWS).iter().any(|v| v.window == window && v.turns);
    let acts = fingers.read(t, now, Over::View { turns });
    act(Steers::View(window), acts, wide, seconds);
    if let (Some(hand), [a, b, ..]) = (lock(&HANDS).iter_mut().find(|hand| hand.window == window), now) {
        hand.between = Some(a.1 + (b.1 - a.1) / 2.);
    }
}

/// What this one drew is gone.
pub fn gone(ctx: &egui::Context) {
    let mut views = lock(&VIEWS);
    let windows: Vec<ViewportId> = views.iter().filter(|v| v.ctx == *ctx).map(|v| v.window).collect();
    views.retain(|v| v.ctx != *ctx);
    drop(views);
    lock(&HANDS).retain(|hand| !windows.contains(&hand.window));
}

/// Where a page says that the fingers are.
pub fn places(all: &[Value]) -> Vec<(i64, Pos2)> {
    let of = |v: &Value| v.as_f64().unwrap_or(0.).clamp(-1e5, 1e5) as f32;
    let mut now: Vec<(i64, Pos2)> = all.iter().take(5).map(|one| (one[0].as_i64().unwrap_or(0), egui::pos2(of(&one[1]), of(&one[2])))).collect();
    now.sort_by_key(|(id, _)| *id);
    now
}

/// The line of a phone whose touch screen shows, or its TV `remote`, for as long as that does and Sir is `still` logged in
/// on it.
pub async fn serve(mut from: Reader, to: Writer, app: crate::app::Jai, still: impl Fn() -> bool + Send, remote: bool) {
    let (mut fingers, mut steps, mut chosen, mut told) = (Fingers::default(), Steps::default(), None, Value::Null);
    let (mut on, mut wide, mut last, mut heard) = (if remote { Steers::Tv } else { Steers::Pc }, 390., 0., Instant::now());
    let tv = crate::tv::known().is_some();
    *lock(&LATELY) = Some((heard, on));
    info!("[TOUCH] Sir's phone steers");
    // (One key after the other, however long the first takes; what waits behind one that failed is not meant any more.)
    let (keys, mut pressed) = tokio::sync::mpsc::unbounded_channel::<Value>();
    let (page, vault) = (to.clone(), app.tools().pim.config().vault().clone());
    tokio::spawn(async move {
        while let Some(key) = pressed.recv().await {
            if let Err(e) = crate::tv::by_hand(&vault, &key).await {
                while pressed.try_recv().is_ok() {}
                let _ = page.send_text(&json!({ "note": e }).to_string()).await;
            }
            // (The TV takes them one by one.)
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    });
    // (How the TV is, while its remote shows.)
    let (looks, page) = (std::sync::Arc::new(AtomicBool::new(remote)), to.clone());
    let watch = tokio::spawn({
        let looks = looks.clone();
        async move {
            let mut told = Value::Null;
            loop {
                if looks.load(Ordering::Relaxed) {
                    let now = crate::tv::state().await;
                    if now != told && page.send_text(&json!({ "state": now }).to_string()).await.is_err() {
                        return;
                    }
                    told = now;
                }
                tokio::time::sleep(Duration::from_millis(if looks.load(Ordering::Relaxed) { 2500 } else { 300 })).await;
            }
        }
    });
    while heard.elapsed() < Duration::from_secs(30) && still() {
        // (While a finger is down it keeps what it holds.)
        if fingers.on.is_empty() && !remote {
            on = steered(chosen);
            looks.store(on == Steers::Tv, Ordering::Relaxed);
            if let Some((_, what)) = lock(&LATELY).as_mut() {
                *what = on;
            }
        }
        let now = if remote { Value::Null } else { menu(on, tv) };
        if now != told {
            if to.send_text(&now.to_string()).await.is_err() {
                break;
            }
            told = now;
        }
        let text = match tokio::time::timeout(Duration::from_millis(400), from.recv()).await {
            Err(_) => continue,
            Ok(Ok(Message::Text(text))) => text,
            Ok(Ok(Message::Binary(_))) => continue,
            Ok(Ok(Message::Close(..)) | Err(_)) => break,
        };
        if !still() {
            break;
        }
        heard = Instant::now();
        let Ok(said) = serde_json::from_str::<Value>(&text) else { continue };
        if let Some(what) = said["on"].as_str() {
            let view = lock(&VIEWS).iter().find(|v| v.window.0.value().to_string() == what).map(|v| Steers::View(v.window));
            chosen = Some((view.unwrap_or(if what == "tv" { Steers::Tv } else { Steers::Pc }), heard));
        }
        if said["tv"].is_object() {
            let _ = keys.send(said["tv"].clone());
        }
        // (The view he steers, or another of his, goes to the TV or comes to the PC.)
        let steered = lock(&VIEWS).iter().find(|v| Steers::View(v.window) == on).map(|v| v.name.clone());
        if let (Some(screen), Some(name)) = (said["to"].as_str(), said["view"].as_str().map(str::to_string).or(steered)) {
            let (tools, page, on_tv) = (app.tools().clone(), to.clone(), screen == "tv");
            tokio::spawn(async move {
                if let Some(line) = crate::gui::far::put(&tools, &name, on_tv).await {
                    let _ = page.send_text(&json!({ "note": line }).to_string()).await;
                }
            });
        }
        if let Some(text) = said["type"].as_str().filter(|text| !text.is_empty()) {
            let done = crate::kit_typing::type_out(text.chars().take(2000).collect()).await;
            let _ = to.send_text(&json!({ "note": done.err().unwrap_or_default() }).to_string()).await;
        }
        let key = match said["key"].as_str() {
            Some("enter") => Some(Key::Enter),
            Some("back") => Some(Key::Backspace),
            Some("escape") => Some(Key::Escape),
            _ => None,
        };
        if let Some(key) = key {
            let _ = crate::kit_typing::press(key, 1).await;
        }
        if let Some(all) = said["f"].as_array() {
            *lock(&LATELY) = Some((heard, on));
            let now = places(all);
            wide = said["w"].as_f64().map_or(wide, |w| w as f32);
            let t = said["t"].as_f64().unwrap_or(0.);
            let over = match on {
                Steers::Pc | Steers::Tv => Over::Pc,
                Steers::View(window) => Over::View { turns: lock(&VIEWS).iter().any(|v| v.window == window && v.turns) },
            };
            if fingers.on.is_empty() {
                steps = Steps::default();
            }
            let acts = fingers.read(t, &now, over);
            match on {
                Steers::Tv => acts.into_iter().flat_map(|act| steps.keys(act)).for_each(|key| drop(keys.send(json!({ "key": key })))),
                Steers::Pc => act(on, acts.into_iter().map(|act| if let Act::Size(by) = act { Act::Size(steps.sized(by)) } else { act }).collect(), wide, ((t - last) / 1000.) as f32),
                Steers::View(_) => act(on, acts, wide, ((t - last) / 1000.) as f32),
            }
            last = t;
        }
    }
    // (Nothing stays held by a phone that is gone.)
    if fingers.holds {
        act(on, vec![Act::Hold(None)], wide, 0.);
    }
    watch.abort();
    *lock(&LATELY) = None;
    info!("[TOUCH] Sir's phone steers no more");
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, ViewportInfo};

    const EARTH: Over = Over::View { turns: true };

    /// The fingers' places, one set after another, 16 ms apart: all they do.
    fn all(over: Over, ways: &[&[(f32, f32)]]) -> Vec<Act> {
        let mut fingers = Fingers::default();
        ways.iter().enumerate().flat_map(|(n, places)| fingers.read(n as f64 * 16., &places.iter().enumerate().map(|(id, (x, y))| (id as i64, pos2(*x, *y))).collect::<Vec<_>>(), over)).collect()
    }

    fn sum(acts: &[Act], of: impl Fn(&Act) -> Option<f32>) -> f32 {
        acts.iter().filter_map(of).sum()
    }

    #[test]
    fn fingers_mean_what_they_do_on_every_phone() {
        // One finger takes hold and turns; it lets go when it leaves.
        let drag = all(EARTH, &[&[(100., 300.)], &[(110., 300.)], &[(130., 304.)], &[(170., 304.)], &[]]);
        assert_eq!(drag, [Act::Hold(Some(PointerButton::Primary)), Act::Move(vec2(20., 4.)), Act::Move(vec2(40., 0.)), Act::Hold(None)]);
        // Two that open make it larger, by as much as they open, and neither turn nor lean it.
        let open: Vec<Vec<(f32, f32)>> = (0..=20).map(|k| vec![(150. - 5. * k as f32, 300.), (250. + 5. * k as f32, 300. + k as f32)]).collect();
        let open = all(EARTH, &open.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let larger = sum(&open, |a| if let Act::Size(s) = a { Some(*s) } else { None });
        assert!((0.9..=3f32.ln() + 0.01).contains(&larger) && open.iter().all(|a| matches!(a, Act::Size(_))), "{larger} {open:?}");
        // Two that twist with the clock turn it so.
        let twist: Vec<Vec<(f32, f32)>> = (0..=20).map(|k| { let (s, c) = (k as f32 * 0.05).sin_cos(); vec![(200. - 60. * c, 300. - 60. * s), (200. + 60. * c, 300. + 60. * s)] }).collect();
        let twist = all(EARTH, &twist.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let turned = sum(&twist, |a| if let Act::Turn(t) = a { Some(*t) } else { None });
        assert!((0.8..=1.01).contains(&turned) && twist.iter().all(|a| matches!(a, Act::Turn(_))), "{turned} {twist:?}");
        // Two that go up lean the Earth, and carry a view that does not lean.
        let up: Vec<Vec<(f32, f32)>> = (0..=20).map(|k| vec![(150., 400. - 6. * k as f32), (250., 402. - 6. * k as f32)]).collect();
        let up: Vec<&[(f32, f32)]> = up.iter().map(Vec::as_slice).collect();
        let leaned = sum(&all(EARTH, &up), |a| if let Act::Lean(l) = a { Some(*l) } else { None });
        assert!((-121. ..=-90.).contains(&leaned), "{leaned}");
        let carried = all(Over::View { turns: false }, &up);
        assert!(carried[0] == Act::Hold(Some(PointerButton::Secondary)) && matches!(carried[1], Act::Move(way) if way.y < 0.), "{carried:?}");
        // One of two that leaves does not throw it about.
        let left = all(EARTH, &[&[(100., 300.)], &[(100., 300.), (200., 300.)], &[(60., 300.), (240., 300.)], &[(60., 300.)], &[(160., 300.)], &[]]);
        assert!(left.iter().all(|a| matches!(a, Act::Size(_))), "{left:?}");
    }

    #[test]
    fn on_the_pc_they_are_a_touchpad() {
        let taps = |ways: &[&[(f32, f32)]]| all(Over::Pc, ways);
        assert_eq!(taps(&[&[(100., 300.)], &[(102., 301.)], &[]]), [Act::Click(PointerButton::Primary)]);
        assert_eq!(taps(&[&[(100., 300.)], &[(100., 300.), (180., 300.)], &[(100., 300.)], &[]]), [Act::Click(PointerButton::Secondary)]);
        // One finger moves the pointer and holds nothing; right after a tap it takes along what is there.
        let moves = taps(&[&[(100., 300.)], &[(120., 300.)], &[(140., 300.)], &[]]);
        assert_eq!(moves, [Act::Move(vec2(20., 0.))]);
        let carries = taps(&[&[(100., 300.)], &[], &[(101., 300.)], &[(121., 300.)], &[(141., 300.)], &[]]);
        assert_eq!(carries, [Act::Click(PointerButton::Primary), Act::Hold(Some(PointerButton::Primary)), Act::Move(vec2(20., 0.)), Act::Hold(None)]);
        // Two fingers roll the page.
        let rolls = taps(&[&[(100., 300.), (180., 300.)], &[(100., 280.), (180., 280.)], &[(100., 260.), (180., 260.)], &[]]);
        assert_eq!(rolls, [Act::Roll(-20.), Act::Roll(-20.)]);
        assert_eq!(taps(&[&[(100., 300.), (180., 300.)], &[(140., 302.), (220., 302.)], &[]]), [], "two that go aside");
        // Two that open make larger what lies under the pointer, in steps, and roll nothing meanwhile.
        let open: Vec<Vec<(f32, f32)>> = (0..=20).map(|k| vec![(150., 300. - 4. * k as f32), (170., 380. + 5. * k as f32)]).collect();
        let open = taps(&open.iter().map(Vec::as_slice).collect::<Vec<_>>());
        assert!(open.len() > 10 && open.iter().all(|act| matches!(act, Act::Size(by) if *by > 0.)), "{open:?}");
        let mut steps = Steps::default();
        let larger: f32 = open.iter().filter_map(|act| if let Act::Size(by) = act { Some(steps.sized(*by)) } else { None }).sum();
        assert!((5. ..=9.).contains(&larger) && steps.sized(-0.3) < 0., "{larger}");
        // (Two taps on a view: closer. One, or a finger that rests: nothing.)
        assert_eq!(all(EARTH, &[&[(100., 300.)], &[], &[(104., 300.)], &[]]), [Act::Size(std::f32::consts::LN_2)]);
        assert_eq!(all(EARTH, &[&[(100., 300.)], &[(100., 300.)], &[]]), []);
        assert!(stride(vec2(2., 0.), 0.016).x < 3. && stride(vec2(30., 0.), 0.016).x > 100.);
    }

    #[test]
    fn on_the_tv_they_are_its_remote() {
        let keys = |ways: &[&[(f32, f32)]]| {
            let mut steps = Steps::default();
            all(Over::Pc, ways).into_iter().flat_map(|act| steps.keys(act)).collect::<Vec<_>>()
        };
        assert_eq!(keys(&[&[(100., 300.)], &[(101., 300.)], &[]]), ["ok"]);
        assert_eq!(keys(&[&[(100., 300.), (180., 300.)], &[]]), ["back"]);
        // A short way is one step, a long one several; a slanted finger goes one way alone.
        assert_eq!(keys(&[&[(100., 300.)], &[(110., 300.)], &[(140., 304.)], &[]]), ["right"]);
        assert_eq!(keys(&[&[(100., 300.)], &[(100., 310.)], &[(104., 350.)], &[(130., 400.)], &[(140., 460.)], &[]]), ["down", "down", "down"]);
        assert_eq!(keys(&[&[(200., 300.)], &[(190., 300.)], &[(150., 300.)], &[]]), ["left"]);
        assert_eq!(keys(&[&[(100., 300.), (180., 300.)], &[(100., 280.), (180., 280.)], &[(100., 240.), (180., 240.)], &[]]), ["louder", "louder"]);
        assert_eq!(steered(Some((Steers::Tv, Instant::now()))), Steers::Tv, "what he chose stays, with none of his views open since");
    }

    /// A window with one view in it, drawn frame by frame: how it was dragged, sized and turned.
    #[test]
    fn a_view_feels_them_as_its_mouse() {
        let ctx = egui::Context::default();
        let window = ViewportId::from_hash_of("touched");
        let seen = std::cell::Cell::new((Vec2::ZERO, 0f32, 0f32, 0f32));
        let start = Instant::now();
        let mut time = 0.;
        let mut frame = |events: Vec<Event>| {
            time += 1. / 60.;
            let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(800., 600.)));
            let viewports = [(window, ViewportInfo { title: Some("Earth — J.A.I.".into()), ..Default::default() })].into_iter().collect();
            let mut raw = RawInput { viewport_id: window, viewports, screen_rect, time: Some(time), events, ..Default::default() };
            feed(&ctx, &mut raw);
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::none()).show(ctx, |ui| {
                    let response = ui.allocate_response(vec2(800., 600.), egui::Sense::click_and_drag());
                    offers(&response, 0.01);
                    let (mut way, mut larger, mut turned, mut leaned) = seen.get();
                    if response.dragged_by(PointerButton::Primary) {
                        way += response.drag_delta();
                    }
                    if response.hovered() {
                        larger += ctx.input(|i| i.raw_scroll_delta.y) * 0.01;
                    }
                    if let Some((turn, lean)) = turns(&response) {
                        (turned, leaned) = (turned + turn, leaned + lean);
                    }
                    assert!(!response.clicked() && !response.secondary_clicked(), "a drag is no click");
                    seen.set((way, larger, turned, leaned));
                });
            });
        };
        frame(Vec::new());
        assert!(views().contains(&"Earth".to_string()));
        // Across half the phone is across half the view, whatever Sir's own pointer does there meanwhile.
        act(Steers::View(window), vec![Act::Hold(Some(PointerButton::Primary)), Act::Move(vec2(100., 0.)), Act::Move(vec2(100., -40.))], 400., 0.016);
        for n in 0..30 {
            frame(vec![Event::PointerMoved(pos2(n as f32 * 9., 5.))]);
            std::thread::sleep(Duration::from_millis(5));
        }
        act(Steers::View(window), vec![Act::Hold(None), Act::Size(0.7), Act::Turn(0.5), Act::Lean(-30.)], 400., 0.016);
        for _ in 0..60 {
            frame(Vec::new());
            std::thread::sleep(Duration::from_millis(5));
        }
        let (way, larger, turned, leaned) = seen.get();
        assert!((way - vec2(400., -80.)).length() < 2., "{way:?}");
        assert!((larger - 0.7).abs() < 0.01 && (turned - 0.5).abs() < 0.01 && (leaned + 30.).abs() < 0.5, "{larger} {turned} {leaned}");
        assert!(lock(&HANDS).iter().all(|hand| hand.window != window), "nothing is left to do");
        // A window put away under a finger is let go: Sir's own mouse finds it free when it is there again.
        act(Steers::View(window), vec![Act::Hold(Some(PointerButton::Primary)), Act::Move(vec2(30., 0.))], 400., 0.016);
        frame(Vec::new());
        assert!(lock(&HANDS).iter().any(|hand| hand.window == window && hand.holds.is_some()));
        feed(&ctx, &mut RawInput::default());
        assert!(!views().contains(&"Earth".to_string()));
        for _ in 0..3 {
            frame(Vec::new());
        }
        seen.set(Default::default());
        for n in 0..5 {
            frame(vec![Event::PointerMoved(pos2(100. + n as f32 * 30., 100.))]);
        }
        assert_eq!(seen.get().0, Vec2::ZERO, "his mouse alone moves nothing");
        // A quick flick that comes whole goes its way.
        seen.set(Default::default());
        act(Steers::View(window), vec![Act::Hold(Some(PointerButton::Primary)), Act::Move(vec2(50., 0.)), Act::Hold(None)], 400., 0.016);
        for _ in 0..5 {
            frame(Vec::new());
        }
        assert!((seen.get().0 - vec2(100., 0.)).length() < 1., "{:?}", seen.get());
        assert!(start.elapsed() < Duration::from_secs(20));
        // Its window closed: it is steered no more.
        feed(&ctx, &mut RawInput::default());
        assert!(!views().contains(&"Earth".to_string()));
    }
}
