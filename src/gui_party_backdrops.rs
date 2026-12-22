//! What stands behind all the words of a song that has a show of its own (`party_shows`,
//! `Score::backdrop`): under every line and between them, in the song's own colours, kept to the
//! edges and faint enough that the words stay what is read.

use super::super::draw::{haze_ring, rod};
use super::*;
use crate::party_scenes::Scenery;
use crate::party_styles::{Backdrop, Part};
use std::f32::consts::{PI, TAU};

pub(super) fn paint(cx: &mut Cx, backdrop: Backdrop) {
    match backdrop {
        Backdrop::Inferno => inferno(cx),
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
        Backdrop::Rhapsody => super::rhapsody::sky(cx),
        Backdrop::Verity => super::verity::story(cx),
        Backdrop::Jungle => super::jungle::jungle(cx),
        Backdrop::Room => super::room::room(cx),
        Backdrop::Speed => super::pulse::speed(cx),
        Backdrop::Grid => super::wire::grid(cx),
        Backdrop::Agitprop => super::agit::agitprop(cx),
        Backdrop::Snowfall => super::frost::snowfall(cx),
        Backdrop::Lounge => super::lounge::lounge(cx),
        Backdrop::Dancefloor => super::disco::dancefloor(cx),
        Backdrop::Helmet => super::iron::helmet(cx),
        Backdrop::Jukebox => super::jukebox::arena(cx),
        Backdrop::Rooftops => super::web::rooftops(cx),
        Backdrop::Cinema => super::credits::cinema(cx),
        Backdrop::Scene(key) => super::kit::paint(cx, key),
    }
    // Keep the dressing under the letters even when their style changes. The other
    // stages need their scenery behind a prop and paint it themselves.
    let [a, b, c] = cx.look.glow.map(rgb);
    let (set, colours, strength) = match backdrop {
        Backdrop::Stage => (Scenery::Speakers, [a, c], 0.96),
        Backdrop::Night => (Scenery::Dunes, [b, a], 0.86),
        Backdrop::Jungle => (Scenery::Reeds, [b, c], 0.85),
        Backdrop::Room => (Scenery::Blinds, [rgb(cx.look.mark), rgb(cx.look.sung)], 0.56),
        Backdrop::Speed => (Scenery::Girders, [a, b], 0.75),
        Backdrop::Grid => (Scenery::Peaks, [a, c], 0.92),
        Backdrop::Agitprop => (Scenery::Paper, [c, a], 0.9),
        Backdrop::Snowfall => (Scenery::Pines, [a, rgb(cx.look.depth)], 0.92),
        Backdrop::Lounge => (Scenery::Piano, [a, c], 0.86),
        Backdrop::Dancefloor => (Scenery::Tiles, [a, c], 0.82),
        Backdrop::Jukebox => (Scenery::Record, [a, b], 0.85),
        Backdrop::Rooftops => (Scenery::Bridge, [c, a], 0.78),
        _ => return,
    };
    scenery::paint(cx, set, colours, strength * smooth(cx.t / 1.5));
}

/// An ellipse of `n` points about `c`, `r` across and down (points).
pub(super) fn ellipse(c: Pos2, r: Vec2, n: usize) -> Vec<Pos2> {
    (0..n).map(|k| c + Vec2::angled(k as f32 * TAU / n as f32) * r).collect()
}

/// A beam from `from` along `dir` (units) for `reach`, widening as it goes, brightest along its
/// middle, as strong as `strong` where it starts.
pub(super) fn beam(cx: &mut Cx, from: Vec2, dir: Vec2, reach: f32, spread: f32, colour: Color32, strong: f32) {
    let (mid, u) = (cx.mid, cx.u);
    let side = vec2(dir.y, -dir.x);
    cx.out.net(3, 6, &|a, b| (mid + (from + dir * b * reach + side * (a * 2.0 - 1.0) * (12.0 + b * reach * spread)) * u, holo::a(colour, (1.0 - (a * 2.0 - 1.0).abs()).powf(1.5) * strong * (1.0 - 0.6 * b))));
}

