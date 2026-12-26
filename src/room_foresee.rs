//! Where Sir's finger is about to be. A picture is old by the time the pointer moves: the camera
//! takes its time, reading the hand takes some more, and the pointer is a moment on its way. So
//! he looks ahead: a small net sees the last ways of the finger and says how far it goes on until
//! the pointer is there. A moment later he sees where it really went, and learns from how far off
//! he was, look after look. So he gets to know how Sir moves. What he learns are numbers of this
//! net, and they stay on this PC. Everything here is measured in lengths of a hand.
use super::gestures::Steady;
use eframe::egui::{vec2, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// So many ways of the finger the net sees, each as a whole and that of the tip alone, and how
/// quick they are, how straight, and how far ahead it is to look.
const WAYS: usize = 10;
const TAKES: usize = 4 * WAYS + 3;
/// Two layers so wide, and the place.
const WIDE: usize = 24;
const LAYERS: [usize; 4] = [0, (TAKES + 1) * WIDE, (TAKES + 1) * WIDE + (WIDE + 1) * WIDE, (TAKES + 1) * WIDE + (WIDE + 1) * (WIDE + 2)];

/// What it knows from the start: how people move their finger on public films (IPN Hand).
static FIRST: &[u8] = include_bytes!("../assets/finger_way.bin");

/// A look at the finger (milliseconds): where the roots of the fingers are, and how far from them
/// the place is that he points with.
#[derive(Clone, Copy, Debug)]
struct Look {
    at: u64,
    roots: Vec2,
    tip: Vec2,
}

/// The last ways as the net sees them: as if the finger always went to the right, and always as
/// far.
#[derive(Clone)]
struct Sight {
    sees: [f32; TAKES],
    turn: Vec2,
    far: f32,
    /// How far it goes from one picture to the next.
    quick: f32,
}

impl Sight {
    fn of(looks: &VecDeque<Look>, ahead: f32) -> Self {
        // (As if the camera sent 30 pictures a second, however many it sends.)
        let ways: [[Vec2; 2]; WAYS] = std::array::from_fn(|i| {
            let Some([a, b]) = looks.len().checked_sub(i + 2).map(|k| [looks[k], looks[k + 1]]) else { return [Vec2::ZERO; 2] };
            let (by, tip) = (33.3 / (b.at - a.at).max(5) as f32, b.tip - a.tip);
            [(b.roots - a.roots + tip) * by, tip * by]
        });
        let mean = |n: usize| ways[..n].iter().fold(Vec2::ZERO, |sum, way| sum + way[0]).length() / n as f32;
        let lately = ways[..6].iter().rev().fold(Vec2::ZERO, |sum, way| sum * 0.75 + way[0]);
        let turn = if lately.length() > 1e-9 { lately.normalized() } else { vec2(1., 0.) };
        let far = (ways.iter().map(|way| way[0].length_sq()).sum::<f32>() / WAYS as f32).sqrt() + 0.002;
        let mut sees = [0.; TAKES];
        for (way, sees) in ways.iter().flatten().zip(sees.chunks_exact_mut(2)) {
            (sees[0], sees[1]) = (way.dot(turn) / far, (way.y * turn.x - way.x * turn.y) / far);
        }
        (sees[TAKES - 3], sees[TAKES - 2], sees[TAKES - 1]) = ((far / 0.03).ln() * 0.5, lately.length() / 4. / far, (ahead - 90.) / 40.);
        Self { sees, turn, far, quick: mean(3).max(mean(6) * 0.8) }
    }

    /// What the net gives, in hands, and back.
    const FAR: f32 = 2.7;
    fn says(&self, [on, aside]: [f32; 2]) -> Vec2 {
        (self.turn * on + vec2(-self.turn.y, self.turn.x) * aside) * self.far * Self::FAR
    }
    fn pulls(&self, by: Vec2) -> [f32; 2] {
        [by.dot(self.turn), by.y * self.turn.x - by.x * self.turn.y].map(|by| by * self.far * Self::FAR)
    }
}

/// One layer: a row of `weights` for each number it gives, one for each it takes and one more.
fn layer<const N: usize, const M: usize>(weights: &[f32], takes: &[f32; N]) -> [f32; M] {
    std::array::from_fn(|i| {
        let row = &weights[i * (N + 1)..][..=N];
        row[N] + row.iter().zip(takes).map(|(weight, takes)| weight * takes).sum::<f32>()
    })
}

/// How its weights and what it took would have to change for it to give `by` more.
fn back<const N: usize, const M: usize>(weights: &[f32], takes: &[f32; N], by: &[f32; M], change: &mut [f32]) -> [f32; N] {
    let mut taken = [0.; N];
    for (by, (row, change)) in by.iter().zip(weights.chunks_exact(N + 1).zip(change.chunks_exact_mut(N + 1))) {
        for i in 0..N {
            change[i] += by * takes[i];
            taken[i] += by * row[i];
        }
        change[N] += by;
    }
    taken
}

/// The net, and what it takes to teach it (Adam).
struct Net {
    weights: Vec<f32>,
    mean: Vec<f32>,
    square: Vec<f32>,
    steps: i32,
}

impl Net {
    fn new(weights: Vec<f32>) -> Self {
        Self { mean: vec![0.; weights.len()], square: vec![0.; weights.len()], weights, steps: 0 }
    }

    fn layers(weights: &[f32], sees: &[f32; TAKES]) -> ([f32; WIDE], [f32; WIDE], [f32; 2]) {
        let part = |i: usize| &weights[LAYERS[i]..LAYERS[i + 1]];
        let first: [f32; WIDE] = layer(part(0), sees).map(f32::tanh);
        let second: [f32; WIDE] = layer(part(1), &first).map(f32::tanh);
        (first, second, layer(part(2), &second))
    }

    /// How far the finger goes on: not quite all of what comes out, for one that stops is run past
    /// otherwise.
    fn says(weights: &[f32], sight: &Sight) -> Vec2 {
        sight.says(Self::layers(weights, &sight.sees).2) * 0.8
    }

    /// How the weights would have to change for the place to be `by` farther on.
    fn on(weights: &[f32], sight: &Sight, (first, second, _): &([f32; WIDE], [f32; WIDE], [f32; 2]), by: Vec2, change: &mut [f32]) {
        let (one, rest) = change.split_at_mut(LAYERS[1]);
        let (two, three) = rest.split_at_mut(LAYERS[2] - LAYERS[1]);
        let by: [f32; WIDE] = back(&weights[LAYERS[2]..], second, &sight.pulls(by), three);
        let by: [f32; WIDE] = std::array::from_fn(|i| by[i] * (1. - second[i] * second[i]));
        let by: [f32; WIDE] = back(&weights[LAYERS[1]..LAYERS[2]], first, &by, two);
        let by: [f32; WIDE] = std::array::from_fn(|i| by[i] * (1. - first[i] * first[i]));
        back(&weights[..LAYERS[1]], &sight.sees, &by, one);
    }

    /// Learns from a few ways, how far off it was in each and by how much more than in the look
    /// before: a pointer that is wrong is bad, one that jumps is worse.
    fn learn<'a>(&mut self, went: impl Iterator<Item = &'a Went>, first: &[f32], rate: f32) {
        let mut change = vec![0f32; self.weights.len()];

        let mut ways = 0;
        for one in went {
            ways += 1;
            // (A quick way is missed by more than a slow one, and one far miss is a bad look.)
            let usual = 0.02 + 0.6 * one.sight.quick;
            let pull = |off: Vec2| off / (usual * usual * (1. + off.length_sq() / (usual * usual)).sqrt());
            let now = Self::layers(&self.weights, &one.sight.sees);
            let off = one.sight.says(now.2) - one.by;
            let mut by = pull(off);
            if let Some((sight, went)) = &one.before {
                let then = Self::layers(&self.weights, &sight.sees);
                let more = pull(off - (sight.says(then.2) - *went)) * CALM;
                by += more;
                Self::on(&self.weights, sight, &then, -more, &mut change);
            }
            Self::on(&self.weights, &one.sight, &now, by, &mut change);
        }
        self.steps += 1;
        let (old, older) = (1. - 0.9f32.powi(self.steps), 1. - 0.999f32.powi(self.steps));
        for (i, change) in change.iter().enumerate() {
            let change = change / ways.max(1) as f32;
            self.mean[i] += (change - self.mean[i]) * 0.1;
            self.square[i] += (change * change - self.square[i]) * 0.001;
            self.weights[i] -= rate * (self.mean[i] / old / ((self.square[i] / older).sqrt() + 1e-8) + 0.0005 * (self.weights[i] - first[i]));
        }
    }
}

