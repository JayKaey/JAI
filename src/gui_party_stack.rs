//! The party lyrics' styles that show one word at a time and keep the last ones small above it:
//! Prism, Echo, Elastic, Scatter, Portal and Rush.

use super::super::draw::{rod, sparkle};
use super::*;
use std::f32::consts::TAU;

/// How many words have come since word `j` was sung (1: it is the last one), each step taking
/// `length` seconds.
fn since(words: &[Word], j: usize, t: f32, length: f32) -> f32 {
    words[j + 1..].iter().take(4).map(|w| smooth((t - w.from) / length)).sum()
}

/// The line the last two words of a phrase stand in: about where, how large, and how turned.
struct Line {
    at: Vec2,
    size: f32,
    turn: f32,
}

impl Line {
    /// Draws word `j` there, of the last two that were sung before `word`.
    fn show(&self, cx: &mut Cx, j: usize, word: usize) {
        let words = &cx.score.words;
        let beside = |k: usize| (cx.wide(&cx.word(k, false)) + 0.27) * self.size / 2.0;
        let x = match word - j {
            1 if words[j].place > 0 => beside(j - 1),
            1 => 0.0,
            2 => -beside(j + 1),
            _ => return,
        };
        let (at, alpha) = (self.at + Rot2::from_angle(self.turn) * vec2(x, 0.0), smooth((cx.t - words[j + 1].from) / 0.06 + if word - j > 1 { 1.0 } else { 0.0 }));
        cx.stamp(&cx.word(j, false), Stand { size: self.size, way: flat(at, self.size, self.turn), colour: rgb(cx.look.past), alpha }, 1.0, Blur::None);
    }

    /// Draws the line of a phrase; the word to show large below it.
    fn last(&self, cx: &mut Cx, phrase: usize) -> Option<usize> {
        let own = cx.own(phrase, 2);
        let word = own.end.checked_sub(1)?;
        own.for_each(|j| if j < word { self.show(cx, j, word) });
        Some(word)
    }
}

/// What a shadow is made of.
const SHADE: Color32 = Color32::from_rgb(0x58, 0x44, 0x44);

impl Cx<'_> {
    /// A soft shadow under a word, where the ground is light enough to show one.
    fn shadow(&mut self, set: &Set, place: &dyn Fn(Vec2) -> Stand) {
        for k in 0..if self.look.air == Air::Plain { 6 } else { 0 } {
            let s = place(vec2(1.0, 10.0) + Vec2::angled(k as f32 * TAU / 6.0) * 6.0);
            self.stamp(set, Stand { colour: SHADE, alpha: s.alpha * 0.07, ..s }, 1.0, Blur::Few);
        }
    }
}

/// Thick letters, cast down to the right, first in one colour, then in another; a sparkle beside.
pub(super) fn prism(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let line = Line { at: vec2(-140.0, -209.0), size: 64.0, turn: 0.025 };
    let Some(j) = line.last(cx, phrase) else { return };
    let (set, from) = (cx.word(j, false), score.words[j].from);
    let come = smooth((t - from) / 0.33);
    let size = cx.fit(&set, 165.0, cx.half.x * 1.6);
    let (at, turn, alpha) = (vec2(-14.0, 57.0 + 34.0 * (1.0 - come)), -0.125 + 0.02 * come, smooth((t - from) / 0.22));
    for layer in (0..=10).rev() {
        let (by, colour) = (size * 0.0135 * layer as f32, if layer > 5 { look.depth } else if layer > 0 { look.mark } else { look.sung });
        cx.stamp(&set, Stand { size, way: flat(at + vec2(by, by), size, turn), colour: rgb(colour), alpha }, 1.0, if layer > 0 { Blur::Few } else { Blur::None });
    }
    let spark = at + vec2(cx.wide(&set) * size / 2.0 + 39.0, -137.0);
    cx.out.fill(&sparkle(cx.on(spark), 25.0 * come * cx.u), holo::a(rgb(look.mark), alpha * cx.fade));
}

