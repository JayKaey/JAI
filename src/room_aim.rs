//! Where Sir points. How large his hand is in the camera's picture tells how near it is: so a
//! picture says how many centimetres his finger is to the side and how far down (`Posture`), be
//! it right before the lens or an arm's length off. Which place on his screens that is, Sir
//! shows him once with a few rings
//! (`Rings`), and every click after it teaches him a little more (`Aim::learn`). A camera that is
//! knocked shows the room behind him elsewhere in its picture: by that he knows how it was
//! turned, and goes on as before (`View`).
use super::foresee::Foresight;
use super::hands::{Hand, PALM};
use crate::monitors::Monitor;
use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

/// His eyes: the place between them, and how many points of the picture a centimetre is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eyes {
    pub at: Pos2,
    pub scale: f32,
}

impl Eyes {
    /// From the points of a face: his eyes, his nose, the corners of his mouth.
    pub fn of(face: &[Pos2]) -> Option<Self> {
        let [right, left, _, a, b, ..] = *face else { return None };
        let (at, mouth) = (right + (left - right) * 0.5, a + (b - a) * 0.5);
        // (Turned aside his eyes stand close together, looking down his mouth is close to them.)
        let scale = (right.distance(left) / 6.3).max(at.distance(mouth) / 6.8);
        (scale.is_finite() && scale > 0.5).then_some(Self { at, scale })
    }
}

/// How the camera looks elsewhere than on the day he was shown the screens: the room stands so
/// far off in its picture (points of it).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turn {
    pub by: Vec2,
    /// How large the picture is.
    pub size: Vec2,
}

impl Turn {
    /// Where the camera would have had a thing in its picture that day, and how large.
    fn back(self, at: Pos2, scale: f32) -> (Pos2, f32) {
        if self.by == Vec2::ZERO {
            return (at, scale);
        }
        // (A webcam sees about 85 degrees of the room.)
        let long = self.size.x * 0.55;
        let [x, y] = [(at.x - self.size.x / 2.) / long, (at.y - self.size.y / 2.) / long];
        let ((sin, cos), (dip, flat)) = ((self.by.x / long).atan().sin_cos(), (self.by.y / long).atan().sin_cos());
        let (x, z) = (x * cos - sin, x * sin + cos);
        let (y, z) = (y * flat - z * dip, y * dip + z * flat);
        (pos2(self.size.x / 2. + long * x / z, self.size.y / 2. + long * y / z), scale / z)
    }
}

/// How long the tip of his finger takes to be believed, and how far back it was still right when
/// the finger closes to a pinch (milliseconds).
const TIP: f32 = 60.;
const BACK: u64 = 130;
/// So far from the roots of his fingers to the tip of the first one is the place that says best
/// where Sir points: on three films of him the tip alone was a tenth farther off, and trembled
/// more, and the roots alone a third.
const REACHES: f32 = 0.7;

/// Where his finger is and where his eyes are: how far to the side and how far down from the
/// middle of what the camera sees, in centimetres. His right is right, as in a mirror.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Posture {
    finger: Vec2,
    head: Option<Vec2>,
    /// How far his finger is from the edges of the picture, to the left as he sees it, to the
    /// right, up and down, in lengths of his hand as the picture has it.
    free: [f32; 4],
}

impl Posture {
    pub fn finger(&self) -> Vec2 {
        self.finger
    }
}

/// So near to them it is still found and read as one that points, nine times out of ten. (The
/// palm hangs below it.)
const FREE: [f32; 4] = [0.15, 0.15, 0.1, 0.45];

/// His finger, look after look. Where it points stays while it closes to a pinch: that bends the
/// tip away from what it points at.
#[derive(Default)]
pub struct Finger {
    /// Where he sits, by his eyes.
    eyes: Option<Eyes>,
    /// How many points of the picture a centimetre is at his hand.
    near: Option<f32>,
    /// Where the fingers' roots were in the last look, and how many looks there were.
    roots: Option<Pos2>,
    looks: u32,
    /// From the roots towards the tip of the finger: of late, and as it counts now.
    tips: Vec<(u64, Vec2)>,
    tip: Vec2,
    seen: u64,
    pub closing: bool,
    /// The last look (centimetres): where the roots of his fingers are, where the finger is
    /// read, and where it counts.
    last: [Vec2; 3],
    pub foresight: Foresight,
}

impl Finger {
    pub fn new(foresight: Foresight) -> Self {
        Self { foresight, ..Self::default() }
    }

    /// `eyes`: as the last look found them. `size`: how large the picture is.
    pub fn look(&mut self, now: u64, hand: &Hand, eyes: Option<Eyes>, size: Vec2, turn: Turn) -> Posture {
        let dt = now.saturating_sub(self.seen) as f32;
        if dt > 1000. {
            *self = Self { eyes: self.eyes, foresight: std::mem::take(&mut self.foresight), ..Self::default() };
        }
        let slow = |time: f32| 1. - (-dt / time).exp();
        self.seen = now;
        // (He nods, or his hand is read a little larger: a pointer that rests stays where it is.
        // Where he sits and how near his hand is count anew while the hand is on its way, faster
        // than it trembles, and at first it is the mean of all looks.)
        let roots = hand.roots();
        let went = self.roots.replace(roots).map_or(0., |before| (roots - before).length() / hand.long());
        self.looks += 1;
        let first = if self.looks <= 20 { 1. / self.looks as f32 } else { 0. };
        let by = first.max(1. - (-(went - dt * 0.0006).max(0.) / 3.).exp());
        if let Some(eyes) = eyes {
            let before = self.eyes.unwrap_or(eyes);
            self.eyes = Some(Eyes { at: before.at + (eyes.at - before.at) * by, scale: before.scale + (eyes.scale - before.scale) * by });
        }
        // (One that comes straight at the camera is hardly on its way in the picture, but it grows
        // by more than it is ever read wrong.)
        let near = hand.scale.max(1.);
        let before = self.near.unwrap_or(near);
        let grown = ((near / before).ln().abs() - 0.2).max(0.);
        self.near = Some(before + (near - before) * by.max(1. - (-dt * 0.01 * grown).exp()));
        let to = (hand.points[8] - roots) * REACHES;
        // (Not by how near the thumb is: beside a finger that points at the camera it always is, and
        // the pointer stood still in every fifth look.)
        let closing = hand.touches() > 0.5;
        if closing && !self.closing {
            self.tip = self.tips.iter().rev().find(|(at, _)| now - at >= BACK).or(self.tips.first()).map_or(to, |(_, tip)| *tip);
        } else if self.tips.is_empty() {
            self.tip = to;
        } else if !closing {
            self.tip += (to - self.tip) * slow(TIP);
        }
        self.closing = closing;
        self.tips.retain(|(at, _)| now - at <= 400);
        self.tips.push((now, to));
        let stands = self.stands(roots + self.tip, size, turn);
        self.last = [self.stands(roots, size, turn).finger, self.stands(roots + to, size, turn).finger, stands.finger];
        stands
    }

    /// Where the whole of his hand is held: as high as the middle of the palm, for an open hand's
    /// fingers go up and one that points lies flat; across, at the first finger, as when it points.
    pub fn whole(&self, hand: &Hand, size: Vec2, turn: Turn) -> Posture {
        self.stands(pos2(hand.points[5].x, (hand.roots().y + hand.points[0].y) / 2.), size, turn)
    }

    /// How far his finger is in the picture of `now` from where it counts, and how far on it goes
    /// until the pointer gets there, so many milliseconds later (centimetres).
    pub fn goes(&mut self, now: u64, late: f32) -> [Vec2; 2] {
        let [roots, reads, counts] = self.last.map(|at| at / PALM);
        let [is, goes] = self.foresight.step(now, roots, reads - roots, self.closing.then_some(counts - roots), late);
        [(is - counts) * PALM, goes * PALM]
    }

    /// Where a finger is that stands there in the picture.
    fn stands(&self, finger: Pos2, size: Vec2, turn: Turn) -> Posture {
        let from_the_middle = |at: Pos2, scale: f32| {
            let (at, scale) = turn.back(at, scale);
            vec2(size.x / 2. - at.x, at.y - size.y / 2.) / scale
        };
        let near = self.near.unwrap_or(1.);
        let free = [size.x - finger.x, finger.x, finger.y, size.y - finger.y].map(|far| far / (near * PALM));
        Posture { finger: from_the_middle(finger, near), head: self.eyes.map(|eyes| from_the_middle(eyes.at, eyes.scale)), free }
    }

