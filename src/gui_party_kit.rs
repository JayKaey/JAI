//! The scene kit: draws a song of `party_scenes` behind its words and between them, layer by layer
//! from its recipe. Every painter is a function of the song's moment alone, so a seek shows at once
//! what belongs there and a frame looks the same at 60 or 180 a second; nothing is kept between
//! frames and nothing of a song is drawn while another plays.
//!
//! The song's parts come from its words (`Score::part`): the intro builds the scene up layer by
//! layer, the seconds before a chorus climb, the chorus peaks, a long break between words is the
//! solo, and after the last words the scene goes down. Nothing moves with the beat or the kicks
//! (2026-12-20: shaking, hopping and beat-pumped pieces drew the eye off the words): what moves
//! drifts, sways or turns slowly, by the clock alone.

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
    /// How much nothing is sung now (0-1): the motif brightens.
    pub(super) free: f32,
    /// How much the song's title stands low on the screen, as the card shows it between the words.
    title: f32,
    /// How much of the scene stands: down after the last words.
    on: f32,
}

pub(super) fn feel(cx: &Cx) -> Feel {
    feel_at(cx, cx.t)
}

/// Where the song stands at the moment `t`.
fn feel_at(cx: &Cx, t: f32) -> Feel {
    let ph = &cx.score.phrases;
    let mut f = Feel { parts: [0.0; 6], free: 0.0, title: 0.0, on: 1.0 };
    if ph.is_empty() {
        // (A song without words stands between a chorus and a solo all through: its loudness
        // would pump the scene.)
        (f.parts, f.free) = ([0.0, 0.0, 0.0, 0.5, 0.5, 0.0], 1.0);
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
            (f.parts, f.free) = ([1.0 - climb, 0.0, climb, 0.0, 0.0, 0.0], smooth((left - 0.3) / 2.0));
            f.title = if t + left < 1.6 { 0.0 } else { smooth(t / 0.45) * smooth(left / 0.3) };
        }
        Part::Outro { since } => {
            let out = smooth(since / 2.5);
            f.parts = [0.0, verse * (1.0 - out), 0.0, chorus * (1.0 - out), 0.0, out];
            (f.free, f.on, f.title) = (smooth((since - 0.5) / 2.0), 1.0 - 0.88 * smooth((since - 6.0) / 10.0), smooth(since / 0.45));
        }
        Part::Break { long, into } => {
            // (A long break is a solo: the motif brightens.)
            let open = if long > 6.0 { smooth(into / 2.0) * smooth((long - into - 0.3) / 2.0) } else { 0.0 };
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

/// How strongly a layer stands now: its level in the parts the song is in, averaged over the two
/// seconds about now (`around`), so a layer never changes its light faster than a two second ease.
fn strength(level: &Level, around: &[Feel]) -> f32 {
    let wants = [level.intro, level.verse, level.build, level.chorus, level.solo, level.outro];
    around.iter().map(|f| wants.iter().zip(f.parts).map(|(w, p)| w * p).sum::<f32>() * f.on).sum::<f32>() / around.len() as f32
}

/// The song's scene, every layer from the back to the front; at its start they come one by one,
/// all within two seconds.
pub(super) fn paint(cx: &mut Cx, key: &str) {
    let Some(song) = crate::party_scenes::find(key) else { return };
    let (f, n) = (feel(cx), song.layers.len() as f32);
    let record = crate::party_shows::records::RECORDS.iter().find(|r| r.song.show.title == key);
    let ph = &cx.score.phrases;
    let around: [Feel; 13] = std::array::from_fn(|k| {
        let t = cx.t + (k as f32 - 6.0) / 6.0;
        let mut sample = feel_at(cx, t);
        if let Some(r) = record {
            if ph.is_empty() {
                let [start, end] = r.rest.map(f32::from);
                let intro = 1.0 - smooth(t / 12.0);
                let outro = smooth((t - f32::from(r.seconds) + 15.0) / 15.0);
                let solo = smooth((t - start) / 3.0) * smooth((end - t) / 3.0);
                let rise = 0.5 - 0.5 * (t * 18.85 / f32::from(r.seconds)).cos();
                let body = (1.0 - intro - outro) * (1.0 - solo);
                sample.parts = [intro, body * (1.0 - rise), 0.0, body * rise, solo, outro];
            } else if let Some((i, _)) = cx.score.at(t) {
                // A contrasting passage after two refrains, before the final return.
                if !ph[i].chorus && ph[i..].iter().any(|p| p.chorus)
                    && ph[..=i].windows(2).filter(|pair| pair[0].chorus && !pair[1].chorus).take(2).count() == 2 {
                    sample.parts[4] += sample.parts[1] * 0.65;
                    sample.parts[1] *= 0.35;
                }
            }
        }
        sample
    });
    for (i, layer) in song.layers.iter().enumerate() {
        let comes = if cx.score.phrases.is_empty() { 1.0 } else { smooth((cx.t - 1.2 * i as f32 / n) / 0.8) };
        let s = strength(&layer.level, &around) * comes;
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
    let words = stage(Rect::from_center_size(Pos2::ZERO, half * 2.0), cx.score.stage);
    match layer.paint {
        Paint::Sky { horizon } => {
            let hy = horizon.clamp(-1.0, 1.0) * half.y;
            let rows = [(-half.y - 2.0, holo::a(a, 0.24 * alpha)), (hy, holo::a(b, 0.32 * alpha)), ((hy + 0.3 * half.y).min(half.y + 2.0), Color32::TRANSPARENT)];
            cx.out.net(2, 3, &|x, y| {
                let (yy, c) = rows[(y * 2.0).round() as usize];
                (on(vec2((x * 2.0 - 1.0) * (half.x + 2.0), yy)), c)
            });
        }
        Paint::Stars { n, drift } => {
            // (Few, twinkling slowly, drifting slowly, fading out over the words and at the edges.)
            for k in 0..(f32::from(n) * 0.6) as usize {
                let twinkle = 0.75 + 0.25 * (t * (0.2 + 0.5 * rnd(k, salt + 3)) + 6.0 * rnd(k, salt + 4)).sin();
                let big = (0.7 + 1.8 * rnd(k, salt + 5).powi(3)) * u;
                let x = ((rnd(k, salt + 1) + drift * 0.5 * t).rem_euclid(1.0) * 2.0 - 1.0) * half.x * 1.02;
                let y = (rnd(k, salt + 2) * 2.0 - 1.0) * half.y;
                let level = alpha * twinkle * (0.3 + 0.7 * rnd(k, salt + 6)) * veil(words, f, vec2(x, y)) * smooth((1.0 - x.abs() / half.x) / 0.06);
                let at = on(vec2(x, y));
                if big > 1.8 * u {
                    cx.out.haze(holo::a(b, 0.35 * level), &|x| haze_ring(at, big * (1.0 + 3.0 * x)));
                }
                cx.out.fill(&dot(at, big), holo::a(holo::mix(a, Color32::WHITE, 0.4), level));
            }
        }
        Paint::Fall { shape, n, size, speed, sway } => {
            // (Half as many as the recipe says, falling at half its pace, turning and swaying
            // slowly; each fades in by its place in the crowd, so none pops in, and out over the
            // words and at the screen's edge.)
            let want = f32::from(n) * 0.5 * (0.35 + 0.65 * s.min(1.2));
            let span = 2.0 * half.y + 0.5 * half.y;
            for k in 0..(f32::from(n) * 0.5).ceil() as usize {
                let near = 0.55 + 0.75 * rnd(k, salt + 13);
                let y = (rnd(k, salt + 11) * span + t * speed * 0.5 * near * half.y).rem_euclid(span) - span / 2.0;
                let x = (rnd(k, salt + 12) * 2.0 - 1.0) * half.x * 1.05 + sway * 0.06 * half.y * near * (t * (0.2 + 0.3 * rnd(k, salt + 14)) + 9.0 * rnd(k, salt + 15)).sin();
                let turn = t * (0.1 + 0.25 * rnd(k, salt + 16)) * if rnd(k, salt + 17) < 0.5 { -1.0 } else { 1.0 } + TAU * rnd(k, salt + 18);
                let fade = smooth(want - k as f32) * smooth((1.08 - y.abs() / half.y) / 0.2) * veil(words, f, vec2(x, y));
                piece(cx, shape, on(vec2(x, y)), size * side * near * u, turn, [a, b], alpha * (0.4 + 0.6 * near) * fade);
            }
        }
        Paint::Rain { n, slant, speed } => {
            let reach = 2.0 * half.y + 300.0;
            let want = f32::from(n) * 0.5 * (0.3 + 0.7 * s.min(1.2));
            for k in 0..(f32::from(n) * 0.5).ceil() as usize {
                let y = -half.y - 150.0 + (rnd(k, salt + 52) * reach + t * speed * 0.5 * half.y * (2.2 + rnd(k, salt + 54))).rem_euclid(reach);
                let x = -half.x - 150.0 + rnd(k, salt + 51) * (2.0 * half.x + 300.0) - slant * y;
                let long = 40.0 + 30.0 * rnd(k, salt + 55);
                let fade = smooth(want - k as f32) * veil(words, f, vec2(x, y));
                cx.out.stroke(&[on(vec2(x, y)), on(vec2(x + slant * long, y + long))], false, 1.3 * u, holo::a(holo::mix(a, b, rnd(k, salt + 56)), (0.16 + 0.14 * alpha) * alpha * fade));
            }
        }
        Paint::Grid { horizon, speed, cells } => {
            let hy = horizon * half.y;
            let deep = half.y - hy;
            let lit = alpha * 0.85;
            let run = (t * speed * 0.5).fract();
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
            cx.out.haze(holo::a(b, 0.28 * alpha), &|x| ellipse(on(c), vec2(r, r) * (0.9 + 1.6 * x) * u, 28));
            // (Cut into bands towards its foot that run down: each piece between two cuts is one
            // net, its round sides drawn soft, so no seam shows.)
            const SLICES: usize = 48;
            let v = |k: usize| -1.0 + 2.0 * k as f32 / SLICES as f32;
            let cut = |k: usize| {
                let y = (v(k) + v(k + 1)) / 2.0;
                let x = (y + 0.1) / 1.1;
                bands > 0 && y > -0.1 && (x * f32::from(bands) - t * 0.03).rem_euclid(1.0) < 0.12 + 0.45 * x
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
                            if rnd(win, 44) > 0.38 {
                                continue;
                            }
                            let p = vec2(x + 6.0 + cx_ as f32 * 15.0, top + 10.0 + cy as f32 * 24.0);
                            cx.out.fill(&[on(p), on(p + vec2(7.0, 0.0)), on(p + vec2(7.0, 11.0)), on(p + vec2(0.0, 11.0))], holo::a(holo::mix(a, Color32::WHITE, 0.25 * rnd(win, 46)), (0.35 + 0.35 * rnd(win, 47)) * alpha));
                        }
                        if rnd(id, 48) < 0.25 && h > 0.6 * tall {
                            let tip = vec2(x + w / 2.0, top - 0.12 * h);
                            cx.out.stroke(&[on(vec2(tip.x, top)), on(tip)], false, 1.5 * u, holo::a(body, alpha));
                            let blink = 0.6 + 0.4 * (t * 0.8 + k as f32).sin();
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
                let shift = t * speed * 0.5 * (0.35 + 0.9 * near) + r as f32 * 3.7;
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
                cx.out.stroke(&edge, false, (1.0 + near) * u, holo::a(a, alpha * (0.12 + 0.4 * near)));
            }
        }
        Paint::Beams { n, from, spread, sweep } => {
            let n = n.max(1) as usize;
            for k in 0..n {
                let x = if n > 1 { k as f32 / (n - 1) as f32 - 0.5 } else { 0.0 };
                let (origin, aim) = match from {
                    Edge::Bottom => (vec2(x * 1.6 * half.x, half.y + 30.0), -PI / 2.0),
                    Edge::Top => (vec2(x * 1.6 * half.x, -half.y - 30.0), PI / 2.0),

                    Edge::Right => (vec2(half.x + 30.0, x * 1.4 * half.y), PI),
                };
                let swing = 0.3 * spread * (t * sweep * PI * 0.5 + k as f32 * 1.7).sin();
                let angle = aim + x * spread + swing;
                let colour = if k % 2 == 0 { a } else { b };
                beam(cx, origin, Vec2::angled(angle), 2.3 * half.y, 0.25, colour, 0.17 * alpha);
                cx.out.haze(holo::a(colour, 0.45 * alpha), &|x| haze_ring(on(origin), (8.0 + 40.0 * x) * u));
            }
        }
        Paint::Lasers { n, at, spread, sweep } => {
            let (n, from) = (n.max(1) as usize, place(at));
            for k in 0..n {
                let x = if n > 1 { k as f32 / (n - 1) as f32 - 0.5 } else { 0.0 };
                let angle = -PI / 2.0 + x * spread + 0.2 * spread * (t * sweep * PI + k as f32 * 0.9).sin();
                let end = from + Vec2::angled(angle) * 3.0 * half.y;
                let colour = if k % 2 == 0 { a } else { b };
                cx.out.stroke(&[on(from), on(end)], false, 9.0 * u, holo::a(colour, 0.07 * alpha));
                cx.out.stroke(&[on(from), on(end)], false, 1.6 * u, holo::a(holo::mix(colour, Color32::WHITE, 0.3), 0.45 * alpha));
            }
            cx.out.haze(holo::a(a, 0.4 * alpha), &|x| haze_ring(on(from), (10.0 + 50.0 * x) * u));
        }
        Paint::Fog { n, y, size, speed } => {
            let span = 2.0 * half.x + 2.4 * size * side;
            for k in 0..n as usize {
                let r = size * side * (0.7 + 0.6 * rnd(k, salt + 61));
                let bx = (rnd(k, salt + 62) * span + t * speed * 0.5 * half.x * (0.6 + 0.8 * rnd(k, salt + 63))).rem_euclid(span) - span / 2.0;
                let by = y * half.y + 0.25 * half.y * (rnd(k, salt + 64) - 0.5) + 0.04 * half.y * (t * 0.3 + k as f32).sin();
                let c = on(vec2(bx, by));
                cx.out.haze(holo::a(holo::mix(a, b, rnd(k, salt + 65)), 0.11 * alpha), &|x| ellipse(c, vec2(1.7 * r, r) * (0.35 + 0.8 * x) * u, 20));
            }
        }

        Paint::Rays { at, n, turn } => {
            let (c, n) = (place(at), n.max(2) as usize);
            let reach = 2.4 * half.length();
            let wide = PI / n as f32 * 0.5;
            for k in 0..n {
                let angle = k as f32 * TAU / n as f32 + t * turn;
                let colour = holo::a(if k % 2 == 0 { a } else { b }, 0.13 * alpha);
                let (l, r) = (Vec2::angled(angle - wide) * reach, Vec2::angled(angle + wide) * reach);
                cx.out.net(2, 2, &|x, y| (on(c + if x < 0.5 { l } else { r } * y), if y < 0.5 { colour } else { holo::a(colour, 0.15) }));
            }
        }
        Paint::Ribbons { n, y, waves, speed } => {
            for k in 0..n.max(1) as usize {
                let colour = holo::mix(a, b, k as f32 / f32::from(n.max(2) - 1));
                let flow = t * speed * 0.5 + k as f32 * 1.7;
                let mid_y = |x: f32| y * half.y + 0.16 * half.y * (waves * PI * x / half.x + flow).sin() + 0.06 * half.y * (2.3 * waves * PI * x / half.x - 1.3 * flow).sin() + (k as f32 - f32::from(n) / 2.0) * 0.07 * half.y;
                let thick = |x: f32| (0.05 + 0.04 * (1.7 * x / half.x + flow * 0.7).sin().abs()) * half.y;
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
            let run = t * speed * 0.5;
            for k in 0..n {
                let c = ((k as f32 + run.rem_euclid(1.0)) / n as f32 * 2.0 - 1.0) * reach;
                let quad = [(-0.25, -1.0), (0.25, -1.0), (0.25, 1.0), (-0.25, 1.0)].map(|(w, l)| on(normal * (c + w * wide) + along * l * reach));
                cx.out.fill(&quad, holo::a(if (k as i64 - run.floor() as i64).rem_euclid(2) == 0 { a } else { b }, 0.1 * alpha));
            }
        }
        Paint::Dots { size } => {
            let gap = (size * side).max(2.0 * half.x / 44.0);
            let (nx, ny) = ((half.x / gap) as i32 + 1, (half.y / gap) as i32 + 1);
            for (x, y) in (-nx..=nx).flat_map(|x| (-ny..=ny).map(move |y| (x, y))) {
                let p = vec2(x as f32 + if y % 2 == 0 { 0.0 } else { 0.5 }, y as f32) * gap;
                let swell = smooth((p.y / half.y + 0.2) / 1.2);
                let r = gap * 0.42 * (0.12 + 0.88 * swell);
                if r > 0.6 {
                    cx.out.fill(&dot(on(p), r * u), holo::a(holo::mix(a, b, swell), 0.15 * alpha));
                }
            }
        }
        Paint::Scan { gap } => {
            let gap = (gap * half.y).max(3.0);
            let mut y = -half.y;
            while y < half.y {
                cx.out.stroke(&[on(vec2(-half.x, y)), on(vec2(half.x, y))], false, 1.0 * u, holo::a(b, 0.06 * alpha));
                y += gap;
            }
            let bar = ((t * 0.03).fract() * 2.6 - 1.3) * half.y;
            cx.out.net(2, 3, &|x, row| (on(vec2((x * 2.0 - 1.0) * half.x, bar + (row - 0.5) * 0.3 * half.y)), holo::a(a, if (row - 0.5).abs() < 0.1 { 0.07 * alpha } else { 0.0 })));
        }
        Paint::Crowd { n, height } => crowd(cx, n, height, [a, b], alpha, salt),
        Paint::Frame { rim, inset } => frame(cx, rim, inset, [a, b], alpha),
        Paint::Motif { art, at, size, n, moves } => motif(cx, art, place(at), size, n, moves, [a, b], s, f),
        Paint::Letterbox => {
            let high = picture(half);
            for sy in [-1.0, 1.0] {
                let (inner, outer) = (sy * high, sy * (half.y + 2.0));
                cx.out.fill(&[on(vec2(-half.x - 2.0, inner)), on(vec2(half.x + 2.0, inner)), on(vec2(half.x + 2.0, outer)), on(vec2(-half.x - 2.0, outer))], holo::a(Color32::BLACK, alpha));
                cx.out.stroke(&[on(vec2(-half.x, inner)), on(vec2(half.x, inner))], false, 1.0 * u, holo::a(a, 0.3 * alpha));
            }
        }
        Paint::Vignette { reach } => {
            // (An ellipse through the corners, from `reach` of it out: black falls in towards them.)
            let dark = holo::mix(Color32::from_rgb(2, 2, 3), a, 0.12);
            cx.out.net(48, 4, &|x, y| (on(Vec2::angled(x * TAU) * half * 1.42 * mix(reach.clamp(0.0, 0.95), 1.0, y)), holo::a(dark, 0.9 * alpha * y * y)));
        }

        Paint::Rules { n, at, gap, across } => {
            for k in 0..n as usize {
                let v = at + gap * k as f32;
                let (from, to) = if across { (vec2(-half.x, v * half.y), vec2(half.x, v * half.y)) } else { (vec2(v * half.x, -half.y), vec2(v * half.x, half.y)) };
                let (colour, width) = if k == 0 { (b, 1.6) } else { (a, 1.0) };
                cx.out.stroke(&[on(from), on(to)], false, width * u, holo::a(colour, 0.55 * alpha));
            }
        }
        Paint::Light { at, r } => {
            let (c, r) = (place(at), r * side);
            let breath = 0.9 + 0.1 * (t * 0.5 + salt as f32).sin();
            cx.out.haze(holo::a(b, 0.22 * alpha * breath), &|x| ellipse(on(c), vec2(r, r) * (0.4 + 1.4 * x) * u, 32));
            cx.out.haze(holo::a(a, 0.3 * alpha * breath), &|x| ellipse(on(c), vec2(r, r) * (0.1 + 0.7 * x) * u, 32));
        }
        Paint::Road { horizon, speed } => road(cx, horizon, speed, [a, b], alpha),
        Paint::Fence { top, cell } => fence(cx, top, cell, [a, b], alpha),
        Paint::Surface { shafts } => surface(cx, shafts, [a, b], alpha, salt, words, f),
        Paint::Wedge { n, at } => wedge(cx, n, place(at), [a, b], alpha),
        Paint::Arches { n, height } => arches(cx, n, height, [a, b], alpha),
        Paint::Castle { horizon, height, seed } => castle(cx, horizon, height, seed, [a, b], alpha),
        Paint::Marble { veins } => marble(cx, veins, [a, b], alpha, salt),
        Paint::Truss { lamps } => truss(cx, lamps, [a, b], alpha),
    }
}

/// A crowd's heads and shoulders along the bottom in two rows, the far row smaller and a shade
/// lighter, a few arms raised; it stands still (the arms stir by a hair, over ten seconds), with a
/// faint rim of light on the heads.
fn crowd(cx: &mut Cx, n: u8, height: f32, [a, b]: [Color32; 2], alpha: f32, salt: u32) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let n = n.max(3) as usize;
    let dark = Color32::from_rgb(5, 5, 7);
    for row in 0..2usize {
        let near = row == 1;
        let (count, body, rim) = if near { (n, dark, 0.22) } else { (n + n / 2, holo::mix(dark, b, 0.1), 0.12) };
        let step = 2.0 * half.x / count as f32;
        for k in 0..count {
            let id = k + 100 * row;
            let x = -half.x + (k as f32 + 0.5) * step + (rnd(id, salt + 82) - 0.5) * step * 0.6;
            let r = height * half.y * (if near { 0.1 } else { 0.08 }) * (0.9 + 0.2 * rnd(id, salt + 83));
            let top = half.y - height * half.y * (if near { 0.8 } else { 1.0 }) * (0.8 + 0.4 * rnd(id, salt + 81));
            let (shoulder, rx) = (top + r * 2.7, r * 2.6);
            let rim = holo::a(a, rim * alpha);
            // (Arms behind the body: one in four lifts one, one in ten both.)
            let lift = rnd(id, salt + 84);
            for (j, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                if !(lift < 0.1 || (lift < 0.25 && (rnd(id, salt + 86) < 0.5) == (j == 0))) {
                    continue;
                }
                let sway = 0.04 * (t * 0.3 + id as f32).sin();
                let from = vec2(x + side * rx * 0.85, shoulder + r * 1.2);
                let hand = from + Vec2::angled(-PI / 2.0 + side * (0.2 + 0.35 * rnd(id, salt + 85) + sway)) * r * 5.5;
                cx.out.fill(&rod(on(from), on(hand), r * 0.8 * u), holo::a(body, 0.96));
                cx.out.fill(&ellipse(on(hand), vec2(r * 0.5, r * 0.62) * u, 10), holo::a(body, 0.96));
            }
            let arc: Vec<Pos2> = (0..=12).map(|j| { let q = j as f32 / 12.0 * PI; on(vec2(x + rx * q.cos(), shoulder + r * 1.7 * (1.0 - q.sin()))) }).collect();
            let mut shape = arc.clone();
            shape.extend([on(vec2(x - rx, half.y + 4.0)), on(vec2(x + rx, half.y + 4.0))]);
            cx.out.fill(&shape, holo::a(body, 0.96));
            cx.out.fill(&rod(on(vec2(x, top + r * 1.8)), on(vec2(x, shoulder + r * 0.4)), r * 0.9 * u), holo::a(body, 0.96));
            let head = ellipse(on(vec2(x, top + r * 1.1)), vec2(r, r * 1.15) * u, 18);
            cx.out.fill(&head, holo::a(body, 0.96));
            cx.out.stroke(&head, true, 1.2 * u, rim);
            cx.out.stroke(&arc, false, 1.2 * u, rim);
        }
    }
}

/// A road in perspective to the vanishing point on `horizon`, its dashes coming slowly closer.
fn road(cx: &mut Cx, horizon: f32, speed: f32, [a, b]: [Color32; 2], alpha: f32) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let hy = horizon.clamp(-0.9, 0.9) * half.y;
    let deep = half.y - hy;
    if deep < 8.0 {
        return;
    }
    let wide = |y: f32| 0.85 * half.x * (y - hy) / deep;
    let asphalt = holo::mix(Color32::from_rgb(6, 6, 8), b, 0.14);
    cx.out.haze(holo::a(b, 0.2 * alpha), &|x| ellipse(on(vec2(0.0, hy)), vec2(half.x * 1.1, 0.14 * half.y) * (0.3 + 0.9 * x) * u, 24));
    cx.out.net(2, 3, &|x, y| {
        let yy = hy + deep * y;
        (on(vec2((x * 2.0 - 1.0) * wide(yy), yy)), holo::a(asphalt, [0.0, 0.93, 0.98][(y * 2.0).round() as usize] * alpha))
    });
    let foot = half.y + 4.0;
    for side in [-1.0, 1.0] {
        let line = [on(vec2(side * wide(hy + 0.02 * deep), hy + 0.02 * deep)), on(vec2(side * wide(foot), foot))];
        cx.out.stroke(&line, false, 9.0 * u, holo::a(a, 0.06 * alpha));
        cx.out.stroke(&line, false, 2.0 * u, holo::a(a, 0.5 * alpha));
    }
    // (The centre line's dashes come at the viewer; each is a row of the same perspective as the
    // grid's, so the last one leaving is the first one coming.)
    let run = (t * speed).rem_euclid(1.0);
    let row = |z: f32| hy + deep * 1.25 / (0.35 * z + 0.25);
    for k in 0..14 {
        let z = k as f32 + 1.0 - run;
        let (far, near) = (row(z + 0.5), row(z).min(foot));
        if far >= foot || near - far < 0.5 {
            continue;
        }
        let fade = smooth((far - hy) / (0.25 * deep));
        let quad = [(-1.0, near), (1.0, near), (1.0, far), (-1.0, far)].map(|(s, y)| on(vec2(s * 0.03 * wide(y), y)));
        cx.out.fill(&quad, holo::a(b, 0.55 * alpha * fade));
    }
}

/// A chain-link fence from `top` (y) down: diamonds of fine wire, a top rail and posts.
fn fence(cx: &mut Cx, top: f32, cell: f32, [a, b]: [Color32; 2], alpha: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let on = |v: Vec2| mid + v * u;
    let y0 = top.clamp(-0.9, 0.9) * half.y;
    let foot = half.y + 4.0;
    let h = foot - y0;
    // (A diamond's width, never finer than the eye can tell apart.)
    let gap = (cell * half.min_elem()).max(24.0);
    let wire = holo::a(a, 0.22 * alpha);
    let mut x0 = -half.x - h;
    while x0 < half.x + h {
        for dir in [1.0f32, -1.0] {
            // (Run of the wire that lies within the screen's width.)
            let (lo, hi) = if dir > 0.0 { ((-half.x - x0).max(0.0), (half.x - x0).min(h)) } else { ((x0 - half.x).max(0.0), (x0 + half.x).min(h)) };
            if lo < hi {
                cx.out.stroke(&[on(vec2(x0 + dir * lo, y0 + lo)), on(vec2(x0 + dir * hi, y0 + hi))], false, 1.1 * u, wire);
            }
        }
        x0 += gap;
    }
    let steel = holo::mix(b, Color32::from_rgb(6, 6, 9), 0.4);
    for k in 0..5 {
        let x = (-0.8 + 0.4 * k as f32) * half.x;
        cx.out.stroke(&[on(vec2(x, y0 - 6.0)), on(vec2(x, foot))], false, 7.0 * u, holo::a(steel, 0.8 * alpha));
        cx.out.stroke(&[on(vec2(x - 2.5, y0 - 6.0)), on(vec2(x - 2.5, foot))], false, 1.4 * u, holo::a(a, 0.3 * alpha));
    }
    cx.out.stroke(&[on(vec2(-half.x, y0)), on(vec2(half.x, y0))], false, 5.0 * u, holo::a(steel, 0.85 * alpha));
    cx.out.stroke(&[on(vec2(-half.x, y0 - 1.5)), on(vec2(half.x, y0 - 1.5))], false, 1.4 * u, holo::a(a, 0.35 * alpha));
}

/// Under water: the light of a rippling surface above falls in shafts, a few bubbles rise slowly.
fn surface(cx: &mut Cx, shafts: u8, [a, b]: [Color32; 2], alpha: f32, salt: u32, words: Rect, f: &Feel) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    // (The surface: a band of light along the top whose lower edge ripples, over half a minute.)
    cx.out.net(32, 3, &|x, y| {
        let xx = (x * 2.0 - 1.0) * (half.x + 4.0);
        let ripple = 16.0 * (xx * 0.011 + t * 0.2).sin() + 9.0 * (xx * 0.027 - t * 0.13).sin();
        let (yy, c) = [(-half.y - 2.0, holo::a(a, 0.3 * alpha)), (-0.72 * half.y + ripple, holo::a(b, 0.1 * alpha)), (-0.3 * half.y + ripple, Color32::TRANSPARENT)][(y * 2.0).round() as usize];
        (on(vec2(xx, yy)), c)
    });
    for k in 0..shafts as usize {
        let x = (rnd(k, salt + 1) * 2.0 - 1.0) * half.x * 1.05 + 0.03 * half.x * (t * 0.07 + k as f32 * 2.1).sin();
        let lean = PI / 2.0 - 0.18 + 0.12 * rnd(k, salt + 2);
        let shimmer = 0.75 + 0.25 * (t * 0.25 + k as f32 * 1.7).sin();
        beam(cx, vec2(x, -half.y), Vec2::angled(lean), 2.1 * half.y, 0.05 + 0.1 * rnd(k, salt + 3), if k % 2 == 0 { a } else { b }, 0.13 * alpha * shimmer);
    }
    let span = 2.3 * half.y;
    for k in 0..10usize {
        let y = half.y * 1.15 - (rnd(k, salt + 4) * span + t * 0.05 * half.y * (0.7 + 0.6 * rnd(k, salt + 5))).rem_euclid(span);
        let x = (rnd(k, salt + 6) * 2.0 - 1.0) * half.x * 0.95 + 10.0 * (t * 0.3 + k as f32 * 2.0).sin();
        let r = (3.0 + 7.0 * rnd(k, salt + 7)) * u;
        let fade = veil(words, f, vec2(x, y)) * smooth((1.05 - y.abs() / half.y) / 0.2) * alpha;
        let c = on(vec2(x, y));
        cx.out.stroke(&ellipse(c, Vec2::splat(r), 16), true, 1.2 * u, holo::a(holo::mix(a, Color32::WHITE, 0.5), 0.35 * fade));
        cx.out.fill(&dot(c + vec2(-0.3, -0.35) * r, r * 0.22), holo::a(Color32::WHITE, 0.4 * fade));
    }
}

/// A record sleeve's wedge: `n` thick stripes fanning from the corner `c` (units), bent in one
/// curve that drifts by a hair over a minute, the main colour fading into the second.
fn wedge(cx: &mut Cx, n: u8, c: Vec2, [a, b]: [Color32; 2], alpha: f32) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let n = n.max(2) as usize;
    let aim = if c.length() < 1.0 { -0.4 } else { (-c).angle() };
    let (spread, reach) = (1.1, 2.6 * half.length());
    let bend = 0.4 + 0.06 * (t * 0.08).sin();
    let width = spread / n as f32 * 0.78;
    for k in 0..n {
        let centre = aim + (k as f32 / (n - 1) as f32 - 0.5) * spread;
        let colour = holo::mix(a, b, k as f32 / (n - 1) as f32);
        cx.out.net(20, 2, &|x, y| {
            let turn = centre + (y - 0.5) * width + bend * x;
            (mid + (c + Vec2::angled(turn) * reach * x) * u, holo::a(colour, 0.17 * alpha * (1.0 - 0.7 * x)))
        });
    }
}

