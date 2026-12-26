//! A hand, read from its 21 points: which fingers are up, and the sign it makes. The signs he
//! learnt from 10,200 labelled pictures and 40 films of other people's hands (HaGRID, IPN Hand and
//! a set of pinches): of 3,450 pictures of people he never saw he reads 91 in 100 right, by rules
//! about each finger it was 75.
use eframe::egui::{vec2, Pos2, Vec2};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{LazyLock, RwLock},
};

/// What a hand can say without a word.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    Palm,
    /// The thumb lies in the palm.
    Four,
    Fist,
    Point,
    Two,
    Three,
    /// The thumb and the first two fingers.
    Grip,
    /// The thumb and the first finger, at a right angle.
    Corner,
    /// The thumb touches the first finger, whatever the others do.
    Pinch,
    /// The thumb touches the middle finger, the first one stays up.
    PinchMiddle,
    Ok,
    ThumbUp,
    ThumbDown,
    Rock,
    Call,
    Little,
    // Signs of Sir's own: he shows him their shapes himself (`Shape`).
    Own1,
    Own2,
    Own3,
    Own4,
    Own5,
    Own6,
    Own7,
    Own8,
}

/// How many signs he brings along.
const TAUGHT: usize = 16;

/// How sure he is of each sign, as `Sign::ALL` has them, and last of all that it is none of them.
/// Together 1.
pub type Says = [f32; Sign::ALL.len() + 1];

impl Sign {
    /// (In the order the signs were learnt in, and Sir's own ones after them.)
    pub const ALL: [Self; TAUGHT + 8] = [
        Self::Palm,
        Self::Four,
        Self::Fist,
        Self::Point,
        Self::Two,
        Self::Three,
        Self::Grip,
        Self::Corner,
        Self::Pinch,
        Self::PinchMiddle,
        Self::Ok,
        Self::ThumbUp,
        Self::ThumbDown,
        Self::Rock,
        Self::Call,
        Self::Little,
        Self::Own1,
        Self::Own2,
        Self::Own3,
        Self::Own4,
        Self::Own5,
        Self::Own6,
        Self::Own7,
        Self::Own8,
    ];

    /// Those he brings along, and those Sir can show him.
    pub fn taught() -> &'static [Self] {
        &Self::ALL[..TAUGHT]
    }

    pub fn own() -> &'static [Self] {
        &Self::ALL[TAUGHT..]
    }

    pub fn is_own(self) -> bool {
        self as usize >= TAUGHT
    }

    /// No doubt about it.
    pub fn certain(self) -> Says {
        std::array::from_fn(|i| if i == self as usize { 1. } else { 0. })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Palm => "Open hand",
            Self::Four => "Four fingers",
            Self::Fist => "Fist",
            Self::Point => "First finger",
            Self::Two => "Two fingers",
            Self::Three => "Three fingers",
            Self::Grip => "Thumb and two fingers",
            Self::Corner => "L sign",
            Self::Pinch => "Pinch",
            Self::PinchMiddle => "Middle finger pinch",
            Self::Ok => "OK sign",
            Self::ThumbUp => "Thumb up",
            Self::ThumbDown => "Thumb down",
            Self::Rock => "Rock sign",
            Self::Call => "Phone sign",
            Self::Little => "Little finger",
            Self::Own1 => "My sign 1",
            Self::Own2 => "My sign 2",
            Self::Own3 => "My sign 3",
            Self::Own4 => "My sign 4",
            Self::Own5 => "My sign 5",
            Self::Own6 => "My sign 6",
            Self::Own7 => "My sign 7",
            Self::Own8 => "My sign 8",
        }
    }

    /// As a protocol's WHEN line has it.
    pub fn words(self) -> &'static str {
        match self {
            Self::Palm => "I raise my open hand",
            Self::Four => "I show four fingers",
            Self::Fist => "I make a fist",
            Self::Point => "I raise a finger",
            Self::Two => "I show a peace sign",
            Self::Three => "I show three fingers",
            Self::Grip => "I show my thumb and two fingers",
            Self::Corner => "I make an L with my hand",
            Self::Pinch => "I pinch",
            Self::PinchMiddle => "I pinch with my middle finger",
            Self::Ok => "I make an ok sign",
            Self::ThumbUp => "I give a thumbs up",
            Self::ThumbDown => "I give a thumbs down",
            Self::Rock => "I make the rock sign",
            Self::Call => "I make the phone sign",
            Self::Little => "I raise my little finger",
            Self::Own1 => "I make my sign 1",
            Self::Own2 => "I make my sign 2",
            Self::Own3 => "I make my sign 3",
            Self::Own4 => "I make my sign 4",
            Self::Own5 => "I make my sign 5",
            Self::Own6 => "I make my sign 6",
            Self::Own7 => "I make my sign 7",
            Self::Own8 => "I make my sign 8",
        }
    }
}

