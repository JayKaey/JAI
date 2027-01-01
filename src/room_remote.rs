//! Carries out what Sir's hands say (`gestures`), by his own list of gestures: the pointer and
//! windows at once on a thread of their own, the players, the volume, an answer and his orders
//! one after the other behind it. And he is shown new gestures here (`teach`).
#[cfg(not(windows))]
use crate::plasma as desk;
#[cfg(windows)]
use crate::win32 as desk;

use super::{
    aim::{Aim, Finger, Posture, Reach, Rings, Shown, Turn, View},
    foresee::{Foresight, Learnt},
    gestures::{common, points, Act, Control, Deed, Lesson, Moves, Points, Seen, Step, Way},
    grip::Grip,
    guess::{Guess, Sent},
    hands::{Hand, Shape, Sign, PALM},
    lock, that, Event, Look, Session,
};
use crate::{
    audio_mixer,
    focus::FocusTracker,
    monitors::{self, Monitor},
    music,
    stark::StarkEvent,
    tools::ToolContext,
};
use eframe::egui::{Pos2, Vec2};
use std::{
    cmp::Ordering::{self as Order, Equal},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, RecvTimeoutError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::{
    runtime::Handle,
    sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender},
};

/// A hand holds the PC right now.
pub(super) static HELD: AtomicBool = AtomicBool::new(false);
/// How long a thumb stays up or down before it answers a question of his.
const MEANT: Duration = Duration::from_millis(700);
/// A way of the pointer is gone in so many steps, one every so often: the camera tells of a new
/// one thirty times a second, and the screen draws more often.
const STEPS: u8 = 7;
const EVERY: Duration = Duration::from_millis(5);

// ------------------------------------------------------------------------- his own views ----

/// What of his own the pointer is over that goes with a drag: a model, the globe, a simulation, a
/// chess piece, a slider. How much a point of the wheel enlarges it (0: not at all; `STAYS`:
/// that is his bare board), and when it said so last.
static UNDER: Mutex<Option<(eframe::egui::Id, f32, Instant)>> = Mutex::new(None);
const STAYS: f32 = -1.;
/// The hand holds such a thing, not a window; whether it turns.
static HOLDS: Mutex<Option<bool>> = Mutex::new(None);
/// Points of the wheel in a notch of it, as egui counts them.
const NOTCH: f32 = 40.;
/// A swipe rolls the page on by so many notches of the wheel: each time by this share of what is
/// left of them, and by a twentieth of one at least.
const PAGE: f32 = 8.;
const ROLLS: f32 = 0.035;

/// A view says of itself that a hand can take hold of it where the pointer is, and how much a
/// point of the wheel enlarges it (the logarithm; 0 for what has no size).
pub fn takes_hold(response: &eframe::egui::Response, here: bool, point: f32) {
    // (Fingers on Sir's phone can hold it as well.)
    crate::touch::offers(response, point);
    let mut under = lock(&UNDER);
    if here && response.hovered() {
        *under = Some((response.id, point, Instant::now()));
        drop(under);
        // (One that stands still says it again.)
        response.ctx.request_repaint_after(Duration::from_secs(2));
    } else if !response.dragged() && under.is_some_and(|(id, ..)| id == response.id) {
        *under = None;
    }
}

/// His board says that it stays where it is, whatever hand pinches there: under the pointer
/// nothing of his took hold since `frame`.
pub fn stays(ctx: &eframe::egui::Context, here: bool, frame: Instant) {
    let over = here && ctx.input(|i| i.pointer.hover_pos()).is_some();
    let mut under = lock(&UNDER);
    let board = under.is_some_and(|(_, point, _)| point == STAYS);
    if over && (board || under.is_none_or(|(.., said)| said < frame)) {
        *under = Some((eframe::egui::Id::NULL, STAYS, Instant::now()));
    } else if !over && board {
        *under = None;
    }
}

/// Whether the hand holds one of his own views right now, and whether that turns.
pub fn holds_view() -> Option<bool> {
    *lock(&HOLDS)
}

/// A view of his in the hand.
struct InHand {
    /// How much a point of the wheel enlarges it.
    point: f32,
    /// How large he has made it. None: he turns it, or carries it.
    size: Option<f32>,
    /// Where he took hold of what he turns.
    from: Option<Pos2>,
}

/// Takes hold of what the pointer is over, to turn it or to `size` it. Err: that is his board.
fn view(size: bool) -> Result<Option<InHand>, ()> {
    let Some((_, point, _)) = (*lock(&UNDER)).filter(|(.., said)| said.elapsed() < Duration::from_secs(3)) else { return Ok(None) };
    if point == STAYS && !size {
        return Err(());
    }
    let held = (if size { point > 0. } else { true }).then(|| InHand { point, size: size.then_some(1.), from: None });
    *lock(&HOLDS) = held.as_ref().map(|held| held.point > 0.);
    Ok(held)
}

// ------------------------------------------------------------------------- his gestures ----

const KEPT: &str = "hand_control";
/// How Sir's finger moves, as far as he has learnt it (`room_foresee::Learnt`), and what there is
/// to say about it: from how many ways, and how far off he is.
const FORESEES: &str = "foresees";
pub static FORESAW: Mutex<Option<(u64, [f32; 3])>> = Mutex::new(None);
/// What he was shown of the screens, in centimetres (`Aim`).
const SCREENS: &str = "desk";
static MOVES: Mutex<Option<Arc<Moves>>> = Mutex::new(None);

/// His gestures, as Sir set them.
pub fn moves() -> Arc<Moves> {
    let read = || {
        let mut moves = crate::kit::get(KEPT, "moves").and_then(|kept| serde_json::from_value::<Moves>(kept).ok()).unwrap_or_default().with_swipes();
        moves.all.retain(|gesture| !gesture.steps.is_empty());
        looks_out(&moves, None);
        Arc::new(moves)
    };
    lock(&MOVES).get_or_insert_with(read).clone()
}

/// He looks out for the signs of Sir's own that these gestures have, and for the one he is just
/// being shown.
fn looks_out(moves: &Moves, lesson: Option<&Lesson>) {
    let shown = lesson.and_then(|lesson| lesson.shape.clone());
    let mut shapes = moves.shapes_in_use();
    shapes.retain(|old| shown.as_ref().is_none_or(|new| new.sign != old.sign));
    super::hands::shapes(shapes.into_iter().chain(shown).collect());
}

/// These are his gestures from now on.
pub fn keep(moves: Moves) -> Result<(), String> {
    crate::kit::put(KEPT, "moves", &serde_json::json!(moves))?;
    looks_out(&moves, lock(&LESSON).as_ref().map(|(lesson, _)| lesson));
    *lock(&MOVES) = Some(Arc::new(moves));
    crate::gui::refresh();
    Ok(())
}

/// What Sir asked for aloud that the window of his gestures is to show.
pub enum Edit {
    /// All of them.
    List,
    /// A new one, for this: he is about to show it.
    Teach(Deed),
}

static EDIT: Mutex<Option<Edit>> = Mutex::new(None);

pub(super) fn edit(what: Edit) {
    *lock(&EDIT) = Some(what);
    crate::gui::refresh();
}

/// What he asked for, once.
pub fn to_edit() -> Option<Edit> {
    lock(&EDIT).take()
}

/// Sir is showing him a gesture: what he saw of it, and when that was last asked for.
static LESSON: Mutex<Option<(Lesson, Instant)>> = Mutex::new(None);

/// Sir shows him a gesture from now on, for as long as somebody asks for it (`taught`), or no
/// longer.
pub fn teach(on: bool) {
    *lock(&LESSON) = on.then(|| (Lesson::default(), Instant::now()));
    looks_out(&moves(), None);
}

/// Sir says that the sign he shows is one of his own, whatever it looks like.
pub fn is_new_sign() {
    if let Some((lesson, _)) = lock(&LESSON).as_mut() {
        lesson.is_new();
    }
    looks_out(&moves(), None);
}

/// What Sir has shown so far.
#[derive(Default)]
pub struct Taught {
    pub steps: Vec<Step>,
    /// That was all of it.
    pub over: bool,
    /// How much he has seen of a sign he does not know, of 1, and the sign once he has learnt it.
    pub learns: f32,
    pub shape: Option<Shape>,
    /// Sir says that it is one of his own (`is_new_sign`), and the one it cannot be told from.
    pub anew: bool,
    pub like: Option<Sign>,
}

/// None: he shows nothing, or he is not seen.
pub fn taught() -> Option<Taught> {
    let now = super::session()?.now();
    let mut lesson = lock(&LESSON);
    let (lesson, asked) = lesson.as_mut()?;
    *asked = Instant::now();
    Some(Taught { steps: lesson.steps(), over: lesson.over(now), learns: lesson.learns(), shape: lesson.shape.clone(), anew: lesson.anew, like: lesson.like })
}

/// Whether he is being shown one, or where Sir's screens are.
pub(super) fn teaching() -> bool {
    lock(&LESSON).as_ref().is_some_and(|(_, asked)| asked.elapsed() < Duration::from_secs(2)) || ring().is_some()
}

// ------------------------------------------------------------------- where his screens are ----

/// What he knows of where Sir points, and how the room stood in the camera's picture as he was
/// shown it.
type Known = (Aim, Option<View>);
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
/// How far beyond what the camera sees of his hand the pointer goes.
static REACH: Mutex<Reach> = Mutex::new(Reach::NONE);
/// Sir shows him his screens: he points at one ring after the other. Since when, and which
/// screens there are.
/// (With a watch of its own: he looks as long as they are there.)
static RINGS: Mutex<Option<(Rings, Vec<Monitor>, Instant, super::Glance)>> = Mutex::new(None);
/// So long at most, whatever became of the camera.
const SHOWS: Duration = Duration::from_secs(300);
/// Points of the picture a point of the desktop has (X11's and KWin's differ on a screen that is
/// scaled).
static SCALE: AtomicU32 = AtomicU32::new(0);

