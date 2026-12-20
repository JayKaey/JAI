//! Kickstart My Heart's own show (`party_shows`): its style and what stands behind it.

use super::backdrops::ellipse;
use super::super::draw::{haze_ring, rod};
use super::tiger::laid;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::{PI, TAU};

/// How a beat of a heart looks on a monitor `d` units from its spike: a small dip, the tall
/// spike, a dip under the line and a low swell after it (up is positive).
fn beat(d: f32) -> f32 {
    let bump = |c: f32, w: f32| (-((d - c) / w).powi(2)).exp();
    -0.14 * bump(-16.0, 8.0) + bump(0.0, 9.0) - 0.3 * bump(16.0, 9.0) + 0.2 * bump(78.0, 24.0)
}

/// A ribbon along `pts`, `wide` points across, whose strength at each point is `strong[i]` (0-1).
fn ribbon(cx: &mut Cx, pts: &[Pos2], strong: &[f32], wide: f32, colour: Color32) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let side = |i: usize| {
        let way = (pts[(i + 1).min(n - 1)] - pts[i.saturating_sub(1)]).normalized();
        vec2(-way.y, way.x)
    };
    cx.out.net(n, 3, &|a, b| {
        let i = (a * (n - 1) as f32).round() as usize;
        let across = (b - 0.5) * 2.0;
        (pts[i] + side(i) * across * wide, holo::a(colour, strong[i] * (1.0 - across.abs())))
    });
}

/// The words stand on the red night, the ones to come in a pale pink-white (readable, in their
/// own size), each warming to red-hot as it is sung and cooling to chrome. The heartbeat they
/// beat is the monitor's trace in `speed`.
pub(super) fn pulse(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let [sung, past, depth, ground] = [cx.look.sung, cx.look.past, cx.look.depth, cx.look.ground].map(rgb);
    let hot = holo::mix(sung, if cx.bright() { Color32::BLACK } else { Color32::WHITE }, 0.2);
    let laid = laid(cx, phrase, [(half.x * 1.45).min(1300.0), (half.y * 0.8).min(640.0), 1.0, -0.22 * half.y]);
    let (arrive, wait) = (smooth((t - p.from) / 0.3) * fade, holo::mix(ground, past, 0.45));
    for l in &laid {
        let w = &score.words[l.j];
        let (since, at, size) = (t - w.from, l.at, l.size);
        // (Pale while it waits, warming over a quarter of a second once it is sung.)
        let lit = smooth(since / 0.25);
        let heat = lit * if t < w.to + 0.06 { 1.0 } else { (-(t - w.to - 0.06) / 0.5).exp() };
        let [up, down] = l.text.reach();
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        if heat > 0.02 {
            let round = vec2(l.text.width / 2.0 + 0.4, (up + down) / 2.0 + 0.3) * size * u;
            cx.out.haze(holo::a(sung, 0.3 * heat * arrive), &|x| ellipse(mid + at * u, round * (0.7 + 0.6 * x), 24));
        }
        let body = holo::mix(wait, holo::mix(holo::mix(past, ground, 0.22), sung, heat), lit);
        let (top, low) = (holo::mix(body, hot, heat), holo::mix(body, depth, 0.35 * heat));
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, low, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, arrive), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
    }
}

/// How fast the road runs at `t` (the dashes' spacings a second): the intro idles, the verses
/// drive, the choruses race, a long break floors it and the outro lets go.
fn rush(part: Part) -> f32 {
    match part {
        Part::Intro { .. } => 1.2,
        Part::Verse => 2.0,
        Part::Chorus => 3.0,
        Part::Break { long, .. } if long > 6.0 => 5.2,
        Part::Break { .. } => 2.4,
        Part::Outro { since } => 3.0 * (1.0 - 0.9 * smooth(since / 5.0)),
    }
}

/// How far the road has come at `t`: the speed over all the song before it, in half-seconds.
fn gone(cx: &Cx) -> f32 {
    let (whole, rest) = ((cx.t / 0.5) as usize, cx.t % 0.5);
    (0..whole).map(|k| rush(cx.score.part(k as f32 * 0.5 + 0.25)) * 0.5).sum::<f32>() + rush(cx.score.part(cx.t)) * rest
}