/// The points are MediaPipe's: the wrist (0), then four for each finger from its root to its
/// tip, the thumb first.
#[derive(Clone, Debug, Default)]
pub struct Hand {
    pub points: [Pos2; 21],
    /// How many points of the picture a centimetre is where the hand is.
    pub scale: f32,
    /// The fingers that are up, the thumb first.
    pub up: [bool; 5],
    /// How far apart the tips of the thumb and the first finger are, in hands (`PALM`): they
    /// touch under 0.2.
    pub gap: f32,
    /// The same between the thumb and the middle finger.
    pub second: f32,
    /// The palm is turned to the camera, not the back of the hand.
    pub facing: bool,
    pub says: Says,
    /// How sure he is that it is open. What he learnt from Sir's own hands may double what the
    /// others say, no more: it does not know another man's raised palm, and takes Sir's hand at
    /// rest on the desk for one.
    pub open: f32,
    /// How sure he has been of late that it is a hand, of 1.
    pub sure: f32,
    /// Where its shape lies among all shapes.
    pub place: Place,
    /// How sure the nets are that the thumb touches the first finger, and the middle one.
    pub closed: [f32; 2],
}

/// The same points in the room (metres), as the net judges them: a finger that points at the
/// camera is short in the picture and still straight here.
type Solid = [[f32; 3]; 21];

