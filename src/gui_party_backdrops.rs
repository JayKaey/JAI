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
        Backdrop::Storm => super::storm::storm(cx),
        Backdrop::Blast => super::blast::blast(cx),
        Backdrop::Belfry => super::bell::belfry(cx),
        Backdrop::Ring => super::tiger::ring(cx),
        Backdrop::Aurora => super::north::aurora(cx),
        Backdrop::Night => super::sleep::night(cx),
        Backdrop::Stripes => super::march::stripes(cx),
        Backdrop::Theatre => super::opera::theatre(cx),
        Backdrop::Jungle => super::jungle::jungle(cx),
        Backdrop::Room => super::room::room(cx),
        Backdrop::Speed => super::pulse::speed(cx),
        Backdrop::Grid => super::wire::grid(cx),
        Backdrop::Agitprop => super::agit::agitprop(cx),
        Backdrop::Snowfall => super::frost::snowfall(cx),
        Backdrop::Lounge => super::lounge::lounge(cx),
        Backdrop::Dancefloor => super::disco::dancefloor(cx),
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

/// Paint It, Black's: a red door in a wall of dark brick, painted black over the song in strokes
/// from its top down; the newest stroke runs, and under the black only the gloss on its panels
/// shows them. Its brass stays.
fn paint_black(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let c = Color32::from_rgb;
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let quad = |x0: f32, y0: f32, x1: f32, y1: f32| [on(x0, y0), on(x1, y0), on(x1, y1), on(x0, y1)];
    // (All of it black by four fifths of the song.)
    let done = (t / cx.score.phrases.last().map_or(180.0, |p| p.until).max(30.0) * 1.25).clamp(0.0, 1.0);
    let brick = half.y / 11.0;
    for row in 0..=(2.0 * half.y / brick) as usize + 1 {
        let y = -half.y + row as f32 * brick;
        cx.out.stroke(&[on(-half.x, y), on(half.x, y)], false, 1.5 * u, c(30, 22, 20));
        let mut x = -half.x - if row % 2 == 0 { 0.0 } else { brick * 1.3 };
        while x < half.x {
            cx.out.stroke(&[on(x, y), on(x, y + brick)], false, 1.5 * u, c(30, 22, 20));
            x += brick * 2.6;
        }
    }
    let (h, top) = (half.y * 1.86, -half.y * 0.8);
    let (w, low) = (h * 0.44, top + h);
    let (left, right, stile) = (-w / 2.0, w / 2.0, w * 0.13);
    cx.out.haze(holo::a(c(255, 190, 120), 0.1), &|x| ellipse(on(0.0, top), vec2(w * (0.6 + 0.9 * x), h * (0.25 + 0.4 * x)) * u, 24));
    cx.out.fill(&quad(left - w * 0.08, top - w * 0.08, right + w * 0.08, low), c(52, 48, 46));
    cx.out.fill(&quad(left, top, right, low), c(118, 16, 22));
    let pw = (w - 3.0 * stile) / 2.0;
    let panels: Vec<[f32; 4]> = [(0.07, 0.27), (0.33, 0.62), (0.69, 0.93)].iter().flat_map(|(a, b)| [0.0, 1.0].map(|k| { let x0 = left + stile + k * (pw + stile); [x0, top + a * h, x0 + pw, top + b * h] })).collect();
    // (Light from above: a sunk edge is dark at its top and lit at its foot, the field the other way.)
    let bevel = |cx: &mut Cx, [x0, y0, x1, y1]: [f32; 4], lit: Color32, dark: Color32| {
        let i = pw * 0.14;
        for (a, b, colour) in [(0.0, 0.0, dark), (i, -i, lit)] {
            let (x0, y0, x1, y1) = (x0 + a, y0 + a, x1 + b, y1 + b);
            cx.out.stroke(&[on(x0, y1), on(x0, y0), on(x1, y0)], false, 2.5 * u, colour);
            cx.out.stroke(&[on(x1, y0), on(x1, y1), on(x0, y1)], false, 2.5 * u, if colour == lit { dark } else { lit });
        }
    };
    for panel in &panels {
        bevel(cx, *panel, c(204, 70, 70), c(54, 6, 10));
    }
    // (Black, a stroke at a time from the top, each laid from the left.)
    let bands = 9usize;
    let (band, painted) = (h / bands as f32, done * bands as f32);
    let front = |k: f32| mix(left - 0.3 * w, right + 0.4 * w + 1.6 * band, smooth((painted - k).clamp(0.0, 1.0)));
    let mark = cx.out.mark();
    for k in 0..(painted.ceil() as usize).min(bands) {
        let (y0, y1) = (top + band * (k as f32 - 0.15), top + band * (k as f32 + 1.15));
        super::rock::brush(cx, 900 + k, [left - 0.7 * band, right + 1.6 * band, y0, y1], front(k as f32), c(14, 14, 16), 0.98, 0.3);
    }
    let (x0, x1, y0) = (on(left, 0.0).x, on(right, 0.0).x, on(0.0, top).y);
    cx.out.keep(mark, &|q| (q.x - x0).min(x1 - q.x).min(q.y - y0));
    let mark = cx.out.mark();
    for panel in &panels {
        bevel(cx, *panel, c(78, 78, 84), c(0, 0, 0));
    }
    // (A gloss runs down the wet black.)
    for (x, wide, strong) in [(0.27, 0.07, 0.06), (0.37, 0.02, 0.08)] {
        cx.out.fill(&quad(left + (x - wide / 2.0) * w, top, left + (x + wide / 2.0) * w, low), holo::a(Color32::WHITE, strong));
    }
    let painted_at = |q: Pos2| { let k = (((q.y - mid.y) / u - top) / band).floor(); if k < painted.floor() { 1.0 } else if k < painted { on(front(k), 0.0).x - q.x } else { -1.0 } };
    cx.out.keep(mark, &painted_at);
    // (The wet black runs down over the red.)
    for k in 0..(painted.ceil() as usize).min(bands) {
        for d in 0..3 {
            let n = k * 5 + d;
            let x = mix(left + 0.08 * w, right - 0.08 * w, rnd(n, 35));
            let run = band * (0.15 + 0.6 * rnd(n, 36)) * smooth((painted - k as f32 - 0.4 * rnd(n, 37)) / 0.8);
            if run > 1.0 && on(x, 0.0).x < on(front(k as f32), 0.0).x {
                let y = top + band * (k as f32 + 1.1);
                cx.out.fill(&rod(on(x, y - 4.0), on(x, (y + run).min(low)), (5.0 + 4.0 * rnd(n, 38)) * u), c(14, 14, 16));
            }
        }
    }
    // (The brass: a letter slot on the middle rail and the knob.)
    let slot = top + 0.655 * h;
    cx.out.fill(&quad(-0.17 * w, slot - 0.018 * h, 0.17 * w, slot + 0.018 * h), c(150, 112, 44));
    cx.out.fill(&quad(-0.14 * w, slot - 0.006 * h, 0.14 * w, slot + 0.006 * h), c(26, 18, 8));
    let knob = on(right - stile * 0.55, top + 0.56 * h);
    cx.out.fill(&haze_ring(knob, w * 0.045 * u), c(178, 136, 54));
    cx.out.fill(&haze_ring(knob - vec2(0.3, 0.3) * w * 0.045 * u, w * 0.016 * u), c(255, 232, 166));
}

