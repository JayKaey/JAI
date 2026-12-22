//! T.N.T.'s own show (`party_shows`): its style and what stands behind it.

use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::rc::Rc;

/// The words of `phrase` in capitals as a block at most `wide` by `high`: which word of the song
/// each is, its letters, where its middle stands (units) and how large it is.
fn lay(cx: &Cx, phrase: usize, wide: f32, high: f32) -> Vec<(usize, Rc<Text>, Vec2, f32)> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let face = cx.face();
    let mut out = Vec::with_capacity(words.len());
    for (range, size, y) in block(face, &words, wide, high, 1.0) {
        for i in range.clone() {
            let own = text(face, words[i]);
            // (Flush left, on the grid of the wall: every row starts at the same margin.)
            let x = -wide / 2.0 + (text(face, &words[range.start..=i].join(" ")).width - own.width / 2.0) * size;
            out.push((p.first + i, own, vec2(x, y - 30.0), size));
        }
    }
    out
}

/// T.N.T.'s own: the line stands flush left on the wall, dim until its word is sung; the word
/// catches in the yellow of a flash and settles to dynamite red.
pub(super) fn fuse(cx: &mut Cx, phrase: usize) {
    super::rock::carry(cx, phrase, fuse_line);
}

fn fuse_line(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let words = lay(cx, phrase, (half.x * 1.5).min(1400.0), (half.y * 0.95).min(800.0));
    let (sung, past) = (rgb(cx.look.sung), holo::mix(rgb(cx.look.past), rgb(cx.look.sung), 0.2));
    for (j, text, at, size) in &words {
        let w = &score.words[*j];
        let (since, size, at) = (t - w.from, *size, *at);
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let heat = if t < w.to { 1.0 } else { (-(t - w.to) * 3.0).exp() };
        // (Not yet sung: the flash's yellow, dim.)
        let colour = if since < 0.0 { holo::a(sung, 0.45) } else { holo::mix(past, sung, heat) };
        cx.out.word(text, size * u, holo::a(colour, fade), Blur::None, &|_, _| Some(STILL), &onto);
    }
}

/// How strong the show is at `t` (0-1).
fn feel(cx: &Cx, t: f32) -> f32 {
    let big = cx.score.phrases.iter().rev().find(|p| p.from <= t).is_some_and(|p| p.chorus && t < p.until + 2.5);
    let power = match cx.score.part(t) {
        Part::Intro { left } => 0.25 + 0.5 * t / (t + left).max(0.1),
        Part::Break { long, .. } if long > 6.0 => 1.0,
        Part::Outro { since } => (0.7 - since / 8.0).max(0.12),
        _ if big => 1.0,
        _ => 0.62,
    };
    power
}

