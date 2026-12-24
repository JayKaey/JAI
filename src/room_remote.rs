//! Carries out what Sir's hands say (`gestures`), by his own list of gestures: the pointer and
//! windows at once on a thread of their own, the players, the volume, an answer and his orders
//! one after the other behind it. And he is shown new gestures here (`teach`).
#[cfg(not(windows))]
use crate::plasma as desk;
#[cfg(windows)]
use crate::win32 as desk;

use super::{
    aim::{Aim, Finger, Rings, Shown, Turn, View},
    gestures::{common, nearest, Act, Control, Deed, Lesson, Moves, Seen, Step},
    grip::Grip,
    hands::{Hand, Sign},
    lock, Event, Look, Session,
};
use crate::{
    audio_mixer,
    media::{self, MediaAction},
    monitors::{self, Monitor},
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
const STEPS: u8 = 4;
const EVERY: Duration = Duration::from_millis(8);

// ------------------------------------------------------------------------- his own views ----

/// What of his own the pointer is over that goes with a drag: a model, the globe, a simulation, a
/// chess piece, a slider. How much a point of the wheel enlarges it (0: not at all), and when it
/// said so last.
static UNDER: Mutex<Option<(eframe::egui::Id, f32, Instant)>> = Mutex::new(None);
/// The hand holds such a thing, not a window.
static HOLDS: AtomicBool = AtomicBool::new(false);
/// Points of the wheel in a notch of it, as egui counts them.
const NOTCH: f32 = 40.;

/// A view says of itself that a hand can take hold of it where the pointer is, and how much a
/// point of the wheel enlarges it (the logarithm; 0 for what has no size).
pub fn takes_hold(response: &eframe::egui::Response, here: bool, point: f32) {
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

/// Whether the hand holds one of his own views right now.
pub fn holds_view() -> bool {
    HOLDS.load(Ordering::Acquire)
}

/// Takes hold of what the pointer is over, to turn it (0) or to `size` it (how much a point of
/// the wheel enlarges it).
fn view(size: bool) -> Option<f32> {
    let (_, point, said) = (*lock(&UNDER)).filter(|(_, point, _)| !size || *point > 0.)?;
    let held = (said.elapsed() < Duration::from_secs(3)).then_some(if size { point } else { 0. });
    HOLDS.store(held.is_some(), Ordering::Release);
    held
}

// ------------------------------------------------------------------------- his gestures ----

const KEPT: &str = "hand_control";
static MOVES: Mutex<Option<Arc<Moves>>> = Mutex::new(None);

/// His gestures, as Sir set them.
pub fn moves() -> Arc<Moves> {
    let read = || {
        let mut moves: Moves = crate::kit::get(KEPT, "moves").and_then(|kept| serde_json::from_value(kept).ok()).unwrap_or_default();
        moves.all.retain(|gesture| !gesture.steps.is_empty());
        Arc::new(moves)
    };
    lock(&MOVES).get_or_insert_with(read).clone()
}

/// These are his gestures from now on.
pub fn keep(moves: Moves) -> Result<(), String> {
    crate::kit::put(KEPT, "moves", &serde_json::json!(moves))?;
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
}

/// What Sir has shown so far, and whether that is all of it. None: he shows nothing, or he is
/// not seen.
pub fn taught() -> Option<(Vec<Step>, bool)> {
    let now = super::session()?.now();
    let mut lesson = lock(&LESSON);
    let (lesson, asked) = lesson.as_mut()?;
    *asked = Instant::now();
    Some((lesson.steps(), lesson.over(now)))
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
/// Sir shows him his screens: he points at one ring after the other. Since when, and which
/// screens there are.
static RINGS: Mutex<Option<(Rings, Vec<Monitor>, Instant)>> = Mutex::new(None);
/// So long at most, whatever became of the camera.
const SHOWS: Duration = Duration::from_secs(300);
/// Points of the picture a point of the desktop has (X11's and KWin's differ on a screen that is
/// scaled).
static SCALE: AtomicU32 = AtomicU32::new(0);

/// The scale of the desktop, as his windows find it.
pub fn scaled(points: f32) {
    SCALE.store(points.to_bits(), Ordering::Relaxed);
}

fn known<R>(with: impl FnOnce(&mut Known) -> R) -> R {
    let kept = |what: &str| crate::kit::get(KEPT, what);
    let read = || (kept("aim").and_then(|aim| serde_json::from_value(aim).ok()).unwrap_or_default(), kept("view").and_then(|view| serde_json::from_value(view).ok()));
    with(lock(&KNOWN).get_or_insert_with(read))
}

/// How many places on his screens Sir has shown him, how many clicks taught him more, and the day
/// he was shown them. None: he was shown none.
pub fn screens_known() -> Option<(usize, usize, String)> {
    known(|(aim, _)| (aim.knows().0 > 0).then(|| (aim.knows().0, aim.knows().1, aim.day.clone())))
}

fn keep_known(now: Known) -> Result<(), String> {
    crate::kit::put(KEPT, "aim", &serde_json::json!(now.0))?;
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
    let was = std::mem::replace(&mut *lock(&RINGS), on.then(|| (Rings::new(now, &screens), screens, Instant::now())));
    if on || was.is_some() {
        crate::gui::refresh();
    }
}

/// The ring Sir is to point at: where on the desktop, how far it has closed, and the how manieth
/// of how many it is.
pub fn ring() -> Option<(Pos2, f32, (usize, usize))> {
    let rings = lock(&RINGS);
    let (rings, screens, _) = rings.as_ref().filter(|(.., since)| since.elapsed() < SHOWS)?;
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
}

pub(super) struct Remote {
    session: Arc<Session>,
    tools: ToolContext,
    control: Control,
    /// Where the hand that steers was last, and his other one beside it.
    place: Option<(Pos2, Option<Pos2>)>,
    finger: Finger,
    /// How the room stands in the picture now, how far off that was from the day he was shown the
    /// screens in the last looks, and what it comes to.
    view: Option<View>,
    turns: Vec<Vec2>,
    turn: Turn,
    /// His hand moved the pointer, and nobody has shown him the screens.
    guessed: bool,
    quick: mpsc::Sender<Act>,
}

/// Sir's hands among those he sees. First the one that steers already, near where it was
/// `before` (one nearer to where his other hand was is that one), else one that shows `start`,
/// or one that says something rather than one that rests at his chin, the larger first. Then his
/// other one. A hand nearer to someone else is theirs, and one as low as `floor` is at work on
/// the desk.
fn his<'a>(look: &Look, hands: &'a [Hand], sir: Option<usize>, before: Option<(Pos2, Option<Pos2>)>, floor: f32, start: Sign) -> [Option<&'a Hand>; 2] {
    let whose = |hand: &Hand| {
        let far = |i: &usize| {
            let person = &look.people[*i];
            let (centre, size) = person.face.map_or((person.rect.center_top(), person.rect.width() * 0.5), |face| (face.center(), face.height()));
            centre.distance(hand.palm()) / size.max(1.)
        };
        (0..look.people.len()).min_by(|a, b| far(a).total_cmp(&far(b)))
    };
    let mine: Vec<&Hand> = hands.iter().filter(|hand| hand.palm().y < floor && (look.people.is_empty() || sir.is_some() && whose(hand) == sir)).collect();
    let says = |hand: &Hand| hand.sign().map_or(0, |sign| if sign == start { 2 } else { u8::from(!common(sign)) });
    let larger = |a: &Hand, b: &Hand| a.size().total_cmp(&b.size());
    let main = match before {
        Some((before, beside)) => {
            let far = |hand: &Hand| hand.palm().distance(before);
            mine.iter().filter(|hand| far(hand) < 3. * hand.size() && beside.is_none_or(|beside| far(hand) <= hand.palm().distance(beside))).min_by(|a, b| far(a).total_cmp(&far(b)))
        }
        None => mine.iter().max_by(|a, b| match says(a).cmp(&says(b)) {
            Equal => larger(a, b),
            more => more,
        }),
    };
    let other = mine.iter().filter(|hand| main.is_some_and(|main| !std::ptr::eq(*main, **hand))).max_by(|a, b| -> Order { larger(a, b) });
    [main.copied(), other.copied()]
}

impl Remote {
    pub fn new(session: Arc<Session>, tools: ToolContext, rt: &Handle) -> Self {
        let ((quick, acts), (slow, later)) = (mpsc::channel(), unbounded_channel());
        rt.spawn(carry_out(session.clone(), tools.clone(), later, quick.clone()));
        let steered = session.clone();
        if let Err(e) = std::thread::Builder::new().name("jai-hand".into()).spawn(move || steer(&|what| note(&steered, what), &acts, &slow)) {
            tracing::warn!("[camera] The hand steers nothing: {e}");
        }
        Self { session, tools, control: Control::default(), place: None, finger: Finger::default(), view: None, turns: Vec::new(), turn: Turn::default(), guessed: false, quick }
    }

    /// A hand steers, or shows him something.
    pub fn held(&self) -> bool {
        self.control.held() || teaching()
    }

    /// The hands are to be followed in every picture.
    pub fn follows(&self) -> bool {
        self.held() || self.control.rising()
    }

    /// How the camera stands: the room in its picture beside the one of the day he was shown the
    /// screens. (One picture may have someone in the way: the middle one of three counts.)
    pub fn stands(&mut self, view: View, size: Vec2) {
        let then = known(|(_, then)| then.clone());
        if let Some(by) = then.and_then(|then| then.moved(&view)) {
            self.turns.push(by * size);
            if self.turns.len() > 3 {
                self.turns.remove(0);
            }
            let middle = |of: fn(&Vec2) -> f32| {
                let mut all: Vec<f32> = self.turns.iter().map(of).collect();
                all.sort_unstable_by(f32::total_cmp);
                all[all.len() / 2]
            };
            let by = Vec2::new(middle(|by| by.x), middle(|by| by.y));
            // (So little is as good as nothing.)
            let turn = Turn { by: if by.length() < size.x / 160. { Vec2::ZERO } else { by }, size };
            if (turn.by - self.turn.by).length() > size.x / 64. {
                tracing::info!("[camera] It stands elsewhere: the room is {:.0} by {:.0} points off", turn.by.x, turn.by.y);
            }
            self.turn = turn;
        }
        self.view = Some(view);
    }

    pub fn pending(&self) -> bool {
        self.control.pending() || teaching()
    }

    pub fn wants_both(&self) -> bool {
        self.control.wants_both() || teaching()
    }

    /// The hands of one picture, taken at `at`.
    pub fn see(&mut self, at: u64, look: &Look, hands: &[Hand], sir: Option<usize>, speaking: bool) {
        // (As low as his chest.)
        let floor = sir.and_then(|i| look.people[i].face).map_or(look.size.y * 0.8, |face| face.bottom() + face.height() * 2.2);
        let moves = moves();
        let [hand, other] = his(look, hands, sir, self.place.filter(|_| self.pending()), floor, moves.start);
        self.place = hand.map(|hand| (hand.palm(), other.map(Hand::palm))).or(self.place);
        let (mut seen, second) = (hand.map(Seen::of), other.map(Seen::of));
        let rings = ring().is_some();
        // (The day he is shown them is the one everything after it is held against.)
        let turn = if rings { Turn::default() } else { self.turn };
        let line = hand.and_then(|hand| self.finger.look(at, hand, sir.and_then(|i| look.people[i].eyes), turn));
        if teaching() {
            // (What he is shown steers nothing.)
            if self.control.held() {
                self.let_go();
            }
            if rings {
                self.shown(at, line.filter(|_| seen.is_some_and(|seen| seen.points())));
            } else if let Some((lesson, _)) = lock(&LESSON).as_mut() {
                lesson.look(at, seen, second);
            }
            return;
        }
        if let (Some(seen), Some(line), true) = (seen.as_mut(), line, self.control.held()) {
            seen.closing = self.finger.closing;
            let screens = monitors::recent();
            seen.aim = known(|(aim, _)| aim.map(&screens)).map(|map| (line, map.at(line)));
        }
        let mut acts = self.control.learn(at, &moves);
        acts.extend(self.control.update(at, seen, second, speaking));
        self.guessed |= acts.iter().any(|act| matches!(act, Act::Move(_)));
        self.carry(acts);
        if let Some(hand) = hand.filter(|_| self.control.held()) {
            let mut data = lock(&self.session.data);
            let last = data.doing.take().and_then(|doing| doing.last);
            data.doing = Some(Doing { deed: self.control.does().cloned(), step: self.control.step(), hand: hand.clone(), other: other.cloned(), last });
            drop(data);
            if !HELD.swap(true, Ordering::AcqRel) {
                crate::gui::refresh();
            }
        }
    }

    /// Sir points along `line` at the ring he sees.
    fn shown(&mut self, now: u64, line: Option<Vec2>) {
        let mut rings = lock(&RINGS);
        let shown = rings.as_mut().map(|(rings, ..)| rings.look(now, line));
        if !matches!(shown, Some(Shown::Done | Shown::GaveUp)) {
            return;
        }
        let over = rings.take().and_then(|(rings, screens, _)| rings.aim(&screens)).filter(|_| shown == Some(Shown::Done));
        drop(rings);
        crate::gui::refresh();
        let said = match (over, shown) {
            (Some(aim), _) => {
                (self.turns, self.turn) = (Vec::new(), Turn::default());
                match keep_known((aim, self.view.clone())) {
                    Ok(()) => "I know where your screens are now, Sir.",
                    Err(e) => {
                        tracing::warn!("[camera] Where the screens are could not be kept: {e}");
                        "I couldn't write that down, Sir."
                    }
                }
            }
            (None, Some(Shown::Done)) => again(&self.tools, "That didn't fit together, Sir. Shall I show the rings once more?"),
            _ => again(&self.tools, "I didn't see you point, Sir. Shall I show the rings once more?"),
        };
        let _ = self.tools.stark.events.send(StarkEvent::Say(said.into()));
    }

    /// The hand has no say: a game runs, Sir switched it off, or it is looked at for a question.
    pub fn let_go(&mut self) {
        let acts = self.control.let_go(self.session.now());
        self.carry(acts);
        self.place = None;
    }

    fn carry(&mut self, acts: Vec<Act>) {
        for act in acts {
            if let Act::Hold(on) = act {
                tracing::info!("[camera] {}", if on { "Sir's hand steers the PC" } else { "Sir's hand let go of the PC" });
                if !on {
                    HELD.store(false, Ordering::Release);
                    lock(&self.session.data).doing = None;
                    crate::gui::refresh();
                    self.offers();
                }
            }
            if !crate::platform::hands_off() {
                let _ = self.quick.send(act);
            }
        }
    }

    /// The first time his hand has moved the pointer he asks, once and never again, whether Sir
    /// will show him the screens.
    fn offers(&mut self) {
        if std::mem::take(&mut self.guessed) && !crate::platform::hands_off() && screens_known().is_none() && crate::kit::get(KEPT, "offered").is_none() {
            let _ = crate::kit::put(KEPT, "offered", &serde_json::json!(true));
            let _ = self.tools.stark.events.send(StarkEvent::Say(again(&self.tools, "Shall I learn where your screens are, Sir?").into()));
        }
    }
}

/// A yes to this question shows him the rings again.
fn again<'a>(tools: &ToolContext, question: &'a str) -> &'a str {
    tools.focus.note_offer(crate::focus::PendingOffer { tool: super::TOOL.into(), args: serde_json::json!({ "action": "calibrate" }), terminate: None });
    question
}

