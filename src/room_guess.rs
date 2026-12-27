//! What Sir's hand is about to do with a window, guessed from where it points and how it goes:
//! which window it means before it takes one, and where the one it carries is going. (Sir,
//! 2026-12-25: "JAI guesses what i am trying to do or where i am moving a window or what window i
//! want to move or so that everything is just way smoother and faster".) Where he puts the windows
//! of a program is remembered, on this PC alone.
use super::{grip::screens, lock, remote::{moves, scale}, targets::Clicks, that::Found};
use crate::{monitors::Monitor, own_windows};
use eframe::egui::Vec2;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(super) fn within([l, t, r, b]: [i32; 4], at: Vec2) -> bool {
    (l as f32..r as f32).contains(&at.x) && (t as f32..b as f32).contains(&at.y)
}

/// How far a place is from a window or a screen.
pub(super) fn off([l, t, r, b]: [i32; 4], at: Vec2) -> f32 {
    (at - at.clamp(Vec2::new(l as f32, t as f32), Vec2::new((r - 1).max(l) as f32, (b - 1).max(t) as f32))).length()
}

fn middle([l, t, r, b]: [i32; 4]) -> Vec2 {
    Vec2::new((l + r) as f32, (t + b) as f32) / 2.
}

// ------------------------------------------------------------------------- which window ----

/// A finger points a little beside what it means: the places about the pointer (how far off, how
/// many of them round it) and how much each says.
const ABOUT: [(f32, usize, f32); 3] = [(0., 1, 3.), (45., 8, 1.), (90., 8, 0.5)];
/// What was pointed at counts a third as much after so long (seconds).
const FADES: f32 = 0.17;
/// Another window is meant once this much more says so, or this much of what lies about the finger
/// is that one.
const RATHER: f32 = 1.25;
const INSIDE: f32 = 0.9;
/// Beside all windows the nearest is meant, up to so far off.
const BESIDE: f32 = 220.;

/// How much of what lies about a place is each window (`panes`: the topmost first).
fn shares(at: Vec2, panes: &[Found]) -> Vec<(usize, f32)> {
    let mut shares: Vec<(usize, f32)> = Vec::new();
    let mut whole = 0.;
    for (off, places, says) in ABOUT {
        for n in 0..places {
            whole += says;
            let place = at + Vec2::angled(n as f32 / places as f32 * std::f32::consts::TAU) * off;
            let Some(pane) = panes.iter().position(|pane| within(pane.rect, place)) else { continue };
            match shares.iter_mut().find(|(of, _)| *of == pane) {
                Some((_, share)) => *share += says,
                None => shares.push((pane, says)),
            }
        }
    }
    if shares.is_empty() {
        let nearest = panes.iter().enumerate().filter(|(_, pane)| !pane.stays).map(|(n, pane)| (n, off(pane.rect, at))).min_by(|a, b| a.1.total_cmp(&b.1));
        shares.extend(nearest.filter(|(_, off)| *off < BESIDE).map(|(n, _)| (n, whole)));
    }
    shares.iter_mut().for_each(|(_, share)| *share /= whole);
    shares
}

/// The window a finger means, look after look (by its handle).
#[derive(Default)]
struct Meant {
    says: Vec<(isize, f32)>,
    at: Option<Instant>,
    is: Option<isize>,
}

impl Meant {
    fn look(&mut self, now: Instant, at: Vec2, panes: &[Found]) -> Option<isize> {
        let stays = self.at.replace(now).map_or(0., |then| (-now.duration_since(then).as_secs_f32() / FADES).exp());
        self.says.iter_mut().for_each(|(_, says)| *says *= stays);
        for (pane, share) in shares(at, panes) {
            let id = panes[pane].handle;
            if share > INSIDE {
                (self.says, self.is) = (vec![(id, 1.)], Some(id));
                return self.is;
            }
            match self.says.iter_mut().find(|(of, _)| *of == id) {
                Some((_, says)) => *says += share * (1. - stays),
                None => self.says.push((id, share * (1. - stays))),
            }
        }
        self.says.retain(|(id, says)| *says > 0.02 && panes.iter().any(|pane| pane.handle == *id));
        let now_is = self.is.and_then(|is| self.says.iter().find(|(id, _)| *id == is)).map(|(_, says)| *says);
        match (self.says.iter().max_by(|a, b| a.1.total_cmp(&b.1)), now_is) {
            (Some((id, says)), was) if was.is_none_or(|was| *says > was * RATHER) => self.is = Some(*id),
            (None, _) => self.is = None,
            _ => {}
        }
        self.is
    }
}

// ------------------------------------------------------------------------- where it goes ----

/// A window that fills its monitor is really carried once the pointer has gone this far.
pub(super) const STIRS: f32 = 24.;
/// Fingers that open while the finger goes this fast (hands a second), and hardly slower than it
/// went before, have thrown the window: a hand that puts it somewhere slows down first.
const THROWN: f32 = 5.;
const HARDLY: f32 = 0.7;
/// It is really carried by then. (A hand that goes on from a click opens its fingers on the way,
/// and one that is seen closed in passing opens them sooner still: on Sir's films in 0.3 s.)
const CARRIED: Duration = Duration::from_millis(400);
/// No hand goes that fast: it was seen somewhere else for a moment.
const LEAPS: f32 = 22.;
/// How fast it goes is how far it came in so long.
const SPAN: Duration = Duration::from_millis(66);
/// The fingers open within this time, and the pointer stands meanwhile.
const OPENING: Duration = Duration::from_millis(300);
/// So near an edge of the screen (points) the pointer is at it.
const EDGE: f32 = 18.;
/// Sides this near to each other meet.
const MEETS: i32 = 28;
/// A window taken up again so soon after he put it somewhere: that was the wrong place.
const AGAIN: Duration = Duration::from_secs(5);

