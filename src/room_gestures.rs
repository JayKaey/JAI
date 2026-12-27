//! Sir's hands as a remote control. An open palm, raised and held still for half a second, takes
//! hold of the PC. What his hands do then steers it by his own list of gestures (`Moves`): a sign
//! that is held, moved or drawn with, several of them one after the other, with one hand or with
//! both. Taking the hand down lets go. Only a state machine over what each look saw: it knows no
//! camera and no PC, so a test can play it a hand.
use super::hands::{surest, Hand, Learning, Says, Shape, Sign};
use eframe::egui::{vec2, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};
use std::{cmp::Reverse, sync::Arc};

/// What a hand does while it shows a sign.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// It shows it, no more. (A pinch closes and opens again.)
    Still,
    Left,
    Right,
    Up,
    Down,
    /// It draws a shape that Sir showed: `SHAPE` points about their middle.
    Drawn(Vec<[f32; 2]>),
    /// It moves as he likes, and the PC goes along.
    Free,
    /// The thumb and the first finger go apart or together.
    Spread,
    /// Both hands go apart or together.
    Apart,
}

impl Way {
    /// The PC goes along for as long as the hand does this.
    pub fn follows(&self) -> bool {
        matches!(self, Self::Free | Self::Spread | Self::Apart)
    }

    /// As it follows the name of a sign.
    fn words(&self) -> &'static str {
        match self {
            Self::Still => "",
            Self::Left => " to the left",
            Self::Right => " to the right",
            Self::Up => " upwards",
            Self::Down => " downwards",
            Self::Drawn(_) => ", drawing a shape",
            Self::Free => ", moving",
            Self::Spread | Self::Apart => ", apart or together",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub hand: Sign,
    /// What the other hand shows at the same time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<Sign>,
    pub way: Way,
}

impl Step {
    pub const fn new(hand: Sign, way: Way) -> Self {
        Self { hand, other: None, way }
    }

    /// Whether these are its signs, whichever hand shows which.
    fn fits(&self, main: Sign, second: Option<Sign>) -> bool {
        match self.other {
            None => self.hand == main,
            Some(other) => second.is_some_and(|second| (self.hand, other) == (main, second) || (self.hand, other) == (second, main)),
        }
    }

    pub fn shows(&self, sign: Sign) -> bool {
        self.hand == sign || self.other == Some(sign)
    }

    /// Whether hands with these signs can do `way`, in the `last` step of a gesture or before it.
    pub fn can(&self, way: &Way, last: bool) -> bool {
        match way {
            Way::Free => last,
            Way::Spread => last && self.other.is_none() && matches!(self.hand, Sign::Grip | Sign::Corner | Sign::Two | Sign::Point),
            Way::Apart => last && self.other.is_some(),
            _ => true,
        }
    }

    pub fn words(&self) -> String {
        let (hand, way) = (self.hand.name(), self.way.words());
        match self.other {
            None => format!("{hand}{way}"),
            Some(other) if other == self.hand => format!("{hand} with both hands{way}"),
            Some(other) => format!("{hand} + {}{way}", other.name()),
        }
    }
}

/// What comes of a gesture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deed {
    Nothing,
    Click,
    DoubleClick,
    RightClick,
    PlayPause,
    Next,
    Previous,
    /// The window the hand is held before goes out of the way: to the next screen on that side, or
    /// out of sight.
    Aside,
    /// The page goes on by nearly as much as there is to see.
    Page,
    /// The answer to a question of his.
    Yes,
    No,
    /// An order in Sir's own words.
    Order(String),
    // While the hand goes on:
    Pointer,
    /// The pointer with its button held down.
    Drag,
    /// The window under the pointer goes where the hand goes.
    Window,
    /// It grows and shrinks.
    Size,
    Scroll,
    Volume,
}

impl Deed {
    pub const AT_ONCE: [Self; 11] = [Self::Click, Self::DoubleClick, Self::RightClick, Self::Aside, Self::Page, Self::PlayPause, Self::Next, Self::Previous, Self::Yes, Self::No, Self::Nothing];
    pub const ALONG: [Self; 7] = [Self::Pointer, Self::Window, Self::Size, Self::Drag, Self::Scroll, Self::Volume, Self::Nothing];

    /// Whether a gesture that ends `way` can do it.
    pub fn suits(&self, way: &Way) -> bool {
        match self {
            Self::Nothing => true,
            Self::Pointer | Self::Drag | Self::Window => *way == Way::Free,
            Self::Size | Self::Scroll | Self::Volume => way.follows(),
            Self::Aside => matches!(way, Way::Left | Way::Right | Way::Up | Way::Down),
            Self::Page => matches!(way, Way::Up | Way::Down),
            _ => !way.follows(),
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Nothing => "Nothing",
            Self::Click => "Click",
            Self::DoubleClick => "Double click",
            Self::RightClick => "Right click",
            Self::PlayPause => "Pause or play",
            Self::Next => "Next track",
            Self::Previous => "Previous track",
            Self::Aside => "Move a window aside",
            Self::Page => "Scroll a page",
            Self::Yes => "Say yes",
            Self::No => "Say no",
            Self::Order(_) => "My own order",
            Self::Pointer => "Move the pointer",
            Self::Drag => "Drag, button held",
            Self::Window => "Carry a window",
            Self::Size => "Size a window",
            Self::Scroll => "Scroll",
            Self::Volume => "Volume",
        }
    }
}

/// Signs and ways one after the other, and what comes of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Gesture {
    pub steps: Vec<Step>,
    pub does: Deed,
}

impl Gesture {
    pub fn words(&self) -> String {
        self.steps.iter().map(Step::words).collect::<Vec<_>>().join(", then ")
    }

    /// Has it do `deed`: its last way becomes one the deed goes with.
    pub fn give(&mut self, deed: Deed) {
        if let Some(last) = self.steps.last_mut().filter(|step| !deed.suits(&step.way)) {
            last.way = match deed {
                Deed::Size if last.other.is_some() => Way::Apart,
                Deed::Size if last.can(&Way::Spread, true) => Way::Spread,
                _ => [Way::Free, Way::Still, Way::Left].into_iter().find(|way| deed.suits(way)).unwrap_or(Way::Up),
            };
        }
        self.does = deed;
    }

    /// Makes one of it that hands can make: a way they cannot go with their signs is none, and
    /// a deed that does not go with the last way is none.
    pub fn settle(&mut self) {
        let last = self.steps.len().saturating_sub(1);
        for (i, step) in self.steps.iter_mut().enumerate() {
            if !step.can(&step.way, i == last) {
                let apart = matches!(step.way, Way::Spread | Way::Apart);
                step.way = [Way::Apart, Way::Spread].into_iter().find(|way| apart && step.can(way, i == last)).unwrap_or(Way::Still);
            }
        }
        if self.steps.last().is_some_and(|step| !self.does.suits(&step.way)) {
            self.does = Deed::Nothing;
        }
    }

    /// Whether a step only shows what the step before it shows already: nobody can tell them
    /// apart. (A pinch closes and opens, so two of them are two.)
    pub fn stuck(&self) -> bool {
        self.steps.windows(2).any(|two| two[1].way == Way::Still && (two[0].hand, two[0].other) == (two[1].hand, two[1].other) && !pinches(two[1].hand))
    }
}

/// How Sir's hands steer the PC, as he set it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Moves {
    /// Raised and held still, it takes hold of the PC. While J.A.I. speaks, it silences him.
    pub start: Sign,
    pub all: Vec<Gesture>,
    /// How far the pointer goes for the same way of the hand.
    pub speed: f32,
    /// A window he lets go of glides to where it was going.
    pub guess: bool,
    /// What he may be about to click draws the pointer.
    pub draws: bool,
    /// He answers with his head: a nod is a yes, a shake a no.
    pub nods: bool,
    /// The signs of his own he has shown him.
    pub shapes: Vec<Shape>,
    /// It knows of the open hand's swipes, and of those with two fingers (`with_swipes`).
    #[serde(default)]
    pub swipes: bool,
    #[serde(default)]
    pub two_swipe: bool,
}

impl Default for Moves {
    fn default() -> Self {
        let one = |hand, way, does| Gesture { steps: vec![Step::new(hand, way)], does };
        let pulled = Step { hand: Sign::Pinch, other: Some(Sign::Pinch), way: Way::Apart };
        Self {
            start: Sign::Palm,
            all: vec![
                one(Sign::Point, Way::Free, Deed::Pointer),
                one(Sign::Pinch, Way::Still, Deed::Click),
                one(Sign::Pinch, Way::Free, Deed::Window),
                Gesture { steps: vec![pulled], does: Deed::Size },
                one(Sign::Grip, Way::Spread, Deed::Size),
                one(Sign::PinchMiddle, Way::Still, Deed::RightClick),
                one(Sign::PinchMiddle, Way::Free, Deed::Drag),
                one(Sign::Two, Way::Free, Deed::Scroll),
                one(Sign::Three, Way::Free, Deed::Volume),
                one(Sign::Palm, Way::Left, Deed::Aside),
                one(Sign::Palm, Way::Right, Deed::Aside),
                one(Sign::Two, Way::Left, Deed::Aside),
                one(Sign::Two, Way::Right, Deed::Aside),
                one(Sign::Palm, Way::Up, Deed::Page),
                one(Sign::Palm, Way::Down, Deed::Page),
                one(Sign::Fist, Way::Still, Deed::PlayPause),
                one(Sign::ThumbUp, Way::Still, Deed::Yes),
                one(Sign::ThumbDown, Way::Still, Deed::No),
            ],
            speed: 1.,
            guess: true,
            draws: true,
            nods: true,
            shapes: Vec::new(),
            swipes: true,
            two_swipe: true,
        }
    }
}

impl Moves {
    /// The swipes come into a list from before there were any, but for what is one of its gestures
    /// already.
    pub fn with_swipes(mut self) -> Self {
        let knows = [&mut self.swipes, &mut self.two_swipe].map(|knows| std::mem::replace(knows, true));
        let swipes = Self::default().all.into_iter().filter(|gesture| matches!(gesture.does, Deed::Aside | Deed::Page) && !knows[usize::from(gesture.steps[0].hand == Sign::Two)]);
        let new: Vec<Gesture> = swipes.filter(|new| !self.all.iter().any(|gesture| gesture.steps.first() == new.steps.first())).collect();
        self.all.extend(new);
        self
    }

    fn uses(&self, sign: Sign) -> bool {
        self.all.iter().flat_map(|gesture| &gesture.steps).any(|step| step.shows(sign))
    }

    /// The signs of his own that mean something: the others are drawn, and looked out for by
    /// nobody.
    pub fn shapes_in_use(&self) -> Vec<Shape> {
        self.shapes.iter().filter(|shape| self.uses(shape.sign) || shape.sign == self.start).cloned().collect()
    }

    /// The sign the next shape he shows him becomes: the first that is none yet, else one that no
    /// gesture uses any more.
    pub fn next_own(&self) -> Option<Sign> {
        let is_free = |sign: &&Sign| !self.uses(**sign) && **sign != self.start;
        let is_new = |sign: &&Sign| !self.shapes.iter().any(|shape| shape.sign == **sign);
        Sign::own().iter().filter(is_free).find(is_new).or(Sign::own().iter().find(is_free)).copied()
    }

    /// The first sign of his own in `steps` that he was never shown.
    pub fn never_shown(&self, steps: &[Step]) -> Option<Sign> {
        steps.iter().flat_map(|step| [Some(step.hand), step.other]).flatten().find(|sign| sign.is_own() && !self.shapes.iter().any(|shape| shape.sign == *sign))
    }

    /// Keeps a shape he has shown him, in the place of what had its sign.
    pub fn add_shape(&mut self, shape: Shape) {
        self.shapes.retain(|old| old.sign != shape.sign);
        self.shapes.push(shape);
        self.shapes.sort_by_key(|shape| shape.sign as usize);
    }

    /// The gesture before this one that is the same: that one is done, this one never.
    pub fn same_as(&self, which: usize) -> Option<usize> {
        self.all[..which].iter().position(|gesture| gesture.steps == self.all[which].steps)
    }

    /// What comes of one sign held up alone, or else of the one it resembles. (Not of a pinch or
    /// a palm: those mean something only once the hand steers.)
    pub fn sign(&self, sign: Sign) -> Option<&Deed> {
        let alone = |sign| self.all.iter().find(|gesture| gesture.steps == [Step::new(sign, Way::Still)]).map(|gesture| &gesture.does);
        alone(sign).or_else(|| alone(Some(nearest(sign)).filter(|near| !common(*near))?))
    }
}

/// What the PC is to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// The hand has taken hold of the PC, or let go of it.
    Hold(bool),
    /// The sign that takes hold, while he speaks.
    Hush,
    /// The pointer goes so far, in points of the screen.
    Move(Vec2),
    /// The pointer stands there on the desktop.
    Point(Vec2),
    /// A hand that may swipe is held before that place on the desktop.
    Means(Vec2),
    /// The next of these two, for a window that is carried: it is so far ahead of the finger, and
    /// goes so far for a hand's length.
    Carries { ahead: Vec2, hand: f32 },
    /// Sir pointed along `line`, and clicked at the place that he meant by it.
    Learn { line: Vec2, at: Vec2 },
    /// The pointer's button goes down or up.
    Press(bool),
    /// Notches of the wheel, down the page above zero.
    Scroll(f32),
    /// Louder or quieter by so many percent.
    Volume(i32),
    /// A window is picked up, to go with the pointer or to be sized: the one the hand `pointed`
    /// at, else the one in use.
    Take { carry: bool, pointed: bool },
    /// So many times as large as it was when it was picked up.
    Size(f32),
    /// It stays where it is.
    Drop,
    /// A sign held up on its own.
    Sign(Sign),
    /// A gesture of his is done.
    Does(Deed),
    /// `Deed::Aside` and `Deed::Page`: that way.
    Aside(Way),
    Page(Way),
}

/// One look at a hand. Places are in the picture as Sir would see it in a mirror (his right is
/// right), in its pixels.
#[derive(Clone, Copy)]
pub struct Seen {
    pub says: Says,
    /// From the thumb to the first and to the middle finger.
    pub gap: f32,
    pub second: f32,
    /// How sure the nets are that the thumb touches each of them (`Hand::closed`).
    pub closed: [f32; 2],
    pub palm: Vec2,
    /// The middle of the four fingers' roots: it stays where it is when they bend to a pinch, and
    /// trembles less than any one of them.
    pub knuckles: Vec2,
    pub tip: Vec2,
    /// The middle of the four fingertips.
    pub tips: Vec2,
    pub size: f32,
    /// How sure the look is of all fingers up. 0 where the palm is not turned to the camera, or
    /// the hand leans over by more than 53 degrees.
    pub raised: f32,
    /// The finger is closing to a pinch, or has.
    pub closing: bool,
    /// Where it points.
    pub aim: Option<Points>,
    /// Which place on the desktop the whole of it is held before, once he was shown his screens.
    pub over: Option<Vec2>,
}

/// Where a hand points (`room_aim`): along which line, at which place on the desktop, and how far
/// that goes on while the hand goes as far as it is long.
#[derive(Clone, Copy)]
pub struct Points {
    pub line: Vec2,
    pub to: Vec2,
    /// How far on it goes until the pointer is there.
    pub ahead: Vec2,
    pub hand: f32,
    /// Sir has shown him his screens. Until then the place is a guess, and only the way from one
    /// to the next counts.
    pub known: bool,
}

impl Seen {
    pub fn of(hand: &Hand) -> Self {
        let mirrored = |p: Pos2| vec2(-p.x, p.y);
        let way = hand.points[9] - hand.points[0];
        Self {
            says: hand.says,
            gap: hand.gap,
            second: hand.second,
            closed: hand.closed,
            palm: mirrored(hand.palm()),
            knuckles: mirrored(hand.roots()),
            tip: mirrored(hand.points[8]),
            tips: [8, 12, 16, 20].iter().fold(Vec2::ZERO, |sum, i| sum + mirrored(hand.points[*i])) / 4.,
            size: hand.long(),
            raised: if hand.facing && way.y < -0.6 * way.length() { hand.open } else { 0. },
            closing: false,
            aim: None,
            over: None,
        }
    }

    pub fn sign(&self) -> Option<Sign> {
        surest(&self.says)
    }

    /// Its fingers are plainly apart, however quick it is.
    fn is_open(&self) -> bool {
        self.gap > CLOSE && [Sign::Palm, Sign::Four, Sign::Point].iter().map(|sign| self.says[*sign as usize]).sum::<f32>() > 0.45
    }

    /// How clearly it shows `start`, the sign a hand takes hold with. An open one has to be
    /// raised, and turned to the camera.
    pub fn starts(&self, start: Sign) -> f32 {
        if start == Sign::Palm { self.raised } else { self.says[start as usize] }
    }
}

/// One finger points, with the thumb out or not: he is shown his screens with it. One that is out
/// while the ring finger is not does, whatever sign the hand is taken for.
pub fn points(hand: &Hand) -> bool {
    hand.says[Sign::Point as usize] + hand.says[Sign::Corner as usize] > 0.35 || hand.up[1] && !hand.up[3]
}

/// How long a raised palm is held before it takes hold, and how soon it silences him.
const TAKES: u64 = 300;
const HUSHES: u64 = 250;
/// How sure he must be of the raised sign: in the first look, in each one after it, on average,
/// and in the best. A look alone is often in doubt, a third of a second is not: in 87 minutes of
/// film he sees 83 raised palms so, 65 where every look had to be sure, and is wrong as seldom.
const RAISED: [f32; 4] = [0.3, 0.2, 0.4, 0.6];
/// A hand that does nothing lets go after this, and one that is gone: in 41 minutes of pointing
/// on film a second would have been too short 52 times, and this once.
const RESTS: u64 = 8000;
const GONE: u64 = 2500;
/// A hand that stood still for so long has ended its way.
const RESTED: u64 = 250;
/// A sign that is held, where the same one can also move: it stays this long.
const HELD: u64 = 500;
/// The thumb and the finger measure how large something is once they have stood so long, or when a
/// pinch that was held as long opens to them, until so much later. (A finger that points with the
/// thumb out looks the same for a moment, most of all right after a click.)
const MEASURES: u64 = 600;
const OPENS: u64 = 700;
const BARELY: f32 = 1.1;
/// From one step of a gesture to the next, and how long one that is done waits where a longer one
/// begins as it does.
const NEXT: u64 = 2500;
const LONGER: u64 = 700;
/// Points a drawn shape is kept as, and how alike two of them are to be the same (1: they are).
const SHAPE: usize = 32;
const ALIKE: f32 = 0.9;
/// Steps a gesture has at most.
pub const MOST: usize = 6;

/// A pinch begins with fingertips no farther apart than this (in hands).
const CLOSE: f32 = 0.42;
/// One that carries something has to be open for so long before it ends (milliseconds).
const CARRIES: u64 = 100;
/// What both hands hold they hold on to while one of them is a blur, which it is when it goes
/// faster than this (its lengths a second): such looks count for nothing, for so long at most,
/// unless one shows an open hand after all. One that is seen well is open for so long before they
/// let go.
const RUSHES: f32 = 2.5;
const BLURS: u64 = 700;
const PARTS: u64 = 200;
/// What the looks say of the thumb and a finger is added up: they touch once it comes to this, and are
/// apart again once as much as `KEEPS` speaks against it. (One look errs now and then, several in a row
/// hardly ever.) So much in it counts what the nets say, and how near the tips are to each other. All of it
/// is weighed on Sir's films, by nets that had never seen the film. A thumb that rests away from the finger
/// (`RESTING`) is believed sooner, down to a third: only beside it is it easily mistaken.
const TOUCHES: f32 = 9.;
const RESTING: std::ops::RangeInclusive<f32> = 0.3..=0.5;
const KEEPS: f32 = 3.;
const LOOKS: f32 = 0.7;
const NEAR_BY: f32 = 1.5;
/// Fingers that made something smaller and stay closed for so long let go of it, and after so much more
/// make it larger again as they open.
const RELEASES: u64 = 1000;
const SMALLS: u64 = 1500;
/// How soon fingertips that lie close to each other without touching are taken for that.
const FALLS: f32 = 0.06;
/// So far a hand goes to have moved (in its lengths). One that pinches goes farther, at first above
/// all: a click is often made on the way, and a held one drifts.
const LITTLE: f32 = 0.16;
const SMALL: f32 = 0.25;
const FIRST: f32 = 0.6;

/// Fingers that measure something go so far within half a second (in hands).
const SLOWLY: f32 = 0.15;
/// So far up or down from where it began a hand scrolls nothing.
const LEVEL: f32 = 0.25;

/// Which finger the thumb touches in it: the first or the middle one.
fn finger(sign: Sign) -> Option<usize> {
    match sign {
        Sign::Pinch | Sign::Ok => Some(0),
        Sign::PinchMiddle => Some(1),
        _ => None,
    }
}

fn pinches(sign: Sign) -> bool {
    finger(sign).is_some()
}


/// A finger that points, with the thumb out or not.
fn aims(sign: Sign) -> bool {
    matches!(sign, Sign::Point | Sign::Grip | Sign::Corner)
}

/// How long a sign that ends has stood to be one held still. Fingers that close click at once
/// where the first of them pointed; a hand that opens, or is lowered with two of them out, passes
/// a pinch on its way.
fn stood(sign: Sign, before: Option<Sign>) -> u64 {
    match before {
        _ if !pinches(sign) => RESTED,
        Some(before) if aims(before) || pinches(before) => 0,
        _ => 110,
    }
}

/// Signs that mean something whatever else the hand does.
fn always(sign: Sign) -> bool {
    matches!(sign, Sign::ThumbUp | Sign::ThumbDown | Sign::Rock | Sign::Call) || sign.is_own()
}