/// Highway to Hell's: a road in perspective running to a vanishing point under a red sky, its
/// edges and centre dashes lit, the horizon aglow, a few embers rising slowly below the words.
fn inferno(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let ([hot, red, gold], black) = (cx.look.glow.map(rgb), Color32::from_rgb(8, 3, 2));
    let (vp, low) = (vec2(0.0, 0.69 * half.y), half.y);
    let (road_l, road_r) = (-0.68 * half.x, 0.68 * half.x);
    cx.ground(black);
    // (The sky: from the dark overhead to a red glow at the horizon, dimmer towards the words.)
    cx.out.net(9, 12, &|x, y| (on((x * 2.0 - 1.0) * half.x, mix(-half.y, vp.y, y)), holo::mix(black, holo::mix(red, hot, 0.3), 0.6 * y.powi(9) + 0.32 * (x * 2.0 - 1.0).powi(2))));
    cx.out.haze(holo::a(hot, 0.3 + 0.04 * (t * 0.3).sin()), &|x| ellipse(on(vp.x, vp.y), vec2(half.x * (0.2 + 0.4 * x), 90.0 * (0.4 + 0.8 * x)) * u, 28));
    scenery::paint(cx, Scenery::Fire, [red, gold], 0.89);
    // (The road, lit by the sky at its far end.)
    cx.out.net(2, 6, &|x, y| (on(mix(vp.x - 3.0, road_l, y) * (1.0 - x) + mix(vp.x + 3.0, road_r, y) * x, mix(vp.y, low, y)), holo::mix(holo::mix(black, red, 0.4), Color32::from_rgb(14, 6, 5), y.sqrt())));
    for edge in [road_l, road_r] {
        cx.out.stroke(&[on(vp.x, vp.y), on(edge, low)], false, 3.0 * u, holo::a(gold, 0.4));
    }
    // (The centre dashes come on one after another, a dash a long while.)
    for k in 0..8 {
        let p = (k as f32 + t / 12.0) / 8.0;
        let (a, b) = (p.fract().powf(2.2), (p.fract() + 0.04).min(1.0).powf(2.2));
        let at = |f: f32, side: f32| on(mix(vp.x, (road_l + road_r) / 2.0, f) + side * (2.0 + 16.0 * f), mix(vp.y, low, f));
        cx.out.fill(&[at(a, -1.0), at(a, 1.0), at(b, 1.0), at(b, -1.0)], holo::a(gold, 0.55 * smooth(a / 0.08)));
    }
    // (Embers rise slowly on both sides.)
    for k in 0..14 {
        let life = (t * (0.025 + 0.015 * rnd(k, 3)) + rnd(k, 4)).fract();
        let at = on(mix(-0.95, 0.95, rnd(k, 5)) * half.x, vp.y + (low - vp.y) * 0.6 * (1.0 - life) - life * half.y * 0.5);
        let strong = (1.0 - life) * smooth(life * 6.0);
        cx.out.haze(holo::a(hot, 0.3 * strong), &|x| haze_ring(at, (2.0 + 2.0 * rnd(k, 6)) * u * (1.0 + 4.0 * x)));
        cx.out.fill(&haze_ring(at, (2.0 + 1.5 * rnd(k, 6)) * u), holo::a(gold, 0.8 * strong));
    }
}
/// Black paint runs down the wall and door. The brass stays bright.
fn paint_black(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let c = Color32::from_rgb;
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let quad = |x0: f32, y0: f32, x1: f32, y1: f32| [on(x0, y0), on(x1, y0), on(x1, y1), on(x0, y1)];
    // (All of it black by four fifths of the song.)
    let done = (t / cx.score.phrases.last().map_or(180.0, |p| p.until).max(30.0) * 1.25).clamp(0.0, 1.0);
    // (The wall's red light is fixed at its corners: drifting glows read as floating blobs.)
    cx.ground(c(6, 4, 5));
    for corner in [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(1.0, 1.0)] {
        cx.out.haze(holo::a(c(176, 20, 28), 0.3), &|x| ellipse(on(corner.x * half.x, corner.y * half.y), vec2(half.x * (0.15 + 0.35 * x), half.y * (0.2 + 0.6 * x)) * u, 28));
    }
    scenery::paint(cx, Scenery::Ink, [Color32::BLACK, rgb(cx.look.mark)], 0.97);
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
    let slot = top + 0.87 * h;
    cx.out.fill(&quad(-0.17 * w, slot - 0.018 * h, 0.17 * w, slot + 0.018 * h), c(150, 112, 44));
    cx.out.fill(&quad(-0.14 * w, slot - 0.006 * h, 0.14 * w, slot + 0.006 * h), c(26, 18, 8));
    let knob = on(right - stile * 0.55, top + 0.56 * h);
    cx.out.fill(&haze_ring(knob, w * 0.045 * u), c(178, 136, 54));
    cx.out.fill(&haze_ring(knob - vec2(0.3, 0.3) * w * 0.045 * u, w * 0.016 * u), c(255, 232, 166));
}