/// The part of a screen a window is to have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Part {
    /// This very place.
    Own,
    Whole,
    /// A half or a quarter, by KWin's name for it.
    Of(&'static str),
}

/// Where a window comes to when the fingers let go of it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Goal {
    pub rect: [i32; 4],
    pub part: Part,
}

/// Where Sir puts the windows of a program: on that screen, so far from its corner (None: it
/// fills it).
#[derive(Debug, Clone, PartialEq)]
struct Usual {
    on: String,
    at: Option<[i32; 4]>,
    times: f32,
}

type Way = VecDeque<(Instant, Vec2)>;

/// How fast the pointer went as it came to where it was at `until` (points a second).
fn speed(way: &Way, until: Instant) -> Vec2 {
    let mut before = way.iter().rev().skip_while(|(then, _)| *then > until);
    let Some(&(last, at)) = before.next() else { return Vec2::ZERO };
    let from = before.find(|(then, _)| last.duration_since(*then) >= SPAN).or(way.front());
    from.map_or(Vec2::ZERO, |(then, from)| (at - *from) / last.duration_since(*then).as_secs_f32().max(0.03))
}

/// Which way he has thrown what he carried, if he has. (A hand is so long.)
fn thrown(way: &Way, hand: f32, now: Instant) -> Option<Vec2> {
    let last = way.back().map(|(last, _)| *last).filter(|last| now.duration_since(*last) < OPENING && last.duration_since(way[0].0) >= CARRIED)?;
    let goes = speed(way, last);
    let went = (1..=5).filter_map(|n| last.checked_sub(SPAN * n)).map(|then| speed(way, then).length()).fold(0., f32::max);
    ((THROWN * hand).max(HARDLY * went)..LEAPS * hand).contains(&goes.length()).then_some(goes)
}

/// The screen a throw comes to: the nearest one on that way.
fn next<'a>(from: &Monitor, at: Vec2, way: Vec2, screens: &'a [Monitor]) -> Option<&'a Monitor> {
    let to = |s: &Monitor| at.clamp(Vec2::new(s.rect[0] as f32, s.rect[1] as f32), Vec2::new(s.rect[2] as f32, s.rect[3] as f32)) - at;
    let there = screens.iter().filter(|s| s.name != from.name && to(s).normalized().dot(way.normalized()) > 0.6);
    there.min_by(|a, b| to(a).length().total_cmp(&to(b).length()))
}

/// The line nearest to a side, if one is near.
fn meets(side: i32, lines: impl Iterator<Item = i32>) -> Option<i32> {
    lines.filter(|line| (line - side).abs() <= MEETS).min_by_key(|line| (line - side).abs())
}

/// The sides of the windows beside it that one meets, across and down.
fn lines([l, t, r, b]: [i32; 4], others: &[[i32; 4]]) -> [Vec<i32>; 2] {
    let near = |a: i32, b: i32, from: i32, to: i32| a < to + MEETS && b > from - MEETS;
    [others.iter().filter(|o| near(o[1], o[3], t, b)).flat_map(|o| [o[0], o[2]]).collect(), others.iter().filter(|o| near(o[0], o[2], l, r)).flat_map(|o| [o[1], o[3]]).collect()]
}

/// A window wholly on that screen, its sides at those of the screen and of the windows beside it
/// where they are near.
fn settled(rect: [i32; 4], [left, top, right, bottom]: [i32; 4], others: &[[i32; 4]]) -> [i32; 4] {
    let [l, t, r, b] = rect;
    let (w, h) = ((r - l).min(right - left), (b - t).min(bottom - top));
    let [across, down] = lines(rect, others);
    // (Whichever of its two sides is nearer to a line goes there.)
    let side = |from: i32, long: i32, low: i32, high: i32, along: &[i32]| {
        let to = |side: i32, end: i32| meets(side, along.iter().copied().chain([end])).map(|line| line - side);
        let by = [to(from, low), to(from + long, high)].into_iter().flatten().min_by_key(|by| by.abs()).unwrap_or(0);
        (from + by).clamp(low, high - long)
    };
    let (x, y) = (side(l, w, left, right, &across), side(t, h, top, bottom, &down));
    [x, y, x + w, y + h]
}

/// A window he has sized: it fills the screen if it nearly does, and each side goes to the line
/// beside it.
fn fitted(rect: [i32; 4], work: [i32; 4], others: &[[i32; 4]]) -> Option<Goal> {
    let [l, t, r, b] = rect;
    let nearly = |long: i32, room: i32| long as f32 >= 0.93 * room as f32;
    if nearly(r - l, work[2] - work[0]) && nearly(b - t, work[3] - work[1]) {
        return Some(Goal { rect: work, part: Part::Whole });
    }
    let [across, down] = lines(rect, others);
    let to = |side: i32, along: &[i32], ends: [i32; 2]| meets(side, along.iter().copied().chain(ends)).unwrap_or(side);
    let (x, y) = (|side| to(side, &across, [work[0], work[2]]), |side| to(side, &down, [work[1], work[3]]));
    let fits = [x(l), y(t), x(r), y(b)];
    (fits != rect).then_some(Goal { rect: fits, part: Part::Own })
}

/// The part of a screen that a pointer at its edge asks for. (An upright one is halved the other way.)
fn part(screen: &Monitor, at: Vec2) -> Option<Goal> {
    let [l, t, r, b] = screen.work;
    let (left, right, up) = (at.x < l as f32 + EDGE, at.x >= r as f32 - EDGE, at.y < t as f32 + EDGE);
    let (across, down, high) = ((l + r) / 2, (t + b) / 2, (at.y - t as f32) / (b - t) as f32);
    let goal = |rect, name| Some(Goal { rect, part: Part::Of(name) });
    match (left, right) {
        (false, false) if up => Some(Goal { rect: screen.work, part: Part::Whole }),
        (false, false) => None,
        _ if r - l < b - t && high < 0.5 => goal([l, t, r, down], "Top"),
        _ if r - l < b - t => goal([l, down, r, b], "Bottom"),
        (true, _) if high < 0.2 => goal([l, t, across, down], "TopLeft"),
        (true, _) if high > 0.8 => goal([l, down, across, b], "BottomLeft"),
        (true, _) => goal([l, t, across, b], "Left"),
        _ if high < 0.2 => goal([across, t, r, down], "TopRight"),
        _ if high > 0.8 => goal([across, down, r, b], "BottomRight"),
        _ => goal([across, t, r, b], "Right"),
    }
}