/// The outline of a pointed (lancet) arch `hw` either side of `x`, from `foot` up its sides to the
/// spring line `spring` and on to a point 1.73 half widths above it.
fn lancet(x: f32, hw: f32, foot: f32, spring: f32) -> Vec<Vec2> {
    let mut pts = vec![vec2(x - hw, foot)];
    // (Each side is an arc of radius two half widths about the other side's spring.)
    pts.extend((0..=6).map(|j| { let q = PI - j as f32 / 6.0 * PI / 3.0; vec2(x + hw + 2.0 * hw * q.cos(), spring - 2.0 * hw * q.sin()) }));
    pts.extend((0..=6).map(|j| { let q = PI / 3.0 - j as f32 / 6.0 * PI / 3.0; vec2(x - hw + 2.0 * hw * q.cos(), spring - 2.0 * hw * q.sin()) }));
    pts.push(vec2(x + hw, foot));
    pts
}

/// A row of `n` tall gothic windows, lit from behind, their stone a hairline round them.
fn arches(cx: &mut Cx, n: u8, height: f32, [a, b]: [Color32; 2], alpha: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let on = |v: Vec2| mid + v * u;
    let n = n.max(1) as usize;
    let hw = (half.x / n as f32 * 0.38).min(0.2 * half.y);
    let foot = 0.92 * half.y;
    let top = foot - 2.0 * height.clamp(0.2, 1.0) * half.y * 0.92;
    let spring = top + 1.732 * hw;
    for k in 0..n {
        let x = ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0) * half.x;
        let outline: Vec<Pos2> = lancet(x, hw, foot, spring).into_iter().map(on).collect();
        let inner: Vec<Pos2> = lancet(x, hw * 0.72, foot, spring + 0.5 * hw).into_iter().map(on).collect();
        cx.out.fill(&outline, holo::a(a, 0.13 * alpha));
        cx.out.fill(&inner, holo::a(holo::mix(a, Color32::WHITE, 0.3), 0.07 * alpha));
        cx.out.stroke(&outline, true, 2.4 * u, holo::a(b, 0.5 * alpha));
        cx.out.stroke(&[on(vec2(x, foot)), on(vec2(x, spring - 0.6 * hw))], false, 1.8 * u, holo::a(b, 0.4 * alpha));
        cx.out.stroke(&ellipse(on(vec2(x, spring - 1.0 * hw)), Vec2::splat(0.4 * hw * u), 20), true, 1.6 * u, holo::a(b, 0.4 * alpha));
    }
}