/// A card table under a lamp: green felt lit in the middle, its padded rail and brass trim
/// about it, stacks of chips, and two dice at rest (dice that hop looked wrong).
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
    // The backs fold away before the first word. Only the sung cards belong on the felt.
    let fan = match cx.score.part(cx.t) {
        Part::Intro { left } => cx.t.min(left),
        Part::Break { long, into } if long >= 1.6 => into.min(long - into),
        Part::Outro { since } => since,
        _ => 0.0,
    };
    if fan > 0.0 {
        fan_cards(cx, smooth(fan / 0.8), felt, trim);
    }
    for (at, n, colour) in [(vec2(-0.86, 0.8), 7, [196, 30, 40]), (vec2(-0.72, 0.88), 4, [30, 70, 180]), (vec2(-0.95, 0.9), 9, [24, 24, 28]), (vec2(0.8, 0.86), 6, [232, 194, 70]), (vec2(0.93, 0.78), 3, [40, 150, 80])] {
        chips(cx, at * half, n, rgb(colour));
    }
    for (k, at) in [vec2(0.5, 0.78), vec2(0.62, 0.84)].into_iter().enumerate() {
        die(cx, at * half, 0.2 + 0.5 * k as f32);
    }
}

fn fan_cards(cx: &mut Cx, fan: f32, felt: Color32, trim: Color32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    for k in -3..=3 {
        let angle = fan * k as f32 * 0.16;
        let y = mix(-half.y - 115.0, half.y * (-0.84 + 0.13 * angle * angle), fan);
        let centre = mid + vec2(0.75 * half.x * angle.sin(), y) * u;
        let at = |v: Vec2| centre + Rot2::from_angle(angle) * v * u;
        let card = rounded(Pos2::ZERO, vec2(128.0, 174.0), 9.0).into_iter().map(|p| at(p.to_vec2())).collect::<Vec<_>>();
        cx.out.fill(&card, holo::mix(felt, Color32::BLACK, 0.74));
        cx.out.stroke(&card, true, 3.2 * u, holo::a(trim, 0.87));
        for i in -3..=3 {
            let x = i as f32 * 14.0;
            cx.out.stroke(&[at(vec2(x - 9.0, -72.0)), at(vec2(x + 9.0, 72.0))], false, 5.0 * u, holo::a(trim, 0.47));
        }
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

/// A rock stage: coloured beams sweeping slowly from above, smoke along the floor, the crowd's
/// raised hands in front of it.
fn stage(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |p: Vec2| mid + p * u;
    let lights = cx.look.glow.map(rgb);
    for k in 0..6 {
        let from = vec2((k as f32 / 5.0 * 2.0 - 1.0) * half.x * 0.9, -half.y - 40.0);
        // (Each beam sweeps a narrow angle in forty seconds.)
        let a = ((k % 2) as f32 * 2.0 - 1.0) * (0.22 + 0.1 * (t * 0.157 + k as f32 * 0.7).sin());
        let dir = vec2(a.sin(), a.cos());
        beam(cx, from, dir, half.y * 2.1, 0.12, lights[k % 3], 0.2);
        cx.out.haze(holo::a(lights[k % 3], 0.5), &|x| haze_ring(on(from + dir * 60.0), (8.0 + 30.0 * x) * u));
    }
    // (The stage floor, lit in pools by the beams, in place of a crowd.)
    cx.out.net(2, 4, &|x, y| (on(vec2((x * 2.0 - 1.0) * half.x, mix(0.62, 1.0, y) * half.y)), holo::a(holo::mix(rgb(cx.look.ground), lights[0], 0.5), 0.22 * y * y)));
    for k in 0..9 {
        let x = (rnd(k, 41) * 2.0 - 1.0) * half.x + 80.0 * (t * 0.13 + k as f32).sin();
        let r = 160.0 + 80.0 * rnd(k, 42);
        cx.out.haze(holo::a(lights[1], 0.14), &|s| ellipse(on(vec2(x, half.y - 60.0)), vec2(r * 1.6, r * 0.6) * (0.3 + 0.9 * s) * u, 20));
    }
}