/// Where the rev counter's needle stands (0 idle, 1 the end of the red): revving slowly at the start,
/// and held high in the red by a solo (it glides between the marks of the parts, averaged over three seconds).
fn needle(cx: &Cx) -> f32 {
    (0..9).map(|k| needle_at(cx, cx.t + (k as f32 - 4.0) * 0.4)).sum::<f32>() / 9.0
}

/// The needle's mark at `t` before it is smoothed.
fn needle_at(cx: &Cx, t: f32) -> f32 {
    let base = match cx.score.part(t) {
        Part::Intro { .. } => 0.12 + 0.8 * (PI * (t * 0.12).fract()).sin().max(0.0).powf(1.6),
        Part::Verse => 0.32 + 0.1 * (t * 0.2).sin(),
        Part::Chorus => 0.52 + 0.1 * (t * 0.2).sin(),
        Part::Break { long, .. } if long > 6.0 => 0.9 + 0.03 * (t * 0.5).sin(),
        Part::Break { .. } => 0.45,
        Part::Outro { since } => 0.3 * (1.0 - smooth(since / 4.0)),
    };
    base.clamp(0.0, 1.0)
}

/// How lit the night is at `t` (0-1) and whether a long solo floors it (0 or 1).
fn light(cx: &Cx, t: f32) -> (f32, f32) {
    match cx.score.part(t) {
        Part::Intro { left } => (0.35 + 0.4 * smooth(1.0 - left.min(8.0) / 8.0), 0.0),
        Part::Verse => (0.65, 0.0),
        Part::Chorus => (1.0, 0.0),
        Part::Break { long, .. } if long > 6.0 => (1.0, 1.0),
        Part::Break { .. } => (0.7, 0.0),
        Part::Outro { since } => (0.8 * (1.0 - smooth(since / 6.0)) + 0.1, 0.0),
    }
}