/// A place as seen from a screen's corner (`by` -1), or from there on the desktop (1).
fn shifted([l, t, r, b]: [i32; 4], screen: [i32; 4], by: i32) -> [i32; 4] {
    let (x, y) = (screen[0] * by, screen[1] * by);
    [l + x, t + y, r + x, b + y]
}

/// The window in his hand.
struct Held {
    pane: Found,
    /// Its place as he took it.
    was: [i32; 4],
    /// He sizes it.
    sized: bool,
    /// The screen it was on.
    from: Option<String>,
    /// The other windows it may come to stand beside.
    others: Vec<[i32; 4]>,
    /// Where the finger went of late, and where it was first. (The pointer goes on ahead of it. By
    /// that alone nothing is thrown.)
    way: Way,
    first: Option<Vec2>,
    ahead: Vec2,
    /// So long a hand is on this screen.
    hand: f32,
    usual: Vec<Usual>,
    /// He had only just put it somewhere: that was the wrong guess, so now none is made.
    again: bool,
}

impl Held {
    /// The pointer stands there.
    fn goes(&mut self, now: Instant, at: Vec2) {
        let at = at - self.ahead;
        self.first.get_or_insert(at);
        // (It stands as the fingers open: what counts is how it went before.)
        if self.way.back().is_some_and(|(_, was)| *was == at) {
            return;
        }
        self.way.push_back((now, at));
        while self.way.get(1).is_some_and(|(then, _)| now.duration_since(*then) > Duration::from_millis(500)) {
            self.way.pop_front();
        }
    }

    /// He has done something with it since he took it.
    fn stirred(&self) -> bool {
        if self.sized {
            return self.pane.rect != self.was;
        }
        self.first.zip(self.way.back()).is_some_and(|(first, (_, last))| (*last - first).length() >= STIRS)
    }

    /// Where it comes to if the fingers let go of it now. None: it stays where they have it.
    /// (`opens`: they do, so it may be a throw.)
    fn goal(&self, now: Instant, opens: bool, screens: &[Monitor]) -> Option<Goal> {
        let rect = self.pane.rect;
        let on = |at: Vec2| screens.iter().min_by(|a, b| off(a.rect, at).total_cmp(&off(b.rect, at)));
        if self.again || !self.stirred() {
            return None;
        }
        if self.sized {
            return fitted(rect, on(middle(rect))?.work, &self.others);
        }
        let at = self.way.back()?.1 + self.ahead;
        let here = on(at)?;
        if let Some(on) = thrown(&self.way, self.hand, now).filter(|_| opens).and_then(|way| next(here, at, way, screens)) {
            return Some(self.sent(on));
        }
        let (fills, usual) = self.known(here);
        if fills {
            return Some(Goal { rect: here.work, part: Part::Whole });
        }
        if let Some(part) = part(here, at) {
            return Some(part);
        }
        let near = |place: &[i32; 4]| (middle(*place) - middle(rect)).length() < 0.12 * Vec2::new(here.width() as f32, here.height() as f32).length();
        let place = usual.filter(near).unwrap_or_else(|| settled(rect, here.work, &self.others));
        (place != rect).then_some(Goal { rect: place, part: Part::Own })
    }

    /// On a screen it has come to from another one: whether it fills that one too, and its usual
    /// place there.
    fn known(&self, on: &Monitor) -> (bool, Option<[i32; 4]>) {
        let came = self.from.as_ref().is_some_and(|from| *from != on.name);
        let usual = self.usual.iter().filter(|usual| came && usual.on == on.name && usual.times > 1.5).max_by(|a, b| a.times.total_cmp(&b.times));
        // (What filled one screen fills the next.)
        let fills = came && self.pane.fills || usual.is_some_and(|usual| usual.at.is_none());
        (fills, usual.and_then(|usual| usual.at).map(|at| settled(shifted(at, on.rect, 1), on.work, &[])))
    }

    /// Where it comes to on a screen it is sent to: its usual place there, else the middle.
    fn sent(&self, on: &Monitor) -> Goal {
        let ([left, top, right, bottom], [l, t, r, b]) = (on.work, self.pane.rect);
        let (w, h) = ((r - l).min(right - left), (b - t).min(bottom - top));
        let (x, y) = ((left + right - w) / 2, (top + bottom - h) / 2);
        match self.known(on) {
            (true, _) => Goal { rect: on.work, part: Part::Whole },
            (_, usual) => Goal { rect: usual.unwrap_or([x, y, x + w, y + h]), part: Part::Own },
        }
    }
}

// ------------------------------------------------------------------------ what he has learnt ----

const KEPT: &str = "hand_places";

/// Whose place it is: a program's, or one of his own windows'.
pub(super) fn name(pane: &Found) -> &str {
    if pane.his { &pane.title } else { &pane.program }
}

fn usual(of: &str) -> Vec<Usual> {
    let kept = crate::kit::get(KEPT, of).unwrap_or_default();
    let one = |v: &Value| Some(Usual { on: v["on"].as_str()?.into(), at: serde_json::from_value(v["at"].clone()).ok()?, times: v["times"].as_f64()? as f32 });
    kept.as_array().map_or_else(Vec::new, |all| all.iter().filter_map(one).collect())
}