/// The sign that this one resembles, for whoever holds up a thumb or a finger too many.
pub fn nearest(sign: Sign) -> Sign {
    match sign {
        Sign::Four => Sign::Palm,
        Sign::Ok => Sign::Pinch,
        Sign::Grip => Sign::Two,
        Sign::Corner | Sign::PinchMiddle => Sign::Point,
        _ => sign,
    }
}

/// Signs a hand makes by itself at rest: they mean something only once it holds the PC.
pub fn common(sign: Sign) -> bool {
    matches!(sign, Sign::Palm | Sign::Fist | Sign::Point | Sign::Corner | Sign::Pinch | Sign::PinchMiddle)
}

/// A way through the air as a shape: `SHAPE` points equally far from each other, about their
/// middle and all of one size, so that large and small, here and there are the same.
fn shape(way: &[Vec2]) -> Vec<[f32; 2]> {
    let mut line: Vec<Vec2> = Vec::new();
    for p in way {
        if line.last().is_none_or(|last| (*p - *last).length() > 0.05) {
            line.push(*p);
        }
    }
    let whole: f32 = line.windows(2).map(|w| (w[1] - w[0]).length()).sum();
    let mut points = Vec::with_capacity(SHAPE);
    let (mut gone, mut part) = (0., 0);
    for n in 0..SHAPE {
        let to = whole * n as f32 / (SHAPE - 1) as f32;
        while part + 2 < line.len() && gone + (line[part + 1] - line[part]).length() < to {
            gone += (line[part + 1] - line[part]).length();
            part += 1;
        }
        let Some([from, next]) = line.get(part..part + 2) else { break };
        points.push(*from + (*next - *from).normalized() * (to - gone));
    }
    let middle = points.iter().fold(Vec2::ZERO, |sum, p| sum + *p) / points.len().max(1) as f32;
    let size = points.iter().map(|p| (*p - middle).length_sq()).sum::<f32>().sqrt().max(1e-6);
    let round = |v: f32| (v / size * 1000.).round() / 1000.;
    points.into_iter().map(|p| [round(p.x - middle.x), round(p.y - middle.y)]).collect()
}

/// How alike two shapes are: 1 the same, 0 with nothing in common. A ring is one wherever it
/// begins.
fn alike(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
    let ring = |shape: &[[f32; 2]]| shape.len() == SHAPE && (shape[0][0] - shape[SHAPE - 1][0]).hypot(shape[0][1] - shape[SHAPE - 1][1]) < 0.15;
    let begins = if ring(a) && ring(b) { SHAPE } else { 1 };
    if a.len() != b.len() {
        return 0.;
    }
    (0..begins).map(|n| a.iter().cycle().skip(n).zip(b).map(|(a, b)| a[0] * b[0] + a[1] * b[1]).sum()).fold(0., f32::max)
}

/// What a hand did on its way: nothing much, straight to one side, or a shape.
fn way_of(way: &[Vec2]) -> Way {
    let (Some(first), Some(last)) = (way.first(), way.last()) else { return Way::Still };
    if way.iter().all(|p| (*p - *first).length() < 0.8) {
        return Way::Still;
    }
    let by = *last - *first;
    // (Straight on: nowhere far from the line.)
    let off = way.iter().map(|p| ((*p - *first).x * by.y - (*p - *first).y * by.x).abs() / by.length().max(1e-6)).fold(0., f32::max);
    if off < 0.25 * by.length() {
        if by.x.abs() > 2. * by.y.abs() {
            return if by.x > 0. { Way::Right } else { Way::Left };
        }
        if by.y.abs() > 2. * by.x.abs() {
            return if by.y > 0. { Way::Down } else { Way::Up };
        }
    }
    Way::Drawn(shape(way))
}

/// Something he may be about to click: where it is, and from how far off it draws the pointer
/// (points of the desktop). `sure`: J.A.I. knows all there is to click about there, so a click
/// beside it is meant for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub rect: Rect,
    pub reach: f32,
    pub sure: bool,
}

impl Target {
    /// Where a pointer goes that is drawn to it from there.
    fn into(&self, at: Vec2) -> Vec2 {
        let edge = self.rect.size() / 2.;
        self.rect.shrink2(edge.min(vec2(6., 6.))).clamp(at.to_pos2()).to_vec2()
    }

    /// It is the one that stood there a look ago.
    fn is(&self, rect: Rect) -> bool {
        self.rect.center().distance(rect.center()) < 12.
    }

    /// What draws a pointer that is there the most. (`left`: he took it away from that.)
    pub(super) fn nearest(all: &[Self], at: Vec2, left: Option<Rect>) -> Option<&Self> {
        let far = |target: &Self| target.rect.distance_to_pos(at.to_pos2()) / target.reach.max(1.);
        let draws = |target: &&Self| far(target) == 0. || far(target) < 1. && !left.is_some_and(|left| target.is(left));
        all.iter().filter(draws).min_by(|a, b| far(a).total_cmp(&far(b)))
    }
}

/// A pointer that stands on something to click is off it once the finger has gone so far, in the
/// hand's lengths that a slow pointer goes by (`SLOW`).
const LEAVES: f32 = 0.05;

/// The One Euro filter: calm while the hand is still, close behind it when it is quick (50 ms
/// at half a hand a second, 17 at two). What is left of its trembling moves nothing.
#[derive(Default)]
pub(super) struct Steady {
    at: Option<(u64, Vec2)>,
    speed: Vec2,
    rest: Vec2,
}

/// A hand that rests trembles as far as this (in hands).
const TREMBLES: f32 = 0.004;

impl Steady {
    /// Where the hand is, and how fast it moves (hands a second). `hand`: how long it is, in
    /// what the places are measured by.
    pub(super) fn step(&mut self, now: u64, to: Vec2, hand: f32) -> (Vec2, f32) {
        let Some((then, before)) = self.at else {
            (self.at, self.rest) = (Some((now, to)), to);
            return (to, 0.);
        };
        let dt = (now.saturating_sub(then) as f32 / 1000.).clamp(0.005, 0.2);
        let share = |cutoff: f32| 1. / (1. + 1. / (std::f32::consts::TAU * cutoff * dt));
        self.speed += ((to - before) / dt - self.speed) * share(1.5);
        let speed = self.speed.length() / hand;
        let place = before + (to - before) * share(1.5 + 4. * (speed - 0.1).max(0.));
        self.at = Some((now, place));
        let (off, still) = (place - self.rest, TREMBLES * hand);
        self.rest += off * (1. - still / off.length().max(still));
        (self.rest, speed)
    }
}

/// The pointer: a quick way ends where Sir points, and a slow one goes on from there, finer than
/// his finger could. As long as he does not know where the screens are, it goes as far as the
/// finger does, and farther with a quick one, as a mouse does.
#[derive(Default)]
struct Aimed {
    known: bool,
    /// Where the hand has it, and where it stands: there, and so far on.
    place: Option<Vec2>,
    at: Option<Vec2>,
    ahead: Vec2,
    seen: u64,
    /// The quick way it is on: where that began.
    quick: Option<Vec2>,
    /// The last quick way: when it ended, and along which line he pointed then.
    ended: Option<(u64, Vec2)>,
    /// Where it stood of late.
    past: Vec<(u64, Vec2)>,
    /// What it stands on, how far the finger has pushed it against its side since, and whether it
    /// was drawn there and has clicked nothing yet. And what it was taken off.
    on: Option<(Rect, Vec2, bool)>,
    left: Option<Rect>,
    /// What came of drawing it, for the log.
    drew: Vec<&'static str>,
}

/// A finger bends for so long before it touches the thumb (milliseconds), and takes the pointer
/// along.
const BENDS: u64 = 110;

/// So far a slow hand takes the pointer, for each of its lengths (points of the desktop): finer
/// than it points, where that goes farther. Sir's own way of pointing goes 320, and there the
/// pointer is where his finger is; right before the camera it is 1000 and more.
const SLOW: f32 = 300.;

impl Aimed {
    fn stands(&self) -> Option<Vec2> {
        self.at.map(|at| at + self.ahead)
    }

    /// It goes there and so far on, if it isn't there.
    fn goes(&mut self, at: Vec2, ahead: Vec2) -> Option<Act> {
        let before = self.stands();
        (self.at, self.ahead) = (Some(at), ahead);
        let to = at + ahead;
        (before != Some(to)).then(|| if self.known { Act::Point(to) } else { Act::Move(to - before.unwrap_or(to)) })
    }

    /// The pointer comes to `at`, the finger going `by` at `speed`: where it goes slowly beside
    /// what he may be about to click it is drawn there, and there it stays until the finger has
    /// gone so far on that it `leaves`.
    fn drawn(&mut self, near: &[Target], at: Vec2, by: Vec2, speed: f32, gone: u64, leaves: f32) -> Vec2 {
        self.left = self.left.filter(|left| left.expand(100.).contains(at.to_pos2()));
        let on = self.on.take().and_then(|(on, pushed, drawn)| Some((near.iter().find(|target| target.is(on))?.rect, pushed, drawn)));
        if let Some((on, pushed, drawn)) = on {
            let stays = on.shrink(1.).clamp(at.to_pos2()).to_vec2();
            // (One who creeps on in small steps pushes too. Only one who goes back in does not.)
            let pushed = if at == stays && by != Vec2::ZERO { Vec2::ZERO } else { pushed + at - stays };
            if speed > 0.7 && at != stays || pushed.length() > leaves {
                self.left = Some(on);
                self.drew.extend(drawn.then_some("drawn for nothing"));
                return stays + pushed;
            }
            self.on = Some((on, pushed, drawn));
            return stays;
        }
        let Some(target) = Target::nearest(near, at, self.left).filter(|_| speed < 0.7) else { return at };
        if target.rect.contains(at.to_pos2()) {
            self.on = Some((target.rect, Vec2::ZERO, false));
            return at;
        }
        let into = target.into(at) - at;
        if speed > 0.25 && by.dot(into) < 0. {
            return at;
        }
        let to = at + into * (1. - (-(gone as f32) / 60.).exp()) * ((0.7 - speed) / 0.4).min(1.);
        if target.rect.contains(to.to_pos2()) {
            self.on = Some((target.rect, Vec2::ZERO, true));
            self.drew.push("drawn to a button");
        }
        to
    }

    /// A click beside what he is about to click is meant for it.
    fn meets(&mut self, near: &[Target]) -> Option<Act> {
        if let Some((.., drawn)) = &mut self.on {
            *drawn = false;
        }
        let at = self.stands()?;
        let to = Target::nearest(near, at, self.left).filter(|target| target.sure && !target.rect.contains(at.to_pos2()))?.into(at);
        self.goes(to, Vec2::ZERO)
    }

    /// Where the pointer goes, if it does. `stands`: it is to stay, whatever the hand does.
    /// `near`: what he may be about to click.
    fn step(&mut self, now: u64, Points { line, to, ahead, hand, known }: Points, stands: bool, near: &[Target]) -> Option<Act> {
        let gone = now.saturating_sub(std::mem::replace(&mut self.seen, now));
        if gone > RESTED {
            self.place = None;
        }
        if known != self.known || !known && gone > RESTED {
            (self.known, self.at) = (known, None);
        }
        // (What is left of its trembling moves nothing.)
        let (off, still) = (to - self.place.unwrap_or(to), TREMBLES * hand);
        let by = off * (1. - still / off.length().max(still));
        let place = to - off + by;
        self.place = Some(place);
        // (In hands a second, as the hand moves in the air.)
        let speed = by.length() / hand / (gone as f32 / 1000.).clamp(0.005, 0.2);
        let Some(at) = self.at.filter(|at| gone <= 1000 || (place - *at).length() < hand / 4.) else {
            return self.goes(place, Vec2::ZERO).filter(|_| known);
        };
        if speed > 1. {
            self.quick = self.quick.or(Some(place - by));
        } else if speed < 0.25 && self.quick.take().is_some_and(|from| (place - from).length() > hand * 0.4) {
            // (Less is the shake of a pinch.)
            self.ended = Some((now, line));
        }
        if stands {
            return None;
        }
        let (slow, quick) = ((SLOW / hand).min(1.), ((speed - 0.3) / 1.2).clamp(0., 1.));
        let far = slow + (1. - slow) * quick + if known { 0. } else { ((speed - 1.5) / 3.5).clamp(0., 1.) };
        let along = at + by * far;
        let goes = if known { along + (place - along) * quick * (1. - (-(gone as f32) / 120.).exp()) } else { along };
        // (What he foresees adds up to nothing: once the finger stops, the pointer is where it
        // would be without.)
        let mut ahead = ahead * far;
        let goes = self.drawn(near, goes, by, speed, gone, LEAVES * hand * slow);
        if self.on.is_some() {
            ahead = Vec2::ZERO;
        }
        self.past.retain(|(then, _)| now - then <= 500);
        self.past.push((now, goes + ahead));
        self.goes(goes, ahead)
    }

    /// Back to where it stood before the finger bent to a pinch that began then, if that was
    /// elsewhere.
    fn back(&mut self, then: u64) -> Option<Act> {
        let (_, before) = *self.past.iter().rev().find(|(at, _)| at + BENDS <= then).or(self.past.first())?;
        // (It was no more than the bending finger that took it off there.)
        self.left = self.left.filter(|left| !left.contains(before.to_pos2()));
        let went = self.stands().is_some_and(|at| (at - before).length() > 10.);
        if went { self.goes(before, Vec2::ZERO) } else { None }
    }
}

/// What speaks for each sign, look after look: a clear one is believed after two, one he is in
/// two minds about later, and one bad look changes nothing. (A sign that is as clear as can be
/// comes to 3, a look of it to 1; what is past counts half as much after 75 ms.)
#[derive(Default)]
struct Sums {
    of: Says,
    at: u64,
}

impl Sums {
    fn add(&mut self, now: u64, says: &Says) {
        // (So many looks a second, or fewer in the evening: it is the time that counts.)
        let gone = now.saturating_sub(std::mem::replace(&mut self.at, now)).min(1000) as f32;
        let (stays, counts) = ((-gone / 110.).exp(), (gone / 33.).clamp(0.4, 1.6));
        // (A sign held for long gives way to the next as soon as one that was held for a moment.)
        self.of.iter_mut().zip(says).for_each(|(sum, says)| *sum = (*sum * stays + says * counts).min(3.));
    }

    /// The sign most speaks for, and how much does. None: most speaks for none.
    fn best(&self) -> Option<(Sign, f32)> {
        let (best, sum) = self.of.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
        Sign::ALL.get(best).map(|sign| (*sign, *sum))
    }
}

/// What his other hand has to say about this one.
#[derive(Clone, Copy, PartialEq)]
enum Beside {
    Nothing,
    /// It shows its part of a gesture for both hands: only this sign is missing.
    Waits(Sign),
    /// They do something together.
    Both,
}

const PALM: usize = 0;
const KNUCKLES: usize = 1;
const TIP: usize = 2;
const TIPS: usize = 3;

/// One hand, look after look: the sign it shows steadily, and its way since it showed it. Ways
/// are in hands, the one measure that holds near the camera and far from it.
#[derive(Default)]
struct Track {
    shown: Option<Sign>,
    since: u64,
    /// The sign before this one.
    before: Option<Sign>,
    sums: Sums,
    /// Since when a pinch has been open (of the last one: since when it was, as it ended), and
    /// since when fingers have been closing to one.
    open: Option<u64>,
    opened: u64,
    /// When a pinch last looked closed.
    shut: u64,
    closes: Option<u64>,
    /// Until when fingers that open again measure something: they were held closed that long.
    opens: u64,
    /// How far the thumb is from the first and from the middle finger while it touches neither.
    rest: [f32; 2],
    /// What has added up for the thumb touching each of them.
    touch: [f32; 2],
    /// How far the thumb and the first finger were apart in the last moments.
    gaps: Vec<(u64, f32)>,
    /// Where the hand stands, and since when.
    stands: (u64, Vec2),
    seen: u64,
    size: f32,
    /// The palm, the fingers' roots, the tip of the first one and the middle of all tips: where
    /// they were in the picture, and how far they have come.
    last: [Vec2; 4],
    at: [Vec2; 4],
    /// The looks of the last half second, for a swipe.
    late: Vec<Late>,
    /// Where it was since it showed its sign or last stood still.
    way: Vec<(u64, Vec2)>,
    from: Vec2,
    moved: bool,
    /// How fast it goes down, and how fast it went anywhere a moment ago (hands a second).
    falls: f32,
    fast: f32,
    /// How far the fingers came together as the pinch began.
    came: f32,
}

/// A look at a hand: where the middle of its fingertips was, what it showed then and steadily
/// before, how far the tips were from the palm, and what the hand was held before.
struct Late {
    now: u64,
    at: Vec2,
    says: Says,
    shown: Option<Sign>,
    long: f32,
    over: Option<Vec2>,
}

/// A swipe: the fingertips of a hand that stood fly so far (in lengths of the hand) within that time
/// (milliseconds). (Strangers who throw something aside go two to three in 200, with a palm that
/// hardly moves.) Two fingers also point, and go quickly from one thing to the next: they fly
/// farther. So no stranger throws anything in 16 minutes of pointing with two of them, and every
/// second one who means to does.
const FLUNG: f32 = 1.8;
const FLUNG_TWO: f32 = 2.;
const FLIES: u64 = 330;
/// No hand is faster (lengths in a millisecond).
const LEAPS: f32 = 0.048;
/// More than four pictures of a webcam (milliseconds).
const UNSEEN: u64 = 140;
/// A hand that has come no farther within `RESTED` is held before something (lengths of the hand).
/// By the time it has, it is on its way.
const DRIFTS: f32 = 0.5;

/// What a hand did under a sign it no longer shows.
struct Past {
    sign: Option<Sign>,
    since: u64,
    before: Option<Sign>,
    way: Vec<Vec2>,
    moved: bool,
    down: bool,
}

impl Track {
    /// Takes in one look. Some: it shows another sign from now on. `calm`: a sign that begins
    /// something else must be meant.
    fn look(&mut self, now: u64, hand: &Seen, calm: bool, beside: Beside) -> Option<Past> {
        let points = [hand.palm, hand.knuckles, hand.tip, hand.tips];
        self.size = if self.size == 0. { hand.size } else { self.size + (hand.size - self.size) * 0.2 };
        // (One that was lost goes on from where it comes back: nothing leaps.)
        let gone = now.saturating_sub(self.seen);
        if gone < RESTED {
            for (at, (to, last)) in self.at.iter_mut().zip(points.into_iter().zip(self.last)) {
                *at += (to - last) / self.size;
            }
            let by = (hand.palm.y - self.last[PALM].y) / self.size * 1000. / gone.max(10) as f32;
            self.falls += (by - self.falls) * (gone as f32 / 80.).min(1.);
            let fast = (hand.knuckles - self.last[KNUCKLES]).length() / self.size * 1000. / gone.max(10) as f32;
            self.fast = fast.max(self.fast * (-(gone as f32) / 80.).exp());
            if beside == Beside::Both && self.fast > RUSHES && !hand.is_open() && now.saturating_sub(self.shut) < BLURS {
                self.open = self.open.map(|since| since + gone);
            }
        }
        (self.last, self.seen) = (points, now);
        self.late.retain(|look| gone < RESTED && now - look.now <= 2 * FLIES);
        self.late.push(Late { now, at: self.at[TIPS], says: hand.says, shown: self.shown, long: (hand.tips - hand.palm).length() / hand.size, over: hand.over });
        // (The way from an open hand or a fist to another sign measures nothing.)
        let whole = matches!(self.shown, Some(Sign::Palm | Sign::Four | Sign::Fist));
        self.gaps.retain(|(at, _)| !whole && now - at <= 800);
        self.gaps.push((now, hand.gap.min(1.6)));
        if (self.at[KNUCKLES] - self.stands.1).length() > LITTLE {
            self.stands = (now, self.at[KNUCKLES]);
        }
        let past = self.turns(now, hand, calm, beside).map(|shows| {
            let down = self.goes_down();
            let past = Past { sign: self.shown, since: self.since, before: self.before, way: self.way.drain(..).map(|(_, p)| p).collect(), moved: self.moved, down };
            if matches!(past.sign, Some(Sign::Pinch | Sign::Ok)) && !past.moved && now - past.since >= MEASURES {
                self.opens = now + OPENS;
            }
            self.before = self.shown.or(self.before);
            self.opened = self.open.unwrap_or(now);
            let (rest, gap) = if shows == Some(Sign::PinchMiddle) { (self.rest[1], hand.second) } else { (self.rest[0], hand.gap) };
            // (One that came with its fingers closed was never seen at rest.)
            self.came = if rest > 0. { rest - gap } else { 1. };
            (self.shown, self.since, self.open, self.shut) = (shows, now, None, now);
            (self.from, self.moved) = (self.at[KNUCKLES], false);
            past
        });
        // (The first finger draws with its tip, any other sign with the whole hand.)
        self.way.push((now, self.at[if matches!(self.shown, Some(Sign::Point | Sign::Corner)) { TIP } else { PALM }]));
        // (Two fingers that close for a moment click, also while the hand still moves.)
        let far = (self.at[KNUCKLES] - self.from).length();
        self.moved |= far > if !self.shown.is_some_and(pinches) { LITTLE } else if now - self.since < 250 { FIRST } else { SMALL };
        past
    }