/// A night road rushing at Sir: lane lines and posts streaking past, streaks of speed out at the
/// edges, the glow of the city on the horizon and a rev counter at the bottom whose needle sweeps
/// slowly. A long break floors it: faster, the dial held in the red.
pub(super) fn speed(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let [sung, depth] = [cx.look.sung, cx.look.depth].map(rgb);
    let [red, chrome, amber] = cx.look.glow.map(rgb);
    // (How lit the night is and whether a long solo floors it, averaged over about three seconds
    // so that a new part brings a rise, never a jump.)
    let (lit, solo) = (0..9).map(|k| light(cx, t + (k as f32 - 4.0) * 0.4)).fold((0.0, 0.0), |s, (a, b)| (s.0 + a / 9.0, s.1 + b / 9.0));
    let (vy, ybot, wb) = (-0.2 * half.y, 1.15 * half.y, 1.3 * half.x.max(0.6 * half.y));
    let place = |lateral: f32, f: f32| on(lateral * wb * f, vy + (ybot - vy) * f);
    // (How far down the road a thing is, as the eye sees it: 1 right at us, small far away.)
    let seen = |q: f32| 1.0 / (1.0 + (1.0 - q.min(1.0)) * 13.0);
    let run = gone(cx);
    // (The glow of the city on the horizon, with lights in it.)
    cx.out.haze(holo::a(red, 0.2 * lit), &|x| ellipse(on(0.0, vy), vec2(1.1 * half.x, 0.2 * half.y) * u * (0.3 + 0.7 * x), 28));
    for i in 0..36usize {
        let x = (i as f32 / 35.0 * 2.0 - 1.0) * 0.98 * half.x + (rnd(i, 11) - 0.5) * 30.0;
        let tw = 0.5 + 0.5 * (t * (0.5 + 2.0 * rnd(i, 12)) + 6.0 * rnd(i, 13)).sin();
        cx.out.fill(&rod(on(x, vy - 2.0 * rnd(i, 14)), on(x, vy - 3.0 - 8.0 * rnd(i, 15)), (1.6 + 1.6 * rnd(i, 16)) * u), holo::a(holo::mix(amber, chrome, rnd(i, 17)), (0.25 + 0.4 * tw) * lit));
    }
    // (The road, its edges, and the lane lines either side of the middle, left clear for the words.)
    let road = [place(-1.0, 0.0), place(1.0, 0.0), place(1.0, 1.0), place(-1.0, 1.0)];
    cx.out.fill(&road, holo::a(chrome, 0.05 * lit));
    for edge in [-1.0, 1.0] {
        cx.out.stroke(&[place(edge, 0.0), place(edge, 1.0)], false, 2.4 * u, holo::a(chrome, 0.5 * lit));
        cx.out.stroke(&[place(edge * 1.14, 0.0), place(edge * 1.14, 1.0)], false, 1.2 * u, holo::a(red, 0.3 * lit));
    }
    const DASHES: usize = 14;
    let phase = run.fract();
    for lane in [-0.4, 0.4] {
        for i in 0..DASHES {
            let q = (i as f32 / DASHES as f32 + phase / DASHES as f32).fract();
            let (a, b) = (seen(q), seen((q + 0.5 / DASHES as f32).min(1.0)));
            cx.out.stroke(&[place(lane, a), place(lane, b)], false, (0.6 + 11.0 * a) * u, holo::a(chrome, (0.3 + 0.55 * a) * lit));
        }
    }
    // (Posts at the roadside, each with a red lamp: they race past the edges.)
    for side in [-1.0, 1.0] {
        for i in 0..DASHES {
            let q = (i as f32 / DASHES as f32 + phase / DASHES as f32).fract();
            let f = seen(q);
            let (foot, top) = (place(side * 1.26, f), place(side * 1.26, f) - vec2(0.0, 0.34 * half.y * f * u));
            cx.out.stroke(&[foot, top], false, (0.8 + 6.0 * f) * u, holo::a(chrome, 0.25 * lit * f.sqrt()));
            cx.out.haze(holo::a(red, 0.5 * lit * f.sqrt()), &|x| haze_ring(top, (4.0 + 60.0 * f) * x * u + 2.0 * u));
        }
    }
    // (Streaks of speed rush out of the middle towards the edges.)
    // (Sixty-four stand ready; the solo brings the rest in, each fading in.)
    let count = 24.0 + 40.0 * solo;
    let flow = run * 0.18;
    for i in 0..64 {
        let way = Vec2::angled(TAU * rnd(i, 21));
        let q = (rnd(i, 22) + flow * (0.6 + 0.8 * rnd(i, 23))).fract();
        let (r0, r1) = (0.55 + 0.6 * q * q, 0.58 + 0.6 * q * q + (0.22 + 0.53 * solo) * q * rnd(i, 24));
        let reach = vec2(half.x, half.y) * 1.25;
        let (from, to) = (on(0.0, vy) + way * reach * r0 * u, on(0.0, vy) + way * reach * r1 * u);
        let a = q.powi(2) * 0.85 * lit * (1.0 + 0.5 * solo) * smooth(count - i as f32);
        cx.out.stroke(&[from, to], false, (1.5 + 3.0 * q) * u, holo::a(holo::mix(chrome, red, 0.3), a));
    }
    // (A red light lies in from the edges, breathing slowly.)
    for side in [-1.0, 1.0] {
        cx.out.haze(holo::a(sung, (0.06 + 0.08 * solo) * (0.7 + 0.3 * (t * 0.3).sin()) * lit), &|x| ellipse(on(side * 1.05 * half.x, 0.1 * half.y), vec2(0.45 * half.x, 0.9 * half.y) * u * (0.3 + 0.7 * x), 28));
    }
    // (A monitor's trace along the road's foot, full width: it sweeps across once in sixteen seconds
    // and each word of the song spikes it where the sweep stood as the word began; behind the
    // sweep it fades.)
    const SWEEP: f32 = 16.0;
    const N: usize = 200;
    let (left, right, base) = (-0.86 * half.x, 0.86 * half.x, 0.55 * half.y);
    let (rise, wide, head) = (0.2 * half.y, (half.x / 889.0).min(1.0), (t / SWEEP).fract());
    let spikes: Vec<f32> = cx.score.words.iter().filter(|w| w.from <= t && w.from > t - SWEEP).map(|w| mix(left, right, (w.from / SWEEP).fract())).collect();
    let frac = |i: usize| i as f32 / (N - 1) as f32;
    let pts: Vec<Pos2> = (0..N).map(|i| {
        let x = mix(left, right, frac(i));
        on(x, base - rise * spikes.iter().map(|bx| beat((x - bx) / wide)).sum::<f32>().clamp(-0.5, 1.4) + 2.0 * (x * 0.05).sin())
    }).collect();
    let strong: Vec<f32> = (0..N).map(|i| {
        let age = (head - frac(i)).rem_euclid(1.0) * SWEEP;
        (0.1 + 0.9 * (-age / 2.5).exp()) * smooth((SWEEP - age) / 0.5) * lit
    }).collect();
    ribbon(cx, &pts, &strong, 9.0 * u, sung);
    ribbon(cx, &pts, &strong, 2.0 * u, holo::mix(sung, Color32::WHITE, 0.2));
    let tip = pts[(head * (N - 1) as f32).round() as usize];
    cx.out.haze(holo::a(sung, 0.5 * lit), &|x| haze_ring(tip, (8.0 + 50.0 * x) * u));
    cx.out.fill(&circle(tip, 4.5 * u), holo::a(Color32::WHITE, lit));
    // (The rev counter: its arc along the bottom, ticks, a red zone, the needle.)
    let (c, r) = (vec2(0.0, 1.14 * half.y), 0.5 * half.y);
    let angle = |a: f32| PI + 0.06 + a * (PI - 0.12);
    let at = |a: f32, k: f32| on(c.x + angle(a).cos() * r * k, c.y + angle(a).sin() * r * k);
    let dial = needle(cx);
    let arc = |from: f32, to: f32, k: f32| -> Vec<Pos2> { (0..=24).map(|i| at(mix(from, to, i as f32 / 24.0), k)).collect() };
    cx.out.stroke(&arc(0.0, 0.78, 1.0), false, 2.4 * u, holo::a(chrome, 0.45 * lit));
    let zone = if dial > 0.78 { 1.0 } else { 0.55 };
    cx.out.stroke(&arc(0.78, 1.0, 1.0), false, 9.0 * u, holo::a(red, 0.18 * zone * lit));
    cx.out.stroke(&arc(0.78, 1.0, 1.0), false, 3.4 * u, holo::a(red, 0.7 * zone * lit));
    for i in 0..=24 {
        let a = i as f32 / 24.0;
        let long = if i % 4 == 0 { 0.82 } else { 0.9 };
        let colour = if a > 0.78 { red } else { chrome };
        cx.out.stroke(&[at(a, 1.0), at(a, long)], false, if i % 4 == 0 { 2.6 } else { 1.4 } * u, holo::a(colour, 0.55 * lit));
    }
    let tip = at(dial, 0.94);
    cx.out.stroke(&[at(dial, 0.0), tip], false, 5.0 * u, holo::a(holo::mix(chrome, red, smooth((dial - 0.6) / 0.3)), 0.9 * lit));
    cx.out.haze(holo::a(red, 0.5 * smooth((dial - 0.6) / 0.3) * lit), &|x| haze_ring(tip, (6.0 + 70.0 * x) * u));
    cx.out.fill(&circle(on(c.x, c.y), 0.05 * half.y * u), holo::a(depth, 0.7 * lit));
    // (Over the dial, a red wash while it is in the red.)
    if dial > 0.78 {
        cx.out.haze(holo::a(sung, 0.12 * lit * smooth((dial - 0.78) / 0.15)), &|x| ellipse(on(c.x, c.y), vec2(0.9 * half.x, 0.5 * half.y) * u * (0.4 + 0.6 * x), 28));
    }
}
