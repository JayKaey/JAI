//! Target practice (2026-12-24): targets come up in a window of his, one in every part of it,
//! and Sir shoots them with a pinch of his hand or a click of the mouse. J.A.I. learns as he
//! plays: who shoots at a target means its middle, so every shot of a hand he can aim by
//! (`room_aim`) tells him where that finger points. The window is `gui_target_practice.rs`.

use crate::pattern::{re, Regex};
use eframe::egui::{Pos2, Rect, Vec2};
use serde_json::{json, Value};
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const TOOL: &str = "target_practice";
/// The parts of the window, across and down: a round has one target for each.
const PARTS: [usize; 2] = [6, 4];
pub const TARGETS: usize = PARTS[0] * PARTS[1];
/// A shot so near to a target's edge still hits it (points).
const EDGE: f32 = 8.;

/// One target.
#[derive(Clone, Debug)]
pub struct Target {
    /// Its middle, as a part of the window, and how far it sways about it (points).
    place: Vec2,
    sways: Vec2,
    pub radius: f32,
    pub since: f64,
    lasts: f64,
}

impl Target {
    /// The one that begins a round, for as long as he likes.
    pub fn first(place: Vec2) -> Self {
        Self { place, sways: Vec2::ZERO, radius: 62., since: 0., lasts: f64::INFINITY }
    }

    pub fn at(&self, field: Rect, now: f64) -> Pos2 {
        field.min + self.place * field.size() + self.sways * ((now - self.since) * 1.6).sin() as f32
    }

    /// How much of its time is left.
    pub fn left(&self, now: f64) -> f32 {
        (1. - (now - self.since) / self.lasts).clamp(0., 1.) as f32
    }

    pub fn hit_by(&self, field: Rect, at: Pos2, now: f64) -> bool {
        (self.at(field, now) - at).length() <= self.radius + EDGE
    }
}

/// What became of a target, or of a shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Hit(u32),
    /// There was nothing: the nearest target's middle, and how far off that was.
    Missed(Option<(Pos2, f32)>),
    /// Its time was over.
    Gone,
}

#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub at: Pos2,
    pub radius: f32,
    pub when: f64,
    pub end: End,
}

#[derive(Default)]
pub struct Round {
    dice: u32,
    /// The parts of the window still to come, and when the next one may.
    parts: Vec<usize>,
    next: f64,
    pub up: Vec<Target>,
    pub marks: Vec<Mark>,
    /// Of every hit: how long it took (seconds), and how far from the middle it was (points).
    pub hits: Vec<(f32, f32)>,
    pub shots: usize,
    hand: usize,
    last: Option<(f64, Pos2)>,
    /// Hits in a row.
    pub row: u32,
    pub score: u32,
    /// Since when it is over, and the best score before it.
    pub over: Option<(f64, u32)>,
}

impl Round {
    pub fn new(seed: u32, now: f64) -> Self {
        let mut round = Self { dice: seed, parts: (0..TARGETS).collect(), next: now + 0.5, ..Self::default() };
        for i in (1..TARGETS).rev() {
            let j = (round.roll() * (i + 1) as f32) as usize;
            round.parts.swap(i, j.min(i));
        }
        round
    }

