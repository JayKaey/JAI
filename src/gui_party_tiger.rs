//! Eye of the Tiger's own show (`party_shows`): its style and what stands behind it.

use super::backdrops::ellipse;
use super::super::draw::{haze_ring, rod};
use super::*;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

/// A word of a phrase laid out with the others: which word of the song it is, its letters, where
/// its middle stands (units) and how large it is.
pub(super) struct Laid {
    pub j: usize,
    pub text: Rc<Text>,
    pub at: Vec2,
    pub size: f32,
}

/// The words of `phrase` in capitals as a block at most `wide` by `high` about `y` (as `block`
/// lays them), every word with its own place.
pub(super) fn laid(cx: &Cx, phrase: usize, [wide, high, lead, y]: [f32; 4]) -> Vec<Laid> {
    let (face, p) = (cx.face(), &cx.score.phrases[phrase]);
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(words.len());
    for (range, size, dy) in block(face, &words, wide, high, lead) {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            out.push(Laid { j: p.first + i, text: own, at: vec2(x, y + dy), size });
        }
    }
    out
}

/// The three claws of one word's slash: where each line passes (units), and the way they all go.
fn claws(l: &Laid) -> ([Vec2; 3], Vec2) {
    let a = 0.95 + 0.5 * rnd(l.j, 81);
    let dir = vec2(if rnd(l.j, 82) < 0.5 { a.cos() } else { -a.cos() }, a.sin());
    let across = vec2(-dir.y, dir.x);
    let space = (l.text.width * l.size / 5.0).clamp(0.3 * l.size, 0.5 * l.size);
    ([0, 1, 2].map(|k| l.at + across * (k as f32 - 1.0) * space + dir * (k as f32 - 1.0) * 0.12 * space), dir)
}