/// A crate of dynamite standing on its `base` (units), `w` wide: its sticks
/// showing above, two with a lit fuse, its front stencilled; `side` is -1 at the left.
fn crate_of(cx: &mut Cx, base: Vec2, w: f32, side: f32) {
    let (mid, u, t) = (cx.mid, cx.u, cx.t);
    let on = |v: Vec2| mid + v * u;
    let [fire, _, gold] = cx.look.glow.map(rgb);
    let (sung, past) = (rgb(cx.look.sung), rgb(cx.look.past));
    let (ch, wood) = (w * 0.62, holo::mix(fire, Color32::BLACK, 0.72));
    let top = base.y - ch;
    let n = 6usize;
    let sw = w / n as f32 * 0.84;
    for i in 0..n {
        let x = base.x + ((i as f32 + 0.5) / n as f32 - 0.5) * w * 0.9;
        let tall = 70.0 + 30.0 * rnd(i + (side as i32 + 2) as usize * 9, 101);
        let c = vec2(x, top - tall / 2.0 + 6.0);
        cx.out.fill(&rounded(on(c), vec2(sw, tall) * u, sw * 0.3 * u), holo::a(holo::mix(past, Color32::BLACK, 0.22), 1.0));
        cx.out.stroke(&[on(c + vec2(-sw * 0.25, -tall * 0.45)), on(c + vec2(-sw * 0.25, tall * 0.4))], false, 2.0 * u, holo::a(holo::mix(past, Color32::WHITE, 0.4), 0.5));
        for band in [-0.2, 0.25] {
            cx.out.stroke(&[on(c + vec2(-sw / 2.0, tall * band)), on(c + vec2(sw / 2.0, tall * band))], false, 3.0 * u, holo::a(Color32::BLACK, 0.45));
        }
        // (A fuse with a spark on two of them.)
        if i == 1 || i == 4 {
            let tip = vec2(x + side * -16.0, top - tall - 34.0);
            let wire: Vec<Pos2> = [vec2(x, top - tall + 6.0), vec2(x + 4.0, top - tall - 16.0), tip].iter().map(|v| on(*v)).collect();
            cx.out.stroke(&wire, false, 2.2 * u, holo::a(Color32::from_gray(150), 0.9));
            let flick = 0.8 + 0.2 * (t * 1.3 + i as f32 * 2.0).sin();
            cx.out.haze(holo::a(gold, 0.55 * flick), &|s| haze_ring(on(tip), (4.0 + 20.0 * s) * u));
            cx.out.fill(&circle(on(tip), 3.2 * u), holo::a(holo::mix(sung, Color32::WHITE, 0.5), 1.0));
        }
    }
    let body = rounded(on(vec2(base.x, top + ch / 2.0)), vec2(w, ch) * u, 5.0 * u);
    cx.out.fill(&body, holo::a(wood, 1.0));
    for k in 1..3 {
        let y = top + ch * k as f32 / 3.0;
        cx.out.stroke(&[on(vec2(base.x - w / 2.0, y)), on(vec2(base.x + w / 2.0, y))], false, 2.0 * u, holo::a(holo::mix(fire, Color32::BLACK, 0.9), 0.9));
    }
    cx.out.stroke(&body, true, 1.6 * u, holo::a(holo::mix(fire, sung, 0.2), 0.4));
    let tnt = text(Face::Heavy, "TNT");
    let size = w * 0.5 / tnt.width.max(0.3);
    let c = vec2(base.x, top + ch / 2.0);
    cx.out.word(&tnt, size * u, holo::a(sung, 0.92), Blur::None, &|_, _| Some(STILL), &|v| Some(on(c + v * size)));
}

