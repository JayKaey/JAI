//! What stands behind all the words of a song that has a show of its own (`party_shows`,
//! `Score::backdrop`): under every line and between them, in the song's own colours, kept to the
//! edges and faint enough that the words stay what is read.

use super::super::draw::{haze_ring, rod};
use super::*;
use crate::party_styles::Backdrop;
use std::f32::consts::{PI, TAU};

pub(super) fn paint(cx: &mut Cx, backdrop: Backdrop) {
    match backdrop {
        Backdrop::Inferno => inferno(cx),
        Backdrop::Record => record(cx),
        Backdrop::Paint => paint_black(cx),
        Backdrop::Table => table(cx),
        Backdrop::Stage => stage(cx),
    }
}

/// From `a` to `b` as `x` goes from 0 to 1.
fn blend(a: Color32, b: Color32, x: f32) -> Color32 {
    let x = x.clamp(0.0, 1.0);
    let c = |a: u8, b: u8| mix(f32::from(a), f32::from(b), x) as u8;
    Color32::from_rgb(c(a.r(), b.r()), c(a.g(), b.g()), c(a.b(), b.b()))
}

/// An ellipse of `n` points about `c`, `r` across and down (points).
pub(super) fn ellipse(c: Pos2, r: Vec2, n: usize) -> Vec<Pos2> {
    (0..n).map(|k| c + Vec2::angled(k as f32 * TAU / n as f32) * r).collect()
}

/// A beam from `from` along `dir` (units) for `reach`, widening as it goes, brightest along its
/// middle, as strong as `strong` where it starts.
fn beam(cx: &mut Cx, from: Vec2, dir: Vec2, reach: f32, spread: f32, colour: Color32, strong: f32) {
    let (mid, u) = (cx.mid, cx.u);
    let side = vec2(dir.y, -dir.x);
    cx.out.net(3, 6, &|a, b| (mid + (from + dir * b * reach + side * (a * 2.0 - 1.0) * (12.0 + b * reach * spread)) * u, holo::a(colour, (1.0 - (a * 2.0 - 1.0).abs()).powf(1.5) * strong * (1.0 - 0.6 * b))));
}

/// Flames along the bottom of the screen, taller as the song kicks, embers rising from them.
fn inferno(cx: &mut Cx) {
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (base, [hot, red, gold]) = (rgb(cx.look.sung), cx.look.glow.map(rgb));
    cx.out.haze(holo::a(red, 0.4 + 0.3 * kick), &|x| ellipse(on(0.0, half.y), vec2(half.x * (0.7 + 0.6 * x), 240.0 * (0.6 + 0.8 * x)) * u, 20));
    let n = 13;
    for k in 0..n {
        let x0 = ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0) * half.x * 1.05 + 24.0 * (t * 0.7 + k as f32).sin();
        let wide = 2.6 * half.x / n as f32;
        let tall = (140.0 + 130.0 * rnd(k, 1)) * (0.8 + 0.2 * (t * (3.0 + 2.0 * rnd(k, 2)) + k as f32).sin() + 0.45 * kick);
        cx.out.net(3, 9, &|a, b| {
            let sway = 30.0 * b * b * (t * 4.2 + b * 3.0 + k as f32 * 1.7).sin();
            let at = on(x0 + sway + (a * 2.0 - 1.0) * wide * 0.5 * (1.0 - b).powf(0.7), half.y + 10.0 - b * tall);
            let c = if b < 0.3 { blend(base, gold, b / 0.3) } else if b < 0.6 { blend(gold, hot, (b - 0.3) / 0.3) } else { blend(hot, red, (b - 0.6) / 0.4) };
            (at, holo::a(c, (1.0 - (a * 2.0 - 1.0).abs()).powf(0.7) * (1.0 - b).powf(1.2) * 0.6))
        });
    }
    for k in 0..48 {
        let life = (t * (0.16 + 0.12 * rnd(k, 3)) + rnd(k, 4)).fract();
        let at = on((rnd(k, 5) * 2.0 - 1.0) * half.x + 60.0 * (t * 1.3 + k as f32).sin() * life, half.y - life * half.y * 1.5);
        let (r, strong) = ((2.0 + 2.5 * rnd(k, 6)) * u, (1.0 - life) * smooth(life * 8.0));
        cx.out.haze(holo::a(hot, 0.4 * strong), &|x| haze_ring(at, r * (1.0 + 4.0 * x)));
        cx.out.fill(&haze_ring(at, r), holo::a(base, strong));
    }
}