/// How much a pointer that jumps counts beside one that is wrong.
const CALM: f32 = 0.7;
/// How much he learns at once, and out of how many ways, the one he has just seen and others.
const RATE: f32 = 0.001;
const AGAIN: usize = 8;
/// So many ways he keeps of each kind: of a finger that rests, a slow one, a quicker one and a
/// quick one (each from so far in a picture). What he does all day does not wear out the rest.
const KEEPS: usize = 500;
const KINDS: [f32; 3] = [0.005, 0.02, 0.066];
/// What came of a look is known so long after it (milliseconds): by the looks on both sides, and
/// once no pinch can turn out to have bent the finger.
const SETTLES: u64 = 150;
/// So long before a pinch is seen the finger bends to it, and so long it takes to be straight
/// again (milliseconds). What is left then goes over into where it is read.
const BENDS: u64 = 130;
const STRAIGHT: u64 = 170;
const OPENS: f32 = 100.;

/// A way that is over: what the net saw, how far the finger went on, and the same of the look
/// before.
struct Went {
    sight: Sight,
    by: Vec2,
    before: Option<(Sight, Vec2)>,
}

/// A look whose end is not known yet: from where, until when, and how far he said it would go.
struct Waits {
    sight: Sight,
    from: Vec2,
    until: u64,
    said: Vec2,
}

