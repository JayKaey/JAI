//! Where Sir points. The line from his eyes over his finger meets his screens somewhere. A camera
//! that stands at them sees both, and how large each of the two is tells how near it is: so a
//! picture says by itself how far from the camera that line ends (`line`). Which place on his
//! screens that is, Sir shows him once with a few rings (`Rings`), and every click after it
//! teaches him a little more (`Aim::learn`). A camera that is knocked shows the room behind him
//! elsewhere in its picture: by that he knows how it was turned, and goes on as before (`View`).
use super::hands::Hand;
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
const BACK: u64 = 110;

/// His finger, look after look: the line it points along. It stays while the finger closes to a
/// pinch: that bends the tip away from what it points at.
#[derive(Default)]
pub struct Finger {
    eyes: Option<Eyes>,
    /// How much larger a centimetre is at his hand than at his head: slowly followed, for it says
    /// how near the hand is, and one picture says that badly.
    near: Option<f32>,
    /// From the root of the finger to its tip: of late, and as it counts now.
    tips: Vec<(u64, Vec2)>,
    tip: Vec2,
    gap: f32,
    seen: u64,
    pub closing: bool,
}

impl Finger {
    /// `eyes`: as the last look found them.
    pub fn look(&mut self, now: u64, hand: &Hand, eyes: Option<Eyes>, turn: Turn) -> Option<Vec2> {
        let dt = now.saturating_sub(self.seen) as f32;
        if dt > 1000. {
            *self = Self { eyes: self.eyes, ..Self::default() };
        }
        let slow = |time: f32| 1. - (-dt / time).exp();
        self.seen = now;
        if let Some(eyes) = eyes {
            let before = self.eyes.unwrap_or(eyes);
            // (He turned his head, or came nearer: the pointer does not leap for it.)
            let by = if (eyes.at - before.at).length() > eyes.scale * 12. { 1. } else { slow(500.) };
            self.eyes = Some(Eyes { at: before.at + (eyes.at - before.at) * by, scale: before.scale + (eyes.scale - before.scale) * by });
        }
        let to = hand.points[8] - hand.points[5];
        let gap = hand.gap.min(1.5);
        // (A pinch opens over 0.42. A finger that closes to one is quick.)
        let closing = gap < 0.42 || gap < 0.75 && self.gap - gap > dt * 0.0015;
        if closing && !self.closing {
            self.tip = self.tips.iter().rev().find(|(at, _)| now - at >= BACK).or(self.tips.first()).map_or(to, |(_, tip)| *tip);
        } else if self.tips.is_empty() {
            self.tip = to;
        } else if !closing {
            self.tip += (to - self.tip) * slow(TIP);
        }
        (self.gap, self.closing) = (gap, closing);
        self.tips.retain(|(at, _)| now - at <= 400);
        self.tips.push((now, to));
        let eyes = self.eyes?;
        let (at, scale) = turn.back(eyes.at, eyes.scale);
        let (finger, larger) = turn.back(hand.points[5] + self.tip, hand.scale);
        let nearer = (larger - scale).max(scale * 0.3);
        let near = self.near.get_or_insert(nearer);
        *near += (nearer - *near) * slow(1500.);
        Some(line(Eyes { at, scale }, finger, *near))
    }

    /// The lines he can point along at all, for the camera sees no hand beyond its picture: with
    /// the finger at its left and upper edge as he sees them, and at the right and lower one.
    /// `hand`: how large that is.
    pub fn ends(&self, hand: f32, size: Vec2, turn: Turn) -> Option<[Vec2; 2]> {
        let (eyes, near) = (self.eyes?, self.near?);
        let (at, scale) = turn.back(eyes.at, eyes.scale);
        // (The palm hangs below the finger.)
        let edge = |x: f32, y: f32| line(Eyes { at, scale }, turn.back(pos2(x, y), scale).0, near);
        let side = (hand * 0.8).min(size.x * 0.2);
        Some([edge(size.x - side, hand * 0.3), edge(side, size.y - (hand * 1.2).min(size.y * 0.3))])
    }
}

