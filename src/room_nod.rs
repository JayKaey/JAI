//! Whether he nods or shakes his head: the way of his nose over the last two seconds.
//!
//! A nod goes down and up again and again, a shake from side to side, one to four times a second.
//! What counts is that the head turns to and fro (the nose goes farther than the eyes and the mouth
//! do, so it is no rocking chair), about as far one way as the other, and hardly across. It is only
//! looked for while a question of J.A.I.'s waits for a yes or a no.

use super::*;
use std::collections::VecDeque;

/// How far back an answer may have begun.
const SPAN: u64 = 2200;
/// How far the nose goes in one swing at least, in heights of his face: up or down, and to a side.
const NODS: f32 = 0.05;
const SHAKES: f32 = 0.15;
/// How long a swing takes, in milliseconds.
const QUICK: f32 = 90.;
const SLOW: f32 = 600.;
/// Swings that make an answer: down, up and down again.
const COUNT: usize = 3;
/// How far one swing may fall short of the farthest.
const ALIKE: f32 = 0.4;
/// How much farther than the rest of the face the nose goes at least, as a part of its way.
const TURNS: f32 = 0.18;
/// How far it may go across meanwhile, as a part of its way.
const ACROSS: f32 = 0.6;
/// For so long after a question the head may answer it.
const WAITS: u64 = 20_000;
/// What he answered takes a moment to arrive: until then the question still waits.
const ARRIVES: u64 = 3000;

/// The question that waits (`T`: what tells it from the next), and from when on the head answers.
#[derive(Default)]
pub(super) struct Question<T> {
    waits: Option<T>,
    from: u64,
}

impl<T: PartialEq> Question<T> {
    /// Whether the head may answer now, with `waits` waiting.
    pub(super) fn open(&mut self, waits: Option<T>, now: u64) -> bool {
        if waits != self.waits {
            (self.waits, self.from) = (waits, self.from.max(now));
        }
        self.waits.is_some() && (self.from..self.from + WAITS).contains(&now)
    }

    pub(super) fn answered(&mut self, now: u64) {
        self.from = now + ARRIVES;
    }
}

/// One look at his face: where the nose is, and where it stands among his eyes and the corners of
/// his mouth, in pixels.
#[derive(Clone, Copy)]
struct Look {
    at: u64,
    nose: [f32; 2],
    turned: [f32; 2],
}

/// One swing: from when to when, how far, and how far the head turned with it.
struct Swing {
    from: u64,
    to: u64,
    by: f32,
    turned: f32,
}

#[derive(Default)]
pub(super) struct Nods {
    looks: VecDeque<Look>,
    /// How high his face stands in the picture, evened out.
    size: f32,
}

impl Nods {
    /// A look at his face: how high it is, and its points as the finder of faces gives them (the
    /// eyes, the nose, the corners of the mouth). Some(true): he has just nodded; Some(false): he
    /// has shaken his head.
    pub(super) fn see(&mut self, at: u64, height: f32, points: &[Pos2]) -> Option<bool> {
        let [right, left, nose, one, other] = *points.first_chunk::<5>()?;
        if self.looks.back().is_none_or(|l| at.saturating_sub(l.at) > 500) {
            (self.size, self.looks) = (height, VecDeque::new());
        }
        self.size += 0.1 * (height - self.size);
        let middle = (right.to_vec2() + left.to_vec2() + one.to_vec2() + other.to_vec2()) / 4.;
        self.looks.push_back(Look { at, nose: nose.into(), turned: (nose.to_vec2() - middle).into() });
        while self.looks.front().is_some_and(|l| at - l.at > SPAN) {
            self.looks.pop_front();
        }
        // (Only ways are put against his size: a place would seem to move whenever that wavers.)
        let answer = if self.swings(1, NODS * self.size) { true } else if self.swings(0, SHAKES * self.size) { false } else { return None };
        self.looks.clear();
        Some(answer)
    }