/// What he has learnt of a program after its window was put there. (`at` None: it fills the screen.)
fn learnt(mut all: Vec<Usual>, on: &str, at: Option<[i32; 4]>) -> Vec<Usual> {
    let same = |a: &Option<[i32; 4]>| match (a, at) {
        (None, None) => true,
        (Some(a), Some(b)) => a.iter().zip(b).all(|(a, b)| (a - b).abs() < 160),
        _ => false,
    };
    all.iter_mut().filter(|usual| usual.on == on).for_each(|usual| usual.times *= 0.85);
    match all.iter_mut().find(|usual| usual.on == on && same(&usual.at)) {
        Some(usual) => (usual.at, usual.times) = (at, usual.times + 1.),
        None => all.push(Usual { on: on.into(), at, times: 1. }),
    }
    all.sort_by(|a, b| b.times.total_cmp(&a.times));
    all.truncate(8);
    all
}

/// A window stands there of Sir's own will: its program is remembered with it.
fn learn(pane: &Found) {
    let Some(on) = screens().into_iter().find(|s| within(s.rect, middle(pane.rect))) else { return };
    if name(pane).is_empty() || crate::platform::hands_off() {
        return;
    }
    let all = learnt(usual(name(pane)), &on.name, (!pane.fills).then(|| shifted(pane.rect, on.rect, -1)));
    let kept: Vec<Value> = all.iter().map(|usual| json!({ "on": usual.on, "at": usual.at, "times": usual.times })).collect();
    if let Err(e) = crate::kit::put(KEPT, name(pane), &json!(kept)) {
        tracing::debug!("[camera] {e}");
    }
}

// ------------------------------------------------------------------------- the hand's side ----

/// What is drawn over the screen: round the window his hand means, or where the one it holds goes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub rect: [i32; 4],
    pub goes: bool,
    /// The whole hand is held before it, and no pointer tells where: it stays drawn.
    pub held: bool,
}

impl Mark {
    fn goes(rect: [i32; 4]) -> Self {
        Self { rect, goes: true, held: false }
    }
}

/// And since when.
static MARK: Mutex<Option<(Mark, Instant)>> = Mutex::new(None);
/// So long it is still drawn where a window goes that he has let go of.
const FLIES: Duration = Duration::from_millis(400);
/// He looks at the windows so often: they seldom move while Sir points.
const LOOKS: Duration = Duration::from_millis(150);

pub fn mark() -> Option<(Mark, Instant)> {
    *lock(&MARK)
}

fn show(mark: Option<Mark>) {
    // (Drawn in the screen's own points.)
    let mark = mark.filter(|_| moves().guess).map(|mark| Mark { rect: mark.rect.map(|side| (side as f32 * scale()).round() as i32), ..mark });
    let mut shown = lock(&MARK);
    if shown.map(|(shown, _)| shown) != mark {
        *shown = mark.map(|mark| (mark, Instant::now()));
        drop(shown);
        crate::gui::refresh();
    }
}

/// What a swipe does to a window.
#[derive(Debug, PartialEq)]
pub(super) enum Sent {
    To(Goal),
    /// Out of sight, or back.
    Hidden(bool),
}

/// A window he swiped out of the way: which way, when, and the window as it was.
struct Swept {
    way: Vec2,
    then: Instant,
    pane: Found,
    hidden: bool,
}

#[derive(Default)]
pub(super) struct Guess {
    meant: Meant,
    panes: Vec<Found>,
    read: Option<Instant>,
    looked: Option<Instant>,
    held: Option<Held>,
    /// The last window he put somewhere, when, and whether it went on to where that was guessed.
    put: Option<(Instant, Found, bool)>,
    /// What he swiped out of the way since the hand took hold, the last one last.
    swept: Vec<Swept>,
    clicks: Clicks,
}

impl Guess {
    /// The hand has taken hold of the PC: what stands on the screens stands there of his will.
    pub fn begins(&mut self) {
        *self = Self { clicks: Clicks::read(), ..Self::default() };
        std::thread::spawn(|| super::that::panes().iter().filter(|pane| !pane.stays).for_each(learn));
    }

    /// It has let go of it.
    pub fn ends(&mut self) {
        self.keep();
        self.held = None;
        self.clicks.ends();
        show(None);
    }

    /// He has clicked there, on the windows as they were when the pointer came.
    pub fn clicks(&mut self, at: Vec2) {
        self.clicks.clicked(Instant::now(), at, &self.panes, &screens());
    }

    /// It shows where a window goes that he has just let go of.
    fn flies(&self, now: Instant) -> bool {
        self.put.as_ref().is_some_and(|(then, ..)| now.duration_since(*then) < FLIES) && mark().is_some_and(|(mark, _)| mark.goes)
    }

    /// It has to look again soon though the hand stands still.
    pub fn waits(&self) -> bool {
        self.held.is_some() || mark().is_some_and(|(mark, _)| mark.goes)
    }

    /// The hand is held before no window any more.
    pub fn passes(&self) {
        if mark().is_some_and(|(mark, _)| mark.held) {
            show(None);
        }
    }

    /// Where he put the last window he has left it: that is remembered.
    fn keep(&mut self) {
        if let Some((_, pane, _)) = self.put.take() {
            learn(&pane);
        }
    }

    /// The pointer has come to `at`, or the whole hand is held `before` that place: so far ahead
    /// of the finger, where a hand is so long, and the window in his hand to `stands`.
    pub fn goes(&mut self, at: Vec2, before: bool, ahead: Vec2, hand: f32, stands: Option<[i32; 4]>) {
        let now = Instant::now();
        if let Some(held) = &mut self.held {
            held.pane.rect = stands.unwrap_or(held.pane.rect);
            (held.ahead, held.hand) = (ahead, hand);
            held.goes(now, at);
        }
        if self.looked.is_none_or(|then| now.duration_since(then) >= Duration::from_millis(30)) {
            self.look(now, at, before);
        }
    }