    /// Where it can be at all, for the camera sees no hand beyond its picture: at the left and
    /// upper edge of it as he sees them, and at the right and lower one. `free`: `Posture`.
    fn ends(&self, free: [f32; 4], size: Vec2, turn: Turn) -> [Posture; 2] {
        let hand = PALM * self.near.unwrap_or(1.);
        let [left, right, up, down] = std::array::from_fn(|i| (free[i] * hand).min([size.x, size.y][i / 2] * 0.3));
        [pos2(size.x - left, up), pos2(right, size.y - down)].map(|at| self.stands(at, size, turn))
    }

    /// What the pointer makes of the part of the room the camera sees his hand in.
    pub fn reach(&self, map: &Map, main: &Monitor, size: Vec2, turn: Turn) -> Reach {
        map.reach(main, self.ends(map.free, size, turn))
    }
}

/// Something he pointed at: where his finger was (`Map::line`), and what stood there: which
/// screen, and which part of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Pair {
    line: [f32; 2],
    on: String,
    at: [f32; 2],
    /// From a click, not from a ring.
    #[serde(default)]
    learnt: bool,
}

/// What he knows of where Sir points.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Aim {
    pairs: Vec<Pair>,
    /// Where his eyes were at the rings, and how near to the edges of the picture his hand was
    /// seen there (`Posture::free`).
    head: Option<[f32; 2]>,
    free: [f32; 4],
    /// The camera was moved: his lines count as if they went by so much farther (centimetres).
    #[serde(default)]
    moved: [f32; 2],
    /// The day he was shown it.
    #[serde(default)]
    pub day: String,
    /// The last clicks lay so far off.
    #[serde(skip)]
    late: Vec<Vec2>,
}

/// What the pointer makes of the part of the room the camera sees. On the main screen it goes
/// where he points. Right before the lens his hand is seen in a small part of the room: what he
/// can point at from there is stretched to all of that screen. While the hand stands at an edge
/// of the picture the pointer runs on, to the screens out there, and it is back with the finger
/// once it stands on the main screen again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// The main screen, and the part of it he can point at as he was shown it.
    main: Rect,
    sees: Rect,
    /// To the left, to the right, up and down from the middle of the main screen: how far the
    /// finger gets, how many times as far the last one goes, and how far the pointer has run on
    /// (0 to 1).
    gets: [f32; 4],
    all: [f32; 4],
    run: [f32; 4],
    at: u64,
    /// The screen the pointer is on.
    stands: Option<Rect>,
}

impl Reach {
    const ONE: Rect = Rect { min: Pos2::ZERO, max: pos2(1., 1.) };
    pub const NONE: Self = Self { main: Self::ONE, sees: Self::ONE, gets: [1.; 4], all: [1.; 4], run: [0.; 4], at: 0, stands: None };
    /// So long the pointer takes from the edge of the main screen to that of the last one, and
    /// back (ms).
    const RUNS: f32 = 900.;
    const COMES: f32 = 300.;

    /// How far to the left of the middle of the main screen the edges of `rect` are, to the
    /// right, up and down.
    fn edges(&self, rect: Rect) -> [f32; 4] {
        let from = self.main.center();
        [from.x - rect.left(), rect.right() - from.x, from.y - rect.top(), rect.bottom() - from.y]
    }

    /// Which two ways that is, and how far.
    fn sides(way: Vec2) -> [(usize, f32); 2] {
        [(usize::from(way.x > 0.), way.x.abs()), (2 + usize::from(way.y > 0.), way.y.abs())]
    }

    /// How much farther than he was shown the pointer goes.
    pub fn times(&self) -> Vec2 {
        self.main.size() / self.sees.size()
    }

    fn straight(&self, at: Pos2) -> Pos2 {
        self.main.min + (at - self.sees.min) * self.times()
    }

    fn on(&self, at: Vec2) -> Vec2 {
        let from = self.main.center();
        let way = self.straight(at.to_pos2()) - from;
        let [x, y] = Self::sides(way).map(|(i, _)| 1. + (self.all[i] - 1.) * self.run[i]);
        from.to_vec2() + way * vec2(x, y)
    }

    /// The place he was shown for one the pointer stands at. None: it has run on to there.
    pub fn back(&self, at: Vec2) -> Option<Vec2> {
        let shown = self.sees.min + (at.to_pos2() - self.main.min) / self.times();
        Self::sides(at.to_pos2() - self.main.center()).iter().all(|(i, _)| self.run[*i] < 0.02).then_some(shown.to_vec2())
    }

    /// The finger is at `at`, by what he was shown.
    pub fn follow(&mut self, now: u64, new: Self, at: Vec2) {
        let gone = now.saturating_sub(self.at);
        let (gone, run, stands) = if gone > 1000 || new.main != self.main { (0, new.run, None) } else { (gone, self.run, self.stands) };
        *self = Self { run, at: now, stands, ..new };
        // The pointer runs on where the main screen ends and the finger can go no farther, and
        // comes back once it stands on the main screen again: there it is where he points. (Up
        // and down only beside the main screen: nothing stands above it or below.)
        let (gone, from, edge) = (gone as f32, self.main.center(), self.main.size() / 2.);
        let stands = self.on(at) - from.to_vec2();
        let beside = stands.x.abs() > edge.x - 4.;
        for (i, way) in Self::sides(self.straight(at.to_pos2()) - from) {
            let out = beside && (i < 2 || stands.y.abs() > edge.y - 4.);
            let by = if !out { -gone / Self::COMES } else if way > self.gets[i] { gone / Self::RUNS } else { 0. };
            self.run[i] = (self.run[i] + by).clamp(0., 1.);
            // (The way opposite is none any more.)
            self.run[i ^ 1] = 0.;
        }
    }
}

/// Clicks he remembers, and how near to one another two of them are the same place.
const CLICKS: usize = 40;
const SAME: f32 = 220.;

fn rect(monitor: &Monitor) -> Rect {
    let [l, t, r, b] = monitor.rect.map(|v| v as f32);
    Rect::from_min_max(pos2(l, t), pos2(r, b))
}

impl Aim {
    /// How many rings and how many clicks he goes by.
    pub fn knows(&self) -> (usize, usize) {
        let learnt = self.pairs.iter().filter(|pair| pair.learnt).count();
        (self.pairs.len() - learnt, learnt)
    }

    /// The way from a line to the desktop. None: he was not shown enough of these screens.
    pub fn map(&self, screens: &[Monitor]) -> Option<Map> {
        let known = self.pairs.iter().filter_map(|pair| {
            let screen = rect(screens.iter().find(|m| m.name == pair.on)?);
            Some(Known { line: Vec2::from(pair.line), to: screen.min.to_vec2() + Vec2::from(pair.at) * screen.size(), screen, weight: if pair.learnt { 0.3 } else { 1. } })
        });
        let main = rect(crate::monitors::primary(screens)?);
        let usual = main.width() / 60.;
        let map = Map::fit(&known.collect::<Vec<_>>(), main, usual)?;
        // (`Map::line`)
        let leans = (1. - usual / map.main.far()).clamp(0., 0.6);
        Some(Map { head: self.head.map(Vec2::from), leans, free: self.free, screens: screens.iter().map(rect).collect(), moved: Vec2::from(self.moved), ..map })
    }

    /// How far from `to` he reads a finger that points along `line`.
    pub fn off(&self, line: Vec2, to: Vec2, screens: &[Monitor]) -> Option<f32> {
        Some((to - self.map(screens)?.free(line)).length())
    }

    /// Sir pointed along `line` and then clicked at `to`. Whether he knows something new.
    pub fn learn(&mut self, line: Vec2, to: Vec2, screens: &[Monitor]) -> bool {
        let Some(map) = self.map(screens) else { return false };
        let Some((screen, on)) = screens.iter().map(|m| (rect(m), &m.name)).find(|(r, _)| r.contains(to.to_pos2())) else { return false };
        let off = to - map.free(line);
        // Twice in a row as far off, and the same way: the camera stands somewhere else now.
        self.late.push(off);
        if let [.., before, last] = self.late[..] {
            if before.length().min(last.length()) > 160. && (before - last).length() < 0.4 * before.length().max(last.length()) {
                let by = map.way(line + map.moved).back((before + last) * 0.5);
                self.moved = [self.moved[0] + by.x, self.moved[1] + by.y];
                self.late.clear();
                return true;
            }
        }
        if self.late.len() > 4 {
            self.late.remove(0);
        }
        // (Far off once: he meant something else by then.)
        if off.length() > screen.width().min(screen.height()) * 0.25 {
            return false;
        }
        let part = (to - screen.min.to_vec2()) / screen.size();
        // (As the camera would have seen it before it was moved.)
        let line = line + Vec2::from(self.moved);
        let near = self.pairs.iter().enumerate().filter(|(_, pair)| pair.learnt && pair.on == *on).map(|(i, pair)| (i, ((Vec2::from(pair.at) - part) * screen.size()).length())).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = near.filter(|(_, far)| *far < SAME) {
            // The same place as once before: something between the two, and the later one last.
            let mut pair = self.pairs.remove(i);
            (pair.line, pair.at) = ([(pair.line[0] + line.x) / 2., (pair.line[1] + line.y) / 2.], [(pair.at[0] + part.x) / 2., (pair.at[1] + part.y) / 2.]);
            self.pairs.push(pair);
        } else {
            if self.knows().1 >= CLICKS {
                let oldest = self.pairs.iter().position(|pair| pair.learnt).unwrap_or(0);
                self.pairs.remove(oldest);
            }
            self.pairs.push(Pair { line: line.into(), on: on.clone(), at: part.into(), learnt: true });
        }
        true
    }
}