fn way(points: &Solid, from: usize, to: usize) -> [f32; 3] {
    std::array::from_fn(|k| points[to][k] - points[from][k])
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn length(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt().max(1e-9)
}

impl Hand {
    /// `right`: it is a right hand. `picture`: how large the picture is it was seen in.
    pub fn read(points: [Pos2; 21], solid: &Solid, right: bool, picture: Vec2) -> Self {
        // How far a finger goes on the way the hand points: 1 straight on, under 0 bent back.
        // Measured on 230 labelled pictures of 15 signs: a finger that is up is over 0.4 (the
        // thumb over 0.78), one that is not is under 0.25 (the thumb under 0.7).
        let along = |finger: usize| {
            let root = 1 + finger * 4;
            let (palm, tip) = (way(solid, 0, root), way(solid, root, root + 3));
            dot(palm, tip) / (length(palm) * length(tip))
        };
        let up = std::array::from_fn(|finger| along(finger) > if finger == 0 { 0.74 } else { 0.33 });
        let scale = scale(plane(&points));
        let gap = |tip: usize| points[4].distance(points[tip]) / (scale * PALM);
        let (first, last) = (points[5] - points[0], points[17] - points[0]);
        let measures = measures(&points, solid, right, picture);
        let place = SPACE.place(&measures);
        let (mut says, mut open, mut closed) = says(&measures, &place);
        let shapes = SHAPES.read().unwrap_or_else(|e| e.into_inner());
        if let Some((sign, sure)) = own(&place, &shapes) {
            says.iter_mut().for_each(|says| *says *= 1. - sure);
            says[sign as usize] += sure;
            open *= 1. - sure;
            closed = closed.map(|closed| closed * (1. - sure));
        }
        Self { points, scale, up, gap: gap(8), second: gap(12), facing: (first.x * last.y < first.y * last.x) == right, says, open, sure: 0., place, closed }
    }

    pub fn fingers(&self) -> usize {
        self.up.iter().filter(|up| **up).count()
    }

    /// From the wrist to the root of the middle finger: the one length of a hand that no
    /// finger changes.
    pub fn size(&self) -> f32 {
        self.points[0].distance(self.points[9])
    }

    /// The same as it is where the hand stands, whichever way the palm is turned: one that points
    /// at the camera is short in the picture.
    pub fn long(&self) -> f32 {
        (self.scale * PALM).max(1.)
    }

    /// The middle of the palm: it stays where it is while the fingers move.
    pub fn palm(&self) -> Pos2 {
        let sum = [0, 5, 9, 13, 17].iter().fold(Vec2::ZERO, |sum, i| sum + self.points[*i].to_vec2());
        (sum / 5.).to_pos2()
    }

    /// The middle of the four fingers' roots: it stays where it is when they bend, and trembles
    /// less than any one of them.
    pub fn roots(&self) -> Pos2 {
        [5, 9, 13, 17].iter().fold(Pos2::ZERO, |sum, i| sum + self.points[*i].to_vec2() / 4.)
    }

    /// How sure he is that the thumb touches the first finger.
    pub fn touches(&self) -> f32 {
        self.says[Sign::Pinch as usize] + self.says[Sign::Ok as usize]
    }

    /// The sign this one look shows.
    pub fn sign(&self) -> Option<Sign> {
        surest(&self.says)
    }

    /// Whether it is a right hand.
    fn right(&self) -> bool {
        let (first, last) = (self.points[5] - self.points[0], self.points[17] - self.points[0]);
        (first.x * last.y < first.y * last.x) == self.facing
    }

    /// The sign he brings along that this shape lies nearest to, and how far off.
    fn nearest_known(&self) -> (Sign, f32) {
        let all = SPACE.known.iter().map(|(sign, at)| (*sign, off(&self.place, at)));
        all.min_by(|a, b| a.1.total_cmp(&b.1)).expect("he brings some along")
    }

    /// The sign it is without a doubt, if it is one he knows: its shape says so, or his nets are
    /// sure and it lies not far from there. (Sir's own thumb up lies 61 off the strangers'.)
    fn known(&self) -> Option<Sign> {
        let (nearest, away) = self.nearest_known();
        if away < NEAR {
            return Some(nearest);
        }
        let sign = self.sign().filter(|sign| self.says[*sign as usize] > 0.6)?;
        let there = SPACE.known.iter().any(|(known, at)| *known == sign && off(&self.place, at) < 2. * NEAR);
        (sign.is_own() || there).then_some(sign)
    }

    /// The sign he brings along that it cannot be told from.
    pub fn like(&self) -> Option<Sign> {
        let (sign, away) = self.nearest_known();
        (away < ALMOST).then_some(sign)
    }
}

/// The sign he is surest of, if it is one.
pub fn surest(says: &Says) -> Option<Sign> {
    let (best, sure) = says.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    Sign::ALL.get(best).copied().filter(|_| *sure > 0.4)
}

// ------------------------------------------------------------------------- what he learnt ----

/// From the wrist to the root of the middle finger (centimetres).
pub const PALM: f32 = 9.5;

/// A palm that lies flat, in centimetres: the wrist, the root of the thumb, of the first finger,
/// of the middle one, of the ring finger and of the last.
const FLAT: [(usize, Vec2); 6] = [(0, Vec2::ZERO), (1, vec2(2.3, 2.2)), (5, vec2(1.7, 9.7)), (9, vec2(0., PALM)), (13, vec2(-1.5, 8.6)), (17, vec2(-2.8, 7.))];

/// A centimetre of the flat palm in the picture: towards the thumb, and along the hand.
fn plane(points: &[Pos2; 21]) -> [Vec2; 2] {
    let palm = FLAT.map(|(i, flat)| (points[i].to_vec2(), flat));
    let middle = palm.iter().fold((Vec2::ZERO, Vec2::ZERO), |sum, p| (sum.0 + p.0 / 6., sum.1 + p.1 / 6.));
    let (mut xx, mut xy, mut yy, mut x, mut y) = (0., 0., 0., Vec2::ZERO, Vec2::ZERO);
    for (seen, flat) in palm.map(|p| (p.0 - middle.0, p.1 - middle.1)) {
        (xx, xy, yy) = (xx + flat.x * flat.x, xy + flat.x * flat.y, yy + flat.y * flat.y);
        (x, y) = (x + seen * flat.x, y + seen * flat.y);
    }
    // (The straight way that takes the one to the other best.)
    let det = xx * yy - xy * xy;
    [(x * yy - y * xy) / det, (y * xx - x * xy) / det]
}

/// How many points of the picture a centimetre is at a hand. However the palm is turned, one way
/// across it lies along the picture and is as long in there as it is: that in which it is longest.
fn scale([x, y]: [Vec2; 2]) -> f32 {
    let (half, turned) = ((x.length_sq() + y.length_sq()) / 2., x.x * y.y - x.y * y.x);
    (half + (half * half - turned * turned).max(0.).sqrt()).sqrt()
}

const MEASURES: usize = 118;
const BETWEEN: usize = 96;

/// What a sign is read by: every point of the hand in the hand's own frame (from the wrist to
/// the root of the middle finger is up, and one long; a left hand is mirrored), how far the tips
/// are from each other in the picture and in the room, which way it points, how far each finger
/// is stretched, and what of it stands out of the picture.
pub fn measures(points: &[Pos2; 21], solid: &Solid, right: bool, picture: Vec2) -> [f32; MEASURES] {
    let unit = |a: [f32; 3]| a.map(|v| v / length(a));
    let up = way(solid, 0, 9);
    let size = length(up);
    let up = unit(up);
    let side = way(solid, 17, 5);
    let across = dot(side, up);
    let side = unit(std::array::from_fn(|k| side[k] - up[k] * across));
    let out: [f32; 3] = std::array::from_fn(|k| (side[(k + 1) % 3] * up[(k + 2) % 3] - side[(k + 2) % 3] * up[(k + 1) % 3]) * if right { 1. } else { -1. });
    let mut all = [0.; MEASURES];
    let mut rest = all.iter_mut();
    let mut add = |v: f32| *rest.next().expect("as many as MEASURES") = v;
    for i in 1..21 {
        let at = way(solid, 0, i);
        [side, up, out].into_iter().for_each(|axis| add(dot(at, axis) / size));
    }
    let flat = points[0].distance(points[9]).max(points[5].distance(points[17])).max(1e-3);
    for (a, b) in [(4, 8), (4, 12), (8, 12), (12, 16), (16, 20), (4, 5), (4, 9), (4, 13), (4, 17), (4, 6), (4, 10), (0, 4), (0, 8), (0, 12), (0, 16), (0, 20), (5, 8), (9, 12), (13, 16), (17, 20), (0, 9), (5, 17)] {
        add(points[a].distance(points[b]) / flat);
    }
    let far = |a: usize, b: usize| length(way(solid, a, b)) / size;
    for (a, b) in [(4, 8), (4, 12), (8, 12), (12, 16), (16, 20), (4, 6), (4, 10), (4, 14), (0, 8), (0, 12), (0, 16), (0, 20)] {
        add(far(a, b));
    }
    // (A thumb that is up and one that is down are the same hand, turned over.)
    for (a, b) in [(0, 9), (2, 4), (5, 8)] {
        let to = (points[b] - points[a]).normalized();
        add(if right { to.x } else { -to.x });
        add(to.y);
    }
    for root in [1, 5, 9, 13, 17] {
        add(dot(unit(way(solid, 0, root)), unit(way(solid, root, root + 3))));
        add(far(root, root + 3) / (far(root, root + 1) + far(root + 1, root + 2) + far(root + 2, root + 3)).max(1e-3));
    }
    // (Where the picture ends his reader guesses: 0 well inside it, 1 well beyond its edge.)
    for i in [0, 4, 8, 12, 16, 20, 5, 17] {
        let inside = points[i].x.min(picture.x - points[i].x).min(points[i].y.min(picture.y - points[i].y));
        add((0.5 - inside / flat / 0.3).clamp(0., 1.));
    }
    all
}

/// What several nets say of a hand's measures, on average.
fn average<const N: usize>(nets: &[Net], measures: &[f32; MEASURES]) -> [f32; N] {
    let all: Vec<[f32; N]> = nets.iter().map(|net| net.says(measures)).collect();
    std::array::from_fn(|i| all.iter().map(|says| says[i]).sum::<f32>() / all.len() as f32)
}

/// What a net says of the signs he brings along, and last of all that it is none of them.
type Says16 = [f32; TAUGHT + 1];

/// What the taught nets and his own say together. Of a sign Sir has not shown him (`Own::seen`) his
/// own know nothing, and call it another: where the taught ones are sure of one, theirs is the say.
fn together(taught: &Says16, his: &Says16, seen: u32) -> Says16 {
    let new = |i: usize| seen & (1 << i) == 0 && taught[i] > 0.5;
    let others: f32 = (0..taught.len()).filter(|i| new(*i)).map(|i| taught[i]).sum();
    std::array::from_fn(|i| if new(i) { taught[i] } else { (taught[i] + OWNS * (1. - others) * his[i]) / (1. + OWNS) })
}

/// What a hand's measures say, sign by sign, `Hand::open` and `Hand::closed`.
fn says(measures: &[f32; MEASURES], place: &Place) -> (Says, f32, [f32; 2]) {
    let (says, open, closed) = nets(measures, place);
    // (The nets know nothing of Sir's own signs.)
    let mut all = [0.; Sign::ALL.len() + 1];
    all[..TAUGHT].copy_from_slice(&says[..TAUGHT]);
    all[Sign::ALL.len()] = says[TAUGHT];
    (all, open, closed)
}

fn nets(measures: &[f32; MEASURES], place: &Place) -> (Says16, f32, [f32; 2]) {
    let taught: Says16 = average(&NETS, measures);
    let open = taught[Sign::Palm as usize] + taught[Sign::Four as usize];
    let own = OWN.read().unwrap_or_else(|e| e.into_inner());
    let touching = [taught[Sign::Pinch as usize] + taught[Sign::Ok as usize], taught[Sign::PinchMiddle as usize]];
    let Some((own, knows)) = own.as_ref().map(|own| (own, own.knows(place))).filter(|(_, knows)| *knows > 0.) else { return (taught, open, touching) };
    let Own { signs, closed, seen, .. } = own;
    let mut says = together(&taught, &average(signs, measures), *seen);
    // (Whether the thumb touches the first finger is what is most often asked of a hand: nets of
    // their own say it, for every sign but those with a bent first finger.)
    let [apart, touches, middle] = average::<3>(closed, measures);
    let pinch = |i: usize| i == Sign::Pinch as usize || i == Sign::Ok as usize;
    let bent = |i: usize| [Sign::Fist, Sign::PinchMiddle, Sign::ThumbUp, Sign::ThumbDown].iter().any(|sign| *sign as usize == i);
    let sum = |says: &Says16, of: &dyn Fn(usize) -> bool| (0..says.len()).filter(|i| of(*i)).map(|i| says[i]).sum::<f32>();
    let (before, rest) = (sum(&says, &pinch), sum(&says, &|i| !pinch(i) && !bent(i)));
    let (more, less) = (before * touches, rest * apart);
    if more + less > 1e-6 {
        let part = (before + rest) / (more + less);
        says.iter_mut().enumerate().filter(|(i, _)| !bent(*i)).for_each(|(i, says)| *says *= part * if pinch(i) { touches } else { apart });
    }
    says.iter_mut().zip(taught).for_each(|(says, taught)| *says = taught + (*says - taught) * knows);
    let his = says[Sign::Palm as usize] + says[Sign::Four as usize];
    let mixed = |taught: f32, his: f32| taught + (his - taught) * knows;
    (says, his.clamp(open, 2. * open), [mixed(touching[0], touches), mixed(touching[1], middle)])
}

/// What he learnt from Sir's own hands: nets as those he brings along, and some that only say
/// whether the thumb touches no finger, the first or the middle one. Another man's webcam sees
/// another hand: Sir's stands right before the lens, and there the taught nets call one pinch in
/// six by its name, and his own nine in ten.
struct Own {
    signs: Vec<Net>,
    closed: Vec<Net>,
    /// The signs they were taught: a bit for each.
    seen: u32,
    /// Where the shapes they were taught lie, as far as they differ.
    shown: Vec<Place>,
}

/// A shape so near to one they were shown his own nets know, and one that far from all of them not
/// at all: there the taught ones have the say. (On the film he had not learnt from, nine in ten
/// looks at what he had been shown lie within 60. Both hands closed in Sir's own way lay at 80, and
/// his own nets were sure that nothing touched.)
const KNOWN: std::ops::RangeInclusive<f32> = 40.0..=70.0;

impl Own {
    fn knows(&self, place: &Place) -> f32 {
        let near = self.shown.iter().map(|shown| off(shown, place)).min_by(f32::total_cmp);
        near.map_or(1., |near| eframe::egui::remap_clamp(near, KNOWN, 1.0..=0.0))
    }
}

static OWN: RwLock<Option<Own>> = RwLock::new(None);

/// How much his own nets count beside the taught ones.
const OWNS: f32 = 3.;

/// Takes what he learnt from Sir's hands from this file, or from none. Whether there is any.
pub fn learnt(file: Option<&Path>) -> bool {
    let own = file.and_then(|file| std::fs::read(file).ok()).and_then(|bytes| {
        let numbers = numbers(&bytes);
        let (count, rest) = numbers.split_first()?;
        // (A count under 0: first come the shapes they were shown, and how many those are.)
        let (shown, nets) = if *count < 0. { rest.split_first().and_then(|(many, rest)| rest.split_at_checked(*many as usize * 24))? } else { (&[][..], rest) };
        let (signs, closed) = nets.split_at_checked(count.abs() as usize * Net::numbers(TAUGHT + 1))?;
        let seen = closed.chunks_exact(Net::numbers(3)).remainder().first().map_or(u32::MAX, |seen| *seen as u32);
        let own = Own { signs: Net::all(signs, TAUGHT + 1), closed: Net::all(closed, 3), seen, shown: shown.as_chunks().0.to_vec() };
        (numbers.iter().all(|v| v.is_finite()) && !own.signs.is_empty() && !own.closed.is_empty()).then_some(own)
    });
    let there = own.is_some();
    *OWN.write().unwrap_or_else(|e| e.into_inner()) = own;
    there
}

/// From the measures to the signs: each measure about its mean, `BETWEEN` sums of them, and of
/// those one for each sign.
struct Net {
    mean: Vec<f32>,
    dev: Vec<f32>,
    first: Vec<f32>,
    second: Vec<f32>,
}

/// Six, each taught from a beginning of its own: together they are wrong less often than any one.
static NETS: LazyLock<Vec<Net>> = LazyLock::new(|| {
    Net::all(&numbers(include_bytes!("../assets/hand_signs.bin")), TAUGHT + 1)
});

fn numbers(bytes: &[u8]) -> Vec<f32> {
    bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

impl Net {
    /// How many numbers one is that tells so many things apart.
    fn numbers(things: usize) -> usize {
        2 * MEASURES + BETWEEN * (MEASURES + 1) + things * (BETWEEN + 1)
    }

    fn all(numbers: &[f32], things: usize) -> Vec<Self> {
        let net = |numbers: &[f32]| {
            let mut numbers = numbers.iter().copied();
            let mut take = |n: usize| -> Vec<f32> { numbers.by_ref().take(n).collect() };
            Self { mean: take(MEASURES), dev: take(MEASURES), first: take(BETWEEN * (MEASURES + 1)), second: take(things * (BETWEEN + 1)) }
        };
        numbers.chunks_exact(Self::numbers(things)).map(net).collect()
    }

    /// How sure it is of each of the things it tells apart, together 1.
    fn says<const N: usize>(&self, measures: &[f32; MEASURES]) -> [f32; N] {
        let sum = |weights: &[f32], of: &[f32]| weights.iter().zip(of).map(|(w, v)| w * v).sum::<f32>() + weights[of.len()];
        let even: Vec<f32> = measures.iter().zip(self.mean.iter().zip(&self.dev)).map(|(v, (mean, dev))| ((v - mean) / dev).clamp(-4., 4.)).collect();
        let between: Vec<f32> = self.first.chunks_exact(MEASURES + 1).map(|w| sum(w, &even).tanh()).collect();
        let mut says: [f32; N] = std::array::from_fn(|i| sum(&self.second[i * (BETWEEN + 1)..(i + 1) * (BETWEEN + 1)], &between));
        let most = says.iter().copied().fold(f32::MIN, f32::max);
        says = says.map(|v| (v - most).exp());
        let all: f32 = says.iter().sum();
        // (A hand with no size has no measures. The last thing is none of the others.)
        if all.is_finite() { says.map(|v| v / all) } else { std::array::from_fn(|i| if i + 1 == N { 1. } else { 0. }) }
    }
}

// ------------------------------------------------------------------------- Sir's own signs ----

/// Where the shape of a hand lies among all shapes: two looks of one sign near each other, two
/// signs far apart, also signs that nobody ever taught him.
pub type Place = [f32; 24];

/// A sign of Sir's own, as he showed it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shape {
    pub sign: Sign,
    place: Place,
    /// Its points as he sees his right hand: about the middle of the palm, which is one long.
    pub points: [[f32; 2]; 21],
    /// The fingers that are up in it, the thumb first.
    pub up: [bool; 5],
}

/// A straight way from the measures of a hand to its place, learnt on 63,000 looks at strangers'
/// hands: each measure about its mean, and 24 sums of them, those in which 26 signs differ most.
struct Space {
    mean: Vec<f32>,
    dev: Vec<f32>,
    sums: Vec<f32>,
    /// Where the signs he knows lie, some of them in two or three ways.
    known: Vec<(Sign, Place)>,
}

static SPACE: LazyLock<Space> = LazyLock::new(|| {
    use Sign::*;
    /// (By the pictures' own names: call, dislike, fist, four, grip, like, little finger, mute, ok, one, palm, peace, peace inverted, …)
    const NAMES: [Sign; 26] = [Call, ThumbDown, Fist, Four, Pinch, ThumbUp, Little, Point, Ok, Point, Palm, Two, Two, PinchMiddle, Point, Rock, Palm, Palm, Corner, Three, Grip, Grip, Corner, Corner, Two, Two];
    let numbers = numbers(include_bytes!("../assets/hand_space.bin"));
    let (mean, rest) = numbers.split_at(MEASURES);
    let (dev, rest) = rest.split_at(MEASURES);
    let (sums, known) = rest.split_at(MEASURES * 24);
    Space { mean: mean.into(), dev: dev.into(), sums: sums.into(), known: NAMES.into_iter().zip(known.as_chunks().0.iter().copied()).collect() }
});

impl Space {
    fn place(&self, measures: &[f32; MEASURES]) -> Place {
        let even: [f32; MEASURES] = std::array::from_fn(|i| ((measures[i] - self.mean[i]) / self.dev[i]).clamp(-4., 4.));
        std::array::from_fn(|i| self.sums[i * MEASURES..(i + 1) * MEASURES].iter().zip(&even).map(|(w, v)| w * v).sum())
    }
}

fn off(a: &Place, b: &Place) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum()
}