    fn look(&mut self, now: Instant, at: Vec2, before: bool) {
        self.looked = Some(now);
        if let Some(held) = &self.held {
            // (A side that only meets a line is no news.)
            let far = |goal: &Goal| goal.part != Part::Own || goal.rect.iter().zip(held.pane.rect).any(|(to, is)| (to - is).abs() > 2 * MEETS);
            return show(held.goal(now, false, &screens()).filter(|goal| !held.sized && far(goal)).map(|goal| Mark::goes(goal.rect)));
        }
        if self.read.is_none_or(|then| now.duration_since(then) >= LOOKS) {
            (self.panes, self.read) = (super::that::panes(), Some(now));
        }
        let meant = self.meant.look(now, at, &self.panes).and_then(|is| self.panes.iter().find(|pane| pane.handle == is && !pane.stays));
        if !self.flies(now) {
            show(meant.map(|pane| Mark { rect: pane.rect, goes: false, held: before }));
        }
        self.clicks.look(now, Some(at), &self.panes, &screens());
    }

    /// The window he takes: the one he has `pointed` at, else the one in use.
    pub fn takes(&mut self, at: Option<Vec2>, pointed: bool, carry: bool) -> Option<Found> {
        let now = Instant::now();
        self.held = None;
        (self.panes, self.read) = (super::that::panes(), Some(now));
        let pane = match at.filter(|_| pointed) {
            Some(at) => self.meant.look(now, at, &self.panes).and_then(|is| self.panes.iter().find(|pane| pane.handle == is).cloned()),
            None => super::that::in_use(),
        };
        let pane = pane.filter(|pane| !pane.stays)?;
        let again = self.put.as_ref().is_some_and(|(then, put, guessed)| *guessed && put.handle == pane.handle && now.duration_since(*then) < AGAIN);
        if again {
            self.put = None;
        } else {
            self.keep();
        }
        let from = screens().into_iter().find(|s| within(s.rect, middle(pane.rect))).map(|s| s.name);
        // (What lies wholly under another window has no sides to be seen.)
        let covers = |a: [i32; 4], b: [i32; 4]| a[0] <= b[0] && a[1] <= b[1] && a[2] >= b[2] && a[3] >= b[3];
        let beside: Vec<[i32; 4]> = self.panes.iter().filter(|other| other.handle != pane.handle).map(|other| other.rect).collect();
        let others = beside.iter().enumerate().filter(|(n, rect)| !beside[..*n].iter().any(|above| covers(*above, **rect))).map(|(_, rect)| *rect).collect();
        self.clicks.look(now, None, &[], &[]);
        self.held = Some(Held { usual: usual(name(&pane)), was: pane.rect, sized: !carry, from, others, way: Way::new(), first: at, ahead: Vec2::ZERO, hand: 0., again, pane: pane.clone() });
        show(None);
        Some(pane)
    }

    /// Where the pointer has to go for the wheel to turn the window that a hand held before `to`
    /// means: nowhere, as long as it is on that one.
    pub fn under(&self, to: Vec2, pointer: Option<Vec2>) -> Option<Vec2> {
        let window = self.panes.iter().find(|pane| Some(pane.handle) == self.meant.is && !pane.stays)?;
        let on = pointer.and_then(|at| self.panes.iter().find(|pane| within(pane.rect, at)));
        // (Well inside it: its title and its edges hear no wheel.)
        let inside = |from: i32, to: i32, at: f32| {
            let edge = 40f32.min((to - from) as f32 / 2.);
            at.clamp(from as f32 + edge, to as f32 - edge)
        };
        let [l, t, r, b] = window.rect;
        on.is_none_or(|on| on.handle != window.handle).then(|| Vec2::new(inside(l, r, to.x), inside(t, b, to.y)))
    }

    /// He swipes with his hand held before `at`: the window there goes to the next screen on that
    /// side, and without one out of sight. The swipe back brings back the last one that stood
    /// there, soon after or where no other stands.
    pub fn aside(&mut self, at: Vec2, way: Vec2) -> Option<(Found, Sent)> {
        let back = |last: &Swept| last.way == -way && off(last.pane.rect, at) < BESIDE;
        let soon = self.swept.last().is_some_and(|last| back(last) && last.then.elapsed() < AGAIN);
        let Some(pane) = (!soon).then(|| self.takes(Some(at), true, true)).flatten() else {
            let last = self.swept.pop_if(|last| back(last))?;
            // (The one before it may follow at once.)
            if let Some(next) = self.swept.last_mut() {
                next.then = Instant::now();
            }
            if last.hidden {
                return Some((last.pane, Sent::Hidden(false)));
            }
            let pane = super::that::panes().into_iter().find(|pane| pane.handle == last.pane.handle)?;
            let part = if last.pane.fills { Part::Whole } else { Part::Own };
            return Some((pane, self.sends(last.pane, part)));
        };
        let (held, screens, there) = (self.held.take()?, screens(), middle(pane.rect));
        let here = screens.iter().min_by(|a, b| off(a.rect, there).total_cmp(&off(b.rect, there)))?;
        let goal = next(here, there, way, &screens).map(|on| held.sent(on));
        self.swept.push(Swept { way, then: Instant::now(), pane: pane.clone(), hidden: goal.is_none() });
        let sent = goal.map_or(Sent::Hidden(true), |goal| self.sends(Found { rect: goal.rect, ..pane.clone() }, goal.part));
        Some((pane, sent))
    }

    /// The window goes to its `rect` there.
    fn sends(&mut self, pane: Found, part: Part) -> Sent {
        let goal = Goal { rect: pane.rect, part };
        self.put = Some((Instant::now(), Found { fills: part == Part::Whole, ..pane }, false));
        show(Some(Mark::goes(goal.rect)));
        Sent::To(goal)
    }