/// What he learnt, to go on with the next day: his net, how many ways of a finger that moved he
/// has seen, and how far off he was of late: he, as he was at first, and one who foresees nothing
/// (hands).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Learnt {
    net: Vec<f32>,
    pub ways: u64,
    pub off: [f32; 3],
}

pub struct Foresight {
    net: Net,
    first: Vec<f32>,
    looks: VecDeque<Look>,
    waits: VecDeque<Waits>,
    last: Option<(u64, Sight, Vec2)>,
    kept: [Vec<Went>; 4],
    turn: usize,
    ways: u64,
    off: [f32; 3],
    /// Where the tip counts while the finger is closed to a pinch, when it last was, and how far
    /// that is from where it is read once it is open.
    held: Option<Vec2>,
    closed: u64,
    apart: Vec2,
    /// Where it is while it rests, and how far he has foreseen it to go of late.
    steady: Steady,
    goes: Vec2,
}

impl Default for Foresight {
    fn default() -> Self {
        Self::of(None)
    }
}

impl Foresight {
    /// With what he learnt before, if he did.
    pub fn of(learnt: Option<Learnt>) -> Self {
        let first: Vec<f32> = FIRST.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let sound = |learnt: &Learnt| learnt.net.len() == first.len() && learnt.net.iter().chain(&learnt.off).all(|w| w.is_finite());
        let Learnt { net, ways, off } = learnt.filter(sound).unwrap_or_else(|| Learnt { net: first.clone(), ..Learnt::default() });
        Self { net: Net::new(net), first, looks: VecDeque::new(), waits: VecDeque::new(), last: None, kept: Default::default(), turn: 0, ways, off, held: None, closed: 0, apart: Vec2::ZERO, steady: Steady::default(), goes: Vec2::ZERO }
    }

    /// What there is to keep, once he has seen Sir's finger move for a while.
    pub fn learnt(&self) -> Option<Learnt> {
        (self.ways >= 300).then(|| Learnt { net: self.net.weights.clone(), ways: self.ways, off: self.off })
    }

