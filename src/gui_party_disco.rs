//! I Was Made for Lovin' You's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::jungle::{energy, laid};
use super::super::type_::Cut;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::{PI, TAU};

/// A four-point star about `c`, `r` across, the points drawn out and the sides drawn in.
fn star(c: Pos2, r: f32) -> [Pos2; 8] {
    let k = 0.2 * r;
    [vec2(0.0, -r), vec2(k, -k), vec2(r, 0.0), vec2(k, k), vec2(0.0, r), vec2(-k, k), vec2(-r, 0.0), vec2(-k, -k)].map(|v| c + v)
}

/// Where a letter's ink lies along the horizontal line `y` (ems from its origin): from where to
/// where, left to right.
fn spans(cut: &Cut, y: f32) -> Vec<(f32, f32)> {
    let (mut xs, mut start) = (Vec::new(), 0);
    for &end in &cut.ends {
        let line = &cut.points[start..end];
        for i in 0..line.len() {
            let (a, b) = (line[i], line[(i + 1) % line.len()]);
            if (a.y <= y) != (b.y <= y) {
                xs.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
            }
        }
        start = end;
    }
    xs.sort_by(f32::total_cmp);
    xs.chunks_exact(2).map(|c| (c[0], c[1])).collect()
}

/// Whether one stretch of ink holds all of `from..to`.
fn covers(spans: &[(f32, f32)], from: f32, to: f32) -> bool {
    spans.iter().any(|(a, b)| *a <= from && to <= *b)
}