/// Squares of the picture across and down (`vision::squares`).
pub const WIDE: usize = 64;
pub const HIGH: usize = 36;

/// The room behind him, as far as it says which way the camera looks: of the squares of the
/// picture, which of two neighbours is the lighter one. (Light that comes and goes changes little
/// about that, and no picture can be made of it.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View(Vec<i8>);

impl View {
    /// `outline`: the brightness of the squares. `people`: where someone stands, in parts of the
    /// picture.
    pub fn of(outline: &[u8], people: &[Rect]) -> Option<Self> {
        if outline.len() != WIDE * HIGH {
            return None;
        }
        let empty = |x: usize, y: usize| !people.iter().any(|r| r.contains(pos2((x as f32 + 0.5) / WIDE as f32, (y as f32 + 0.5) / HIGH as f32)));
        // (In the evening the squares differ by less.)
        let bright = outline.iter().map(|v| usize::from(*v)).sum::<usize>() / outline.len();
        let least = (bright / 20).clamp(2, 5) as i16;
        let mut signs = Vec::with_capacity(WIDE * HIGH * 2);
        for i in 0..WIDE * HIGH {
            let (x, y) = (i % WIDE, i / WIDE);
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                let beside = nx < WIDE && ny < HIGH && empty(x, y) && empty(nx, ny);
                let more = if beside { i16::from(outline[ny * WIDE + nx]) - i16::from(outline[i]) } else { 0 };
                signs.push(if more.abs() < least { 0 } else { more.signum() as i8 });
            }
        }
        // (A dark room says nothing.)
        (signs.iter().filter(|sign| **sign != 0).count() > 240).then_some(Self(signs))
    }

    /// How far the room stands off in `now`, in parts of the picture. None: it is another view.
    pub fn moved(&self, now: &Self) -> Option<Vec2> {
        const FAR: [i32; 2] = [18, 12];
        let like = |dx: i32, dy: i32| {
            let (mut both, mut here, mut there) = (0i32, 0i32, 0i32);
            for y in 0..HIGH as i32 {
                for x in 0..WIDE as i32 {
                    let (nx, ny) = (x + dx, y + dy);
                    if !(0..WIDE as i32).contains(&nx) || !(0..HIGH as i32).contains(&ny) {
                        continue;
                    }
                    let (i, j) = ((y * WIDE as i32 + x) as usize * 2, (ny * WIDE as i32 + nx) as usize * 2);
                    for k in 0..2 {
                        let (a, b) = (i32::from(self.0[i + k]), i32::from(now.0[j + k]));
                        (both, here, there) = (both + a * b, here + a * a, there + b * b);
                    }
                }
            }
            // (Of what little overlaps, a few squares alike are no likeness.)
            if here.min(there) < 160 { 0. } else { both as f32 / ((here * there) as f32).sqrt() }
        };
        let all: Vec<(f32, i32, i32)> = (-FAR[1]..=FAR[1]).flat_map(|y| (-FAR[0]..=FAR[0]).map(move |x| (x, y))).map(|(x, y)| (like(x, y), x, y)).collect();
        let (best, x, y) = *all.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
        // (A shelf or a blind looks much the same a little further on: then nothing is sure.)
        let rival = all.iter().filter(|(_, rx, ry)| (rx - x).abs() > 3 || (ry - y).abs() > 3).map(|(like, ..)| *like).fold(0., f32::max);
        if best < 0.3 || rival > best - 0.1 {
            return None;
        }
        // Between two squares: where the likeness on both sides has its peak.
        let peak = |before: f32, after: f32| ((before - after) / (2. * (before + after - 2. * best)).min(-1e-3)).clamp(-0.5, 0.5);
        let by = vec2(x as f32 + peak(like(x - 1, y), like(x + 1, y)), y as f32 + peak(like(x, y - 1), like(x, y + 1)));
        Some(by / vec2(WIDE as f32, HIGH as f32))
    }
}

struct Known {
    line: Vec2,
    to: Vec2,
    /// The screen that is on.
    screen: Rect,
    weight: f32,
}

/// The straight way from a line to one of the screens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Way {
    /// The place on the desktop: `x` per centimetre to the right, `y` per centimetre down, and
    /// where a line to the camera itself ends.
    x: Vec2,
    y: Vec2,
    from: Vec2,
    /// The lines he pointed along at this screen lie between these two.
    low: Vec2,
    high: Vec2,
    /// How far off he was at the places he was shown, as a rule.
    misses: f32,
}

impl Way {
    /// The least squares, leaning a little on what is `usual` for the two ways.
    fn fit(known: &[&Known], [right, down]: [Vec2; 2]) -> Self {
        const LEANS: f32 = 20.;
        let mut way = Self { low: Vec2::splat(f32::INFINITY), high: Vec2::splat(f32::NEG_INFINITY), ..Self::default() };
        for k in known {
            (way.low, way.high) = (way.low.min(k.line), way.high.max(k.line));
        }
        let mut weights: Vec<f32> = known.iter().map(|k| k.weight).collect();
        // (Three times: one that lies far off the others counts less in the next.)
        for _ in 0..3 {
            let all: f32 = weights.iter().sum();
            let mean = |of: &dyn Fn(&Known) -> Vec2| known.iter().zip(&weights).fold(Vec2::ZERO, |sum, (k, w)| sum + of(k) * *w) / all;
            let (line, to) = (mean(&|k| k.line), mean(&|k| k.to));
            let (mut xx, mut xy, mut yy) = (LEANS, 0., LEANS);
            let (mut x, mut y) = (right * LEANS, down * LEANS);
            for (k, w) in known.iter().zip(&weights) {
                let (l, t) = (k.line - line, k.to - to);
                (xx, xy, yy) = (xx + w * l.x * l.x, xy + w * l.x * l.y, yy + w * l.y * l.y);
                (x, y) = (x + t * l.x * *w, y + t * l.y * *w);
            }
            let det = xx * yy - xy * xy;
            (way.x, way.y) = ((x * yy - y * xy) / det, (y * xx - x * xy) / det);
            way.from = to - way.x * line.x - way.y * line.y;
            for (k, w) in known.iter().zip(&mut weights) {
                *w = k.weight * (250. / (k.to - way.to(k.line)).length().max(1.)).min(1.);
            }
        }
        let mut off: Vec<f32> = known.iter().map(|k| (k.to - way.to(k.line)).length()).collect();
        off.sort_unstable_by(f32::total_cmp);
        way.misses = off.get(off.len() / 2).copied().unwrap_or(0.);
        way
    }

    fn to(&self, line: Vec2) -> Vec2 {
        self.from + self.x * line.x + self.y * line.y
    }

    /// How far on the desktop a line goes for each centimetre, about.
    fn far(&self) -> f32 {
        (self.x.length() * self.y.length()).sqrt()
    }

    /// How far a line is beside those he pointed along at this screen (squared).
    fn beside(&self, line: Vec2) -> f32 {
        (self.low - line).max(line - self.high).max(Vec2::ZERO).length_sq()
    }

    /// The line that goes so far on the desktop.
    fn back(&self, by: Vec2) -> Vec2 {
        let det = self.x.x * self.y.y - self.y.x * self.x.y;
        if det.abs() < 1e-3 { Vec2::ZERO } else { vec2(by.x * self.y.y - by.y * self.y.x, by.y * self.x.x - by.x * self.x.y) / det }
    }
}