    /// He lets go of it: where it goes to, if it is not to stay there.
    pub fn lets_go(&mut self, stands: Option<[i32; 4]>) -> Option<Goal> {
        let (now, mut held) = (Instant::now(), self.held.take()?);
        held.pane.rect = stands.unwrap_or(held.pane.rect);
        let goal = held.goal(now, true, &screens()).filter(|_| moves().guess);
        let fast = held.way.back().map_or(0., |(last, _)| speed(&held.way, *last).length()) / held.hand.max(1.);
        tracing::info!("[camera] Sir's hand let go of a window at {fast:.1} hands a second: {}", goal.as_ref().map_or("it stays".into(), |goal| format!("{:?}", goal.part)));
        if held.stirred() {
            held.pane.fills = goal.as_ref().is_some_and(|goal| goal.part == Part::Whole);
            held.pane.rect = goal.as_ref().map_or(held.pane.rect, |goal| goal.rect);
            if held.pane.his {
                own_windows::by_hand(&held.pane.title);
            }
            self.put = Some((now, held.pane, goal.is_some()));
        }
        self.meant = Meant::default();
        show(goal.as_ref().filter(|_| !held.sized).map(|goal| Mark::goes(goal.rect)));
        goal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: Option<Part> = Some(Part::Whole);

    fn pane(handle: isize, rect: [i32; 4]) -> Found {
        Found { handle, rect, ..Found::default() }
    }

    /// One in the middle, an upright one to the left of it, one to the right.
    fn three() -> Vec<Monitor> {
        let one = |index, name: &str, rect: [i32; 4], bar: i32| Monitor { index, name: name.into(), rect, work: [rect[0], rect[1], rect[2], rect[3] - bar], primary: index == 1 };
        vec![one(1, "main", [1080, 187, 3640, 1627], 44), one(2, "left", [0, 0, 1080, 1920], 0), one(3, "right", [3640, 187, 6200, 1627], 0)]
    }

    fn held(pane: Found) -> Held {
        Held { was: pane.rect, pane, sized: false, from: Some("main".into()), others: Vec::new(), way: Way::new(), first: None, ahead: Vec2::ZERO, hand: 400., usual: Vec::new(), again: false }
    }

    /// He carries it `by` so far, evenly within so many milliseconds, from a place over it, and
    /// lets go after a rest. Where it goes.
    fn carried(mut held: Held, from: [f32; 2], by: [f32; 2], long: u64, rest: u64) -> Option<Goal> {
        let (began, was) = (Instant::now(), held.pane.rect);
        let mut now = began;
        for step in 0..=long / 5 {
            now = began + Duration::from_millis(step * 5);
            let gone = Vec2::from(by) * (step * 5) as f32 / long as f32;
            held.pane.rect = [was[0] + gone.x as i32, was[1] + gone.y as i32, was[2] + gone.x as i32, was[3] + gone.y as i32];
            held.goes(now, Vec2::from(from) + gone);
        }
        held.goal(now + Duration::from_millis(rest), true, &three())
    }

    fn part_of(goal: Option<Goal>) -> Option<Part> {
        goal.map(|goal| goal.part)
    }

    /// On a hidden KWin of two monitors (1920x1080 each, side by side) with two windows of 600x400
    /// there, "one" at 100,100 under "two" at 400,300: what KWin does with them is read back.
    #[cfg(not(windows))]
    #[test]
    #[ignore = "throws real windows about: JAI_REAL_PLASMA=1 JAI_REAL_POINTER=1, on a hidden KWin only"]
    fn a_swipe_sends_real_windows_aside_and_back() {
        use crate::plasma::{self as desk, state};
        assert!(std::env::var_os("JAI_REAL_POINTER").is_some());
        let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
        let (mut guess, mut grip) = (Guess::default(), super::super::grip::Grip::default());
        grip.ready();
        desk::point(500., 400.).unwrap();
        pause(600);
        let mut swipes = |way: Vec2, late: bool| {
            if late {
                guess.swept.iter_mut().for_each(|last| last.then -= AGAIN);
            }
            // (The hand is held there. The pointer is somewhere else.)
            let (pane, sent) = guess.aside(Vec2::new(500., 400.), way).expect("a window there");
            match sent {
                Sent::To(goal) => {
                    grip.take(&pane, true, None).unwrap();
                    grip.let_go(Some(&goal));
                }
                Sent::Hidden(hidden) => super::super::that::hide(&pane, hidden),
            }
            pause(900);
            pane.title
        };
        let stands = |title: &str| {
            let window = desk::windows().into_iter().find(|window| window.title.contains(title)).unwrap();
            (window.geometry, window.is(state::MINIMIZED))
        };
        let (one, two) = (stands("one").0, stands("two").0);
        let beside = [1920 + (1920 - two[2]) / 2, (1080 - two[3]) / 2, two[2], two[3]];
        // The one on top goes to the middle of the next screen, and comes back.
        assert!(swipes(Vec2::RIGHT, false).contains("two"));
        assert_eq!((stands("two"), stands("one")), ((beside, false), (one, false)));
        assert!(swipes(Vec2::LEFT, false).contains("two"));
        assert_eq!(stands("two"), (two, false));
        // No screen lies on that side: out of sight, and back.
        assert!(swipes(Vec2::LEFT, false).contains("two"));
        assert!(stands("two").1);
        assert!(swipes(Vec2::RIGHT, false).contains("two"));
        assert_eq!(stands("two"), (two, false));
        // One after the other, and back in turn.
        assert_eq!([Vec2::RIGHT, Vec2::RIGHT, Vec2::LEFT, Vec2::LEFT].map(|way| swipes(way, false).contains("two")), [true, false, false, true]);
        assert_eq!((stands("two"), stands("one")), ((two, false), (one, false)));
        // Some time later the other way means what stands there by now, until nothing does.
        assert!(swipes(Vec2::RIGHT, false).contains("two"));
        assert!(swipes(Vec2::LEFT, true).contains("one"));
        assert_eq!((stands("two"), stands("one").1), ((beside, false), true));
        assert!(swipes(Vec2::RIGHT, true).contains("one"));
        assert_eq!((stands("two"), stands("one")), ((beside, false), (one, false)));
    }

    #[test]
    fn the_wheel_turns_the_window_the_hand_is_held_before() {
        let meant = |is: Option<isize>| Guess { meant: Meant { is, ..Meant::default() }, panes: vec![pane(1, [100, 100, 700, 500]), pane(2, [650, 100, 1300, 500]), pane(3, [2000, 0, 2050, 900])], ..Guess::default() };
        let (one, two, there) = (Some(Vec2::new(300., 300.)), Some(Vec2::new(900., 300.)), Vec2::new(1000., 400.));
        assert_eq!(meant(Some(2)).under(there, one), Some(there));
        assert_eq!(meant(Some(2)).under(there, None), Some(there));
        assert_eq!(meant(Some(2)).under(there, two), None);
        // Held a little beside it, or before its title. One that is hardly wider than its edges.
        assert_eq!(meant(Some(2)).under(Vec2::new(1400., 90.), one), Some(Vec2::new(1260., 140.)));
        assert_eq!(meant(Some(3)).under(there, one), Some(Vec2::new(2025., 400.)));
        assert_eq!(meant(None).under(there, one), None);
    }

    #[test]
    fn a_finger_means_the_window_it_points_at_and_not_the_one_it_brushes() {
        let panes = [pane(1, [100, 100, 700, 500]), pane(2, [650, 100, 1300, 500])];
        let began = Instant::now();
        let mut meant = Meant::default();
        let mut look = |ms: u64, x: f32, y: f32| meant.look(began + Duration::from_millis(ms), Vec2::new(x, y), &panes);
        assert_eq!(look(0, 400., 300.), Some(1));
        // For one look it slips over the edge.
        assert_eq!(look(33, 740., 300.), Some(1));
        assert_eq!(look(66, 690., 300.), Some(1));
        // Near the edge it takes a moment, well inside the other none.
        assert_eq!([look(99, 740., 300.), look(132, 740., 300.)], [Some(1); 2]);
        assert_eq!((1..12).map(|n| look(132 + n * 33, 740., 300.)).last(), Some(Some(2)));
        assert_eq!([look(520, 400., 300.), look(553, 900., 300.)], [Some(1), Some(2)]);
        // A little beside a window it is still meant, far from all of them none is.
        assert_eq!(look(600, 1450., 300.), Some(2));
        assert_eq!((1..40).map(|n| look(900 + n * 33, 2400., 1300.)).last(), Some(None));
        // The one on top is meant where they overlap; one that has closed no more.
        assert_eq!(Meant::default().look(began, Vec2::new(675., 300.), &panes), Some(1));
        assert_eq!(Meant { is: Some(7), says: vec![(7, 1.)], at: Some(began) }.look(began + Duration::from_millis(33), Vec2::new(900., 300.), &panes), Some(2));
    }

    #[test]
    fn what_he_throws_flies_to_the_next_screen_and_what_he_puts_down_stays() {
        let window = || held(pane(1, [2000, 600, 2800, 1100]));
        // Put down: it is where he let go of it.
        assert_eq!(carried(window(), [2100., 640.], [300., 0.], 700, 0), None);
        // Thrown: it is on the screen it flew to, in its own size, in the middle.
        assert_eq!(carried(window(), [2100., 640.], [1200., 0.], 400, 80), Some(Goal { rect: [4520, 657, 5320, 1157], part: Part::Own }));
        assert_eq!(carried(window(), [2300., 640.], [-1200., 20.], 400, 80).map(|goal| goal.rect), Some([140, 710, 940, 1210]));
        // No screen lies that way; and what has rested was not thrown.
        assert_eq!(carried(window(), [2100., 640.], [20., 900.], 400, 80).map(|goal| goal.rect), Some([2020, 1083, 2820, 1583]));
        assert_eq!(carried(window(), [2100., 640.], [1200., 0.], 400, 500).map(|goal| goal.rect), Some([2840, 600, 3640, 1100]));
        // Nor what he had only just taken: his hand went on from a click.
        assert_eq!(carried(window(), [2100., 640.], [800., 0.], 270, 0), None);
        let began = Instant::now();
        let goes = |mut held: Held, way: &[(f32, f32)]| {
            for (n, (x, ahead)) in way.iter().enumerate() {
                held.ahead.x = *ahead;
                held.goes(began + Duration::from_millis(n as u64 * 33), Vec2::new(2100. + x + ahead, 640.));
            }
            held
        };
        let lets_go = |way: &[(f32, f32)]| part_of(goes(window(), way).goal(began + Duration::from_millis(33 * way.len() as u64), true, &three()));
        // It stands while the fingers open.
        let evenly: Vec<(f32, f32)> = (0..20).map(|n| (90. * n.min(14) as f32, 0.)).collect();
        assert_eq!(lets_go(&evenly), Some(Part::Own));
        // Farther than a hand can go: he was seen in another place for a moment.
        let leaps = |by: f32| lets_go(&(0..16).map(|n: u32| (n as f32 + by * n.saturating_sub(13) as f32, 0.)).collect::<Vec<_>>());
        assert_eq!((leaps(250.), leaps(350.)), (Some(Part::Own), None));
        // He slowed down before he opened his fingers.
        assert_eq!(lets_go(&[0., 100., 200., 300., 400., 500., 600., 700., 800., 900., 1000., 1060., 1090., 1100.].map(|x| (x, 0.))), None);
        // Only the pointer leapt, on ahead of the finger.
        let leads: Vec<(f32, f32)> = (0..16).map(|n: u32| (40. * n as f32, 120. * n.saturating_sub(13) as f32)).collect();
        assert_eq!(lets_go(&leads), None);
        // While he still holds it he is not shown a throw.
        assert_eq!(goes(window(), &evenly).goal(began + Duration::from_millis(660), false, &three()), None);
    }

    #[test]
    fn a_window_that_filled_its_screen_fills_the_next() {
        let whole = || held(Found { fills: true, ..pane(1, [1080, 187, 3640, 1583]) });
        assert_eq!(carried(whole(), [2000., 300.], [2500., 200.], 900, 0), Some(Goal { rect: [3640, 187, 6200, 1627], part: Part::Whole }));
        assert_eq!(part_of(carried(whole(), [2000., 300.], [1200., 0.], 400, 60)), WHOLE);
        // On its own screen it only came loose; and hardly moved, it is as it was, like any other.
        assert_eq!(carried(held(pane(1, [2000, 188, 2800, 700])), [2100., 190.], [10., 0.], 300, 0), None);
        assert_eq!(part_of(carried(whole(), [2000., 600.], [300., 100.], 700, 0)).filter(|part| *part != Part::Own), None);
        assert_eq!(carried(whole(), [2000., 600.], [10., 5.], 300, 0), None);
        // Where the windows of its program always fill the screen, this one does too.
        let mut usual = held(pane(1, [2000, 600, 2800, 1100]));
        usual.usual = vec![Usual { on: "right".into(), at: None, times: 2. }];
        assert_eq!(part_of(carried(usual, [2100., 640.], [2200., 0.], 900, 0)), WHOLE);
    }

    #[test]
    fn at_an_edge_it_takes_that_part_of_the_screen() {
        let to = |x: f32, y: f32| {
            let from = [2100., 640.];
            carried(held(pane(1, [2000, 600, 2800, 1100])), from, [x - from[0], y - from[1]], 900, 0)
        };
        assert_eq!(part_of(to(2300., 190.)), WHOLE);
        assert_eq!(part_of(to(3636., 900.)), Some(Part::Of("Right")));
        assert_eq!(to(1085., 240.), Some(Goal { rect: [1080, 187, 2360, 885], part: Part::Of("TopLeft") }));
        // An upright screen is halved the other way.
        assert_eq!(to(4., 1500.), Some(Goal { rect: [0, 960, 1080, 1920], part: Part::Of("Bottom") }));
        assert_eq!(part_of(to(500., 700.)), Some(Part::Own));
    }

    #[test]
    fn its_sides_meet_the_screens_and_the_windows_beside_it() {
        let work = [1080, 187, 3640, 1583];
        // Wholly on the screen, in its own size.
        assert_eq!(settled([900, 1300, 1700, 1800], work, &[]), [1080, 1083, 1880, 1583]);
        // Beside another window, and not beside one that is elsewhere.
        assert_eq!(settled([1995, 400, 2795, 900], work, &[[1200, 300, 2010, 800]]), [2010, 400, 2810, 900]);
        assert_eq!(settled([1995, 900, 2795, 1300], work, &[[1200, 300, 2010, 800]]), [1995, 900, 2795, 1300]);
        // Sized: it fills the screen, or each side goes to the line it nearly reached.
        assert_eq!(part_of(fitted([1100, 200, 3600, 1570], work, &[])), WHOLE);
        assert_eq!(fitted([1300, 170, 2000, 900], work, &[[2020, 300, 2900, 920]]), Some(Goal { rect: [1300, 187, 2020, 920], part: Part::Own }));
        assert_eq!(fitted([1300, 400, 2000, 900], work, &[]), None);
        // Taken by two fingers and let go as it was, it stays.
        let sized = |was| Held { sized: true, was, ..held(pane(1, [1100, 200, 3600, 1570])) };
        assert_eq!(sized([1100, 200, 3600, 1570]).goal(Instant::now(), true, &three()), None);
        assert_eq!(part_of(sized([1200, 300, 3000, 1500]).goal(Instant::now(), true, &three())), WHOLE);
    }

    #[test]
    fn where_he_puts_the_windows_of_a_program_is_learnt() {
        let place = Some([360, 113, 1360, 713]);
        let mut all = learnt(Vec::new(), "right", place);
        // (About there is there. Once is no habit.)
        assert!(all[0].times < 1.5);
        all = learnt(all, "right", Some([400, 143, 1370, 743]));
        all = learnt(all, "main", None);
        assert_eq!((all.len(), all[0].at, all[0].times > 1.5), (2, Some([400, 143, 1370, 743]), true));
        let window = |again| Held { usual: all.clone(), again, ..held(pane(1, [2000, 600, 3000, 1200])) };
        assert_eq!(carried(window(false), [2100., 640.], [2100., -200.], 900, 0).map(|goal| goal.rect), Some([4040, 330, 5010, 930]));
        assert_eq!(carried(window(false), [2100., 640.], [1200., 0.], 400, 60).map(|goal| goal.rect), Some([4040, 330, 5010, 930]));
        // (That screen has become smaller since: it is still wholly on it.)
        let mut screens = three();
        (screens[2].rect, screens[2].work) = ([3640, 187, 4920, 907], [3640, 187, 4920, 907]);
        let mut thrown = window(false);
        let began = Instant::now();
        for ms in (0..=400).step_by(5) {
            thrown.goes(began + Duration::from_millis(ms), Vec2::new(2100. + 3. * ms as f32, 640.));
        }
        assert_eq!(thrown.goal(began + Duration::from_millis(460), true, &screens).map(|goal| goal.rect), Some([3950, 307, 4920, 907]));
        // Far from it he wants something else; and right after a wrong guess there is none.
        assert_eq!(carried(window(false), [2100., 640.], [3100., 400.], 900, 0).map(|goal| goal.rect), Some([5100, 1027, 6100, 1627]));
        assert_eq!(carried(window(true), [2100., 640.], [1200., 0.], 400, 60), None);
        // A new place takes over after a few times.
        for _ in 0..4 {
            all = learnt(all, "right", None);
        }
        assert_eq!(all[0].at, None);
    }
}