/// The card shows what the hand has just done.
fn note(session: &Session, what: &str) {
    if let Some(doing) = &mut lock(&session.data).doing {
        doing.last = Some((what.to_string(), Instant::now()));
    }
}

// ------------------------------------------------------------- the pointer and the windows ----

/// What the hand does to the pointer and to windows. Everything else goes on to `slow`.
fn steer(note: &dyn Fn(&str), acts: &mpsc::Receiver<Act>, slow: &UnboundedSender<Act>) {
    let mut grip = Grip::default();
    let (mut way, mut steps) = (Vec2::ZERO, 0);
    // (Where the pointer stands, once he put it there.)
    let mut stands: Option<Vec2> = None;
    // The view he holds: how much a point of the wheel enlarges it (0: he turns it), and how
    // large he has made it.
    let mut held: Option<(f32, f32)> = None;
    loop {
        let next = if steps == 0 { acts.recv().map_err(|_| RecvTimeoutError::Disconnected) } else { acts.recv_timeout(EVERY) };
        let act = match next {
            Ok(Act::Move(by)) => {
                if stands.take().is_some() {
                    way = Vec2::ZERO;
                }
                (way, steps) = (way + by, STEPS);
                None
            }
            Ok(Act::Point(to)) => {
                // (The first time it is there at once.)
                (way, steps) = stands.map_or((Vec2::ZERO, 1), |at| (to - at, STEPS));
                stands = stands.or(Some(to));
                None
            }
            Ok(act) => {
                // (Where it happens is where the hand is by now.)
                steps = steps.min(1);
                Some(act)
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if steps > 0 {
            // (Whole points. What is left of one goes with the next way.)
            let by = (way / f32::from(steps)).round();
            (way, steps) = (way - by, steps - 1);
            let went = match &mut stands {
                Some(at) => {
                    *at += by;
                    // (KWin counts in its own points, X11 in those of the screens.)
                    let scale = if cfg!(windows) { 1. } else { f32::from_bits(SCALE.load(Ordering::Relaxed)).max(1.) };
                    Some(desk::point((at.x / scale).into(), (at.y / scale).into()))
                }
                None => (by != Vec2::ZERO).then(|| desk::pointer(by.x.into(), by.y.into())),
            };
            if let Some(went) = went {
                if let Err(e) = went {
                    tracing::debug!("[camera] The pointer: {e}");
                }
                grip.moved();
            }
        }
        let Some(act) = act else { continue };
        let done = match &act {
            Act::Press(down) => desk::button(false, *down),
            Act::Scroll(notches) => desk::wheel((*notches).into()),
            Act::Take { carry, pointed } => {
                held = view(!carry).map(|point| (point, 1.));
                match held {
                    None => grip.take(*carry, *pointed),
                    Some(_) if *carry => desk::button(false, true),
                    Some(_) => Ok(()),
                }
            }
            Act::Size(by) => match &mut held {
                Some((point, was)) => desk::wheel((-(by / std::mem::replace(was, *by)).ln() / (*point * NOTCH)).into()),
                None => {
                    grip.size(*by);
                    Ok(())
                }
            },
            Act::Drop => {
                HOLDS.store(false, Ordering::Release);
                match held.take() {
                    None => grip.let_go(),
                    Some((point, _)) if point == 0. => desk::button(false, false),
                    Some(_) => Ok(()),
                }
            }
            Act::Hold(false) => {
                stands = None;
                grip.rest();
                Ok(())
            }
            Act::Does(deed) if clicks(deed) => {
                note(deed.name());
                click(*deed == Deed::RightClick).and_then(|_| {
                    if *deed == Deed::DoubleClick {
                        std::thread::sleep(Duration::from_millis(60));
                        return click(false);
                    }
                    Ok(())
                })
            }
            act => slow.send(act.clone()).map_err(|e| e.to_string()),
        };
        if let Err(e) = done {
            tracing::info!("[camera] Sir's hand asked for {act:?}: {e}");
        }
    }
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
                let learnt = known(|now| now.0.learn(*line, *at, &screens).then(|| now.clone()));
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
            Err(e) => tracing::info!("[camera] Sir's hand asked for {act:?}: {e}"),
        }
    }
}