/// Takes a line to a place on the desktop. Each screen has a way of its own there: one at the
/// side is turned towards Sir, and a little way of his finger goes far on it.
#[derive(Clone, Debug, Default)]
pub struct Map {
    main: Way,
    beside: Vec<Way>,
    /// Where his eyes were when he was shown it, and how much of their way since then counts.
    head: Option<Vec2>,
    leans: f32,
    /// `Aim::free`
    free: [f32; 4],
    /// `Aim::moved`
    moved: Vec2,
    screens: Vec<Rect>,
}

/// From one screen to the next the one way goes over into the other within this (centimetres).
const SEAM: f32 = 5.;

impl Map {
    /// `usual`: points of the main screen a centimetre of his finger is, as a rule.
    fn fit(known: &[Known], main: Rect, usual: f32) -> Option<Self> {
        if known.len() < 4 {
            return None;
        }
        let (on, beside): (Vec<&Known>, Vec<&Known>) = known.iter().partition(|k| main.contains(k.to.to_pos2()));
        // (All together say little of any one screen, and enough for what it was not shown.)
        let usual = [vec2(usual, 0.), vec2(0., usual)];
        let all = Way::fit(&known.iter().collect::<Vec<_>>(), usual);
        let mut screens: Vec<(Rect, Vec<&Known>)> = Vec::new();
        for k in beside {
            match screens.iter_mut().find(|(screen, _)| *screen == k.screen) {
                Some((_, known)) => known.push(k),
                None => screens.push((k.screen, vec![k])),
            }
        }
        let main = if on.len() < 3 { all } else { Way::fit(&on, usual) };
        let beside: Vec<Way> = screens.iter().map(|(_, known)| Way::fit(known, [all.x, all.y])).collect();
        let sound = beside.iter().chain([&main]).all(|way| way.x.is_finite() && way.y.is_finite() && way.from.is_finite());
        sound.then(|| Self { main, beside, ..Self::default() })
    }

    /// How far a line goes for each centimetre on the screen it ends at, about.
    pub fn far(&self, line: Vec2) -> f32 {
        self.way(line + self.moved).far()
    }

    fn ways(&self) -> impl Iterator<Item = &Way> {
        self.beside.iter().chain([&self.main])
    }

    /// The way of the screen a line ends at, or of the one it ends nearest to.
    fn way(&self, line: Vec2) -> &Way {
        self.ways().min_by(|a, b| a.beside(line).total_cmp(&b.beside(line))).unwrap_or(&self.main)
    }

    /// The line he points along. One man holds his finger before the thing he means: it points
    /// there wherever his head is. Another looks at the thing over it: his finger goes a shorter
    /// way than the screen is wide, and where he looks from counts by as much as that is shorter.
    pub fn line(&self, stands: Posture) -> Vec2 {
        stands.finger - stands.head.zip(self.head).map_or(Vec2::ZERO, |(now, then)| (now - then) * self.leans)
    }

    pub fn free(&self, line: Vec2) -> Vec2 {
        let line = line + self.moved;
        let least = self.way(line).beside(line);
        let (sum, all) = self.ways().fold((Vec2::ZERO, 0.), |(sum, all), way| {
            let near = ((least - way.beside(line)) / (SEAM * SEAM)).exp();
            (sum + way.to(line) * near, all + near)
        });
        sum / all
    }

    /// Where on the screens the line ends, or the place on them nearest to it.
    pub fn at(&self, line: Vec2, reach: &mut Reach) -> Vec2 {
        self.within(reach.on(self.free(line)), &mut reach.stands)
    }

    /// `ends`: as far as the camera sees his finger to the left and up, and to the right and down.
    fn reach(&self, main: &Monitor, ends: [Posture; 2]) -> Reach {
        let (main, all) = (rect(main), self.screens.iter().fold(Rect::NOTHING, |all, screen| all.union(*screen)));
        let (middle, [first, last]) = (self.main.back(main.center().to_vec2() - self.main.from) - self.moved, ends.map(|end| self.line(end)));
        let (x, y) = (|x: f32| self.free(vec2(x, middle.y)).x, |y: f32| self.free(vec2(middle.x, y)).y);
        // (He is at the edge a little before the camera loses his hand.)
        let sees = Rect::from_min_max(pos2(x(first.x), y(first.y)), pos2(x(last.x), y(last.y)));
        let sees = sees.shrink2(main.size() * 0.03);
        // (An eighth of the screen at the least: a finger that goes any farther with it hits
        // nothing.)
        let least = main.size() / 8.;
        let min = main.min.max(sees.min).min(sees.max - least);
        let reach = Reach { main, sees: Rect::from_min_max(min, main.max.min(sees.max).max(min + least)), ..Reach::NONE };
        let (gets, needs) = (reach.edges(Rect::from_min_max(reach.straight(sees.min), reach.straight(sees.max))), reach.edges(all));
        Reach { gets, all: std::array::from_fn(|i| (needs[i] / gets[i].max(1.)).clamp(1., 5.)), ..reach }
    }

    /// The same place, or the one on a screen nearest to it. The pointer stays on the screen it
    /// `stands` on until another one is clearly nearer: a finger below them all would throw it to
    /// and fro.
    fn within(&self, at: Vec2, stands: &mut Option<Rect>) -> Vec2 {
        let on = |screen: &Rect| screen.shrink(1.).clamp(at.to_pos2()).to_vec2();
        let far = |screen: &Rect| (on(screen) - at).length() * if *stands == Some(*screen) { 0.75 } else { 1. };
        let nearest = self.screens.iter().min_by(|a, b| far(a).total_cmp(&far(b))).copied();
        *stands = nearest;
        nearest.map_or(at, |screen| on(&screen))
    }
}

/// How long he points at a ring until it closes (the first one waits until he has found it), how
/// steadily (centimetres: an arm in the air stands no stiller), and how long a ring waits for
/// him: the first one, each after it, and one where the camera sees no hand of his.
const HOLDS: [u64; 2] = [1200, 650];
const STEADY: f32 = 1.4;
const WAITS: [u64; 2] = [30_000, 12_000];
const UNSEEN: u64 = 6_000;

/// Sir shows him where his screens are: he points at one ring after the other.
pub struct Rings {
    rings: Vec<(String, [f32; 2])>,
    /// Which one stands there, how many in a row were left out before it, and when a hand was
    /// there last.
    next: usize,
    missed: usize,
    hand: u64,
    known: Vec<Pair>,
    /// Where he was at each that closed.
    stood: Vec<Posture>,
    /// Where the finger was of late, while it points.
    late: Vec<(u64, Vec2)>,
    /// The last ring went then, and where the finger was when one closed.
    last: (u64, Option<Vec2>),
    /// While this one stands there: the looks with a hand, those with a finger that points, and
    /// how often it did not stay.
    looks: [u32; 3],
}

/// What became of a look at him while he shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    Goes,
    /// A ring closed.
    Closed,
    /// That was the last one.
    Done,
    /// He pointed at too few.
    GaveUp,
}

impl Rings {
    /// The main screen first, then the others: their corners. (The lower ones first: a hand held
    /// so that the camera sees it there is seen at the others too.) In its middle he finds out how
    /// it goes, and points at that again at the end.
    pub fn new(now: u64, screens: &[Monitor]) -> Self {
        let mut order: Vec<&Monitor> = screens.iter().collect();
        order.sort_by_key(|m| !m.primary);
        let rings = order.into_iter().flat_map(|m| {
            let (corners, middle) = ([[0.12, 0.93], [0.88, 0.93], [0.88, 0.14], [0.12, 0.14]], m.primary.then_some([0.5, 0.5]));
            middle.into_iter().chain(corners).chain(middle).map(|at| (m.name.clone(), at))
        });
        Self { rings: rings.collect(), next: 0, missed: 0, hand: now, known: Vec::new(), stood: Vec::new(), late: Vec::new(), last: (now, None), looks: [0; 3] }
    }

    /// The ring he is to point at: its screen, the part of it, and how far it has closed (0 to 1).
    pub fn ring(&self) -> Option<(&str, [f32; 2], f32)> {
        let (on, at) = self.rings.get(self.next)?;
        let held = self.late.last().zip(self.late.first()).map_or(0, |(last, first)| last.0 - first.0);
        Some((on, *at, (held as f32 / self.holds() as f32).min(1.)))
    }

    fn holds(&self) -> u64 {
        HOLDS[usize::from(self.next > 0)]
    }

    /// How many rings are done, and of how many.
    pub fn count(&self) -> (usize, usize) {
        (self.next, self.rings.len())
    }

    /// How many he was not shown: the camera saw no finger there.
    pub fn left_out(&self) -> usize {
        self.next - self.stood.len()
    }

