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

/// The words ride a heartbeat's trace: a trace sweeps across under the line as it is sung and
/// leaves a fading line behind it, and each word jumps up with a spike of it, red-hot, cooling
/// to chrome. The words to come wait as dark red.
pub(super) fn pulse(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let [sung, past, next, depth, ground] = [cx.look.sung, cx.look.past, cx.look.next, cx.look.depth, cx.look.ground].map(rgb);
    let hot = holo::mix(sung, if cx.bright() { Color32::BLACK } else { Color32::WHITE }, 0.2);
    let laid = laid(cx, phrase, [(half.x * 1.45).min(1300.0), (half.y * 0.8).min(640.0), 1.0, -0.22 * half.y]);
    // (The trace: from `left` to `right` over the phrase, along `base`; narrower on a narrow screen.)
    let (left, right, base) = (-0.86 * half.x, 0.86 * half.x, 0.6 * half.y);
    let (rise, wide) = (0.22 * half.y, (half.x / 889.0).min(1.0));
    let dur = (p.until - p.from).max(0.6);
    let x_at = |time: f32| mix(left, right, ((time - p.from) / dur).clamp(0.0, 1.0));
    let beats: Vec<(f32, f32)> = (p.first..p.first + p.n).filter(|j| score.words[*j].from <= t).map(|j| (x_at(score.words[j].from), t - score.words[j].from)).collect();
    let head = x_at(t);
    if t >= p.from {
        const N: usize = 150;
        let pts: Vec<Pos2> = (0..N).map(|i| {
            let x = mix(left, head, i as f32 / (N - 1) as f32);
            let y = base - rise * beats.iter().map(|(bx, _)| beat((x - bx) / wide)).sum::<f32>().clamp(-0.5, 1.4) + 2.0 * (x * 0.05).sin();
            mid + vec2(x, y) * u
        }).collect();
        // (A point of it is as old as the trace took to get there: it fades as it ages.)
        let strong: Vec<f32> = (0..N).map(|i| {
            let age = t - (p.from + (mix(left, head, i as f32 / (N - 1) as f32) - left) / (right - left) * dur);
            (0.08 + 0.92 * (-age / 1.2).exp()) * fade
        }).collect();
        ribbon(cx, &pts, &strong, 9.0 * u, sung);
        ribbon(cx, &pts, &strong, 2.0 * u, hot);
        let tip = *pts.last().unwrap_or(&mid);
        cx.out.haze(holo::a(sung, 0.5 * fade), &|x| haze_ring(tip, (8.0 + 50.0 * x) * u));
        cx.out.fill(&circle(tip, 4.5 * u), holo::a(hot, fade));
    }
    for l in &laid {
        let w = &score.words[l.j];
        let (since, at) = (t - w.from, l.at);
        if since < 0.0 {
            let size = l.size;
            cx.out.word(&l.text, size * u, holo::a(holo::mix(next, ground, 0.1), 0.85 * fade * smooth((t - p.from) / 0.3)), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + v * size) * u));
            continue;
        }
        // (It jumps with the spike and falls back, shaking as it settles.)
        let lift = -0.2 * l.size * (1.0 - spring(since, 0.26, 0.45));
        let at = at + vec2(0.0, lift);
        let size = l.size * (1.0 + 0.1 * (1.0 - spring(since, 0.2, 0.6)));
        let heat = if t < w.to + 0.06 { 1.0 } else { (-(t - w.to - 0.06) / 0.5).exp() };
        let [up, down] = l.text.reach();
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        if heat > 0.02 {
            let round = vec2(l.text.width / 2.0 + 0.4, (up + down) / 2.0 + 0.3) * size * u;
            cx.out.haze(holo::a(sung, (0.22 + 0.2 * cx.kick) * heat * fade), &|x| ellipse(mid + at * u, round * (0.7 + 0.6 * x), 24));
            // (A ring of the shock goes out from it.)
            let s = since / 0.4;
            if s < 1.0 {
                let ring: Vec<Pos2> = ellipse(mid + at * u, vec2(l.text.width * 0.5 + 0.3, 0.5) * size * u * (0.8 + 1.2 * s), 40);
                cx.out.stroke(&ring, true, 2.0 * u, holo::a(sung, 0.5 * (1.0 - s).powi(2) * fade));
            }
        }
        let body = holo::mix(holo::mix(past, ground, 0.22), sung, heat);
        let (top, low) = (holo::mix(body, hot, heat), holo::mix(body, depth, 0.35 * heat));
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, low, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, smooth(since / 0.03) * fade), Blur::None, &|_, _| Some(STILL), &onto);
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

/// Where the rev counter's needle stands (0 idle, 1 the end of the red): revving at the start,
/// jumping with each hit, and held in the red by a solo.
fn needle(cx: &Cx) -> f32 {
    let t = cx.t;
    let base = match cx.score.part(t) {
        Part::Intro { .. } => 0.12 + 0.8 * (PI * (t * 0.7).fract()).sin().max(0.0).powf(1.6),
        Part::Verse => 0.32 + 0.18 * cx.loud(0.15),
        Part::Chorus => 0.52 + 0.2 * cx.loud(0.15),
        Part::Break { long, .. } if long > 6.0 => 0.9 + 0.05 * (t * 31.0).sin(),
        Part::Break { .. } => 0.45,
        Part::Outro { since } => 0.3 * (1.0 - smooth(since / 4.0)),
    };
    (base + 0.34 * cx.kick).clamp(0.0, 1.0)
}