    /// Something from 0 to 1.
    fn roll(&mut self) -> f32 {
        self.dice = self.dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.dice >> 8) as f32 / (1 << 24) as f32
    }

    /// How many targets have come so far.
    pub fn came(&self) -> usize {
        TARGETS - self.parts.len()
    }

    /// Time goes on: who is not shot goes, and the next one comes.
    pub fn step(&mut self, field: Rect, now: f64) {
        for target in self.up.extract_if(.., |target| now - target.since > target.lasts) {
            self.marks.push(Mark { at: target.at(field, now), radius: target.radius, when: now, end: End::Gone });
            self.row = 0;
        }
        self.marks.retain(|mark| now - mark.when < 1.2);
        // (One at a time at first, then two, then three that sway.)
        let (most, radius, lasts, sways) = match self.came() {
            0..8 => (1, 56., 3.4, 0.),
            8..16 => (2, 48., 3.8, 0.),
            _ => (3, 44., 4.4, 34.),
        };
        if self.parts.is_empty() {
            if self.up.is_empty() && self.over.is_none() {
                self.over = Some((now, best()[usize::from(!self.by_hand())]));
            }
        } else if self.up.len() < most && now >= self.next {
            let part = self.parts.pop().unwrap_or_default();
            let mut within = |part: usize, of: usize| (part as f32 + 0.5 + (self.roll() - 0.5) * 0.4) / of as f32;
            let place = Vec2::new(within(part % PARTS[0], PARTS[0]), within(part / PARTS[0], PARTS[1]));
            let sways = Vec2::angled(self.roll() * TAU) * sways;
            // (In a small window they are small enough to stay in it, each in its part.)
            let radius = f32::min(radius, (field.size() / Vec2::new(PARTS[0] as f32, PARTS[1] as f32)).min_elem() * 0.4);
            self.up.push(Target { place, sways, radius, since: now, lasts });
            self.next = now + 0.3;
        }
    }

    /// Sir shoots at `at`, by hand or with the mouse. Whether he hit something. (None: that was
    /// the second click of a double one, which a hand's two quick shots become.)
    pub fn shoot(&mut self, field: Rect, at: Pos2, now: f64, hand: bool) -> Option<bool> {
        if self.last.replace((now, at)).is_some_and(|(then, there)| now - then < 0.2 && (there - at).length() < 12.) {
            return None;
        }
        self.shots += 1;
        self.hand += usize::from(hand);
        let off = |target: &Target| (target.at(field, now) - at).length();
        let nearest = (0..self.up.len()).min_by(|a, b| off(&self.up[*a]).total_cmp(&off(&self.up[*b])));
        let Some(i) = nearest.filter(|i| self.up[*i].hit_by(field, at, now)) else {
            let nearest = nearest.map(|i| (self.up[i].at(field, now), off(&self.up[i])));
            self.marks.push(Mark { at, radius: 0., when: now, end: End::Missed(nearest) });
            self.row = 0;
            return Some(false);
        };
        let target = self.up.remove(i);
        let off = off(&target);
        // (For its time and for its middle as much again and a half; a tenth more for each hit in a row.)
        let points = 50. + 75. * target.left(now) + 75. * (1. - off / (target.radius + EDGE));
        let points = (points * (1. + 0.1 * self.row.min(10) as f32)).round() as u32;
        self.row += 1;
        self.score += points;
        self.hits.push(((now - target.since) as f32, off));
        self.marks.push(Mark { at: target.at(field, now), radius: target.radius, when: now, end: End::Hit(points) });
        Some(true)
    }

    /// Whether his hand did it, not the mouse.
    pub fn by_hand(&self) -> bool {
        self.hand * 2 > self.shots
    }

    /// A hit on the whole: how long it took, how far from the middle it was.
    pub fn hit(&self) -> Option<(f32, f32)> {
        let n = self.hits.len() as f32;
        (n > 0.).then(|| (self.hits.iter().map(|hit| hit.0).sum::<f32>() / n, self.hits.iter().map(|hit| hit.1).sum::<f32>() / n))
    }
}

// ------------------------------------------------------------------------- the window's ----

static OPEN: AtomicBool = AtomicBool::new(false);
static CHANGES: AtomicU64 = AtomicU64::new(0);
/// None: the target that begins one waits.
static ROUND: Mutex<Option<Round>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn round() -> MutexGuard<'static, Option<Round>> {
    lock(&ROUND)
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

pub fn version() -> u64 {
    CHANGES.load(Ordering::Acquire)
}

pub fn close() {
    OPEN.store(false, Ordering::Release);
    *round() = None;
    crate::gui::refresh();
}

fn open() {
    *round() = None;
    OPEN.store(true, Ordering::Release);
    CHANGES.fetch_add(1, Ordering::AcqRel);
    crate::gui::refresh();
}