/// The scale of the desktop, as his windows find it.
pub fn scaled(points: f32) {
    SCALE.store(points.to_bits(), Ordering::Relaxed);
}

/// Points of the picture in one of those the pointer is set by: KWin counts in its own.
pub(super) fn scale() -> f32 {
    if cfg!(windows) { 1. } else { f32::from_bits(SCALE.load(Ordering::Relaxed)).max(1.) }
}

fn known<R>(with: impl FnOnce(&mut Known) -> R) -> R {
    let kept = |what: &str| crate::kit::get(KEPT, what);
    let read = || (kept(SCREENS).and_then(|aim| serde_json::from_value(aim).ok()).unwrap_or_default(), kept("view").and_then(|view| serde_json::from_value(view).ok()));
    with(lock(&KNOWN).get_or_insert_with(read))
}

/// How many places on his screens Sir has shown him, how many clicks taught him more, and the day
/// he was shown them. None: he was shown none.
pub fn screens_known() -> Option<(usize, usize, String)> {
    known(|(aim, _)| (aim.knows().0 > 0).then(|| (aim.knows().0, aim.knows().1, aim.day.clone())))
}

/// How many looks at a moving finger taught him where it goes next, and how far off he is by the
/// time the pointer gets there (centimetres): he of late, he as he was at first, and one who
/// foresees nothing.
pub fn foresees() -> Option<(u64, [f32; 3])> {
    lock(&FORESAW).map(|(looks, off)| (looks, off.map(|off| off * PALM)))
}

fn keep_known(now: Known) -> Result<(), String> {
    crate::kit::put(KEPT, SCREENS, &serde_json::json!(now.0))?;
    crate::kit::put(KEPT, "view", &serde_json::json!(now.1))?;
    *lock(&KNOWN) = Some(now);
    crate::gui::refresh();
    Ok(())
}

/// He is to know nothing of where Sir's screens are any more: the pointer goes as the hand goes.
pub fn forget_screens() -> Result<(), String> {
    keep_known(Known::default())
}

/// Sir shows him where his screens are, from now on or no longer.
pub fn calibrate(on: bool) {
    let screens = monitors::recent();
    let now = super::session().map_or(0, |session| session.now());
    let was = std::mem::replace(&mut *lock(&RINGS), on.then(|| (Rings::new(now, &screens), screens, Instant::now(), super::Glance::new())));
    if on || was.is_some() {
        crate::gui::refresh();
    }
}

/// The ring Sir is to point at: where on the desktop, how far it has closed, and the how manieth
/// of how many it is.
pub fn ring() -> Option<(Pos2, f32, (usize, usize))> {
    let mut rings = lock(&RINGS);
    if let Some(over) = rings.take_if(|(_, _, since, _)| since.elapsed() >= SHOWS) {
        // (With the last watch the camera goes off, and that takes its time.)
        std::thread::spawn(move || drop(over));
    }
    let (rings, screens, ..) = rings.as_ref()?;
    let (on, at, closed) = rings.ring()?;
    let [l, t, r, b] = screens.iter().find(|screen| screen.name == on)?.rect.map(|v| v as f32);
    Some((Pos2::new(l + (r - l) * at[0], t + (b - t) * at[1]), closed, rings.count()))
}

// ------------------------------------------------------------------------ whose hand it is ----

/// What his hands are doing, as the window and the card at the edge of the screen show it.
#[derive(Clone)]
pub struct Doing {
    /// What the PC does along with them.
    pub deed: Option<Deed>,
    /// A gesture of several steps that has begun: how many are done, and of how many.
    pub step: Option<(usize, usize)>,
    pub hand: Hand,
    pub other: Option<Hand>,
    /// What it did last, and when.
    pub last: Option<(String, Instant)>,
    /// It is only held up, and takes no hold: why.
    pub unsure: Option<&'static str>,
}

/// A hand held up among several people that is nobody's for all he sees. (Sir, 2026-12-27: what
/// keeps his hands out has to be shown, and why.)
static UNSURE: Mutex<Option<(Instant, Doing)>> = Mutex::new(None);

/// That hand, while it is held up. (A look may miss it.)
pub fn unsure() -> Option<Doing> {
    lock(&UNSURE).as_ref().filter(|(at, _)| at.elapsed() < Duration::from_millis(700)).map(|(_, doing)| doing.clone())
}

pub(super) struct Remote {
    session: Arc<Session>,
    tools: ToolContext,
    control: Control,
    /// Where the hand that steers was last and how large, and his other one beside it; and when.
    place: Option<(Pos2, f32, Option<Pos2>)>,
    placed: u64,
    still: Still,
    /// Since when his other hand has been doing the work.
    works: Option<u64>,
    /// The last look that was asked whose hand steers, and how many in a row said: not his.
    judged: (u64, u8),
    finger: Finger,
    /// How long after its picture a hand is read (milliseconds).
    late: f32,
    /// His hand moved the pointer, and nobody has shown him the screens.
    guessed: bool,
    /// What his hands did in one stroke (a click, a swipe) since somebody counted it.
    pub struck: Vec<&'static str>,
    quick: mpsc::Sender<Act>,
}

/// How the camera stands: the room in its picture now, how far off that was from the day he was
/// shown the screens in the last looks, and what it comes to.
#[derive(Default)]
struct Stands {
    view: Option<View>,
    turns: Vec<Vec2>,
    turn: Turn,
}

static STANDS: Mutex<Stands> = Mutex::new(Stands { view: None, turns: Vec::new(), turn: Turn { by: Vec2::ZERO, size: Vec2::ZERO } });

/// The room as it stands in the camera's picture now, beside the one of the day he was shown the
/// screens. (One picture may have someone in the way: the middle one of three counts.)
pub(super) fn stands(view: View, size: Vec2) {
    let by = known(|(_, then)| then.clone()).and_then(|then| then.moved(&view));
    let now = &mut *lock(&STANDS);
    if let Some(by) = by {
        now.turns.push(by * size);
        if now.turns.len() > 3 {
            now.turns.remove(0);
        }
        let middle = |of: fn(&Vec2) -> f32| {
            let mut all: Vec<f32> = now.turns.iter().map(of).collect();
            all.sort_unstable_by(f32::total_cmp);
            all[all.len() / 2]
        };
        let by = Vec2::new(middle(|by| by.x), middle(|by| by.y));
        // (So little is as good as nothing.)
        let turn = Turn { by: if by.length() < size.x / 160. { Vec2::ZERO } else { by }, size };
        if (turn.by - now.turn.by).length() > size.x / 64. {
            tracing::info!("[camera] It stands elsewhere: the room is {:.0} by {:.0} points off", turn.by.x, turn.by.y);
        }
        now.turn = turn;
    }
    now.view = Some(view);
}

/// From one picture to the next a hand goes no farther than this, in its own lengths.
const STEP: f32 = 3.;

/// So far his finger goes for the width of the main screen as long as Sir has not shown him where
/// that stands (centimetres): on films of him it is 32 to 45.
const WAY: f32 = 36.;

/// Where his hands are and how long each has been lying there: one on the desk looks like one
/// that points, all day long.
#[derive(Default)]
struct Still(Vec<Spot>);

struct Spot {
    palm: Pos2,
    /// Where it came to rest, and when.
    at: Pos2,
    since: u64,
    seen: u64,
}

impl Still {
    /// It lies there while it goes no farther than this (centimetres).
    const LIES: f32 = 2.5;