/// Where the line from his eyes over `finger` ends on the plane the camera stands in, seen from
/// the camera, in centimetres. His right is right, as in a mirror. (With d the way from the
/// camera to a thing, a point of it is f/d points of the picture a centimetre: the line ends at
/// the way between the two in the picture over the difference of those, and f falls out.)
fn line(eyes: Eyes, finger: Pos2, near: f32) -> Vec2 {
    let by = (finger - eyes.at) / near;
    vec2(-by.x, by.y)
}

/// Something he pointed at: the line, and what stood there: which screen, and which part of it.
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
    /// All of it lies so far off since the camera was moved (points of the desktop).
    #[serde(default)]
    shift: [f32; 2],
    /// The day he was shown it.
    #[serde(default)]
    pub day: String,
    /// The last clicks lay so far off.
    #[serde(skip)]
    late: Vec<Vec2>,
}

/// What lies beyond the edge of the camera's picture, where no hand is seen. On the main screen
/// the pointer goes where he points, and no farther than it takes to get to its edges. While the
/// hand stands at an edge of the picture the pointer runs on, to the screens out there, and it
/// is back with the finger once it stands on the main screen again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// The middle of the main screen, and how far its edges are from there.
    from: Vec2,
    edge: Vec2,
    /// To the left, to the right, up and down: how far the finger gets as he was shown it, and
    /// how many times as far the main screen goes, and all of them.
    gets: [f32; 4],
    main: [f32; 4],
    all: [f32; 4],
    /// How far the pointer has run on (0 to 1).
    run: [f32; 4],
    at: u64,
}

impl Reach {
    pub const NONE: Self = Self { from: Vec2::ZERO, edge: Vec2::ZERO, gets: [1.; 4], main: [1.; 4], all: [1.; 4], run: [0.; 4], at: 0 };
    /// So long the pointer takes from the edge of the main screen to that of the last one, and
    /// back (ms).
    const RUNS: f32 = 900.;
    const COMES: f32 = 300.;

    /// Which two ways that is, and how far.
    fn sides(way: Vec2) -> [(usize, f32); 2] {
        [(usize::from(way.x > 0.), way.x.abs()), (2 + usize::from(way.y > 0.), way.y.abs())]
    }

    /// How many times as far the pointer goes on that way. (On the main screen it is the last
    /// bit to the edge that goes farther: about the middle he points as he was shown.)
    fn times(&self, way: Vec2) -> Vec2 {
        let [x, y] = Self::sides(way).map(|(i, far)| {
            let out = (far / self.gets[i]).min(1.);
            1. + (self.main[i] - 1.) * out * out + (self.all[i] - self.main[i]) * self.run[i]
        });
        vec2(x, y)
    }

    fn on(&self, at: Vec2) -> Vec2 {
        self.from + (at - self.from) * self.times(at - self.from)
    }

    /// The place he was shown for one the pointer stands at. None: it has run on to there.
    pub fn back(&self, at: Vec2) -> Option<Vec2> {
        let way = at - self.from;
        // (Half a step at a time: near an edge, where it goes twice as far, whole ones swing.)
        let shown = (0..12).fold(way, |shown, _| (shown + way / self.times(shown)) / 2.);
        Self::sides(way).iter().all(|(i, _)| self.run[*i] < 0.02).then(|| self.from + shown)
    }

