//! Thunderstruck's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::haze_ring;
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

/// The first `frac` (0-1) of a path.
fn upto(pts: &[Vec2], frac: f32) -> Vec<Vec2> {
    let x = frac.clamp(0.0, 1.0) * (pts.len() - 1) as f32;
    let k = (x as usize).min(pts.len() - 2);
    let mut part = pts[..=k].to_vec();
    part.push(pts[k] + (pts[k + 1] - pts[k]) * (x - k as f32));
    part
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

/// How bright a strike is `since` seconds after it began: a hard flash, a quick decay and a
/// second flicker of the same bolt.
fn flash(since: f32) -> f32 {
    if since < 0.0 {
        return 0.0;
    }
    ((-since * 9.0).exp() + 0.55 * (-((since - 0.13) * 26.0).powi(2)).exp()).min(1.0)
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

/// Thunderstruck's own: the line stands as dark outlines, and each word is struck by a forked bolt
/// from above as it is sung: it flashes white-hot, then settles electric blue; on the kicks
/// small arcs crawl over the words already struck.
pub(super) fn bolt(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half, kick) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half, cx.kick);
    let words = lay(cx, phrase, (half.x * 1.7).min(1500.0), (half.y * 1.25).min(900.0));
    let [hot, _, pale] = cx.look.glow.map(rgb);
    let (sung, past, ghost) = (rgb(cx.look.sung), rgb(cx.look.past), holo::mix(rgb(cx.look.next), rgb(cx.look.past), 0.4));
    // (The bolts first, so the letters stand in front of them.)
    for (j, text, at, size) in &words {
        let since = t - score.words[*j].from;
        if !(0.0..0.34).contains(&since) {
            continue;
        }
        let [up, _] = text.reach();
        let wide = text.width * size;
        let from = vec2(at.x + (rnd(*j, 11) - 0.5) * 240.0, -half.y - 20.0);
        let to = *at + vec2((rnd(*j, 12) - 0.5) * 0.5 * wide, -up * size * 0.9);
        let pts = jag(from, to, 16, 70.0, *j);
        let (frac, power) = (smooth(since / 0.05), flash(since) * fade);
        lightning(cx, &upto(&pts, frac), 4.2, power);
        for b in 0..2 {
            let k = 4 + 5 * b;
            if frac * 16.0 > k as f32 {
                let end = pts[k] + vec2((rnd(*j * 3 + b, 13) * 2.0 - 1.0) * 200.0, 120.0 + 90.0 * rnd(*j * 3 + b, 14));
                lightning(cx, &jag(pts[k], end, 6, 22.0, *j * 3 + b), 2.2, power * 0.7);
            }
        }
    }
    let bucket = (t * 28.0) as usize;
    for (j, text, at, size) in &words {
        let w = &score.words[*j];
        let (since, size) = (t - w.from, *size);
        let at = *at;
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        if since < 0.0 {
            cx.out.outline(text, size * u, holo::a(ghost, 0.9 * fade), 1.8 * u, 1.0, &onto);
            continue;
        }
        let [up, down] = text.reach();
        let hotness = if t < w.to { 1.0 } else { (1.0 - (t - w.to) / 0.5).max(0.0) };
        let burst = (1.0 - since / 0.14).max(0.0);
        let colour = holo::mix(past, sung, burst.max(0.75 * hotness));
        // (It lands a little larger and settles, and shakes with the blow.)
        let grown = size * (1.0 + 0.1 * (1.0 - spring(since, 0.2, 0.6)));
        let shake = vec2((since * 110.0).sin(), (since * 90.0).cos()) * 7.0 * (-since * 14.0).exp();
        let (at, wide) = (at + shake, text.width * grown);
        let onto = |v: Vec2| Some(mid + (at + v * grown) * u);
        let round = vec2(wide / 2.0 + 0.45 * grown, (up + down) * grown / 2.0 + 0.3 * grown) * u;
        cx.out.haze(holo::a(hot, (0.13 + 0.2 * hotness + 0.5 * burst) * fade), &|x| ellipse(mid + at * u, round * (0.7 + 0.6 * x), 24));
        cx.out.word(text, grown * u, holo::a(colour, fade), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.outline(text, grown * u, holo::a(pale, (0.3 + 0.4 * hotness) * fade), 1.4 * u, 1.0, &onto);
        // (Arcs crawling over it on a kick, a new path every frame or so.)
        let arc = ((kick - 0.3) / 0.7).clamp(0.0, 1.0);
        if arc > 0.05 {
            for k in 0..2 {
                let n = *j * 13 + k + bucket * 977;
                let spot = |s: u32| at + vec2((rnd(n, s) - 0.5) * 0.9 * wide, (rnd(n, s + 1) - 0.5) * 0.7 * (up + down) * grown);
                let pts: Vec<Pos2> = jag(spot(21), spot(23), 6, 0.1 * grown, n).iter().map(|v| mid + *v * u).collect();
                cx.out.stroke(&pts, false, 4.5 * u, holo::a(hot, 0.3 * arc * fade));
                cx.out.stroke(&pts, false, 1.5 * u, holo::a(pale, arc * fade));
            }
        }
    }
}

/// A night of rolling cloud lit from within, forks of lightning on the hits (bigger in the
/// chorus), fine rain; in the solo a storm between the clouds, in the intro faint flickers.
pub(super) fn storm(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let [hot, _, pale] = cx.look.glow.map(rgb);
    let (past, ground) = (rgb(cx.look.past), rgb(cx.look.ground));
    let (power, _) = feel(cx, t);
    let beat = 60.0 / 133.0;
    let solo = matches!(cx.score.part(t), Part::Break { long, .. } if long > 6.0);
    // (Where something lights the sky, and how brightly: forks, then flashes inside the clouds.)
    let mut lit: Vec<(Vec2, f32)> = Vec::new();
    let mut forks = Vec::new();
    let k_now = (t / beat).floor() as i64;
    for k in (k_now - 2).max(0)..=k_now {
        let (tk, since) = (k as f32 * beat, t - k as f32 * beat);
        let (pw, big) = feel(cx, tk);
        let every = if solo { 4 } else if big { 2 } else { 4 };
        if matches!(cx.score.part(tk), Part::Intro { .. }) || k % every != 0 || rnd(k as usize, 3) > 0.55 + 0.4 * pw || since > 0.5 {
            continue;
        }
        let x = (if rnd(k as usize, 1) < 0.5 { -1.0 } else { 1.0 }) * half.x * (0.55 + 0.4 * rnd(k as usize, 2));
        lit.push((vec2(x, -half.y * 0.6), flash(since) * pw));
        forks.push((k as usize, x, since, big || solo, pw));
    }
    let half_beat = beat / 2.0;
    let m_now = (t / half_beat).floor() as i64;
    let mut sheets = Vec::new();
    for m in (m_now - 2).max(0)..=m_now {
        let (tm, since) = (m as f32 * half_beat, t - m as f32 * half_beat);
        let part = cx.score.part(tm);
        let chance = match part {
            Part::Intro { left } => 0.1 + 0.4 * tm / (tm + left).max(0.1),
            Part::Break { long, .. } if long > 6.0 => 0.7,
            _ => 0.0,
        };
        if rnd(m as usize, 61) > chance || since > 0.5 {
            continue;
        }
        let intro = matches!(part, Part::Intro { .. });
        let y = (if rnd(m as usize, 62) < 0.55 { -1.0 } else { 1.0 }) * half.y * (0.74 + 0.22 * rnd(m as usize, 63));
        let x = (rnd(m as usize, 64) * 2.0 - 1.0) * half.x * 0.85;
        let level = flash(since) * if intro { 0.3 } else { 0.7 };
        lit.push((vec2(x, y), level));
        if !intro {
            sheets.push((m as usize, vec2(x, y), since, level));
        }
    }
    let sky = lit.iter().map(|l| l.1).fold(0.0, f32::max);
    // (A faint lift of the whole sky with a strike.)
    cx.out.net(2, 2, &|x, y| (on(vec2((x * 2.0 - 1.0) * half.x, (y * 2.0 - 1.0) * half.y)), holo::a(pale, 0.025 * sky * (1.0 - y))));
    // (Clouds rolling slowly, in banks above and below; each is lit by what strikes near it.)
    let dark = holo::mix(ground, past, 0.3);
    let span = 2.0 * half.x + 800.0;
    for i in 0..12usize {
        let top = i < 7;
        let x = -half.x - 400.0 + (rnd(i, 31) * span + t * (10.0 + 14.0 * rnd(i, 32)) * if top { 1.0 } else { -1.0 }).rem_euclid(span);
        let y = if top { -half.y - 20.0 + 150.0 * rnd(i, 33) } else { half.y + 10.0 - 60.0 * rnd(i, 33) };
        let r = vec2(300.0 + 260.0 * rnd(i, 34), 110.0 + 90.0 * rnd(i, 35));
        let near: f32 = lit.iter().map(|(p, f)| f * (0.35 + 0.65 / (1.0 + ((p.x - x).powi(2) + (p.y - y).powi(2)) / 450_000.0))).sum();
        let inner = (0.05 + 0.03 * (t * 0.9 + i as f32).sin() + 0.32 * near).min(0.75);
        for b in 0..3usize {
            let c = vec2(x + (b as f32 - 1.0) * r.x * 0.55, y + (rnd(i * 3 + b, 36) - 0.5) * r.y * 0.6);
            cx.out.haze(holo::a(dark, 0.62), &|s| ellipse(on(c), r * (0.3 + 0.8 * s) * u, 18));
            cx.out.haze(holo::a(holo::mix(hot, pale, near.min(1.0)), inner * (0.5 + 0.5 * power)), &|s| ellipse(on(c + vec2(0.0, r.y * 0.1)), r * (0.1 + 0.5 * s) * u, 18));
        }
    }
    // (Fine rain, slanted, heavier with the song and fainter where the words stand.)
    let reach = 2.0 * half.y + 300.0;
    for i in 0..90usize {
        if rnd(i, 53) > 0.3 + 0.7 * power {
            continue;
        }
        let y = -half.y - 150.0 + (rnd(i, 52) * reach + t * (1300.0 + 500.0 * rnd(i, 54))).rem_euclid(reach);
        let x = -half.x - 150.0 + rnd(i, 51) * (2.0 * half.x + 300.0) - 0.18 * y;
        let edge = smooth((x.abs() / half.x - 0.2) / 0.5);
        let len = 46.0 + 30.0 * rnd(i, 55);
        cx.out.stroke(&[on(vec2(x, y)), on(vec2(x - 0.18 * len, y + len))], false, 1.2 * u, holo::a(holo::mix(pale, past, 0.5), (0.1 + 0.1 * power) * (0.3 + 0.7 * edge)));
    }
    // (Forks from the cloud to the ground at the sides, branching more in the chorus.)
    for (k, x, since, big, pw) in forks {
        let len = half.y * if big { 1.5 } else { 1.0 };
        let from = vec2(x, -half.y - 20.0);
        let pts = jag(from, vec2(x + (rnd(k, 4) - 0.5) * 200.0, -half.y + len), 18, if big { 100.0 } else { 55.0 }, k);
        let (frac, level) = (smooth(since / 0.06), flash(since) * pw);
        lightning(cx, &upto(&pts, frac), if big { 5.0 } else { 3.6 }, level);
        for b in 0..if big { 3 } else { 2 } {
            let i = 4 + 4 * b;
            if frac * 18.0 > i as f32 {
                let end = pts[i] + vec2((rnd(k * 7 + b, 9) * 2.0 - 1.0) * 300.0, 150.0 + 120.0 * rnd(k * 7 + b, 10));
                lightning(cx, &jag(pts[i], end, 6, 26.0, k * 7 + b), 1.8, level * 0.7);
            }
        }
        cx.out.haze(holo::a(pale, 0.3 * level), &|s| haze_ring(on(from + vec2(0.0, 60.0)), (60.0 + 220.0 * s) * u));
        let foot = pts[pts.len() - 1];
        cx.out.haze(holo::a(hot, 0.35 * level), &|s| ellipse(on(foot), vec2(90.0, 26.0) * (0.3 + s) * u, 16));
    }
    // (In the solo: sheets and crawling arcs between the clouds along the edges.)
    for (m, at, since, level) in sheets {
        let (a, b) = (at - vec2(320.0, 0.0), at + vec2(320.0, 0.0));
        let pts = jag(a, b, 14, 40.0, m);
        lightning(cx, &upto(&pts, smooth(since / 0.05)), 3.0, level);
        let twig = pts[5] + vec2(60.0, -at.y.signum() * 120.0);
        lightning(cx, &jag(pts[5], twig, 5, 20.0, m + 500), 1.3, level * 0.7);
        cx.out.haze(holo::a(pale, 0.3 * level), &|s| ellipse(on(at), vec2(380.0, 90.0) * (0.3 + s) * u, 18));
    }
}