    fn near(&self, hand: &Hand) -> Option<usize> {
        let far = |i: &usize| self.0[*i].palm.distance(hand.palm());
        (0..self.0.len()).filter(|i| far(i) < hand.scale * 9.5).min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    fn look(&mut self, now: u64, hands: &[Hand]) {
        self.0.retain(|spot| now.saturating_sub(spot.seen) < 1500);
        for hand in hands {
            let palm = hand.palm();
            match self.near(hand) {
                Some(i) => {
                    let spot = &mut self.0[i];
                    if spot.at.distance(palm) > hand.scale * Self::LIES {
                        (spot.at, spot.since) = (palm, now);
                    }
                    (spot.palm, spot.seen) = (palm, now);
                }
                None => self.0.push(Spot { palm, at: palm, since: now, seen: now }),
            }
        }
    }

    /// Whether it joins what his other hand does: one that has been lying there for so long
    /// (milliseconds) does not, whatever its fingers seem to show, unless it has part in it
    /// already or is held `up`.
    fn joins(&self, now: u64, hand: &Hand, part: bool, up: bool) -> bool {
        const LAIN: u64 = 3000;
        part || up || self.long(now, hand) < LAIN
    }

    /// How long this hand has been lying where it is (milliseconds).
    fn long(&self, now: u64, hand: &Hand) -> u64 {
        self.near(hand).map(|i| &self.0[i]).filter(|spot| spot.at.distance(hand.palm()) <= hand.scale * Self::LIES).map_or(0, |spot| now.saturating_sub(spot.since))
    }
}

/// How far down a hand may be: so many faces below Sir's own, or that share of the picture.
fn deep(look: &Look, sir: Option<usize>, faces: f32, share: f32) -> f32 {
    sir.and_then(|i| look.people.get(i)?.face).map_or(look.size.y * share, |face| face.bottom() + face.height() * faces)
}

/// A hand held up where nothing carries it: not in his lap, not on the desk, not at his face.
fn held_up(look: &Look, sir: Option<usize>, hand: &Hand) -> bool {
    let faces = || look.people.iter().filter_map(|person| person.face);
    hand.palm().y < deep(look, sir, 1.2, 0.7) && !faces().any(|face| face.center().distance(hand.palm()) < face.height() * 1.2)
}

/// A hand that tells nothing: at his chin, on his knee.
fn rests(hand: &Hand) -> bool {
    hand.sign().is_none_or(|sign| matches!(sign, Sign::Palm | Sign::Fist))
}

/// Sir's hands among those he sees. First the one that steers already, near where it was
/// `before`, so many hand lengths off at most (one nearer to where his other hand was is that
/// one, and so is one that comes up to his face at rest), else one that shows `start`, or one
/// that says something rather than one that rests at his chin, the larger first. Then his other
/// one. A hand of someone else's is theirs, unless it steers already: it may hide his own face.
/// (In company it steers on no farther than a hand can have gone since the last picture.) One as
/// low as `floor` is at work on the desk. `held`: that one has hold already.
/// `lies`: how long a hand has been lying where it is. `gone`: how long the one that steers has
/// been out of sight. `turns`: his other one takes over if it does the work.
#[allow(clippy::too_many_arguments)]
fn his<'a>(look: &Look, hands: &'a [Hand], sir: Option<usize>, before: Option<(Pos2, f32, Option<Pos2>)>, held: bool, floor: f32, start: Sign, lies: &dyn Fn(&Hand) -> u64, gone: u64, turns: bool) -> [Option<&'a Hand>; 2] {
    let mine = |hand: &Hand| match look.whose(hand) {
        Some((who, _)) => Some(who) == sir,
        None => look.people.is_empty() && !look.company,
    };
    let led = |hand: &Hand| mine(hand) && (!look.company || look.whose(hand).is_some_and(|(_, arm)| arm));
    let step = match look.company {
        false => STEP,
        true if gone < 300 => (0.6 + gone as f32 / 45.).min(STEP),
        true => 0.,
    };
    let high = || hands.iter().filter(|hand| hand.palm().y < floor);
    let raised = |hand: &Hand| Seen::of(hand).starts(start) > 0.2;
    let says = |hand: &Hand| if raised(hand) { 2 } else { u8::from(hand.sign().is_some_and(|sign| !common(sign))) };
    let larger = |a: &Hand, b: &Hand| a.long().total_cmp(&b.long());
    let main = match before {
        Some((before, reach, beside)) => {
            let far = |hand: &Hand| hand.palm().distance(before);
            let chin = |hand: &Hand| {
                let faces = || look.people.iter().filter_map(|person| person.face);
                rests(hand) && faces().any(|face| face.center().distance(hand.palm()) < face.height() * 0.5)
            };
            let near = |hand: &Hand| far(hand) < hand.long() * if chin(hand) { STEP / 2. } else if led(hand) { reach } else { step };
            // (One that lay elsewhere while that one still steered is his other one.)
            let lay = |hand: &Hand| far(hand) > hand.scale * 5. && lies(hand) > gone + 200;
            high().filter(|hand| near(hand) && !lay(hand) && beside.is_none_or(|beside| far(hand) <= hand.palm().distance(beside))).min_by(|a, b| far(a).total_cmp(&far(b)))
        }
        None => high().filter(|hand| mine(hand) && (!held || lies(hand) < 700)).max_by(|a, b| match says(a).cmp(&says(b)) {
            Equal => larger(a, b),
            more => more,
        }),
    };
    // (A fold of his shirt he takes for a hand now and then, and is never sure of it.)
    let main = match main {
        Some(one) if one.sure < 0.7 => high().filter(|hand| mine(hand) && hand.sure > 0.9 && !rests(hand)).max_by(|a, b| -> Order { larger(a, b) }).or(main),
        _ => main,
    };
    // (While that one lies on the desk his other hand does the work: raised, higher up or nearer
    // to the camera.)
    let main = match main {
        Some(one) if held && turns && lies(one) > 700 => {
            let works = |hand: &Hand| lies(hand) < 300 && hand.sure > 0.7 && (raised(hand) || !rests(hand) && (hand.scale > one.scale * 1.25 || hand.palm().y < one.palm().y - hand.scale * 4.));
            high().filter(|hand| mine(hand) && works(hand)).max_by(|a, b| -> Order { larger(a, b) }).or(main)
        }
        _ => main,
    };
    // (Until one has hold the raised one goes first, whatever his other one at his chin seems to
    // show all the while.)
    let main = match main {
        Some(one) if !held && !raised(one) => high().filter(|hand| mine(hand) && raised(hand)).max_by(|a, b| -> Order { larger(a, b) }).or(main),
        _ => main,
    };
    // (In company his other one is his as well while it goes on from where it was.)
    let goes_on = |hand: &Hand| look.company && before.and_then(|(_, _, beside)| beside).is_some_and(|at| at.distance(hand.palm()) < hand.long() * step);
    let other = high().filter(|hand| (mine(hand) || goes_on(hand)) && main.is_some_and(|main| !std::ptr::eq(main, *hand))).max_by(|a, b| -> Order { larger(a, b) });
    [main, other]
}

/// In how many looks in a row an arm of somebody else's has led to the hand that steers.
fn strangers(look: &Look, hand: &Hand, sir: usize, before: u8) -> u8 {
    match look.whose(hand) {
        Some((who, true)) if who == sir => 0,
        Some((_, true)) => before + 1,
        _ => before,
    }
}

/// A hand that has been held up for half a second and cannot be told to be Sir's or somebody
/// else's, and why.
fn doubted<'a>(look: &Look, hands: &'a [Hand], sir: Option<usize>, lies: &dyn Fn(&Hand) -> u64) -> Option<(&'a Hand, &'static str)> {
    let why = |hand: &Hand| match (sir, look.whose(hand)) {
        (None, _) => Some("I can't make out your face"),
        (_, None) => Some("I can't tell if it's yours"),
        _ => None,
    };
    hands.iter().filter(|hand| look.company && raised(hand) && lies(hand) > 500).find_map(|hand| Some((hand, why(hand)?)))
}

/// Whether a hand shows the sign with which Sir's takes hold.
pub(super) fn raised(hand: &Hand) -> bool {
    Seen::of(hand).starts(moves().start) > 0.2
}

/// The hand that steered and was lost for more than a second may come back anywhere. One of
/// those `found` that is at rest is his other one.
fn back<'a>(found: [Option<&'a Hand>; 2], start: Sign) -> [Option<&'a Hand>; 2] {
    let idle = |hand: &Hand| rests(hand) && Seen::of(hand).starts(start) <= 0.2;
    match found {
        [Some(main), other] if idle(main) => [other.filter(|hand| !idle(hand)), Some(main)],
        found => found,
    }
}

impl Remote {
    pub fn new(session: Arc<Session>, tools: ToolContext, rt: &Handle) -> Self {
        let ((quick, acts), (slow, later)) = (mpsc::channel(), unbounded_channel());
        rt.spawn(carry_out(session.clone(), tools.clone(), later, quick.clone()));
        let steered = session.clone();
        // (A pointer that waits for its turn stutters: before everything else, as his windows.)
        let hand = move || {
            crate::platform::raise_thread_priority(false);
            steer(&|what| note(&steered, what), &acts, &slow);
        };
        if let Err(e) = std::thread::Builder::new().name("jai-hand".into()).spawn(hand) {
            tracing::warn!("[camera] The hand steers nothing: {e}");
        }
        *lock(&STANDS) = Stands::default();
        let learnt = crate::kit::get(KEPT, FORESEES).and_then(|kept| serde_json::from_value::<Learnt>(kept).ok());
        *lock(&FORESAW) = learnt.as_ref().map(|learnt| (learnt.ways, learnt.off));
        Self { session, tools, control: Control::default(), place: None, placed: 0, still: Still::default(), works: None, judged: (0, 0), finger: Finger::new(Foresight::of(learnt)), late: 15., guessed: false, struck: Vec::new(), quick }
    }

    /// A hand steers, or shows him something.
    pub fn held(&self) -> bool {
        self.control.held() || teaching()
    }

    /// The hands are to be followed in every picture.
    pub fn follows(&self) -> bool {
        self.held() || self.control.rising()
    }

    pub fn pending(&self) -> bool {
        self.control.pending() || teaching()
    }

    pub fn wants_both(&self) -> bool {
        self.control.wants_both() || teaching() && ring().is_none()
    }

    /// The one hand does its part of a gesture for both.
    pub fn waits_for_both(&self) -> bool {
        self.control.waits_for_both()
    }

    /// The card at the edge of the screen shows a hand that takes no hold, and why.
    pub fn doubts(&self, at: u64, look: &Look, hands: &[Hand], sir: Option<usize>) {
        let Some((hand, why)) = doubted(look, hands, sir, &|hand| self.still.long(at, hand)).filter(|_| !self.held()) else { return };
        let new = unsure().is_none();
        *lock(&UNSURE) = Some((Instant::now(), Doing { deed: None, step: None, hand: hand.clone(), other: None, last: None, unsure: Some(why) }));
        if new {
            crate::gui::refresh();
        }
    }

    /// What the PC does along with his hands, and whether it takes both.
    pub fn does(&self) -> Option<(&Deed, bool)> {
        self.control.does().map(|deed| (deed, self.control.both()))
    }

    /// Where the hand that steers was last, and how large it was there.
    pub fn place(&self) -> Option<(Pos2, f32)> {
        self.place.filter(|_| self.pending()).map(|(at, size, _)| (at, size))
    }