/// One beat of Back In Black (s): about 94 to the minute.
const BEAT: f32 = 60.0 / 94.0;

/// How the song stands for its stage: how brightly it is lit (0-1), how much of a chorus it is
/// (0-1), how far into a long break (a solo, 0 outside it, 1 within) and whether the riff
/// has begun after the count-in.
struct Rig {
    lit: f32,
    chorus: f32,
    solo: f32,
    riff: bool,
    count: bool,
}

/// Where the song is: the count-in, the riff, a verse, the climb to a chorus, a chorus, a solo,
/// the finale and the lights sweeping down.
fn rig_of(cx: &Cx) -> Rig {
    let (t, ph) = (cx.t, &cx.score.phrases);
    let done = ph.partition_point(|p| p.until <= t);
    let (last, next) = (done.checked_sub(1).map(|i| &ph[i]), ph.get(done));
    let mut chorus = match (last, next) {
        (_, Some(n)) if n.from <= t => f32::from(n.chorus),
        (Some(l), Some(n)) if l.chorus => if n.chorus { 1.0 } else { 1.0 - smooth((t - l.until) / 2.5) },
        _ => 0.0,
    };
    let coming = ph[done..].iter().find(|p| p.chorus).map_or(f32::MAX, |p| p.from - t);
    let pre = if chorus < 1.0 && coming > 0.0 && coming < 6.0 { smooth(1.0 - coming / 6.0) } else { 0.0 };
    let (mut solo, mut riff, mut count) = (0.0, false, false);
    let lit = match cx.score.part(t) {
        crate::party_styles::Part::Intro { .. } => {
            (riff, count) = (t >= 2.6, t < 2.6);
            if count { 0.08 } else { 0.2 + 0.45 * smooth((t - 2.6) / 2.5) }
        }
        crate::party_styles::Part::Outro { since } => {
            let down = 1.0 - 0.9 * smooth((since - 8.0) / 12.0);
            chorus = down;
            down
        }
        crate::party_styles::Part::Break { long, into } if long > 6.0 => {
            solo = smooth(into / 0.8) * smooth((long - into) / 0.8);
            1.0
        }
        _ => 0.3 + 0.7 * chorus.max(0.5 * pre),
    };
    Rig { lit, chorus, solo, riff, count }
}

