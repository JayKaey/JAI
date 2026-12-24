//! A hand, read from its 21 points: which fingers are up, and the sign it makes. Measured on 327
//! labelled pictures (HaGRID's) of 18 signs.
use eframe::egui::{Pos2, Vec2};
use serde::{Deserialize, Serialize};

/// What a hand can say without a word.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sign {
    Palm,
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
}

impl Sign {
    pub const ALL: [Self; 14] = [
        Self::Palm,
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
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Palm => "Open hand",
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
        }
    }

    /// As a protocol's WHEN line has it.
    pub fn words(self) -> &'static str {
        match self {
            Self::Palm => "I raise my open hand",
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
        }
    }
}

/// The points are MediaPipe's: the wrist (0), then four for each finger from its root to its
/// tip, the thumb first.
#[derive(Clone, Debug)]
pub struct Hand {
    pub points: [Pos2; 21],
    /// The fingers that are up, the thumb first.
    pub up: [bool; 5],
    /// How far apart the tips of the thumb and the first finger are, in hands (`size`): they
    /// touch under 0.3. Infinite where the finger is bent into the palm.
    pub gap: f32,
    /// The same between the thumb and the middle finger.
    pub second: f32,
    /// The thumb stands off from the first finger, as at a right angle.
    pub wide: bool,
    /// The palm is turned to the camera, not the back of the hand.
    pub facing: bool,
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
    /// `right`: it is a right hand.
    pub fn read(points: [Pos2; 21], solid: &Solid, right: bool) -> Self {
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
        let (thumb, first) = (way(solid, 2, 4), way(solid, 5, 8));
        let wide = dot(thumb, first) < 0.6 * length(thumb) * length(first);
        let (first, last) = (points[5] - points[0], points[17] - points[0]);
        Self { points, up, gap: gap(8, 1.05), second: gap(12, 1.2), wide, facing: (first.x * last.y < first.y * last.x) == right }
    }

    pub fn pinch(&self) -> bool {
        self.gap < 0.3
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

    pub fn sign(&self) -> Option<Sign> {
        let [thumb, rest @ ..] = self.up;
        Some(match (thumb, rest) {
            (_, [_, true, true, true]) if self.pinch() => Sign::Ok,
            _ if self.pinch() => Sign::Pinch,
            (_, [true, ..]) if self.second < 0.3 => Sign::PinchMiddle,
            (_, [true, true, true, true]) => Sign::Palm,
            (_, [true, true, true, false]) => Sign::Three,
            (true, [true, true, false, false]) => Sign::Grip,
            (_, [true, true, false, false]) => Sign::Two,
            (_, [true, false, false, true]) => Sign::Rock,
            (true, [false, false, false, true]) => Sign::Call,
            (true, [true, false, false, false]) if self.wide => Sign::Corner,
            (_, [true, false, false, false]) => Sign::Point,
            (false, [false, false, false, false]) => Sign::Fist,
            (true, [false, false, false, false]) => {
                // (Up or down in the picture; a thumb pointing to the side says neither.)
                let thumb = self.points[4] - self.points[2];
                if thumb.y.abs() < thumb.x.abs() {
                    return None;
                }
                if thumb.y < 0. { Sign::ThumbUp } else { Sign::ThumbDown }
            }
            _ => return None,
        })
    }
}