    /// Sir's hands among those of the picture taken at `at`: the one that steers, and his other one.
    pub fn his<'a>(&self, at: u64, look: &Look, hands: &'a [Hand], sir: Option<usize>) -> [Option<&'a Hand>; 2] {
        // (A hand that works in one look only was read wrong: the pointer would leap to it and
        // back.)
        const WORKS: u64 = 130;
        self.hands(at, look, hands, sir, self.works.is_some_and(|since| at.saturating_sub(since) >= WORKS))
    }

    /// `turns`: his other hand takes over if it does the work.
    fn hands<'a>(&self, at: u64, look: &Look, hands: &'a [Hand], sir: Option<usize>, turns: bool) -> [Option<&'a Hand>; 2] {
        // (As low as his chest. One that points already may go lower: down there is the lower
        // edge of his screens.)
        let floor = if self.follows() { deep(look, sir, 3.4, 1.) } else { deep(look, sir, 2.2, 0.8) };
        // (The longer it was out of sight, the further it has come: on film every second hand
        // that was lost for half a second is three of its lengths off, and one in ten is six.)
        let reach = STEP + at.saturating_sub(self.placed) as f32 / 125.;
        let (before, start) = (self.place.filter(|_| self.pending()).map(|(at, _, beside)| (at, reach, beside)), moves().start);
        // (One that carries something goes on with it.)
        let turns = turns && self.control.does().is_none_or(|does| matches!(does, Deed::Pointer));
        // (In company what he saw a while ago does not tell whose hand has come up since.)
        let sir = sir.filter(|_| !look.company || before.is_some() || at.saturating_sub(look.at) < 900);
        let found = his(look, hands, sir, before, self.held(), floor, start, &|hand| self.still.long(at, hand), at.saturating_sub(self.placed), turns);
        if before.is_none() && self.control.held() { back(found, start) } else { found }
    }

    /// The hands of one picture, taken at `at`.
    pub fn see(&mut self, at: u64, look: &Look, hands: &[Hand], sir: Option<usize>, speaking: bool) {
        // (He takes the mouse: it has the PC at once, until he raises his palm again.)
        if self.control.held() && super::grip::mouse_moves() {
            tracing::info!("[camera] Sir takes the mouse");
            return self.let_go();
        }
        let moves = moves();
        let [hand, other] = self.his(at, look, hands, sir);
        if let (Some(hand), Some(sir), true) = (hand, sir, look.company && look.at != self.judged.0) {
            self.judged = (look.at, strangers(look, hand, sir, self.judged.1));
            // (Once it has hold, a single look is not believed.)
            if self.judged.1 > u8::from(self.control.held()) {
                if self.control.held() {
                    tracing::info!("[camera] The hand that steers is somebody else's");
                }
                return self.let_go();
            }
        }
        let works = self.hands(at, look, hands, sir, true)[0].zip(hand).is_some_and(|(works, hand)| !std::ptr::eq(works, hand));
        self.works = works.then(|| self.works.unwrap_or(at));
        self.still.look(at, hands);
        // (No hand goes that far from one look to the next.)
        let far = |hand: &Hand| self.pending().then_some(self.place).flatten().is_some_and(|(was, long, _)| (hand.palm() - was).length() > long * (1.5 + at.saturating_sub(self.placed) as f32 / 125.));
        if self.control.held() && at.saturating_sub(self.placed) < 300 && hand.is_some_and(far) {
            self.control.changes_hands();
        }
        match hand {
            Some(hand) => (self.place, self.placed) = (Some((hand.palm(), hand.long(), other.map(Hand::palm))), at),
            // (After a second it may come back anywhere: the rings stand all round him.)
            None if at.saturating_sub(self.placed) > 1000 => (self.place, self.judged.1) = (None, 0),
            None => {}
        }
        let second = other.filter(|hand| self.still.joins(at, hand, self.control.both() || teaching(), held_up(look, sir, hand))).map(Seen::of);
        let mut seen = hand.map(Seen::of);
        let rings = ring().is_some();
        // (The day he is shown them is the one everything after it is held against.)
        let turn = if rings { Turn::default() } else { lock(&STANDS).turn };
        let stands = hand.map(|hand| self.finger.look(at, hand, sir.and_then(|i| look.people[i].eyes), look.size, turn));
        if teaching() {
            // (What he is shown steers nothing.)
            if self.control.held() {
                self.let_go();
            }
            if rings {
                self.shown(at, stands.filter(|_| hand.is_some_and(points)), hand.is_some());
            } else if let Some((lesson, _)) = lock(&LESSON).as_mut() {
                if hand.is_some_and(|hand| lesson.learn(at, hand, &moves)) {
                    looks_out(&moves, Some(lesson));
                }
                lesson.look(at, seen, second);
            }
            return;
        }
        if let (Some(seen), Some(hand), Some(stands), true) = (seen.as_mut(), hand, stands, self.control.held()) {
            seen.closing = self.finger.closing;
            self.late += (self.session.now().saturating_sub(at).min(75) as f32 - self.late) * 0.05;
            let [is, ahead] = self.finger.goes(at, CAMERA + self.late + (EVERY * STEPS.into()).as_millis() as f32);
            let screens = monitors::recent();
            seen.aim = known(|(aim, _)| aim.map(&screens)).zip(monitors::primary(&screens)).map(|(map, main)| {
                let (line, mut reach) = (map.line(stands), lock(&REACH));
                reach.follow(at, self.finger.reach(&map, main, look.size, turn), map.free(line));
                let to = map.at(line + is, &mut reach);
                seen.over = Some(map.at(map.line(self.finger.whole(hand, look.size, turn)), &mut { *reach }));
                Points { line, to, ahead: map.at(line + is + ahead, &mut reach) - to, hand: (PALM * map.far(line) * reach.times().max_elem()).max(1.), known: true }
            });
            // (He was not shown them yet: the pointer goes as far as Sir's finger would have it.)
            seen.aim = seen.aim.or_else(|| {
                let by = monitors::primary(&screens)?.width() as f32 / WAY * moves.speed;
                Some(Points { line: stands.finger(), to: (stands.finger() + is) * by, ahead: ahead * by, hand: PALM * by, known: false })
            });
        }
        self.control.near.clone_from(&lock(&super::targets::NEAR));
        if seen.as_ref().and_then(|seen| seen.aim).is_some_and(|aim| !aim.known) {
            match self.control.stands().zip(that::here()) {
                // (Its ways count in KWin's points.)
                Some((stands, here)) => self.control.near.iter_mut().for_each(|target| {
                    target.rect = (target.rect / scale()).translate(stands - here);
                    target.reach /= scale();
                }),
                None => self.control.near.clear(),
            }
        }
        let mut acts = self.control.learn(at, &moves);
        acts.extend(self.control.update(at, seen, second, speaking));
        self.struck.extend(self.control.drew());
        self.guessed |= acts.iter().any(|act| matches!(act, Act::Move(_)));
        self.carry(acts);
        if let Some(hand) = hand.filter(|_| self.control.held()) {
            let mut data = lock(&self.session.data);
            let last = data.doing.take().and_then(|doing| doing.last);
            data.doing = Some(Doing { deed: self.control.does().cloned(), step: self.control.step(), hand: hand.clone(), other: other.cloned(), last, unsure: None });
            drop(data);
            if !HELD.swap(true, Ordering::AcqRel) {
                crate::gui::refresh();
            }
        }
    }

    /// Sir points at the ring he sees (`Rings::look`). `here`: his hand is in the picture.
    fn shown(&mut self, now: u64, stands: Option<Posture>, here: bool) {
        let mut rings = lock(&RINGS);
        let shown = rings.as_mut().map(|(rings, ..)| rings.look(now, stands, here));
        if !matches!(shown, Some(Shown::Done | Shown::GaveUp)) {
            return;
        }
        let Some((over, screens, _, _watch)) = rings.take() else { return };
        drop(rings);
        let (done, of) = over.count();
        let out = over.left_out() + of - done;
        tracing::info!("[camera] Sir pointed at {} of {of} rings", of - out);
        let over = over.aim(&screens).filter(|_| shown == Some(Shown::Done));
        crate::gui::refresh();
        let said = match (over, shown) {
            (Some(aim), _) => {
                let view = {
                    let now = &mut *lock(&STANDS);
                    (now.turns, now.turn) = (Vec::new(), Turn::default());
                    now.view.clone()
                };
                match keep_known((aim, view)) {
                    // (`Reach`)
                    Ok(()) if out > 2 => "I know most of it now, Sir. I couldn't see your hand at the other rings. When you hold it at the edge of my picture, the pointer runs on to them.",
                    Ok(()) if self.session.always.load(Ordering::Acquire) || super::is_open() => "I know where your screens are now, Sir.",
                    Ok(()) => asks(&self.tools, "watch", "I know where your screens are now, Sir. Shall I start watching?"),
                    Err(e) => {
                        tracing::warn!("[camera] Where the screens are could not be kept: {e}");
                        "I couldn't write that down, Sir."
                    }
                }
            }
            (None, Some(Shown::Done)) => asks(&self.tools, "calibrate", "That didn't fit together, Sir. Shall I show the rings once more?"),
            _ => asks(&self.tools, "calibrate", "I didn't see you point, Sir. Shall I show the rings once more?"),
        };
        let _ = self.tools.stark.events.send(StarkEvent::Say(said.into()));
    }

    /// The hand has no say: a game runs, Sir switched it off, or it is looked at for a question.
    pub fn let_go(&mut self) {
        let acts = self.control.let_go(self.session.now());
        self.carry(acts);
        (self.place, self.judged.1) = (None, 0);
    }

    fn carry(&mut self, acts: Vec<Act>) {
        for act in acts {
            if let Act::Hold(on) = act {
                tracing::info!("[camera] {}", if on { "Sir's hand steers the PC" } else { "Sir's hand let go of the PC" });
                if !on {
                    HELD.store(false, Ordering::Release);
                    lock(&self.session.data).doing = None;
                    self.keeps();
                    crate::gui::refresh();
                    self.offers();
                }
            }
            self.struck.extend(match &act {
                Act::Does(deed) => Some(deed.name()),
                Act::Aside(_) => Some(Deed::Aside.name()),
                Act::Page(_) => Some(Deed::Page.name()),
                _ => None,
            });
            if !crate::platform::hands_off() {
                let _ = self.quick.send(act);
            }
        }
    }

    /// What he learnt of how Sir's finger moves is there the next day.
    fn keeps(&self) {
        let Some(learnt) = self.finger.foresight.learnt() else { return };
        *lock(&FORESAW) = Some((learnt.ways, learnt.off));
        if !crate::platform::hands_off() {
            let _ = crate::kit::put(KEPT, FORESEES, &serde_json::json!(learnt));
        }
    }

    /// The first time his hand has moved the pointer he asks, once and never again, whether Sir
    /// will show him the screens. (And once more of who was asked before 3.64.0: until then he
    /// refused screens that were shown to him well enough.)
    fn offers(&mut self) {
        const ASKED: u64 = 2;
        let asked = crate::kit::get(KEPT, "asked");
        if std::mem::take(&mut self.guessed) && !crate::platform::hands_off() && screens_known().is_none() && asked.as_ref().and_then(|asked| asked.as_u64()) != Some(ASKED) {
            let _ = crate::kit::put(KEPT, "asked", &serde_json::json!(ASKED));
            let question = if asked.is_some() { "I read your hands better now, Sir. Shall I learn your screens anew?" } else { "Shall I learn where your screens are, Sir?" };
            let _ = self.tools.stark.events.send(StarkEvent::Say(asks(&self.tools, "calibrate", question).into()));
        }
    }
}