/// A look is one of Sir's signs when it lies nearer to it than this, and nearer than to any sign
/// he knows, by so much. (His other hand's looks at the same sign lie 3 to 24 off, two signs more
/// than 44.)
const NEAR: f32 = 48.;
const CLEARLY: f32 = 12.;
/// Nearer than this he cannot tell two signs apart. (A fist called a new sign came up seven times
/// in ten minutes of film: 24 from the one he knows.)
const ALMOST: f32 = 30.;

impl Shape {
    /// Whether that is the same sign, shown once more.
    pub fn is_like(&self, other: &Self) -> bool {
        off(&self.place, &other.place) < ALMOST
    }
}

/// The signs Sir showed him that mean something to him now.
static SHAPES: RwLock<Vec<Shape>> = RwLock::new(Vec::new());

pub fn shapes(now: Vec<Shape>) {
    *SHAPES.write().unwrap_or_else(|e| e.into_inner()) = now;
}

/// Which of them a hand shows, and how sure he is of it.
fn own(place: &Place, shapes: &[Shape]) -> Option<(Sign, f32)> {
    let (mut sign, mut near, mut next) = (None, f32::MAX, NEAR);
    for shape in shapes {
        let off = off(place, &shape.place);
        if off < near {
            (sign, near, next) = (Some(shape.sign), off, next.min(near));
        } else {
            next = next.min(off);
        }
    }
    let sign = sign?;
    let next = SPACE.known.iter().map(|(_, known)| off(place, known)).fold(next, f32::min);
    let sure = ((next - near) / CLEARLY).clamp(0., 1.);
    (sure > 0.).then_some((sign, sure))
}