/// How hard the band hits now (0-1): the riff's stabs in the intro, snare on the second and
/// fourth beat, the kick on the others, the offbeats too in a blaze.
fn rig_hit(t: f32, riff: bool, dense: bool) -> f32 {
    const EIGHTH: f32 = BEAT / 2.0;
    let e = t / EIGHTH;
    let k0 = e.floor() as i32;
    (0..4)
        .map(|d| {
            let k = k0 - d;
            if k < 0 {
                return 0.0;
            }
            let w = if riff {
                [1.0, 0.0, 0.0, 0.8, 0.9, 0.0, 0.7, 0.0][k as usize % 8]
            } else {
                match k % 8 {
                    2 | 6 => 1.0,
                    0 | 4 => 0.65,
                    _ if dense => 0.3,
                    _ => 0.0,
                }
            };
            w * (-(e - k as f32) * EIGHTH * 9.0).exp()
        })
        .fold(0.0, f32::max)
}

/// A lamp of the rig over the stage: where it hangs, which way it shines (unit), how strongly
/// (0-1 of its beam), how brightly its head burns and in which colour.
struct Lamp {
    x: f32,
    dir: Vec2,
    strong: f32,
    burn: f32,
    colour: Color32,
}

/// The five lamps of the truss: they fan out, sweep faster and wider the more the stage is lit,
/// take turns in the solo, and flash one by one on the count-in's clicks.
fn rig_lamps(cx: &Cx, rig: &Rig, h: f32) -> Vec<Lamp> {
    let (half, t) = (cx.half, cx.t);
    let [ember, _, gold] = cx.look.glow.map(rgb);
    let eighth = (t / (BEAT / 2.0)) as usize;
    let click = (t / BEAT) as usize % 5;
    (0..5)
        .map(|k| {
            let f = k as f32 / 4.0;
            let swing = (0.12 + 0.3 * rig.lit + 0.25 * rig.solo) * (t * (0.45 + 1.1 * rig.lit + 0.9 * rig.solo) + k as f32 * 1.7).sin();
            let a = (f - 0.5) * -0.55 + swing;
            let turn = if (eighth + k) % 2 == 0 { 1.0 } else { 0.2 };
            let gate = mix(1.0, turn, rig.solo);
            let strong = ((0.03 + 0.19 * rig.lit + 0.1 * rig.solo) * (0.85 + 0.3 * h + 0.2 * cx.loud(0.8)) * gate).min(0.4);
            let flash = if rig.count && k == click { 0.8 * (-(t % BEAT) * 16.0).exp() } else { 0.0 };
            let stab = if rig.riff && rig.lit < 0.7 { h * 0.5 } else { 0.0 };
            Lamp { x: (f * 2.0 - 1.0) * half.x * 0.84, dir: vec2(a.sin(), a.cos()), strong, burn: (strong * 3.5 + flash + stab).min(1.0), colour: if k % 2 == 0 { holo::mix(gold, ember, 0.45) } else { ember } }
        })
        .collect()
}