/// A castle on a hill along `horizon`: its keep and towers `height` tall, battlements, cone roofs
/// and a few lit windows, in the dusk of the main colour.
fn castle(cx: &mut Cx, horizon: f32, height: f32, seed: u8, [a, b]: [Color32; 2], alpha: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let on = |v: Vec2| mid + v * u;
    let hy = horizon * half.y;
    let seed = usize::from(seed) * 811;
    let tall = height * half.y;
    let body = holo::mix(Color32::from_rgb(5, 5, 8), a, 0.16);
    let xc = (rnd(seed, 90) - 0.5) * 0.7 * half.x;
    let bump = |x: f32| 0.3 * tall * (-((x - xc) / (0.4 * half.x)).powi(2)).exp();
    cx.out.net(48, 2, &|x, y| {
        let xx = (x * 2.0 - 1.0) * (half.x + 6.0);
        (on(vec2(xx, if y < 0.5 { hy - bump(xx) } else { half.y + 6.0 })), holo::a(holo::mix(body, Color32::BLACK, 0.4), 0.95 * alpha))
    });
    let base = hy - bump(xc) + 4.0;
    let quad = |x0: f32, y0: f32, x1: f32, y1: f32| [on(vec2(x0, y0)), on(vec2(x1, y0)), on(vec2(x1, y1)), on(vec2(x0, y1))].to_vec();
    // (The wall between the towers first, then the towers, each with teeth along its top.)
    let (left, right) = (xc - 0.62 * tall, xc + 0.7 * tall);
    cx.out.fill(&quad(left, base - 0.32 * tall, right, base + 4.0), holo::a(body, 0.95 * alpha));
    for (i, (dx, w, h)) in [(-0.62, 0.15, 0.62), (-0.32, 0.17, 0.5), (0.0, 0.22, 1.0), (0.34, 0.16, 0.58), (0.68, 0.14, 0.78)].into_iter().enumerate() {
        let (x, w, h) = (xc + dx * tall, w * tall, h * tall * (0.9 + 0.2 * rnd(seed + i, 91)));
        let roof = i % 2 == 0;
        let (x0, x1, y1) = (x - w / 2.0, x + w / 2.0, base - h);
        cx.out.fill(&quad(x0, y1, x1, base + 4.0), holo::a(body, 0.95 * alpha));
        if roof {
            cx.out.fill(&[on(vec2(x0 - 0.1 * w, y1)), on(vec2(x, y1 - 0.9 * w)), on(vec2(x1 + 0.1 * w, y1))], holo::a(body, 0.95 * alpha));
        } else {
            for j in 0..3 {
                let tx = x0 + w * (j as f32 * 2.0) / 5.0;
                cx.out.fill(&quad(tx, y1 - 0.09 * w * 2.0, tx + w / 5.0, y1 + 1.0), holo::a(body, 0.95 * alpha));
            }
        }
        cx.out.stroke(&[on(vec2(x0, y1)), on(vec2(x1, y1))], false, 1.2 * u, holo::a(a, 0.3 * alpha));
        if rnd(seed + i, 92) < 0.75 {
            let wy = y1 + 0.3 * h;
            cx.out.fill(&quad(x - 0.05 * w, wy, x + 0.05 * w, wy + 0.18 * w), holo::a(b, 0.6 * alpha));
        }
    }
}