    /// What became of this ring, for the log: in numbers, so that it can be told why one that he
    /// points at does not close.
    fn told(&mut self, closed: bool) {
        let [here, points, moved] = std::mem::take(&mut self.looks);
        let line = self.known.last().filter(|_| closed).map_or(String::new(), |pair| format!(" at {:.1?} cm", pair.line));
        tracing::info!("[camera] Ring {} of {} {}{line}: a hand in {here} pictures, a finger that points in {points}, {moved} times it did not stay", self.next + 1, self.rings.len(), if closed { "closed" } else { "left out" });
    }

    /// The next ring, or the end: after the last one, and when he left four in a row out.
    fn on(&mut self, now: u64, shown: Shown) -> Shown {
        self.told(shown == Shown::Closed);
        self.next += 1;
        self.late.clear();
        self.last.0 = now;
        match (self.next == self.rings.len() || self.missed >= 4, self.known.len() >= 4) {
            (false, _) => shown,
            (true, true) => Shown::Done,
            (true, false) => Shown::GaveUp,
        }
    }

    /// `stands`: where his finger is, while he points. `here`: a hand of his is in the picture.
    pub fn look(&mut self, now: u64, stands: Option<Posture>, here: bool) -> Shown {
        if here {
            self.hand = now;
        }
        self.looks[0] += u32::from(here);
        self.looks[1] += u32::from(stands.is_some());
        // (The camera may not see his finger there: it goes on with the next.)
        let unseen = self.next > 0 && now.saturating_sub(self.last.0.max(self.hand)) > UNSEEN;
        if unseen || now.saturating_sub(self.last.0) > WAITS[usize::from(self.next > 0)] {
            self.missed += 1;
            if self.next > 0 {
                return self.on(now, Shown::Goes);
            }
            self.told(false);
            return Shown::GaveUp;
        }
        let Some(stands) = stands else {
            // (Three bad looks are none.)
            if self.late.last().is_some_and(|(at, _)| now - at > 200) {
                self.late.clear();
            }
            return Shown::Goes;
        };
        // From where he is now back to where he was not there yet.
        let line = stands.finger;
        self.late.push((now, line));
        let from = self.late.iter().rposition(|(_, at)| (*at - line).length() > STEADY).map_or(0, |i| i + 1);
        self.looks[2] += u32::from(from > 0 && self.late.len() >= 8);
        self.late.drain(..from);
        // (He has not left the ring before this one.)
        if now.saturating_sub(self.last.0) < 350 || self.last.1.is_some_and(|last| (last - line).length() < STEADY) {
            self.late.clear();
        }
        let Some((on, at)) = self.rings.get(self.next).filter(|_| self.late.len() >= 8 && now - self.late[0].0 >= self.holds()) else { return Shown::Goes };
        let middle = |of: fn(&Vec2) -> f32| {
            let mut v: Vec<f32> = self.late.iter().skip(self.late.len() / 3).map(|(_, line)| of(line)).collect();
            v.sort_unstable_by(f32::total_cmp);
            v[v.len() / 2]
        };
        let line = vec2(middle(|v| v.x), middle(|v| v.y));
        self.known.retain(|pair| (&pair.on, pair.at) != (on, *at));
        self.known.push(Pair { line: line.into(), on: on.clone(), at: *at, learnt: false });
        self.stood.push(stands);
        self.last.1 = Some(line);
        self.missed = 0;
        self.on(now, Shown::Closed)
    }

    /// What he was shown. None: it does not fit together (he pointed somewhere else).
    pub fn aim(self, screens: &[Monitor]) -> Option<Aim> {
        let heads: Vec<Vec2> = self.stood.iter().filter_map(|stands| stands.head).collect();
        let head = (!heads.is_empty()).then(|| (heads.iter().fold(Vec2::ZERO, |sum, head| sum + *head) / heads.len() as f32).into());
        let free = self.stood.iter().fold(FREE, |free, stands| std::array::from_fn(|i| free[i].min(stands.free[i]).max(0.)));
        let aim = Aim { pairs: self.known, head, free, day: chrono::Local::now().format("%Y-%m-%d").to_string(), ..Aim::default() };
        let main = aim.map(screens)?.main;
        // (On his own screens he was 60 and 150 points off, and his finger went the way the rings did.)
        let along = main.x.x > 0. && main.y.y > 0.;
        (along && main.misses < rect(crate::monitors::primary(screens)?).width() * 0.15).then_some(aim)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::hands::Sign, *};

    const SIZE: Vec2 = vec2(1280., 720.);

    fn held(finger: Vec2) -> Posture {
        Posture { finger, head: None, free: FREE }
    }

    /// A desk: the camera at the origin, the screens in its plane or turned towards Sir, his eyes
    /// and an arm that points at things. Centimetres: x to his right, y down, z towards him.
    struct Desk {
        eyes: [f32; 3],
        reach: f32,
        /// He holds his finger before the thing. If not, he looks at the thing over it.
        before: bool,
        /// How the camera is turned: to the side, and down.
        turned: [f32; 2],
        /// Where it stands.
        camera: [f32; 3],
        seed: u32,
        /// How far a point of the picture lies off, at the most.
        noise: f32,
        /// What he knows of how it was turned.
        known: Turn,
    }

    /// Three screens, as Sir's: a tall one at the left, the main one, one at the right.
    fn screens() -> Vec<Monitor> {
        let screen = |index, name: &str, rect: [i32; 4], primary| Monitor { index, name: name.into(), rect, work: rect, primary };
        vec![screen(1, "MAIN", [1080, 240, 3640, 1680], true), screen(2, "LEFT", [0, 0, 1080, 1920], false), screen(3, "RIGHT", [3640, 240, 6200, 1680], false)]
    }

    /// A place on the desktop as a place on the desk. The outer screens are turned by 25 degrees.
    fn there(at: Vec2) -> [f32; 3] {
        let cm = |px: f32| px / 42.7;
        let (sin, cos) = 25f32.to_radians().sin_cos();
        let y = cm(at.y - 240.) + 1.;
        if at.x < 1080. {
            [-30. - cm(1080. - at.x) * cos, y, cm(1080. - at.x) * sin]
        } else if at.x > 3640. {
            [30. + cm(at.x - 3640.) * cos, y, cm(at.x - 3640.) * sin]
        } else {
            [cm(at.x - 2360.), y, 0.]
        }
    }

    impl Desk {
        fn new() -> Self {
            Self { eyes: [4., 16., 72.], reach: 38., before: false, turned: [0., 0.18], camera: [0.; 3], seed: 7, noise: 1., known: Turn::default() }
        }

        fn shakes(&mut self) -> f32 {
            self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((self.seed >> 8) as f32 / (1 << 24) as f32 - 0.5) * 2. * self.noise
        }

        /// A point of the desk in the picture (1280 by 720, 80 degrees wide), and its scale there.
        fn seen(&mut self, p: [f32; 3]) -> (Pos2, f32) {
            let [x, y, z]: [f32; 3] = std::array::from_fn(|k| p[k] - self.camera[k]);
            let (sin, cos) = self.turned[0].sin_cos();
            let (x, z) = (x * cos - z * sin, x * sin + z * cos);
            let (sin, cos) = self.turned[1].sin_cos();
            let (y, z) = (y * cos - z * sin, y * sin + z * cos);
            let f = 760.;
            // (The picture is no mirror: his right is on its left.)
            (pos2(640. - f * x / z + self.shakes(), 360. + f * y / z + self.shakes()), f / z)
        }

        /// How far the room stands off in the picture, since the camera looked as `before`.
        fn turn(&self, before: &Desk) -> Turn {
            let wall = |desk: &Desk| Desk { noise: 0., ..*desk }.seen([20., -30., 300.]).0;
            Turn { by: wall(self) - wall(before), size: SIZE }
        }

        /// Where he sees Sir's finger when it points at a place of the desktop.
        fn points(&mut self, at: Vec2) -> Posture {
            let to = there(at);
            let way: [f32; 3] = std::array::from_fn(|k| to[k] - self.eyes[k]);
            let long = way.iter().map(|v| v * v).sum::<f32>().sqrt();
            let finger = if self.before { [to[0] * 0.9 + 3., to[1] * 0.9 + 4., self.eyes[2] - self.reach] } else { std::array::from_fn(|k| self.eyes[k] + way[k] / long * self.reach) };
            let [(at, scale), (finger, near)] = [self.eyes, finger].map(|p| self.seen(p));
            // (How large his hand is he reads a little wrong, and goes by it while it stays.)
            let near = near * (1. + (at.x * 0.37 + at.y * 0.91).sin() * 0.03);
            Finger { eyes: Some(Eyes { at, scale }), near: Some(near), ..Finger::default() }.stands(finger, SIZE, self.known)
        }