/// A jagged bolt from `a` to `b` (units), bowed by `bow` (towards the side, units), `n` strokes
/// long; `seed` makes a new one.
fn rig_bolt(a: Vec2, b: Vec2, bow: Vec2, seed: usize, jag: f32, n: usize) -> Vec<Vec2> {
    let side = vec2(b.y - a.y, a.x - b.x).normalized();
    (0..=n)
        .map(|i| {
            let f = i as f32 / n as f32;
            let arch = (f * PI).sin();
            a + (b - a) * f + bow * arch + side * jag * (rnd(seed + i, 77) * 2.0 - 1.0) * arch
        })
        .collect()
}

/// A shower of sparks from `at` thrown about `way` (radians), `age` seconds after the blow: each
/// a short streak, white-gold, then ember, then crimson as it dies.
fn rig_sparks(cx: &mut Cx, at: Vec2, way: f32, spread: f32, seed: usize, age: f32, n: usize, strength: f32) {
    const LIFE: f32 = 0.9;
    if !(0.0..LIFE).contains(&age) {
        return;
    }
    let (mid, u) = (cx.mid, cx.u);
    let [ember, crimson, gold] = cx.look.glow.map(rgb);
    let left = 1.0 - age / LIFE;
    for i in 0..n {
        let (dir, speed) = (Vec2::angled(way + (rnd(i, seed as u32) - 0.5) * spread), (300.0 + 500.0 * rnd(i, seed as u32 + 7)) * strength);
        let (run, drop) = (speed * (1.0 - (-age * 3.0).exp()) / 3.0, 420.0 * age * age);
        let vel = dir * speed * (-age * 3.0).exp() + vec2(0.0, 840.0 * age);
        let head = at + dir * run + vec2(0.0, drop);
        let colour = if left > 0.6 { holo::mix(gold, Color32::WHITE, 0.5) } else if left > 0.3 { holo::mix(ember, gold, (left - 0.3) / 0.3) } else { holo::mix(crimson, ember, left / 0.3) };
        cx.out.stroke(&[mid + head * u, mid + (head - vel * 0.035) * u], false, 2.4 * u * (0.5 + 0.5 * left), holo::a(colour, left.powf(1.2)));
    }
}

/// A ring of 28 points about `c`: enough for a speaker's rim.
fn rig_ring(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..28).map(|k| c + Vec2::angled(k as f32 * TAU / 28.0) * r).collect()
}

