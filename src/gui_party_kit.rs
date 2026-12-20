//! The scene kit: draws a song of `party_scenes` behind its words and between them, layer by layer
//! from its recipe. Every painter is a function of the song's moment alone, so a seek shows at once
//! what belongs there and a frame looks the same at 60 or 180 a second; nothing is kept between
//! frames and nothing of a song is drawn while another plays.
//!
//! The song's parts come from its words (`Score::part`): the intro builds the scene up layer by
//! layer, the seconds before a chorus climb, the chorus peaks, a long break between words is the
//! solo, and after the last words the scene goes down. The beat comes from the song's tempo, counted
//! from its first words, and from the kicks the music itself has.

use super::super::draw::{haze_ring, rod, sparkle};
use super::backdrops::{beam, ellipse};
use super::*;
use crate::party_scenes::{hex, Edge, Ink, Layer, Level, Mark, Move, Paint, Rim, Shape};
use crate::party_styles::Part;
use std::f32::consts::{PI, TAU};

/// Where the song stands for its scene (Back In Black's helmet reads it too).
pub(super) struct Feel {
    /// How much it is in each part now (they cross over, and add up to 1): the intro, a verse, the
    /// climb to a chorus, a chorus, a solo, the outro.
    pub(super) parts: [f32; 6],
    /// How much nothing is sung now (0-1): the motif takes the middle.
    pub(super) free: f32,
    /// How much the song's title stands low on the screen, as the card shows it between the words.
    title: f32,
    /// How much of the scene stands: down after the last words.
    on: f32,
    /// When its first words come (s): the beats are counted from there.
    start: f32,
    /// Seconds a beat; which beat it is and how far into it (0-1); how hard the beat hits now.
    len: f32,
    pub(super) beat: i64,
    pub(super) phase: f32,
    pub(super) hit: f32,
}

pub(super) fn feel(cx: &Cx, bpm: f32) -> Feel {
    let (t, ph) = (cx.t, &cx.score.phrases);
    let len = 60.0 / bpm.clamp(40.0, 240.0);
    let start = ph.first().map_or(0.0, |p| p.from);
    let b = (t - start) / len;
    let (beat, phase) = (b.floor() as i64, b.rem_euclid(1.0));
    let hit = (-phase * len * 8.0).exp().max(cx.kick);
    let mut f = Feel { parts: [0.0; 6], free: 0.0, title: 0.0, on: 1.0, start, len, beat, phase, hit };
    if ph.is_empty() {
        // (A song without words: its own loudness tells a drop from a lull.)
        let loud = smooth(((cx.loud(0.05) + cx.loud(0.3) + cx.loud(0.6)) / 3.0 - 0.18) / 0.35);
        (f.parts, f.free) = ([0.0, 0.0, 0.0, loud, 1.0 - loud, 0.0], 1.0);
        return f;
    }
    // (In a chorus, or within a little of one; climbing to the next in the six seconds before it.)
    let done = ph.partition_point(|p| p.until <= t);
    let (last, next) = (done.checked_sub(1).map(|i| &ph[i]), ph.get(done));
    let chorus = match (last, next) {
        (_, Some(n)) if n.from <= t => f32::from(u8::from(n.chorus)),
        (Some(l), Some(n)) if l.chorus && n.chorus => 1.0,
        (Some(l), _) if l.chorus => 1.0 - smooth((t - l.until) / 2.5),
        _ => 0.0,
    };
    let coming = ph[done..].iter().find(|p| p.chorus).map_or(f32::MAX, |p| p.from - t);
    let build = if coming > 0.0 && coming < 6.0 { smooth(1.0 - coming / 6.0) * (1.0 - chorus) } else { 0.0 };
    let verse = (1.0 - chorus - build).max(0.0);
    match cx.score.part(t) {
        Part::Intro { left } => {
            let climb = smooth(1.0 - left / 6.0);
            (f.parts, f.free) = ([1.0 - climb, 0.0, climb, 0.0, 0.0, 0.0], smooth((left - 0.3) / 0.8));
            f.title = if t + left < 1.6 { 0.0 } else { smooth(t / 0.45) * smooth(left / 0.3) };
        }
        Part::Outro { since } => {
            let out = smooth(since / 2.5);
            f.parts = [0.0, verse * (1.0 - out), 0.0, chorus * (1.0 - out), 0.0, out];
            (f.free, f.on, f.title) = (smooth((since - 0.5) / 0.8), 1.0 - 0.88 * smooth((since - 6.0) / 10.0), smooth(since / 0.45));
        }
        Part::Break { long, into } => {
            // (A long break is a solo: the motif takes the middle.)
            let open = if long > 6.0 { smooth(into / 0.8) * smooth((long - into - 0.3) / 0.8) } else { 0.0 };
            let solo = open * (1.0 - build);
            let rest = 1.0 - solo;
            f.parts = [0.0, verse * rest, build, chorus * rest, solo, 0.0];
            f.free = open;
            f.title = if long < 1.6 { 0.0 } else { smooth(into / 0.45) * smooth((long - into) / 0.3) };
        }
        _ => f.parts = [0.0, verse, build, chorus, 0.0, 0.0],
    }
    let sum: f32 = f.parts.iter().sum();
    f.parts.iter_mut().for_each(|p| *p /= sum.max(1e-3));
    f
}

/// How strongly a layer stands now: its level in the parts the song is in, lifted by the beat.
fn strength(level: &Level, f: &Feel) -> f32 {
    let wants = [level.intro, level.verse, level.build, level.chorus, level.solo, level.outro];
    let base: f32 = wants.iter().zip(f.parts).map(|(w, p)| w * p).sum();
    base * f.on * (1.0 - 0.5 * level.beat + level.beat * f.hit)
}

/// The song's scene, every layer from the back to the front; at its start they come one by one,
/// all within two seconds.
pub(super) fn paint(cx: &mut Cx, key: &str) {
    let Some(song) = crate::party_scenes::find(key) else { return };
    let (f, n) = (feel(cx, song.bpm), song.layers.len() as f32);
    for (i, layer) in song.layers.iter().enumerate() {
        let comes = if cx.score.phrases.is_empty() { 1.0 } else { smooth((cx.t - 1.2 * i as f32 / n) / 0.8) };
        let s = strength(&layer.level, &f) * comes;
        if s > 0.004 {
            draw(cx, layer, s, &f, i);
        }
    }
}