/// A yes to this question does `action`.
fn asks<'a>(tools: &ToolContext, action: &str, question: &'a str) -> &'a str {
    tools.focus.note_offer(crate::focus::PendingOffer { tool: super::TOOL.into(), args: serde_json::json!({ "action": action }), terminate: None });
    question
}

/// The card shows what the hand has just done.
fn note(session: &Session, what: &str) {
    if let Some(doing) = &mut lock(&session.data).doing {
        doing.last = Some((what.to_string(), Instant::now()));
    }
}

// ------------------------------------------------------------- the pointer and the windows ----

/// So long a picture is under way before he has it (milliseconds). The hand has moved on by then,
/// and does while it is read and while the pointer takes its steps: he foresees that much
/// (`room_foresee`).
const CAMERA: f32 = 40.;

/// A hand that is held before a window tells so with every look. So long the last time counts.
const MEANS: Duration = Duration::from_millis(400);

/// What the hand does to the pointer and to windows. Everything else goes on to `slow`.
fn steer(note: &dyn Fn(&str), acts: &mpsc::Receiver<Act>, slow: &UnboundedSender<Act>) {
    let (mut grip, mut guess) = (Grip::default(), Guess::default());
    let (mut way, mut steps) = (Vec2::ZERO, 0);
    // (So far the pointer is ahead of the finger, and will be after its steps. So long is a hand.)
    let (mut ahead, mut long) = ([Vec2::ZERO; 2], 0.);
    // (Where the pointer stands, once he put it there.)
    let mut stands: Option<Vec2> = None;
    let mut pushes = false;
    // (What a hand is held before that may swipe, as long as it is and does nothing else.)
    let mut before: Option<(Instant, Vec2)> = None;
    let mut held: Option<InHand> = None;
    let mut rolls = 0f32;
    loop {
        let next = match steps {
            0 if rolls != 0. => acts.recv_timeout(EVERY),
            // (What he holds still is going nowhere any more.)
            0 if guess.waits() || before.is_some() => acts.recv_timeout(EVERY * 20),
            0 => acts.recv().map_err(|_| RecvTimeoutError::Disconnected),
            _ => acts.recv_timeout(EVERY),
        };
        // (Whatever the hand does next holds the page.)
        rolls = if next.is_ok() { 0. } else { rolls };
        let meant = before.is_some();
        before = match &next {
            Ok(Act::Means(to)) => Some((Instant::now(), *to / scale())),
            Ok(Act::Aside(_) | Act::Page(_) | Act::Scroll(_)) | Err(_) => before.filter(|(then, _)| then.elapsed() < MEANS),
            Ok(_) => None,
        };
        let passes = meant && before.is_none();
        if passes {
            guess.passes();
        }
        // (The frame goes. It does not leap to where the pointer happens to stand.)
        let idle = passes && next.is_err();
        let before = before.map(|(_, to)| to);
        let act = match next {
            Ok(Act::Means(_)) => None,
            Ok(Act::Move(by)) => {
                if stands.take().is_some() {
                    way = Vec2::ZERO;
                }
                if !std::mem::replace(&mut pushes, true) {
                    that::begins();
                }
                (way, steps) = (way + by, STEPS);
                None
            }
            Ok(Act::Point(to)) => {
                if let Some(at) = stands {
                    (way, steps) = (to - at, STEPS);
                } else {
                    // (The first time it is there at once.)
                    that::went(None);
                    (way, steps, stands) = (Vec2::ZERO, 1, Some(to));
                }
                None
            }
            Ok(Act::Carries { ahead: by, hand }) => {
                (ahead[1], long) = (by, hand);
                continue;
            }
            Ok(act) => {
                // (What is left of the way is gone at once.)
                steps = steps.min(1);
                Some(act)
            }
            Err(RecvTimeoutError::Timeout) => {
                if rolls != 0. {
                    let by = (rolls.abs() * ROLLS).max(0.05).min(rolls.abs()).copysign(rolls);
                    rolls = if desk::wheel(by.into()).is_ok() { rolls - by } else { 0. };
                }
                None
            }
            Err(RecvTimeoutError::Disconnected) => {
                guess.ends();
                grip.rest();
                return;
            }
        };
        if steps > 0 {
            // (Whole points. What is left of one goes with the next way.)
            let by = (way / f32::from(steps)).round();
            ahead[0] += (ahead[1] - ahead[0]) / f32::from(steps);
            (way, steps) = (way - by, steps - 1);
            let went = match &mut stands {
                Some(at) => {
                    *at += by;
                    that::went(Some(by / scale()));
                    Some(point_at(that::beside_the_corner(*at / scale())))
                }
                None => (by != Vec2::ZERO).then(|| {
                    let by = that::went(Some(by)).round();
                    super::grip::goes(by);
                    desk::pointer(by.x.into(), by.y.into())
                }),
            };
            if let Some(went) = went {
                if let Err(e) = went {
                    tracing::debug!("[camera] The pointer: {e}");
                }
                grip.moved();
            }
        }
        let pointer = stands.map(|at| at / scale()).or_else(that::here);
        let at = before.or(pointer);
        let Some(act) = act else {
            if let Some(at) = at.filter(|_| !idle) {
                let by = if stands.is_some() { scale() } else { 1. };
                guess.goes(at, before.is_some(), ahead[0] / by, long / by, grip.stands());
            }
            continue;
        };
        // (The wheel turns what is under the pointer: so that goes into the window the hand means.)
        if let Some(to) = before.filter(|_| matches!(act, Act::Page(_) | Act::Scroll(_))).and_then(|to| guess.under(to, pointer.or_else(|| that::pointer().ok()))) {
            that::went(None);
            stands = Some(to * scale());
            if let Err(e) = point_at(to) {
                tracing::debug!("[camera] The pointer: {e}");
            }
        }
        let done = match &act {
            Act::Press(down) => desk::button(false, *down),
            Act::Scroll(notches) => desk::wheel((*notches).into()),
            Act::Take { carry, pointed } => match view(!carry) {
                Err(()) if *pointed => Ok(()),
                Ok(Some(mut view)) => {
                    // (Where the finger has the pointer, it is back by itself.)
                    if *carry && view.point > 0. && stands.is_none() {
                        view.from = crate::window_physics::cursor_pos();
                    }
                    held = Some(view);
                    if *carry { desk::button(false, true) } else { Ok(()) }
                }
                _ => {
                    let at = at.or_else(|| that::pointer().ok().filter(|_| *pointed));
                    guess.takes(at, *pointed, *carry).map_or(Ok(()), |window| grip.take(&window, *carry, at))
                }
            },
            Act::Size(by) => match &mut held {
                Some(InHand { point, size: Some(was), .. }) => desk::wheel((-(by / std::mem::replace(was, *by)).ln() / (*point * NOTCH)).into()),
                _ => {
                    grip.size(*by);
                    Ok(())
                }
            },
            Act::Drop => {
                *lock(&HOLDS) = None;
                match held.take() {
                    None => {
                        grip.let_go(guess.lets_go(grip.stands()).as_ref());
                        Ok(())
                    }
                    Some(InHand { size: None, from, .. }) => desk::button(false, false).and_then(|_| {
                        // (However far he turned it, the next pinch finds it there again. It sees
                        // the button go up first, or it would turn back with the pointer.)
                        let Some(from) = from else { return Ok(()) };
                        std::thread::sleep(Duration::from_millis(30));
                        that::went(None);
                        pushes = false;
                        point_at((from / scale()).to_vec2())
                    }),
                    Some(_) => Ok(()),
                }
            }
            Act::Hold(on) => {
                (stands, pushes, ahead) = (None, false, [Vec2::ZERO; 2]);
                if *on {
                    that::forget();
                    grip.ready();
                    guess.begins();
                } else {
                    guess.ends();
                    grip.rest();
                }
                Ok(())
            }
            Act::Page(way) => {
                note(Deed::Page.name());
                // (It goes with the hand, as a page goes with a finger.)
                rolls = if *way == Way::Up { PAGE } else { -PAGE };
                Ok(())
            }
            Act::Aside(way) => {
                note(Deed::Aside.name());
                let way = match way {
                    Way::Left => Vec2::LEFT,
                    Way::Right => Vec2::RIGHT,
                    Way::Up => Vec2::UP,
                    _ => Vec2::DOWN,
                };
                match at.or_else(|| that::pointer().ok()).and_then(|at| guess.aside(at, way)) {
                    Some((window, Sent::To(goal))) => grip.take(&window, true, None).map(|_| grip.let_go(Some(&goal))),
                    Some((window, Sent::Hidden(hidden))) => {
                        that::hide(&window, hidden);
                        Ok(())
                    }
                    None => Err("there is no window".into()),
                }
            }
            Act::Does(deed) if clicks(deed) => {
                note(deed.name());
                let done = click(*deed == Deed::RightClick).and_then(|_| {
                    if *deed == Deed::DoubleClick {
                        std::thread::sleep(Duration::from_millis(60));
                        return click(false);
                    }
                    Ok(())
                });
                if let Some(at) = at {
                    guess.clicks(at);
                }
                done
            }
            act => slow.send(act.clone()).map_err(|e| e.to_string()),
        };
        if let Err(e) = done {
            tracing::info!("[camera] Sir's hand asked for {act:?}: {e}");
        }
    }
}

