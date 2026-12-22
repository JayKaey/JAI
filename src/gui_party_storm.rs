//! Thunderstruck's own show (`party_shows`): its style and what stands behind it.

use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::PI;
use std::rc::Rc;

/// The words of `phrase` in capitals as a block at most `wide` by `high`: which word of the song
/// each is, its letters, where its middle stands (units) and how large it is.
fn lay(cx: &Cx, phrase: usize, wide: f32, high: f32) -> Vec<(usize, Rc<Text>, Vec2, f32)> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let face = cx.face();
    let mut out = Vec::with_capacity(words.len());
    for (range, size, y) in block(face, &words, wide, high, 0.96) {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            out.push((p.first + i, own, vec2(x, y), size));
        }
    }
    out
}

/// A jagged path from `a` to `b` in `n` steps, straying up to `stray` (units) to the sides; the
/// same `seed` gives the same bolt.
fn jag(a: Vec2, b: Vec2, n: usize, stray: f32, seed: usize) -> Vec<Vec2> {
    let d = b - a;
    let side = vec2(-d.y, d.x).normalized();
    (0..=n).map(|i| {
        let x = i as f32 / n as f32;
        a + d * x + side * ((rnd(seed * 41 + i, 7) - 0.5) * 2.0 * stray * (PI * x).sin())
    }).collect()
}

/// A bolt along `pts`, `power` strong (0-1) and `width` units thick: a blue bloom, a pale body and
/// a white-hot core.
fn lightning(cx: &mut Cx, pts: &[Vec2], width: f32, power: f32) {
    let (mid, u) = (cx.mid, cx.u);
    let [hot, _, pale] = cx.look.glow.map(rgb);
    let core = rgb(cx.look.sung);
    let line: Vec<Pos2> = pts.iter().map(|v| mid + *v * u).collect();
    cx.out.stroke(&line, false, width * 7.0 * u, holo::a(hot, 0.14 * power));
    cx.out.stroke(&line, false, width * 2.6 * u, holo::a(pale, 0.5 * power));
    cx.out.stroke(&line, false, width * u, holo::a(core, power));
}

/// How strong the storm is at `t` (0-1) and whether a chorus is on.
fn feel(cx: &Cx, t: f32) -> (f32, bool) {
    let big = cx.score.phrases.iter().rev().find(|p| p.from <= t).is_some_and(|p| p.chorus && t < p.until + 2.5);
    let power = match cx.score.part(t) {
        Part::Intro { left } => 0.2 + 0.5 * t / (t + left).max(0.1),
        Part::Break { long, .. } if long > 6.0 => 1.0,
        Part::Outro { since } => (0.7 - since / 8.0).max(0.12),
        _ if big => 1.0,
        _ => 0.62,
    };
    (power, big)
}

/// Thunderstruck's own: the line stands in pale blue, a bolt stands still at the edge of the
/// picture behind it and eases in as the line begins; each word turns white-hot as it is sung and
/// settles electric blue.
pub(super) fn bolt(cx: &mut Cx, phrase: usize) {
    super::rock::carry(cx, phrase, bolt_line);
}

fn bolt_line(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let words = lay(cx, phrase, (half.x * 1.5).min(1400.0), (half.y * 1.25).min(900.0));
    let (sung, past, ghost) = (rgb(cx.look.sung), rgb(cx.look.past), holo::mix(rgb(cx.look.past), rgb(cx.look.sung), 0.3));
    // (One bolt, behind the words and out of their way: it stands still, easing in and out.)
    let side = if phrase % 2 == 0 { 1.0 } else { -1.0 };
    let power = smooth((t - p.from) / 0.6) * smooth((p.until + 0.3 - t) / 0.6) * fade * 0.8;
    if power > 0.0 {
        let pts = jag(vec2(side * half.x * 0.84, -half.y - 20.0), vec2(side * half.x * 0.88, half.y * 0.55), 16, 36.0, phrase);
        lightning(cx, &pts, 4.2, power);
        let end = pts[9] + vec2(-side * 70.0, 130.0);
        lightning(cx, &jag(pts[9], end, 6, 18.0, phrase * 3), 2.2, power * 0.7);
    }
    for (j, text, at, size) in &words {
        let w = &score.words[*j];
        let (since, size, at) = (t - w.from, *size, *at);
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let hotness = if t < w.to { 1.0 } else { (1.0 - (t - w.to) / 0.5).max(0.0) };
        // (Not yet sung: filled, dim; then white-hot, then blue.)
        let colour = if since < 0.0 { holo::a(ghost, 0.62) } else { holo::mix(past, sung, (1.0 - since / 0.14).max(0.75 * hotness).clamp(0.0, 1.0)) };
        cx.out.word(text, size * u, holo::a(colour, fade), Blur::None, &|_, _| Some(STILL), &onto);
    }
}