/// Sir holds up a sign to him that is to be one of his own: what he has seen of it.
#[derive(Default)]
pub struct Learning {
    since: u64,
    last: u64,
    looks: Vec<Hand>,
    missed: usize,
}

/// So long he has to see it.
const LEARNS: u64 = 1500;

impl Learning {
    /// Takes in one look. Some: he knows it now, but for its name, and since when it was held up.
    /// `anew`: Sir says it is none of those he knows, whatever it looks like.
    pub fn look(&mut self, now: u64, hand: &Hand, anew: bool) -> Option<(u64, Shape)> {
        if now.saturating_sub(self.last) > 400 {
            *self = Self { since: now, ..Self::default() };
        }
        self.last = now;
        let is_new = if anew { hand.like().is_none() } else { hand.known().is_none() };
        let place = self.place();
        if !is_new || !self.looks.is_empty() && off(&place, &hand.place) > NEAR {
            self.missed += 1;
            if self.missed * 4 > self.looks.len() {
                *self = Self { since: now, last: now, ..Self::default() };
            }
            return None;
        }
        self.looks.push(hand.clone());
        if now - self.since < LEARNS || self.looks.len() < 12 {
            return None;
        }
        // (Drawn as in the look that is most like all of them.)
        let (place, since) = (self.place(), self.since);
        let like = std::mem::take(self).looks.into_iter().min_by(|a, b| off(&a.place, &place).total_cmp(&off(&b.place, &place)))?;
        let (palm, long, side) = (like.palm(), like.long().max(1.), if like.right() { -1. } else { 1. });
        let points = like.points.map(|p| [(p.x - palm.x) * side / long, (p.y - palm.y) / long]);
        Some((since, Shape { sign: Sign::Own1, place, points, up: like.up }))
    }