    /// Which way its fingertips have just flown, and what the hand showed as it stood before. (On the
    /// way itself it is a blur. Two fingers often close a little before: that they were shown counts.)
    /// And from when and where on the desktop it flew off.
    fn flung(&self, now: u64) -> Option<(Way, Sign, u64, Option<Vec2>)> {
        let here = self.late.last()?;
        self.late.iter().enumerate().filter(|(_, from)| (60..=FLIES).contains(&(now - from.now))).find_map(|(i, from)| {
            let by = here.at - from.at;
            let (far, across) = (by.abs().max_elem(), by.abs().min_elem());
            let stood: Vec<&Late> = self.late[..=i].iter().filter(|look| from.now - look.now <= RESTED).collect();
            let stands = stood.len() >= 4 && stood.iter().all(|look| (look.at - from.at).length() < 1.);
            // (Its fingers stay long: it is far, too, from an open hand to a finger that points. And no
            // hand flies as far from a look to the next as one that was read the wrong way round. One
            // that was out of sight has not swung up: it was down, and is raised again.)
            let up = -by.y > by.x.abs();
            let leaps = self.late[i..].windows(2).any(|two| (two[1].at - two[0].at).length() > LEAPS * (two[1].now - two[0].now) as f32 || up && two[1].now - two[0].now > UNSEEN);
            let two = from.shown == Some(Sign::Two);
            if far < if two { FLUNG_TWO } else { FLUNG } || across > far * 0.5 || here.long < 0.7 * from.long || leaps || !stands {
                return None;
            }
            let way = match (by.x.abs() > by.y.abs(), by.x > 0., by.y < 0.) {
                (true, true, _) => Way::Right,
                (true, false, _) => Way::Left,
                (_, _, true) => Way::Up,
                _ => Way::Down,
            };
            let says = |sign: Sign| stood.iter().map(|look| look.says[sign as usize]).sum::<f32>() / stood.len() as f32;
            let sign = if two { Some(Sign::Two) } else { Sign::ALL.into_iter().find(|sign| says(*sign) > 0.4) };
            sign.map(|sign| (way, sign, from.now, from.over))
        })
    }

    /// It came to its sign by itself: the fingers closed to it, or the hand went on under it. (One
    /// that rests in view with its fingers near each other is taken for a pinch now and then.)
    fn meant(&self) -> bool {
        self.moved || self.came > 0.12 || !self.shown.is_some_and(pinches)
    }

    /// It is being taken down: a hand closes on that way, and means nothing by it. (One that
    /// clicks dips a little.)
    fn goes_down(&self) -> bool {
        self.falls > if self.shown.is_some_and(pinches) { 2. } else { 1. } || self.shown == Some(Sign::Fist) && self.at[KNUCKLES].y - self.from.y > 0.7
    }

    /// How near the thumb is to the first or the middle finger, from 1 to -1: near at all, and nearer
    /// than it is at rest. (The thumb of a hand that points often lies beside the finger.)
    fn near(&self, which: usize, gap: f32) -> f32 {
        let rest = self.rest[which].min(0.4);
        let nearer = ((rest * 0.75 - gap) / (rest * 0.35).max(0.01)).clamp(-1., 1.);
        (nearer + eframe::egui::remap_clamp(gap, 0.1..=0.4, 1.0..=-1.0)) / 2.
    }

    /// From how far apart the thumb and the finger of a hand that stands still have been going
    /// slowly together, or farther apart: they measure something. (Those of a hand that points
    /// with the thumb out keep their distance.)
    fn measures(&self, now: u64) -> Option<f32> {
        let mean = |from: u64, to: u64| {
            let part = || self.gaps.iter().filter(|(at, _)| (from..to).contains(&(now - at))).map(|(_, gap)| *gap);
            (part().count() >= 2).then(|| part().sum::<f32>() / part().count() as f32)
        };
        let (was, half, is) = (mean(500, 800)?, mean(200, 350)?, mean(0, 100)?);
        let steady = (0.2..0.85).contains(&((half - was) / (is - was)));
        // (Nor after a click, until the way of the fingers there is forgotten.)
        let stands = now - self.stands.0 >= MEASURES && !(self.before.is_some_and(pinches) && now - self.since < 800);
        ((is - was).abs() > SLOWLY && steady && stands).then_some(was)
    }

    /// The sign it turns to in this look, if it does.
    fn turns(&mut self, now: u64, hand: &Seen, calm: bool, beside: Beside) -> Option<Option<Sign>> {
        // (What a look says goes by the time since the last one, and is forgotten after a quarter of a
        // second without any. Of what both hands pull a blur says nothing: that way is quick.)
        let (gaps, gone, pinched) = ([hand.gap, hand.second], now.saturating_sub(self.sums.at), self.shown.and_then(finger));
        let blurred = beside == Beside::Both && self.fast > RUSHES && !hand.is_open() && now.saturating_sub(self.shut) < BLURS;
        let speaks: [f32; 2] = std::array::from_fn(|i| {
            let least = if blurred && gaps[i] < 2. * CLOSE { 0. } else { -3. };
            let sure = hand.closed[i].clamp(0.02, 0.98);
            (LOOKS * (sure / (1. - sure)).ln() + NEAR_BY * self.near(i, gaps[i])).clamp(least, 3.)
        });
        for i in 0..2 {
            let kept = if gone > 250 { 0. } else { self.touch[i] };
            self.touch[i] = (kept + speaks[i] * (gone as f32 / 33.).clamp(0.4, 1.6)).clamp(0., if pinched == Some(i) { KEEPS } else { TOUCHES });
            // (How far they are apart while they touch not: a moment in which they do changes little.)
            if pinched != Some(i) && speaks[i] < 0. {
                let off = gaps[i].min(1.2) - self.rest[i];
                self.rest[i] += off * if off > 0. { 0.15 } else { FALLS };
            }
        }
        self.closes = if self.touch.iter().any(|touch| *touch > 0.) { self.closes.or(Some(now)) } else { None };
        self.sums.add(now, &hand.says);
        if let Some(i) = pinched {
            self.open = if self.touch[i] <= 0. { self.open.or(Some(now)) } else { None };
            if speaks[i] > 0. {
                self.shut = now;
            }
            // (What it carries does not fall for a bad look or two.)
            let waits = match beside {
                Beside::Both => PARTS,
                _ if self.moved || calm => CARRIES,
                _ => 30,
            };
            return self.open.is_some_and(|since| now - since >= waits).then(|| {
                (self.touch, self.sums) = ([0.; 2], Sums { at: now, ..Sums::default() });
                self.before.filter(|sign| *sign == Sign::Point)
            });
        }
        // (Fingers that are apart touch not, whatever the look is taken for. Two hands that go up and
        // close are rarely both misread: what the one shows speaks for the other.)
        let part = |sign: Sign| -> f32 { if beside == Beside::Waits(sign) { 0.6 } else { 1. } };
        let least = [part(Sign::Pinch).min(part(Sign::Ok)), part(Sign::PinchMiddle)];
        let closed = [1, 0].into_iter().filter(|i| gaps[*i] <= CLOSE && self.touch[*i] >= TOUCHES * least[*i] * eframe::egui::remap_clamp(self.rest[*i], RESTING, 1.0..=0.33)).max_by(|a, b| speaks[*a].total_cmp(&speaks[*b]));
        if let Some(i) = closed {
            self.touch[i] = KEEPS;
            let ok = self.sums.of[Sign::Ok as usize] > self.sums.of[Sign::Pinch as usize];
            return Some(Some(if i == 1 { Sign::PinchMiddle } else if ok { Sign::Ok } else { Sign::Pinch }));
        }
        let (sign, sum) = self.sums.best().filter(|(sign, _)| Some(*sign) != self.shown && !pinches(*sign))?;
        let enough = match sign {
            Sign::Palm | Sign::Point => 1.6,
            Sign::Grip | Sign::Corner if now < self.opens => BARELY,
            // (Fingers that slowly spread before a hand that stands are no pointing ones, however alike they look.)
            Sign::Grip | Sign::Corner if calm && self.shown == Some(Sign::Point) && self.measures(now).is_some_and(|was| hand.gap.min(1.6) > was) => 2.,
            _ if calm => 2.6,
            _ => 2.,
        };
        (sum >= enough * part(sign)).then_some(Some(sign))
    }

    /// The way it went, once it rests.
    fn rested(&mut self, now: u64) -> Option<Vec<Vec2>> {
        let (first, here) = (self.way.first()?.0, self.way.last()?.1);
        if now - first < RESTED || self.way.iter().rev().take_while(|(at, _)| now - at <= RESTED).any(|(_, p)| (*p - here).length() > 0.12) {
            return None;
        }
        let way = self.way.drain(..).map(|(_, p)| p).collect();
        self.way.push((now, here));
        Some(way)
    }
}

/// What the PC does along with the hands right now.
struct Going {
    which: usize,
    /// How high the hand was as it began, how far apart the fingers or the hands were.
    from: f32,
    then: u64,
    steady: Steady,
    /// How high it was in the last look, and until when it drops.
    high: f32,
    falls: u64,
    value: f32,
    turned: i32,
    owed: f32,
    size: f32,
    /// The sizes of the last moments.
    of_late: Vec<(u64, f32)>,
    /// When the fingers were last apart.
    apart: u64,
}

/// The raised sign before it takes hold: since when, where, in how many looks, and how sure he
/// was of it in all of them together and in the best one.
struct Rising {
    since: u64,
    from: Vec2,
    looks: usize,
    sum: f32,
    most: f32,
    missed: bool,
}

#[derive(Default)]
pub struct Control {
    moves: Arc<Moves>,
    held: bool,
    /// The raised sign before it takes hold.
    rising: Option<Rising>,
    /// The last look with a hand, and the last that did something.
    seen: u64,
    used: u64,
    /// Nothing before this moment: the hand is on its way back, or down.
    after: u64,
    /// When the hand flew down, and what it showed before. It is a swipe once it stands there: it
    /// also goes down to the desk.
    fell: Option<(u64, Sign)>,
    /// The place it was last held before while it could swipe, and when.
    meant: Option<(u64, Vec2)>,
    /// The sign the hand makes: since when, and whether it was told.
    sums: Sums,
    sign: Option<(Sign, u64, bool)>,
    told: Option<(Sign, u64)>,
    /// The hand that steers, and the other one.
    hands: [Track; 2],
    /// It still shows the sign it took hold with.
    fresh: bool,
    /// What the sign says by being held is said, or it says something else.
    quiet: bool,
    /// This pinch has done its work.
    spent: bool,
    /// How many steps of each gesture are done, and since when.
    done: Vec<(usize, u64)>,
    /// A gesture that is done, where a longer one begins as it does: it waits until then.
    waiting: Option<(usize, u64)>,
    going: Option<Going>,
    /// Until when hands that close again go on with what they have just sized.
    again: u64,
    /// Since when fingers have been done with what they made smaller, still closed.
    small: Option<u64>,
    /// The hand moved the pointer since it took hold.
    pointed: bool,
    aimed: Aimed,
    /// What he may be about to click, about where the pointer is.
    pub near: Vec<Target>,
    clicked: Option<(u64, Vec2)>,
    /// After a click the pointer stands until then, unless the hand goes on from there.
    calm: Option<(u64, Vec2)>,
}

impl Control {
    pub fn held(&self) -> bool {
        self.held
    }

    /// What the PC does along with the hand.
    pub fn does(&self) -> Option<&Deed> {
        self.going.as_ref().map(|going| &self.moves.all[going.which].does)
    }

    /// Where the pointer stands for him. As long as he knows no screens that is somewhere else
    /// than on the desktop.
    pub fn stands(&self) -> Option<Vec2> {
        self.aimed.stands()
    }

    /// How often the pointer was drawn to something since he asked last, and how often for
    /// nothing.
    pub fn drew(&mut self) -> impl Iterator<Item = &'static str> + '_ {
        self.aimed.drew.drain(..)
    }

    /// Whether both hands do it.
    pub fn both(&self) -> bool {
        self.going.as_ref().is_some_and(|going| self.last(going.which).other.is_some())
    }

    /// The gesture of several steps that has come furthest: how many are done, and of how many.
    pub fn step(&self) -> Option<(usize, usize)> {
        self.done.iter().zip(&self.moves.all).map(|((done, _), gesture)| (*done, gesture.steps.len())).filter(|(done, of)| *done > 0 && done < of).max()
    }

    /// A hand is about to do something: the next looks come quickly.
    pub fn pending(&self) -> bool {
        self.held || self.rising.is_some() || self.sign.is_some_and(|(sign, .., told)| !told && !common(sign))
    }

    /// The same, and it is a matter of moments: every picture counts.
    pub fn rising(&self) -> bool {
        self.rising.is_some() || self.sign.is_some_and(|(sign, _, told)| !told && self.alone(sign))
    }

    /// Whether some gesture needs both hands.
    pub fn wants_both(&self) -> bool {
        self.held && self.moves.all.iter().flat_map(|gesture| &gesture.steps).any(|step| step.other.is_some())
    }

    /// The one hand does its part of a gesture that needs both.
    pub fn waits_for_both(&self) -> bool {
        self.hands[0].shown.is_some_and(|sign| !self.awaits(|_, step| step.other.is_some() && step.shows(sign)).is_empty())
    }

    /// Goes by `moves` from now on.
    pub fn learn(&mut self, now: u64, moves: &Arc<Moves>) -> Vec<Act> {
        if Arc::ptr_eq(&self.moves, moves) {
            return Vec::new();
        }
        let acts = if self.held { self.let_go(now) } else { Vec::new() };
        self.moves = moves.clone();
        acts
    }

    /// The hand has no say any more. A palm that is still up takes hold again only once it has
    /// been down.
    pub fn let_go(&mut self, now: u64) -> Vec<Act> {
        let mut acts = Vec::new();
        self.end(&mut acts);
        (self.seen, self.after) = (now, u64::MAX);
        acts
    }

    fn end(&mut self, acts: &mut Vec<Act>) {
        self.leave(self.seen, acts);
        if self.held {
            acts.push(Act::Hold(false));
        }
        *self = Self { moves: self.moves.clone(), told: self.told, ..Self::default() };
    }

    /// The hand that steered is the other one from now on: each goes on from where it was.
    pub fn changes_hands(&mut self) {
        self.hands.swap(0, 1);
        // (No swipe leads from the one to the other.)
        self.hands[0].late.clear();
        (self.quiet, self.fell) = (true, None);
        self.aimed.place = None;
    }

    /// `other`: Sir's second hand. `speaking`: J.A.I. is talking. `now` in milliseconds.
    pub fn update(&mut self, now: u64, hand: Option<Seen>, other: Option<Seen>, speaking: bool) -> Vec<Act> {
        let mut acts = Vec::new();
        let Some(hand) = hand else {
            if now.saturating_sub(self.seen) > if self.held { GONE } else { 500 } {
                self.end(&mut acts);
            }
            return acts;
        };
        self.seen = now;
        self.follow_sign(now, &hand.says, &mut acts);
        if !self.held {
            self.rise(now, &hand, speaking, &mut acts);
            return acts;
        }
        let going = self.going.is_some();
        let hand = self.read(hand, false);
        let beside = self.beside(now, 0);
        let past = self.hands[0].look(now, &hand, going, beside);
        // (Fingers that held on to something measure nothing as they open.)
        // (But once they have stayed closed for a while after they made it smaller, they make it larger again.)
        if (going || self.spent) && past.as_ref().is_some_and(|past| past.sign.is_some_and(pinches)) {
            self.hands[0].opens = self.small.filter(|since| !going && now - since >= SMALLS).map_or(0, |_| now + OPENS);
        }
        if past.is_some() && self.hands[0].shown.is_some_and(pinches) && self.does() == Some(&Deed::Pointer) {
            acts.extend(self.aimed.back(self.hands[0].closes.unwrap_or(now)));
        }
        let mut joined = false;
        if let Some(other) = other.map(|other| self.read(other, true)) {
            let beside = self.beside(now, 1);
            joined = self.hands[1].look(now, &other, self.both(), beside).is_some();
        } else if now.saturating_sub(self.hands[1].seen) > if self.both() { BLURS } else { 500 } {
            self.hands[1] = Track::default();
        }
        if let Some(past) = past {
            self.over(now, &past, &mut acts);
            (self.quiet, self.fresh, self.spent) = (false, false, false);
        }
        self.keeps(now, joined, &mut acts);
        self.sweeps(now, &mut acts);
        if let (Some(way), Some(sign)) = (self.hands[0].rested(now), self.hands[0].shown) {
            self.moved(now, sign, &way, &mut acts);
        }
        // (A click that waited for what the fingers may measure, once the hand goes on instead:
        // where the pointer has stood for it.)
        if self.hands[0].moved && now < self.hands[0].opens {
            if let Some((which, _)) = self.waiting.take() {
                self.fire(now, which, &mut acts);
            }
        }
        self.follow(now, &hand, &mut acts);
        if let Some((which, _)) = self.waiting.filter(|(_, until)| now >= *until && !self.goes_on(now)) {
            self.fire(now, which, &mut acts);
        }
        self.forget(now);
        if acts.iter().any(|act| !matches!(act, Act::Move(by) if by.length() < 3.)) {
            self.used = now;
        }
        if now.saturating_sub(self.used) > RESTS {
            acts.extend(self.let_go(now));
        }
        acts.extend(self.means(now).map(Act::Means));
        acts
    }

    /// What a hand is held before that may swipe next: the window there is the one it means.
    fn means(&mut self, now: u64) -> Option<Vec2> {
        let (hand, second) = (&self.hands[0], self.second(now));
        // (While it scrolls it is held higher or lower than it means.)
        let level = self.going.as_ref().is_none_or(|going| going.value.abs() < LEVEL);
        let sign = hand.shown.filter(|sign| level && self.may_swipe(*sign) && now >= self.after && self.fell.is_none_or(|(since, _)| now - since >= 400))?;
        let swipes = self.awaits(|i, step| matches!(self.moves.all[i].does, Deed::Aside | Deed::Page) && step.fits(sign, second));
        // (The middle of all that: many a hand swings out a little first.)
        let late: Vec<&Late> = hand.late.iter().filter(|look| now - look.now <= RESTED && !swipes.is_empty()).collect();
        let mid = |axis: fn(Vec2) -> f32| {
            let mut all: Vec<f32> = late.iter().filter_map(|look| look.over.map(axis)).collect();
            all.sort_by(f32::total_cmp);
            all.get(all.len() / 2).copied()
        };
        let stands = late.len() >= 4 && (late[late.len() - 1].at - late[0].at).length() < DRIFTS;
        let over = vec2(mid(|at| at.x)?, mid(|at| at.y)?);
        self.meant = stands.then_some((now, over)).or(self.meant);
        stands.then_some(over)
    }

    /// A hand as his gestures have it: a sign none of them uses is the one it resembles, and
    /// fingers that go apart and together are one sign all the while. (Closed ones look like a
    /// fist as often as not, from the side: what they hold they hold on to.)
    fn read(&self, mut hand: Seen, other: bool) -> Seen {
        let going = self.going.as_ref().map(|going| self.last(going.which)).and_then(|step| Some((&step.way, if other { step.other? } else { step.hand })));
        // (Fingers in the shape of a grip whose tips touch go on holding what they hold.)
        if let Some((_, holds)) = going.filter(|(way, holds)| **way != Way::Spread && pinches(*holds)) {
            let shut = eframe::egui::remap_clamp(hand.gap, 0.15..=0.35, 1.0..=0.0);
            for sign in [Sign::Grip, Sign::Corner] {
                let part = hand.says[sign as usize] * shut;
                hand.says[sign as usize] -= part;
                hand.says[holds as usize] += part;
            }
        }
        for sign in Sign::ALL {
            let is = match going {
                Some((Way::Spread, spread)) if matches!(sign, Sign::Grip | Sign::Corner | Sign::Two | Sign::Three | Sign::Point | Sign::Pinch | Sign::PinchMiddle | Sign::Ok) => spread,
                Some((_, holds)) if sign == Sign::Fist && pinches(holds) => holds,
                _ if self.moves.uses(sign) => sign,
                _ => nearest(sign),
            };
            if is != sign {
                hand.says[is as usize] += std::mem::take(&mut hand.says[sign as usize]);
            }
        }
        // (Nor does a thumb hold the pointer still by touching a finger that means nothing.)
        for sign in [Sign::Pinch, Sign::PinchMiddle].into_iter().filter(|sign| !self.moves.uses(*sign) && !(*sign == Sign::Pinch && self.moves.uses(Sign::Ok))) {
            finger(sign).into_iter().for_each(|which| hand.closed[which] = 0.);
        }
        match going {
            // (Fingers that measure something hold nothing as they meet.)
            Some((Way::Spread, _)) => hand.closed = [0.; 2],
            Some((_, holds)) => finger(holds).into_iter().for_each(|which| hand.closed[which] = hand.closed[which].max(hand.says[holds as usize])),
            None => {}
        }
        hand
    }

    fn last(&self, which: usize) -> &Step {
        self.moves.all[which].steps.last().expect("a gesture has a step")
    }

    /// The next step of a gesture.
    fn next(&self, which: usize) -> Option<&Step> {
        self.moves.all[which].steps.get(self.done[which].0)
    }

    /// The other hand's sign, while he sees it.
    fn second(&self, now: u64) -> Option<Sign> {
        self.hands[1].shown.filter(|_| now.saturating_sub(self.hands[1].seen) < if self.both() { BLURS } else { 300 })
    }

    /// What the one hand says about the other, the one that steers (0) or the second one (1).
    fn beside(&self, now: u64, which: usize) -> Beside {
        if self.both() {
            return Beside::Both;
        }
        let there = &self.hands[1 - which];
        let Some(shown) = there.shown.filter(|_| now.saturating_sub(there.seen) < 300 && there.meant()) else { return Beside::Nothing };
        let missing = |(i, _): (usize, &(usize, u64))| {
            let step = self.next(i)?;
            let other = step.other?;
            if which == 0 { (other == shown).then_some(step.hand) } else { step.shows(shown).then_some(other) }
        };
        self.done.iter().enumerate().find_map(missing).map_or(Beside::Nothing, Beside::Waits)
    }

    /// The gestures whose next step is one like that.
    fn awaits(&self, is: impl Fn(usize, &Step) -> bool) -> Vec<usize> {
        (0..self.done.len()).filter(|i| self.next(*i).is_some_and(|step| is(*i, step))).collect()
    }

    /// Whether a gesture has this sign move next (`both`: with the other hand's as well).
    fn may_move(&self, sign: Sign, both: bool) -> bool {
        !self.awaits(|_, step| step.shows(sign) && step.way != Way::Still && (both || step.other.is_none())).is_empty()
    }