/// A night of layered cloud banks along the top, each lit along its lower rim and drifting slowly,
/// a low mist, and fine slanted rain that thins where the words stand.
pub(super) fn storm(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let [hot, _, pale] = cx.look.glow.map(rgb);
    let (past, ground) = (rgb(cx.look.past), rgb(cx.look.ground));
    let (power, _) = feel(cx, t);
    cx.ground(ground);
    // (Three banks, far to near: the far ones lighter and higher, the near ones dark.)
    for (k, (base, lift, slow)) in [(-0.6, 0.30, 0.6), (-0.74, 0.18, 0.8), (-0.88, 0.08, 1.0)].into_iter().enumerate() {
        let ph = k as f32 * 2.1;
        let edge = |x: f32| half.y * base + 55.0 * (x / 300.0 + ph + t * 0.035 * slow).sin() + 28.0 * (x / 120.0 - ph * 1.7 + t * 0.05 * slow).sin();
        let fill = holo::mix(ground, past, lift);
        let n = 48;
        let xs = |i: usize| (i as f32 / n as f32 * 2.0 - 1.0) * (half.x + 60.0);
        cx.out.net(n + 1, 2, &|a, b| {
            let x = xs((a * n as f32).round() as usize);
            (on(vec2(x, if b < 0.5 { -half.y - 20.0 } else { edge(x) })), holo::a(fill, 0.96))
        });
        // (Lit along its lower rim: the glow is slow and faint.)
        let rim: Vec<Pos2> = (0..=n).map(|i| on(vec2(xs(i), edge(xs(i))))).collect();
        let breath = 0.5 + 0.5 * (t * 0.2 + ph).sin();
        cx.out.stroke(&rim, false, 16.0 * u, holo::a(hot, (0.04 + 0.04 * breath) * power));
        cx.out.stroke(&rim, false, 3.0 * u, holo::a(holo::mix(pale, past, 0.3), (0.2 + 0.12 * breath) * power));
    }
    // Forks span the gaps between sung lines. Each stays rooted in its cloud
    // while the light travels down the branches, without a full-frame flash.
    for (seed, side) in [(31, -1.0), (74, 1.0)] {
        let stem = jag(vec2(side * 0.79, -0.73) * half, vec2(side * 0.94, 0.84) * half, 28, 43.0, seed);
        let lit = 0.46 + 0.26 * (t * 0.36 + side).sin();
        lightning(cx, &stem, 3.8, lit);
        for i in [3, 10, 15, 20] {
            let end = stem[i] + vec2(-side * half.x * 0.15, 0.24 * half.y);
            let branch = jag(stem[i], end, 12, 31.0, seed + i);
            lightning(cx, &branch, 2.1, lit * (0.72 + 0.25 * (t * 0.56 - i as f32).sin()));
        }
    }
    // (A low mist along the foot.)
    cx.out.haze(holo::a(holo::mix(ground, past, 0.4), 0.5), &|s| ellipse(on(vec2(0.0, half.y)), vec2(half.x * (0.8 + 0.5 * s), 150.0 * (0.4 + 0.8 * s)) * u, 24));
    // (Fine rain, slanted and slow, fainter where the words stand.)
    let reach = 2.0 * half.y + 300.0;
    for i in 0..60usize {
        let y = -half.y - 150.0 + (rnd(i, 52) * reach + t * (170.0 + 70.0 * rnd(i, 54))).rem_euclid(reach);
        let x = -half.x - 150.0 + rnd(i, 51) * (2.0 * half.x + 300.0) - 0.3 * y;
        let edge = smooth((x.abs() / half.x - 0.2) / 0.5);
        let len = 56.0 + 34.0 * rnd(i, 55);
        cx.out.stroke(&[on(vec2(x, y)), on(vec2(x - 0.3 * len, y + len))], false, 1.4 * u, holo::a(holo::mix(pale, past, 0.5), (0.1 + 0.08 * power) * (0.3 + 0.7 * edge)));
    }
}