/// His best scores: by hand, and with the mouse. (Read once: the window shows them in every frame.)
static BEST: Mutex<Option<[u32; 2]>> = Mutex::new(None);

pub fn best() -> [u32; 2] {
    *lock(&BEST).get_or_insert_with(|| crate::kit::get(TOOL, "best").and_then(|best| serde_json::from_value(best).ok()).unwrap_or_default())
}

/// Keeps a score if it is his best.
pub fn keep(score: u32, by_hand: bool) {
    let mut best = best();
    let best_so = &mut best[usize::from(!by_hand)];
    if score > *best_so {
        *best_so = score;
        *lock(&BEST) = Some(best);
        if let Err(e) = crate::kit::put(TOOL, "best", &json!(best)) {
            tracing::warn!("[camera] The best score at target practice: {e}");
        }
    }
}

// ----------------------------------------------------------------- what he learns by it ----

/// The targets on the desktop as they stand now: middle and radius, in its points.
static STAND: Mutex<Option<(Instant, Vec<(Vec2, f32)>)>> = Mutex::new(None);
/// How far from a target's middle he had read Sir's finger, shot by shot, before Sir put the
/// pointer right.
static READ: Mutex<Vec<f32>> = Mutex::new(Vec::new());

pub fn stand(targets: Vec<(Vec2, f32)>) {
    *lock(&STAND) = Some((Instant::now(), targets));
}

/// What Sir meant who shot at `at`, a point of the desktop: the middle of the target there.
pub fn meant(at: Vec2) -> Option<Vec2> {
    let stand = lock(&STAND);
    let (_, targets) = stand.as_ref().filter(|(seen, _)| seen.elapsed() < Duration::from_millis(500))?;
    let off = |(middle, radius): &(Vec2, f32)| (*middle - at).length() / radius;
    targets.iter().filter(|target| off(target) < 2.).min_by(|a, b| off(a).total_cmp(&off(b))).map(|(middle, _)| *middle)
}

pub fn read(off: f32) {
    lock(&READ).push(off);
}

/// A round begins: what he reads from now on counts.
pub fn begins() {
    lock(&READ).clear();
}

/// How far off he read Sir's finger in the first third of the round, and in the last.
pub fn learnt() -> Option<(f32, f32)> {
    let read = lock(&READ);
    let third = read.len() / 3;
    let mean = |some: &[f32]| some.iter().sum::<f32>() / some.len() as f32;
    (third >= 2).then(|| (mean(&read[..third]), mean(&read[read.len() - third..])))
}

// ------------------------------------------------------------------------------ the tool ----

/// "Start target practice", "let me shoot some targets", "Zielübung"; "stop the target practice";
/// "what's my best score at target practice?". `s`: the fast path's normalised phrase.
pub fn command(s: &str) -> Option<Value> {
    static GAME: &str = concat!(
        r"(?:target (?:practi[cs]e|training|shooting)|(?:repulsor|aim|aiming|shooting|pointing) (?:practi[cs]e|training|trainer|range|game)",
        r"|shooting gallery|ziel ?(?:übung(?:en)?|training|schie(?:ß|ss)en)|schie(?:ß|ss) ?(?:übung(?:en)?|training|stand)|repulsortraining)"
    );
    static START: LazyLock<Regex> = LazyLock::new(|| {
        re(&format!(
            concat!(
                r"^(?:(?:lets|let us|let me|can we|can i|could we|i want to|i would like to|id like to|please|bitte|now|jetzt|start|begin|open|activate|do|play|have|run|launch|show me|give me",
                r"|starte?|öffne|mach|beginne?|spiele?|spielen wir|lass uns|lass mich|ich will|ich möchte)\s+)*",
                r"(?:(?:(?:a|an|some|the|another|one more|my|new|round of|eine?|einen|das|die|den|noch|neue|runde|etwas|ein bisschen)\s+)*{game}",
                r"|(?:practi[cs]e|train) (?:my )?(?:aim|aiming|pointing|shooting)|shoot (?:at )?(?:some |a few )?targets|(?:zielen|schie(?:ß|ss)en) üben)",
                r"(?:\s+(?:machen|üben|trainieren|spielen|starten|öffnen|please|now|again|bitte|jetzt|for me))*$"
            ),
            game = GAME
        ))
    });
    static STOP: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^(?:please |bitte )?(?:stop|end|close|quit|finish|exit|stopp|stoppe|beende|schlie(?:ß|ss)e?) (?:the |my |das |die |den )?{GAME}(?: please| bitte)?$")));
    static BEST: LazyLock<Regex> =
        LazyLock::new(|| re(&format!(r"^(?:whats|what is|what was|tell me|how good is|wie ist|was ist) (?:my |mein(?:e)? )?(?:best |high |highest |beste[rsn]? |höchste[rsn]? )?(?:score|record|result|punktzahl|rekord|ergebnis) (?:at|in|for|on|bei der|beim|im) (?:the )?{GAME}$")));
    let action = match s.trim() {
        s if START.is_match(s) => "start",
        s if STOP.is_match(s) => "stop",
        s if BEST.is_match(s) => "best",
        _ => return None,
    };
    Some(json!({ "action": action }))
}