fn draw(cx: &mut Cx, layer: &Layer, s: f32, f: &Feel, i: usize) {
    let [a, b] = layer.colours.map(|c| rgb(hex(c)));
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let place = |(x, y): (f32, f32)| vec2(x * half.x, y * half.y);
    // (Sizes are halves of the shorter side, so a tall screen's pieces are no larger than a wide one's.)
    let side = half.min_elem();
    let alpha = s.min(1.0);
    let salt = i as u32 * 131;
    match layer.paint {
        Paint::Sky { horizon } => {
            let hy = horizon.clamp(-1.0, 1.0) * half.y;
            let rows = [(-half.y - 2.0, holo::a(a, 0.24 * alpha)), (hy, holo::a(b, 0.32 * alpha)), ((hy + 0.3 * half.y).min(half.y + 2.0), Color32::TRANSPARENT)];
            cx.out.net(2, 3, &|x, y| {
                let (yy, c) = rows[(y * 2.0).round() as usize];
                (on(vec2((x * 2.0 - 1.0) * (half.x + 2.0), yy)), c)
            });
        }
        Paint::Stars { n, drift, warp } => {
            let reach = half.length();
            for k in 0..n as usize {
                let twinkle = 0.55 + 0.45 * (t * (0.8 + 2.2 * rnd(k, salt + 3)) + 6.0 * rnd(k, salt + 4)).sin();
                let big = (0.7 + 1.8 * rnd(k, salt + 5).powi(3)) * u;
                let level = alpha * twinkle * (0.3 + 0.7 * rnd(k, salt + 6));
                if warp > 0.0 {
                    // (Out of the middle at the eye, the faster and longer the more the song is lit.)
                    let way = Vec2::angled(rnd(k, salt + 1) * TAU);
                    let r = (rnd(k, salt + 2) + t * (0.04 + 0.4 * warp * s) * (0.5 + rnd(k, salt + 7))).fract();
                    let at = way * r * r * reach;
                    let long = (0.004 + 0.2 * warp * s.min(1.2)) * r * reach;
                    cx.out.stroke(&[on(at - way * long), on(at)], false, big * (0.6 + r), holo::a(holo::mix(b, a, r), level * (0.3 + r)));
                } else {
                    let x = ((rnd(k, salt + 1) + drift * t).rem_euclid(1.0) * 2.0 - 1.0) * half.x * 1.02;
                    let at = on(vec2(x, (rnd(k, salt + 2) * 2.0 - 1.0) * half.y));
                    if big > 1.8 * u {
                        cx.out.haze(holo::a(b, 0.35 * level), &|x| haze_ring(at, big * (1.0 + 3.0 * x)));
                    }
                    cx.out.fill(&dot(at, big), holo::a(holo::mix(a, Color32::WHITE, 0.4), level));
                }
            }
        }
        Paint::Fall { shape, n, size, speed, sway } => {
            let count = (f32::from(n) * (0.35 + 0.65 * s.min(1.2))) as usize;
            let span = 2.0 * half.y + 0.5 * half.y;
            for k in 0..count {
                let near = 0.55 + 0.75 * rnd(k, salt + 13);
                let y = (rnd(k, salt + 11) * span + t * speed * near * half.y).rem_euclid(span) - span / 2.0;
                let x = (rnd(k, salt + 12) * 2.0 - 1.0) * half.x * 1.05 + sway * 0.06 * half.y * near * (t * (0.7 + 0.8 * rnd(k, salt + 14)) + 9.0 * rnd(k, salt + 15)).sin();
                let turn = t * (0.6 + 1.8 * rnd(k, salt + 16)) * if rnd(k, salt + 17) < 0.5 { -1.0 } else { 1.0 } + TAU * rnd(k, salt + 18);
                let way = vec2(sway * 0.2 * (t + k as f32).cos(), speed.signum()).normalized();
                piece(cx, shape, on(vec2(x, y)), size * side * near * u, turn, way, [a, b], alpha * (0.4 + 0.6 * near) * calm(f, y / half.y), k);
            }
        }
        Paint::Burst { shape, at, n, size, every } => {
            if s < 0.3 {
                return;
            }
            let every = i64::from(every.max(1));
            let last = f.beat - f.beat.rem_euclid(every);
            for back in 0..3 {
                let k = last - back * every;
                let age = t - (f.start + k as f32 * f.len);
                if !(0.0..1.6).contains(&age) {
                    continue;
                }
                let from = place(at);
                for j in 0..n as usize {
                    let seed = (k.rem_euclid(9973) as usize) * 131 + j;
                    let way = Vec2::angled(rnd(seed, salt + 21) * TAU);
                    let fly = (0.45 + 0.9 * rnd(seed, salt + 22)) * half.y * 0.9;
                    let p = from + way * fly * age * (1.0 - 0.3 * age) + vec2(0.0, 0.5 * half.y * age * age);
                    piece(cx, shape, on(p), size * side * u * (0.6 + 0.6 * rnd(seed, salt + 23)), age * 6.0 * (rnd(seed, salt + 24) - 0.5) + TAU * rnd(seed, salt + 25), way, [a, b], alpha * (1.0 - age / 1.6).powf(1.5), seed);
                }
            }
        }
        Paint::Rain { n, slant, speed } => {
            let reach = 2.0 * half.y + 300.0;
            let count = (f32::from(n) * (0.3 + 0.7 * s.min(1.2))) as usize;
            for k in 0..count {
                let y = -half.y - 150.0 + (rnd(k, salt + 52) * reach + t * speed * half.y * (2.2 + rnd(k, salt + 54))).rem_euclid(reach);
                let x = -half.x - 150.0 + rnd(k, salt + 51) * (2.0 * half.x + 300.0) - slant * y;
                let long = 40.0 + 30.0 * rnd(k, salt + 55);
                cx.out.stroke(&[on(vec2(x, y)), on(vec2(x + slant * long, y + long))], false, 1.3 * u, holo::a(holo::mix(a, b, rnd(k, salt + 56)), (0.16 + 0.14 * alpha) * alpha));
            }
            // (Splashes along the bottom.)
            for k in 0..count / 6 {
                let each = 0.45 + 0.3 * rnd(k, salt + 57);
                let age = (t / each + rnd(k, salt + 58)).fract();
                let at = on(vec2((rnd(k, salt + 59 + (t / each) as u32 % 7) * 2.0 - 1.0) * half.x, half.y * (0.86 + 0.12 * rnd(k, salt + 60))));
                cx.out.stroke(&ellipse(at, vec2(26.0, 6.0) * (0.3 + age) * u, 16), true, 1.2 * u, holo::a(b, 0.35 * alpha * (1.0 - age)));
            }
        }
        Paint::Grid { horizon, speed, cells } => {
            let hy = horizon * half.y;
            let deep = half.y - hy;
            let lit = alpha * (0.75 + 0.4 * f.hit);
            let run = (t * speed).fract();
            for k in 0..16 {
                let z = k as f32 + 1.0 - run;
                let y = hy + deep * 1.25 / (0.35 * z + 0.25);
                if y > half.y + 4.0 {
                    continue;
                }
                let near = ((y - hy) / deep).clamp(0.0, 1.0);
                cx.out.stroke(&[on(vec2(-half.x - 4.0, y)), on(vec2(half.x + 4.0, y))], false, (1.0 + 1.6 * near) * u, holo::a(a, lit * (0.12 + 0.5 * near)));
            }
            let cells = i32::from(cells.max(2));
            for j in -cells..=cells {
                let x = j as f32 / cells as f32 * half.x * 2.6;
                cx.out.stroke(&[on(vec2(x * 0.02, hy)), on(vec2(x, half.y + 4.0))], false, 1.4 * u, holo::a(a, lit * 0.32));
            }
            cx.out.stroke(&[on(vec2(-half.x, hy)), on(vec2(half.x, hy))], false, 2.0 * u, holo::a(b, lit * 0.7));
            cx.out.haze(holo::a(b, 0.2 * lit), &|x| ellipse(on(vec2(0.0, hy)), vec2(half.x * 1.1, 0.12 * half.y) * (0.3 + 0.9 * x) * u, 24));
        }
        Paint::Sun { at, r, bands } => {
            let (c, r) = (place(at), r * side);
            cx.out.haze(holo::a(b, 0.28 * alpha * (0.85 + 0.3 * f.hit)), &|x| ellipse(on(c), vec2(r, r) * (0.9 + 1.6 * x) * u, 28));
            // (Cut into bands towards its foot that run down: each piece between two cuts is one
            // net, its round sides drawn soft, so no seam shows.)
            const SLICES: usize = 48;
            let v = |k: usize| -1.0 + 2.0 * k as f32 / SLICES as f32;
            let cut = |k: usize| {
                let y = (v(k) + v(k + 1)) / 2.0;
                let x = (y + 0.1) / 1.1;
                bands > 0 && y > -0.1 && (x * f32::from(bands) - t * 0.35).rem_euclid(1.0) < 0.12 + 0.45 * x
            };
            let edge = |y: f32, side: f32| on(c + vec2(side * (1.0 - y * y).max(0.0).sqrt() * r, y * r));
            let tint = |y: f32| holo::a(holo::mix(a, b, (y + 1.0) / 2.0), 0.9 * alpha);
            let mut k = 0;
            while k < SLICES {
                if cut(k) {
                    k += 1;
                    continue;
                }
                let from = k;
                while k < SLICES && !cut(k) {
                    k += 1;
                }
                let (top, foot) = (v(from), v(k));
                cx.out.net(2, k - from + 1, &|x, y| { let yy = mix(top, foot, y); (edge(yy, x * 2.0 - 1.0), tint(yy)) });
                for side in [-1.0, 1.0] {
                    let arc: Vec<Pos2> = (0..=k - from).map(|j| edge(v(from + j), side)).collect();
                    cx.out.stroke(&arc, false, 1.2, tint((top + foot) / 2.0));
                }
            }
        }
        Paint::Skyline { horizon, height, seed } => {
            let hy = horizon * half.y;
            let seed = usize::from(seed) * 977;
            for row in 0..2usize {
                let far = row == 0;
                let tall = height * half.y * if far { 0.7 } else { 1.0 };
                let body = holo::mix(Color32::from_rgb(5, 5, 8), b, if far { 0.3 } else { 0.1 });
                let (mut x, mut k) = (-half.x - 30.0 - 60.0 * rnd(seed + row, 40), 0usize);
                while x < half.x + 30.0 && k < 60 {
                    let id = seed + row * 1000 + k;
                    let w = (0.045 + 0.08 * rnd(id, 41)) * half.x.max(half.y);
                    let h = (0.22 + 0.78 * rnd(id, 42).powf(1.4)) * tall;
                    let top = hy - h;
                    cx.out.fill(&[on(vec2(x, top)), on(vec2(x + w, top)), on(vec2(x + w, hy + 2.0)), on(vec2(x, hy + 2.0))], holo::a(body, 0.95 * alpha));
                    cx.out.stroke(&[on(vec2(x, top)), on(vec2(x + w, top))], false, 1.2 * u, holo::a(a, (if far { 0.12 } else { 0.28 }) * alpha));
                    if !far {
                        let (cols, rows) = (((w - 8.0) / 15.0) as usize, ((h - 16.0) / 24.0) as usize);
                        for (cx_, cy) in (0..cols.min(6)).flat_map(|c| (0..rows.min(14)).map(move |r| (c, r))) {
                            let win = id * 97 + cx_ * 13 + cy;
                            let blink = rnd(win, 45) < 0.1 && (f.beat + win as i64).rem_euclid(4) < 2;
                            if rnd(win, 44) > 0.38 || blink {
                                continue;
                            }
                            let p = vec2(x + 6.0 + cx_ as f32 * 15.0, top + 10.0 + cy as f32 * 24.0);
                            cx.out.fill(&[on(p), on(p + vec2(7.0, 0.0)), on(p + vec2(7.0, 11.0)), on(p + vec2(0.0, 11.0))], holo::a(holo::mix(a, Color32::WHITE, 0.25 * rnd(win, 46)), (0.35 + 0.35 * rnd(win, 47)) * alpha));
                        }
                        if rnd(id, 48) < 0.25 && h > 0.6 * tall {
                            let tip = vec2(x + w / 2.0, top - 0.12 * h);
                            cx.out.stroke(&[on(vec2(tip.x, top)), on(tip)], false, 1.5 * u, holo::a(body, alpha));
                            let blink = 0.5 + 0.5 * (t * 2.6 + k as f32).sin();
                            cx.out.haze(holo::a(a, 0.5 * alpha * blink), &|x| haze_ring(on(tip), (3.0 + 9.0 * x) * u));
                        }
                    }
                    x += w + 4.0 + 10.0 * rnd(id, 49);
                    k += 1;
                }
            }
        }
        Paint::Ridge { horizon, height, rough, speed, rows } => {
            let rows = rows.max(1) as usize;
            for r in 0..rows {
                let near = if rows > 1 { r as f32 / (rows - 1) as f32 } else { 1.0 };
                let base = (horizon + 0.14 * near) * half.y;
                let tall = height * half.y * (0.5 + 0.5 * near);
                let shift = t * speed * (0.35 + 0.9 * near) + r as f32 * 3.7;
                let top = |x: f32| {
                    let v = x / half.x + shift;
                    let soft = 0.5 * (v * 1.6 + r as f32).sin() + 0.3 * (v * 3.4 + 2.1 * r as f32).sin() + 0.2 * (v * 6.1 + 0.7).sin();
                    let sharp = 2.0 * ((v * 2.3 + 0.37 * r as f32).fract() - 0.5).abs() * 2.0 - 1.0 + 0.35 * (2.0 * ((v * 7.1).fract() - 0.5).abs() * 2.0 - 1.0);
                    base - tall * (0.5 + 0.5 * mix(soft, sharp, rough))
                };
                let body = holo::mix(b, Color32::from_rgb(4, 4, 6), 0.35 + 0.6 * near);
                cx.out.net(72, 2, &|x, y| {
                    let xx = (x * 2.0 - 1.0) * (half.x + 6.0);
                    (on(vec2(xx, if y < 0.5 { top(xx) } else { half.y + 6.0 })), holo::a(body, alpha * (0.5 + 0.45 * near)))
                });
                let edge: Vec<Pos2> = (0..72).map(|k| { let xx = (k as f32 / 71.0 * 2.0 - 1.0) * (half.x + 6.0); on(vec2(xx, top(xx))) }).collect();
                cx.out.stroke(&edge, false, (1.0 + near) * u, holo::a(a, alpha * (0.12 + 0.4 * near) * (0.8 + 0.4 * f.hit)));
            }
        }
        Paint::Beams { n, from, spread, sweep } => {
            let n = n.max(1) as usize;
            for k in 0..n {
                let x = if n > 1 { k as f32 / (n - 1) as f32 - 0.5 } else { 0.0 };
                let (origin, aim) = match from {
                    Edge::Bottom => (vec2(x * 1.6 * half.x, half.y + 30.0), -PI / 2.0),
                    Edge::Top => (vec2(x * 1.6 * half.x, -half.y - 30.0), PI / 2.0),
                    Edge::Left => (vec2(-half.x - 30.0, x * 1.4 * half.y), 0.0),
                    Edge::Right => (vec2(half.x + 30.0, x * 1.4 * half.y), PI),
                };
                let swing = 0.5 * spread * (t * sweep * TAU * 0.5 + k as f32 * 1.7).sin();
                let angle = aim + x * spread + swing;
                let colour = if k % 2 == 0 { a } else { b };
                beam(cx, origin, Vec2::angled(angle), 2.3 * half.y, 0.25, colour, 0.2 * alpha * (0.75 + 0.5 * f.hit));
                cx.out.haze(holo::a(colour, 0.45 * alpha), &|x| haze_ring(on(origin), (8.0 + 40.0 * x) * u));
            }
        }
        Paint::Lasers { n, at, spread, sweep } => {
            let (n, from) = (n.max(1) as usize, place(at));
            for k in 0..n {
                if s < 0.8 && (k as i64 + f.beat).rem_euclid(2) == 1 {
                    continue;
                }
                let x = if n > 1 { k as f32 / (n - 1) as f32 - 0.5 } else { 0.0 };
                let angle = -PI / 2.0 + x * spread + 0.3 * spread * (t * sweep * TAU + k as f32 * 0.9).sin();
                let end = from + Vec2::angled(angle) * 3.0 * half.y;
                let colour = if k % 2 == 0 { a } else { b };
                cx.out.stroke(&[on(from), on(end)], false, 9.0 * u, holo::a(colour, 0.07 * alpha));
                cx.out.stroke(&[on(from), on(end)], false, 1.6 * u, holo::a(holo::mix(colour, Color32::WHITE, 0.3), 0.7 * alpha));
            }
            cx.out.haze(holo::a(a, 0.5 * alpha * (0.6 + 0.6 * f.hit)), &|x| haze_ring(on(from), (10.0 + 50.0 * x) * u));
        }
        Paint::Rings { at, every, reach, width } => {
            let every = i64::from(every.max(1));
            let last = f.beat - f.beat.rem_euclid(every);
            let each = (every as f32 * f.len * 1.6).min(2.4);
            for back in 0..3 {
                let age = t - (f.start + (last - back * every) as f32 * f.len);
                if !(0.0..each).contains(&age) {
                    continue;
                }
                let x = age / each;
                let r = reach * half.y * (1.0 - (1.0 - x).powi(3));
                let c = on(place(at));
                cx.out.stroke(&ellipse(c, vec2(r, r) * u, 64), true, width * side * u * (1.0 + x), holo::a(holo::mix(a, b, x), alpha * (1.0 - x).powi(2)));
            }
        }
        Paint::Bars { n, edge, height, both } => {
            let n = n.max(4) as usize;
            let sides: &[Edge] = match (edge, both) {
                (Edge::Bottom, true) | (Edge::Top, true) => &[Edge::Bottom, Edge::Top],
                (Edge::Left, true) | (Edge::Right, true) => &[Edge::Left, Edge::Right],
                (one, _) => std::slice::from_ref(match one { Edge::Bottom => &Edge::Bottom, Edge::Top => &Edge::Top, Edge::Left => &Edge::Left, _ => &Edge::Right }),
            };
            for side in sides {
                let across = matches!(side, Edge::Bottom | Edge::Top);
                let span = if across { half.x } else { half.y };
                let step = 2.0 * span / n as f32;
                for k in 0..n {
                    let v = cx.loud(k as f32 / (n - 1) as f32) * s.min(1.2);
                    let long = (0.03 + v) * height * half.y;
                    let at = -span + (k as f32 + 0.5) * step;
                    let w = step * 0.32;
                    // (From the edge inwards: where it stands, and which way is in.)
                    let (foot, inward) = match side {
                        Edge::Bottom => (vec2(at, half.y), vec2(0.0, -1.0)),
                        Edge::Top => (vec2(at, -half.y), vec2(0.0, 1.0)),
                        Edge::Left => (vec2(-half.x, at), vec2(1.0, 0.0)),
                        _ => (vec2(half.x, at), vec2(-1.0, 0.0)),
                    };
                    let sideways = vec2(inward.y, -inward.x) * w;
                    cx.out.net(2, 2, &|x, y| (on(foot + sideways * (x * 2.0 - 1.0) + inward * long * y), holo::a(holo::mix(a, b, y), alpha * (0.55 - 0.4 * y))));
                    cx.out.stroke(&[on(foot - sideways + inward * long), on(foot + sideways + inward * long)], false, 2.0 * u, holo::a(holo::mix(b, Color32::WHITE, 0.4), 0.8 * alpha));
                }
            }
        }
        Paint::Fog { n, y, size, speed } => {
            let span = 2.0 * half.x + 2.4 * size * side;
            for k in 0..n as usize {
                let r = size * side * (0.7 + 0.6 * rnd(k, salt + 61));
                let bx = (rnd(k, salt + 62) * span + t * speed * half.x * (0.6 + 0.8 * rnd(k, salt + 63))).rem_euclid(span) - span / 2.0;
                let by = y * half.y + 0.25 * half.y * (rnd(k, salt + 64) - 0.5) + 0.04 * half.y * (t * 0.3 + k as f32).sin();
                let c = on(vec2(bx, by));
                cx.out.haze(holo::a(holo::mix(a, b, rnd(k, salt + 65)), 0.11 * alpha), &|x| ellipse(c, vec2(1.7 * r, r) * (0.35 + 0.8 * x) * u, 20));
            }
        }
        Paint::Tunnel { at, n, sides, twist, speed } => {
            let (c, n) = (place(at), n.max(2) as usize);
            let run = (t * speed).rem_euclid(1.0);
            for k in 0..n {
                let d = (k as f32 + 1.0 - run) / n as f32;
                let z = 0.18 + d * 3.2;
                let r = 0.55 * half.y.max(half.x * 0.7) / z;
                let turn = twist * (k as f32 + 1.0 - run) + t * 0.15;
                let ring: Vec<Pos2> = if sides < 3 {
                    ellipse(on(c), vec2(r, r) * u, 56)
                } else {
                    (0..sides).map(|j| on(c + Vec2::angled(turn + f32::from(j) * TAU / f32::from(sides)) * r)).collect()
                };
                let near = 1.0 - d;
                cx.out.stroke(&ring, true, (1.0 + 3.0 * near) * u, holo::a(holo::mix(b, a, near), alpha * near.powf(1.3) * (0.6 + 0.5 * f.hit)));
            }
        }
        Paint::Rays { at, n, turn } => {
            let (c, n) = (place(at), n.max(2) as usize);
            let reach = 2.4 * half.length();
            let wide = PI / n as f32 * 0.5;
            for k in 0..n {
                let angle = k as f32 * TAU / n as f32 + t * turn;
                let colour = holo::a(if k % 2 == 0 { a } else { b }, 0.14 * alpha * (0.8 + 0.4 * f.hit));
                let (l, r) = (Vec2::angled(angle - wide) * reach, Vec2::angled(angle + wide) * reach);
                cx.out.net(2, 2, &|x, y| (on(c + if x < 0.5 { l } else { r } * y), if y < 0.5 { colour } else { holo::a(colour, 0.15) }));
            }
        }
        Paint::Ribbons { n, y, waves, speed } => {
            for k in 0..n.max(1) as usize {
                let colour = holo::mix(a, b, k as f32 / f32::from(n.max(2) - 1));
                let flow = t * speed + k as f32 * 1.7;
                let mid_y = |x: f32| y * half.y + 0.16 * half.y * (waves * PI * x / half.x + flow).sin() + 0.06 * half.y * (2.3 * waves * PI * x / half.x - 1.3 * flow).sin() + (k as f32 - f32::from(n) / 2.0) * 0.07 * half.y;
                let thick = |x: f32| (0.05 + 0.04 * (1.7 * x / half.x + flow * 0.7).sin().abs()) * half.y * (1.0 + 0.3 * f.hit);
                let level = 0.24 * alpha;
                cx.out.net(64, 3, &|x, row| {
                    let xx = (x * 2.0 - 1.0) * (half.x + 6.0);
                    let (dy, c) = match (row * 2.0).round() as usize {
                        0 => (-thick(xx), Color32::TRANSPARENT),
                        1 => (0.0, holo::a(colour, level)),
                        _ => (thick(xx) * 2.6, Color32::TRANSPARENT),
                    };
                    (on(vec2(xx, mid_y(xx) + dy)), c)
                });
            }
        }
        Paint::Stripes { n, angle, speed } => {
            let n = n.max(2) as usize;
            let normal = vec2(angle.cos(), angle.sin());
            let along = vec2(-normal.y, normal.x);
            let reach = half.length() * 1.15;
            let wide = 2.0 * reach / n as f32;
            for k in 0..n {
                let c = ((k as f32 + (t * speed).rem_euclid(1.0)) / n as f32 * 2.0 - 1.0) * reach;
                let quad = [(-0.25, -1.0), (0.25, -1.0), (0.25, 1.0), (-0.25, 1.0)].map(|(w, l)| on(normal * (c + w * wide) + along * l * reach));
                cx.out.fill(&quad, holo::a(if k % 2 == 0 { a } else { b }, 0.1 * alpha));
            }
        }
        Paint::Dots { size } => {
            let gap = (size * side).max(2.0 * half.x / 44.0);
            let (nx, ny) = ((half.x / gap) as i32 + 1, (half.y / gap) as i32 + 1);
            for (x, y) in (-nx..=nx).flat_map(|x| (-ny..=ny).map(move |y| (x, y))) {
                let p = vec2(x as f32 + if y % 2 == 0 { 0.0 } else { 0.5 }, y as f32) * gap;
                let swell = 0.5 + 0.5 * (p.x / half.x * 2.1 + t * 0.7).sin() * (p.y / half.y * 1.6 - t * 0.5).cos();
                let r = gap * 0.42 * (0.15 + 0.85 * swell) * (0.75 + 0.35 * f.hit);
                if r > 0.6 {
                    cx.out.fill(&dot(on(p), r * u), holo::a(holo::mix(a, b, swell), 0.15 * alpha));
                }
            }
        }
        Paint::Scan { gap, glitch } => {
            let gap = (gap * half.y).max(3.0);
            let mut y = -half.y;
            while y < half.y {
                cx.out.stroke(&[on(vec2(-half.x, y)), on(vec2(half.x, y))], false, 1.0 * u, holo::a(b, 0.06 * alpha));
                y += gap;
            }
            let bar = ((t * 0.22).fract() * 2.6 - 1.3) * half.y;
            cx.out.net(2, 3, &|x, row| (on(vec2((x * 2.0 - 1.0) * half.x, bar + (row - 0.5) * 0.3 * half.y)), holo::a(a, if (row - 0.5).abs() < 0.1 { 0.07 * alpha } else { 0.0 })));
            if glitch > 0.0 && f.hit > 0.5 {
                for j in 0..(8.0 * glitch) as usize {
                    let seed = (f.beat.rem_euclid(9973) as usize) * 31 + j;
                    let (y, h) = ((rnd(seed, salt + 71) * 2.0 - 1.0) * half.y, (0.015 + 0.06 * rnd(seed, salt + 72)) * half.y);
                    let (x, w) = ((rnd(seed, salt + 73) * 2.0 - 1.0) * half.x, (0.2 + 0.6 * rnd(seed, salt + 74)) * half.x);
                    let shift = (rnd(seed, salt + 75) - 0.5) * 0.12 * half.x;
                    for (dx, colour) in [(shift, a), (-shift, b)] {
                        cx.out.fill(&[on(vec2(x + dx, y)), on(vec2(x + w + dx, y)), on(vec2(x + w + dx, y + h)), on(vec2(x + dx, y + h))], holo::a(colour, 0.2 * alpha * glitch * f.hit));
                    }
                }
            }
        }
        Paint::Crowd { n, height } => {
            let n = n.max(3) as usize;
            let dark = Color32::from_rgb(5, 5, 7);
            for k in 0..n {
                let tall = height * half.y * (0.75 + 0.5 * rnd(k, salt + 81));
                let x = (-1.0 + (k as f32 + 0.5) * 2.0 / n as f32) * half.x + (rnd(k, salt + 82) - 0.5) * half.x / n as f32;
                let jump = ((f.beat as f32 + f.phase + 0.25 * rnd(k, salt + 83)) * PI).sin().abs() * 0.07 * tall * s.min(1.2);
                let head = vec2(x, half.y - tall * 0.78 - jump);
                let r = tall * 0.13;
                cx.out.fill(&ellipse(on(head + vec2(0.0, tall * 0.48)), vec2(tall * 0.27, tall * 0.34) * u, 20), holo::a(dark, 0.96));
                cx.out.fill(&ellipse(on(head), vec2(r, r * 1.1) * u, 18), holo::a(dark, 0.96));
                cx.out.stroke(&ellipse(on(head), vec2(r, r * 1.1) * u, 18), true, 1.4 * u, holo::a(a, 0.3 * alpha));
                if rnd(k, salt + 84) < 0.55 {
                    for side in [-1.0, 1.0] {
                        let sway = 0.25 * (t * 2.0 + k as f32).sin();
                        let shoulder = head + vec2(side * tall * 0.2, tall * 0.3);
                        let hand = shoulder + Vec2::angled(-PI / 2.0 + side * (0.35 + sway)) * tall * 0.55;
                        cx.out.fill(&rod(on(shoulder), on(hand), tall * 0.075 * u), holo::a(dark, 0.96));
                    }
                }
            }
        }
        Paint::Frame { rim, inset } => frame(cx, rim, inset, [a, b], alpha, f),
        Paint::Motif { art, at, size, n, moves } => motif(cx, art, place(at), size, n, moves, [a, b], s, f),
        Paint::Flash => {
            if f.beat.rem_euclid(4) == 0 {
                let x = 0.08 * f.parts[3] * alpha * (-f.phase * f.len * 6.0).exp();
                cx.out.net(2, 2, &|x_, y| (on(vec2((x_ * 2.0 - 1.0) * (half.x + 2.0), (y * 2.0 - 1.0) * (half.y + 2.0))), holo::a(a, x)));
            }
        }
    }
}