/// Puts the pointer there, in the desktop's points.
fn point_at(at: Vec2) -> Result<(), String> {
    super::grip::puts(at);
    desk::point(at.x.into(), at.y.into())
}

fn clicks(deed: &Deed) -> bool {
    matches!(deed, Deed::Click | Deed::DoubleClick | Deed::RightClick)
}

fn click(right: bool) -> Result<(), String> {
    desk::button(right, true)?;
    std::thread::sleep(Duration::from_millis(30));
    desk::button(right, false)
}

// ------------------------------------------------------------------------- everything else ----

/// The acts that take a moment, until the session ends. The volume follows a quick hand in one
/// step, not in ten.
async fn carry_out(session: Arc<Session>, tools: ToolContext, mut acts: UnboundedReceiver<Act>, quick: mpsc::Sender<Act>) {
    let mut level: Option<(f32, Instant)> = None;
    let mut next = None;
    loop {
        let act = match next.take() {
            Some(act) => act,
            None => tokio::select! {
                _ = session.stop.cancelled() => return,
                act = acts.recv() => match act {
                    Some(act) => act,
                    None => return,
                },
            },
        };
        let done = match &act {
            Act::Volume(by) => {
                let mut by = *by;
                while let Ok(more) = acts.try_recv() {
                    match more {
                        Act::Volume(more) => by += more,
                        other => {
                            next = Some(other);
                            break;
                        }
                    }
                }
                let now = match level.filter(|(_, at)| at.elapsed() < Duration::from_secs(2)) {
                    Some((level, _)) => level,
                    None => audio_mixer::master_state().await.map_or(0.5, |(level, _)| level),
                };
                let to = (now + by as f32 / 100.).clamp(0., 1.);
                level = Some((to, Instant::now()));
                audio_mixer::set_master_volume(to).await.map(|_| Some(format!("Volume {:.0} %", to * 100.)))
            }
            Act::Hush => tools.stark.events.send(StarkEvent::Hush).map(|_| Some("Quiet".into())).map_err(|e| e.to_string()),
            Act::Learn { line, at } => {
                let screens = monitors::recent();
                // (Who shoots at a target means the middle of it. Where the pointer ran on to, the
                // finger did not point.)
                let meant = crate::target_practice::meant(*at);
                let shown = lock(&REACH).back(meant.unwrap_or(*at));
                let learnt = shown.and_then(|at| {
                    known(|now| {
                        if let Some(off) = meant.and_then(|_| now.0.off(*line, at, &screens)) {
                            crate::target_practice::read(off);
                        }
                        now.0.learn(*line, at, &screens).then(|| now.clone())
                    })
                });
                learnt.map_or(Ok(None), |now| keep_known(now).map(|_| None))
            }
            Act::Does(deed) => does(&tools, deed).await,
            Act::Sign(sign) => match signed(&session, &tools, *sign).await {
                Some(deed) if clicks(&deed) => quick.send(Act::Does(deed)).map(|_| None).map_err(|e| e.to_string()),
                Some(deed) => does(&tools, &deed).await,
                None => Ok(None),
            },
            _ => Ok(None),
        };
        match done {
            Ok(Some(what)) => note(&session, &what),
            Ok(None) => {}
            Err(e) => {
                tracing::info!("[camera] Sir's hand asked for {act:?}: {e}");
                if matches!(act, Act::Does(Deed::PlayPause | Deed::Next | Deed::Previous)) {
                    note(&session, "No player answers");
                }
            }
        }
    }
}

/// Pauses what plays, and lets the same go on the next time: a video stays a video.
async fn pause_or_play(tools: &ToolContext) -> Result<(), String> {
    static PAUSED: Mutex<Option<music::NowPlaying>> = Mutex::new(None);
    let before = lock(&PAUSED).take();
    match music::now_playing().await.filter(|now| now.playing) {
        Some(now) if music::pause_one(&now).await => *lock(&PAUSED) = Some(now),
        None if match &before { Some(before) => music::resume_unchanged(before).await, None => false } => {}
        _ => return player(tools, "toggle").await,
    }
    Ok(())
}

/// (As "next song" does it: what plays, and Sonora by its own remote control.)
async fn player(tools: &ToolContext, action: &str) -> Result<(), String> {
    tools.music.control(&serde_json::json!({ "action": action })).await.map(|_| ())
}

/// Does what a gesture is for. Some: what that was.
async fn does(tools: &ToolContext, deed: &Deed) -> Result<Option<String>, String> {
    let say = |name: &str, words: &str, quiet| tools.stark.events.send(StarkEvent::RunMacro { name: name.into(), steps: vec![words.into()], quiet }).map_err(|e| e.to_string());
    match deed {
        Deed::PlayPause => pause_or_play(tools).await?,
        Deed::Next => player(tools, "next").await?,
        Deed::Previous => player(tools, "previous").await?,
        Deed::Yes | Deed::No => {
            let Some(answer) = asked(&tools.focus, *deed == Deed::Yes) else { return Ok(None) };
            tracing::info!("[camera] Sir's hand answers: {answer}");
            say("thumb", answer, false)?;
        }
        Deed::Order(order) if !order.trim().is_empty() => {
            tracing::info!("[camera] Sir's hand gives an order of his");
            say("gesture", order, !crate::protocols::wants_an_answer(order))?;
            return Ok(Some(order.clone()));
        }
        _ => return Ok(None),
    }
    Ok(Some(deed.name().into()))
}

/// The word a thumb says, while a question waits for it.
fn asked(focus: &FocusTracker, yes: bool) -> Option<&'static str> {
    let word = if yes { "yes" } else { "no" };
    (crate::ask_first::would_answer(word) || crate::workshop::would_answer(word) || focus.just_asked()).then_some(word)
}

/// The word his head says. (A nod is quickly made: it says yes to nothing that cannot be taken
/// back, nor to the Workshop. A shake says no to anything.)
fn nodded(focus: &FocusTracker, yes: bool) -> Option<&'static str> {
    let weighs = || crate::ask_first::weighs() || crate::workshop::would_answer("yes") || focus.just_offered().is_some_and(|offer| offer.terminate.is_some() || crate::ask_first::weighty(&offer.tool, &offer.args));
    asked(focus, yes).filter(|_| !yes || !weighs())
}

/// The questions that wait, by their moments: another question has another one.
pub(super) type Waits = (Option<std::time::Instant>, Option<std::time::Instant>, bool);

/// What waits that he may answer with his head.
pub(super) fn waits_for_a_nod(tools: &ToolContext) -> Option<Waits> {
    let waits = (crate::ask_first::waits_until(), tools.focus.asked_at(), crate::workshop::would_answer("no"));
    (moves().nods && waits != (None, None, false)).then_some(waits)
}

/// He has nodded, or shaken his head. Whether that was an answer.
pub(super) fn nods(tools: &ToolContext, yes: bool) -> bool {
    let Some(answer) = nodded(&tools.focus, yes) else { return false };
    tracing::info!("[camera] Sir's head answers: {answer}");
    tools.stark.events.send(StarkEvent::RunMacro { name: "nod".into(), steps: vec![answer.into()], quiet: false }).is_ok()
}