/// Golden beams from above sweeping slowly over a dark stage, dust drifting in their light, a
/// pool of it where each falls.
fn spotlights(cx: &mut Cx) {
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let gold = rgb(cx.look.glow[2]);
    let reach = half.y * 2.0 + 80.0;
    let beams: Vec<(Vec2, Vec2)> = (0..4)
        .map(|k| {
            let a = (k as f32 / 3.0 - 0.5) * -0.7 + 0.3 * (t * (0.21 + 0.05 * k as f32) + k as f32 * 1.9).sin();
            (vec2((k as f32 / 3.0 * 2.0 - 1.0) * half.x * 0.8, -half.y - 80.0), vec2(a.sin(), a.cos()))
        })
        .collect();
    for &(from, dir) in &beams {
        beam(cx, from, dir, reach, 0.2, gold, 0.2 + 0.08 * kick);
        let land = from + dir * ((half.y * 0.9 - from.y) / dir.y);
        cx.out.haze(holo::a(gold, 0.16 + 0.08 * kick), &|x| ellipse(mid + land * u, vec2(120.0, 26.0) * (0.4 + 1.2 * x) * u, 20));
    }
    for k in 0..90 {
        let (from, dir) = beams[k % beams.len()];
        let b = (rnd(k, 11) + t * 0.02 * (1.0 + rnd(k, 12))).fract();
        let across = (rnd(k, 13) * 2.0 - 1.0) * 0.8 + 0.2 * (t * 0.5 + k as f32).sin();
        let at = from + dir * b * reach + vec2(dir.y, -dir.x) * across * (12.0 + b * reach * 0.2);
        let glint = 0.3 + 0.7 * (t * (1.0 + 2.0 * rnd(k, 14)) + k as f32).sin().abs();
        cx.out.fill(&haze_ring(mid + at * u, (1.2 + 1.6 * rnd(k, 15)) * u), holo::a(gold, 0.5 * glint * (1.0 - 0.5 * b)));
    }
}

/// A row of coloured doors behind the words, painted black one after another as the song goes on,
/// stroke by stroke from the top, the wet black running.
fn paint_black(cx: &mut Cx) {
    const DOORS: [[u8; 3]; 5] = [[0xD0, 0x1C, 0x22], [0xF0, 0x9A, 0x1A], [0x2A, 0x6C, 0xD8], [0x2E, 0x9E, 0x4A], [0xE8, 0xC8, 0x2A]];
    // (The red one first.)
    const ORDER: [f32; 5] = [0.0, 3.0, 1.0, 4.0, 2.0];
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    // (All of them black by four fifths of the song.)
    let done = (t / cx.score.phrases.last().map_or(180.0, |p| p.until).max(30.0) * 1.25).clamp(0.0, 1.0);
    let black = rgb(cx.look.ground);
    let wide = half.x * 2.0 / DOORS.len() as f32;
    let (top, bottom) = (-half.y * 0.78, half.y * 0.95);
    let bands = 6;
    let band = (bottom - top) / bands as f32;
    for (k, door) in DOORS.iter().enumerate() {
        let (left, right) = (-half.x + wide * (k as f32 + 0.14), -half.x + wide * (k as f32 + 0.86));
        let paint = holo::a(rgb(*door), 0.3 + 0.08 * kick);
        cx.out.fill(&[on(left, top), on(right, top), on(right, bottom), on(left, bottom)], paint);
        for (y0, y1) in [(top + 30.0, -40.0), (10.0, bottom - 40.0)] {
            cx.out.stroke(&[on(left + 26.0, y0), on(right - 26.0, y0), on(right - 26.0, y1), on(left + 26.0, y1)], true, 2.0 * u, paint);
        }
        let painted = (done * DOORS.len() as f32 - ORDER[k]).clamp(0.0, 1.0);
        for j in 0..bands {
            let x = (painted * bands as f32 - j as f32).clamp(0.0, 1.0);
            if x <= 0.0 {
                break;
            }
            let (y0, y1) = (top - 8.0 + band * j as f32, top + band * (j + 1) as f32 + 10.0);
            let reach = mix(left - 10.0, right + 14.0, smooth(x));
            let edge = |i: usize, y: f32, salt: u32| on(mix(left - 10.0, reach, i as f32 / 10.0), y + 7.0 * (rnd(k * 97 + j * 11 + i, salt) - 0.5));
            let stroke: Vec<Pos2> = (0..=10).map(|i| edge(i, y0, 31)).chain([on(reach + 10.0, mix(y0, y1, 0.5))]).chain((0..=10).rev().map(|i| edge(i, y1, 32))).collect();
            cx.out.fill(&stroke, holo::a(black, 0.97));
            cx.out.stroke(&[on(left, mix(y0, y1, 0.3)), on(reach - 4.0, mix(y0, y1, 0.33))], false, 3.0 * u, holo::a(Color32::WHITE, 0.05));
            // (The wet edge of the newest stroke runs.)
            if x < 1.0 || j + 1 == bands {
                for d in 0..3 {
                    let at = mix(left + 10.0, reach - 10.0, rnd(k * 7 + j * 3 + d, 33));
                    let run = 50.0 * ((t * 0.25 + rnd(k + d, 34)).fract());
                    cx.out.fill(&rod(on(at, y1 - 4.0), on(at, y1 + run), 7.0 * u), holo::a(black, 0.97));
                }
            }
        }
    }
}