/// Black marble: a breath of the second colour in its depth, a few long veins in the main
/// colour with branches, and hairlines between them.
fn marble(cx: &mut Cx, veins: u8, [a, b]: [Color32; 2], alpha: f32, salt: u32) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    for k in 0..4usize {
        let c = vec2((rnd(k, salt + 70) * 2.0 - 1.0) * half.x, (rnd(k, salt + 71) * 2.0 - 1.0) * half.y);
        let breath = 0.8 + 0.2 * (t * 0.1 + k as f32 * 1.9).sin();
        cx.out.haze(holo::a(b, 0.05 * alpha * breath), &|x| ellipse(on(c), vec2(0.7 * half.y, 0.45 * half.y) * (0.3 + 0.9 * x) * u, 24));
    }
    // (A vein: a smooth wandering line from an edge, never random frame to frame.)
    let vein = |id: usize, from: Vec2, aim: f32, len: f32| -> Vec<Pos2> {
        let (p1, p2) = (TAU * rnd(id, salt + 72), TAU * rnd(id, salt + 73));
        let mut p = from;
        (0..40).map(|i| {
            let i = i as f32;
            p += Vec2::angled(aim + 0.5 * (i * 0.21 + p1).sin() + 0.25 * (i * 0.53 + p2).sin()) * len / 40.0;
            on(p)
        }).collect()
    };
    let start = |id: usize| if id % 2 == 0 { (vec2((rnd(id, salt + 74) * 2.0 - 1.0) * half.x, -half.y - 20.0), PI / 2.0 + (rnd(id, salt + 75) - 0.5) * 1.2) } else { (vec2(-half.x - 20.0, (rnd(id, salt + 76) * 2.0 - 1.0) * half.y), (rnd(id, salt + 77) - 0.5) * 1.0) };
    for k in 0..veins as usize {
        let (from, aim) = start(k);
        let line = vein(k, from, aim, 2.4 * half.y);
        cx.out.stroke(&line, false, 7.0 * u, holo::a(a, 0.035 * alpha));
        cx.out.stroke(&line, false, (1.0 + 1.2 * rnd(k, salt + 78)) * u, holo::a(a, 0.55 * alpha));
        // (Two hairlines branch from it, thinner and fainter.)
        for j in 0..2usize {
            let id = 100 + k * 2 + j;
            let at = line[8 + 12 * j + (rnd(id, salt + 79) * 6.0) as usize];
            let line = vein(id, (at - mid) / u, aim + if j == 0 { 0.6 } else { -0.6 }, 0.9 * half.y);
            cx.out.stroke(&line, false, 0.8 * u, holo::a(holo::mix(a, Color32::WHITE, 0.3), 0.2 * alpha));
        }
    }
}