    /// Whether the hand is about to do the next step of a gesture that is under way.
    fn goes_on(&self, now: u64) -> bool {
        let shown = self.hands[0].shown.filter(|_| !self.quiet);
        shown.is_some_and(|sign| !self.awaits(|i, step| self.done[i].0 > 0 && step.fits(sign, self.second(now))).is_empty())
    }

    /// The gestures `steps` go one step on. One that is done with it comes true, once no longer
    /// one can, nor one with both hands.
    fn did(&mut self, now: u64, steps: Vec<usize>, acts: &mut Vec<Act>) {
        if steps.is_empty() {
            return;
        }
        let both = |i: &usize| self.next(*i).is_some_and(|step| step.other.is_some());
        // (What still waits and does not go on with this is complete.)
        if let Some((which, _)) = self.waiting.filter(|_| !steps.iter().any(|i| self.done[*i].0 > 0 || both(i))) {
            self.fire(now, which, acts);
        }
        (self.used, self.quiet) = (now, true);
        for i in &steps {
            self.done[*i] = (self.done[*i].0 + 1, now);
        }
        let (whole, begun): (Vec<usize>, Vec<usize>) = steps.into_iter().partition(|i| self.next(*i).is_none());
        let whole = whole.into_iter().max_by_key(|i| (self.moves.all[*i].steps.len(), self.last(*i).other.is_some(), Reverse(*i)));
        let opens = self.opens(now);
        let joins = |which: usize| {
            let shown = self.hands[0].shown.filter(|_| self.last(which).other.is_none() && self.second(now).is_some());
            shown.is_some_and(|sign| !self.awaits(|_, step| step.other.is_some() && step.shows(sign)).is_empty())
        };
        match whole {
            Some(which) if begun.is_empty() && !joins(which) && !opens => self.fire(now, which, acts),
            Some(which) if opens => {
                self.waiting = Some((which, self.hands[0].opens));
                self.calm = Some((self.hands[0].opens, self.hands[0].at[KNUCKLES]));
            }
            Some(which) => self.waiting = Some((which, LONGER + if begun.is_empty() { self.hands[0].since } else { now })),
            None => self.waiting = self.waiting.map(|(which, _)| (which, now + LONGER)),
        }
    }

    fn fire(&mut self, now: u64, which: usize, acts: &mut Vec<Act>) {
        self.done.fill((0, 0));
        self.waiting = None;
        let mut deed = self.moves.all[which].does.clone();
        if matches!(deed, Deed::Click | Deed::RightClick) {
            acts.extend(self.aimed.meets(&self.near));
            if let (Some((_, line)), Some(at)) = (self.aimed.ended.take().filter(|(ended, _)| self.aimed.known && now - ended <= 4000), self.aimed.stands()) {
                acts.push(Act::Learn { line, at });
            }
        }
        if deed == Deed::Click {
            // (A desktop allows 400 ms for the second click, Windows 500, and makes one of the
            // two itself. A hand may take its time.)
            const PAIRS: u64 = if cfg!(windows) { 500 } else { 400 };
            // (Two of them at one place.)
            let at = self.aimed.stands().unwrap_or_default();
            let since = self.clicked.replace((now, at)).filter(|(_, before)| (at - *before).length() < 60.).map(|(then, _)| now - then);
            if since.is_some_and(|since| since <= 900) {
                self.clicked = None;
            }
            if since.is_some_and(|since| since > PAIRS && since <= 900) {
                deed = Deed::DoubleClick;
            }
            self.calm = Some((now + 350, self.hands[0].at[KNUCKLES]));
        }
        let way = self.last(which).way.clone();
        acts.extend(match deed {
            Deed::Nothing => None,
            Deed::Aside => Some(Act::Aside(way)),
            Deed::Page => Some(Act::Page(way)),
            deed => Some(Act::Does(deed)),
        });
    }

    /// The hand shows another sign: what it did under the last one is complete.
    fn over(&mut self, now: u64, past: &Past, acts: &mut Vec<Act>) {
        let Some(sign) = past.sign else { return };
        if way_of(&past.way) != Way::Still {
            self.moved(now, sign, &past.way, acts);
        } else if !self.quiet && !past.down && (!past.moved || !self.may_move(sign, false)) && now - past.since >= stood(sign, past.before) {
            self.still(now, sign, past.before, false, acts);
        }
    }

    /// A sign that is held says so at once, or after a moment if it could also move. A pinch
    /// that could waits for its end. `joined`: the other hand has just shown its own.
    fn keeps(&mut self, now: u64, joined: bool, acts: &mut Vec<Act>) {
        let hand = &self.hands[0];
        let (since, moved, before, said) = (hand.since, hand.moved, hand.before, self.quiet);
        let Some(sign) = hand.shown.filter(|_| (!said || joined) && !hand.goes_down()) else { return };
        if !self.may_move(sign, self.second(now).is_some()) || !pinches(sign) && !moved && now - since >= HELD {
            self.quiet = true;
            self.still(now, sign, before, said, acts);
        }
    }

    /// `both`: only what takes both hands.
    fn still(&mut self, now: u64, sign: Sign, before: Option<Sign>, both: bool, acts: &mut Vec<Act>) {
        let second = self.second(now);
        // (One that means something without a hold is told as such. The hand that takes hold has
        // not said anything yet, and one that relaxes from pointing closes to no fist.)
        let told = self.fresh || self.alone(sign);
        let relaxed = sign == Sign::Fist && before != Some(Sign::Palm);
        let begins = |i: usize, step: &Step| !relaxed && (!told || self.moves.all[i].steps.len() > 1 || step.other.is_some());
        let steps = self.awaits(|i, step| step.way == Way::Still && step.fits(sign, second) && (!both || step.other.is_some()) && (self.done[i].0 > 0 || begins(i, step)));
        self.did(now, steps, acts);
    }

    /// A quick way to one side counts at once.
    fn sweeps(&mut self, now: u64, acts: &mut Vec<Act>) {
        let second = self.second(now);
        let goes_on = !self.awaits(|i, step| self.done[i].0 > 0 && (step.other.is_none() || second.is_some()) && step.way != Way::Still && !step.way.follows()).is_empty();
        // (Its way back is none, unless a gesture is under way that goes on from there.)
        if now < self.after && !goes_on {
            self.hands[0].way.clear();
            self.hands[0].late.clear();
            return;
        }
        self.swings(now, second, acts);
        let hand = &self.hands[0];
        // (The palm hardly moves as a hand swings, and goes quickly from one window to the next. In
        // the middle of a gesture it does not stand first.)
        let Some(sign) = hand.shown.filter(|sign| (!matches!(sign, Sign::Palm | Sign::Two) || goes_on) && !self.may_draw(*sign, second)) else { return };
        let quick = if sign == Sign::Palm { 350 } else { 600 };
        let late: Vec<Vec2> = hand.way.iter().filter(|(at, _)| now - at <= quick).map(|(_, p)| *p).collect();
        let ([first, .., last], true) = (&late[..], late.len() >= 3) else { return };
        let by = *last - *first;
        let (long, across) = (by.abs().max_elem(), by.abs().min_elem());
        // (Down counts once the hand stands there: it also goes down to the desk.)
        if long > 1.5 && across < long * 0.5 && !(by.y == long) {
            let way = if by.x.abs() < by.y.abs() { Way::Up } else if by.x > 0. { Way::Right } else { Way::Left };
            self.swept(now, sign, second, way, acts);
        }
    }

    /// Nothing is under way that goes with a hand to the side: only what goes by how high it is. (On
    /// their way two fingers often look like one that points.)
    fn may_swipe(&self, sign: Sign) -> bool {
        self.does().is_none_or(|does| matches!(does, Deed::Scroll | Deed::Volume) || sign == Sign::Two && *does == Deed::Pointer)
    }

    /// A hand that stands and then swings to one side, by its fingertips.
    fn swings(&mut self, now: u64, second: Option<Sign>, acts: &mut Vec<Act>) {
        let hand = &self.hands[0];
        if let Some((_, sign)) = self.fell.filter(|(since, sign)| (100..400).contains(&(now - since)) && self.may_swipe(*sign)) {
            let here = hand.late.last().map_or(Vec2::ZERO, |look| look.at);
            let followed = hand.late.first().is_some_and(|look| now - look.now > 100);
            if followed && hand.late.iter().filter(|look| now - look.now <= 100).all(|look| (look.at - here).length() < 0.3 && look.says[sign as usize] > 0.4) {
                return self.swept(now, sign, second, Way::Down, acts);
            }
        }
        let Some((way, sign, from, over)) = hand.flung(now).filter(|(_, sign, ..)| self.may_swipe(*sign) && !self.may_draw(*sign, second)) else { return };
        // (It stood too short where it flew off for that to be told before.)
        if self.meant.is_none_or(|(then, _)| from > then + RESTED) {
            self.meant = over.map(|over| (now, over));
        }
        if way != Way::Down {
            self.swept(now, sign, second, way, acts);
        } else if self.fell.is_none_or(|(since, _)| now - since >= 400) {
            self.fell = Some((now, sign));
        }
    }

    fn swept(&mut self, now: u64, sign: Sign, second: Option<Sign>, way: Way, acts: &mut Vec<Act>) {
        let steps = self.awaits(|_, step| step.way == way && step.fits(sign, second));
        if !steps.is_empty() {
            self.leave(now, acts);
            // (Whatever it has shown on its way.)
            acts.extend(self.meant.take().filter(|(then, _)| now - then < 1000).map(|(_, over)| Act::Means(over)));
            (self.after, self.fell) = (now + 800, None);
            self.hands[0].way.clear();
            self.hands[0].late.clear();
            self.did(now, steps, acts);
        }
    }

    /// The hand has gone a way under `sign` and stands, or shows another one.
    fn moved(&mut self, now: u64, sign: Sign, way: &[Vec2], acts: &mut Vec<Act>) {
        let second = self.second(now);
        let steps = match way_of(way) {
            Way::Still => return,
            Way::Drawn(_) => {
                // The shape of his it is most like. (The hand may have come a little way first.)
                let drawn: Vec<Vec<[f32; 2]>> = (0..4).map(|cut| shape(&way[way.len() * cut / 10..])).collect();
                let like = |step: &Step| match &step.way {
                    Way::Drawn(his) if step.fits(sign, second) => drawn.iter().map(|drawn| alike(drawn, his)).fold(0., f32::max),
                    _ => 0.,
                };
                let likes: Vec<f32> = (0..self.done.len()).map(|i| self.next(i).map_or(0., like)).collect();
                let best = likes.iter().copied().fold(ALIKE, f32::max);
                self.awaits(|i, _| likes[i] > ALIKE && likes[i] > best - 0.01)
            }
            // (An open hand that comes down has swung there, or it only sinks: `swings`.)
            Way::Down if sign == Sign::Palm && !self.may_draw(sign, second) => self.awaits(|i, step| self.done[i].0 > 0 && step.way == Way::Down && step.fits(sign, second)),
            straight if straight == Way::Down || self.may_draw(sign, second) => self.awaits(|_, step| step.way == straight && step.fits(sign, second)),
            _ => return,
        };
        if !steps.is_empty() {
            self.after = now + 800;
            self.did(now, steps, acts);
        }
    }

    /// Whether a gesture has these signs draw a shape next: then a straight way waits for its end.
    fn may_draw(&self, sign: Sign, second: Option<Sign>) -> bool {
        !self.awaits(|_, step| step.fits(sign, second) && matches!(step.way, Way::Drawn(_))).is_empty()
    }

    /// The PC goes along with the hands, while their signs are those of a gesture that has it.
    fn follow(&mut self, now: u64, hand: &Seen, acts: &mut Vec<Act>) {
        let second = self.second(now);
        let on = self.going.as_ref().map(|going| going.which);
        let can = |i: &usize| if on == Some(*i) { !self.left(now) } else { (!self.spent || self.last(*i).other.is_some()) && self.begins(now, *i) };
        let want = |main: Sign| {
            let fitting = self.awaits(|_, step| step.way.follows() && step.fits(main, second));
            fitting.into_iter().filter(can).max_by_key(|i| (self.last(*i).other.is_some(), self.moves.all[*i].steps.len(), Reverse(*i)))
        };
        // (Until the thumb and the finger measure something, the finger points.)
        let want = self.hands[0].shown.and_then(|main| want(main).or(matches!(main, Sign::Grip | Sign::Corner).then(|| want(Sign::Point)).flatten()));
        if on != want {
            self.leave(now, acts);
            // (A pinch that has done its work does no more, unless the other hand joins it.)
            if let Some(which) = want.filter(|i| !self.spent || self.last(*i).other.is_some()) {
                self.begin(now, which, hand, acts);
            }
        }
        let Some(mut going) = self.going.take() else {
            // (The pointer waits for what a pinch turns out to be, and goes on from there.)
            if let Some(aim) = hand.aim.filter(|_| self.hands[0].shown.is_some_and(pinches)) {
                self.aimed.step(now, aim, true, &[]);
            }
            return;
        };
        self.goes(now, &mut going, hand, acts);
        self.going = Some(going);
    }

    /// Whether fingers that were held closed for long have just opened, to measure something.
    fn opens(&self, now: u64) -> bool {
        now < self.hands[0].opens && !self.awaits(|_, step| step.way == Way::Spread).is_empty()
    }

    /// The hand went away from what its fingers measure, and points again, or they have been
    /// closed for a while.
    fn left(&self, now: u64) -> bool {
        let Some(going) = self.going.as_ref().filter(|going| self.last(going.which).way == Way::Spread) else { return false };
        now - going.apart > RELEASES || (self.hands[0].at[KNUCKLES] - self.hands[0].from).length() > if going.size == 1. { 0.3 } else { 0.6 }
    }

    fn begins(&self, now: u64, which: usize) -> bool {
        let (step, hand) = (self.last(which), &self.hands[0]);
        match step.way {
            // (The way back from a swipe turns no page.)
            Way::Free if now < self.after && matches!(self.moves.all[which].does, Deed::Scroll | Deed::Volume) => false,
            // (The same sign held still says something else, also where that was just done and
            // waits for more: moving it decides.)
            Way::Free => hand.moved || {
                let next = |(gesture, (done, _)): (&Gesture, &(usize, u64))| gesture.steps.get(done % gesture.steps.len().max(1)).is_some_and(|other| other.way == Way::Still && (other.hand, other.other) == (step.hand, step.other));
                !self.moves.all.iter().zip(&self.done).any(next)
            },
            Way::Spread => !hand.moved && now < hand.opens || hand.measures(now).is_some(),
            // (A hand that rests in view with its fingers closed joins nothing. Two that sized
            // something a moment ago go on with it.)
            _ => self.hands[1].since + 3 * LONGER >= hand.since && self.hands[1].meant() || now < self.again,
        }
    }

    fn begin(&mut self, now: u64, which: usize, hand: &Seen, acts: &mut Vec<Act>) {
        if let Some(Points { to, .. }) = hand.aim.filter(|aim| aim.known && !self.pointed && self.moves.all[which].does == Deed::Window) {
            // (The window he reaches for, not the one in use.)
            self.aimed = Aimed { known: true, at: Some(to), seen: now, ..Aimed::default() };
            self.pointed = true;
            acts.push(Act::Point(to));
        }
        match self.moves.all[which].does {
            Deed::Drag => acts.push(Act::Press(true)),
            Deed::Window => acts.push(Act::Take { carry: true, pointed: self.pointed }),
            Deed::Size => acts.push(Act::Take { carry: false, pointed: self.pointed && now >= self.again }),
            _ => {}
        }
        let high = self.hands[0].at[PALM].y;
        let opens = now < self.hands[0].opens && self.last(which).way == Way::Spread;
        let from = match self.last(which).way {
            // (From where they touched.)
            Way::Spread if opens => 0.1,
            Way::Spread => self.hands[0].measures(now).unwrap_or(hand.gap.min(1.6)),
            Way::Apart => self.apart(),
            _ => high,
        };
        (self.quiet, self.used) = (true, now);
        if self.done[which].0 > 0 || opens {
            // (The longer gesture came true, not the one that waited for it.)
            self.waiting = None;
        }
        if self.last(which).way == Way::Spread {
            self.hands[0].from = self.hands[0].at[KNUCKLES];
        }
        let steady = Steady { at: opens.then_some((now, Vec2::ZERO)), ..Steady::default() };
        self.going = Some(Going { which, from, then: now, steady, high, falls: 0, value: 0., turned: 0, owed: 0., size: 1., of_late: Vec::new(), apart: now });
    }

    /// From one palm to the other. (And a little more: from hands that touch, the first
    /// centimetres would be many times as far.)
    fn apart(&self) -> f32 {
        (self.hands[0].last[PALM] - self.hands[1].last[PALM]).length() + 1.5 * self.hands[0].size
    }

    fn goes(&mut self, now: u64, going: &mut Going, hand: &Seen, acts: &mut Vec<Act>) {
        let does = &self.moves.all[going.which].does;
        let (way, high) = (&self.last(going.which).way, self.hands[0].at[PALM].y);
        let dt = now.saturating_sub(std::mem::replace(&mut going.then, now)).min(200) as f32 / 1000.;
        let fell = high - std::mem::replace(&mut going.high, high);
        if matches!(does, Deed::Pointer | Deed::Window | Deed::Drag) {
            // (What he carries stays where it is as the fingers open.)
            let stands = self.hands[0].open.is_some() || *does == Deed::Pointer && hand.closing;
            if self.calm.is_some_and(|(until, at)| now >= until || (self.hands[0].at[KNUCKLES] - at).length() > 0.15) {
                self.calm = None;
            }
            // (What he drags goes where he takes it.)
            let near = if *does == Deed::Pointer { &self.near[..] } else { &[] };
            if let Some(went) = hand.aim.and_then(|aim| self.aimed.step(now, aim, self.calm.is_some() || stands, near)) {
                self.pointed = true;
                if let Some(aim) = hand.aim.filter(|_| *does == Deed::Window) {
                    acts.push(Act::Carries { ahead: self.aimed.ahead, hand: aim.hand });
                }
                acts.push(went);
            }
            return;
        }
        // How far up the hand is, or how far apart: a hand's length is 1.
        going.value = match way {
            Way::Free => {
                // The hand drops to the desk, to let go: that way turns nothing down. (Five
                // hands a second. A quick turn of the volume is three.)
                if fell > dt * 5. {
                    going.falls = now + 400;
                }
                if now < going.falls {
                    // (Scrolling goes on from where it began, if it was only a quick move.)
                    if *does != Deed::Scroll {
                        going.from += fell;
                    }
                    return;
                }
                going.from - high
            }
            Way::Spread => {
                if hand.gap > CLOSE {
                    going.apart = now;
                }
                // (A finger that only points on that way changes no window's size.)
                let off = hand.gap.min(1.6) - going.from;
                (off.abs() - 0.1).max(0.).copysign(off) * 2.3
            }
            Way::Apart if self.hands[1].seen == now => 2. * (self.apart() / going.from).ln(),
            _ => going.value,
        };
        match does {
            Deed::Volume => {
                // (Ten centimetres, about a hand, are thirty percent.)
                let want = (going.value * 30.) as i32;
                if (want - going.turned).abs() >= 2 {
                    acts.push(Act::Volume(want - going.turned));
                    going.turned = want;
                }
            }
            Deed::Scroll => {
                // Above where it began the page goes up, below it down, and the farther the faster.
                let off = -going.value;
                going.owed += (off.abs() - LEVEL).max(0.) * off.signum() * 14. * dt;
                if going.owed.abs() >= 0.25 {
                    acts.push(Act::Scroll(std::mem::take(&mut going.owed)));
                }
            }
            Deed::Size => {
                let (value, _) = going.steady.step(now, vec2(going.value, 0.), 1.);
                let size = (value.x * 0.5).exp().clamp(0.2, 5.);
                going.of_late.retain(|(at, _)| now - at <= 1200);
                going.of_late.push((now, size));
                // (A hand that only stands there changes nothing.)
                if (size / going.size - 1.).abs() > if going.size == 1. { 0.06 } else { 0.01 } {
                    going.size = size;
                    acts.push(Act::Size(size));
                }
            }
            _ => {}
        }
    }

    /// The PC goes along no more.
    fn leave(&mut self, now: u64, acts: &mut Vec<Act>) {
        let Some(going) = self.going.take() else { return };
        self.done[going.which].0 = 0;
        self.small = None;
        match self.moves.all[going.which].does {
            Deed::Drag => acts.push(Act::Press(false)),
            Deed::Window => acts.push(Act::Drop),
            Deed::Size => {
                // (The fingers spread, or the hands part, as they open to let go: that is no part
                // of it, nor is any way they went after that.)
                let (both, began) = (self.last(going.which).way == Way::Apart, going.of_late.first().map_or(now, |(at, _)| *at));
                let opened = self.hands.iter().map(|hand| hand.open.unwrap_or(hand.opened)).filter(|at| both && *at > began && now.saturating_sub(*at) <= BLURS).min();
                let until = opened.map_or(now, |at| at.min(now)).min(now.saturating_sub(140)).saturating_sub(60);
                let meant = going.of_late.iter().rev().find(|(at, _)| *at <= until).or(going.of_late.first());
                if let Some((_, size)) = meant.filter(|(_, size)| *size != going.size) {
                    acts.push(Act::Size(*size));
                }
                acts.push(Act::Drop);
                self.again = now + 1000;
            }
            _ => {}
        }
        // (Fingers that stayed closed are done with the size, and stay a pinch that has done its
        // work: as they open they neither click nor pull the window large again.)
        if self.last(going.which).way == Way::Spread && now - going.apart > RELEASES {
            (self.hands[0].shown, self.hands[0].moved, self.spent, self.small) = (Some(Sign::Pinch), true, true, Some(now));
            return;
        }
        self.spent = self.hands[0].shown.is_some_and(|sign| pinches(sign) && self.last(going.which).shows(sign));
    }