/// A black record turning on its deck below the words: its grooves catch the light in two bright
/// spokes that point to the lamp, its golden label turns, the arm lies on it; golden beams sweep
/// over all of it from above.
fn record(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let (c, r) = (vec2(0.0, 0.88 * half.y), vec2(0.98 * half.x, 0.6 * half.y));
    let at = |a: f32, k: f32| mid + (c + Vec2::angled(a) * r * k) * u;
    let ring = |k: f32, n: usize| (0..n).map(|i| at(i as f32 / n as f32 * TAU, k)).collect::<Vec<_>>();
    cx.out.fill(&ring(1.0, 120), Color32::from_rgb(10, 10, 11));
    for k in 0..48 {
        let gap = k % 12 == 0;
        let (grey, strong) = if gap { (6, 0.9) } else { (140, 0.06 + 0.05 * rnd(k, 52)) };
        cx.out.stroke(&ring(0.36 + 0.62 * k as f32 / 47.0, 120), true, if gap { 2.4 } else { 1.0 } * u, holo::a(Color32::from_gray(grey), strong));
    }
    // (The light the grooves catch: two spokes toward the lamp, and the far edge.)
    let light = -FRAC_PI_2 + 0.3 * (t * 0.21).sin();
    for side in [light, light + PI] {
        for (spread, strong) in [(0.22, 0.05), (0.08, 0.09), (0.025, 0.12)] {
            let spoke: Vec<Pos2> = (0..=8).map(|i| at(side - spread + 2.0 * spread * i as f32 / 8.0, 0.98)).chain((0..=8).rev().map(|i| at(side - spread * 0.3 + 0.6 * spread * i as f32 / 8.0, 0.36))).collect();
            cx.out.fill(&spoke, holo::a(Color32::WHITE, strong));
        }
    }
    cx.out.stroke(&(0..=40).map(|i| at(PI + PI * i as f32 / 40.0, 1.0)).collect::<Vec<_>>(), false, 2.0 * u, holo::a(Color32::WHITE, 0.18));
    // (Its label, and what is printed on it turning with it.)
    let gold = rgb(cx.look.mark);
    cx.out.fill(&ring(0.34, 72), holo::mix(gold, Color32::BLACK, 0.25));
    cx.out.fill(&ring(0.31, 72), gold);
    for k in [0.2, 0.26] {
        cx.out.stroke(&ring(k, 64), true, u, holo::a(Color32::BLACK, 0.25));
    }
    let spin = t * 3.49;
    for (from, to, k) in [(0.0, 1.1, 0.235), (1.4, 2.0, 0.235), (3.3, 4.6, 0.15), (3.1, 3.4, 0.275)] {
        let print: Vec<Pos2> = (0..=10).map(|i| at(spin + mix(from, to, i as f32 / 10.0), k)).collect();
        cx.out.stroke(&print, false, 3.0 * u, holo::a(Color32::from_rgb(40, 26, 6), 0.6));
    }
    cx.out.fill(&ring(0.03, 24), Color32::from_rgb(4, 4, 4));
    // (The arm, from its pivot on the deck to the groove it plays.)
    let on = |v: Vec2| mid + v * u;
    let (pivot, stylus) = (vec2(0.86 * half.x, 0.12 * half.y), c + Vec2::angled(-0.62) * r * 0.8);
    let elbow = pivot + (stylus - pivot) * 0.72 + vec2(-26.0, -18.0);
    let silver = Color32::from_rgb(176, 176, 182);
    cx.out.fill(&rod(on(pivot - (elbow - pivot).normalized() * 52.0), on(pivot), 26.0 * u), Color32::from_rgb(60, 60, 64));
    cx.out.fill(&circle(on(pivot), 40.0 * u), Color32::from_rgb(30, 30, 33));
    cx.out.stroke(&circle(on(pivot), 40.0 * u), true, 2.0 * u, holo::a(silver, 0.6));
    cx.out.fill(&rod(on(pivot), on(elbow), 9.0 * u), silver);
    cx.out.fill(&rod(on(elbow), on(stylus), 9.0 * u), silver);
    let way = (stylus - elbow).normalized();
    let side = vec2(way.y, -way.x);
    cx.out.fill(&[on(stylus - way * 10.0 + side * 14.0), on(stylus + way * 26.0 + side * 12.0), on(stylus + way * 26.0 - side * 12.0), on(stylus - way * 10.0 - side * 14.0)], Color32::from_rgb(40, 40, 44));
    spotlights(cx);
}