/// The word glides in from the upper right and leaves its outlines along the way.
pub(super) fn echo(cx: &mut Cx, phrase: usize) {
    const STEPS: usize = 5;
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let line = Line { at: vec2(-86.0, -213.0), size: 96.0, turn: 0.0 };
    let Some(j) = line.last(cx, phrase) else { return };
    let (set, from) = (cx.word(j, false), score.words[j].from);
    let come = smooth((t - from) / 0.53);
    let size = cx.fit(&set, 203.0, cx.half.x * 1.6);
    let (way_in, rest) = (Vec2::angled(-0.46 + (rnd(j, 51) - 0.5) * 0.4) * 88.0, (rnd(j, 52) - 0.8) * 0.12);
    let stood = |x: f32| (vec2(22.0, 35.0) + way_in * (1.0 - x), mix(-0.09, rest, x));
    let text = text(set.face, set.text);
    for i in 0..STEPS {
        let x = i as f32 / STEPS as f32;
        let strong = smooth((come - x) * 8.0) * mix(0.35, 1.0, x) * cx.fade;
        let ((at, turn), mid, u) = (stood(x), cx.mid, cx.u);
        let way = flat(at, size, turn);
        cx.out.outline(&text, size * u, holo::a(holo::mix(rgb(look.past), rgb(look.mark), x), strong), 2.4 * u, 1.0, &|v| way(v).map(|q| mid + q * u));
    }
    let (at, turn) = stood(come);
    let place = |by: Vec2| Stand { size, way: flat(at + by, size, turn), colour: rgb(look.sung), alpha: smooth((t - from) / 0.07) };
    cx.shadow(&set, &place);
    cx.stamp(&set, place(Vec2::ZERO), 1.0, Blur::None);
}

/// The word on a label whose ends bow: both spring into place, and two ticks follow.
pub(super) fn elastic(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let line = Line { at: vec2(-187.0, -200.0), size: 92.0, turn: -0.1 };
    let Some(j) = line.last(cx, phrase) else { return };
    let (set, from) = (Set { on: Some(rgb(cx.look.mark)), ..cx.word(j, false) }, score.words[j].from);
    let come = spring(t - from, 0.19, 0.5);
    let own = cx.fit(&set, 195.0, (cx.half.x * 1.5).min(cx.half.x * 2.0 - 310.0));
    let (wide, mid, u) = (cx.wide(&set) * own / 2.0 + 66.0, cx.mid, cx.u);
    // (Its ends lean and bow the same way; it swings about its tilt as it settles.)
    let (lean, stretch) = (Rot2::from_angle(-0.15 + 0.12 * (1.0 - come)), mix(0.86, 1.0, come));
    let onto = |v: Vec2, by: Vec2| {
        let bow = 15.0 * v.y - (12.0 - 9.0 * v.x) * (1.0 + 1.6 * (1.0 - come)) * (1.0 - v.y * v.y);
        mid + (vec2(6.0, 27.0) + by + lean * vec2(v.x * wide * stretch + bow, v.y * 108.0 - 7.0 * (1.0 - v.x * v.x))) * u
    };
    let edge = dense(&rounded(Pos2::ZERO, vec2(2.0, 2.0), 0.03));
    let shape = |by: Vec2| edge.iter().map(|v| onto(v.to_vec2(), by)).collect::<Vec<_>>();
    for layer in 1..=if look.air == Air::Plain { 5 } else { 0 } {
        cx.out.fill(&shape(vec2(2.0, 3.0 * layer as f32)), holo::a(SHADE, 0.05 * cx.fade));
    }
    cx.out.fill(&shape(Vec2::ZERO), holo::a(rgb(look.mark), cx.fade));
    for tick in 0..2 {
        let grown = smooth((t - from - 0.2 - 0.05 * tick as f32) / 0.12);
        let at = vec2(wide + 8.0 + 34.0 * tick as f32, -128.0 + 9.0 * tick as f32);
        if grown > 0.0 {
            cx.out.fill(&rod(cx.on(at), cx.on(at + vec2(20.0, -36.0) * grown), 10.0 * u), holo::a(rgb(look.mark), cx.fade));
        }
    }
    let (size, turn) = (own * mix(0.88, 1.0, come), -0.085 + 0.05 * (1.0 - come));
    let place = |by: Vec2| Stand { size, way: flat(vec2(6.0, 17.0) + by, size, turn), colour: rgb(look.on_mark), alpha: 1.0 };
    cx.shadow(&set, &place);
    cx.stamp(&set, place(Vec2::ZERO), 1.0, Blur::None);
}