    /// A gesture that was begun and does not go on is none.
    fn forget(&mut self, now: u64) {
        let other = self.hands[0].shown.filter(|sign| *sign != Sign::Palm && now - self.hands[0].since >= 400);
        let on = self.going.as_ref().map(|going| going.which);
        for (i, ((done, at), gesture)) in self.done.iter_mut().zip(&self.moves.all).enumerate() {
            let Some(step) = gesture.steps.get(*done).filter(|_| *done > 0) else { continue };
            if on == Some(i) {
                *at = now;
            } else if now - *at > NEXT || other.is_some_and(|sign| !step.shows(sign) && !gesture.steps[*done - 1].shows(sign)) {
                *done = 0;
            }
        }
    }

    /// The sign that takes hold goes up and stays there.
    fn rise(&mut self, now: u64, hand: &Seen, speaking: bool, acts: &mut Vec<Act>) {
        let start = self.moves.start;
        let [first, each, average, best] = RAISED;
        let sure = hand.starts(start);
        let bad = sure < if self.rising.is_some() { each } else { first };
        // (One bad look is none.)
        if bad && !self.rising.as_mut().is_some_and(|up| !std::mem::replace(&mut up.missed, true)) {
            self.rising = None;
            if hand.sign() != Some(start) {
                self.after = self.after.min(now);
            }
            return;
        }
        if now < self.after {
            return;
        }
        let new = || Rising { since: now, from: hand.palm, looks: 0, sum: 0., most: 0., missed: false };
        let up = self.rising.get_or_insert_with(new);
        // (A hand that waves is meant for someone else. One he was in doubt about all the while
        // gets another chance.)
        if (hand.palm - up.from).length() > hand.size * 0.35 || now.saturating_sub(up.since) > 2 * TAKES {
            *up = new();
        }
        (up.looks, up.sum, up.most) = (up.looks + 1, up.sum + sure, up.most.max(sure));
        let still = now.saturating_sub(up.since);
        let clear = !bad && up.sum >= average * up.looks as f32 && up.most >= best;
        if speaking && still >= HUSHES && up.looks >= 2 && clear {
            acts.push(Act::Hush);
            (self.rising, self.after) = (None, u64::MAX);
        } else if !speaking && still >= TAKES && up.looks >= 3 && clear {
            acts.push(Act::Hold(true));
            (self.held, self.used, self.rising) = (true, now, None);
            (self.fresh, self.quiet) = (true, start != Sign::Palm);
            self.done = vec![(0, 0); self.moves.all.len()];
            self.hands = [Track { shown: Some(start), since: now, ..Track::default() }, Track::default()];
        }
    }

    fn follow_sign(&mut self, now: u64, says: &Says, acts: &mut Vec<Act>) {
        self.sums.add(now, says);
        self.sign = match (self.sign, self.sums.best().filter(|(_, sum)| *sum > 1.2)) {
            (Some((was, since, told)), Some((is, _))) if was == is => Some((is, since, told)),
            (_, Some((is, _))) => Some((is, now, false)),
            _ => None,
        };
        let Some((sign, since, mut told)) = self.sign else { return };
        if self.alone(sign) && !told && now.saturating_sub(since) >= 330 {
            told = true;
            self.sign = Some((sign, since, true));
            // (The same sign again within two seconds is the one still held, read badly between.)
            if self.told.is_none_or(|(last, at)| last != sign || now.saturating_sub(at) > 2000) {
                // (What it clicks is what he pointed at before his fingers changed.)
                if self.held && matches!(self.moves.sign(sign), Some(Deed::Click | Deed::DoubleClick | Deed::RightClick)) {
                    acts.extend(self.aimed.back(since.saturating_sub(BENDS)));
                }
                acts.push(Act::Sign(sign));
            }
        }
        if told {
            self.told = Some((sign, now));
        }
    }

    /// Whether a sign says something by itself now. Once the hand holds the PC only a few do,
    /// and none that is a step of a longer gesture.
    fn alone(&self, sign: Sign) -> bool {
        let part = |gesture: &Gesture| gesture.steps.len() > 1 && gesture.steps.iter().any(|step| step.shows(sign));
        sign != self.moves.start && if self.held { always(sign) && !self.moves.all.iter().any(part) } else { !common(sign) }
    }
}

/// Sir shows him a gesture: what his hands do, sign after sign.
#[derive(Default)]
pub struct Lesson {
    hands: [Track; 2],
    steps: Vec<(u64, Step)>,
    seen: u64,
    changed: u64,
    learning: Learning,
    /// Sir says his sign is none of those he knows, and which of them it looks just like all the
    /// same.
    pub anew: bool,
    pub like: Option<Sign>,
    /// The sign of his own he has learnt from it.
    pub shape: Option<Shape>,
}

impl Lesson {
    /// Sir says that what he shows is a sign of his own, whatever it looks like.
    pub fn is_new(&mut self) {
        *self = Self { anew: true, ..Self::default() };
    }

    /// How much he has seen of a sign he does not know, of 1.
    pub fn learns(&self) -> f32 {
        self.learning.share()
    }

    /// Before each look: whether he holds a sign that is none he knows. True: he has just learnt
    /// it. (One new sign for a gesture.)
    pub fn learn(&mut self, now: u64, hand: &Hand, moves: &Moves) -> bool {
        if self.shape.is_some() || moves.next_own().is_none() {
            return false;
        }
        self.like = hand.like().filter(|_| self.anew);
        let Some((since, mut shape)) = self.learning.look(now, hand, self.anew) else { return false };
        // (One of his own that he shows once more is that one, learnt anew.)
        let Some(sign) = moves.shapes.iter().find(|old| old.is_like(&shape)).map(|old| old.sign).or_else(|| moves.next_own()) else { return false };
        shape.sign = sign;
        // (What he took it for until now was none of it.)
        self.steps.retain(|(at, _)| *at < since);
        (self.hands, self.changed, self.shape) = (Default::default(), now, Some(shape));
        true
    }

    pub fn look(&mut self, now: u64, hand: Option<Seen>, other: Option<Seen>) {
        let Some(mut hand) = hand.filter(|_| !self.anew || self.shape.is_some()) else { return };
        self.seen = now;
        // (A thumb that comes and goes makes no new sign.)
        if let Some(shown) = self.hands[0].shown.filter(|shown| hand.sign().map(nearest) == Some(nearest(*shown))) {
            hand.says = shown.certain();
        }
        if let Some(past) = self.hands[0].look(now, &hand, false, Beside::Nothing) {
            self.went(now, &past.way);
            if let Some(sign) = self.hands[0].shown {
                self.add(now, Step::new(sign, Way::Still));
            }
        }
        if let Some(way) = self.hands[0].rested(now) {
            self.went(now, &way);
        }
        match other {
            Some(other) => drop(self.hands[1].look(now, &other, false, Beside::Nothing)),
            None if now.saturating_sub(self.hands[1].seen) > 500 => self.hands[1] = Track::default(),
            None => {}
        }
        let second = self.hands[1].shown.filter(|_| now - self.hands[1].since >= RESTED);
        if let Some((_, step)) = self.steps.last_mut().filter(|(_, step)| second.is_some() && step.other != second) {
            if step.other.is_none() {
                (step.other, self.changed) = (second, now);
            } else {
                let step = Step { hand: step.hand, other: second, way: Way::Still };
                self.add(now, step);
            }
        }
    }

    fn add(&mut self, now: u64, step: Step) {
        self.steps.push((now, step));
        self.changed = now;
    }

    fn went(&mut self, now: u64, way: &[Vec2]) {
        let way = way_of(way);
        let Some((_, step)) = self.steps.last_mut().filter(|_| way != Way::Still) else { return };
        if step.way == Way::Still {
            (step.way, self.changed) = (way, now);
        } else {
            let step = Step { way, ..step.clone() };
            self.add(now, step);
        }
    }

    /// What he has shown. A sign that came and went in a moment was none, and the open hand
    /// before and after belongs to no gesture.
    pub fn steps(&self) -> Vec<Step> {
        let ends = self.steps.iter().skip(1).map(|(at, _)| *at).chain([self.seen]);
        let long = |step: &Step| if pinches(step.hand) { 50 } else { RESTED };
        let mut steps: Vec<Step> = self.steps.iter().zip(ends).filter(|((at, step), end)| step.way != Way::Still || end - at >= long(step)).map(|((_, step), _)| step.clone()).collect();
        steps.dedup_by(|this, last| this == last && !pinches(this.hand));
        let open = Step::new(Sign::Palm, Way::Still);
        while steps.len() > 1 && steps.last() == Some(&open) {
            steps.pop();
        }
        while steps.len() > 1 && steps[0] == open {
            steps.remove(0);
        }
        steps.truncate(MOST);
        steps
    }