/// A card table under a lamp: green felt lit in the middle, its padded rail and brass trim
/// about it, stacks of chips, and two dice that jump with the beat.
fn table(cx: &mut Cx) {
    let (mid, u, half, kick) = (cx.mid, cx.u, cx.half, cx.kick);
    let (felt, trim) = (rgb(cx.look.depth), rgb(cx.look.mark));
    cx.ground(Color32::from_rgb(22, 13, 10));
    let (c, r) = (vec2(0.0, -0.15 * half.y), vec2(1.15 * half.x, half.y));
    let lit = |x: f32| holo::mix(holo::mix(felt, Color32::WHITE, 0.1), holo::mix(felt, Color32::BLACK, 0.72), x.powf(1.5));
    cx.out.net(49, 8, &|x, y| (mid + (c + Vec2::angled(x * TAU) * r * y) * u, lit(y)));
    cx.out.stroke(&ellipse(mid + c * u, (r + Vec2::splat(20.0)) * u, 96), true, 24.0 * u, holo::a(Color32::from_rgb(64, 36, 24), 0.5));
    cx.out.stroke(&ellipse(mid + c * u, r * u, 96), true, 3.0 * u, holo::a(trim, 0.6));
    cx.out.haze(holo::a(Color32::from_rgb(255, 236, 190), 0.06), &|x| ellipse(mid + c * u, r * (0.3 + 0.5 * x) * u, 24));
    for (at, n, colour) in [(vec2(-0.86, 0.8), 7, [196, 30, 40]), (vec2(-0.72, 0.88), 4, [30, 70, 180]), (vec2(-0.95, 0.9), 9, [24, 24, 28]), (vec2(0.8, 0.86), 6, [232, 194, 70]), (vec2(0.93, 0.78), 3, [40, 150, 80])] {
        chips(cx, at * half, n, rgb(colour));
    }
    for (k, at) in [vec2(0.5, 0.78), vec2(0.62, 0.84)].into_iter().enumerate() {
        die(cx, at * half - vec2(0.0, 18.0 * kick * (1.0 - 0.3 * k as f32)), 0.2 + 0.5 * k as f32);
    }
}

/// A stack of `n` chips with its foot at `at`, white marks round their edges.
fn chips(cx: &mut Cx, at: Vec2, n: usize, colour: Color32) {
    let (mid, u) = (cx.mid, cx.u);
    let (r, high) = (vec2(40.0, 15.0), 8.0);
    let on = |v: Vec2| mid + v * u;
    let top = at - vec2(0.0, high * n as f32);
    let side = holo::mix(colour, Color32::BLACK, 0.32);
    cx.out.fill(&ellipse(on(at), r * u, 32), side);
    cx.out.fill(&[on(top - vec2(r.x, 0.0)), on(top + vec2(r.x, 0.0)), on(at + vec2(r.x, 0.0)), on(at - vec2(r.x, 0.0))], side);
    let arc = |y: f32, from: f32, to: f32| (0..=12).map(|i| on(vec2(at.x, y) + Vec2::angled(mix(from, to, i as f32 / 12.0)) * r)).collect::<Vec<_>>();
    for k in 0..n {
        let y = at.y - high * k as f32;
        cx.out.stroke(&arc(y, 0.0, PI), false, 1.2 * u, holo::a(Color32::BLACK, 0.5));
        for m in 0..5 {
            let a = PI * (m as f32 + 0.5 + 0.5 * (k % 2) as f32) / 5.5;
            cx.out.stroke(&arc(y - high * 0.5, a - 0.12, a + 0.12), false, high * 0.5 * u, holo::a(Color32::WHITE, 0.85));
        }
    }
    cx.out.fill(&ellipse(on(top), r * u, 32), colour);
    for m in 0..6 {
        let a = TAU * m as f32 / 6.0;
        cx.out.stroke(&(0..=4).map(|i| on(top + Vec2::angled(a + 0.25 * i as f32 / 4.0) * r * 0.74)).collect::<Vec<_>>(), false, 4.0 * u, holo::a(Color32::WHITE, 0.9));
    }
    cx.out.fill(&ellipse(on(top), r * 0.48 * u, 24), holo::mix(colour, Color32::WHITE, 0.15));
}