/// A small round spot.
fn dot(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..8).map(|k| c + Vec2::angled(k as f32 * TAU / 8.0) * r).collect()
}

/// An ellipse about `c`, `r` across and down, turned by `turn`.
fn oval(c: Pos2, r: Vec2, turn: f32, n: usize) -> Vec<Pos2> {
    let turn = Rot2::from_angle(turn);
    (0..n).map(|k| c + turn * (Vec2::angled(k as f32 * TAU / n as f32) * r)).collect()
}

/// How much of what flies stands where the words are (`y` from -1 to 1): less while they are shown.
fn calm(f: &Feel, y: f32) -> f32 {
    mix(0.45 + 0.55 * smooth((y.abs() - 0.15) / 0.45), 1.0, f.free)
}

/// One thing that falls, rises or flies, `r` large at `at`, turned by `turn`, going `way`;
/// `k` tells it from the others.
#[allow(clippy::too_many_arguments)]
fn piece(cx: &mut Cx, shape: Shape, at: Pos2, r: f32, turn: f32, way: Vec2, [a, b]: [Color32; 2], alpha: f32, k: usize) {
    if alpha < 0.004 || r < 0.3 {
        return;
    }
    let spin = Rot2::from_angle(turn);
    let pts = |list: &[(f32, f32)]| list.iter().map(|(x, y)| at + spin * vec2(*x, *y) * r).collect::<Vec<Pos2>>();
    let main = holo::a(a, alpha);
    match shape {
        Shape::Dot => cx.out.fill(&dot(at, r), main),
        Shape::Streak => cx.out.stroke(&[at - way * r * 3.0, at], false, r * 0.45, main),
        Shape::Spark => {
            cx.out.haze(holo::a(a, 0.35 * alpha), &|x| haze_ring(at, r * (0.6 + 2.0 * x)));
            cx.out.fill(&sparkle(at, r * 1.5), holo::a(holo::mix(a, Color32::WHITE, 0.55), alpha));
        }
        Shape::Ember => {
            cx.out.haze(holo::a(b, 0.4 * alpha), &|x| haze_ring(at, r * (0.5 + 2.2 * x)));
            cx.out.fill(&dot(at, r * 0.55), holo::a(holo::mix(a, Color32::WHITE, 0.35), alpha));
        }
        Shape::Petal => cx.out.fill(&oval(at, vec2(r, r * 0.42), turn, 14), main),
        Shape::Confetti => {
            let flip = (turn * 1.7).cos();
            let colour = holo::a(if k % 2 == 0 { a } else { b }, alpha);
            cx.out.fill(&pts(&[(-0.6 * flip, -0.35), (0.6 * flip, -0.35), (0.6 * flip, 0.35), (-0.6 * flip, 0.35)]), colour);
        }
        Shape::Heart => {
            let heart: Vec<Pos2> = (0..24).map(|j| {
                let s = j as f32 * TAU / 24.0;
                at + spin * vec2(16.0 * s.sin().powi(3), -(13.0 * s.cos() - 5.0 * (2.0 * s).cos() - 2.0 * (3.0 * s).cos() - (4.0 * s).cos())) * (r / 16.0)
            }).collect();
            cx.out.fill(&heart, main);
        }
        Shape::Star => {
            let star: Vec<Pos2> = (0..10).map(|j| at + spin * Vec2::angled(-PI / 2.0 + j as f32 * PI / 5.0) * r * if j % 2 == 0 { 1.0 } else { 0.42 }).collect();
            cx.out.fill(&star, main);
        }
        Shape::Note => {
            let head = at + spin * vec2(-0.25, 0.55) * r;
            cx.out.fill(&oval(head, vec2(0.42, 0.3) * r, turn - 0.4, 14), main);
            let (foot, top) = (at + spin * vec2(0.13, 0.5) * r, at + spin * vec2(0.13, -0.9) * r);
            cx.out.stroke(&[foot, top], false, r * 0.12, main);
            cx.out.stroke(&[top, at + spin * vec2(0.6, -0.45) * r], false, r * 0.14, main);
        }
        Shape::Bubble => {
            cx.out.stroke(&oval(at, vec2(r, r), 0.0, 24), true, (r * 0.1).max(1.0), holo::a(b, alpha));
            cx.out.fill(&dot(at + vec2(-0.4, -0.4) * r, r * 0.18), holo::a(Color32::WHITE, 0.8 * alpha));
        }
        Shape::Leaf => {
            let leaf: Vec<Pos2> = (0..16).map(|j| {
                let s = j as f32 / 16.0 * TAU;
                at + spin * vec2(s.cos(), 0.45 * s.sin() * s.cos().abs().sqrt()) * r
            }).collect();
            cx.out.fill(&leaf, main);
            cx.out.stroke(&pts(&[(-1.0, 0.0), (1.0, 0.0)]), false, (r * 0.08).max(1.0), holo::a(b, alpha));
        }
        Shape::Bill => {
            let flip = (turn * 1.3).cos().abs().max(0.15);
            cx.out.fill(&pts(&[(-1.0, -0.5 * flip), (1.0, -0.5 * flip), (1.0, 0.5 * flip), (-1.0, 0.5 * flip)]), main);
            cx.out.stroke(&pts(&[(-0.8, -0.35 * flip), (0.8, -0.35 * flip), (0.8, 0.35 * flip), (-0.8, 0.35 * flip)]), true, (r * 0.06).max(1.0), holo::a(b, alpha));
            cx.out.fill(&oval(at, vec2(0.28, 0.28 * flip) * r, turn, 12), holo::a(b, alpha));
        }
        Shape::Coin => {
            let flip = (turn * 1.5).cos();
            cx.out.fill(&oval(at, vec2(r * flip.abs().max(0.08), r), 0.0, 20), main);
            cx.out.stroke(&oval(at, vec2(r * 0.75 * flip.abs().max(0.06), r * 0.75), 0.0, 20), true, (r * 0.1).max(1.0), holo::a(b, alpha));
        }
        Shape::Gem => {
            let gem = pts(&[(0.0, -1.0), (0.75, -0.35), (0.5, 0.8), (-0.5, 0.8), (-0.75, -0.35)]);
            cx.out.fill(&gem, main);
            cx.out.stroke(&pts(&[(-0.75, -0.35), (0.0, 0.1), (0.75, -0.35)]), false, (r * 0.07).max(1.0), holo::a(Color32::WHITE, 0.6 * alpha));
        }
        Shape::Drop => {
            let drop: Vec<Pos2> = (0..18).map(|j| {
                let s = j as f32 / 18.0 * TAU;
                at + spin * vec2(0.62 * s.sin() * (1.0 - s.cos()) * 0.62, -s.cos() * 0.9) * r
            }).collect();
            cx.out.fill(&drop, main);
        }
        Shape::Bat => {
            let flap = 0.35 * (cx.t * 9.0 + k as f32).sin();
            let bat = pts(&[(0.0, -0.25), (0.35, -0.45 + flap), (1.0, -0.6 + 1.4 * flap), (0.8, 0.0), (0.55, 0.05), (0.3, 0.3), (0.0, 0.2), (-0.3, 0.3), (-0.55, 0.05), (-0.8, 0.0), (-1.0, -0.6 + 1.4 * flap), (-0.35, -0.45 + flap)]);
            cx.out.fill(&bat, main);
        }
        Shape::Pixel => cx.out.fill(&[at + vec2(-r, -r), at + vec2(r, -r), at + vec2(r, r), at + vec2(-r, r)], main),
        Shape::Shard => {
            let shard = pts(&[(0.0, -1.0), (0.55, 0.6), (-0.45, 0.35)]);
            cx.out.fill(&shard, holo::a(a, 0.45 * alpha));
            cx.out.stroke(&shard, true, (r * 0.06).max(1.0), holo::a(holo::mix(b, Color32::WHITE, 0.5), alpha));
        }
        Shape::Glyph(sign) => glyph(cx, sign, at, r * 2.0, turn * 0.3, main),
    }
}