/// A dynamite store: a bare concrete wall in panels, a band of hazard stripes along the floor, a
/// dynamite fuse running corner to corner behind the words with its spark going down it as the
/// song goes, and a small crate at each foot.
pub(super) fn blast(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let [fire, red, gold] = cx.look.glow.map(rgb);
    let sung = rgb(cx.look.sung);
    let power = feel(cx, t);
    let wall = holo::mix(rgb(cx.look.ground), rgb(cx.look.past), 0.12);
    cx.ground(wall);
    // Light leaks out through the fractured concrete beside the crates.
    for s in [-1.0, 1.0] {
        let base = vec2(s * half.x * 0.85, half.y * 0.82);
        cx.out.haze(holo::a(fire, 0.45), &|r| ellipse(on(base), half * vec2(0.54, 1.25) * r * u, 24));
        for i in 0..5 {
            let dir = Vec2::angled(-0.88 - i as f32 * 0.36);
            let path = std::array::from_fn::<_, 15, _>(|j| {
                let f = j as f32 / 14.0;
                let crack = dir * (0.32 + 0.66 * rnd(i, 3)) * f + dir.rot90() * (rnd(i * 15 + j, 4) - 0.5) * 0.085;
                on(base + crack * vec2(s, 1.0) * half.y.min(half.x))
            });
            cx.out.stroke(&path, false, 9.0 * u, holo::a(Color32::BLACK, 0.72));
            cx.out.stroke(&path, false, 2.8 * u, holo::a(fire, 0.55 + 0.27 * (t * 0.42 + i as f32).sin()));
        }
    }
    // (Panels of poured concrete: seams, and a dark edge all round.)
    let seam = holo::a(Color32::BLACK, 0.35);
    let step = half.y * 0.8;
    for i in -6..=6 {
        let x = i as f32 * step * 1.4;
        cx.out.stroke(&[on(vec2(x, -half.y)), on(vec2(x, half.y))], false, 1.6 * u, seam);
    }
    for y in [-0.45 * half.y, 0.3 * half.y] {
        cx.out.stroke(&[on(vec2(-half.x, y)), on(vec2(half.x, y))], false, 1.6 * u, seam);
    }
    // (The fuse: from the top left to the bottom right; burnt behind the spark, whole before it.)
    let total = cx.score.phrases.last().map_or(180.0, |p| p.until).max(30.0);
    let (a, b) = (vec2(-half.x, -half.y), vec2(half.x, half.y - 54.0));
    let spark = (t / total).clamp(0.0, 1.0);
    let cord = |x: f32| a + (b - a) * x + vec2(-(b - a).y, (b - a).x).normalized() * 5.0 * (x * 90.0).sin();
    let path = |from: f32, to: f32| -> Vec<Pos2> { (0..=24).map(|i| on(cord(mix(from, to, i as f32 / 24.0)))).collect() };
    cx.out.stroke(&path(spark, 1.0), false, 6.0 * u, holo::a(Color32::from_gray(150), 0.5));
    cx.out.stroke(&path(0.0, spark), false, 3.4 * u, holo::a(Color32::BLACK, 0.5));
    let head = on(cord(spark));
    // A spray of cinders follows the moving tip, with each arc falling under gravity.
    for i in 0..18 {
        let age = (t * (0.58 + 0.31 * rnd(i, 2)) + rnd(i, 9)).fract();
        let v = Vec2::angled(-0.2 - 2.8 * rnd(i, 5)) * (62.0 + 92.0 * rnd(i, 6));
        let pos = |f: f32| head + (v * f + vec2(0.0, 192.0 * f * f)) * u;
        cx.out.stroke(&[pos(age), pos((age - 0.075).max(0.0))], false, 2.9 * u, holo::a(holo::mix(gold, red, age), 0.95 * (1.0 - age)));
    }
    cx.out.haze(holo::a(gold, 0.4), &|s| haze_ring(head, (8.0 + 40.0 * s) * u));
    cx.out.fill(&circle(head, 5.0 * u), holo::a(holo::mix(sung, Color32::WHITE, 0.5), 1.0));
    // (The band of hazard stripes along the floor.)
    let (top, bottom) = (half.y - 54.0, half.y + 6.0);
    cx.out.fill(&[on(vec2(-half.x - 80.0, top)), on(vec2(half.x + 80.0, top)), on(vec2(half.x + 80.0, bottom)), on(vec2(-half.x - 80.0, bottom))], holo::a(Color32::BLACK, 0.9));
    let pitch = 80.0;
    for i in 0..=((2.0 * half.x + 160.0) / pitch) as i32 + 1 {
        let x0 = -half.x - 80.0 + i as f32 * pitch;
        cx.out.fill(&[on(vec2(x0, top)), on(vec2(x0 + 40.0, top)), on(vec2(x0 - 18.0, bottom)), on(vec2(x0 - 58.0, bottom))], holo::a(sung, 0.7));
    }
    for y in [top, bottom - 6.0] {
        cx.out.stroke(&[on(vec2(-half.x - 80.0, y)), on(vec2(half.x + 80.0, y))], false, 1.6 * u, holo::a(fire, 0.6));
    }
    cx.out.haze(holo::a(red, 0.16 * power), &|x| ellipse(on(vec2(0.0, half.y)), vec2(half.x * (0.7 + 0.5 * x), 110.0 * (0.5 + x)) * u, 20));
    // (A small crate at each foot, below the words.)
    let w = (half.x * 0.17).min(150.0);
    for s in [-1.0, 1.0] {
        crate_of(cx, vec2(s * (half.x - w * 0.62 - 20.0), top + 4.0), w, s);
    }
}