        fn line(&mut self, aim: &Aim, at: Vec2) -> Vec2 {
            aim.map(&screens()).unwrap().line(self.points(at))
        }

        fn shows(&mut self) -> Aim {
            let screens = screens();
            let mut rings = Rings::new(0, &screens);
            let mut now = 0;
            loop {
                let (on, part, _) = rings.ring().expect("a ring is left");
                let screen = rect(screens.iter().find(|m| m.name == on).unwrap());
                let at = screen.min.to_vec2() + Vec2::from(part) * screen.size();
                now += 33;
                match rings.look(now, Some(self.points(at)), true) {
                    Shown::Done => return rings.aim(&screens).expect("it fits together"),
                    Shown::GaveUp => panic!("he gave up after {:?}", rings.count()),
                    _ => {}
                }
            }
        }

        /// How far off he is over the first `n` of the screens (1: the main one): as a rule, and at
        /// the worst.
        fn misses(&mut self, aim: &Aim, n: usize) -> (f32, f32) {
            let map = aim.map(&screens()).unwrap();
            let mut off: Vec<f32> = Vec::new();
            for screen in &screens()[..n] {
                for i in 0..81 {
                    let at = rect(screen).lerp_inside(vec2((i % 9) as f32 / 8., (i / 9) as f32 / 8.)).to_vec2();
                    off.push((map.at(map.line(self.points(at)), &mut Reach::NONE.clone()) - at).length());
                }
            }
            off.sort_unstable_by(f32::total_cmp);
            (off[off.len() / 2], off[off.len() * 95 / 100])
        }
    }

    #[test]
    fn after_the_rings_he_knows_where_sir_points_on_every_screen() {
        let mut desk = Desk::new();
        let aim = desk.shows();
        assert_eq!(aim.knows(), (13, 0));
        for (n, most, worst) in [(1, 45., 90.), (3, 65., 230.)] {
            let off = desk.misses(&aim, n);
            assert!(off.0 < most && off.1 < worst, "{n}: {off:?}");
        }
        // It is kept and read again.
        let kept: Aim = serde_json::from_value(serde_json::json!(aim)).unwrap();
        assert_eq!(kept, aim);
        // One screen less, or other ones: he says nothing about what he was not shown.
        assert!(aim.map(&screens()[..1]).is_some());
        assert!(aim.map(&[Monitor { name: "NEW".into(), ..screens()[0].clone() }]).is_none());
        assert!(Aim::default().map(&screens()).is_none());
    }

    #[test]
    fn a_camera_that_is_knocked_or_a_chair_that_is_moved_changes_little() {
        let mut desk = Desk::new();
        let aim = desk.shows();
        // Turned by eight degrees to the side and four down: everything stands elsewhere in the
        // picture. His finger points about where it did, even before he looks at the room.
        desk.turned = [0.14, 0.25];
        let before = desk.misses(&aim, 1);
        println!("knocked {before:.0?}");
        assert!(before.0 < 150. && before.1 < 450., "{before:?}");
        desk.known = desk.turn(&Desk::new());
        let (usual, worst) = desk.misses(&aim, 1);
        println!("turned back {usual:.0} {worst:.0}");
        assert!(usual < 100. && worst < 230., "turned: {usual} {worst}");
        // He sits a hand's breadth further to the left, and further back.
        desk = Desk { eyes: [-6., 18., 80.], ..Desk::new() };
        let (usual, worst) = desk.misses(&aim, 1);
        println!("another chair {usual:.0} {worst:.0}");
        assert!(usual < 130. && worst < 330., "another place: {usual} {worst}");
    }

    /// One man looks at the thing over his finger, another holds his finger before it. And his
    /// hand is nearer to the camera than it was when he was shown the rings, or farther off.
    #[test]
    fn a_hand_that_comes_nearer_to_the_camera_points_where_it_did() {
        for (before, reach, [most, worst]) in [(false, 38., [60., 130.]), (true, 38., [30., 70.]), (true, 28., [110., 150.]), (true, 48., [110., 150.])] {
            let mut desk = Desk { before, ..Desk::new() };
            let aim = desk.shows();
            desk.reach = reach;
            let off = desk.misses(&aim, 1);
            println!("on the main screen, before it: {before}, {reach} cm from his eyes: {off:.0?}");
            assert!(off.0 < most && off.1 < worst, "{before}, {reach}: {off:?}");
        }
    }

    #[test]
    fn a_hand_that_comes_straight_at_the_camera_is_seen_to() {
        // (The root of its finger stays where it was in the picture.)
        let palm = |scale: f32| {
            let flat = |i: usize| match i {
                0 => Vec2::ZERO,
                1 => vec2(2.3, 2.2),
                9 => vec2(0., 9.5),
                13 => vec2(-1.5, 8.6),
                17 => vec2(-2.8, 7.),
                _ => vec2(1.7, 9.7 + (i as f32 - 5.) * 1.5),
            };
            Hand::read(std::array::from_fn(|i| pos2(600., 300.) + (flat(i) - flat(5)) * vec2(1., -1.) * scale), &std::array::from_fn(|i| [flat(i).x / 100., flat(i).y / 100., 0.]), true, SIZE)
        };
        let (mut finger, mut now) = (Finger::default(), 0);
        let mut looks = |scale: f32| {
            for _ in 0..30 {
                now += 33;
                finger.look(now, &palm(scale), None, SIZE, Turn::default());
            }
            finger.near.unwrap()
        };
        assert!((looks(6.) - 6.).abs() < 0.3);
        // Read a little larger it is still the same hand, and the pointer rests.
        assert!((looks(6.9) - 6.).abs() < 0.3);
        let near = looks(18.);
        assert!((14. ..19.).contains(&near), "{near}");
    }