/// Does what a gesture is for. Some: what that was.
async fn does(tools: &ToolContext, deed: &Deed) -> Result<Option<String>, String> {
    let play = |action| async move { media::execute(action).await.map(|_| ()) };
    let say = |name: &str, words: &str, quiet| tools.stark.events.send(StarkEvent::RunMacro { name: name.into(), steps: vec![words.into()], quiet }).map_err(|e| e.to_string());
    match deed {
        Deed::PlayPause => play(MediaAction::PlayPause).await?,
        Deed::Next => play(MediaAction::Next).await?,
        Deed::Previous => play(MediaAction::Previous).await?,
        Deed::Yes | Deed::No => {
            let Some(answer) = asked(deed) else { return Ok(None) };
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
fn asked(deed: &Deed) -> Option<&'static str> {
    let word = if *deed == Deed::Yes { "yes" } else { "no" };
    (crate::ask_first::would_answer(word) || crate::workshop::would_answer(word)).then_some(word)
}

/// A sign held up: Sir's own rules and protocols for it first. With none, what his gestures have
/// for it. It answers a question only once it has been up long enough to be meant.
async fn signed(session: &Session, tools: &ToolContext, sign: Sign) -> Option<Deed> {
    if crate::kit_notes::seen(tools, Event::Sign(sign)).await {
        return None;
    }
    let moves = moves();
    let deed = moves.sign(sign).or_else(|| moves.sign(nearest(sign)))?.clone();
    if matches!(deed, Deed::Yes | Deed::No) {
        asked(&deed)?;
        tokio::time::sleep(MEANT).await;
        lock(&session.data).hands.iter().flatten().any(|hand| hand.sign() == Some(sign)).then_some(())?;
    }
    Some(deed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room_camera::vision::Person;
    use eframe::egui::{pos2, vec2, Rect};

    fn person(x: f32) -> Person {
        Person { rect: Rect::from_center_size(pos2(x, 400.), vec2(200., 500.)), score: 0.9, face: Some(Rect::from_center_size(pos2(x, 200.), vec2(80., 100.))), eyes: None, print: Vec::new(), body: None }
    }

    fn hand(at: Pos2, size: f32) -> Hand {
        let mut points = [at; 21];
        points[9] = at - vec2(0., size);
        Hand { points, up: [true; 5], gap: 1., second: 1., facing: true, says: Sign::Palm.certain(), ..Hand::default() }
    }

    #[test]
    fn only_sirs_own_hands_steer() {
        let look = Look { size: vec2(1280., 720.), people: vec![person(300.), person(900.)], ..Look::default() };
        let mut hands = [hand(pos2(1000., 300.), 80.), hand(pos2(420., 300.), 60.), hand(pos2(200., 320.), 50.)];
        let x = |found: [Option<&Hand>; 2]| found.map(|hand| hand.map(|h| h.points[0].x));
        let his = |look: &Look, hands: &[Hand], sir, before| x(super::his(look, hands, sir, before, 600., Sign::Palm));
        // The visitor's hand is larger, and stays the visitor's.
        assert_eq!(his(&look, &hands, Some(0), None), [Some(420.), Some(200.)]);
        assert_eq!(his(&look, &hands, Some(1), None), [Some(1000.), None]);
        // The hand that steers keeps steering though his other one shows more clearly. Out of
        // view for a moment, it does not hand over to the other one far from it.
        assert_eq!(his(&look, &hands, Some(0), Some((pos2(210., 300.), None))), [Some(200.), Some(420.)]);
        assert_eq!(his(&look, &hands[..2], Some(0), Some((pos2(210., 300.), None))), [None, None]);
        // Nor to the other one close beside it: that one stood there a moment ago.
        let beside = Some((pos2(300., 270.), Some(pos2(415., 270.))));
        assert_eq!(his(&look, &hands[..2], Some(0), beside), [None, None]);
        assert_eq!(his(&look, &hands[..2], Some(0), beside.map(|(steers, _)| (steers, None))), [Some(420.), None]);
        // Nobody known as Sir: nobody steers. Nobody in view but a hand before the lens: his.
        assert_eq!(his(&look, &hands, None, None), [None, None]);
        let alone = Look { size: look.size, ..Look::default() };
        assert_eq!(his(&alone, &hands, None, None), [Some(1000.), Some(420.)]);
        // His larger hand rests at his chin, or on the desk: the raised one is meant.
        hands[1].says = Sign::Fist.certain();
        assert_eq!(his(&look, &hands, Some(0), None), [Some(200.), Some(420.)]);
        // It takes hold with another sign than the open hand: that one goes first.
        hands[1].says = Sign::Rock.certain();
        assert_eq!(x(super::his(&look, &hands, Some(0), None, 600., Sign::Rock)), [Some(420.), Some(200.)]);
        hands[1] = hand(pos2(420., 650.), 60.);
        assert_eq!(his(&look, &hands, Some(0), None), [Some(200.), None]);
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