/// The word slides in from the lower right into a thin frame with a star at its corner; the last
/// ones shrink and wander off to the left, then along the top.
pub(super) fn scatter(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    for j in cx.own(phrase, 3) {
        let set = cx.word(j, false);
        let (from, s) = (score.words[j].from, since(&score.words, j, t, 0.25));
        let (come, k) = (smooth((t - from) / 0.35), s.min(1.0));
        let own = cx.fit(&set, 190.0, (cx.half.x * 1.4).min(cx.half.x * 2.0 - 350.0));
        let off = vec2(rnd(j, 61) - 0.5, rnd(j, 62) - 0.5) * 50.0;
        let spots = [vec2(96.0, 134.0), vec2(-355.0, -68.0) + off, vec2(244.0, -231.0) + off, vec2(470.0, -330.0)];
        let spot = |axis: fn(&Vec2) -> f32| along(s, 0.0, &spots.iter().map(axis).collect::<Vec<_>>());
        // (Closer together where the screen is narrow.)
        let at = (vec2(spot(|v| v.x), spot(|v| v.y)) + vec2(426.0, 82.0) * (1.0 - come)) * vec2((cx.half.x / 750.0).min(1.0), 1.0);
        let size = along(s, 0.0, &[own, own.min(104.0), own.min(102.0), own.min(70.0)]);
        let turn = mix(0.03 - 0.17 * come + 0.03 * smooth((t - from - 0.3) / 0.3), (rnd(j, 63) - 0.4) * 0.1, k);
        let alpha = smooth((t - from) / 0.25) * along(s, 0.0, &[1.0, 1.0, 0.78, 0.0]);
        // (The frame leans the other way and stays with the word as it leaves, fading.)
        let frame = alpha * (come * 1.6 - 0.6).max(0.12) * (1.0 - k * 1.25).max(0.0) * cx.fade;
        if frame > 0.004 {
            let (lean, half) = (Rot2::from_angle(mix(0.07, -0.026, come)), vec2(cx.wide(&set) * size / 2.0 + 42.0 * size / own, 137.0 * size / own));
            let edge: Vec<Pos2> = rounded(Pos2::ZERO, half * 2.0, 14.0).into_iter().map(|v| cx.on(at + vec2(-6.0, 2.0) + lean * v.to_vec2())).collect();
            cx.out.stroke(&edge, true, 10.0 * cx.u, holo::a(rgb(look.mark), frame));
            let corner = at + vec2(-6.0, 2.0) + lean * vec2(half.x - 48.0, -half.y - 22.0);
            for arm in 0..5 {
                cx.out.fill(&rod(cx.on(corner), cx.on(corner + Vec2::angled(-0.5 + arm as f32 * TAU / 5.0) * 30.0 * come), 7.5 * cx.u), holo::a(rgb(look.mark), frame));
            }
        }
        let place = |by: Vec2| Stand { size, way: flat(at + by, size, turn), colour: holo::mix(rgb(look.sung), rgb(look.past), k), alpha };
        cx.shadow(&set, &place);
        cx.stamp(&set, place(Vec2::ZERO), 1.0, Blur::None);
    }
}

/// The word in a pill that came as a box, a round key with an arrow beside it; the last ones rise
/// and fade, pill and all.
pub(super) fn portal(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    for j in cx.own(phrase, 3) {
        let set = Set { on: Some(rgb(cx.look.mark)), ..cx.word(j, false) };
        let (from, s) = (score.words[j].from, since(&score.words, j, t, 0.2));
        let come = smooth((t - from) / 0.4);
        let own = cx.fit(&set, 200.0, (cx.half.x * 1.25).min(cx.half.x * 2.0 - 470.0));
        let whole = along(s, 0.0, &[1.0, 0.61, 0.44, 0.3]);
        let at = vec2(along(s, 0.0, &[33.0, -121.0, 268.0, 420.0]) + 78.0 * (1.0 - come), along(s, 0.0, &[66.0, -248.0, -339.0, -420.0]) + 24.0 * (1.0 - come));
        let alpha = smooth((t - from) / 0.12) * along(s, 0.0, &[1.0, 0.17, 0.09, 0.0]) * cx.fade;
        let size = own * whole;
        let half = vec2(cx.wide(&set) * own / 2.0 + 121.0, 144.0) * whole;
        let turn = mix(mix(-0.13, 0.012, come), -0.03, s.clamp(0.0, 1.0));
        let pill = |cx: &Cx, grow: f32, turn: f32| -> Vec<Pos2> { let r = Rot2::from_angle(turn); rounded(Pos2::ZERO, (half + Vec2::splat(grow)) * 2.0, (half.y + grow) * mix(0.24, 1.0, come)).into_iter().map(|v| cx.on(at + r * v.to_vec2())).collect() };
        let (body, inner, outer) = (pill(cx, 0.0, turn), pill(cx, -5.0, turn), pill(cx, 8.0, turn * 0.2 + 0.008));
        cx.out.fill(&body, holo::a(rgb(look.mark), alpha));
        cx.out.stroke(&inner, true, 2.4 * cx.u, holo::a(rgb(look.on_mark), alpha * 0.8));
        cx.out.stroke(&outer, true, 2.0 * cx.u, holo::a(rgb(look.past), alpha * 0.8));
        // (The key rises beside the pill as that comes.)
        let key = at + vec2(-half.x - 62.0 * whole, (mix(52.0, -30.0, come)) * whole);
        cx.out.fill(&circle(cx.on(key), 54.0 * whole * cx.u), holo::a(rgb(look.mark), alpha));
        cx.out.stroke(&circle(cx.on(key), 49.0 * whole * cx.u), true, 2.4 * cx.u, holo::a(rgb(look.on_mark), alpha * 0.8));
        let arrow = |x: f32, y: f32| cx.mid + (key + vec2(x, y) * 54.0 * whole) * cx.u;
        for (a, b) in [(arrow(-0.36, 0.36), arrow(0.36, -0.36)), (arrow(-0.24, -0.38), arrow(0.38, -0.38)), (arrow(0.38, -0.38), arrow(0.38, 0.24))] {
            cx.out.fill(&rod(a, b, 10.0 * whole * cx.u), holo::a(rgb(look.on_mark), alpha));
        }
        let colour = holo::mix(rgb(look.on_mark), rgb(look.past), s * 3.0);
        let old = along(s, 0.0, &[1.0, 3.4, 4.6, 4.6]);
        cx.stamp(&set, Stand { size, way: flat(at, size, mix(turn - 0.03 * (1.0 - come), turn, s.min(1.0))), colour, alpha: alpha / cx.fade.max(0.01) * old }, 1.0, Blur::None);
    }
}