    /// The finger is at `at`, by what he was shown. (`new` counts slowly: the pointer does not
    /// move because he sits back.)
    pub fn follow(&mut self, now: u64, new: Self, at: Vec2) {
        let gone = now.saturating_sub(std::mem::replace(&mut self.at, now));
        if gone > 1000 || (new.from, new.edge) != (self.from, self.edge) {
            *self = Self { at: now, ..new };
            return;
        }
        let gone = gone as f32;
        for (old, new) in [(&mut self.gets, new.gets), (&mut self.main, new.main), (&mut self.all, new.all)] {
            old.iter_mut().zip(new).for_each(|(old, new)| *old += (new - *old) * (1. - (-gone / 2500.).exp()));
        }
        // The pointer runs on where the main screen ends and the finger can go no farther, and
        // comes back once it stands on the main screen again: there it is where he points. (Up
        // and down only beside the main screen: nothing stands above it or below.)
        let stands = self.on(at) - self.from;
        let beside = stands.x.abs() > self.edge.x - 4.;
        for (i, way) in Self::sides(at - self.from) {
            let out = beside && (i < 2 || stands.y.abs() > self.edge.y - 4.);
            let by = if !out { -gone / Self::COMES } else if way > self.gets[i] * 0.9 { gone / Self::RUNS } else { 0. };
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

    fn known<'a>(&'a self, screens: &'a [Monitor]) -> impl Iterator<Item = (&'a Pair, Vec2)> {
        self.pairs.iter().filter_map(|pair| {
            let screen = rect(screens.iter().find(|m| m.name == pair.on)?);
            Some((pair, screen.min.to_vec2() + vec2(pair.at[0], pair.at[1]) * screen.size()))
        })
    }

    /// The way from a line to the desktop. None: he was not shown enough of these screens.
    pub fn map(&self, screens: &[Monitor]) -> Option<Map> {
        let known: Vec<Known> = self.known(screens).map(|(pair, to)| Known { line: Vec2::from(pair.line), to, weight: if pair.learnt { 0.3 } else { 1. } }).collect();
        let main = rect(crate::monitors::primary(screens)?);
        let map = Map::fit(&known, main.width() / 60.)?;
        Some(Map { screens: screens.iter().map(rect).collect(), shift: Vec2::from(self.shift), ..map })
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
                let by = (before + last) * 0.5;
                self.shift = [self.shift[0] + by.x, self.shift[1] + by.y];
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
        let line = line + map.back(Vec2::from(self.shift));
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
    weight: f32,
}

/// Takes a line to a place on the desktop: straight on, and a little as the places he knows
/// nearby have it (a screen at the side is turned towards Sir).
#[derive(Clone, Debug, Default)]
pub struct Map {
    /// The place on the desktop: `x` per centimetre to the right, `y` per centimetre down, and
    /// where a line to the camera itself ends.
    x: Vec2,
    y: Vec2,
    from: Vec2,
    /// What he knows: where the straight way has it, how far off that is, and what it weighs.
    off: Vec<(Vec2, Vec2, f32)>,
    shift: Vec2,
    screens: Vec<Rect>,
}

/// Places so near tell of each other (points).
const NEAR: f32 = 700.;

impl Map {
    /// `most`: points a centimetre of the screens has as a rule.
    fn fit(known: &[Known], most: f32) -> Option<Self> {
        if known.len() < 4 {
            return None;
        }
        let mut map = Self::default();
        let mut weights: Vec<f32> = known.iter().map(|k| k.weight).collect();
        // (Three times: one that lies far off the others counts less in the next.)
        for _ in 0..3 {
            let all: f32 = weights.iter().sum();
            let mean = |of: &dyn Fn(&Known) -> Vec2| known.iter().zip(&weights).fold(Vec2::ZERO, |sum, (k, w)| sum + of(k) * *w) / all;
            let (line, to) = (mean(&|k| k.line), mean(&|k| k.to));
            // The least squares, leaning a little on what is usual (10 cm²).
            let (mut xx, mut xy, mut yy) = (10., 0., 10.);
            let (mut right, mut down) = (vec2(most, 0.) * 10., vec2(0., most) * 10.);
            for (k, w) in known.iter().zip(&weights) {
                let (l, t) = (k.line - line, k.to - to);
                (xx, xy, yy) = (xx + w * l.x * l.x, xy + w * l.x * l.y, yy + w * l.y * l.y);
                (right, down) = (right + t * l.x * *w, down + t * l.y * *w);
            }
            let det = xx * yy - xy * xy;
            (map.x, map.y) = ((right * yy - down * xy) / det, (down * xx - right * xy) / det);
            map.from = to - map.x * line.x - map.y * line.y;
            for (k, w) in known.iter().zip(&mut weights) {
                *w = k.weight * (250. / (k.to - map.straight(k.line)).length().max(1.)).min(1.);
            }
        }
        map.off = known.iter().zip(&weights).map(|(k, w)| (map.straight(k.line), k.to - map.straight(k.line), *w)).collect();
        (map.x.is_finite() && map.y.is_finite() && map.from.is_finite()).then_some(map)
    }

    fn straight(&self, line: Vec2) -> Vec2 {
        self.from + self.x * line.x + self.y * line.y
    }

    /// The line that goes so far on the desktop.
    fn back(&self, by: Vec2) -> Vec2 {
        let det = self.x.x * self.y.y - self.y.x * self.x.y;
        if det.abs() < 1e-3 { Vec2::ZERO } else { vec2(by.x * self.y.y - by.y * self.y.x, by.y * self.x.x - by.x * self.x.y) / det }
    }

    pub fn free(&self, line: Vec2) -> Vec2 {
        let at = self.straight(line) + self.shift;
        let (mut off, mut all) = (Vec2::ZERO, 0.1);
        for (there, by, weight) in &self.off {
            let near = weight * (-(*there - at).length_sq() / (2. * NEAR * NEAR)).exp();
            (off, all) = (off + *by * near, all + near);
        }
        at + off / all
    }

    /// Where on the screens the line ends, or the place on them nearest to it.
    pub fn at(&self, line: Vec2, reach: &Reach) -> Vec2 {
        self.within(reach.on(self.free(line)))
    }

    /// How much farther than he was shown the pointer has to go to get to every edge, while the
    /// camera sees the finger between the lines `ends`.
    pub fn reach(&self, main: &Monitor, [first, last]: [Vec2; 2]) -> Reach {
        let (main, all) = (rect(main), self.screens.iter().fold(Rect::NOTHING, |all, screen| all.union(*screen)));
        let (from, edge) = (main.center().to_vec2(), main.size() / 2.);
        let middle = self.back(from - self.from - self.shift);
        let to = |x: f32, y: f32| self.free(vec2(x, y)) - from;
        let gets = [-to(first.x, middle.y).x, to(last.x, middle.y).x, -to(middle.x, first.y).y, to(middle.x, last.y).y].map(|gets| gets.max(1.));
        let times = |edges: Rect, least: [f32; 4], most: f32| -> [f32; 4] {
            let needs = [from.x - edges.left(), edges.right() - from.x, from.y - edges.top(), edges.bottom() - from.y];
            std::array::from_fn(|i| (needs[i] / gets[i]).clamp(least[i], most))
        };
        let main = times(main, [1.; 4], 2.);
        Reach { from, edge, gets, main, all: times(all, main, 5.), ..Reach::NONE }
    }

    /// The same place, or the one on a screen nearest to it.
    pub fn within(&self, at: Vec2) -> Vec2 {
        let on = |screen: &Rect| screen.shrink(1.).clamp(at.to_pos2()).to_vec2();
        self.screens.iter().map(on).min_by(|a, b| (*a - at).length_sq().total_cmp(&(*b - at).length_sq())).unwrap_or(at)
    }

    /// How far off he was at the places he was shown, as a rule.
    fn misses(&self) -> f32 {
        let mut off: Vec<f32> = self.off.iter().map(|(_, off, _)| off.length()).collect();
        off.sort_unstable_by(f32::total_cmp);
        off.get(off.len() / 2).copied().unwrap_or(0.)
    }
}

/// How long he points at a ring until it closes, how steadily (centimetres), and how long a ring
/// waits for him: the first one, each after it, and one where the camera sees no hand of his.
const HOLDS: u64 = 650;
const STEADY: f32 = 2.2;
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
    /// The line of late, while a finger points.
    late: Vec<(u64, Vec2)>,
    /// The last ring went then, and the line one closed with.
    last: (u64, Option<Vec2>),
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
    /// The main screen first: its middle and its corners. Of the others the corners.
    pub fn new(now: u64, screens: &[Monitor]) -> Self {
        let mut order: Vec<&Monitor> = screens.iter().collect();
        order.sort_by_key(|m| !m.primary);
        let rings = order.into_iter().flat_map(|m| {
            let corners = [[0.12, 0.14], [0.88, 0.14], [0.88, 0.86], [0.12, 0.86]];
            m.primary.then_some([0.5, 0.5]).into_iter().chain(corners).map(|at| (m.name.clone(), at))
        });
        Self { rings: rings.collect(), next: 0, missed: 0, hand: now, known: Vec::new(), late: Vec::new(), last: (now, None) }
    }

    /// The ring he is to point at: its screen, the part of it, and how far it has closed (0 to 1).
    pub fn ring(&self) -> Option<(&str, [f32; 2], f32)> {
        let (on, at) = self.rings.get(self.next)?;
        let held = self.late.last().zip(self.late.first()).map_or(0, |(last, first)| last.0 - first.0);
        Some((on, *at, (held as f32 / HOLDS as f32).min(1.)))
    }

    /// How many rings are done, and of how many.
    pub fn count(&self) -> (usize, usize) {
        (self.next, self.rings.len())
    }

    /// How many he was not shown: the camera saw no finger there.
    pub fn left_out(&self) -> usize {
        self.next - self.known.len()
    }

    /// The next ring, or the end: after the last one, and when he left four in a row out.
    fn on(&mut self, now: u64, shown: Shown) -> Shown {
        self.next += 1;
        self.late.clear();
        self.last.0 = now;
        match (self.next == self.rings.len() || self.missed >= 4, self.known.len() >= 4) {
            (false, _) => shown,
            (true, true) => Shown::Done,
            (true, false) => Shown::GaveUp,
        }
    }

    /// `line`: where he points, while he points. `here`: a hand of his is in the picture.
    pub fn look(&mut self, now: u64, line: Option<Vec2>, here: bool) -> Shown {
        if here {
            self.hand = now;
        }
        // (The camera may not see his finger there: it goes on with the next.)
        let unseen = self.next > 0 && now.saturating_sub(self.last.0.max(self.hand)) > UNSEEN;
        if unseen || now.saturating_sub(self.last.0) > WAITS[usize::from(self.next > 0)] {
            self.missed += 1;
            return if self.next == 0 { Shown::GaveUp } else { self.on(now, Shown::Goes) };
        }
        let Some(line) = line else {
            // (One bad look is none.)
            if self.late.last().is_some_and(|(at, _)| now - at > 200) {
                self.late.clear();
            }
            return Shown::Goes;
        };
        // From where he is now back to where he was not there yet.
        self.late.push((now, line));
        let from = self.late.iter().rposition(|(_, at)| (*at - line).length() > STEADY).map_or(0, |i| i + 1);
        self.late.drain(..from);
        // (He has not left the ring before this one.)
        if now.saturating_sub(self.last.0) < 350 || self.last.1.is_some_and(|last| (last - line).length() < STEADY) {
            self.late.clear();
        }
        let Some((on, at)) = self.rings.get(self.next).filter(|_| self.late.len() >= 8 && now - self.late[0].0 >= HOLDS) else { return Shown::Goes };
        let middle = |of: fn(&Vec2) -> f32| {
            let mut v: Vec<f32> = self.late.iter().skip(self.late.len() / 3).map(|(_, line)| of(line)).collect();
            v.sort_unstable_by(f32::total_cmp);
            v[v.len() / 2]
        };
        let line = vec2(middle(|v| v.x), middle(|v| v.y));
        self.known.push(Pair { line: line.into(), on: on.clone(), at: *at, learnt: false });
        self.last.1 = Some(line);
        self.missed = 0;
        self.on(now, Shown::Closed)
    }

    /// What he was shown. None: it does not fit together (he pointed somewhere else).
    pub fn aim(self, screens: &[Monitor]) -> Option<Aim> {
        let aim = Aim { pairs: self.known, day: chrono::Local::now().format("%Y-%m-%d").to_string(), ..Aim::default() };
        let map = aim.map(screens)?;
        let main = rect(crate::monitors::primary(screens)?);
        (map.misses() < main.width() * 0.1).then_some(aim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A desk: the camera at the origin, the screens in its plane or turned towards Sir, his eyes
    /// and an arm that points at things. Centimetres: x to his right, y down, z towards him.
    struct Desk {
        eyes: [f32; 3],
        reach: f32,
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
            Self { eyes: [4., 16., 72.], reach: 38., turned: [0., 0.18], camera: [0.; 3], seed: 7, noise: 1., known: Turn::default() }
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
            Turn { by: wall(self) - wall(before), size: vec2(1280., 720.) }
        }

        /// The line he sees when Sir points at a place of the desktop.
        fn points(&mut self, at: Vec2) -> Vec2 {
            let to = there(at);
            let way: [f32; 3] = std::array::from_fn(|k| to[k] - self.eyes[k]);
            let long = way.iter().map(|v| v * v).sum::<f32>().sqrt();
            let finger = std::array::from_fn(|k| self.eyes[k] + way[k] / long * self.reach);
            let turn = self.known;
            let [(eyes, far), (finger, near)] = [self.eyes, finger].map(|p| {
                let (at, scale) = self.seen(p);
                turn.back(at, scale)
            });
            line(Eyes { at: eyes, scale: far }, finger, near - far)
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

        /// How far off he is over all of the screens: as a rule, and at the worst.
        fn misses(&mut self, aim: &Aim) -> (f32, f32) {
            let map = aim.map(&screens()).unwrap();
            let mut off: Vec<f32> = Vec::new();
            for screen in screens() {
                for i in 0..81 {
                    let at = rect(&screen).lerp_inside(vec2((i % 9) as f32 / 8., (i / 9) as f32 / 8.)).to_vec2();
                    off.push((map.at(self.points(at), &Reach::NONE) - at).length());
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
        let (usual, worst) = desk.misses(&aim);
        assert!(usual < 60. && worst < 170., "{usual} {worst}");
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
        let before = desk.misses(&aim);
        assert!(before.0 < 150. && before.1 < 450., "{before:?}");
        desk.known = desk.turn(&Desk::new());
        let (usual, worst) = desk.misses(&aim);
        assert!(usual < 100. && worst < 230., "turned: {usual} {worst}");
        // He sits a hand's breadth further to the left, and further back.
        desk = Desk { eyes: [-6., 18., 80.], ..Desk::new() };
        let (usual, worst) = desk.misses(&aim);
        assert!(usual < 130. && worst < 330., "another place: {usual} {worst}");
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
        assert!(desk.misses(&aim).0 > 500.);
        let screens = screens();
        // He points at something, sees the pointer land beside it, brings it there and clicks.
        for at in [vec2(2000., 800.), vec2(2900., 1100.)] {
            let line = desk.points(at);
            aim.learn(line, at, &screens);
        }
        let (usual, worst) = desk.misses(&aim);
        assert!(usual < 150. && worst < 350., "{usual} {worst}");
        // What he learns after that lies right as well.
        for i in 0..60 {
            let at = vec2(200. + 97. * i as f32, 400. + (i * 331 % 1100) as f32);
            let line = desk.points(at);
            aim.learn(line, at, &screens);
        }
        let (better, worst) = desk.misses(&aim);
        assert!(better < 130. && worst < 260., "{better} {worst}");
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
        let read = |desk: &mut Desk, aim: &Aim| targets.iter().map(|at| aim.off(desk.points(*at), *at, &screens).unwrap()).sum::<f32>() / 24.;
        let before = read(&mut desk, &aim);
        for at in &targets {
            aim.learn(desk.points(*at), *at, &screens);
        }
        let after = read(&mut desk, &aim);
        println!("a finger read {before:.0} points off, after a round {after:.0}");
        assert!(after < 0.6 * before && after < 90., "{before} {after}");
    }

    #[test]
    fn one_click_far_from_where_he_pointed_teaches_nothing() {
        let mut desk = Desk::new();
        let mut aim = desk.shows();
        let line = desk.points(vec2(2000., 800.));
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
        assert_eq!(rings.count(), (0, 13));
        assert_eq!(rings.ring().map(|(on, at, _)| (on.to_string(), at)), Some(("MAIN".into(), [0.5, 0.5])));
        // On its way, it closes nothing.
        let mut now = 0;
        for i in 0..60 {
            now += 33;
            assert_eq!(rings.look(now, Some(vec2(i as f32, 0.)), true), Shown::Goes);
        }
        let mut stays = |rings: &mut Rings, at: Vec2| {
            (0..60).any(|_| {
                now += 33;
                rings.look(now, Some(at), true) == Shown::Closed
            })
        };
        assert!(stays(&mut rings, vec2(90., 10.)));
        // Still there: that is no answer to the second ring.
        assert!(!stays(&mut rings, vec2(90.5, 10.5)));
        assert!(stays(&mut rings, vec2(70., 0.)));
        assert_eq!(rings.count(), (2, 13));
        // Nobody points: he goes on to the next ring, and after four he gives up. What little he
        // was shown is no use.
        assert_eq!([1000, 13_000, 26_000, 39_000].map(|later| rings.look(now + later, None, true)), [Shown::Goes; 4]);
        assert_eq!((rings.count(), rings.left_out()), ((5, 13), 3));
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
            rings.look(now, Some(vec2(5., 5.)), true);
        }
        assert_eq!([5000, 7000].map(|later| (rings.look(now + later, None, false), rings.next)), [(Shown::Goes, 1), (Shown::Goes, 2)]);
    }

    #[test]
    fn the_finger_gets_to_every_edge_though_the_camera_does_not_see_that_far() {
        // He points with wide ways, low before his chest: at the outer screens his hand is
        // beyond the edge of the picture, and at their lower edge below it.
        let (screens, size) = (screens(), vec2(1280., 720.));
        let eyes = Eyes { at: pos2(640., 170.), scale: 10. };
        let finger = |at: Vec2| pos2(640. - (at.x - 2360.) * 0.4, 330. + (at.y - 240.) * 0.22);
        let seen = |at: Pos2| Rect::from_min_size(Pos2::ZERO, size).shrink(60.).contains(at);
        let mut rings = Rings::new(0, &screens);
        let mut now = 0;
        loop {
            now += 33;
            let (on, at) = rings.ring().map(|(on, at, _)| (on.to_string(), at)).expect("a ring is left");
            let screen = rect(screens.iter().find(|m| m.name == on).unwrap());
            let at = finger(screen.min.to_vec2() + Vec2::from(at) * screen.size());
            match rings.look(now, seen(at).then(|| line(eyes, at, 3.)), seen(at)) {
                Shown::Goes | Shown::Closed => {}
                shown => break assert_eq!(shown, Shown::Done),
            }
        }
        let aim = rings.aim(&screens).unwrap();
        assert!((5..9).contains(&aim.knows().0), "{:?}", aim.knows());
        let map = aim.map(&screens).unwrap();
        // As he was shown it, the outer screens are out of reach but for a strip.
        let [left, right] = [pos2(1210., 400.), pos2(70., 400.)];
        let free = |at: Pos2| map.free(line(eyes, at, 3.));
        assert!(free(left).x > 700. && free(right).x < 4300.);
        let main = crate::monitors::primary(&screens).unwrap();
        let hand = Finger { eyes: Some(eyes), near: Some(3.), ..Finger::default() };
        let new = map.reach(main, hand.ends(85., size, Turn::default()).unwrap());
        let mut reach = Reach::NONE;
        let mut now = 5000;
        let mut points = |at: Pos2, looks: usize| {
            for _ in 0..looks {
                now += 33;
                reach.follow(now, new, free(at));
            }
            (map.at(line(eyes, at, 3.), &reach), reach)
        };
        // On the main screen the pointer goes where he points, and just before an edge a little
        // ahead: it gets there though the finger does not.
        for (at, off) in [(vec2(2360., 960.), 60.), (vec2(1700., 500.), 60.), (vec2(3000., 1300.), 60.), (vec2(3300., 1600.), 100.)] {
            let (stands, reach) = points(finger(at), 30);
            assert!((stands - at).length() < off, "{at:?} {stands:?}");
            assert!((reach.on(reach.back(at).unwrap()) - at).length() < 1.);
        }
        assert!(points(pos2(640., 618.), 30).0.y > 1660.);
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
        assert!((3650. ..4000.).contains(&points(pos2(440., 400.), 30).0.x));
        assert!((points(finger(vec2(2360., 960.)), 12).0 - vec2(2360., 960.)).length() < 60.);
        assert!((points(finger(vec2(3000., 1300.)), 3).0 - vec2(3000., 1300.)).length() < 60.);
        assert!(points(left, 34).0.x < 60.);
        // That screen goes farther up and down than the main one: there too.
        assert!(points(pos2(1210., 622.), 34).0.y > 1860.);
        assert!(points(finger(vec2(2360., 960.)), 12).1.run == [0.; 4]);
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
            let line = (on != "RIGHT").then(|| desk.points(screen.min.to_vec2() + vec2(at[0], at[1]) * screen.size()));
            match rings.look(now, line, line.is_some()) {
                Shown::Goes | Shown::Closed => {}
                shown => break shown,
            }
        };
        assert_eq!((ended, now < 60_000), (Shown::Done, true), "{now}");
        // On the others he knows where it is, and there he is not far off.
        let aim = rings.aim(&screens).unwrap();
        assert_eq!(aim.knows(), (9, 0));
        let (usual, _) = desk.misses(&aim);
        assert!(usual < 150., "{usual}");
    }

    fn hand(tip: Vec2, gap: f32) -> Hand {
        let mut points = [pos2(600., 400.); 21];
        points[8] = points[5] + tip;
        Hand { points, gap, scale: 16., ..Hand::default() }
    }

    #[test]
    fn the_pointer_stays_where_it_was_while_the_finger_closes_to_a_pinch() {
        let eyes = Some(Eyes { at: pos2(640., 200.), scale: 10. });
        let mut finger = Finger::default();
        let mut at = None;
        for i in 0..20 {
            at = finger.look(1000 + i * 33, &hand(vec2(-10., -60.), 0.9), eyes, Turn::default());
        }
        let before = at.unwrap();
        // The finger bends to the thumb within a tenth of a second.
        for (i, (tip, gap)) in [(vec2(-8., -45.), 0.6), (vec2(0., -20.), 0.35), (vec2(5., -10.), 0.1), (vec2(5., -10.), 0.1)].into_iter().enumerate() {
            at = finger.look(1660 + i as u64 * 33, &hand(tip, gap), eyes, Turn::default());
        }
        assert!((at.unwrap() - before).length() < 0.8, "{before:?} {at:?}");
        assert!(finger.closing);
        // One that only points elsewhere is followed at once.
        let mut finger = Finger::default();
        for i in 0..20 {
            at = finger.look(1000 + i * 33, &hand(vec2(-10., -60.), 0.9), eyes, Turn::default());
        }
        for i in 0..6 {
            at = finger.look(1660 + i * 33, &hand(vec2(40., -40.), 0.95), eyes, Turn::default());
        }
        assert!((at.unwrap() - before).length() > 7., "{before:?} {at:?}");
        assert!(!finger.closing);
        // Without his face he cannot tell.
        assert_eq!(Finger::default().look(1000, &hand(vec2(0., -60.), 0.9), None, Turn::default()), None);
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