/// A pictograph of the symbol font, `high` points tall about `c`, turned by `turn`.
fn glyph(cx: &mut Cx, sign: &str, c: Pos2, high: f32, turn: f32, colour: Color32) {
    let g = text(Face::Symbols, sign);
    let [up, down] = g.reach();
    let size = high / (up + down).max(0.05);
    let (middle, turn) = (vec2(0.0, (down - up) / 2.0), Rot2::from_angle(turn));
    cx.out.word(&g, size, colour, Blur::None, &|_, _| Some(STILL), &|v| Some(c + turn * ((v - middle) * size)));
}

/// A frame round the screen.
fn frame(cx: &mut Cx, rim: Rim, inset: f32, [a, b]: [Color32; 2], alpha: f32, f: &Feel) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let edge = half - Vec2::splat(inset * half.y);
    let corners = [vec2(-edge.x, -edge.y), vec2(edge.x, -edge.y), vec2(edge.x, edge.y), vec2(-edge.x, edge.y)];
    let round: Vec<Pos2> = corners.iter().map(|c| on(*c)).collect();
    match rim {
        Rim::Bulbs => {
            let around = 4.0 * (edge.x + edge.y);
            let n = (around / 38.0) as usize;
            for k in 0..n {
                let mut d = k as f32 / n as f32 * around;
                let p = corners.iter().zip(corners.iter().cycle().skip(1)).find_map(|(p, q)| {
                    let side = (*q - *p).length();
                    if d <= side { Some(*p + (*q - *p) * (d / side)) } else { d -= side; None }
                }).unwrap_or(corners[0]);
                let lit = if (k as i64 + f.beat).rem_euclid(3) == 0 { 1.0 } else { 0.25 };
                cx.out.haze(holo::a(a, 0.35 * lit * alpha), &|x| haze_ring(on(p), (4.0 + 14.0 * x) * u));
                cx.out.fill(&dot(on(p), 4.2 * u), holo::a(holo::mix(b, Color32::WHITE, 0.6 * lit), (0.4 + 0.6 * lit) * alpha));
            }
        }
        Rim::Neon => {
            let dark = rnd((t * 12.0) as usize, 77) < 0.04;
            let level = if dark { 0.25 } else { 1.0 } * alpha;
            let tube = rounded(mid, edge * 2.0 * u, 24.0 * u);
            cx.out.stroke(&tube, true, 16.0 * u, holo::a(a, 0.08 * level));
            cx.out.stroke(&tube, true, 5.0 * u, holo::a(a, 0.35 * level));
            cx.out.stroke(&tube, true, 1.8 * u, holo::a(holo::mix(a, Color32::WHITE, 0.6), 0.9 * level));
        }
        Rim::Panel => {
            let shadow: Vec<Pos2> = round.iter().map(|p| *p + vec2(9.0, 9.0) * u).collect();
            cx.out.stroke(&shadow, true, 9.0 * u, holo::a(b, 0.6 * alpha));
            cx.out.stroke(&round, true, 7.0 * u, holo::a(a, alpha));
        }
        Rim::Ticks => {
            let arm = 0.09 * half.y;
            for c in corners {
                let (sx, sy) = (c.x.signum(), c.y.signum());
                cx.out.stroke(&[on(c - vec2(0.0, sy * arm)), on(c), on(c - vec2(sx * arm, 0.0))], false, 2.0 * u, holo::a(a, 0.7 * alpha));
            }
            let mut x = -edge.x + 0.1 * half.x;
            let mut k = 0;
            while x < edge.x - 0.05 * half.x {
                let long = if k % 5 == 0 { 14.0 } else { 7.0 };
                for y in [-edge.y, edge.y] {
                    cx.out.stroke(&[on(vec2(x, y)), on(vec2(x, y - y.signum() * long))], false, 1.2 * u, holo::a(b, 0.45 * alpha));
                }
                x += 0.05 * half.x;
                k += 1;
            }
        }
    }
}