/// The words tiled in mirrors that flash as the ball's light sweeps over them. Every letter is a
/// mosaic of small square mirrors (each of its own brightness, tipped its own way) laid inside
/// its outline; two spots of light and a sweeping edge travel the screen and flash the tiles they
/// pass, the sung word flashes white from its first tile to its last, then settles, and a handful
/// of sparkles leave it. The whole line hops on the beat.
pub(super) fn mirrorball(cx: &mut Cx, phrase: usize) {
    // (It arrives over a fifth of a second, so a new line is drawn in, not switched on.)
    cx.fade *= 0.3 + 0.7 * smooth((cx.t - cx.score.phrases[phrase].from) / 0.2);
    const CELL: f32 = 0.065;
    let (score, t, mid, u, fade, half, kick) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half, cx.kick);
    let words = laid(cx, phrase, cx.face(), [(half.x * 1.6).min(1500.0), half.y * 1.1, 1.12]);
    if words.is_empty() {
        return;
    }
    let (bright, ground) = (cx.bright(), rgb(cx.look.ground));
    let [sung, past, next, pink, violet, cyan] = [cx.look.sung, cx.look.past, cx.look.next, cx.look.glow[0], cx.look.glow[1], cx.look.glow[2]].map(rgb);
    let white = if bright { Color32::BLACK } else { Color32::WHITE };
    let hop = 0.03 * kick;
    // (Where the lights stand now: two spots wandering over the line and an edge sweeping across it.)
    let spots = [0.0f32, 2.3].map(|k| vec2(half.x * 0.62 * (t * 0.55 + k).sin(), half.y * 0.26 * (t * 0.83 + k * 1.7).sin()));
    let sweep = (t / 2.2).fract() * 2.6 - 1.3;
    let (edge, edge_dir) = (sweep * half.x * 1.1, vec2(0.8, -0.6));
    let mut sparks = Vec::new();
    for l in &words {
        let w = &score.words[l.j];
        let (since, size) = (t - w.from, l.size * (1.0 + 0.012 * kick));
        let at = l.at - vec2(0.0, hop * l.size * (1.0 + 0.4 * (l.row as f32 * 1.9).sin()));
        let (up, down) = (l.text.reach()[0], l.text.reach()[1]);
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let done = smooth((t - w.to) / 0.2);
        let state = if since < 0.0 { holo::mix(next, white, 0.1) } else { holo::mix(sung, past, done) };
        let body = if since < 0.0 { 0.85 } else { 1.0 };
        // (The grout; the letter's own edge in its colour is drawn over the mirrors.)
        let grout = holo::mix(ground, state, if bright { 0.5 } else { 0.3 });
        cx.out.word(&l.text, size * u, holo::a(grout, fade), Blur::None, &|_, _| Some(STILL), &onto);
        if since >= 0.0 && done < 1.0 && !bright {
            let round = vec2(l.text.width * size / 2.0 + 0.5 * size, (up + down) * size / 2.0 + 0.35 * size) * u;
            cx.out.haze(holo::a(pink, 0.3 * (1.0 - done) * fade), &|x| ellipse(mid + at * u, round * (0.7 + 0.6 * x), 24));
        }
        // (The mirrors: a grid of tiles in the word's own space, each kept if it lies in the ink.)
        for (shape, origin) in &l.text.letters {
            let cut = shape.cut(0.004);
            let (low, high) = cut.points.iter().fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(p.y), high.max(p.y)));
            let inset = CELL * 0.22;
            for gy in ((low + origin.y) / CELL).floor() as i32..=((high + origin.y) / CELL).ceil() as i32 {
                let y = (gy as f32 + 0.5) * CELL - origin.y;
                // (Where the ink lies along the tile's middle row and along its upper and lower edge.)
                let [row, above, below] = [y, y - inset, y + inset].map(|y| spans(cut, y));
                for (from, to) in &row {
                    for gx in ((from + origin.x + inset) / CELL - 0.5).ceil() as i32..=((to + origin.x - inset) / CELL - 0.5).floor() as i32 {
                        let x = (gx as f32 + 0.5) * CELL - origin.x;
                        if !covers(&above, x - inset, x + inset) || !covers(&below, x - inset, x + inset) {
                            continue;
                        }
                        let c = vec2((gx as f32 + 0.5) * CELL, (gy as f32 + 0.5) * CELL);
                    let id = (gx + 600) as usize * 1259 + (gy + 600) as usize + l.j * 7919;
                    let to = mid + (at + c * size) * u;
                    let seen = (to - mid) / u;
                    // (How much light is on it: the spots, the edge, the sung flash, a hit, a glint.)
                    let near = |p: Vec2, r: f32| (-(seen - p).length_sq() / (r * r)).exp();
                    let mut f = spots.iter().map(|p| near(*p, 260.0 + 0.1 * half.x)).sum::<f32>() * 0.9;
                    f += 0.85 * (-((seen.dot(edge_dir) - edge) / 90.0).powi(2)).exp();
                    if since >= 0.0 {
                        f += 1.0 - smooth((since - 0.22 * (gx as f32 * CELL / l.text.width + 0.5).clamp(0.0, 1.0)) / 0.4);
                    }
                    f += 0.3 * kick * rnd(id, 3);
                    let glint = rnd(id, 100 + (t * 9.0 + 3.0 * rnd(id, 4)) as u32 % 997) > 0.993;
                    let (reflect, tilt) = (0.74 + 0.26 * rnd(id, 1), rnd(id, 2) * 2.0 - 1.0);
                    let lift = (f * 0.8 + if glint { 1.0 } else { 0.0 }).clamp(0.0, if bright { 0.6 } else { 1.0 });
                    let shade = |a: f32, b: f32| holo::mix(holo::mix(ground, state, (body * (reflect + 0.14 * tilt * (a - b))).clamp(0.0, 1.0)), white, lift);
                    let half_tile = CELL * 0.43;
                    cx.out.net(2, 2, &|a, b| (mid + (at + (c + vec2(a * 2.0 - 1.0, b * 2.0 - 1.0) * half_tile) * size) * u, holo::a(shade(a, b), fade)));
                    if glint {
                        sparks.push((to, size * CELL * 2.2 * u));
                    }
                    }
                }
            }
        }
        cx.out.outline(&l.text, size * u, holo::a(state, (if since < 0.0 { 0.8 } else { 1.0 }) * fade), 2.4 * u, 1.0, &onto);
        // (A handful of sparkles leave the sung word.)
        if (0.0..0.9).contains(&since) {
            for k in 0..12usize {
                let n = l.j * 31 + k;
                let q = (since / (0.5 + 0.4 * rnd(n, 5))).min(1.0);
                let from = at + vec2((rnd(n, 6) - 0.5) * l.text.width * size, (rnd(n, 7) - 0.5) * (up + down) * size);
                let to = from + Vec2::angled(rnd(n, 8) * TAU) * (0.25 + 0.8 * rnd(n, 9)) * size.min(300.0) * (1.0 - (1.0 - q).powi(2));
                let tone = [Color32::WHITE, pink, cyan, violet][k % 4];
                let r = (0.07 + 0.09 * rnd(n, 10)) * size * (1.0 - q) * u;
                sparks.push((mid + to * u, r));
                if r > 0.0 {
                    cx.out.fill(&star(mid + to * u, r), holo::a(holo::mix(tone, Color32::WHITE, 0.4), (1.0 - q) * fade));
                }
            }
        }
    }
    // (Glints on the tiles: small white stars.)
    for (c, r) in sparks.iter().filter(|(_, r)| *r < 40.0 * u) {
        cx.out.fill(&star(*c, *r), holo::a(Color32::WHITE, 0.8 * fade));
    }
}