/// Three claw marks tear the dark open and the word burns through them: each claw rips across
/// as the word is sung, its tear glowing at the edges, and the word, cut along them and slipped
/// apart, settles from white-hot to orange. Words sung stand in the light colour with their
/// scratches; the words to come are scratches of an outline.
pub(super) fn claw(cx: &mut Cx, phrase: usize) {
    let (score, t, u, fade, half, kick) = (cx.score, cx.t, cx.u, cx.fade, cx.half, cx.kick);
    let p = &score.phrases[phrase];
    let [sung, past, next, depth, ground] = [cx.look.sung, cx.look.past, cx.look.next, cx.look.depth, cx.look.ground].map(rgb);
    let hot = holo::mix(sung, if cx.bright() { Color32::BLACK } else { Color32::WHITE }, 0.6);
    let laid = laid(cx, phrase, [(half.x * 1.5).min(1360.0), (half.y * 1.15).min(860.0), 1.0, 0.0]);
    // (Every stab shakes the whole line, a hair, along the way it tore.)
    let last = score.words.partition_point(|w| w.from <= t).saturating_sub(1);
    let hit = if score.words[last].phrase == phrase { t - score.words[last].from } else { 9.0 };
    let mid = cx.mid + Vec2::angled(TAU * rnd(last, 90)) * 5.5 * u * (-hit * 24.0).exp();
    let on = |v: Vec2| mid + v * u;
    let heat_of = |j: usize| {
        let w = &score.words[j];
        if t < w.to + 0.08 { 1.0 } else { (-(t - w.to - 0.08) / 0.55).exp() }
    };
    // (The gashes first, so no word is dimmed by another's.)
    for l in laid.iter().filter(|l| t >= score.words[l.j].from) {
        let (since, heat, size) = (t - score.words[l.j].from, heat_of(l.j), l.size);
        let (centres, dir) = claws(l);
        let across = vec2(-dir.y, dir.x);
                let open = 0.45 + 0.55 * (-since * 7.0).exp();
        for (k, c) in centres.iter().enumerate() {
            let s = smooth((since - 0.03 * k as f32) / 0.07);
            if s <= 0.0 {
                continue;
            }
            let long = size * if k == 1 { 1.0 } else { 0.8 };
            let spine = |x: f32| *c + dir * long * (2.0 * x - 1.0) + across * 0.05 * long * (PI * x).sin();
            let width = |x: f32| 0.15 * size * open * (PI * x).sin().max(0.0).powf(0.8);
            let n = 18;
            let side = |sign: f32| -> Vec<Pos2> { (0..=n).map(|i| { let x = s * i as f32 / n as f32; on(spine(x) + across * sign * width(x)) }).collect() };
            let (left, right) = (side(1.0), side(-1.0));
            let gash: Vec<Pos2> = left.iter().chain(right.iter().rev()).copied().collect();
            cx.out.fill(&gash, holo::a(ground, (0.55 + 0.3 * heat) * fade));
            let edge = holo::a(holo::mix(sung, hot, heat), (0.4 + 0.6 * heat) * fade);
            for line in [&left, &right] {
                cx.out.stroke(line, false, 9.0 * u, holo::a(sung, 0.12 * heat * fade));
                cx.out.stroke(line, false, 2.0 * u, edge);
            }
            // (Sparks from the rip: along the claw both ways, cooling.)
            for q in 0..5 {
                let n = l.j * 29 + k * 5 + q;
                let life = (since - 0.03 * k as f32) / (0.3 + 0.3 * rnd(n, 83));
                if life <= 0.0 || life >= 1.0 {
                    continue;
                }
                let from = spine(rnd(n, 84));
                let way = dir * if rnd(n, 85) < 0.5 { 1.0 } else { -1.0 } + across * (rnd(n, 86) - 0.5);
                let pos = |q: f32| from + way * 240.0 * q * (2.0 - q) * size / 150.0;
                cx.out.fill(&rod(on(pos((life - 0.06).max(0.0))), on(pos(life)), (3.2 * (1.0 - life) + 0.8) * u), holo::a(holo::mix(hot, sung, life), (1.0 - life) * fade));
            }
        }
    }
    for l in &laid {
        let w = &score.words[l.j];
        let (since, at) = (t - w.from, l.at);
        if since < 0.0 {
            let size = l.size;
            cx.out.outline(&l.text, size * u, holo::a(next, 0.6 * fade * smooth((t - p.from) / 0.3)), 1.5 * u, 1.0, &|v| Some(on(at + v * size)));
            continue;
        }
        let heat = heat_of(l.j);
        let size = l.size * (1.0 + 0.2 * (1.0 - spring(since, 0.17, 0.55)));
        let [up, down] = l.text.reach();
        let onto = |v: Vec2| Some(on(at + v * size));
        if heat > 0.02 {
            let round = vec2(l.text.width / 2.0 + 0.45, (up + down) / 2.0 + 0.3) * size * u;
            cx.out.haze(holo::a(sung, (0.2 + 0.2 * kick) * heat * fade), &|x| ellipse(on(at), round * (0.7 + 0.6 * x), 24));
        }
        // (Cold, it is the light colour; burning, orange with a white-hot head.)
        let body = holo::mix(past, sung, heat);
        let (top, low) = (holo::mix(body, hot, heat), holo::mix(holo::mix(body, depth, 0.5 * heat), ground, 0.22 * (1.0 - heat)));
        let mark = cx.out.mark();
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, low, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, smooth(since / 0.03) * fade), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
        // (Cut along the three claws and slipped along them, a little for good.)
        let (centres, dir) = claws(l);
        let gap = size * (0.02 + 0.16 * (-since * 6.0).exp());
        let lines: Vec<(Pos2, Vec2)> = centres.iter().map(|c| (on(*c), dir)).collect();
        let apart = (dir * 0.9 + vec2(-dir.y, dir.x) * 0.4) * gap / 2.0 * u;
        cx.out.cut(mark, &lines, &|code, q| (0..3).fold(q, |q, k| if code >> k & 1 == 1 { q - apart } else { q + apart }));
    }
}

/// Where the light of the ring falls: the lamp's place (units), how bright the ring is now and
/// how far the lamp swings (0-1).
fn light(cx: &Cx) -> (f32, f32, f32) {
    use crate::party_styles::Part;
    let t = cx.t;
    let part = cx.score.part(t);
    let flicker = if t < 2.4 { 1.0 - 0.55 * ((t * 23.0).sin() * (t * 7.3).sin()).max(0.0) } else { 1.0 };
    let (lamp, swing) = match part {
        Part::Intro { left } => ((0.3 + 0.7 * smooth(1.0 - left.min(8.0) / 8.0)) * flicker, 0.0),
        Part::Verse => (0.7, 0.0),
        Part::Chorus => (1.0, 0.0),
        Part::Break { long, into } if long > 6.0 => (0.95, smooth(into / 0.8) * smooth((long - into) / 0.6)),
        Part::Break { .. } => (0.6, 0.0),
        Part::Outro { since } => (1.0 - 0.85 * smooth(since / 6.0), 0.0),
    };
    let swung = swing * (t * TAU / 2.2).sin() * 0.3 * cx.half.x;
    (swung, lamp, swing)
}