/// The words fly out of the distance, stand a moment and shoot past below, specks flying with them.
pub(super) fn rush(cx: &mut Cx, phrase: usize) {
    const FAR: f32 = -204.0;
    let (score, look) = (cx.score, *cx.look);
    let word = cx.near(0, 0).start;
    for j in (word.saturating_sub(1)..(word + 3).min(score.words.len())).rev() {
        let own = &score.words[j];
        if own.phrase != phrase && j >= word {
            continue;
        }
        let set = cx.word(j, false);
        let sign = if cx.symbol(own).is_some() { 150.0 } else { 0.0 };
        let size = cx.fit(&set, 208.0, cx.half.x * 1.5 - sign);
        let aside = (cx.half.x * 0.97 - cx.wide(&set) * size / 2.0 - sign).clamp(0.0, 55.0);
        // (Two steps near: from when the second word before it goes, and the last one.)
        let begins = |k: usize| if own.place >= k { score.words[j - k].from } else { f32::MIN };
        let leaves = score.words.get(j + 1).map_or(f32::MAX, |w| w.from);
        let lanes = [(rnd(j, 71) - 0.5) * 190.0, (rnd(j, 72) - 0.5) * 240.0, (rnd(j, 73) - 0.5) * 2.0 * aside];
        cx.show(&set, |t| {
            let near = smooth((t - begins(1)) / 0.33) + smooth((t - begins(0)) / 0.33);
            let past = ((t - leaves) / 0.2).max(0.0);
            let closer = 1.0 + 7.0 * past * past.sqrt();
            let deep = along(near, 0.0, &[5.4, 3.1, 1.0]) / closer;
            let x = along(near, 0.0, &lanes) * closer;
            let at = vec2(x, FAR + 261.0 / deep);
            let alpha = smooth((t - begins(2)) / 0.3) * along(near, 0.0, &[0.62, 1.0, 1.0]) * if past >= 1.0 { 0.0 } else { 1.0 - 0.5 * past };
            (alpha > 0.0).then(|| Stand { size: size / deep, way: flat(at, size / deep, 0.0), colour: holo::mix(rgb(look.past), rgb(look.sung), near - 1.0), alpha })
        });
        if let Some(symbol) = cx.symbol(own).filter(|_| j == word) {
            let sign = cx.sign(symbol);
            // (Beside the word, with room for the letters of one that is held: they move apart.)
            let room = if own.to - own.from > 0.85 { 0.28 } else { 0.0 };
            let at = vec2(lanes[2] + (cx.wide(&set) / 2.0 + room) * size + 44.0, 52.0);
            let alpha = smooth((cx.t - own.from - 0.28) / 0.12);
            cx.stamp(&sign, Stand { size: 58.0, way: flat(at, 58.0, 0.0), colour: rgb(look.sung), alpha }, 1.0, Blur::None);
        }
    }
    // (Specks, flying out from where the words come from for as long as one shoots past.)
    let flown = (cx.t - score.words[word].from) / 0.45;
    for speck in 0..if word > 0 && flown < 1.0 { 34 } else { 0 } {
        let (way, quick) = (Vec2::angled(rnd(speck + word * 40, 74) * TAU), mix(0.4, 1.3, rnd(speck + word * 40, 75)));
        let far = 140.0 + 900.0 * quick * flown * flown.sqrt();
        let (a, b) = (vec2(0.0, -90.0) + way * far, vec2(0.0, -90.0) + way * (far + 26.0 * quick + 60.0 * flown));
        cx.out.stroke(&[cx.on(a), cx.on(b)], false, 3.0 * quick * cx.u, holo::a(rgb(look.past), (1.0 - flown) * 0.8));
    }
}