    /// The middle of what he has seen.
    fn place(&self) -> Place {
        std::array::from_fn(|i| self.looks.iter().map(|look| look.place[i]).sum::<f32>() / self.looks.len().max(1) as f32)
    }

    /// How much of it he has seen, of 1.
    pub fn share(&self) -> f32 {
        if self.looks.is_empty() { 0. } else { ((self.last - self.since) as f32 / LEARNS as f32).clamp(0., 1.) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sirs_own_nets_have_no_say_in_shapes_they_were_never_shown() {
        let own = Own { signs: Vec::new(), closed: Vec::new(), seen: 0, shown: vec![[0.; 24]] };
        let at = |off: f32| {
            let mut place = [0.; 24];
            place[0] = off.sqrt();
            own.knows(&place)
        };
        assert_eq!([at(0.), at(39.), at(71.), at(200.)], [1., 1., 0., 0.]);
        assert!((0.4..0.6).contains(&at(55.)));
        // A file of an older version does not tell what they were shown: they have their say.
        assert_eq!(Own { shown: Vec::new(), ..own }.knows(&[9.; 24]), 1.);
    }

    /// A sign of Sir's own is a place among all shapes that he held for a moment, away from
    /// every one that he brings along.
    #[test]
    fn a_shape_nobody_knows_is_learnt_in_a_moment_and_told_from_all_the_others() {
        let hand = |place: Place| Hand { place, scale: 10., ..Hand::default() };
        let trembles = |place: &Place, n: u64| -> Place { std::array::from_fn(|i| place[i] + (n as f32 * 1.7 + i as f32).sin() * 0.8) };
        let shows = |place: &Place, anew: bool| {
            let mut learning = Learning::default();
            (0..60).find_map(|n| Some((n, learning.look(1000 + n * 33, &hand(trembles(place, n)), anew)?)))
        };
        // What he knows is none of Sir's own, and what cannot be told from it neither.
        for (sign, place) in &SPACE.known {
            assert_eq!(hand(*place).like(), Some(*sign));
            assert!(shows(place, false).is_none() && shows(place, true).is_none(), "{sign:?}");
        }
        let far = SPACE.known[0].1.map(|v| v * 2.5);
        assert!(hand(far).nearest_known().1 > NEAR);
        let (looks, (since, shape)) = shows(&far, false).expect("it is new to him");
        assert!((45..50).contains(&looks) && since == 1000, "{looks} looks since {since}");
        assert!(shape.points.iter().flatten().all(|v| v.is_finite()));
        let shapes = [Shape { sign: Sign::Own3, ..shape }];
        for n in 100..130 {
            assert!(matches!(own(&trembles(&far, n), &shapes), Some((Sign::Own3, sure)) if sure > 0.9));
        }
        for (sign, place) in &SPACE.known {
            assert_eq!(own(place, &shapes), None, "{sign:?}");
        }
        // A hand on its way from one sign to the next holds none.
        let mut learning = Learning::default();
        assert!((0..60).all(|n| learning.look(1000 + n * 33, &hand(far.map(|v| v * (0.4 + 0.05 * n as f32))), false).is_none()));
    }

    /// The nets name the signs he brings along, and none of Sir's own.
    #[test]
    fn what_the_nets_say_leaves_sirs_own_signs_out() {
        let (says, ..) = says(&[0.; MEASURES], &[0.; 24]);
        assert!((says.iter().sum::<f32>() - 1.).abs() < 0.01);
        assert!(Sign::own().iter().all(|sign| sign.is_own() && says[*sign as usize] == 0.));
        assert!(Sign::ALL.iter().enumerate().all(|(i, sign)| *sign as usize == i) && !Sign::taught().iter().any(|sign| sign.is_own()));
    }

    /// His own nets were taught no pinch of the middle finger, and called it a pointing one: from
    /// 3.64.0 to 3.65.0 no right click of Sir's came through.
    #[test]
    fn a_sign_sir_never_showed_is_read_by_the_taught_nets() {
        let mostly = |sign: Sign, sure: f32| -> Says16 { std::array::from_fn(|i| if i == sign as usize { sure } else { (1. - sure) / TAUGHT as f32 }) };
        let surest = |says: &Says16| Sign::ALL.get(says.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0).copied();
        let seen = !(1 << Sign::PinchMiddle as u32);
        let says = |taught, his| together(&taught, &his, seen);
        assert_eq!(surest(&says(mostly(Sign::PinchMiddle, 0.9), mostly(Sign::Point, 0.95))), Some(Sign::PinchMiddle));
        // Of one he knows from Sir's hands, and where the others only guess, his own have the say.
        assert_eq!(surest(&says(mostly(Sign::Two, 0.9), mostly(Sign::Point, 0.95))), Some(Sign::Point));
        assert_eq!(surest(&says(mostly(Sign::PinchMiddle, 0.45), mostly(Sign::Point, 0.95))), Some(Sign::Point));
        for all in [says(mostly(Sign::PinchMiddle, 0.9), mostly(Sign::Point, 0.95)), says(mostly(Sign::Two, 0.9), mostly(Sign::Point, 0.95))] {
            assert!((all.iter().sum::<f32>() - 1.).abs() < 0.01);
        }
    }
}