/// A sign held up: Sir's own rules and protocols for it first. With none, what his gestures have
/// for it. It answers a question only once it has been up long enough to be meant.
async fn signed(session: &Session, tools: &ToolContext, sign: Sign) -> Option<Deed> {
    if crate::kit_notes::seen(tools, Event::Sign(sign)).await {
        return None;
    }
    let deed = moves().sign(sign)?.clone();
    if matches!(deed, Deed::Yes | Deed::No) {
        asked(&tools.focus, deed == Deed::Yes)?;
        tokio::time::sleep(MEANT).await;
        lock(&session.data).hands.iter().flatten().any(|hand| hand.sign() == Some(sign)).then_some(())?;
    }
    Some(deed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room_camera::vision::Person;
    use crate::focus::PendingOffer;
    use eframe::egui::{pos2, vec2, Rect};
    use serde_json::json;

    /// A thumb and a head answer what he asks, "Shall I …?" too. But a nod deletes nothing, closes
    /// nothing and leaves the PC on.
    #[test]
    fn a_nod_says_yes_to_nothing_that_cannot_be_taken_back() {
        let focus = FocusTracker::new();
        let says = |focus: &FocusTracker| [asked(focus, true), nodded(focus, true), nodded(focus, false)];
        assert_eq!(says(&focus), [None; 3], "nobody has asked anything");
        let offer = |tool: &str, args, terminate: Option<&str>| focus.note_offer(PendingOffer { tool: tool.into(), args, terminate: terminate.map(Into::into) });
        offer("open_application", json!({ "app_name": "spotify" }), None);
        assert_eq!(says(&focus), [Some("yes"), Some("yes"), Some("no")]);
        offer("close_application", json!({ "app_name": "spotify" }), Some("spotify"));
        assert_eq!(says(&focus), [Some("yes"), None, Some("no")]);
        focus.clear_offer();
        for (tool, args, nods) in [
            ("open_application", json!({ "app_name": "spotify" }), Some("yes")),
            ("modify_or_delete_calendar_event", json!({ "action": "delete", "title": "Dentist" }), None),
            ("shutdown_jai", json!({}), None),
            ("discord_bot", json!({ "action": "send", "to": "Max", "message": "hi", "send_immediately": true }), None),
            ("github_installer", json!({ "action": "install", "target": "a/b", "confirmed": true }), None),
            ("close_application", json!({ "app_name": "spotify" }), None),
            ("reminders", json!({ "action": "cancel", "id": 1 }), None),
            ("file_helper", json!({ "action": "free_space", "what": "bin", "confirmed": true }), None),
            ("reminders", json!({ "action": "set", "text": "tea" }), Some("yes")),
            (crate::room_camera::TOOL, json!({ "action": "share" }), None),
            (crate::room_camera::TOOL, json!({ "action": "gestures", "on": true }), Some("yes")),
            (crate::away_mode::TOOL, json!({ "action": "digest" }), Some("yes")),
        ] {
            crate::ask_first::hold("an order", tool, &args, "Shall I?");
            assert_eq!(says(&focus), [Some("yes"), nods, Some("no")], "{tool}");
            crate::ask_first::drop_it();
        }
    }

    fn person(x: f32) -> Person {
        Person { rect: Rect::from_center_size(pos2(x, 400.), vec2(200., 500.)), score: 0.9, face: Some(Rect::from_center_size(pos2(x, 200.), vec2(80., 100.))), eyes: None, print: Vec::new(), body: None }
    }


    fn hand(at: Pos2, size: f32) -> Hand {
        let mut points = [at; 21];
        points[9] = at - vec2(0., size);
        Hand { points, scale: size / PALM, up: [true; 5], gap: 1., second: 1., facing: true, says: Sign::Palm.certain(), open: 1., ..Hand::default() }
    }

    fn shows(hand: &mut Hand, sign: Sign) {
        (hand.says, hand.open) = (sign.certain(), f32::from(sign == Sign::Palm));
    }

    /// With a friend beside him an arm tells whose hand it is, however near it is to another face.
    #[test]
    fn beside_a_friend_only_a_hand_on_sirs_arm_steers() {
        let with = |x: f32, wrists: [Pos2; 2]| {
            let mut body = [(Pos2::ZERO, 0.); 33];
            (body[15], body[16]) = ((wrists[0], 0.9), (wrists[1], 0.9));
            Person { body: Some(super::super::vision::Body(body)), ..person(x) }
        };
        let (low, size) = (|x: f32| pos2(x, 690.), vec2(1280., 720.));
        let two = |sir: Pos2, friend: Pos2| Look { size, people: vec![with(400., [sir, low(350.)]), with(800., [friend, low(900.)])], company: true, at: 1, ..Look::default() };
        let his = |look: &Look, hands: &[Hand], before, gone| super::his(look, hands, Some(0), before, true, 600., Sign::Palm, &|_| 0, gone, true).map(|hand| hand.map(|h| h.points[0].x));
        // Sir's hand before the friend's face, and the friend's before his.
        let (hands, crossed) = ([hand(pos2(760., 320.), 60.), hand(pos2(430., 330.), 60.)], two(pos2(770., 330.), pos2(425., 322.)));
        assert_eq!(his(&crossed, &hands, None, 0), [Some(760.), None]);
        assert_eq!(super::his(&crossed, &hands, None, None, true, 600., Sign::Palm, &|_| 0, 0, true).map(|hand| hand.is_some()), [false, false], "nobody is known as Sir");
        // No arm is seen to lead there, and it is about as near to both of them: nobody's.
        let asleep = two(low(450.), low(750.));
        assert_eq!(his(&asleep, &[hand(pos2(590., 300.), 60.)], None, 0), [None, None]);
        assert_eq!(his(&asleep, &[hand(pos2(440., 300.), 60.)], None, 0), [Some(440.), None], "right beside his own face");
        // His hand goes down, and the friend's beside it does not go on with what it held. One that
        // went as far as a hand can does, whoever is near to it.
        let steered = Some((pos2(600., 288.), 3., None));
        assert_eq!(his(&asleep, &[hand(pos2(700., 300.), 60.)], steered, 33), [None, None]);
        assert_eq!(his(&asleep, &[hand(pos2(660., 300.), 60.)], steered, 33), [Some(660.), None]);
        assert_eq!(his(&asleep, &[hand(pos2(610., 300.), 60.)], steered, 600), [None, None], "one that comes half a second later");
        // Both of Sir's do something: the second one goes on from where it was as well.
        let pair = [hand(pos2(600., 300.), 60.), hand(pos2(690., 300.), 50.)];
        assert_eq!(his(&asleep, &pair, Some((pos2(600., 288.), 3., Some(pos2(680., 290.)))), 33), [Some(600.), Some(690.)]);
        assert_eq!(his(&asleep, &pair, Some((pos2(600., 288.), 3., None)), 33), [Some(600.), None]);
        // Held up for a moment, the card says why it takes no hold: nobody can tell whose it is, or which of them is
        // Sir. Not while it is plainly the friend's, and not at once.
        let raised = [hand(pos2(590., 300.), 60.)];
        let says = |look: &Look, hands: &[Hand], sir, lies: u64| doubted(look, hands, sir, &|_| lies).map(|(_, why)| why);
        assert_eq!(says(&asleep, &raised, Some(0), 600), Some("I can't tell if it's yours"));
        assert_eq!(says(&asleep, &raised, None, 600), Some("I can't make out your face"));
        assert_eq!((says(&asleep, &raised, Some(0), 300), says(&crossed, &hands, Some(0), 600), says(&crossed, &hands, Some(1), 600)), (None, None, None));
        assert_eq!(says(&Look { company: false, ..asleep.clone() }, &raised, None, 600), None, "alone nothing of it");
        // On two arms at once the faces tell it, or nobody.
        assert_eq!(his(&two(pos2(430., 335.), pos2(425., 322.)), &hands, None, 0), [Some(430.), None]);
        assert_eq!(his(&two(pos2(602., 303.), pos2(598., 303.)), &[hand(pos2(600., 300.), 60.)], None, 0), [None, None]);
        // The friend has leant out of the picture, and a hand of theirs reaches in.
        let lone = |wrist: Pos2| Look { people: vec![with(400., [wrist, low(350.)])], ..two(low(450.), low(750.)) };
        assert_eq!(his(&lone(low(450.)), &[hand(pos2(640., 300.), 60.)], None, 0), [None, None]);
        assert_eq!(his(&lone(pos2(645., 306.)), &[hand(pos2(640., 300.), 60.)], None, 0), [Some(640.), None]);
        // Two looks in a row say that it is the friend's arm: it was the wrong hand.
        let wrong = two(low(450.), pos2(612., 305.));
        let steers = hand(pos2(610., 300.), 60.);
        let once = strangers(&wrong, &steers, 0, 0);
        assert_eq!((once, strangers(&wrong, &steers, 0, once)), (1, 2));
        assert_eq!(strangers(&asleep, &steers, 0, 1), 1, "no arm seen says nothing");
        assert_eq!(strangers(&two(pos2(612., 305.), low(750.)), &steers, 0, 1), 0);
    }

    #[test]
    fn only_sirs_own_hands_steer() {
        let look = Look { size: vec2(1280., 720.), people: vec![person(300.), person(900.)], ..Look::default() };
        let mut hands = [hand(pos2(1000., 300.), 80.), hand(pos2(420., 300.), 60.), hand(pos2(200., 320.), 50.)];
        let x = |found: [Option<&Hand>; 2]| found.map(|hand| hand.map(|h| h.points[0].x));
        let his = |look: &Look, hands: &[Hand], sir, before| x(super::his(look, hands, sir, before, true, 600., Sign::Palm, &|_| 0, 0, true));
        // The visitor's hand is larger, and stays the visitor's.
        assert_eq!(his(&look, &hands, Some(0), None), [Some(420.), Some(200.)]);
        assert_eq!(his(&look, &hands, Some(1), None), [Some(1000.), None]);
        // The hand that steers keeps steering though his other one shows more clearly. Out of
        // view for a moment, it does not hand over to the other one far from it.
        assert_eq!(his(&look, &hands, Some(0), Some((pos2(210., 300.), 3., None))), [Some(200.), Some(420.)]);
        assert_eq!(his(&look, &hands[..2], Some(0), Some((pos2(210., 300.), 3., None))), [None, None]);
        // It hides his face, or comes nearer to the visitor's: it steers on.
        assert_eq!(his(&look, &hands[1..], None, Some((pos2(210., 300.), 3., None))), [Some(200.), None]);
        assert_eq!(his(&look, &[hand(pos2(700., 300.), 60.)], Some(0), Some((pos2(560., 300.), 3., None))), [Some(700.), None]);
        assert_eq!(his(&look, &[hand(pos2(700., 300.), 60.)], Some(0), None), [None, None]);
        // After a third of a second it is the hand that went there meanwhile. An open one that
        // came up to his face is the other.
        let later = |x: f32| Some((pos2(x, 300.), 5.6, None));
        assert_eq!(his(&look, &hands[..2], Some(0), later(210.)), [Some(420.), None]);
        let mut chin = hand(pos2(300., 230.), 60.);
        assert_eq!(his(&look, &[chin.clone()], Some(0), later(100.)), [None, None]);
        shows(&mut chin, Sign::Point);
        assert_eq!(his(&look, &[chin], Some(0), later(100.)), [Some(300.), None]);
        // Nor to the other one close beside it: that one stood there a moment ago.
        let beside = Some((pos2(300., 270.), 3., Some(pos2(415., 270.))));
        assert_eq!(his(&look, &hands[..2], Some(0), beside), [None, None]);
        assert_eq!(his(&look, &hands[..2], Some(0), beside.map(|(steers, size, _)| (steers, size, None))), [Some(420.), None]);
        // Nobody known as Sir: nobody steers. Nobody in view but a hand before the lens: his.
        assert_eq!(his(&look, &hands, None, None), [None, None]);
        let alone = Look { size: look.size, ..Look::default() };
        assert_eq!(his(&alone, &hands, None, None), [Some(1000.), Some(420.)]);
        // (A friend was there a moment ago: it may be theirs.)
        assert_eq!(his(&Look { company: true, ..alone }, &hands, None, None), [None, None]);
        // His larger hand rests at his chin, or on the desk: the raised one is meant.
        shows(&mut hands[1], Sign::Fist);
        assert_eq!(his(&look, &hands, Some(0), None), [Some(200.), Some(420.)]);
        // So it is where that one is open as well, but not turned to the camera, or seems to
        // show something: he watches it, and goes over to the raised one as long as none has hold.
        shows(&mut hands[1], Sign::Palm);
        hands[1].facing = false;
        assert_eq!(his(&look, &hands, Some(0), None), [Some(200.), Some(420.)]);
        shows(&mut hands[1], Sign::Two);
        let chin = Some((pos2(420., 300.), 3., None));
        assert_eq!(x(super::his(&look, &hands, Some(0), chin, false, 600., Sign::Palm, &|_| 0, 0, false)), [Some(200.), Some(420.)]);
        assert_eq!(his(&look, &hands, Some(0), chin), [Some(420.), Some(200.)]);
        // It takes hold with another sign than the open hand: that one goes first.
        shows(&mut hands[1], Sign::Rock);
        assert_eq!(x(super::his(&look, &hands, Some(0), None, false, 600., Sign::Rock, &|_| 0, 0, false)), [Some(420.), Some(200.)]);
        hands[1] = hand(pos2(420., 650.), 60.);
        assert_eq!(his(&look, &hands, Some(0), None), [Some(200.), None]);
        // Lost for a while, the hand that steered comes back far from where it was: his fist at
        // his chin has not taken over meanwhile, however large.
        hands[1] = hand(pos2(420., 300.), 60.);
        shows(&mut hands[1], Sign::Fist);
        let returns = |hands: &[Hand]| x(back(super::his(&look, hands, Some(0), None, true, 600., Sign::Palm, &|_| 0, 0, false), Sign::Palm));
        shows(&mut hands[2], Sign::Point);
        assert_eq!(returns(&hands), [Some(200.), Some(420.)]);
        shows(&mut hands[2], Sign::Fist);
        assert_eq!(returns(&hands), [None, Some(420.)]);
        // A fold of his shirt, of which he is never sure, steered: his real hand takes over once
        // it shows something, and not from a hand he is sure of.
        let mut hands = [hand(pos2(420., 300.), 60.), hand(pos2(200., 320.), 50.)];
        (hands[0].sure, hands[1].sure) = (0.5, 0.98);
        let fold = Some((pos2(420., 300.), 3., None));
        assert_eq!(his(&look, &hands, Some(0), fold), [Some(420.), Some(200.)]);
        shows(&mut hands[1], Sign::Point);
        assert_eq!(his(&look, &hands, Some(0), fold), [Some(200.), Some(420.)]);
        hands[0].sure = 0.8;
        assert_eq!(his(&look, &hands, Some(0), fold), [Some(420.), Some(200.)]);
    }

    /// Pointing at the camera it is but a few pixels from the wrist to the knuckles. It is as near
    /// as before, and no smaller than his other one.
    #[test]
    fn a_hand_that_points_at_the_camera_goes_on_steering() {
        let look = Look { size: vec2(1280., 720.), people: Vec::new(), ..Look::default() };
        let hand = |x: f32, tall: f32, scale: f32| {
            let mut points = [pos2(x, 400.); 21];
            points[9].y -= tall;
            Hand { points, scale, says: Sign::Point.certain(), sure: 1., ..Hand::default() }
        };
        let hands = [hand(500., 4., 20.), hand(900., 120., 13.)];
        for before in [Some((pos2(460., 400.), STEP, None)), None] {
            let found = his(&look, &hands, None, before, before.is_some(), 720., Sign::Palm, &|_| 0, 33, false);
            assert_eq!(found.map(|hand| hand.map(|hand| hand.points[0].x)), [Some(500.), Some(900.)]);
        }
    }

    #[test]
    fn a_hand_that_lies_on_the_desk_steers_nothing_while_his_other_one_works() {
        let look = Look { size: vec2(1280., 720.), people: Vec::new(), ..Look::default() };
        let hand = |x: f32, y: f32, scale: f32, sign: Sign| {
            let mut points = [pos2(x, y); 21];
            points[9].y -= 60.;
            Hand { points, scale, says: sign.certain(), open: f32::from(sign == Sign::Palm), sure: 1., ..Hand::default() }
        };
        let x = |found: [Option<&Hand>; 2]| found.map(|hand| hand.map(|hand| hand.points[0].x));
        // His left hand lies on the desk and looks as if it pointed; the right one is about.
        let lying = hand(760., 640., 13., Sign::Point);
        let mut still = Still::default();
        for now in (0..3000).step_by(33) {
            let shakes = (now % 5) as f32;
            still.look(now, &[hand(760. + shakes, 640., 13., Sign::Point), hand(300. + now as f32 * 0.1, 400., 30., Sign::Point)]);
        }
        assert!(still.long(3000, &lying) > 2900 && still.long(3000, &hand(597., 400., 30., Sign::Point)) < 900);
        // One that has been lying there joins nothing the other one does, if it has no part in it
        // already. One that comes to it does, and one that is held up.
        assert!(!still.joins(3100, &lying, false, false) && still.joins(3100, &lying, true, false) && still.joins(3100, &lying, false, true));
        assert!(still.joins(3100, &hand(597., 400., 30., Sign::Pinch), false, false));
        assert_eq!([(1000., 400.), (1000., 700.)].map(|(x, y)| held_up(&look, None, &hand(x, y, 30., Sign::Pinch))), [true, false]);
        let his = |hands: &[Hand], before: (f32, f32), gone: u64, busy: bool| {
            let before = Some((pos2(before.0, before.1), STEP + gone as f32 / 125., None));
            x(super::his(&look, hands, None, before, true, 720., Sign::Palm, &|hand| still.long(3000, hand), gone, !busy))
        };
        // The one that steers is out of sight: the other does not take its place, now or later.
        for gone in [0, 300, 900] {
            assert_eq!(his(&[lying.clone()], (590., 400.), gone, false), [None, None]);
        }
        // It had taken it: his right hand has it back as soon as it shows something, unless the
        // other one carries a window meanwhile.
        let works = hand(620., 400., 30., Sign::Point);
        let both = [lying.clone(), works.clone()];
        assert_eq!(his(&both, (760., 640.), 0, false), [Some(620.), Some(760.)]);
        assert_eq!(his(&both, (760., 640.), 0, true), [Some(760.), Some(620.)]);
        // One that types while the other points and holds still takes nothing over.
        let types = hand(1000., 660., 14., Sign::Point);
        let points = hand(760., 640., 13., Sign::Point);
        assert_eq!(his(&[points, types], (760., 640.), 0, false), [Some(760.), Some(1000.)]);
        // Lost for longer than a second: one that lies there is not the one that comes back.
        let back = |hands: &[Hand]| x(super::his(&look, hands, None, None, true, 720., Sign::Palm, &|hand| still.long(3000, hand), 1500, true));
        assert_eq!(back(&[lying.clone()]), [None, None]);
        assert_eq!(back(&both), [Some(620.), Some(760.)]);
    }

    /// On a hidden KWin with the two windows of `grip`'s test: "one" of 600x400 stands at 100,100.
    #[cfg(not(windows))]
    #[test]
    #[ignore = "carries a real window: JAI_REAL_PLASMA=1 JAI_REAL_POINTER=1, on a hidden KWin only"]
    fn he_carries_the_window_he_points_at_to_where_he_points() {
        assert!(std::env::var_os("JAI_REAL_POINTER").is_some());
        let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
        let ((quick, acts), (slow, _later)) = (mpsc::channel(), unbounded_channel());
        std::thread::spawn(move || steer(&|_| {}, &acts, &slow));
        let one = || {
            pause(400);
            desk::windows().into_iter().find(|w| w.title == "one").expect("one").geometry
        };
        let [x, y, w, h] = one();
        let from = Vec2::new(200., 200.);
        quick.send(Act::Point(from)).unwrap();
        quick.send(Act::Take { carry: true, pointed: true }).unwrap();
        for step in 1..=20 {
            quick.send(Act::Point(from + Vec2::new(500., 260.) * step as f32 / 20.)).unwrap();
            pause(33);
        }
        quick.send(Act::Drop).unwrap();
        let there = one();
        println!("one: {there:?}");
        assert_eq!(there, [x + 500, y + 260, w, h]);
    }
}