/// The tile of a floor in perspective: its four corners (units) for column `i`, row `k`.
fn floor_at(i: f32, k: f32, y: f32, depth: f32, wide: f32) -> Vec2 {
    let z = 1.0 + k * 0.85;
    vec2(i * wide / z, y + depth / z)
}

/// I Was Made for Lovin' You's own: a mirror ball hangs from the top of the screen turning, and
/// its light lands in spots that wander over everything; below, a dance floor in perspective
/// whose tiles change colour on every beat (kept to the sides, faint where the words stand). The
/// song builds the floor up through the intro; a long solo sets the whole floor pulsing outward
/// from its middle and the ball spins faster, throwing more light.
pub(super) fn dancefloor(cx: &mut Cx) {
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let on = |v: Vec2| mid + v * u;
    let [pink, violet, cyan] = cx.look.glow.map(rgb);
    let ground = rgb(cx.look.ground);
    let (e, solo) = (energy(cx), matches!(cx.score.part(t), Part::Break { long, .. } if long > 6.0));
    let step = (t * 128.0 / 60.0) as usize;
    let tones = [pink, violet, cyan];
    // (The floor: rows from the horizon to the bottom of the screen, columns of one tile each.)
    let (horizon, wide) = (half.y * 0.48, half.x * 0.13);
    let depth = half.y - horizon;
    for k in 0..11 {
        for i in -9..9 {
            let id = (i + 20) as usize * 64 + k;
            let corner = |di: f32, dk: f32| floor_at(i as f32 + di, k as f32 + dk, horizon, depth, wide);
            let pts = [corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)];
            let centre = (pts[0] + pts[2]) / 2.0;
                        let lit = if solo {
                true
            } else {
                rnd(id, 50 + (step % 997) as u32) < 0.22 + 0.28 * e || (i + k as i32 + step as i32).rem_euclid(5) == 0 && e > 0.55
            };
            let which = if solo { ((centre - vec2(0.0, horizon + depth * 0.5)).length() / 180.0) as usize + step } else { (i + 3 * k as i32).unsigned_abs() as usize + step + (rnd(id, 51) * 2.0) as usize };
            let near_side = 0.22 + 0.78 * smooth(centre.x.abs() / (half.x * 0.85));
            let far = 1.0 - 0.55 * (k as f32 / 11.0);
            let strong = if lit { (0.3 + 0.35 * e + 0.25 * kick) * near_side * far } else { 0.07 * near_side * far };
            let tone = tones[which % 3];
            // (A tile is a little smaller than its square, so dark grout lies between.)
            let shrink = |v: Vec2| centre + (v - centre) * 0.93;
            cx.out.fill(&pts.map(|v| on(shrink(v))), holo::a(holo::mix(ground, tone, if lit { 0.8 } else { 0.5 }), strong));
        }
    }
    // (The glow the floor throws up at the sides.)
    for sx in [-1.0f32, 1.0] {
        cx.out.net(2, 2, &|a, b| (on(vec2(sx * half.x * mix(1.05, 0.55, a), mix(half.y * 0.2, half.y, b))), holo::a(holo::mix(pink, violet, b), (1.0 - a) * b * (0.05 + 0.1 * e + 0.05 * kick))));
    }
    // (The ball: a chain from the top, its glow, then its mirrors turning, lit from one side.)
    let radius = (half.y * 0.13) * if solo { 1.25 } else { 1.0 } * (1.0 + 0.03 * kick);
    let centre = vec2(0.0, -half.y * 0.8);
    cx.out.stroke(&[on(vec2(0.0, -half.y * 1.05)), on(centre - vec2(0.0, radius))], false, 2.0 * u, holo::a(Color32::WHITE, 0.5));
    cx.out.haze(holo::a(holo::mix(pink, cyan, 0.4), 0.22 * (0.4 + 0.6 * e) + 0.1 * kick), &|x| haze_ring(on(centre), radius * u * (1.1 + 2.6 * x)));
    let (rows, cols) = (9usize, 18usize);
    let spin = t * if solo { 1.5 } else { 0.7 };
    let light = Vec2::angled(t * 0.6);
    for row in 0..rows {
        for col in 0..cols {
            let (th0, th1) = (PI * (row as f32 / rows as f32 - 0.5), PI * ((row + 1) as f32 / rows as f32 - 0.5));
            let ph0 = TAU * col as f32 / cols as f32 + spin;
            let ph1 = TAU * (col + 1) as f32 / cols as f32 + spin;
            let mid_ph = (ph0 + ph1) / 2.0;
            let mid_th = (th0 + th1) / 2.0;
            let facing = mid_th.cos() * mid_ph.cos();
            if facing < 0.05 {
                continue;
            }
            let id = row * 64 + col;
            let glint = rnd(id, 60 + (step % 997) as u32) > 0.88;
            let lamp = (mid_th.cos() * mid_ph.sin() * light.x + mid_th.sin() * light.y + facing * 0.6).clamp(0.0, 1.0);
            let k = (0.3 + 0.6 * lamp + if glint { 0.55 } else { 0.0 } + 0.1 * rnd(id, 61)).clamp(0.0, 1.0);
            let tone = holo::mix(holo::mix(violet, cyan, 0.7 * lamp), Color32::WHITE, (0.7 * k).min(0.95));
            let at = |a: f32, b: f32| {
                let (th, ph) = (mix(th0, th1, b), mix(ph0, ph1, a));
                centre + vec2(th.cos() * ph.sin(), th.sin()) * radius * 0.96
            };
            cx.out.net(2, 2, &|a, b| (on(at(a, b)), holo::a(holo::mix(ground, tone, (k * if (a + b) > 1.0 { 0.8 } else { 1.0 }).min(1.0)), 0.96)));
        }
    }
    // (The ball's light: spots wandering over everything, some on thin rays from the ball.)
    let count = if solo { 36 } else { (10.0 + 18.0 * e) as usize };
    for k in 0..count {
        let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
        let (spin, far) = (k as f32 * TAU * 0.618 + t * dir * (0.22 + 0.2 * rnd(k, 71)), 330.0 + 560.0 * (1.0 + (t * 0.4 + k as f32 * 1.7).sin()));
        let at = centre + Vec2::angled(spin) * vec2(far * 1.5, far * 0.85);
        if at.x.abs() > half.x * 1.04 || at.y.abs() > half.y * 1.04 {
            continue;
        }
        let side = 0.22 + 0.78 * smooth(at.x.abs() / (half.x * 0.75));
        let tone = [pink, cyan, violet, Color32::WHITE][k % 4];
        let r = (14.0 + 26.0 * rnd(k, 72)) * (0.7 + 0.5 * far / 1000.0);
        cx.out.haze(holo::a(holo::mix(tone, Color32::WHITE, 0.25), 0.5 * side * (0.5 + 0.5 * e)), &|x| haze_ring(on(at), r * u * (0.5 + 2.4 * x)));
        cx.out.fill(&haze_ring(on(at), r * 0.35 * u), holo::a(Color32::WHITE, 0.7 * side));
        if k % 3 == 0 {
            let normal = vec2(-(at - centre).y, (at - centre).x).normalized();
            cx.out.net(2, 2, &|a, b| (on(centre + (at - centre) * b + normal * (a * 2.0 - 1.0) * (3.0 + 9.0 * b)), holo::a(tone, (1.0 - (a * 2.0 - 1.0).abs()) * 0.09 * side * (0.4 + e) * (1.0 - 0.5 * b) * if solo { 2.5 } else { 1.0 })));
        }
    }
}