    /// Where the finger is in the look at `now`, calm where it rests, and how far on it goes
    /// within `ahead` milliseconds. `tip`: how far from the `roots` of the fingers it is read, and
    /// `held`: how far it counts as long as it is closed to a pinch.
    pub fn step(&mut self, now: u64, roots: Vec2, tip: Vec2, held: Option<Vec2>, ahead: f32) -> [Vec2; 2] {
        let gone = self.looks.back().map_or(0, |last| now.saturating_sub(last.at));
        // (It was gone, or this is his other hand.)
        if gone > 250 || self.looks.back().is_some_and(|last| (roots - last.roots).length() > 0.85) {
            (self.looks, self.waits, self.last, self.held, self.apart, self.steady, self.goes) = Default::default();
        }
        // (Nor does it point while it opens.)
        if held.is_some() {
            self.closed = now;
        }
        let held = held.or(self.held.filter(|_| now - self.closed < STRAIGHT));
        match (self.held, held) {
            // (What the finger went on its way to the thumb was no pointing.)
            (None, Some(held)) => {
                self.looks.iter_mut().rev().take_while(|look| now - look.at <= BENDS).for_each(|look| look.tip = held);
                self.steady = Steady::default();
                self.looks.iter().for_each(|look| _ = self.steady.step(look.at, look.roots + look.tip, 1.));
            }
            (Some(was), None) => self.apart = was - tip,
            _ => self.apart *= (-(gone as f32) / OPENS).exp(),
        }
        self.held = held;
        let tip = held.unwrap_or(tip + self.apart);
        self.looks.push_back(Look { at: now, roots, tip });
        self.looks.retain(|look| now - look.at <= 900);
        let (sight, place) = (Sight::of(&self.looks, ahead), roots + tip);
        let said = Net::says(&self.net.weights, &sight);
        self.waits.push_back(Waits { sight, from: place, until: now + ahead as u64, said });
        self.learns(now);
        // (A finger that rests is where it is seen, one on its way where he foresees it. What
        // only trembles is foreseen to go now here, now there.)
        let calm = self.steady.step(now, place, 1.).0;
        self.goes += (said - self.goes) * 0.35;
        let on = ((said.length().min(self.goes.length()) / ahead.max(1.) * 1000. - 0.1) / 0.3).clamp(0., 1.);
        let on = on * on * (3. - 2. * on);
        [calm + (place - calm) * on, said * on]
    }

    /// Where the finger was at that moment, by the looks around it: the nearer ones count more.
    fn was(&self, at: u64) -> Option<Vec2> {
        let (from, to) = (self.looks.front()?.at, self.looks.back()?.at);
        if at < from || at > to {
            return None;
        }
        let wide = ((to - from) as f32 / (self.looks.len() - 1).max(1) as f32 * 2.6).max(110.);
        let (mut m, mut y) = ([0f32; 5], [Vec2::ZERO; 3]);
        for look in &self.looks {
            let x = ((look.at - from) as f32 - (at - from) as f32) / wide;
            let counts = (1. - x.abs().powi(3)).max(0.).powi(3);
            for (i, m) in m.iter_mut().enumerate() {
                *m += counts * x.powi(i as i32);
            }
            for (i, y) in y.iter_mut().enumerate() {
                *y += (look.roots + look.tip) * counts * x.powi(i as i32);
            }
        }
        // (A bend through them all: where it is in the middle.)
        let [a, b, c] = [m[2] * m[4] - m[3] * m[3], m[2] * m[3] - m[1] * m[4], m[1] * m[3] - m[2] * m[2]];
        let all = m[0] * a + m[1] * b + m[2] * c;
        (all > 1e-4).then(|| (y[0] * a + y[1] * b + y[2] * c) / all)
    }