/// An amp cabinet about `c` (units) `size` large that trembles with the bass: black glass edged
/// in chrome, lit by the ember from its inner side (`inward`, 1 or -1), with four speakers whose
/// cones swell and glow on a hit, or, as a head, six knobs and a pilot lamp.
fn rig_cab(cx: &mut Cx, c: Vec2, size: Vec2, inward: f32, h: f32, lit: f32, cones: bool) {
    let (mid, u, t) = (cx.mid, cx.u, cx.t);
    let [ember, _, gold] = cx.look.glow.map(rgb);
    let c = c + vec2((t * 97.0).sin(), (t * 83.0).cos()) * 1.8 * h;
    let on = |v: Vec2| mid + (c + v) * u;
    let (hw, hh) = (size.x / 2.0, size.y / 2.0);
    let rect = [on(vec2(-hw, -hh)), on(vec2(hw, -hh)), on(vec2(hw, hh)), on(vec2(-hw, hh))];
    cx.out.fill(&rect, Color32::from_rgb(8, 8, 9));
    cx.out.net(2, 2, &|a, b| (on(vec2((a * 2.0 - 1.0) * hw, (b * 2.0 - 1.0) * hh)), holo::a(ember, (if inward > 0.0 { a } else { 1.0 - a }).powi(2) * (0.06 + 0.26 * lit) * (1.0 - 0.4 * b))));
    cx.out.stroke(&rect, true, 1.6 * u, holo::a(Color32::from_gray(200), 0.5 + 0.25 * lit));
    cx.out.stroke(&rect[..2], false, 2.4 * u, holo::a(Color32::WHITE, 0.85));
    if size.x < 70.0 {
        return;
    }
    if cones {
        let r = hw.min(hh) * 0.42 * (1.0 + 0.09 * h + 0.05 * cx.loud(0.08));
        for (sx, sy) in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
            let at = on(vec2(sx * size.x, sy * size.y));
            if h > 0.1 {
                cx.out.fill(&haze_ring(at, r * 1.2 * u), holo::a(ember, 0.3 * h * lit));
            }
            cx.out.stroke(&rig_ring(at, r * u), true, 2.0 * u, holo::a(Color32::from_gray(210), 0.6));
            cx.out.stroke(&rig_ring(at, r * 0.62 * u), true, 1.2 * u, holo::a(Color32::from_gray(160), 0.3));
            cx.out.fill(&haze_ring(at, r * 0.2 * u), Color32::BLACK);
        }
    } else {
        cx.out.stroke(&[on(vec2(-hw + 6.0, -hh * 0.5)), on(vec2(hw - 6.0, -hh * 0.5))], false, 3.0 * u, holo::a(Color32::WHITE, 0.5));
        for k in 0..6 {
            let at = on(vec2((k as f32 - 2.5) * size.x * 0.13 - size.x * 0.06, hh * 0.28));
            cx.out.fill(&haze_ring(at, hh * 0.2 * u), Color32::from_rgb(30, 30, 32));
            cx.out.stroke(&[at, at + Vec2::angled(-FRAC_PI_2 + (k as f32 - 2.5) * 0.7) * hh * 0.2 * u], false, 1.6 * u, holo::a(Color32::WHITE, 0.8));
        }
        let pilot = on(vec2(hw * 0.78, hh * 0.28));
        cx.out.fill(&haze_ring(pilot, 5.0 * u), holo::a(ember, 0.5 + 0.5 * lit));
        cx.out.fill(&haze_ring(pilot, 2.5 * u), holo::mix(gold, Color32::WHITE, 0.6));
    }
}

