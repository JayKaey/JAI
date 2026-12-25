//! A hand, read from its 21 points: which fingers are up, and the sign it makes. The signs he
//! learnt from 10,200 labelled pictures and 40 films of other people's hands (HaGRID, IPN Hand and
//! a set of pinches): of 3,450 pictures of people he never saw he reads 91 in 100 right, by rules
//! about each finger it was 75.
use eframe::egui::{vec2, Pos2, Vec2};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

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
}

/// How sure he is of each sign, as `Sign::ALL` has them, and last of all that it is none of them.
/// Together 1.
pub type Says = [f32; Sign::ALL.len() + 1];

impl Sign {
    /// (In the order the signs were learnt in.)
    pub const ALL: [Self; 16] = [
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
    ];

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
    /// How far apart the tips of the thumb and the first finger are, in hands (`size`): they
    /// touch under 0.3. Infinite where the finger is bent into the palm.
    pub gap: f32,
    /// The same between the thumb and the middle finger.
    pub second: f32,
    /// The palm is turned to the camera, not the back of the hand.
    pub facing: bool,
    pub says: Says,
    /// How sure he has been of late that it is a hand, of 1.
    pub sure: f32,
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
        let size = length(way(solid, 0, 9));
        let up = std::array::from_fn(|finger| along(finger) > if finger == 0 { 0.74 } else { 0.33 });
        // (A middle finger that the thumb holds down is no pinch: its tip is under 1.2.)
        let gap = |tip: usize, out: f32| {
            let bent = length(way(solid, 0, tip)) < size * out || length(way(solid, 4, tip)) > size * 0.75;
            if bent { f32::INFINITY } else { points[4].distance(points[tip]) / points[0].distance(points[9]) }
        };
        let (first, last) = (points[5] - points[0], points[17] - points[0]);
        Self { points, scale: scale(&points), up, gap: gap(8, 1.05), second: gap(12, 1.2), facing: (first.x * last.y < first.y * last.x) == right, says: says(&measures(&points, solid, right, picture)), sure: 0. }
    }

    pub fn fingers(&self) -> usize {
        self.up.iter().filter(|up| **up).count()
    }

    /// From the wrist to the root of the middle finger: the one length of a hand that no
    /// finger changes.
    pub fn size(&self) -> f32 {
        self.points[0].distance(self.points[9])
    }

    /// The middle of the palm: it stays where it is while the fingers move.
    pub fn palm(&self) -> Pos2 {
        let sum = [0, 5, 9, 13, 17].iter().fold(Vec2::ZERO, |sum, i| sum + self.points[*i].to_vec2());
        (sum / 5.).to_pos2()
    }

    /// The sign this one look shows.
    pub fn sign(&self) -> Option<Sign> {
        surest(&self.says)
    }
}

/// The sign he is surest of, if it is one.
pub fn surest(says: &Says) -> Option<Sign> {
    let (best, sure) = says.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    Sign::ALL.get(best).copied().filter(|_| *sure > 0.4)
}

// ------------------------------------------------------------------------- what he learnt ----

/// A palm that lies flat, in centimetres: the wrist, the root of the thumb, of the first finger,
/// of the middle one, of the ring finger and of the last.
const FLAT: [(usize, Vec2); 6] = [(0, Vec2::ZERO), (1, vec2(2.3, 2.2)), (5, vec2(1.7, 9.7)), (9, vec2(0., 9.5)), (13, vec2(-1.5, 8.6)), (17, vec2(-2.8, 7.))];

/// How many points of the picture a centimetre is at a hand. However the palm is turned, one way
/// across it lies along the picture and is as long in there as it is: that in which it is longest.
fn scale(points: &[Pos2; 21]) -> f32 {
    let palm = FLAT.map(|(i, flat)| (points[i].to_vec2(), flat));
    let middle = palm.iter().fold((Vec2::ZERO, Vec2::ZERO), |sum, p| (sum.0 + p.0 / 6., sum.1 + p.1 / 6.));
    let (mut xx, mut xy, mut yy, mut x, mut y) = (0., 0., 0., Vec2::ZERO, Vec2::ZERO);
    for (seen, flat) in palm.map(|p| (p.0 - middle.0, p.1 - middle.1)) {
        (xx, xy, yy) = (xx + flat.x * flat.x, xy + flat.x * flat.y, yy + flat.y * flat.y);
        (x, y) = (x + seen * flat.x, y + seen * flat.y);
    }
    // (The straight way that takes the one to the other best, and the greater of its two scales.)
    let det = xx * yy - xy * xy;
    let (x, y) = ((x * yy - y * xy) / det, (y * xx - x * xy) / det);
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

/// What a hand's measures say, sign by sign.
fn says(measures: &[f32; MEASURES]) -> Says {
    let all: Vec<Says> = NETS.iter().map(|net| net.says(measures)).collect();
    std::array::from_fn(|i| all.iter().map(|says| says[i]).sum::<f32>() / all.len() as f32)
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
    let numbers: Vec<f32> = include_bytes!("../assets/hand_signs.bin").as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let signs = Sign::ALL.len() + 1;
    let net = |numbers: &[f32]| {
        let mut numbers = numbers.iter().copied();
        let mut take = |n: usize| -> Vec<f32> { numbers.by_ref().take(n).collect() };
        Net { mean: take(MEASURES), dev: take(MEASURES), first: take(BETWEEN * (MEASURES + 1)), second: take(signs * (BETWEEN + 1)) }
    };
    numbers.chunks_exact(2 * MEASURES + BETWEEN * (MEASURES + 1) + signs * (BETWEEN + 1)).map(net).collect()
});

impl Net {
    fn says(&self, measures: &[f32; MEASURES]) -> Says {
        let sum = |weights: &[f32], of: &[f32]| weights.iter().zip(of).map(|(w, v)| w * v).sum::<f32>() + weights[of.len()];
        let even: Vec<f32> = measures.iter().zip(self.mean.iter().zip(&self.dev)).map(|(v, (mean, dev))| ((v - mean) / dev).clamp(-4., 4.)).collect();
        let between: Vec<f32> = self.first.chunks_exact(MEASURES + 1).map(|w| sum(w, &even).tanh()).collect();
        let mut says: Says = std::array::from_fn(|i| sum(&self.second[i * (BETWEEN + 1)..(i + 1) * (BETWEEN + 1)], &between));
        let most = says.iter().copied().fold(f32::MIN, f32::max);
        says = says.map(|v| (v - most).exp());
        let all: f32 = says.iter().sum();
        // (A hand with no size has no measures.)
        if all.is_finite() { says.map(|v| v / all) } else { std::array::from_fn(|i| if i == Sign::ALL.len() { 1. } else { 0. }) }
    }
}