    /// He sees how the looks of a moment ago went on.
    fn learns(&mut self, now: u64) {
        while self.waits.front().is_some_and(|one| one.until + SETTLES <= now) {
            let Some(Waits { sight, from, until, said }) = self.waits.pop_front() else { return };
            let Some(by) = self.was(until).map(|at| at - from).filter(|by| by.length() < 4.) else {
                self.last = None;
                continue;
            };
            let kind = KINDS.iter().filter(|from| sight.quick >= **from).count();
            if kind >= 2 {
                self.ways += 1;
                let off = [said, Net::says(&self.first, &sight), Vec2::ZERO].map(|said| (said - by).length());
                let of = 1. / self.ways.min(900) as f32;
                self.off.iter_mut().zip(off).for_each(|(mean, off)| *mean += (off - *mean) * of);
                // (Worse than at first: what he learnt was wrong, and he begins anew.)
                if self.ways >= 900 && self.off[0] > self.off[1] * 1.1 {
                    (self.net, self.ways) = (Net::new(self.first.clone()), 0);
                }
            }
            let before = self.last.replace((until, sight.clone(), by)).filter(|(then, ..)| until - then < 250).map(|(_, sight, by)| (sight, by));
            let kept = &mut self.kept[kind];
            let went = Went { sight, by, before };
            let at = if kept.len() < KEEPS { kept.len() } else { (self.turn >> 33) % KEEPS };
            if at < kept.len() { kept[at] = went } else { kept.push(went) }
            // (The new one, and others from everything he kept, turn about.)
            let mut some = vec![&self.kept[kind][at]];
            for i in 1..AGAIN {
                self.turn = self.turn.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let kept = &self.kept[(kind + i) % 4];
                some.extend(kept.get((self.turn >> 33) % kept.len().max(1)));
            }
            let all: usize = self.kept.iter().map(Vec::len).sum();
            self.net.learn(some.into_iter(), &self.first, RATE * (all as f32 / 300.).min(1.));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A finger on film: 30 looks a second, that tremble a little.
    struct Film {
        fore: Foresight,
        now: u64,
        seed: u32,
    }

    impl Film {
        fn new() -> Self {
            Self { fore: Foresight::default(), now: 1000, seed: 7 }
        }

        fn shakes(&mut self) -> f32 {
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (self.seed >> 8) as f32 / (1 << 24) as f32 - 0.5
        }

        /// For so many looks the finger is where `at` has it (by the seconds). Returns how far
        /// off he was where the pointer got to, as a mean, and how far he who foresees nothing.
        fn plays(&mut self, looks: usize, at: impl Fn(f32) -> Vec2) -> [f32; 2] {
            let mut off = [0.; 2];
            for _ in 0..looks {
                self.now += 33;
                let (seen, late) = (at(self.now as f32 / 1000.), at((self.now + 90) as f32 / 1000.));
                let seen = seen + vec2(self.shakes(), self.shakes()) * 0.006;
                let [is, goes] = self.fore.step(self.now, seen, vec2(0., -0.5), None, 90.);
                let to = is + goes - vec2(0., -0.5);
                off[0] += (to - late).length() / looks as f32;
                off[1] += (seen - late).length() / looks as f32;
            }
            off
        }
    }

    /// To and fro between two places, as a hand goes: slow, quick, slow, and a rest.
    fn to_and_fro(t: f32) -> Vec2 {
        let part = (t / 0.9).fract() * 1.8;
        let s = part.min(1.);
        let s = s * s * s * (10. - 15. * s + 6. * s * s);
        let on = (t / 0.9) as u32 % 2 == 0;
        vec2(if on { s } else { 1. - s } * 1.5, 0.3 * s * (1. - s))
    }

    #[test]
    fn he_foresees_where_the_finger_goes_and_learns_to_do_it_better() {
        let mut film = Film::new();
        let first = film.plays(300, to_and_fro);
        assert!(first[0] < first[1] * 0.75, "at first he is off by {first:?}");
        film.plays(1200, to_and_fro);
        let then = film.plays(300, to_and_fro);
        assert!(then[0] < first[0] * 0.8 && then[0] < then[1] * 0.5, "a minute later by {then:?}, at first by {first:?}");
        // What he learnt is there the next day, and does as well.
        let learnt: Learnt = serde_json::from_str(&serde_json::to_string(&film.fore.learnt().unwrap()).unwrap()).unwrap();
        assert!(learnt.ways > 300 && learnt.off[0] < learnt.off[1] && learnt.off[1] < learnt.off[2], "{:?}", learnt.off);
        let mut next = Film { fore: Foresight::of(Some(learnt.clone())), ..Film::new() };
        let next = next.plays(300, to_and_fro);
        assert!(next[0] < first[0] * 0.85, "the next day by {next:?}");
        // Something that is no net of his is not taken for one.
        for broken in [Learnt { net: vec![1.; 5], ..learnt.clone() }, Learnt { net: vec![f32::NAN; learnt.net.len()], ..learnt }] {
            let mut film = Film { fore: Foresight::of(Some(broken)), ..Film::new() };
            assert!(film.fore.learnt().is_none() && film.plays(300, to_and_fro) == first);
        }
    }

    /// Whoever learnt nonsense begins anew.
    #[test]
    fn what_makes_him_worse_he_forgets() {
        let mut film = Film::new();
        film.fore.net.weights.iter_mut().for_each(|w| *w *= -1.);
        film.fore.ways = 900;
        film.fore.off = [0.1; 3];
        film.plays(900, to_and_fro);
        assert!(film.fore.ways < 900 && film.fore.off[0] < film.fore.off[1] * 1.1, "{} {:?}", film.fore.ways, film.fore.off);
    }

    #[test]
    fn a_finger_that_rests_stays() {
        let mut film = Film::new();
        let off = film.plays(90, |_| vec2(1., 1.));
        assert!(off[0] < 0.004, "{off:?}");
        // One that stops is not run past by far, and is where it is soon after.
        let stops = |t: f32| vec2((t.min(4.) * 3.).min(12.), 0.);
        while film.now < 4000 {
            film.plays(1, stops);
        }
        let past = film.plays(3, stops)[0];
        let then = (film.plays(5, stops), film.plays(10, stops)).1[0];
        assert!(past < 0.3 && then < 0.02, "past it by {past}, then off by {then}");
    }

    /// The tip bends to the thumb, is held there, and is straight again: the place stays.
    #[test]
    fn a_pinch_takes_the_place_nowhere() {
        let mut fore = Foresight::default();
        let bent = |t: i32| (t.clamp(0, 5) as f32 / 5.) * 0.2;
        let (straight, mut held, mut all) = (vec2(0., -0.6), None, Vec::new());
        for t in 0..60 {
            // (Bends from look 20 on; he sees the pinch at look 24, and that it is over at 44.)
            let tip = straight + vec2(0.05, 1.) * (bent(t - 20) - bent(t - 40));
            held = (24..44).contains(&t).then(|| held.unwrap_or(straight));
            let [is, goes] = fore.step(1000 + 33 * t as u64, vec2(2., 2.), tip, held, 90.);
            all.push(is + goes);
        }
        let place = vec2(2., 1.4);
        let off = |part: std::ops::Range<usize>| all[part].iter().map(|at| (*at - place).length()).fold(0., f32::max);
        assert!(off(0..20) < 0.01 && off(26..60) < 0.02, "{} {}", off(0..20), off(26..60));
    }

    /// Another hand, or the same one a while later, begins anew: nothing flies from the one place
    /// to the other.
    #[test]
    fn a_hand_that_comes_back_elsewhere_is_there() {
        let mut film = Film::new();
        film.plays(60, to_and_fro);
        let there = film.fore.step(film.now + 33, vec2(-6., 3.), Vec2::ZERO, None, 90.);
        assert!((there[0] + there[1] - vec2(-6., 3.)).length() < 0.05, "{there:?}");
        let later = film.fore.step(film.now + 2000, vec2(-6., 2.5), Vec2::ZERO, None, 90.);
        assert!((later[0] + later[1] - vec2(-6., 2.5)).length() < 0.05, "{later:?}");
    }

    /// What a step of learning takes for the way down is one.
    #[test]
    fn every_weight_is_told_which_way_to_go() {
        let looks: VecDeque<Look> = (0..14).map(|i| Look { at: 33 * i, roots: to_and_fro(i as f32 * 0.033), tip: vec2(0., -0.5 + 0.01 * i as f32) }).collect();
        let (sight, by) = (Sight::of(&looks, 90.), vec2(0.1, 0.05));
        let mut net = Foresight::default().net;
        let says = |weights: &[f32]| sight.says(Net::layers(weights, &sight.sees).2);
        let lies = |weights: &[f32]| (says(weights) - by).length_sq() * 0.5;
        let off = says(&net.weights) - by;
        let mut change = vec![0.; net.weights.len()];
        Net::on(&net.weights, &sight, &Net::layers(&net.weights, &sight.sees), off, &mut change);
        for i in (0..net.weights.len()).step_by(37) {
            let was = net.weights[i];
            net.weights[i] = was + 0.01;
            let more = lies(&net.weights);
            net.weights[i] = was - 0.01;
            let slope = (more - lies(&net.weights)) / 0.02;
            net.weights[i] = was;
            assert!((slope - change[i]).abs() < 0.02 * slope.abs().max(0.01), "weight {i}: {slope} and {}", change[i]);
        }
    }
}