/// A tapered blade of a stripe: from `from` along `dir` for `long`, bending by `bend`, `wide`
/// at its thickest.
fn stripe(from: Pos2, dir: Vec2, long: f32, bend: f32, wide: f32) -> Vec<Pos2> {
    let across = vec2(-dir.y, dir.x);
    let spine = |s: f32| from + dir * long * s + across * bend * long * (TAU * s).sin();
    let half = |s: f32| wide * (PI * s.powf(0.8)).sin().max(0.0) / 2.0;
    let up: Vec<Pos2> = (0..=9).map(|i| { let s = i as f32 / 9.0; spine(s) + across * half(s) }).collect();
    let down: Vec<Pos2> = (0..=9).rev().map(|i| { let s = i as f32 / 9.0; spine(s) - across * half(s) }).collect();
    up.into_iter().chain(down).collect()
}

/// A boxing ring under one hard light: the canvas, the ropes and posts in perspective, the lamp
/// above with its pool of light that flares on the hits, and stripes in the dark beyond that
/// light up one after another like a tiger prowling in the breaks. In a long break the lamp
/// swings and a tiger's eyes open in the dark.
pub(super) fn ring(cx: &mut Cx) {
    use crate::party_styles::Part;
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (sung, depth) = (rgb(cx.look.sung), rgb(cx.look.depth));
    let [warm, _, white] = cx.look.glow.map(rgb);
    let (swung, lamp, swing) = light(cx);
    let part = cx.score.part(t);
    let flare = 0.3 * kick * lamp;
    let prowl = match part {
        Part::Break { long, into } => (if long > 6.0 { 1.0 } else { 0.55 }) * smooth(into / 0.5),
        Part::Intro { .. } => 0.3,
        Part::Chorus => 0.12,
        _ => 0.2,
    };
    // (The stripes: along the top and down both sides, a band of light walking across them.)
    let bar = (t / 4.4).fract() * 2.5 - 1.25;
    // (A narrow screen has fewer and slimmer ones.)
    let (step, slim) = ((889.0 / half.x).round().max(1.0) as usize, (half.x / 700.0).min(1.0));
    for i in (0..30usize).filter(|i| i % step == 0) {
        let top = i < 18;
        let x = if top { (i as f32 / 17.0 * 2.0 - 1.0) * 1.05 + (rnd(i, 1) - 0.5) * 0.08 } else { (if i % 2 == 0 { -1.0 } else { 1.0 }) * (0.8 + 0.28 * rnd(i, 2)) };
        let y = if top { -1.0 - 0.1 * rnd(i, 3) } else { -0.55 + 0.9 * rnd(i, 4) };
        let tilt = (rnd(i, 5) - 0.5) * 0.9 + if top { 0.0 } else { (x.signum() * -0.5) * 0.7 };
        let dir = Vec2::angled(FRAC_PI_2 + tilt);
        let long = (0.34 + 0.36 * rnd(i, 6)) * half.y;
        let lit = (-((x - bar) / 0.2).powi(2)).exp();
        let alpha = (0.1 + 0.1 * kick * lamp + (0.6 * lit * prowl) + 0.06 * lamp) * smooth(0.5 + t / 3.0).min(1.0);
        let blade = stripe(on(x * half.x, y * half.y), dir, long * u, (rnd(i, 7) - 0.5) * 0.35, (11.0 + 14.0 * rnd(i, 8)) * u * slim);
        cx.out.fill(&blade, holo::a(holo::mix(depth, sung, 0.25 + 0.5 * lit), alpha.min(0.7)));
    }
    // (The ring: a point of its floor, `n` across (-1 to 1) and `z` away (0 near, 1 far) at a
    // height `h` above it.)
    let (horizon, near) = (-0.1 * half.y, 1.2 * half.y);
    let at = |n: f32, z: f32, h: f32| {
        let s = 1.0 / (1.0 + 1.5 * z);
        on(n * half.x.max(0.5 * half.y) * s * 1.05, horizon + (near - horizon) * s - h * 0.95 * half.y * s)
    };
    let floor: Vec<Pos2> = [(-1.0, 0.0), (1.0, 0.0), (1.0, 1.0), (-1.0, 1.0)].into_iter().map(|(n, z)| at(n, z, 0.0)).collect();
    cx.out.fill(&floor, holo::a(white, 0.035 * lamp));
    cx.out.stroke(&floor, true, 1.6 * u, holo::a(white, 0.18 * lamp));
    // (A ring painted on the canvas.)
    let emblem: Vec<Pos2> = (0..48).map(|k| at(0.55 * (k as f32 * TAU / 48.0).cos(), 0.5 + 0.35 * (k as f32 * TAU / 48.0).sin(), 0.0)).collect();
    cx.out.stroke(&emblem, true, 2.0 * u, holo::a(sung, 0.1 * lamp));
    // (The pool of light the lamp throws, and the cone over it.)
    let pool = at(swung * 1.4 / half.x, 0.5, 0.0);
    let radius = vec2(0.55 * half.x.max(0.5 * half.y), 0.17 * half.y) * u;
    let lamp_at = on(swung, -half.y * 0.97);
    cx.out.haze(holo::a(holo::mix(white, warm, 0.25), (0.16 * lamp + flare) * 0.8), &|x| ellipse(pool, radius * (0.55 + 0.7 * x), 28));
    cx.out.haze(holo::a(white, 0.1 * lamp + flare * 0.6), &|x| ellipse(pool, radius * (0.2 + 0.4 * x), 20));
    let cone = (0.04 * lamp + 0.1 * flare) * (1.0 + 0.5 * swing);
    cx.out.net(5, 6, &|a, b| {
        let side = a * 2.0 - 1.0;
        let x = lamp_at.x + (pool.x - lamp_at.x) * b + side * (10.0 + b * radius.x * 0.8 / u) * u;
        (Pos2::new(x, lamp_at.y + (pool.y - lamp_at.y) * b), holo::a(white, (1.0 - side.abs().powi(3)) * cone * (1.0 - 0.55 * b)))
    });
    // (The ropes, three on each of the sides and the far one, shaking on the hits; posts with pads.)
    let shake = 5.0 * kick * u;
    let rope = |cx: &mut Cx, from: Pos2, to: Pos2, colour: Color32, k: usize| {
        let pts: Vec<Pos2> = (0..=14).map(|i| { let s = i as f32 / 14.0; from + (to - from) * s + vec2(0.0, (s * 9.0 + k as f32 * 2.0 + t * 20.0).sin() * shake * (PI * s).sin()) }).collect();
        cx.out.stroke(&pts, false, 7.0 * u, holo::a(colour, 0.06 * lamp));
        cx.out.stroke(&pts, false, 2.2 * u, holo::a(colour, 0.42 * lamp));
    };
    for (k, h) in [0.32, 0.56, 0.8].into_iter().enumerate() {
        let colour = if k == 2 { sung } else { holo::mix(white, sung, 0.25) };
        for n in [-1.0, 1.0] {
            rope(cx, at(n, 0.0, h), at(n, 1.0, h), colour, k);
        }
        rope(cx, at(-1.0, 1.0, h), at(1.0, 1.0, h), colour, k);
    }
    for (n, z) in [(-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (foot, top) = (at(n, z, 0.0), at(n, z, 0.9));
        let wide = 24.0 / (1.0 + 1.5 * z) * u;
        cx.out.fill(&rod(foot, top, wide), holo::a(depth, 0.35 * lamp));
        cx.out.stroke(&[foot, top], false, 2.0 * u, holo::a(sung, 0.35 * lamp));
        for h in [0.32, 0.56, 0.8] {
            let pad = at(n, z, h);
            cx.out.fill(&rounded(pad, vec2(wide * 1.5, 0.09 * half.y * u / (1.0 + 1.5 * z)), 4.0 * u), holo::a(sung, 0.28 * lamp));
        }
    }
    // (The lamp itself, and its cord.)
    cx.out.stroke(&[on(swung, -half.y), lamp_at], false, 1.4 * u, holo::a(white, 0.25 * lamp));
    cx.out.haze(holo::a(white, (0.32 * lamp + flare) * 0.9), &|x| haze_ring(lamp_at, (40.0 + 150.0 * x) * u));
    cx.out.fill(&ellipse(lamp_at, vec2(26.0, 7.0) * u, 16), holo::a(white, (0.5 + 0.5 * lamp).min(1.0)));
    // (A tiger's eyes open in the dark through a long break, following the light.)
    if let Part::Break { long, into } = part {
        let open = if long > 6.0 { smooth((into - 0.4) / 0.8) * smooth((long - into - 0.2) / 0.6) } else { 0.0 };
        let blink = 1.0 - smooth(1.0 - ((t * 0.37).fract() - 0.5).abs() * 40.0).clamp(0.0, 1.0) * 0.9;
        if open > 0.01 {
            let centre = vec2(bar.clamp(-0.8, 0.8) * half.x, -0.62 * half.y);
            for side in [-1.0, 1.0] {
                let eye = centre + vec2(side * 70.0, 0.0);
                let shape = ellipse(on(eye.x, eye.y), vec2(34.0, 12.0 * open * blink) * u, 20);
                cx.out.haze(holo::a(sung, 0.3 * open), &|x| haze_ring(on(eye.x, eye.y), (30.0 + 60.0 * x) * u));
                cx.out.fill(&shape, holo::a(holo::mix(sung, Color32::WHITE, 0.45), 0.85 * open));
                cx.out.fill(&ellipse(on(eye.x, eye.y), vec2(4.0, 12.0 * open * blink) * u, 10), holo::a(Color32::BLACK, 0.9 * open));
            }
        }
    }
}