    /// Whether that was all: his hand is gone, or does nothing more.
    pub fn over(&self, now: u64) -> bool {
        let steps = self.steps();
        let gone = now.saturating_sub(self.seen) > 900;
        // (While he is still learning a sign, nothing is over.)
        !steps.is_empty() && steps != [Step::new(Sign::Palm, Way::Still)] && (gone || self.learns() == 0. && now.saturating_sub(self.changed) > 1800)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays him hands, thirty looks a second.
    struct Player {
        control: Control,
        now: u64,
        speaking: bool,
        acts: Vec<Act>,
        /// The other hand, as long as it is up.
        other: Option<Seen>,
    }

    fn seen(sign: Option<Sign>, x: f32, y: f32) -> Seen {
        let at = vec2(x, y);
        let far = |touches: bool| if touches { 0.1 } else { 1.2 };
        let (gap, second) = (far(matches!(sign, Some(Sign::Ok | Sign::Pinch))), far(sign == Some(Sign::PinchMiddle)));
        let says = sign.map(Sign::certain).unwrap_or_default();
        // (He was not shown his screens.)
        let aim = Some(Points { line: at / 10., to: at * 7., ahead: Vec2::ZERO, hand: 700., known: false });
        let closed = [says[Sign::Ok as usize] + says[Sign::Pinch as usize], says[Sign::PinchMiddle as usize]];
        let tips = at - vec2(0., if matches!(sign, Some(Sign::Palm | Sign::Four)) { 150. } else { 60. });
        Seen { says, gap, second, closed, palm: at, knuckles: at, tip: at, tips, size: 100., raised: says[Sign::Palm as usize], closing: false, aim, over: None }
    }

    impl Player {
        fn new(moves: Moves) -> Self {
            let mut control = Control::default();
            control.learn(0, &Arc::new(moves));
            Self { control, now: 10_000, speaking: false, acts: Vec::new(), other: None }
        }

        /// The hand for so many milliseconds, `at` telling it by how far of the time is gone
        /// (0 to 1).
        fn plays(&mut self, ms: u64, at: impl Fn(f32) -> Option<Seen>) -> Vec<Act> {
            let from = self.acts.len();
            for step in 1..=ms / 33 {
                self.now += 33;
                let acts = self.control.update(self.now, at((step * 33) as f32 / ms as f32), self.other, self.speaking);
                self.acts.extend(acts);
            }
            self.acts[from..].to_vec()
        }

        /// The hand stands and swings to his right from the wrist, with fingers so long: its palm
        /// hardly moves, and on the way no sign can be read.
        fn swings(&mut self, sign: Sign, long: f32) -> Vec<Act> {
            let looks = |t: f32| {
                let palm = seen((!(0.2..0.9).contains(&t)).then_some(sign), 30. * t, 0.);
                Seen { tips: palm.palm + vec2((t * 2.2 - 1.1).sin(), -(t * 2.2 - 1.1).cos()) * long, ..palm }
            };
            self.plays(300, |_| Some(looks(0.)));
            self.plays(200, |t| Some(looks(t)))
        }

        fn holds(&mut self, ms: u64, sign: Sign, x: f32, y: f32) -> Vec<Act> {
            self.plays(ms, |_| Some(seen(Some(sign), x, y)))
        }

        fn goes(&mut self, ms: u64, sign: Sign, from: (f32, f32), to: (f32, f32)) -> Vec<Act> {
            self.plays(ms, |t| Some(seen(Some(sign), from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)))
        }

        /// Draws lines from point to point, in hands, and rests.
        fn draws(&mut self, ms: u64, sign: Sign, points: &[(f32, f32)]) -> Vec<Act> {
            let mut acts = Vec::new();
            for way in points.windows(2) {
                acts.extend(self.goes(ms, sign, (way[0].0 * 100., way[0].1 * 100.), (way[1].0 * 100., way[1].1 * 100.)));
            }
            let end = points[points.len() - 1];
            acts.extend(self.holds(400, sign, end.0 * 100., end.1 * 100.));
            acts
        }
    }

    /// A hand that has taken hold, with these gestures besides the first ones.
    fn held_with(more: Vec<Gesture>) -> Player {
        let mut moves = Moves::default();
        moves.all.extend(more);
        let mut player = Player::new(moves);
        assert_eq!(player.holds(700, Sign::Palm, 0., 0.), [Act::Hold(true)]);
        player
    }

    fn held() -> Player {
        held_with(Vec::new())
    }

    fn gesture(steps: Vec<Step>, order: &str) -> Gesture {
        Gesture { steps, does: Deed::Order(order.into()) }
    }

    fn still(signs: &[Sign], order: &str) -> Gesture {
        gesture(signs.iter().map(|sign| Step::new(*sign, Way::Still)).collect(), order)
    }

    fn said(order: &str) -> Act {
        Act::Does(Deed::Order(order.into()))
    }

    /// What the acts come to, without the pointer's way.
    fn done(acts: Vec<Act>) -> Vec<Act> {
        acts.into_iter().filter(|act| !matches!(act, Act::Move(_) | Act::Carries { .. })).collect()
    }

    fn way(acts: &[Act]) -> Vec2 {
        acts.iter().fold(Vec2::ZERO, |sum, act| if let Act::Move(by) = act { sum + *by } else { sum })
    }

    #[test]
    fn only_a_raised_palm_held_still_takes_hold() {
        // A third of a second is needed.
        let mut player = Player::new(Moves::default());
        assert!(player.holds(300, Sign::Palm, 0., 0.).is_empty() && player.control.pending());
        assert_eq!(player.holds(200, Sign::Palm, 0., 0.), [Act::Hold(true)]);
        // A wave, a fist, a pointing finger, a pinch and a hand lying flat do not.
        let mut player = Player::new(Moves::default());
        assert!(player.plays(3000, |t| Some(seen(Some(Sign::Palm), (t * 40.).sin() * 90., 0.))).is_empty());
        for sign in [Sign::Fist, Sign::Point, Sign::Pinch] {
            assert!(player.holds(2000, sign, 0., 0.).is_empty());
        }
        assert!(player.plays(2000, |_| Some(Seen { raised: 0., ..seen(Some(Sign::Palm), 0., 0.) })).is_empty());
        assert!(!player.control.held());
        // One he is a little in doubt about in most looks does; one that is never clear does not.
        let doubtful = |clear: f32| move |t: f32| Some(Seen { raised: if (t * 1000.) as u64 % 200 < 40 { clear } else { 0.4 }, ..seen(None, 0., 0.) });
        assert_eq!(Player::new(Moves::default()).plays(700, doubtful(0.8)), [Act::Hold(true)]);
        assert!(Player::new(Moves::default()).plays(3000, doubtful(0.5)).is_empty());
        // Down it lets go, once it can no longer have been missed only.
        let mut player = held();
        assert!(player.plays(2400, |_| None).is_empty() && player.control.held());
        assert_eq!(player.plays(300, |_| None), [Act::Hold(false)]);
        // Resting in the air it lets go too, and does not take hold again before it was down.
        let mut player = held();
        assert_eq!(player.holds(12_000, Sign::Palm, 0., 0.), [Act::Hold(false)]);
        player.plays(700, |_| None);
        assert_eq!(player.holds(600, Sign::Palm, 0., 0.), [Act::Hold(true)]);
        // Another sign can do it, if Sir likes that better. Then the palm does not.
        let mut player = Player::new(Moves { start: Sign::Rock, ..Moves::default() });
        assert!(player.holds(2000, Sign::Palm, 0., 0.).is_empty());
        assert_eq!(player.holds(700, Sign::Rock, 0., 0.), [Act::Hold(true)]);
        player.holds(300, Sign::Palm, 0., 0.);
        assert_eq!(player.holds(300, Sign::Fist, 0., 0.), [Act::Does(Deed::PlayPause)]);
    }

    #[test]
    fn a_palm_silences_him_and_then_steers_nothing() {
        let mut player = Player::new(Moves::default());
        player.speaking = true;
        assert_eq!(player.holds(400, Sign::Palm, 0., 0.), [Act::Hush]);
        // He is silent; the palm that is still up does not take hold of the PC.
        player.speaking = false;
        assert!(player.holds(3000, Sign::Palm, 0., 0.).is_empty());
        // Closed and raised again it does.
        player.holds(300, Sign::Fist, 0., 0.);
        assert_eq!(player.holds(600, Sign::Palm, 0., 0.), [Act::Hold(true)]);
    }

    #[test]
    fn a_swipe_goes_one_way_and_the_way_back_is_none() {
        let mut player = held();
        let mut acts = player.goes(260, Sign::Palm, (0., 0.), (260., 0.));
        acts.extend(player.goes(400, Sign::Palm, (260., 0.), (0., 0.)));
        assert_eq!(acts, [Act::Aside(Way::Right)], "to his right, and back in his own time");
        player.holds(900, Sign::Palm, 0., 0.);
        assert_eq!(player.goes(260, Sign::Palm, (0., 0.), (-260., 0.)), [Act::Aside(Way::Left)]);
        player.holds(900, Sign::Palm, -260., 0.);
        // Slowly to the side is no swipe.
        assert!(player.goes(1500, Sign::Palm, (-260., 0.), (100., 0.)).is_empty());
        player.holds(900, Sign::Palm, 100., 0.);
        assert_eq!(player.goes(260, Sign::Palm, (100., 0.), (100., -260.)), [Act::Page(Way::Up)]);
        player.holds(900, Sign::Palm, 100., -260.);
        // Down counts once the hand stands there: this one goes on down to the desk.
        assert!(player.goes(260, Sign::Palm, (100., -260.), (100., 0.)).is_empty());
        assert_eq!(player.holds(300, Sign::Palm, 100., 0.), [Act::Page(Way::Down)]);
        player.holds(900, Sign::Palm, 100., 0.);
        assert!(player.goes(700, Sign::Palm, (100., 0.), (100., 700.)).is_empty());
        assert!(player.plays(2400, |_| None).is_empty());
    }

    #[test]
    fn a_hand_that_swings_from_the_wrist_swipes_too() {
        let mut player = held();
        assert_eq!(player.swings(Sign::Palm, 130.), [Act::Aside(Way::Right)]);
        player.holds(1200, Sign::Palm, 30., 0.);
        // One that was down for a moment and comes up again has not swung up.
        let up = |gone: u64| {
            let mut player = held();
            player.holds(600, Sign::Palm, 0., 0.);
            player.plays(gone, |_| None);
            player.goes(166, Sign::Palm, (0., -190.), (0., -200.))
        };
        assert_eq!((up(99), up(165)), (vec![Act::Page(Way::Up)], vec![]));
        // One that points does nothing by it, nor does one whose fingers close.
        assert!(done(player.swings(Sign::Point, 130.)).is_empty());
        player.holds(900, Sign::Palm, 0., 0.);
        assert!(done(player.swings(Sign::Palm, 60.)).is_empty());
    }

    #[test]
    fn two_fingers_swipe_too_and_scroll_nothing_by_it() {
        let scrolls = |acts: &[Act]| acts.iter().any(|act| matches!(act, Act::Scroll(_)));
        let mut player = held();
        assert_eq!(done(player.swings(Sign::Two, 130.)), [Act::Aside(Way::Right)]);
        // On the way back, higher or lower, they turn nothing. Then they do.
        assert!(done(player.goes(600, Sign::Two, (30., 0.), (0., -80.))).is_empty());
        player.holds(400, Sign::Two, 0., -80.);
        assert!(scrolls(&player.goes(700, Sign::Two, (0., -80.), (0., 0.))));
        // While they scroll, too.
        assert_eq!(done(player.swings(Sign::Two, 130.)).last(), Some(&Act::Aside(Way::Right)));
        player.holds(1200, Sign::Two, 30., 0.);
        // They go quickly from one thing to the next: that is none, nor is the whole hand's way.
        assert!(!player.swings(Sign::Two, 90.).contains(&Act::Aside(Way::Right)));
        player.holds(1200, Sign::Two, 30., 0.);
        assert!(!player.goes(400, Sign::Two, (30., 0.), (230., 0.)).contains(&Act::Aside(Way::Right)));
    }

    #[test]
    fn a_hand_that_may_swipe_means_what_it_is_held_before() {
        let looks = |sign: Sign, x: f32, over: f32| Some(Seen { over: Some(vec2(over, 500.)), ..seen(Some(sign), x, 0.) });
        let means = |acts: &[Act]| acts.iter().filter_map(|act| if let Act::Means(at) = act { Some(at.x) } else { None }).collect::<Vec<f32>>();
        for sign in [Sign::Palm, Sign::Two] {
            let mut player = held();
            let meant = means(&player.plays(600, |_| looks(sign, 0., 700.)));
            assert!(meant.len() > 5 && meant.iter().all(|x| *x == 700.), "{sign:?} {meant:?}");
            // It goes over slowly: so does what it means.
            assert_eq!(means(&player.plays(900, |t| looks(sign, 100. * (t * 2.).min(1.), 700. + 800. * (t * 2.).min(1.)))).last(), Some(&1500.));
            // It swings out a little and swipes: it means what it stood before, not what it flies over.
            player.plays(66, |t| looks(sign, 100. - 25. * t, 1500. - 200. * t));
            let acts = player.plays(260, |t| looks(sign, 75. + 280. * t, 1300. + 2200. * t));
            let at = acts.iter().position(|act| *act == Act::Aside(Way::Right)).expect("a swipe");
            assert_eq!(means(&acts[..=at]).last(), Some(&1500.), "{sign:?}");
            // Until it is back it means nothing.
            assert!(means(&player.plays(660, |t| looks(sign, 355. - 355. * t, 3500. - 2800. * t))).is_empty());
            assert_eq!(means(&player.plays(600, |_| looks(sign, 0., 700.))).last(), Some(&700.));
            // A finger that points has the pointer for that.
            player.plays(200, |_| looks(Sign::Point, 0., 700.));
            assert!(means(&player.plays(600, |t| looks(Sign::Point, 60. * t, 700. + 400. * t))).is_empty());
            // It goes on to the next window and swipes at once: it means where it flew off.
            player = held();
            player.plays(600, |_| looks(sign, 0., 700.));
            assert!(means(&player.plays(1300, |t| looks(sign, 420. * t, 700. + 1300. * t))).iter().all(|x| *x < 1200.));
            let acts = player.plays(260, |t| looks(sign, 420. + 280. * t, 2000. + 1500. * t));
            let at = acts.iter().position(|act| *act == Act::Aside(Way::Right)).expect("a swipe");
            assert!(means(&acts[..=at]).last().is_some_and(|x| (1700. ..2300.).contains(x)), "{sign:?} {acts:?}");
            // It lets go of the PC as ever.
            player.plays(900, |_| looks(sign, 0., 700.));
            assert_eq!(player.plays(12_000, |_| looks(sign, 0., 700.)).iter().filter(|act| **act == Act::Hold(false)).count(), 1);
        }
    }

    #[test]
    fn a_list_from_before_the_swipes_gets_them_once() {
        let of = |moves: &Moves| moves.all.iter().filter(|gesture| matches!(gesture.does, Deed::Aside | Deed::Page)).count();
        let old = |mut moves: Moves| {
            moves.all.retain(|gesture| !matches!(gesture.does, Deed::Aside | Deed::Page));
            let mut kept = serde_json::json!(moves);
            kept.as_object_mut().unwrap().retain(|knows, _| !["swipes", "two_swipe"].contains(&knows.as_str()));
            serde_json::from_value::<Moves>(kept).unwrap()
        };
        assert_eq!(of(&old(Moves::default()).with_swipes()), 6);
        // What a swipe of his does already it goes on doing.
        let mut his = Moves::default();
        his.all.push(Gesture { steps: vec![Step::new(Sign::Palm, Way::Left)], does: Deed::Previous });
        let his = old(his).with_swipes();
        assert_eq!((of(&his), his.all.iter().filter(|gesture| gesture.does == Deed::Previous).count()), (5, 1));
        // What he took out of it stays out.
        let mut without = his;
        without.all.retain(|gesture| gesture.does != Deed::Page);
        let kept: Moves = serde_json::from_value(serde_json::json!(without)).unwrap();
        assert_eq!(of(&kept.with_swipes()), 3);
        // One that knows the open hand's gets those with two fingers.
        without.all.retain(|gesture| gesture.steps[0].hand != Sign::Two || gesture.does != Deed::Aside);
        without.two_swipe = false;
        assert_eq!((of(&without), of(&without.with_swipes())), (1, 3));
        // Chosen for a sign that was held still, it gets a way it goes with.
        for (deed, way) in [(Deed::Aside, Way::Left), (Deed::Page, Way::Up), (Deed::Click, Way::Still), (Deed::Pointer, Way::Free)] {
            let mut new = Gesture { steps: vec![Step::new(Sign::Fist, Way::Still)], does: Deed::Nothing };
            new.give(deed);
            assert_eq!(new.steps[0].way, way);
        }
    }

    #[test]
    fn closing_the_hand_pauses_once() {
        let pause = [Act::Does(Deed::PlayPause)];
        let mut player = held();
        assert_eq!(player.holds(900, Sign::Fist, 0., 0.), pause);
        player.holds(400, Sign::Palm, 0., 0.);
        assert_eq!(player.holds(300, Sign::Fist, 0., 0.), pause);
        // A single look that reads a fist is none.
        player.holds(400, Sign::Palm, 0., 0.);
        assert!(player.holds(66, Sign::Fist, 0., 0.).is_empty());
        // And one that reads the fist badly makes no second fist of it.
        assert_eq!(player.holds(300, Sign::Fist, 0., 0.), pause);
        for badly in [None, Some(Sign::ThumbUp)] {
            player.plays(66, |_| Some(seen(badly, 0., 0.)));
            assert!(player.holds(500, Sign::Fist, 0., 0.).is_empty(), "{badly:?}");
        }
        // One that is taken down closes on its way, and lies on the desk like that.
        player.holds(400, Sign::Palm, 0., 0.);
        player.goes(100, Sign::Palm, (0., 0.), (0., 25.));
        let mut acts = player.goes(300, Sign::Fist, (0., 25.), (0., 160.));
        acts.extend(player.holds(900, Sign::Fist, 0., 160.));
        assert!(acts.is_empty(), "{acts:?}");
        player.holds(400, Sign::Palm, 0., 160.);
        assert_eq!(player.holds(300, Sign::Fist, 0., 160.), pause);
        // A hand that relaxes from pointing closes too: that is no fist.
        player.holds(400, Sign::Palm, 0., 0.);
        player.holds(400, Sign::Point, 0., 0.);
        assert!(done(player.holds(500, Sign::Fist, 0., 0.)).is_empty());
    }

    #[test]
    fn three_fingers_turn_the_volume() {
        let mut player = held();
        player.holds(300, Sign::Three, 0., 0.);
        assert_eq!(player.control.does(), Some(&Deed::Volume));
        let by = |acts: Vec<Act>| acts.iter().map(|act| if let Act::Volume(by) = act { *by } else { panic!("{act:?}") }).sum::<i32>();
        let three = |y: f32| Some(seen(Some(Sign::Three), 0., y));
        assert!((28..=30).contains(&by(player.plays(600, |t| three(-100. * t)))), "a hand higher");
        assert!((-60..=-56).contains(&by(player.plays(900, |t| three(-100. + 200. * t)))), "two hands lower");
        // Down to the desk with the fingers still up: that way is no volume.
        let down = by(player.plays(330, |t| three(100. + 350. * t * t)));
        assert!((-6..=0).contains(&down), "{down}");
        player.plays(600, |_| three(100.));
        assert_eq!(by(player.plays(400, |_| three(100.))), 0);
        // One look that reads it badly lets nothing go. The open hand does.
        player.plays(100, |_| Some(seen(None, 0., 100.)));
        player.plays(100, |_| Some(seen(Some(Sign::Two), 0., 100.)));
        assert_eq!(player.control.does(), Some(&Deed::Volume));
        assert!(player.holds(300, Sign::Palm, 0., 100.).is_empty());
        assert_eq!(player.control.does(), None);
    }

    #[test]
    fn the_first_finger_moves_the_pointer_and_a_pinch_clicks_where_it_stands() {
        let mut player = held();
        player.holds(300, Sign::Point, 0., 0.);
        assert_eq!(player.control.does(), Some(&Deed::Pointer));
        // Still, but for the camera's noise: the pointer stands.
        let shaking = player.plays(1000, |t| Some(seen(Some(Sign::Point), (t * 90.).sin() * 0.4, (t * 70.).cos() * 0.4)));
        assert!(way(&shaking).length() < 6., "{:?}", way(&shaking));
        // Three hands to the right in a third of a second go across the screen, slowly a hand is
        // a few hundred points: fine enough to aim.
        let quick = way(&player.goes(330, Sign::Point, (0., 0.), (300., 0.)));
        assert!(quick.x > 1500. && quick.y.abs() < 30., "{quick:?}");
        player.holds(500, Sign::Point, 300., 0.);
        let slow = way(&player.goes(2000, Sign::Point, (300., 0.), (400., 0.)));
        assert!((250. ..700.).contains(&slow.x), "{slow:?}");
        // The pinch: a click, and the shake of it moves nothing. Neither does the finger that
        // goes up again.
        player.holds(500, Sign::Point, 400., 0.);
        let pinch = |player: &mut Player, sign: Sign, ms: u64| {
            let mut acts = player.plays(ms, |t| Some(seen(Some(sign), 400. + 8. * t, 9. * t)));
            acts.extend(player.holds(200, Sign::Point, 400., 0.));
            acts
        };
        let click = pinch(&mut player, Sign::Pinch, 200);
        assert_eq!(done(click.clone()), [Act::Does(Deed::Click)]);
        assert!(way(&click).length() < 25., "{:?}", way(&click));
        // The second one within the time of a desktop is a second click, a slower one brings both.
        player.holds(1000, Sign::Point, 400., 0.);
        let twice = [pinch(&mut player, Sign::Pinch, 100), pinch(&mut player, Sign::Pinch, 100)].concat();
        assert_eq!(done(twice), [Act::Does(Deed::Click), Act::Does(Deed::Click)]);
        player.holds(1000, Sign::Point, 400., 0.);
        let slowly = [pinch(&mut player, Sign::Pinch, 200), pinch(&mut player, Sign::Pinch, 400)].concat();
        assert_eq!(done(slowly), [Act::Does(Deed::Click), Act::Does(Deed::DoubleClick)]);
        // The middle finger is the right button.
        player.holds(1000, Sign::Point, 400., 0.);
        assert_eq!(done(pinch(&mut player, Sign::PinchMiddle, 200)), [Act::Does(Deed::RightClick)]);
        assert_eq!(player.control.does(), Some(&Deed::Pointer));
        // A hand with two fingers out that is lowered passes a pinch on its way. One that closes
        // them there clicks as well.
        for (ms, clicks) in [(66, 0), (300, 1)] {
            player.holds(600, Sign::Two, 400., 0.);
            let mut acts = player.plays(ms, |_| Some(seen(Some(Sign::Pinch), 400., 0.)));
            acts.extend(player.plays(400, |_| Some(seen(None, 400., 0.))));
            assert_eq!(done(acts).iter().filter(|act| **act == Act::Does(Deed::Click)).count(), clicks, "{ms} ms");
        }
        // A thumb that lies near the finger looks a little like a pinch and clicks nothing, until
        // they come together.
        let doubtful: Says = std::array::from_fn(|i| Sign::Pinch.certain()[i] * 0.6 + Sign::Point.certain()[i] * 0.3);
        for (gap, clicks) in [(0.5, 0), (0.2, 1)] {
            player.plays(1000, |_| Some(Seen { gap: 0.7, ..seen(Some(Sign::Point), 400., 0.) }));
            let mut acts = player.plays(300, |_| Some(Seen { says: doubtful, closed: [doubtful[Sign::Pinch as usize], 0.], gap, ..seen(None, 400., 0.) }));
            acts.extend(player.holds(400, Sign::Point, 400., 0.));
            assert_eq!(done(acts).iter().filter(|act| **act == Act::Does(Deed::Click)).count(), clicks, "a gap of {gap}");
        }
    }

    /// A hand that points at a place of the desktop, once he knows where Sir's screens are. (Its
    /// line is a thousandth of it here.)
    fn points_at(sign: Sign, to: Vec2, closing: bool) -> Option<Seen> {
        Some(Seen { closing, aim: Some(Points { line: to / 1000., to, ahead: Vec2::ZERO, hand: 800., known: true }), ..seen(Some(sign), to.x / 8., to.y / 8.) })
    }

    /// However far a hand's way goes on the desktop, one that is held up trembles the pointer by
    /// next to nothing, a quick way ends where it points, and a slow one goes no farther than it.
    #[test]
    fn the_pointer_is_as_calm_and_as_quick_for_a_hand_right_before_the_camera() {
        for hand in [250., 330., 800., 2000.] {
            let at = |sign: Sign, to: Vec2| Some(Seen { aim: Some(Points { line: to / 1000., to, ahead: Vec2::ZERO, hand, known: true }), ..seen(Some(sign), to.x / hand * 100., to.y / hand * 100.) });
            let mut player = held();
            let (first, there) = (vec2(400., 300.), vec2(400. + hand * 1.5, 300. + hand * 0.5));
            player.plays(500, |_| at(Sign::Point, first));
            // (It trembles by a hundredth of its length, as hands on film do.)
            let shakes = |to: Vec2, t: f32| to + vec2((t * 190.).sin(), (t * 170.).cos()) * hand * 0.01;
            let rests = places(&player.plays(1000, |t| at(Sign::Point, shakes(first, t))));
            let most = rests.windows(2).map(|two| (two[1] - two[0]).length()).fold(0., f32::max);
            assert!(most < 2., "{most} points in a look, {hand} a hand");
            player.plays(400, |t| at(Sign::Point, first + (there - first) * t));
            let ended = places(&player.plays(330, |_| at(Sign::Point, there)));
            let ended = *ended.last().unwrap();
            assert!((ended - there).length() < hand * 0.08, "{ended:?} for {there:?}, {hand} a hand");
            player.plays(600, |_| at(Sign::Point, there));
            let slow = places(&player.plays(2000, |t| at(Sign::Point, there + vec2(hand * 0.25 * t, 0.))));
            let by = slow.last().unwrap().x - slow[0].x;
            assert!((hand.min(300.) * 0.15..hand.min(330.) * 0.26).contains(&by), "{by} points, {hand} a hand");
        }
    }

    fn places(acts: &[Act]) -> Vec<Vec2> {
        acts.iter().filter_map(|act| if let Act::Point(to) = act { Some(*to) } else { None }).collect()
    }

    #[test]
    fn he_puts_the_pointer_where_the_finger_points() {
        let (first, there) = (vec2(400., 300.), vec2(2000., 1100.));
        let mut player = held();
        // The first time it is simply there, and stands while the finger only trembles.
        let begins = places(&player.plays(300, |t| points_at(Sign::Point, first + vec2((t * 90.).sin(), (t * 70.).cos()) * 3., false)));
        assert!(!begins.is_empty() && begins.iter().all(|at| (*at - first).length() < 12.), "{begins:?}");
        // A quick way ends where he points, within a third of a second.
        let quick = [player.plays(330, |t| points_at(Sign::Point, first + (there - first) * t, false)), player.plays(330, |_| points_at(Sign::Point, there, false))].concat();
        let ended = *places(&quick).last().unwrap();
        assert!((ended - there).length() < 60., "{ended:?}");
        let ended = places(&player.plays(700, |_| points_at(Sign::Point, there, false))).last().map_or(ended, |at| *at);
        // A slow one goes on from there, and finer than the finger.
        let slow = places(&player.plays(2000, |t| points_at(Sign::Point, there + vec2(200. * t, 0.), false)));
        let by = *slow.last().unwrap() - ended;
        assert!((50. ..140.).contains(&by.x) && by.y.abs() < 40., "{by:?}");
        // While the finger closes to the pinch it stands, and the click tells him which line
        // the place he chose lies on.
        let chosen = there + vec2(200., 0.);
        let shaken = |t: f32| chosen + vec2(60. * t, 60. * t);
        assert_eq!(player.plays(100, |t| points_at(Sign::Point, shaken(t), true)), []);
        let click = [player.plays(200, |_| points_at(Sign::Pinch, shaken(1.), true)), player.plays(200, |_| points_at(Sign::Point, chosen, false))].concat();
        let [Act::Learn { line, at }, Act::Does(Deed::Click)] = click[..] else { panic!("{click:?}") };
        assert!((line * 1000. - there).length() < 60. && (at - *slow.last().unwrap()).length() < 1., "{line:?} {at:?}");
        // A second click there teaches him nothing new.
        let again = [player.plays(600, |_| points_at(Sign::Point, chosen, false)), player.plays(200, |_| points_at(Sign::Pinch, chosen, true)), player.plays(200, |_| points_at(Sign::Point, chosen, false))].concat();
        assert_eq!(again.into_iter().filter(|act| !matches!(act, Act::Point(_))).collect::<Vec<_>>(), [Act::Does(Deed::Click)]);
    }

    /// What he foresees takes the pointer on ahead, and once the finger stands it is where it
    /// would be without.
    #[test]
    fn what_he_foresees_leaves_nothing_behind() {
        for known in [true, false] {
            let ends = [false, true].map(|foresees| {
                let (mut aimed, mut at, mut most) = (Aimed::default(), Vec2::ZERO, 0f32);
                // (To and fro, each time at another speed, and a rest.)
                for look in 0..200u64 {
                    let place = |look: f32| vec2(900. + 500. * (look / 9. + look * look / 3000.).sin() * (1. - look / 150.).max(0.), 600.);
                    let (to, then) = (place(look as f32), place(look as f32 + 2.7));
                    let ahead = if foresees { then - to } else { Vec2::ZERO };
                    match aimed.step(1000 + 33 * look, Points { line: Vec2::ZERO, to, ahead, hand: 700., known }, false, &[]) {
                        Some(Act::Point(to)) => at = to,
                        Some(Act::Move(by)) => at += by,
                        _ => {}
                    }
                    most = most.max(aimed.ahead.length());
                }
                assert!((most > 60.) == foresees, "{most}");
                at
            });
            assert!((ends[0] - ends[1]).length() < 0.5, "{ends:?}");
        }
    }

    /// A button of that size there.
    fn button(x: f32, y: f32, width: f32, height: f32) -> Target {
        Target { rect: Rect::from_center_size(vec2(x, y).to_pos2(), vec2(width, height)), reach: 60., sure: true }
    }

    /// Beside a button a pointer that slows down goes there by itself, stays on it while the
    /// finger trembles or drifts, and leaves it with a finger that goes on. Away from there it is
    /// not drawn back, and in a quick hand's way lies no button.
    #[test]
    fn a_button_draws_the_pointer() {
        let near = [button(1000., 500., 30., 24.), button(1000., 700., 200., 30.)];
        let inside = |n: usize, at: Vec2| near[n].rect.contains(at.to_pos2());
        let mut aimed = Aimed::default();
        let mut now = 1000;
        let mut goes = |aimed: &mut Aimed, to: Vec2| {
            now += 33;
            aimed.step(now, Points { line: Vec2::ZERO, to, ahead: Vec2::ZERO, hand: 750., known: true }, false, &near);
            aimed.stands().unwrap()
        };
        // (It comes to rest 25 points beside it.)
        let there = vec2(1040., 510.);
        let ends = (0..30).map(|n| goes(&mut aimed, there - vec2(600., 0.) * (1. - n as f32 / 12.).max(0.).powi(2))).collect::<Vec<_>>();
        assert!(ends.iter().skip(20).all(|at| inside(0, *at)), "{ends:?}");
        // It trembles, and drifts a little.
        for n in 0..60 {
            let at = goes(&mut aimed, there + vec2((n as f32 * 1.7).sin(), (n as f32 * 2.3).cos()) * 6. + vec2(0., n as f32 * 0.4));
            assert!(inside(0, at), "{n}: {at:?}");
        }
        // It goes on, slowly: off it, and not back again though it stands beside it.
        let on = there + vec2(120., 24.);
        let mut last = Vec2::ZERO;
        for n in 0..60 {
            last = goes(&mut aimed, there + vec2(120., 24.) * (n as f32 / 30.).min(1.));
        }
        assert!(!inside(0, last) && last.x > 1020., "{last:?}");
        // It creeps on, with a rest after every small step: off it as well.
        let mut creeps = Aimed::default();
        (0..30).for_each(|_| last = goes(&mut creeps, there - vec2(20., 0.)));
        assert!(inside(0, last), "{last:?}");
        (0..90).for_each(|n| last = goes(&mut creeps, there + vec2((n / 3) as f32 * 5. - 20., 0.)));
        assert!(!inside(0, last) && last.x > 1020., "{last:?}");
        // A quick way over both of them bends to neither.
        let from = goes(&mut aimed, on);
        let way = (0..12).map(|n| goes(&mut aimed, vec2(1000. + 14. * (n as f32 - 6.), 300. + 60. * n as f32))).collect::<Vec<_>>();
        assert!(way.windows(2).skip(3).all(|two| two[1].y - two[0].y > 30.), "{from:?} {way:?}");
        assert_eq!(aimed.drew, ["drawn to a button", "drawn for nothing"]);
    }

    /// A click a little beside a button is a click on it. Where there is none it stays where it
    /// is, and so it does where something he does not know may stand.
    #[test]
    fn a_click_beside_a_button_is_meant_for_it() {
        for (off, sure, meets) in [(30., true, true), (-30., true, true), (90., true, false), (30., false, false)] {
            let there = vec2(800. + 15. + off, 400.);
            let mut player = held();
            player.plays(400, |_| points_at(Sign::Point, there, false));
            player.control.near = vec![Target { sure, ..button(800., 400., 30., 24.) }];
            // (The finger bends at once, before the pointer was drawn anywhere.)
            let acts = player.plays(170, |_| Some(Seen { closed: [0.95, 0.], ..points_at(Sign::Pinch, there, true).unwrap() }));
            let acts = [acts, player.plays(400, |_| points_at(Sign::Point, there, false))].concat();
            let clicks = acts.iter().position(|act| *act == Act::Does(Deed::Click)).unwrap_or_else(|| panic!("{off}: {acts:?}"));
            let last = places(&acts[..clicks]).last().map_or(there, |at| *at);
            assert_eq!(player.control.near[0].rect.contains(last.to_pos2()), meets, "{off}: {last:?}");
        }
    }

    /// One who points as people do: a quick way that ends somewhat beside it, a look, a finer way
    /// from there, until he sees the pointer on it, and a pinch. How long that takes him
    /// (milliseconds), and on how many looks.
    fn reaches(near: &[Target], to: Rect, from: Vec2, dice: &mut dyn FnMut() -> f32) -> (u64, usize) {
        let mut aimed = Aimed::default();
        // (He does not point quite where the pointer is.)
        let off = vec2(dice(), dice()) * 60.;
        let (mut finger, mut now, mut looks) = (from, 0u64, 0);
        let mut past: Vec<(u64, Vec2)> = Vec::new();
        let mut look = |now: u64, finger: Vec2, dice: &mut dyn FnMut() -> f32| {
            let shakes = vec2(dice(), dice()) * 3.;
            aimed.step(5000 + now, Points { line: Vec2::ZERO, to: finger + off + shakes, ahead: Vec2::ZERO, hand: 750., known: true }, false, near);
            past.push((now, aimed.stands().unwrap()));
            // (What he sees is the place it had a fifth of a second ago.)
            past.iter().rev().find(|(at, _)| at + 200 <= now).unwrap_or(&past[0]).1
        };
        let mut sees = look(0, finger, dice);
        while looks < 12 {
            let error = to.center().to_vec2() - sees;
            // (A slow pointer goes less far than the finger. He knows about how much.)
            let by = error / eframe::egui::remap_clamp(error.length(), 60.0..=250., 0.45..=1.) * (1. + 0.12 * dice()) + vec2(dice(), dice()) * (4. + error.length() * 0.04);
            let long = (200. + 100. * (1. + by.length() / 100.).log2()) as u64;
            let began = now;
            while now < began + long {
                now += 33;
                let t = ((now - began) as f32 / long as f32).min(1.);
                sees = look(now, finger + by * t * t * t * (10. - 15. * t + 6. * t * t), dice);
            }
            finger += by;
            looks += 1;
            // He sees where it came to stand.
            let stood = now;
            while now < stood + 330 {
                now += 33;
                sees = look(now, finger, dice);
            }
            if to.contains(sees.to_pos2()) {
                break;
            }
        }
        (now, looks)
    }

    /// Whoever clicks a button gets there sooner when it draws the pointer, also with others all
    /// round it.
    #[test]
    fn buttons_are_reached_sooner() {
        let mut state = 7u32;
        let mut dice = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as f32 / (1 << 23) as f32 - 1.
        };
        for (size, apart) in [(vec2(24., 24.), 0.), (vec2(100., 26.), 0.), (vec2(24., 24.), 40.), (vec2(100., 26.), 34.), (vec2(140., 30.), 110.)] {
            let mut took = [Vec::new(), Vec::new()];
            for _ in 0..300 {
                let from = vec2(1200., 700.) + vec2(dice(), dice()) * vec2(1000., 600.);
                let to = vec2(1200., 700.) + vec2(dice(), dice()) * 200.;
                let rows = if apart > 0. { -2..=2 } else { 0..=0 };
                let near = rows.map(|n| button(to.x, to.y + n as f32 * apart, size.x, size.y)).collect::<Vec<_>>();
                let of = near[near.len() / 2].rect;
                for (took, near) in took.iter_mut().zip([&[][..], &near[..]]) {
                    took.push(reaches(near, of, from, &mut dice));
                }
            }
            let of = |took: &mut Vec<(u64, usize)>| {
                took.sort();
                (took[took.len() / 2].0, took[took.len() * 9 / 10].0, took.iter().map(|(_, looks)| looks).sum::<usize>() as f32 / took.len() as f32)
            };
            let [without, with] = &mut took;
            let (without, with) = (of(without), of(with));
            println!("{size:?} every {apart}: {without:?} -> {with:?}");
            assert!(with.0 < without.0 && with.1 <= without.1, "{size:?}: {without:?} {with:?}");
        }
        // Something he does not know, right beside a button that he does.
        for (size, beside) in [(vec2(24., 24.), vec2(40., 0.)), (vec2(24., 24.), vec2(0., 30.)), (vec2(60., 26.), vec2(-55., 20.)), (vec2(24., 24.), vec2(70., 0.))] {
            let mut took = [Vec::new(), Vec::new()];
            for _ in 0..300 {
                let from = vec2(1200., 700.) + vec2(dice(), dice()) * vec2(1000., 600.);
                let to = vec2(1200., 700.) + vec2(dice(), dice()) * 200.;
                let near = [button(to.x + beside.x, to.y + beside.y, 20., 20.)];
                for (took, near) in took.iter_mut().zip([&[][..], &near[..]]) {
                    took.push(reaches(near, Rect::from_center_size(to.to_pos2(), size), from, &mut dice));
                }
            }
            let of = |took: &mut Vec<(u64, usize)>| {
                took.sort();
                (took[took.len() / 2].0, took[took.len() * 9 / 10].0, took.iter().map(|(_, looks)| looks).sum::<usize>() as f32 / took.len() as f32)
            };
            let [without, with] = &mut took;
            let (without, with) = (of(without), of(with));
            println!("{size:?} beside {beside:?}: {without:?} -> {with:?}");
        }
    }