/// A stage's light truss across the top: two rails with their zig-zag, `lamps` hung from it, each
/// throwing a still beam down that breathes over half a minute.
fn truss(cx: &mut Cx, lamps: u8, [a, b]: [Color32; 2], alpha: f32) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let (y0, y1) = (-0.985 * half.y, -0.9 * half.y);
    let steel = holo::mix(b, Color32::WHITE, 0.3);
    let zig: Vec<Pos2> = (0..=((2.0 * half.x / 42.0) as usize)).map(|k| on(vec2(-half.x + k as f32 * 42.0, if k % 2 == 0 { y0 } else { y1 }))).collect();
    cx.out.stroke(&zig, false, 1.0 * u, holo::a(steel, 0.35 * alpha));
    for y in [y0, y1] {
        cx.out.stroke(&[on(vec2(-half.x, y)), on(vec2(half.x, y))], false, 2.2 * u, holo::a(steel, 0.55 * alpha));
    }
    let n = lamps.max(1) as usize;
    for k in 0..n {
        let x = ((k as f32 + 0.5) / n as f32 * 2.0 - 1.0) * half.x * 0.9;
        let aim = PI / 2.0 - 0.18 * x / half.x + if k % 2 == 0 { 0.07 } else { -0.07 };
        let can = Vec2::angled(aim);
        let at = vec2(x, y1 + 8.0);
        let (side, tip) = (vec2(can.y, -can.x), at + can * 26.0);
        let body = [at + side * 7.0, at - side * 7.0, tip - side * 11.0, tip + side * 11.0].map(on).to_vec();
        cx.out.fill(&body, holo::a(holo::mix(Color32::from_rgb(6, 6, 9), b, 0.15), 0.95 * alpha));
        cx.out.stroke(&body, true, 1.0 * u, holo::a(a, 0.4 * alpha));
        cx.out.haze(holo::a(a, 0.4 * alpha), &|v| haze_ring(on(tip), (4.0 + 22.0 * v) * u));
        let breath = 0.85 + 0.15 * (t * 0.2 + k as f32 * 1.3).sin();
        beam(cx, tip, can, 1.8 * half.y, 0.12, if k % 2 == 0 { a } else { b }, 0.14 * alpha * breath);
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

/// How much of what flies stands at `p` (units): little where the words stand (`words`, in units)
/// while they are shown, all of it a hand's breadth beyond.
fn veil(words: Rect, f: &Feel, p: Vec2) -> f32 {
    let out = (words.min.x - p.x).max(p.x - words.max.x).max(words.min.y - p.y).max(p.y - words.max.y);
    mix(0.08 + 0.92 * smooth(out / 120.0 + 0.1), 1.0, f.free)
}

/// One thing that falls, rises or flies, `r` large at `at`, turned by `turn`.
#[allow(clippy::too_many_arguments)]
fn piece(cx: &mut Cx, shape: Shape, at: Pos2, r: f32, turn: f32, [a, b]: [Color32; 2], alpha: f32) {
    if alpha < 0.004 || r < 0.3 {
        return;
    }
    let spin = Rot2::from_angle(turn);
    let pts = |list: &[(f32, f32)]| list.iter().map(|(x, y)| at + spin * vec2(*x, *y) * r).collect::<Vec<Pos2>>();
    let main = holo::a(a, alpha);
    match shape {
        Shape::Dot => cx.out.fill(&dot(at, r), main),

        Shape::Spark => {
            cx.out.haze(holo::a(a, 0.35 * alpha), &|x| haze_ring(at, r * (0.6 + 2.0 * x)));
            cx.out.fill(&sparkle(at, r * 1.5), holo::a(holo::mix(a, Color32::WHITE, 0.55), alpha));
        }
        Shape::Ember => {
            cx.out.haze(holo::a(b, 0.4 * alpha), &|x| haze_ring(at, r * (0.5 + 2.2 * x)));
            cx.out.fill(&dot(at, r * 0.55), holo::a(holo::mix(a, Color32::WHITE, 0.35), alpha));
        }
        Shape::Petal => cx.out.fill(&oval(at, vec2(r, r * 0.42), turn, 14), main),
        Shape::Leaf => {
            let leaf: Vec<Pos2> = (0..16).map(|j| {
                let s = j as f32 / 16.0 * TAU;
                at + spin * vec2(s.cos(), 0.45 * s.sin() * s.cos().abs().sqrt()) * r
            }).collect();
            cx.out.fill(&leaf, main);
            cx.out.stroke(&pts(&[(-1.0, 0.0), (1.0, 0.0)]), false, (r * 0.08).max(1.0), holo::a(b, alpha));
        }
        Shape::Drop => {
            let drop: Vec<Pos2> = (0..18).map(|j| {
                let s = j as f32 / 18.0 * TAU;
                at + spin * vec2(0.62 * s.sin() * (1.0 - s.cos()) * 0.62, -s.cos() * 0.9) * r
            }).collect();
            cx.out.fill(&drop, main);
        }
        Shape::Shard => {
            let shard = pts(&[(0.0, -1.0), (0.55, 0.6), (-0.45, 0.35)]);
            cx.out.fill(&shard, holo::a(a, 0.45 * alpha));
            cx.out.stroke(&shard, true, (r * 0.06).max(1.0), holo::a(holo::mix(b, Color32::WHITE, 0.5), alpha));
        }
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
fn frame(cx: &mut Cx, rim: Rim, inset: f32, [a, b]: [Color32; 2], alpha: f32) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let edge = half - Vec2::splat(inset * half.y);
    let corners = [vec2(-edge.x, -edge.y), vec2(edge.x, -edge.y), vec2(edge.x, edge.y), vec2(-edge.x, edge.y)];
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
                // (A slow wave of light runs round them, by the clock.)
                let lit = 0.3 + 0.7 * (0.5 + 0.5 * (k as f32 / n as f32 * TAU * 3.0 - t * 0.6).sin()).powi(3);
                cx.out.haze(holo::a(a, 0.35 * lit * alpha), &|x| haze_ring(on(p), (4.0 + 14.0 * x) * u));
                cx.out.fill(&dot(on(p), 4.2 * u), holo::a(holo::mix(b, Color32::WHITE, 0.6 * lit), (0.4 + 0.6 * lit) * alpha));
            }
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
/// height), moving as `moves`; while nothing is sung it brightens where it stands, a little larger.
#[allow(clippy::too_many_arguments)]
fn motif(cx: &mut Cx, art: &[Mark], at: Vec2, size: f32, n: u8, moves: Move, [a, b]: [Color32; 2], s: f32, f: &Feel) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let n = n.max(1) as usize;
    let free = smooth(f.free);
    // (Half its height, in units: the art's box is two high; a row keeps within the screen's
    // width, a tall screen's too, and its pieces a step apart.)
    let scale = (size * half.min_elem() / 2.0 * (1.0 + 0.08 * free)).min(1.84 * half.x / (3.4 * (n - 1) as f32 + 2.6));
    let gap = 3.4 * scale;
    let alpha = s.min(1.0);
    let ink = |i: Ink| match i {
        Ink::Main => a,
        Ink::Second => b,
        Ink::Light => Color32::WHITE,
        Ink::Dark => Color32::from_rgb(6, 6, 9),
    };
    for j in 0..n {
        let k = j as f32 - (n as f32 - 1.0) / 2.0;
        let mut p = at + vec2(k * gap, 0.0);
        let (mut turn, mut pivot, mut breath) = (0.0, Vec2::ZERO, 1.0);
        match moves {
            Move::Still => breath = 0.9 + 0.1 * (t * 0.8 + j as f32).sin(),
            Move::Sway => {
                turn = 0.2 * (t * 0.5 + j as f32).sin();
                pivot = vec2(0.0, -scale);
            }
            Move::Spin => turn = t * 0.12 * if j % 2 == 0 { 1.0 } else { -1.0 },
            Move::Float => {
                p.y += 0.07 * half.y * (t * 0.7 + j as f32 * 1.3).sin();
                turn = 0.1 * (t * 0.5 + j as f32).sin();
            }
        }
        // (Half as bright while words are sung over it; low in the middle, it gives way to the
        // song's title between the words.)
        let low = smooth((p.y / half.y - 0.25) / 0.15) * smooth((0.75 - p.x.abs() / half.x) / 0.15);
        let alpha = alpha * breath * (0.5 + 0.5 * free) * (1.0 - f.title * low);
        let spin = Rot2::from_angle(turn);
        let place = |q: (f32, f32)| mid + (p + pivot + spin * (vec2(q.0, q.1) * scale - pivot)) * u;
        let at = place((0.0, 0.0));
        cx.out.haze(holo::a(a, 0.16 * alpha * (0.6 + 0.6 * free)), &|x| ellipse(at, Vec2::splat(scale * u) * (0.5 + 1.2 * x), 22));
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
                    let w = width * scale * u;
                    cx.out.stroke(&line, false, w * 3.0, holo::a(ink(i), 0.18 * alpha));
                    cx.out.stroke(&line, false, w, holo::a(ink(i), alpha));
                }
                Mark::Ring { at, r, width, ink: i } => {
                    let ring: Vec<Pos2> = (0..40).map(|e| { let v = Vec2::angled(e as f32 * TAU / 40.0) * r; place((at.0 + v.x, at.1 + v.y)) }).collect();
                    let w = width * scale * u;
                    cx.out.stroke(&ring, true, w * 3.0, holo::a(ink(i), 0.18 * alpha));
                    cx.out.stroke(&ring, true, w, holo::a(ink(i), alpha));
                }
                Mark::Glyph { text: sign, at, size, turn: tilt, ink: i } => {
                    glyph(cx, sign, place(at), size * scale * u, turn + tilt, holo::a(ink(i), alpha));
                }
            }
        }
    }
}