/// A night road rushing at Sir: lane lines and posts streaking past, streaks of speed out at the
/// edges, the glow of the city on the horizon and a rev counter at the bottom whose needle jumps
/// into the red on the hits. A long break floors it: faster, shaking, the dial held in the red.
pub(super) fn speed(cx: &mut Cx) {
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let [sung, depth] = [cx.look.sung, cx.look.depth].map(rgb);
    let [red, chrome, amber] = cx.look.glow.map(rgb);
    let part = cx.score.part(t);
    let solo = matches!(part, Part::Break { long, .. } if long > 6.0);
    let lit = match part {
        Part::Intro { left } => 0.35 + 0.4 * smooth(1.0 - left.min(8.0) / 8.0),
        Part::Verse => 0.65,
        Part::Chorus => 1.0,
        Part::Break { .. } => if solo { 1.0 } else { 0.7 },
        Part::Outro { since } => 0.8 * (1.0 - smooth(since / 6.0)) + 0.1,
    };
    let (vy, ybot, wb) = (-0.2 * half.y, 1.15 * half.y, 1.3 * half.x.max(0.6 * half.y));
    // (The road shakes when it is floored.)
    let shake = if solo { 2.5 * (t * 53.0).sin() } else { 0.0 };
    let place = |lateral: f32, f: f32| on(lateral * wb * f, vy + (ybot - vy) * f + shake * f);
    // (How far down the road a thing is, as the eye sees it: 1 right at us, small far away.)
    let seen = |q: f32| 1.0 / (1.0 + (1.0 - q.min(1.0)) * 13.0);
    let run = gone(cx);
    // (The glow of the city on the horizon, with lights in it.)
    cx.out.haze(holo::a(red, 0.2 * lit), &|x| ellipse(on(0.0, vy), vec2(1.1 * half.x, 0.2 * half.y) * u * (0.3 + 0.7 * x), 28));
    for i in 0..36usize {
        let x = (i as f32 / 35.0 * 2.0 - 1.0) * 0.98 * half.x + (rnd(i, 11) - 0.5) * 30.0;
        let tw = 0.5 + 0.5 * (t * (1.0 + 2.0 * rnd(i, 12)) + 6.0 * rnd(i, 13)).sin();
        cx.out.fill(&rod(on(x, vy - 2.0 * rnd(i, 14)), on(x, vy - 3.0 - 8.0 * rnd(i, 15)), (1.6 + 1.6 * rnd(i, 16)) * u), holo::a(holo::mix(amber, chrome, rnd(i, 17)), (0.25 + 0.4 * tw) * lit));
    }
    // (The road, its edges, and the lane lines either side of the middle, left clear for the words.)
    let road = [place(-1.0, 0.0), place(1.0, 0.0), place(1.0, 1.0), place(-1.0, 1.0)];
    cx.out.fill(&road, holo::a(chrome, 0.03 * lit));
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
    let count = if solo { 64 } else { 24 };
    let flow = run * 0.18;
    for i in 0..count {
        let way = Vec2::angled(TAU * rnd(i, 21));
        let q = (rnd(i, 22) + flow * (0.6 + 0.8 * rnd(i, 23))).fract();
        let (r0, r1) = (0.55 + 0.6 * q * q, 0.58 + 0.6 * q * q + (if solo { 0.75 } else { 0.22 }) * q * rnd(i, 24));
        let reach = vec2(half.x, half.y) * 1.25;
        let (from, to) = (on(0.0, vy) + way * reach * r0 * u, on(0.0, vy) + way * reach * r1 * u);
        let a = q.powi(2) * (0.5 + 0.3 * kick) * lit * if solo { 1.5 } else { 1.0 };
        cx.out.stroke(&[from, to], false, (1.5 + 3.0 * q) * u, holo::a(holo::mix(chrome, red, 0.3), a));
    }
    // (Each hit throws red light in from the edges: more in the chorus, most in a solo.)
    for side in [-1.0, 1.0] {
        cx.out.haze(holo::a(sung, (if solo { 0.34 } else { 0.14 }) * kick * lit), &|x| ellipse(on(side * 1.05 * half.x, 0.1 * half.y), vec2(0.45 * half.x, 0.9 * half.y) * u * (0.3 + 0.7 * x), 28));
    }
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
    // (Over the dial, a red wash on the hits in the red.)
    if dial > 0.78 {
        cx.out.haze(holo::a(sung, 0.12 * lit * smooth((dial - 0.78) / 0.15)), &|x| ellipse(on(c.x, c.y), vec2(0.9 * half.x, 0.5 * half.y) * u * (0.4 + 0.6 * x), 28));
    }
}