    #[test]
    fn a_pinch_takes_the_window_he_points_at() {
        let there = vec2(2000., 1100.);
        let mut player = held();
        let carry = player.plays(600, |t| points_at(Sign::Pinch, there + vec2(900. * t, 0.), true));
        let [Act::Point(first), Act::Take { carry: true, pointed: true }, ..] = carry[..] else { panic!("{carry:?}") };
        assert!((first - there).x < 500., "{first:?}");
        // And it goes where he points.
        let last = *places(&player.plays(400, |_| points_at(Sign::Pinch, there + vec2(900., 0.), true))).last().unwrap();
        assert!((last - there - vec2(900., 0.)).length() < 90., "{last:?}");
    }

    #[test]
    fn a_pinch_that_moves_carries_the_window_and_the_middle_finger_drags() {
        for (sign, first, last) in [(Sign::Pinch, Act::Take { carry: true, pointed: true }, Act::Drop), (Sign::PinchMiddle, Act::Press(true), Act::Press(false))] {
            let mut player = held();
            player.holds(300, Sign::Point, 0., 0.);
            player.goes(300, Sign::Point, (0., 0.), (50., 0.));
            player.holds(300, Sign::Point, 50., 0.);
            let carry = player.goes(1000, sign, (50., 0.), (250., 0.));
            assert!(way(&carry).x > 400., "{:?}", way(&carry));
            assert_eq!(done(carry), [first.clone()]);
            // One look that sees the fingers apart drops nothing.
            player.plays(33, |_| Some(seen(None, 250., 0.)));
            assert!(done(player.holds(300, sign, 250., 0.)).is_empty());
            // It ends as the fingers open, and is no click then. The finger goes on pointing.
            assert_eq!(done(player.holds(200, Sign::Point, 250., 0.)), [last.clone()]);
            assert_eq!(player.control.does(), Some(&Deed::Pointer));
            // Whatever ends it, the button comes up.
            player.goes(1000, sign, (250., 0.), (450., 0.));
            assert_eq!(player.plays(2600, |_| None), [last, Act::Hold(false)]);
        }
        // From the open hand it is the window in use.
        let mut player = held();
        assert_eq!(done(player.goes(500, Sign::Pinch, (0., 0.), (150., 0.))), [Act::Take { carry: true, pointed: false }]);
    }

    /// (Turned away from the camera, or before his face: he does not raise his palm again for that.)
    #[test]
    fn a_hand_out_of_sight_for_two_seconds_steers_on() {
        let mut player = held();
        player.goes(500, Sign::Point, (0., 0.), (100., 0.));
        assert!(player.plays(2000, |_| None).is_empty());
        assert!(way(&player.goes(500, Sign::Point, (100., 0.), (300., 0.))).x > 100.);
        assert_eq!(player.plays(2600, |_| None), [Act::Hold(false)]);
    }

    #[test]
    fn two_fingers_up_scroll_the_faster_the_farther() {
        let mut player = held();
        player.holds(300, Sign::Two, 0., 0.);
        assert_eq!(player.control.does(), Some(&Deed::Scroll));
        let notches = |acts: Vec<Act>| acts.iter().map(|act| if let Act::Scroll(by) = act { *by } else { panic!("{act:?}") }).sum::<f32>();
        let mut scrolls = |from: f32, to: f32| {
            player.goes(330, Sign::Two, (0., from), (0., to));
            notches(player.holds(1000, Sign::Two, 0., to))
        };
        assert_eq!(scrolls(0., 15.), 0.);
        let (near, far) = (scrolls(15., 60.), scrolls(60., 160.));
        assert!((3. ..7.).contains(&near) && far > near * 3., "{near} {far}");
        assert!(scrolls(160., -60.) < -3.);
        // Down in a flash he waits a moment, in case the hand drops to the desk. Then he scrolls.
        scrolls(-60., 0.);
        let (at_once, then) = (notches(player.holds(400, Sign::Two, 0., 60.)), notches(player.holds(1000, Sign::Two, 0., 60.)));
        assert!(at_once < 1. && (3. ..7.).contains(&then), "{at_once} {then}");
        // The first finger alone leads back to the pointer, the open hand to the start.
        player.holds(300, Sign::Point, 0., 0.);
        assert_eq!(player.control.does(), Some(&Deed::Pointer));
        player.holds(300, Sign::Palm, 0., 0.);
        assert_eq!(player.control.does(), None);
        // A thumb that stands off scrolls all the same, where nothing else is done with it.
        let mut moves = Moves::default();
        moves.all.retain(|gesture| gesture.steps[0].hand != Sign::Grip);
        let mut player = Player::new(moves);
        player.holds(700, Sign::Palm, 0., 0.);
        player.holds(300, Sign::Grip, 0., 0.);
        assert_eq!(player.control.does(), Some(&Deed::Scroll));
    }

    #[test]
    fn fingers_or_hands_that_go_apart_make_the_window_larger() {
        let last = |acts: &[Act]| acts.iter().rev().find_map(|act| if let Act::Size(size) = act { Some(*size) } else { None });
        // The thumb and the first finger, with the second one up.
        let grip = |gap: f32| Some(Seen { gap, ..seen(Some(if gap < 0.3 { Sign::Pinch } else { Sign::Grip }), 0., 0.) });
        let mut player = held();
        // A hand that only stands there points with the thumb out, and takes nothing.
        assert_eq!(done([player.plays(800, |_| grip(0.4)), player.plays(1000, |t| grip(0.4 + 0.03 * (t * 50.).sin()))].concat()), []);
        assert_eq!(player.control.does(), Some(&Deed::Pointer));
        let acts = done(player.plays(600, |t| grip(0.4 + 0.8 * t)));
        assert_eq!(acts[0], Act::Take { carry: false, pointed: false });
        let larger = last(&acts).unwrap();
        player.plays(300, |_| grip(1.2));
        assert!((1.8..2.6).contains(&larger), "{larger}");
        // Together they make it smaller, even where they touch.
        let smaller = last(&player.plays(900, |t| grip(1.2 - 1.1 * t))).unwrap();
        assert!((0.6..0.9).contains(&smaller), "{smaller}");
        // The hand opens to let go: the fingers spread for it, and that is no part of it.
        player.plays(400, |_| grip(0.4));
        let ends = player.plays(300, |t| Some(Seen { gap: 0.4 + t, ..seen(Some(Sign::Palm), 0., 0.) }));
        assert!((0.95..1.05).contains(&last(&ends).unwrap_or(1.)), "{ends:?}");
        assert_eq!(ends.last(), Some(&Act::Drop));
        // Where the hand pointed before is no matter.
        let mut player = held();
        player.plays(600, |t| Some(Seen { gap: 0.8, ..seen(Some(Sign::Grip), 300. * t, 0.) }));
        let mut there = |ms: u64, from: f32, to: f32| player.plays(ms, |t| Some(Seen { gap: from + (to - from) * t, ..seen(Some(Sign::Grip), 300., 0.) }));
        assert_eq!(done(there(900, 0.8, 0.8)), []);
        let acts = done([there(700, 0.8, 0.35), there(500, 0.35, 0.35)].concat());
        assert!(matches!(acts[..], [Act::Take { carry: false, .. }, Act::Size(_), ..]) && !acts.contains(&Act::Drop) && last(&acts).unwrap() < 0.75, "{acts:?}");
        // Fingers that close and open at once click, with the thumb out as well.
        let mut player = held();
        player.plays(1500, |_| Some(Seen { gap: 0.6, ..seen(Some(Sign::Grip), 0., 0.) }));
        player.holds(200, Sign::Pinch, 0., 0.);
        assert_eq!(done(player.plays(1500, |_| Some(Seen { gap: 0.6, ..seen(Some(Sign::Grip), 0., 0.) }))), [Act::Does(Deed::Click)]);
        // Both hands, each with a pinch.
        let mut player = held();
        let both = |player: &mut Player, ms: u64, from: f32, to: f32| {
            let mut acts = Vec::new();
            for step in 1..=ms / 33 {
                let half = (from + (to - from) * (step * 33) as f32 / ms as f32) * 50.;
                player.other = Some(seen(Some(Sign::Pinch), -half, 0.));
                acts.extend(player.plays(33, |_| Some(seen(Some(Sign::Pinch), half, 0.))));
            }
            acts
        };
        assert_eq!(both(&mut player, 200, 3., 3.), [Act::Take { carry: false, pointed: false }]);
        let larger = last(&both(&mut player, 600, 3., 7.)).unwrap();
        assert!((1.6..2.1).contains(&larger), "{larger}");
        let smaller = last(&[both(&mut player, 600, 7., 1.), both(&mut player, 300, 1., 1.)].concat()).unwrap();
        assert!((0.4..0.65).contains(&smaller), "{smaller}");
        // One of them opens: it stays as it is, and the other hand does not carry it away.
        player.other = Some(seen(Some(Sign::Palm), -50., 0.));
        let ends = done(player.goes(600, Sign::Pinch, (50., 0.), (250., 0.)));
        assert!(ends.last() == Some(&Act::Drop) && !ends.iter().any(|act| matches!(act, Act::Take { .. })), "{ends:?}");
        assert!((last(&ends).unwrap_or(smaller) - smaller).abs() < 0.03, "{smaller} {ends:?}");
        // Seen from the side a closed hand is a fist: it still holds.
        let mut player = held();
        assert_eq!(both(&mut player, 200, 3., 3.), [Act::Take { carry: false, pointed: false }]);
        player.other = Some(seen(Some(Sign::Fist), -150., 0.));
        assert_eq!(player.holds(400, Sign::Pinch, 150., 0.), []);
        // Hands that open and close again go on with the same window, though the pointer stands
        // elsewhere by now.
        player.other = Some(seen(Some(Sign::Point), -150., 0.));
        assert_eq!(done(player.holds(400, Sign::Point, 150., 0.)), [Act::Drop]);
        assert_eq!(done(both(&mut player, 200, 3., 3.)), [Act::Take { carry: false, pointed: false }]);
        // A hand that rests in view with its fingers closed is no part of anything.
        let mut player = held();
        player.other = Some(seen(Some(Sign::Pinch), -300., 100.));
        player.holds(2500, Sign::Palm, 0., 0.);
        assert_eq!(done(player.goes(600, Sign::Pinch, (0., 0.), (200., 0.))), [Act::Take { carry: true, pointed: false }]);
        // Nor is a fist beside a window he carries.
        player.other = Some(seen(Some(Sign::Fist), -300., 100.));
        assert_eq!(done(player.goes(900, Sign::Pinch, (200., 0.), (400., 0.))), []);
    }

    /// A quick pull with both hands is a blur, and the window stays in them. It goes as soon as
    /// one of them is open, however quick that is. And one that rests in view with its fingers
    /// near each other joins nothing.
    #[test]
    fn both_hands_hold_on_through_a_quick_pull() {
        let pull = |player: &mut Player, ms: u64, from: f32, to: f32, look: fn(f32) -> Seen| {
            let mut acts = Vec::new();
            for step in 1..=ms / 33 {
                let half = (from + (to - from) * (step * 33) as f32 / ms as f32) * 50.;
                player.other = Some(look(-half));
                acts.extend(player.plays(33, |_| Some(look(half))));
            }
            acts
        };
        let last = |acts: &[Act]| acts.iter().rev().find_map(|act| if let Act::Size(size) = act { Some(*size) } else { None });
        let closed = |x: f32| seen(Some(Sign::Ok), x, 0.);
        let blur = |x: f32| Seen { says: Sign::Two.certain().map(|says| says * 0.4), gap: 0.5, ..seen(None, x, 0.) };
        let open = |x: f32| Seen { gap: 0.7, ..seen(Some(Sign::Palm), x, 0.) };
        let mut player = held();
        assert_eq!(pull(&mut player, 300, 3., 3., closed), [Act::Take { carry: false, pointed: false }]);
        for _ in 0..3 {
            let acts = [pull(&mut player, 330, 3., 8., blur), pull(&mut player, 200, 8., 8., closed)].concat();
            assert!(!acts.contains(&Act::Drop) && last(&acts).unwrap() > 1.6, "{acts:?}");
            let acts = [pull(&mut player, 330, 8., 3., blur), pull(&mut player, 200, 3., 3., closed)].concat();
            assert!(!acts.contains(&Act::Drop) && (0.9..1.1).contains(&last(&acts).unwrap()), "{acts:?}");
        }
        let acts = pull(&mut player, 330, 3., 7., open);
        assert!(acts.last() == Some(&Act::Drop) && (0.9..1.1).contains(&last(&acts).unwrap()), "{acts:?}");
        // One quick pull, and they open at once: it stays as large as it was pulled.
        let mut player = held();
        pull(&mut player, 100, 3., 3., closed);
        let acts = [pull(&mut player, 330, 3., 8., blur), pull(&mut player, 66, 8., 8., closed), pull(&mut player, 330, 8., 8., open)].concat();
        assert!(acts.last() == Some(&Act::Drop) && last(&acts).unwrap() > 1.6, "{acts:?}");
        // A blur without an end is no hand that holds.
        let mut player = held();
        pull(&mut player, 300, 3., 3., closed);
        assert_eq!(pull(&mut player, 1200, 3., 12., blur).last(), Some(&Act::Drop));
        // His other hand lies there, half closed, while the first one carries a window.
        let mut player = held();
        player.other = Some(Seen { gap: 0.32, ..seen(None, -400., 200.) });
        player.goes(300, Sign::Point, (-60., 0.), (0., 0.));
        assert_eq!(done(player.goes(600, Sign::Pinch, (0., 0.), (200., 0.))), [Act::Take { carry: true, pointed: true }]);
        player.other = Some(Seen { gap: 0.27, ..seen(Some(Sign::Pinch), -400., 200.) });
        assert_eq!(done(player.goes(600, Sign::Pinch, (200., 0.), (400., 0.))), []);
    }

    /// Thumb and finger held together for a moment, and then opened: they take the window, and it
    /// grows from the size it has.
    #[test]
    fn fingers_that_were_held_closed_size_the_window_as_they_open() {
        let sizes = |acts: &[Act]| acts.iter().filter_map(|act| if let Act::Size(size) = act { Some(*size) } else { None }).collect::<Vec<_>>();
        let opens = |to: f32| move |t: f32| {
            let gap = 0.1 + (to - 0.1) * t;
            Some(Seen { gap, ..seen(Some(if gap < 0.3 { Sign::Pinch } else { Sign::Grip }), 0., 0.) })
        };
        let mut player = held();
        player.holds(400, Sign::Point, 0., 0.);
        assert_eq!(done(player.holds(900, Sign::Pinch, 0., 0.)), []);
        let acts = done(player.plays(500, opens(0.9)));
        assert!(matches!(acts[..], [Act::Take { carry: false, .. }, ..]) && !acts.iter().any(|act| matches!(act, Act::Does(_) | Act::Drop)), "{acts:?}");
        // It grows from where it is, and leaps nowhere.
        let grew = sizes(&acts);
        assert!(grew[0] < 1.25 && grew.windows(2).all(|two| two[1] >= two[0] - 0.01 && two[1] < two[0] * 1.35) && *grew.last().unwrap() > 1.5, "{grew:?}");
        // They close, and stay closed: he let go of it, and as they open that is no click.
        assert_eq!(player.holds(1800, Sign::Pinch, 0., 0.).last(), Some(&Act::Drop));
        assert_eq!(done([player.plays(300, opens(0.9)), player.holds(600, Sign::Point, 0., 0.)].concat()), []);
        // Closed for longer still, they make it larger again as they open, though the looks tell
        // them hardly from a finger that points.
        let doubted = |sure: f32, gap: f32| {
            let mut says = Sign::Grip.certain().map(|grip| grip * sure);
            says[Sign::Point as usize] = 0.4;
            Some(Seen { gap, says, ..seen(Some(Sign::Grip), 0., 0.) })
        };
        player.holds(900, Sign::Pinch, 0., 0.);
        player.plays(500, opens(0.9));
        assert_eq!(player.holds(3500, Sign::Pinch, 0., 0.).last(), Some(&Act::Drop));
        let acts = done(player.plays(600, |t| doubted(0.5, 0.3 + 0.8 * t)));
        assert!(matches!(acts[..], [Act::Take { carry: false, .. }, ..]) && sizes(&acts).last().unwrap() > &1.3, "{acts:?}");
        // Fingers that spread slowly are believed as well. Those that keep their distance are not:
        // such a hand points, with the thumb out.
        let mut player = held();
        player.plays(800, |_| Some(Seen { gap: 0.35, ..seen(Some(Sign::Point), 0., 0.) }));
        assert_eq!(done(player.plays(1500, |_| doubted(0.6, 0.35))), []);
        let acts = done(player.plays(1500, |t| doubted(0.6, 0.35 + 0.9 * t)));
        assert!(matches!(acts[..], [Act::Take { carry: false, .. }, ..]) && sizes(&acts).last().unwrap() > &1.3, "{acts:?}");
        // Fingers that were closed for no longer than a click are a click, however they open.
        let mut player = held();
        player.holds(400, Sign::Point, 0., 0.);
        player.holds(200, Sign::Pinch, 0., 0.);
        assert_eq!(done(player.plays(500, opens(0.9))), [Act::Does(Deed::Click)]);
        // The middle finger's is the other button, however long it was held.
        let mut player = held();
        player.holds(400, Sign::Point, 0., 0.);
        player.holds(900, Sign::PinchMiddle, 0., 0.);
        assert_eq!(done(player.plays(500, |t| Some(Seen { gap: 1.2, second: 0.1 + t, ..seen(Some(Sign::Grip), 0., 0.) }))), [Act::Does(Deed::RightClick)]);
        // Held for long and gone on at once: the click is where the finger pointed.
        let mut player = held();
        player.holds(400, Sign::Point, 0., 0.);
        player.holds(800, Sign::Pinch, 0., 0.);
        let acts = [player.holds(100, Sign::Point, 0., 0.), player.goes(400, Sign::Point, (0., 0.), (200., 0.))].concat();
        let click = acts.iter().position(|act| *act == Act::Does(Deed::Click)).unwrap();
        assert!(way(&acts[..click]).length() < 20. && way(&acts[click..]).x > 200., "{acts:?}");
    }