pub fn run(args: &Value) -> Result<String, String> {
    use crate::kit::say;
    match args["action"].as_str().unwrap_or("start") {
        "start" => {
            open();
            Ok(say("The first target stands in the middle.", "Targets are up, Sir."))
        }
        "stop" if is_open() => {
            close();
            Ok(say("Target practice is closed.", "Closed."))
        }
        "stop" => Err("There is no target practice open, Sir.".into()),
        "best" => Ok(match best() {
            [0, 0] => "You haven't finished a round yet, Sir.".into(),
            [hand, 0] => format!("Your best is {hand} points by hand, Sir."),
            [0, mouse] => format!("Your best is {mouse} points with the mouse, Sir."),
            [hand, mouse] => format!("Your best is {hand} points by hand and {mouse} with the mouse, Sir."),
        }),
        other => Err(format!("Target practice has no '{other}': start, stop or best.")),
    }
}

#[cfg(test)]
pub fn forget_best() {
    *lock(&BEST) = None;
    let _ = crate::kit::remove(TOOL, "best");
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    const FIELD: Rect = Rect { min: pos2(10., 60.), max: pos2(1810., 1080.) };

    /// A round by the clock, 60 frames a second: `sir` shoots or not in each.
    fn played(mut sir: impl FnMut(&mut Round, f64)) -> Round {
        let mut round = Round::new(7, 100.);
        for frame in 0..60 * 200 {
            let now = 100. + f64::from(frame) / 60.;
            round.step(FIELD, now);
            assert!(round.up.len() <= 3);
            if round.over.is_some() {
                return round;
            }
            sir(&mut round, now);
        }
        panic!("it never ended: {} came, {} are up", round.came(), round.up.len());
    }

    #[test]
    fn a_round_has_a_target_in_every_part_of_the_window() {
        let _one = crate::kit::test_lock();
        let mut parts = Vec::new();
        let round = played(|round, now| {
            let Some(target) = round.up.iter().find(|target| now - target.since > 0.6) else { return };
            let at = target.at(FIELD, now);
            assert!(FIELD.shrink(target.radius).contains(at), "{at:?} is cut off");
            let part = target.place * Vec2::new(PARTS[0] as f32, PARTS[1] as f32);
            parts.push((part.x as usize, part.y as usize));
            assert_eq!(round.shoot(FIELD, at, now, true), Some(true));
        });
        parts.sort();
        parts.dedup();
        assert_eq!((parts.len(), round.hits.len(), round.shots, round.row), (TARGETS, TARGETS, TARGETS, TARGETS as u32));
        assert!(round.by_hand() && (5_000..10_000).contains(&round.score), "{}", round.score);
        let (took, off) = round.hit().unwrap();
        assert!((0.6..0.7).contains(&took) && off < 0.1, "{took} {off}");
    }

    #[test]
    fn who_is_not_shot_goes_and_a_miss_ends_the_row() {
        let _one = crate::kit::test_lock();
        let round = played(|_, _| {});
        assert_eq!((round.hits.len(), round.score, round.hit()), (0, 0, None));
        let mut round = Round::new(3, 0.);
        round.step(FIELD, 1.);
        let at = round.up[0].at(FIELD, 1.1);
        assert_eq!(round.shoot(FIELD, at + Vec2::new(30., 0.), 1.1, false), Some(true));
        assert_eq!((round.row, round.by_hand()), (1, false));
        // (A double click is one shot. In the middle it is worth more than at the edge.)
        assert_eq!((round.shoot(FIELD, at + Vec2::new(30., 0.), 1.2, false), round.shots), (None, 1));
        round.step(FIELD, 2.);
        let at = round.up[0].at(FIELD, 2.1);
        assert_eq!(round.shoot(FIELD, at + Vec2::new(0., 90.), 2.1, false), Some(false));
        assert!(matches!(round.marks.last(), Some(Mark { end: End::Missed(Some((_, off))), .. }) if (*off - 90.).abs() < 0.1));
        assert_eq!(round.row, 0);
        let edge = round.score;
        assert_eq!(round.shoot(FIELD, at, 2.2, false), Some(true));
        assert!(round.score - edge > edge, "{edge} at the edge, {} in the middle", round.score - edge);
    }

    #[test]
    fn a_shot_tells_him_what_the_finger_meant() {
        stand(vec![(Vec2::new(500., 500.), 50.), (Vec2::new(900., 500.), 50.)]);
        assert_eq!(meant(Vec2::new(560., 470.)), Some(Vec2::new(500., 500.)));
        assert_eq!(meant(Vec2::new(850., 500.)), Some(Vec2::new(900., 500.)));
        assert_eq!(meant(Vec2::new(700., 500.)), None, "between the two he may have meant anything");
        begins();
        assert_eq!(learnt(), None);
        [90., 80., 60., 40., 30., 20.].into_iter().for_each(read);
        assert_eq!(learnt(), Some((85., 25.)));
    }

    #[test]
    fn his_best_is_kept_for_the_hand_and_for_the_mouse() {
        let _one = crate::kit::test_lock();
        forget_best();
        assert!(run(&json!({"action": "best"})).unwrap().contains("haven't finished"));
        for (score, by_hand) in [(3000, true), (2500, true), (4100, false)] {
            keep(score, by_hand);
        }
        assert_eq!(best(), [3000, 4100]);
        assert!(run(&json!({"action": "best"})).unwrap().contains("3000 points by hand and 4100"));
        assert_eq!(crate::kit::get(TOOL, "best"), Some(json!([3000, 4100])));
        forget_best();
    }

    #[test]
    fn his_words() {
        for (said, action) in [
            ("Start target practice", "start"),
            ("Target practise", "start"),
            ("Let's do some target practice", "start"),
            ("Let me practice my aim", "start"),
            ("Let me shoot some targets", "start"),
            ("Can we play another round of target practice", "start"),
            ("Open the shooting range", "start"),
            ("Start the aim trainer", "start"),
            ("Repulsor training", "start"),
            ("Starte das Zieltraining", "start"),
            ("Lass uns eine Zielübung machen", "start"),
            ("Lass mich Zielen üben", "start"),
            ("Ich will ein bisschen Zielschießen üben", "start"),
            ("Stop the target practice", "stop"),
            ("Beende das Zieltraining", "stop"),
            ("What's my best score at target practice?", "best"),
        ] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(json!({ "action": action })), "{said}");
        }
        for said in ["What is target practice?", "Start the game", "My training starts at eight", "I shot some targets yesterday", "Set a target of ten thousand steps", "Practice"] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), None, "{said}");
        }
    }
}