/// The stage of Back In Black: an ember wash on the floor, a truss of lamps whose beams sweep
/// the more the song is lit, amp stacks that tremble with the bass, embers rising, sparks on
/// the snare, and in the solo lightning arcing between the stacks.
fn record(cx: &mut Cx) {
    let rig = rig_of(cx);
    let blaze = rig.chorus > 0.5 || rig.solo > 0.0;
    let h = rig_hit(cx.t, rig.riff, blaze).max(cx.kick * 0.9) * (0.35 + 0.65 * rig.lit);
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let [ember, crimson, gold] = cx.look.glow.map(rgb);
    // (The wash: ember along the floor, crimson in the corners, a hot core in the chorus.)
    let floor = mid + vec2(0.0, half.y * 1.05) * u;
    cx.out.haze(holo::a(ember, (0.05 + 0.30 * rig.lit) * (0.8 + 0.4 * h + 0.2 * cx.loud(0.08))), &|x| ellipse(floor, vec2(half.x * 1.1, half.y * 0.42) * (0.35 + 0.9 * x) * u, 28));
    cx.out.haze(holo::a(gold, 0.16 * rig.chorus * (0.7 + 0.5 * h)), &|x| ellipse(floor, vec2(half.x * 0.5, half.y * 0.3) * (0.3 + 0.8 * x) * u, 24));
    for side in [-1.0, 1.0] {
        let at = mid + vec2(side * half.x * 0.95, half.y * 0.8) * u;
        cx.out.haze(holo::a(crimson, 0.04 + 0.24 * rig.lit), &|x| ellipse(at, vec2(half.x * 0.35, half.y * 0.7) * (0.3 + 0.9 * x) * u, 24));
    }
    // (The beams, each with a white core, and the pool it lays on the floor.)
    let lamps = rig_lamps(cx, &rig, h);
    let (top, reach) = (-half.y * 0.9, half.y * 2.0 + 80.0);
    for l in &lamps {
        let from = vec2(l.x, top);
        beam(cx, from, l.dir, reach, 0.2, l.colour, l.strong);
        beam(cx, from, l.dir, reach, 0.06, holo::mix(l.colour, Color32::WHITE, 0.5), l.strong * 0.9);
        let land = from + l.dir * ((half.y * 0.92 - from.y) / l.dir.y);
        cx.out.haze(holo::a(l.colour, l.strong * 0.5), &|x| ellipse(mid + land * u, vec2(150.0, 30.0) * (0.4 + 1.2 * x) * u, 20));
    }
    // (From their heads the stacks throw a beam up and inward in a chorus and the solo, and the
    // hardest hits flash the whole truss.)
    let sw = (half.x * 0.19).min(172.0);
    let (ch, hh) = (sw * 1.12, sw * 0.5);
    let xc = half.x - sw / 2.0 - 8.0;
    let ytop = half.y - 2.0 * ch - hh;
    let up = (rig.chorus * 0.6).max(rig.solo) * rig.lit;
    for side in [-1.0, 1.0] {
        let dir = vec2(-side * 0.5, -0.86);
        beam(cx, vec2(side * xc, ytop), dir, half.y * 1.4, 0.12, holo::mix(gold, ember, 0.3), (0.06 + 0.18 * h) * up);
    }
    cx.out.haze(holo::a(gold, 0.3 * h * up), &|x| ellipse(mid + vec2(0.0, top) * u, vec2(half.x * 1.05, 70.0) * (0.3 + 0.8 * x) * u, 24));
    // (The truss: two chords of chrome and steel, a zigzag between, a lamp head at each beam.)
    let (chord, steel) = (holo::a(Color32::from_gray(215), 0.75), holo::a(Color32::from_gray(150), 0.5));
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    cx.out.stroke(&[on(-half.x, top - 14.0), on(half.x, top - 14.0)], false, 2.6 * u, chord);
    cx.out.stroke(&[on(-half.x, top + 14.0), on(half.x, top + 14.0)], false, 1.6 * u, steel);
    let zig: Vec<Pos2> = (0..=36).map(|k| on((k as f32 / 18.0 - 1.0) * half.x, top + if k % 2 == 0 { -14.0 } else { 14.0 })).collect();
    cx.out.stroke(&zig, false, 1.1 * u, holo::a(Color32::from_gray(170), 0.3));
    for l in &lamps {
        let at = on(l.x, top + 28.0);
        cx.out.fill(&haze_ring(at, 40.0 * u), holo::a(l.colour, 0.3 * l.burn));
        cx.out.fill(&haze_ring(at, 13.0 * u), Color32::from_rgb(14, 14, 16));
        cx.out.stroke(&rig_ring(at, 13.0 * u), true, 1.8 * u, holo::a(Color32::from_gray(210), 0.7));
        cx.out.fill(&haze_ring(at, 8.0 * u * (0.4 + 0.6 * l.burn)), holo::mix(l.colour, Color32::WHITE, 0.4 + 0.5 * l.burn));
    }
    // (The stacks at the two edges: two cabinets and a head each.)
    for side in [-1.0, 1.0] {
        let x = side * xc;
        rig_cab(cx, vec2(x, half.y - ch / 2.0), vec2(sw, ch), -side, h, rig.lit, true);
        rig_cab(cx, vec2(x, half.y - ch * 1.5), vec2(sw, ch), -side, h, rig.lit, true);
        rig_cab(cx, vec2(x, half.y - 2.0 * ch - hh / 2.0), vec2(sw, hh), -side, h, rig.lit, false);
    }
    // (Embers rise from the floor, more of them the brighter the stage.)
    for i in 0..14 + (24.0 * rig.lit) as usize {
        let period = 6.0 + 6.0 * rnd(i, 2);
        let f = (t / period + rnd(i, 3)).fract();
        let at = vec2((rnd(i, 1) * 2.0 - 1.0) * half.x + 25.0 * (t * 0.7 + i as f32).sin(), half.y * 1.05 - f * half.y * 1.5);
        let glint = 0.5 + 0.5 * (t * (1.5 + 2.0 * rnd(i, 4)) + i as f32).sin();
        cx.out.fill(&haze_ring(mid + at * u, (1.5 + 2.0 * rnd(i, 5)) * u), holo::a(if i % 3 == 0 { gold } else { ember }, 0.6 * glint * (1.0 - f)));
    }
    // (Lightning between the stacks: in the solo always, in a chorus on the hardest hits.)
    let flash = (rig.chorus * smooth((h - 0.45) * 3.0) * 0.7).max(rig.solo);
    if flash > 0.02 {
        let seed = (t * 16.0) as usize * 40;
        let arcs = [
            (vec2(-xc, half.y - ch * 0.5), vec2(xc, half.y - ch * 0.5), vec2(0.0, half.y * 0.04)),
            (vec2(-xc, half.y - ch), vec2(xc, half.y - ch), vec2(0.0, -half.y * 0.1)),
            (vec2(-xc, top + 14.0), vec2(-xc, ytop), vec2(-half.x * 0.03, 0.0)),
            (vec2(xc, top + 14.0), vec2(xc, ytop), vec2(half.x * 0.03, 0.0)),
        ];
        for (n, (a, b, bow)) in arcs.into_iter().enumerate() {
            let on_now = rnd(seed + n, 5) > 0.35;
            let g = flash * if on_now { 1.0 } else { 0.25 } * (0.8 + 0.3 * cx.loud(0.8));
            for (back, fade) in [(1, 0.35), (0, 1.0)] {
                let line: Vec<Pos2> = rig_bolt(a, b, bow, seed.saturating_sub(back * 40) + n * 10, 26.0, 22).into_iter().map(|v| mid + v * u).collect();
                cx.out.stroke(&line, false, 24.0 * u, holo::a(ember, 0.4 * g * fade));
                cx.out.stroke(&line, false, 4.6 * u, holo::a(holo::mix(gold, Color32::WHITE, 0.4), 0.9 * g * fade));
                cx.out.stroke(&line, false, 1.8 * u, holo::a(Color32::WHITE, g * fade));
                if back == 0 {
                    let k = 6 + n * 3;
                    let at = line_at(&line, k, mid, u);
                    let fork: Vec<Pos2> = rig_bolt(at, at + vec2(rnd(seed + n, 9) - 0.5, 0.6) * 120.0, Vec2::ZERO, seed + n * 10 + 5, 14.0, 6).into_iter().map(|v| mid + v * u).collect();
                    cx.out.stroke(&fork, false, 1.8 * u, holo::a(gold, 0.7 * g));
                }
            }
        }
    }
    // (Sparks on the snare, thrown from the stack that side; in a blaze every beat also showers
    // from a lamp.)
    let bi = (t / BEAT) as i32;
    for b in (bi - 1).max(0)..=bi {
        let age = t - b as f32 * BEAT;
        if b % 2 == 1 && rig.lit > 0.28 {
            let side = if (b / 2) % 2 == 0 { -1.0 } else { 1.0 };
            rig_sparks(cx, vec2(side * xc, ytop), -FRAC_PI_2 - side * 0.5, 1.4, b as usize * 3 + 1, age, if blaze { 16 } else { 8 }, 0.5 + 0.5 * rig.lit);
        }
        if blaze {
            let l = &lamps[b as usize % 5];
            rig_sparks(cx, vec2(l.x, top + 28.0), FRAC_PI_2, 1.2, b as usize * 3 + 2, age, 8, 0.7);
        }
    }
}

/// The point of the screen stroke `line` that its `k`-th point is at, back in units.
fn line_at(line: &[Pos2], k: usize, mid: Pos2, u: f32) -> Vec2 {
    (line[k.min(line.len() - 1)] - mid) / u
}

/// A card table under a lamp: green felt lit in the middle, its padded rail and brass trim
/// about it, stacks of chips, and two dice at rest (dice hopping on every kick looked wrong).
fn table(cx: &mut Cx) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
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
        die(cx, at * half, 0.2 + 0.5 * k as f32);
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