/// The song's emblem: `n` in a row about `at` (units), `size` high (halves of the screen's
/// height), moving as `moves`; while nothing is sung it comes to the middle and grows.
#[allow(clippy::too_many_arguments)]
fn motif(cx: &mut Cx, art: &[Mark], at: Vec2, size: f32, n: u8, moves: Move, [a, b]: [Color32; 2], s: f32, f: &Feel) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let n = n.max(1) as usize;
    let free = smooth(f.free);
    let middle = vec2(0.0, if n > 1 { 0.32 * half.y } else { -0.04 * half.y });
    let base = at + (middle - at) * free;
    // (Half its height, in units: the art's box is two high; a row keeps within the screen's
    // width, a tall screen's too, and its pieces a step apart even as they dance.)
    let scale = (size * half.min_elem() / 2.0 * (1.0 + 0.5 * free)).min(1.84 * half.x / (3.4 * (n - 1) as f32 + 2.6));
    let gap = 3.4 * scale;
    let alpha = s.min(1.0);
    let ink = |i: Ink| match i {
        Ink::Main => a,
        Ink::Second => b,
        Ink::Light => Color32::WHITE,
        Ink::Dark => Color32::from_rgb(6, 6, 9),
    };
    let beats = f.beat as f32 + f.phase;
    for j in 0..n {
        let k = j as f32 - (n as f32 - 1.0) / 2.0;
        let mut p = base + vec2(k * gap, 0.0);
        let (mut turn, mut grow, mut flip, mut pivot) = (0.0, 1.0 + 0.04 * f.hit, 1.0, Vec2::ZERO);
        match moves {
            Move::Still => {}
            Move::Pulse => grow = 1.0 + 0.14 * f.hit * alpha,
            Move::Bob => {
                p.y -= (f.phase * PI).sin() * 0.22 * scale * alpha;
                grow = 1.0 + 0.06 * f.hit;
            }
            Move::Sway => {
                turn = 0.36 * (beats * PI).sin();
                pivot = vec2(0.0, -scale);
            }
            // (A tick on every beat, eased, so it never jumps.)
            Move::Spin => turn = (f.beat as f32 + 1.0 - (1.0 - f.phase).powi(3)) * 0.25 * if j % 2 == 0 { 1.0 } else { -1.0 },
            Move::March => {
                let span = 2.0 * half.x + 4.0 * scale;
                p.x = (k * gap + t * 0.14 * half.x).rem_euclid(span) - span / 2.0;
                p.y -= (f.phase * PI).sin().abs() * 0.12 * scale;
                turn = 0.06 * (beats * PI).sin();
            }
            Move::Dance => {
                let step = if (f.beat + j as i64).rem_euclid(2) == 0 { 1.0 } else { -1.0 };
                p.x += step * 0.28 * scale * smooth(f.phase * 3.0);
                p.y -= (f.phase * PI).sin() * 0.16 * scale;
                turn = step * 0.12;
                flip = step;
            }
            Move::Float => {
                p.y += 0.07 * half.y * (t * 0.7 + j as f32 * 1.3).sin();
                turn = 0.1 * (t * 0.5 + j as f32).sin();
            }
            Move::Shake => p += vec2(rnd((t * 30.0) as usize + j * 7, 91) - 0.5, rnd((t * 30.0) as usize + j * 7, 92) - 0.5) * 0.12 * scale * f.hit,
        }
        // (Half as bright while words are sung over it; low in the middle, it gives way to the
        // song's title between the words.)
        let low = smooth((p.y / half.y - 0.25) / 0.15) * smooth((0.75 - p.x.abs() / half.x) / 0.15);
        let alpha = alpha * (0.5 + 0.5 * free) * (1.0 - f.title * low);
        let spin = Rot2::from_angle(turn);
        let place = |q: (f32, f32)| mid + (p + pivot + spin * (vec2(q.0 * flip, q.1) * scale * grow - pivot)) * u;
        let at = place((0.0, 0.0));
        cx.out.haze(holo::a(a, 0.16 * alpha * (0.8 + 0.5 * f.hit) * (0.6 + 0.6 * free)), &|x| ellipse(at, Vec2::splat(scale * grow * u) * (0.5 + 1.2 * x), 22));
        for mark in art {
            match *mark {
                Mark::Oval { at, r, turn: tilt, ink: i } => {
                    let ring: Vec<Pos2> = (0..28).map(|e| { let v = Vec2::angled(e as f32 * TAU / 28.0); let q = Rot2::from_angle(tilt) * vec2(v.x * r.0, v.y * r.1); place((at.0 + q.x, at.1 + q.y)) }).collect();
                    cx.out.fill(&ring, holo::a(ink(i), alpha));
                }
                Mark::Shape { pts, ink: i } => {
                    let shape: Vec<Pos2> = pts.iter().map(|q| place(*q)).collect();
                    cx.out.fill(&shape, holo::a(ink(i), alpha));
                }
                Mark::Line { pts, width, ink: i } => {
                    let line: Vec<Pos2> = pts.iter().map(|q| place(*q)).collect();
                    let w = width * scale * grow * u;
                    cx.out.stroke(&line, false, w * 3.0, holo::a(ink(i), 0.18 * alpha));
                    cx.out.stroke(&line, false, w, holo::a(ink(i), alpha));
                }
                Mark::Ring { at, r, width, ink: i } => {
                    let ring: Vec<Pos2> = (0..40).map(|e| { let v = Vec2::angled(e as f32 * TAU / 40.0) * r; place((at.0 + v.x, at.1 + v.y)) }).collect();
                    let w = width * scale * grow * u;
                    cx.out.stroke(&ring, true, w * 3.0, holo::a(ink(i), 0.18 * alpha));
                    cx.out.stroke(&ring, true, w, holo::a(ink(i), alpha));
                }
                Mark::Glyph { text: sign, at, size, turn: tilt, ink: i } => {
                    glyph(cx, sign, place(at), size * scale * grow * u, turn + tilt, holo::a(ink(i), alpha));
                }
            }
        }
    }
}