    /// Two hands are in view and the other one goes on: its pointer, and what the first one holds.
    #[test]
    fn nothing_leaps_when_the_other_hand_goes_on() {
        let mut player = held();
        player.holds(400, Sign::Point, 0., 0.);
        player.control.changes_hands();
        assert_eq!(way(&player.holds(400, Sign::Point, 700., 300.)), Vec2::ZERO);
        // From there it goes on as always.
        assert!(way(&player.goes(300, Sign::Point, (700., 300.), (800., 300.))).x > 100.);
        // So it is where he knows the screens, and the other finger points somewhere else.
        let points = |x: f32| move |_: f32| Some(Seen { aim: Some(Points { line: Vec2::ZERO, to: vec2(x, 500.), ahead: Vec2::ZERO, hand: 700., known: true }), ..seen(Some(Sign::Point), x, 0.) });
        let mut player = held();
        assert_eq!(player.plays(400, points(400.)).last(), Some(&Act::Point(vec2(400., 500.))));
        player.control.changes_hands();
        assert_eq!(player.plays(400, points(1900.)), []);
    }

    #[test]
    fn two_clicks_at_two_places_are_no_double_click() {
        let click = |player: &mut Player, x: f32| [player.holds(400, Sign::Point, x, 0.), player.holds(200, Sign::Pinch, x, 0.), player.holds(100, Sign::Point, x, 0.)].concat();
        let mut player = held();
        assert_eq!(done([click(&mut player, 0.), click(&mut player, 0.)].concat()), [Act::Does(Deed::Click), Act::Does(Deed::DoubleClick)]);
        let mut player = held();
        assert_eq!(done([click(&mut player, 0.), player.goes(200, Sign::Point, (0., 0.), (200., 0.)), click(&mut player, 200.)].concat()), [Act::Does(Deed::Click), Act::Does(Deed::Click)]);
    }

    #[test]
    fn a_gesture_can_have_several_steps() {
        let locks = || held_with(vec![still(&[Sign::Two, Sign::Fist, Sign::Two], "lock the PC"), still(&[Sign::Fist, Sign::Three], "mute")]);
        let mut player = locks();
        assert!(done([player.holds(700, Sign::Two, 0., 0.), player.holds(300, Sign::Fist, 0., 0.)].concat()).is_empty());
        assert_eq!(player.control.step(), Some((2, 3)));
        assert_eq!(player.holds(700, Sign::Two, 0., 0.), [said("lock the PC")]);
        // The open hand between two signs does not count against it, a pause of three seconds does.
        let mut player = locks();
        player.holds(700, Sign::Two, 0., 0.);
        player.holds(300, Sign::Palm, 0., 0.);
        assert!(player.holds(300, Sign::Fist, 0., 0.).is_empty());
        player.holds(300, Sign::Palm, 0., 0.);
        assert_eq!(player.holds(700, Sign::Two, 0., 0.), [said("lock the PC")]);
        player.holds(700, Sign::Two, 0., 0.);
        player.holds(3000, Sign::Palm, 0., 0.);
        assert_eq!(player.control.step(), None);
        // The fist alone pauses: where a longer gesture begins with it, it waits for that one.
        let mut player = locks();
        assert!(player.holds(400, Sign::Fist, 0., 0.).is_empty());
        assert_eq!(player.holds(700, Sign::Fist, 0., 0.), [Act::Does(Deed::PlayPause)]);
        player.holds(400, Sign::Palm, 0., 0.);
        assert_eq!([player.holds(400, Sign::Fist, 0., 0.), player.holds(700, Sign::Three, 0., 0.)].concat(), [said("mute")]);
        // Something else instead: the fist was one, and that counts too.
        player.holds(400, Sign::Palm, 0., 0.);
        player.holds(400, Sign::Fist, 0., 0.);
        let acts = [player.holds(400, Sign::Palm, 0., 0.), player.goes(260, Sign::Palm, (0., 0.), (260., 0.))].concat();
        assert_eq!(acts, [Act::Does(Deed::PlayPause), Act::Aside(Way::Right)]);
        // The hand that takes hold may be the first step, and ways may follow each other.
        let back = Step::new(Sign::Palm, Way::Left);
        let mut player = held_with(vec![
            still(&[Sign::Palm, Sign::Rock], "party lights"),
            gesture(vec![Step::new(Sign::Palm, Way::Right), back], "go back"),
        ]);
        assert_eq!(player.holds(700, Sign::Rock, 0., 0.), [said("party lights")]);
        player.holds(400, Sign::Palm, 0., 0.);
        let there = player.goes(260, Sign::Palm, (0., 0.), (260., 0.));
        assert!(there.is_empty(), "{there:?}");
        assert_eq!(player.goes(260, Sign::Palm, (260., 0.), (0., 0.)), [said("go back")]);
        player.holds(1200, Sign::Palm, 0., 0.);
        assert_eq!([player.goes(260, Sign::Palm, (0., 0.), (260., 0.)), player.holds(900, Sign::Palm, 260., 0.)].concat(), [Act::Aside(Way::Right)]);
        // The PC can go along at the end of one: a fist, and then the finger is something else.
        let fine = Gesture { steps: vec![Step::new(Sign::Fist, Way::Still), Step::new(Sign::Point, Way::Free)], does: Deed::Volume };
        let mut player = held_with(vec![fine]);
        player.holds(300, Sign::Fist, 0., 0.);
        player.holds(5000, Sign::Point, 0., 0.);
        assert_eq!(player.control.does(), Some(&Deed::Volume));
        player.holds(300, Sign::Palm, 0., 0.);
        player.holds(3000, Sign::Point, 0., 0.);
        assert_eq!(player.control.does(), Some(&Deed::Pointer));
    }

    #[test]
    fn both_hands_can_say_one_thing() {
        let fists = Step { hand: Sign::Fist, other: Some(Sign::Fist), way: Way::Still };
        let raise = Step { hand: Sign::Palm, other: Some(Sign::Fist), way: Way::Up };
        let locks = || held_with(vec![gesture(vec![fists.clone()], "lock the PC"), gesture(vec![raise.clone()], "wake up")]);
        // One after the other, whichever is first.
        for first in [true, false] {
            let mut player = locks();
            player.other = Some(seen(Some(if first { Sign::Palm } else { Sign::Fist }), -300., 0.));
            assert!(player.holds(300, Sign::Palm, 0., 0.).is_empty());
            let mut acts = player.holds(if first { 300 } else { 1 }, Sign::Fist, 0., 0.);
            player.other = Some(seen(Some(Sign::Fist), -300., 0.));
            acts.extend(player.holds(1000, Sign::Fist, 0., 0.));
            assert_eq!(acts, [said("lock the PC")], "{first}");
        }
        // One hand alone pauses at once. With the other in view he waits a moment for it.
        let mut player = locks();
        assert_eq!(player.holds(200, Sign::Fist, 0., 0.), [Act::Does(Deed::PlayPause)]);
        let mut player = locks();
        player.other = Some(seen(Some(Sign::Palm), -300., 0.));
        player.holds(300, Sign::Palm, 0., 0.);
        assert!(player.holds(400, Sign::Fist, 0., 0.).is_empty());
        assert_eq!(player.holds(700, Sign::Fist, 0., 0.), [Act::Does(Deed::PlayPause)]);
        // The open hand goes up while the other one is closed.
        player.other = Some(seen(Some(Sign::Fist), -300., 0.));
        player.holds(400, Sign::Palm, 0., 0.);
        assert_eq!(player.goes(300, Sign::Palm, (0., 0.), (0., -260.)), [said("wake up")]);
    }

    /// Rough hands: the shape a third larger, slanted by ten degrees and drawn unevenly.
    fn roughly(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
        let turn = 10f32.to_radians();
        points.iter().enumerate().map(|(i, (x, y))| {
            let off = if i % 2 == 0 { 0.12 } else { -0.1 };
            (0.6 + 1.35 * (x * turn.cos() - y * turn.sin()) + off, -0.5 + 1.35 * (x * turn.sin() + y * turn.cos()) - off)
        }).collect()
    }

    fn ring(from: f32, by: f32) -> Vec<(f32, f32)> {
        (0..=12).map(|n| (from + by * n as f32 / 12.).to_radians().sin_cos()).map(|(sin, cos)| (cos * 1.2, sin * 1.2)).collect()
    }

    #[test]
    fn a_shape_drawn_in_the_air_is_one_and_no_other() {
        let shapes: Vec<(&str, Vec<(f32, f32)>)> = vec![
            ("ring", ring(-90., 360.)),
            ("ring back", ring(-90., -360.)),
            ("tick", vec![(0., 0.), (0.7, 0.8), (2., -1.4)]),
            ("roof", vec![(0., 0.), (1., -1.8), (2., 0.)]),
            ("zed", vec![(0., 0.), (1.8, 0.), (0., 1.8), (1.8, 1.8)]),
            ("ell", vec![(0., 0.), (0., 1.8), (1.4, 1.8)]),
            ("ess", vec![(0., 0.), (-1.4, 0.2), (-1.4, 0.9), (-0.1, 1.2), (-0.1, 1.9), (-1.6, 2.1)]),
        ];
        // Sir shows each once. Then he draws it again, larger, slanted and elsewhere.
        let taught: Vec<Gesture> = shapes.iter().map(|(name, points)| {
            let (mut lesson, mut now, end) = (Lesson::default(), 10_000, points[points.len() - 1]);
            let ways = [(points[0], points[0])].into_iter().chain(points.windows(2).map(|w| (w[0], w[1]))).chain([(end, end)]);
            for (from, to) in ways {
                for step in 1..=9 {
                    now += 33;
                    let t = step as f32 / 9.;
                    lesson.look(now, Some(seen(Some(Sign::Point), (from.0 + (to.0 - from.0) * t) * 100., (from.1 + (to.1 - from.1) * t) * 100.)), None);
                }
            }
            let steps = lesson.steps();
            assert!(matches!(&steps[..], [Step { hand: Sign::Point, other: None, way: Way::Drawn(shape) }] if shape.len() == SHAPE), "{name}: {steps:?}");
            gesture(steps, name)
        }).collect();
        for (name, points) in &shapes {
            for (points, how) in [(points.clone(), "as shown"), (roughly(points), "roughly")] {
                let mut player = held_with(taught.clone());
                player.holds(400, Sign::Point, points[0].0 * 100., points[0].1 * 100.);
                assert_eq!(done(player.draws(260, Sign::Point, &points)), [said(name)], "{name} {how}");
            }
        }
        // A ring is one wherever it begins.
        let mut player = held_with(taught.clone());
        let ring = ring(60., 350.);
        player.holds(400, Sign::Point, ring[0].0 * 100., ring[0].1 * 100.);
        assert_eq!(done(player.draws(130, Sign::Point, &ring)), [said("ring")]);
        // The pointer on its everyday ways draws none of them.
        let mut player = held_with(taught);
        player.holds(400, Sign::Point, 0., 0.);
        for way in [vec![(0., 0.), (3., 0.2)], vec![(3., 0.2), (0.5, 1.5)], vec![(0.5, 1.5), (0.6, -1.)], vec![(0.6, -1.), (1., -0.8), (0.9, -1.1)]] {
            assert!(done(player.draws(400, Sign::Point, &way)).is_empty(), "{way:?}");
        }
    }

    #[test]
    fn he_learns_a_gesture_from_seeing_it_once() {
        // (Sign, from, to, ms) for one hand, and the other hand's sign.
        type Part = (Option<Sign>, (f32, f32), (f32, f32), u64, Option<Sign>);
        let learns = |parts: &[Part]| {
            let (mut lesson, mut now) = (Lesson::default(), 10_000);
            for (sign, from, to, ms, other) in parts {
                for step in 1..=ms / 33 {
                    now += 33;
                    let t = (step * 33) as f32 / *ms as f32;
                    let hand = sign.map(|sign| seen(Some(sign), from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
                    lesson.look(now, hand, other.map(|other| seen(Some(other), -300., 0.)));
                }
            }
            (lesson.steps(), lesson.over(now))
        };
        let here = (0., 0.);
        let stays = |sign: Sign, ms: u64| (Some(sign), here, here, ms, None);
        // The open hand before and after is none of it.
        let (steps, over) = learns(&[stays(Sign::Palm, 600), stays(Sign::Two, 500), stays(Sign::Fist, 500), stays(Sign::Palm, 500), (None, here, here, 1000, None)]);
        assert_eq!(steps, [Step::new(Sign::Two, Way::Still), Step::new(Sign::Fist, Way::Still)]);
        assert!(over);
        // A way to one side, and one back.
        let far = (-250., 0.);
        let (steps, _) = learns(&[stays(Sign::Palm, 600), (Some(Sign::Palm), here, far, 300, None), (Some(Sign::Palm), far, far, 400, None), (Some(Sign::Palm), far, here, 300, None), stays(Sign::Palm, 400)]);
        assert_eq!(steps, [Step::new(Sign::Palm, Way::Left), Step::new(Sign::Palm, Way::Right)]);
        // Both hands.
        let both = |sign: Sign| (Some(sign), here, here, 600, Some(Sign::Fist));
        let (steps, over) = learns(&[stays(Sign::Palm, 300), both(Sign::Palm), both(Sign::Fist)]);
        assert_eq!(steps, [Step { hand: Sign::Palm, other: Some(Sign::Fist), way: Way::Still }, Step { hand: Sign::Fist, other: Some(Sign::Fist), way: Way::Still }]);
        assert!(!over, "he may go on");
        // A pinch is short, a sign that only comes by is none, a thumb that comes and goes no new one.
        let (steps, _) = learns(&[stays(Sign::Point, 400), stays(Sign::Pinch, 130), stays(Sign::Point, 200), stays(Sign::Pinch, 130), stays(Sign::Point, 100)]);
        assert_eq!(steps.iter().map(|step| step.hand).collect::<Vec<_>>(), [Sign::Point, Sign::Pinch, Sign::Pinch]);
        let (steps, _) = learns(&[stays(Sign::Fist, 400), stays(Sign::Three, 180), stays(Sign::Two, 300), stays(Sign::Grip, 300), stays(Sign::Two, 300)]);
        assert_eq!(steps, [Step::new(Sign::Fist, Way::Still), Step::new(Sign::Two, Way::Still)]);
        // Only the open hand: he waits for more.
        assert!(!learns(&[stays(Sign::Palm, 5000)]).1);
    }

    #[test]
    fn a_sign_is_told_once_and_a_question_gets_the_hand_to_itself() {
        let mut player = Player::new(Moves::default());
        assert_eq!(player.holds(2000, Sign::ThumbUp, 0., 0.), [Act::Sign(Sign::ThumbUp)]);
        // Read badly for a moment, it is still the same thumb.
        player.plays(100, |_| Some(seen(None, 0., 0.)));
        assert!(player.holds(1500, Sign::ThumbUp, 0., 0.).is_empty());
        player.plays(2500, |_| None);
        assert_eq!(player.holds(600, Sign::ThumbUp, 0., 0.), [Act::Sign(Sign::ThumbUp)]);
        // While it steers, a thumb still answers and three fingers are the volume.
        let mut player = held();
        assert_eq!(player.holds(700, Sign::ThumbUp, 0., 0.), [Act::Sign(Sign::ThumbUp)]);
        assert!(player.holds(700, Sign::Three, 0., 0.).is_empty());
        // Three fingers up for a question let go of the PC and take no hold when it is answered.
        let mut player = held();
        assert_eq!(player.control.let_go(player.now), [Act::Hold(false)]);
        assert!(player.holds(3000, Sign::Palm, 0., 0.).is_empty());
        player.plays(700, |_| None);
        assert_eq!(player.holds(600, Sign::Palm, 0., 0.), [Act::Hold(true)]);
        // New gestures let go of it too: nothing goes on by the old ones.
        player.holds(300, Sign::Three, 0., 0.);
        assert_eq!(player.control.learn(player.now, &Arc::new(Moves::default())), [Act::Hold(false)]);
    }

    /// A sign of Sir's own: learnt while he holds it up, kept with his gestures, and good for
    /// whatever he likes, with or without a hold on the PC.
    #[test]
    fn a_sign_of_his_own_is_learnt_as_he_shows_it_and_works_like_a_thumb() {
        // (The nets take it for three fingers, half-heartedly.)
        let hand = Hand { place: [9.; 24], scale: 10., ..Hand::default() };
        let shows = |lesson: &mut Lesson, moves: &Moves, from: u64, to: u64, sign: Sign| {
            let looks = (from..to).step_by(33).filter(|now| {
                let learnt = lesson.learn(*now, &hand, moves);
                lesson.look(*now, Some(seen(Some(sign), 0., 0.)), None);
                learnt
            });
            looks.count()
        };
        let (mut moves, mut lesson) = (Moves::default(), Lesson::default());
        assert_eq!(shows(&mut lesson, &moves, 100, 1500, Sign::Three), 0);
        assert!(lesson.learns() > 0.8 && !lesson.over(1500));
        assert_eq!(shows(&mut lesson, &moves, 1500, 1640, Sign::Three), 1);
        // From here on he reads it as that one, and it is all of the gesture.
        shows(&mut lesson, &moves, 1665, 2400, Sign::Own1);
        assert!(!lesson.over(2400));
        shows(&mut lesson, &moves, 2400, 4000, Sign::Own1);
        assert!(lesson.over(4000));
        assert_eq!(lesson.steps(), [Step::new(Sign::Own1, Way::Still)]);
        moves.add_shape(lesson.shape.take().unwrap());
        // (Nobody looks out for one that means nothing, and its place is free.)
        assert_eq!((moves.shapes_in_use().len(), moves.next_own()), (0, Some(Sign::Own2)));
        let with = |sign| [Step::new(Sign::Fist, Way::Still), Step { other: Some(sign), ..Step::new(Sign::Own1, Way::Still) }];
        assert_eq!((moves.never_shown(&with(Sign::Rock)), moves.never_shown(&with(Sign::Own3))), (None, Some(Sign::Own3)));
        moves.all.push(still(&[Sign::Own1], "open my browser"));
        assert_eq!(moves.shapes_in_use().len(), 1);
        assert_eq!(serde_json::from_str::<Moves>(&serde_json::to_string(&moves).unwrap()).unwrap(), moves);
        // Shown once more it is the same one, learnt anew. One of those he knows is none of his own.
        let mut again = Lesson::default();
        again.is_new();
        assert!(!again.over(5000));
        assert_eq!(shows(&mut again, &moves, 5000, 6600, Sign::Own1), 1);
        assert_eq!(again.shape.map(|shape| shape.sign), Some(Sign::Own1));
        // With all eight in use the next one waits for a place.
        moves.all.extend(Sign::own().iter().map(|sign| still(&[*sign], "open my browser")));
        assert_eq!(moves.next_own(), None);
        let mut late = Lesson::default();
        assert_eq!((shows(&mut late, &moves, 100, 3000, Sign::Three), late.learns()), (0, 0.));
        // Held up it says something by itself, and once.
        let own = |does: Deed| Gesture { steps: vec![Step::new(Sign::Own1, Way::Still)], does };
        let mut player = Player::new(Moves { all: vec![own(Deed::PlayPause)], ..Moves::default() });
        assert_eq!(player.holds(1500, Sign::Own1, 0., 0.), [Act::Sign(Sign::Own1)]);
        assert_eq!(player.control.moves.sign(Sign::Own1), Some(&Deed::PlayPause));
        // So it does while the hand steers. What it clicks is what he pointed at before.
        let mut player = held_with(vec![own(Deed::RightClick)]);
        player.plays(1000, |_| points_at(Sign::Point, vec2(800., 500.), false));
        let acts = player.plays(1000, |t| points_at(Sign::Own1, vec2(800. + 900. * t, 500.), false));
        let [.., Act::Point(at), Act::Sign(Sign::Own1)] = acts[..] else { panic!("{acts:?}") };
        assert!((at - vec2(800., 500.)).length() < 12., "{at:?}");
    }

    #[test]
    fn his_gestures_are_kept_as_they_are() {
        let mut moves = Moves::default();
        moves.all.push(gesture(vec![Step { hand: Sign::Fist, other: Some(Sign::Palm), way: Way::Drawn(vec![[0.1, -0.2]; SHAPE]) }], "open my browser"));
        let text = serde_json::to_string(&moves).unwrap();
        assert_eq!(serde_json::from_str::<Moves>(&text).unwrap(), moves);
        assert!(text.len() < 2500, "{}", text.len());
        // Each of the first ones can be done: it is no other's double, and its deed suits it.
        for (i, gesture) in moves.all.iter().enumerate() {
            assert_eq!(moves.same_as(i), None, "{gesture:?}");
            assert!(gesture.does.suits(&gesture.steps.last().unwrap().way), "{gesture:?}");
        }
        moves.all.push(moves.all[1].clone());
        assert_eq!(moves.same_as(moves.all.len() - 1), Some(1));
        assert_eq!((moves.sign(Sign::ThumbUp), moves.sign(Sign::Two)), (Some(&Deed::Yes), None));
        // An OK sign is no pinch, and clicks nothing.
        assert_eq!([Sign::Ok, Sign::Four, Sign::Corner].map(|sign| moves.sign(sign)), [None; 3]);
    }
}