    /// Whether his last swings along one way (0: from side to side, 1: up and down) are an answer,
    /// each of them `least` pixels far.
    fn swings(&self, way: usize, least: f32) -> bool {
        let Some(first) = self.looks.front() else { return false };
        let (mut all, mut from, mut best) = (Vec::new(), first, first);
        let swing = |from: &Look, to: &Look| Swing { from: from.at, to: to.at, by: to.nose[way] - from.nose[way], turned: to.turned[way] - from.turned[way] };
        for look in &self.looks {
            let (went, back) = (best.nose[way] - from.nose[way], look.nose[way] - best.nose[way]);
            if went * back >= 0. {
                best = look;
            } else if back.abs() >= ALIKE * least {
                // (It has turned round: that swing is over.)
                all.push(swing(from, best));
                (from, best) = (best, look);
            }
        }
        all.push(swing(from, best));
        let Some(last) = all.last_chunk::<COUNT>() else { return false };
        let (way_all, turned) = last.iter().fold((0., 0.), |(way, turned), s| (way + s.by.abs(), turned + s.turned * s.by.signum()));
        let farthest = last.iter().fold(0f32, |most, s| most.max(s.by.abs()));
        let across = self.looks.iter().filter(|l| l.at >= last[0].from).map(|l| l.nose[1 - way]).fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v), high.max(v)));
        last.iter().all(|s| s.by.abs() >= least.max(ALIKE * farthest) && (QUICK..=SLOW).contains(&((s.to - s.from) as f32))) && turned >= TURNS * way_all && across.1 - across.0 <= ACROSS * farthest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Vec2;

    /// The eyes, the nose and the corners of the mouth, in centimetres from the joint a head turns
    /// about: to the right, down, ahead.
    const HEAD: [[f32; 3]; 5] = [[-3.1, -3., 9.5], [3.1, -3., 9.5], [0., 1., 12.5], [-2.5, 5., 9.8], [2.5, 5., 9.8]];

    /// What is read in a head whose face is `height` pixels high, looked at every 50 ms: `way` is
    /// how far it is turned down and to a side, in degrees, and how far it stands from its place, in
    /// heights of the face.
    fn read(height: f32, seconds: f32, way: impl Fn(f32) -> ([f32; 2], Vec2)) -> Vec<bool> {
        let mut nods = Nods::default();
        let looks = (0..(seconds * 20.) as u64).map(|n| n * 50);
        looks
            .filter_map(|at| {
                let ([down, aside], from) = way(at as f32 / 1000.);
                let ((s, c), (sn, cs)) = (down.to_radians().sin_cos(), aside.to_radians().sin_cos());
                let points = HEAD.map(|[x, y, z]| {
                    let (y, z) = (y * c + z * s, z * c - y * s);
                    Pos2::new(640., 300.) + (vec2(x * cs + z * sn, y) / 16. + from) * height
                });
                nods.see(at, height, &points)
            })
            .collect()
    }

    /// To and fro `times` a second, that far each way, from the first second on for `cycles`.
    fn swings(t: f32, far: f32, times: f32, cycles: f32) -> f32 {
        let t = t - 1.;
        if (0. ..cycles / times).contains(&t) { far * (t * times * std::f32::consts::TAU).sin() } else { 0. }
    }

    #[test]
    fn a_nod_is_a_yes_and_a_shake_a_no() {
        for height in [70., 190., 320.] {
            for times in [1.5, 2., 3.] {
                for far in [6., 10., 15.] {
                    // (Also with the head turned to another screen, and a little across.)
                    for aside in [0., 25.] {
                        let nod = read(height, 4., |t| ([swings(t, far, times, 2.5), aside + swings(t, far * 0.15, times, 2.5)], Vec2::ZERO));
                        assert_eq!(nod, [true], "a nod: {height} px, {times} a second, {far} degrees, {aside} aside");
                        let shake = read(height, 4., |t| ([swings(t, far * 0.15, times, 2.5), aside + swings(t, far * 1.5, times, 2.5)], Vec2::ZERO));
                        assert_eq!(shake, [false], "a shake: {height} px, {times} a second, {far} degrees, {aside} aside");
                    }
                }
            }
        }
    }

    /// As people nod: from where the head stands down and back, each time a little less. (One who
    /// takes his time needs half a second for each way.)
    #[test]
    fn a_nod_that_fades_counts_too() {
        for (times, far) in [(1., 12.), (1.5, 9.), (2.5, 9.), (3., 14.)] {
            let nod = |t: f32| {
                let turn = (t - 1.) * times;
                if (0. ..3.).contains(&turn) { far * 0.75f32.powi(turn as i32) * (1. - (turn * std::f32::consts::TAU).cos()) / 2. } else { 0. }
            };
            assert_eq!(read(190., 6., |t| ([nod(t), 0.], Vec2::ZERO)), [true], "{times} a second, {far} degrees");
        }
    }

    #[test]
    fn what_a_head_does_by_itself_answers_nothing() {
        let none: [bool; 0] = [];
        let glance = |t: f32, from: f32, to: f32| if (from..to).contains(&t) { 1. } else { 0. };
        assert_eq!(read(190., 5., |t| ([25. * glance(t, 1., 2.), 0.], Vec2::ZERO)), none, "a look at the keys");
        assert_eq!(read(190., 5., |t| ([0., 40. * glance(t, 1., 1.6)], Vec2::ZERO)), none, "a look at the other screen");
        assert_eq!(read(190., 5., |t| ([swings(t, 10., 2., 1.), 0.], Vec2::ZERO)), none, "one nod alone");
        assert_eq!(read(190., 6., |t| ([swings(t, 12., 0.5, 2.5), 0.], Vec2::ZERO)), none, "slowly up and down");
        assert_eq!(read(190., 5., |t| ([0., 0.], vec2(0., swings(t, 0.12, 2., 5.)))), none, "a rocking chair");
        assert_eq!(read(190., 5., |t| ([swings(t, 1.2, 3., 8.), swings(t, 1.5, 2.6, 8.)], Vec2::ZERO)), none, "a tremble");
        assert_eq!(read(190., 5., |t| ([swings(t, 8., 1.6, 4.8), swings(t, 12., 2.2, 6.6)], Vec2::ZERO)), none, "both at once");
    }

    #[test]
    fn every_question_has_its_own_time() {
        let mut question = Question::default();
        assert!(!question.open(None, 900), "nobody asks");
        assert!(question.open(Some(1), 1000) && question.open(Some(1), 20_900));
        assert!(!question.open(Some(1), 21_000), "asked too long ago");
        assert!(question.open(Some(2), 21_050), "the next one, asked at once");
        question.answered(22_000);
        assert!(!question.open(Some(2), 22_100), "the answer is on its way");
        assert!(!question.open(None, 22_200) && !question.open(Some(3), 23_000), "the end of that nod is no answer to the next");
        assert!(question.open(Some(3), 25_000) && !question.open(Some(3), 45_000));
    }

    /// Looks that a gap parts are no swing.
    #[test]
    fn a_face_that_was_away_begins_anew() {
        let mut nods = Nods::default();
        let points = |y: f32| HEAD.map(|[x, up, _]| Pos2::new(600. + 12. * x, 300. + 12. * up + y));
        for (n, y) in [0., 20., 0., 20., 0., 20.].into_iter().enumerate() {
            assert_eq!(nods.see(n as u64 * 700, 190., &points(y)), None);
        }
        assert_eq!(nods.looks.len(), 1);
    }
}