/// A die seen from above and in front, turned by `turn`: one pip on top.
fn die(cx: &mut Cx, at: Vec2, turn: f32) {
    let (mid, u, s) = (cx.mid, cx.u, 52.0);
    let turn = Rot2::from_angle(turn * 0.3);
    let on = |v: Vec2| mid + (at + turn * (v * s)) * u;
    let faces: [([Vec2; 4], [u8; 3]); 3] = [
        ([vec2(-0.5, 0.0), vec2(0.5, 0.0), vec2(0.5, 0.9), vec2(-0.5, 0.9)], [214, 210, 202]),
        ([vec2(0.5, 0.0), vec2(0.8, -0.45), vec2(0.8, 0.45), vec2(0.5, 0.9)], [160, 156, 150]),
        ([vec2(-0.5, 0.0), vec2(-0.2, -0.45), vec2(0.8, -0.45), vec2(0.5, 0.0)], [248, 246, 240]),
    ];
    for (corners, colour) in faces {
        cx.out.fill(&corners.map(on), rgb(colour));
    }
    let pip = |c: Vec2, r: Vec2| (0..16).map(|k| on(c + Vec2::angled(k as f32 / 16.0 * TAU) * r)).collect::<Vec<_>>();
    cx.out.fill(&pip(vec2(0.15, -0.225), vec2(0.11, 0.06)), Color32::from_rgb(200, 24, 34));
    for c in [vec2(-0.25, 0.2), vec2(0.25, 0.7)] {
        cx.out.fill(&pip(c, Vec2::splat(0.08)), Color32::from_rgb(20, 20, 22));
    }
}

/// A rock stage: coloured beams swinging from above to the beat, smoke along the floor, the
/// crowd's raised hands in front of it.
fn stage(cx: &mut Cx) {
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let on = |p: Vec2| mid + p * u;
    let lights = cx.look.glow.map(rgb);
    for k in 0..6 {
        let from = vec2((k as f32 / 5.0 * 2.0 - 1.0) * half.x * 0.9, -half.y - 40.0);
        let a = ((k % 2) as f32 * 2.0 - 1.0) * (0.25 + 0.35 * (t * 0.9 + k as f32 * 0.7).sin()) + 0.08 * kick * (k as f32 - 2.5);
        let dir = vec2(a.sin(), a.cos());
        beam(cx, from, dir, half.y * 2.1, 0.12, lights[k % 3], 0.17 + 0.12 * kick);
        cx.out.haze(holo::a(lights[k % 3], 0.5), &|x| haze_ring(on(from + dir * 60.0), (8.0 + 30.0 * x) * u));
    }
    for k in 0..9 {
        let x = (rnd(k, 41) * 2.0 - 1.0) * half.x + 80.0 * (t * 0.13 + k as f32).sin();
        let r = 160.0 + 80.0 * rnd(k, 42);
        cx.out.haze(holo::a(lights[1], 0.12 + 0.06 * kick), &|s| ellipse(on(vec2(x, half.y - 60.0)), vec2(r * 1.6, r * 0.6) * (0.3 + 0.9 * s) * u, 20));
    }
    let dark = holo::a(rgb(cx.look.ground), 0.97);
    let n = 16;
    for k in 0..n {
        let x = ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0) * half.x * 1.06 + 12.0 * rnd(k, 43);
        let bob = 14.0 * kick * (0.5 + rnd(k, 44)) + 4.0 * (t * 2.0 + k as f32).sin();
        let head = vec2(x, half.y - 70.0 - bob);
        cx.out.fill(&circle(on(head), 30.0 * u), dark);
        cx.out.fill(&rounded(on(vec2(x, half.y - 10.0 - bob * 0.5)), vec2(110.0, 90.0) * u, 34.0 * u), dark);
        // (Some with a hand up, two fingers raised.)
        if rnd(k, 45) < 0.6 {
            let side = if rnd(k, 46) < 0.5 { -1.0 } else { 1.0 };
            let hand = head + vec2(side * (40.0 + 20.0 * rnd(k, 47)), -110.0 - 50.0 * rnd(k, 48) - 10.0 * kick);
            cx.out.fill(&rod(on(head + vec2(side * 34.0, 30.0)), on(hand), 18.0 * u), dark);
            for finger in [-1.0, 1.0] {
                cx.out.fill(&rod(on(hand), on(hand + vec2(finger * 9.0, -26.0)), 7.0 * u), dark);
            }
            cx.out.fill(&circle(on(hand), 11.0 * u), dark);
        }
    }
}