    #[test]
    fn the_room_behind_him_says_how_the_camera_was_turned() {
        // A room as a few light and dark things, `off` by so many squares, by another light.
        let room = |off: Vec2, light: f32, seed: u32| -> Vec<u8> {
            let mut seed = seed;
            let mut grain = || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as f32 / 256. * 3.
            };
            let things: Vec<(Vec2, Vec2, f32)> = (0..26).map(|i| (vec2((i * 47 % 97) as f32 - 16., (i * 31 % 53) as f32 - 8.), vec2((3 + i * 7 % 13) as f32, (3 + i * 5 % 11) as f32), if i % 3 == 0 { -45. } else { 50. })).collect();
            let covers = |at: f32, from: f32, to: f32| (to.min(at + 1.) - from.max(at)).max(0.);
            (0..WIDE * HIGH)
                .map(|i| {
                    let at = vec2((i % WIDE) as f32, (i / WIDE) as f32) - off;
                    let sum: f32 = things.iter().map(|(place, size, bright)| bright * covers(at.x, place.x, place.x + size.x) * covers(at.y, place.y, place.y + size.y)).sum();
                    ((90. + sum) * light + grain()).clamp(0., 255.) as u8
                })
                .collect()
        };
        let him = [Rect::from_min_max(pos2(0.35, 0.3), pos2(0.65, 1.))];
        let shown = View::of(&room(Vec2::ZERO, 1., 1), &him).unwrap();
        let squares = |now: Vec<u8>, people: &[Rect]| Some(shown.moved(&View::of(&now, people)?)? * vec2(WIDE as f32, HIGH as f32));
        for off in [vec2(0., 0.), vec2(6., 2.), vec2(-5.5, 4.), vec2(12., -6.)] {
            // (He sits a little elsewhere, and the lamp is on now.)
            let now = squares(room(off, 1.35, 2), &[him[0].translate(vec2(0.08, 0.02))]).unwrap();
            assert!((now - off).length() < 0.6, "{off:?} {now:?}");
        }
        // Another room is another view, and a dark one is none.
        assert_eq!(squares((0..WIDE * HIGH).map(|i| (i * 7919 % 251) as u8).collect(), &[]), None);
        assert!(View::of(&[12; WIDE * HIGH], &[]).is_none() && View::of(&[], &[]).is_none());
    }

    #[test]
    fn a_camera_that_stands_elsewhere_is_found_out_by_two_clicks() {
        let mut desk = Desk::new();
        let mut aim = desk.shows();
        desk.camera = [22., 3., 0.];
        assert!(desk.misses(&aim, 3).0 > 500.);
        let screens = screens();
        // He points at something, sees the pointer land beside it, brings it there and clicks.
        for at in [vec2(2000., 800.), vec2(2900., 1100.)] {
            let line = desk.line(&aim, at);
            aim.learn(line, at, &screens);
        }
        let (usual, worst) = desk.misses(&aim, 3);
        assert!(usual < 150. && worst < 350., "{usual} {worst}");
        // What he learns after that lies right as well.
        for i in 0..60 {
            let at = vec2(200. + 97. * i as f32, 400. + (i * 331 % 1100) as f32);
            let line = desk.line(&aim, at);
            aim.learn(line, at, &screens);
        }
        let (better, worst) = desk.misses(&aim, 3);
        assert!(better < 140. && worst < 270., "{better} {worst}");
        assert!(aim.knows().1 > 10 && aim.knows().1 <= CLICKS);
    }

    #[test]
    fn a_round_of_target_practice_makes_him_read_the_finger_better() {
        // The camera was knocked since the rings, and he sits elsewhere: he shoots at 24 targets
        // all over the main screen.
        let mut desk = Desk::new();
        let mut aim = desk.shows();
        desk = Desk { eyes: [-8., 19., 82.], camera: [6., 1., 0.], turned: [0.05, 0.2], ..desk };
        let screens = screens();
        let main = rect(crate::monitors::primary(&screens).unwrap());
        let targets: Vec<Vec2> = (0..24).map(|i| main.lerp_inside(vec2((i % 6) as f32 + 0.5, (i * 7 % 24 / 6) as f32 + 0.5) / vec2(6., 4.)).to_vec2()).collect();
        let read = |desk: &mut Desk, aim: &Aim| targets.iter().map(|at| aim.off(desk.line(aim, *at), *at, &screens).unwrap()).sum::<f32>() / 24.;
        let before = read(&mut desk, &aim);
        for at in &targets {
            let line = desk.line(&aim, *at);
            aim.learn(line, *at, &screens);
        }
        let after = read(&mut desk, &aim);
        println!("a finger read {before:.0} points off, after a round {after:.0}");
        assert!(after < 0.6 * before && after < 90., "{before} {after}");
    }

    #[test]
    fn one_click_far_from_where_he_pointed_teaches_nothing() {
        let mut desk = Desk::new();
        let mut aim = desk.shows();
        let line = desk.line(&aim, vec2(2000., 800.));
        assert!(!aim.learn(line, vec2(3500., 1500.), &screens()));
        assert!(!aim.learn(line, vec2(-50., 800.), &screens()));
        assert_eq!(aim.knows(), (13, 0));
        assert!(aim.learn(line, vec2(2060., 830.), &screens()));
        assert_eq!(aim.knows(), (13, 1));
    }

    #[test]
    fn a_ring_closes_only_for_a_finger_that_stays_and_left_the_last_one() {
        let screens = screens();
        let mut rings = Rings::new(0, &screens);
        // (His three screens have thirteen places, and the middle he is shown twice.)
        assert_eq!(rings.count(), (0, 14));
        assert_eq!(rings.ring().map(|(on, at, _)| (on.to_string(), at)), Some(("MAIN".into(), [0.5, 0.5])));
        // On its way, it closes nothing.
        let mut now = 0;
        for i in 0..60 {
            now += 33;
            assert_eq!(rings.look(now, Some(held(vec2(i as f32, 0.))), true), Shown::Goes);
        }
        let mut stays = |rings: &mut Rings, at: Vec2| {
            (0..60).any(|_| {
                now += 33;
                rings.look(now, Some(held(at)), true) == Shown::Closed
            })
        };
        assert!(stays(&mut rings, vec2(90., 10.)));
        // Still there: that is no answer to the second ring.
        assert!(!stays(&mut rings, vec2(90.5, 10.5)));
        assert!(stays(&mut rings, vec2(70., 0.)));
        assert_eq!(rings.count(), (2, 14));
        // Nobody points: he goes on to the next ring, and after four he gives up. What little he
        // was shown is no use.
        assert_eq!([1000, 13_000, 26_000, 39_000].map(|later| rings.look(now + later, None, true)), [Shown::Goes; 4]);
        assert_eq!((rings.count(), rings.left_out()), ((5, 14), 3));
        assert_eq!(rings.look(now + 52_000, None, true), Shown::GaveUp);
        assert!(rings.aim(&screens).is_none());
        // Nobody there at all: the first ring waits longer, and is the only one.
        let mut rings = Rings::new(0, &screens);
        assert_eq!([29_000, 31_000].map(|now| rings.look(now, None, false)), [Shown::Goes, Shown::GaveUp]);
        // His hand is out of the picture at one: that ring does not wait as long.
        let mut rings = Rings::new(0, &screens);
        let mut now = 0;
        while rings.next == 0 {
            now += 33;
            rings.look(now, Some(held(vec2(5., 5.))), true);
        }
        assert_eq!([5000, 7000].map(|later| (rings.look(now + later, None, false), rings.next)), [(Shown::Goes, 1), (Shown::Goes, 2)]);
    }

    #[test]
    fn the_finger_gets_to_every_edge_though_the_camera_does_not_see_that_far() {
        // He points with wide ways, low before his chest: at the outer screens his hand is
        // beyond the edge of the picture, and at their lower edge below it.
        let (screens, size) = (screens(), SIZE);
        let eyes = Eyes { at: pos2(640., 170.), scale: 10. };
        let finger = |at: Vec2| pos2(640. - (at.x - 2360.) * 0.4, 330. + (at.y - 240.) * 0.22);
        let hand = Finger { eyes: Some(eyes), near: Some(9.), ..Finger::default() };
        let stands = |at: Pos2| hand.stands(at, size, Turn::default());
        let seen = |at: Pos2| Rect::from_min_size(Pos2::ZERO, size).shrink(60.).contains(at);
        let mut rings = Rings::new(0, &screens);
        let mut now = 0;
        loop {
            now += 33;
            let (on, at) = rings.ring().map(|(on, at, _)| (on.to_string(), at)).expect("a ring is left");
            let screen = rect(screens.iter().find(|m| m.name == on).unwrap());
            let at = finger(screen.min.to_vec2() + Vec2::from(at) * screen.size());
            match rings.look(now, seen(at).then(|| stands(at)), seen(at)) {
                Shown::Goes | Shown::Closed => {}
                shown => break assert_eq!(shown, Shown::Done),
            }
        }
        let aim = rings.aim(&screens).unwrap();
        assert!((5..9).contains(&aim.knows().0), "{:?}", aim.knows());
        let map = aim.map(&screens).unwrap();
        // As he was shown it, the outer screens are out of reach but for a strip.
        let [left, right] = [pos2(1250., 400.), pos2(30., 400.)];
        let free = |at: Pos2| map.free(map.line(stands(at)));
        assert!(free(left).x > 700. && free(right).x < 4300.);
        let main = crate::monitors::primary(&screens).unwrap();
        let new = hand.reach(&map, main, size, Turn::default());
        let mut reach = Reach::NONE;
        let mut now = 5000;
        let mut points = |at: Pos2, looks: usize| {
            for _ in 0..looks {
                now += 33;
                reach.follow(now, new, free(at));
            }
            (map.at(map.line(stands(at)), &mut reach), reach)
        };
        // On the main screen the pointer goes where he points, and just before an edge a little
        // ahead: it gets there though the finger does not.
        for (at, off) in [(vec2(2360., 960.), 60.), (vec2(1700., 500.), 60.), (vec2(3000., 1300.), 60.), (vec2(3300., 1600.), 100.)] {
            let (stands, reach) = points(finger(at), 30);
            assert!((stands - at).length() < off, "{at:?} {stands:?}");
            assert!((reach.on(reach.back(at).unwrap()) - at).length() < 1.);
        }
        assert!(points(pos2(640., 650.), 30).0.y > 1660.);
        // Beside the edge it stays where he points, as long as he likes (a window's X) …
        let (stands, reach) = points(finger(vec2(3600., 300.)), 60);
        assert!((stands - vec2(3600., 300.)).length() < 60. && reach.run == [0.; 4], "{stands:?} {reach:?}");
        // … and at the edge of the picture it runs on, and gets to the last edge within a second …
        let (begins, _) = points(right, 1);
        let (goes, _) = points(right, 14);
        let (ends, reach) = points(right, 20);
        assert!(begins.x < 4400. && (4400. ..5900.).contains(&goes.x) && ends.x > 6150., "{begins:?} {goes:?} {ends:?}");
        // (Nothing is learnt from a click out there.)
        assert_eq!((reach.back(ends), reach.back(vec2(2000., 960.)).is_some()), (None, true));
        // … and stays out there while he aims, until the hand is in the middle again.
        assert!((4400. ..6000.).contains(&points(pos2(200., 400.), 10).0.x));
        assert!((3650. ..4000.).contains(&points(pos2(430., 400.), 30).0.x));
        assert!((points(finger(vec2(2360., 960.)), 12).0 - vec2(2360., 960.)).length() < 60.);
        assert!((points(finger(vec2(3000., 1300.)), 3).0 - vec2(3000., 1300.)).length() < 60.);
        assert!(points(left, 34).0.x < 60.);
        // That screen goes farther up and down than the main one: there too.
        let (low, reach) = points(pos2(1250., 675.), 34);
        assert!(low.y > 1860., "{low:?} {reach:?}");
        assert!(points(finger(vec2(2360., 960.)), 12).1.run == [0.; 4]);
        // His hand comes nearer to the camera, up to a hand's breadth before it: it is seen in a
        // smaller and smaller part of the room, and still gets to every corner of the main screen.
        for near in [12., 16., 22., 30.] {
            let hand = Finger { near: Some(near), eyes: Some(eyes), ..Finger::default() };
            let (new, stands) = (hand.reach(&map, main, size, Turn::default()), |at: Pos2| map.line(hand.stands(at, size, Turn::default())));
            let [side, _, up, down] = FREE.map(|free| near * PALM * free);
            for (x, y, corner) in [(1280. - side, up, vec2(1080., 240.)), (side, up, vec2(3640., 240.)), (1280. - side, 720. - down, vec2(1080., 1680.)), (side, 720. - down, vec2(3640., 1680.))] {
                let mut reach = reach;
                for i in 0..90 {
                    let way = i as f32 / 60.;
                    reach.follow(now + i * 33, new, map.free(stands(pos2(640., 300.).lerp(pos2(x, y), way.min(1.)))));
                }
                let gets = map.at(stands(pos2(x, y)), &mut reach);
                assert!((gets - corner).length() < 60. || !rect(main).contains(gets.to_pos2()), "{near}: {corner:?} {gets:?} {reach:?}");
            }
        }
    }

    #[test]
    fn a_screen_the_camera_does_not_see_him_point_at_is_left_out() {
        let (screens, mut desk) = (screens(), Desk::new());
        let mut rings = Rings::new(0, &screens);
        let mut now = 0;
        let ended = loop {
            now += 33;
            let Some((on, at, _)) = rings.ring().map(|(on, at, held)| (on.to_string(), at, held)) else { panic!("no end") };
            let screen = rect(screens.iter().find(|m| m.name == on).unwrap());
            let stands = (on != "RIGHT").then(|| desk.points(screen.min.to_vec2() + vec2(at[0], at[1]) * screen.size()));
            match rings.look(now, stands, stands.is_some()) {
                Shown::Goes | Shown::Closed => {}
                shown => break shown,
            }
        };
        assert_eq!((ended, now < 60_000), (Shown::Done, true), "{now}");
        // On the others he knows where it is, and there he is not far off.
        let aim = rings.aim(&screens).unwrap();
        assert_eq!(aim.knows(), (9, 0));
        let (usual, _) = desk.misses(&aim, 3);
        assert!(usual < 150., "{usual}");
    }

    fn hand(tip: Vec2, sign: Sign) -> Hand {
        let mut points = [pos2(600., 400.); 21];
        points[8] = points[5] + tip;
        Hand { points, says: sign.certain(), scale: 16., ..Hand::default() }
    }

    #[test]
    fn the_pointer_stays_where_it_was_while_the_finger_closes_to_a_pinch() {
        let eyes = Some(Eyes { at: pos2(640., 200.), scale: 10. });
        let mut finger = Finger::default();
        let mut at = Vec2::ZERO;
        for i in 0..20 {
            at = finger.look(1000 + i * 33, &hand(vec2(-10., -60.), Sign::Point), eyes, SIZE, Turn::default()).finger;
        }
        let before = at;
        // The finger bends to the thumb within a tenth of a second.
        for (i, (tip, sign)) in [(vec2(-8., -45.), Sign::Point), (vec2(0., -20.), Sign::Point), (vec2(5., -10.), Sign::Pinch), (vec2(5., -10.), Sign::Pinch)].into_iter().enumerate() {
            at = finger.look(1660 + i as u64 * 33, &hand(tip, sign), eyes, SIZE, Turn::default()).finger;
        }
        assert!((at - before).length() < 0.8, "{before:?} {at:?}");
        assert!(finger.closing);
        // One that only points elsewhere is followed at once.
        let mut finger = Finger::default();
        for i in 0..20 {
            at = finger.look(1000 + i * 33, &hand(vec2(-10., -60.), Sign::Point), eyes, SIZE, Turn::default()).finger;
        }
        // (The thumb beside it is none: it always is beside a finger that points at the camera.)
        for i in 0..6 {
            at = finger.look(1660 + i * 33, &Hand { gap: 0.05, ..hand(vec2(40., -40.), Sign::Point) }, eyes, SIZE, Turn::default()).finger;
        }
        assert!((at - before).length() > 2., "{before:?} {at:?}");
        assert!(!finger.closing);
        // He needs no face for it.
        assert_eq!(Finger::default().look(1000, &hand(vec2(0., -60.), Sign::Point), None, SIZE, Turn::default()).head, None);
    }

    /// (He nods to the music, or looks aside, and holds his finger still.)
    #[test]
    fn a_head_that_moves_takes_no_resting_pointer_along() {
        let hand = |x: f32| {
            let mut hand = hand(vec2(-10., -60.), Sign::Point);
            hand.points.iter_mut().for_each(|p| p.x += x);
            (hand.points[0].y, hand.points[17].x) = (460., hand.points[5].x + 40.);
            hand
        };
        let (mut finger, mut now) = (Finger::default(), 1000);
        let mut look = |x: f32, eyes: Pos2| {
            now += 33;
            finger.look(now, &hand(x), Some(Eyes { at: eyes, scale: 10. }), SIZE, Turn::default())
        };
        let before = (0..20).map(|_| look(0., pos2(640., 200.))).last().unwrap();
        for i in 0..60 {
            let at = look((i as f32 * 1.7).sin(), pos2(640. + 20. * (i as f32 * 0.4).sin(), 200. + 15. * (i as f32 * 0.3).cos()));
            assert!((at.head.unwrap() - before.head.unwrap()).length() < 0.7, "{before:?} {at:?}");
        }
        // Once the hand goes far on its way, it counts where he sits by now.
        let after = (0..90).map(|i| look(-20. * i as f32, pos2(700., 200.))).last().unwrap();
        assert!((after.finger - before.finger - vec2(89. * 20. / 16., 0.)).length() < 1. && (after.head.unwrap() - vec2(-6., -16.)).length() < 0.5, "{before:?} {after:?}");
    }

    #[test]
    fn a_ring_closes_for_an_arm_that_trembles_and_not_for_one_on_its_way() {
        let (mut rings, mut now) = (Rings::new(0, &screens()), 0);
        for i in 0..90 {
            now += 33;
            assert_eq!(rings.look(now, Some(held(vec2(i as f32 * 1.5, 0.))), true), Shown::Goes);
        }
        // (A centimetre there and back.)
        let mut closes = |at: Vec2| (0..90).find(|i| {
            now += 33;
            rings.look(now, Some(held(at + vec2((*i as f32 * 1.7).sin(), (*i as f32 * 2.3).cos()) * 0.5)), true) == Shown::Closed
        });
        // The first one waits until he has found it.
        assert!(closes(vec2(200., 0.)).is_some_and(|looks| (35..42).contains(&looks)));
        assert!(closes(vec2(200., 60.)).is_some_and(|looks| (28..36).contains(&looks)));
        // He has not gone on to the next.
        assert_eq!(closes(vec2(201., 61.)), None);
    }

    #[test]
    fn a_face_turned_aside_is_no_smaller() {
        let face = |turn: f32| [pos2(-3.15 * turn, 0.), pos2(3.15 * turn, 0.), pos2(0., 4.), pos2(-2.5 * turn, 6.8), pos2(2.5 * turn, 6.8)].map(|p| (p.to_vec2() * 9. + vec2(500., 300.)).to_pos2());
        let straight = Eyes::of(&face(1.)).unwrap();
        assert!((straight.scale - 9.).abs() < 0.1);
        assert!((Eyes::of(&face(0.6)).unwrap().scale - 9.).abs() < 0.1);
        assert!(Eyes::of(&[Pos2::ZERO; 5]).is_none());
        assert!(Eyes::of(&[]).is_none());
    }
}
