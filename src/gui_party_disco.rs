//! I Was Made for Lovin' You's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::jungle::{energy, laid};
use super::super::type_::Cut;
use super::*;
use std::f32::consts::{PI, TAU};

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
/// pass, the sung word flashes white from its first tile to its last, then settles. The words
/// to come stand in a pale violet mosaic at about half the light of the sung ones.
pub(super) fn mirrorball(cx: &mut Cx, phrase: usize) {
    // (It arrives over a third of a second, so a new line is drawn in, not switched on.)
    cx.fade *= smooth((cx.t - cx.score.phrases[phrase].from) / 0.3);
    const CELL: f32 = 0.065;
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let words = laid(cx, phrase, cx.face(), [(half.x * 1.6).min(1500.0), half.y * 1.1, 1.12]);
    if words.is_empty() {
        return;
    }
    let (bright, ground) = (cx.bright(), rgb(cx.look.ground));
    let [sung, past, pink] = [cx.look.sung, cx.look.past, cx.look.glow[0]].map(rgb);
    let white = if bright { Color32::BLACK } else { Color32::WHITE };
    // (Where the lights stand now: two spots wandering over the line and an edge sweeping across it.)
    let spots = [0.0f32, 2.3].map(|k| vec2(half.x * 0.62 * (t * 0.12 + k).sin(), half.y * 0.26 * (t * 0.17 + k * 1.7).sin()));
    let sweep = (t / 14.0).fract() * 2.6 - 1.3;
    let (edge, edge_dir) = (sweep * half.x * 1.1, vec2(0.8, -0.6));
    for l in &words {
        let w = &score.words[l.j];
        let (since, size, at) = (t - w.from, l.size, l.at);
        let (up, down) = (l.text.reach()[0], l.text.reach()[1]);
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let done = smooth((t - w.to) / 0.2);
        let state = if since < 0.0 { holo::mix(ground, sung, 0.6) } else { holo::mix(sung, past, done) };
        let body = 1.0;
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
                    let seen = at + c * size;
                    // (How much light is on it: the spots, the edge, the sung flash.)
                    let near = |p: Vec2, r: f32| (-(seen - p).length_sq() / (r * r)).exp();
                    let mut f = spots.iter().map(|p| near(*p, 260.0 + 0.1 * half.x)).sum::<f32>() * 0.9;
                    f += 0.85 * (-((seen.dot(edge_dir) - edge) / 90.0).powi(2)).exp();
                    // (The sung flash runs from its first tile to its last: up over a fifth of a second, down over half of one.)
                    let q = since - 0.22 * (gx as f32 * CELL / l.text.width + 0.5).clamp(0.0, 1.0);
                    f += smooth(q / 0.2) * (1.0 - smooth((q - 0.1) / 0.45));
                    let (reflect, tilt) = (0.74 + 0.26 * rnd(id, 1), rnd(id, 2) * 2.0 - 1.0);
                    let lift = (f * 0.8).clamp(0.0, if bright { 0.6 } else { 1.0 });
                    let shade = |a: f32, b: f32| holo::mix(holo::mix(ground, state, (body * (reflect + 0.14 * tilt * (a - b))).clamp(0.0, 1.0)), white, lift);
                    let half_tile = CELL * 0.43;
                    cx.out.net(2, 2, &|a, b| (mid + (at + (c + vec2(a * 2.0 - 1.0, b * 2.0 - 1.0) * half_tile) * size) * u, holo::a(shade(a, b), fade)));
                    }
                }
            }
        }
        cx.out.outline(&l.text, size * u, holo::a(state, (if since < 0.0 { 0.8 } else { 1.0 }) * fade), 2.4 * u, 1.0, &onto);
    }
}

/// The tile of a floor in perspective: its four corners (units) for column `i`, row `k`.
fn floor_at(i: f32, k: f32, y: f32, depth: f32, wide: f32) -> Vec2 {
    let z = 1.0 + k * 0.85;
    vec2(i * wide / z, y + depth / z)
}

/// I Was Made for Lovin' You's own: a mirror ball hangs from the top of the screen turning
/// slowly, a few soft beams of its light standing out over the room; below, a dance floor in
/// perspective whose tiles keep their colours while one slow light sweeps across them (kept to the
/// sides, faint where the words stand). The song builds the floor up through the intro.
pub(super) fn dancefloor(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let [pink, violet, cyan] = cx.look.glow.map(rgb);
    let ground = rgb(cx.look.ground);
    let e = energy(cx);
    let tones = [pink, violet, cyan];
    // (The floor: rows from the horizon to the bottom of the screen, columns of one tile each.)
    let (horizon, wide) = (half.y * 0.48, half.x * 0.13);
    let depth = half.y - horizon;
    // (One band of light crosses the floor in forty seconds, from the left to the right.)
    let sweep = (t / 40.0).fract() * 1.6 - 0.3;
    for k in 0..11 {
        for i in -9..9 {
            let id = (i + 20) as usize * 64 + k;
            let corner = |di: f32, dk: f32| floor_at(i as f32 + di, k as f32 + dk, horizon, depth, wide);
            let pts = [corner(0.0, 0.0), corner(1.0, 0.0), corner(1.0, 1.0), corner(0.0, 1.0)];
            let centre = (pts[0] + pts[2]) / 2.0;
            let which = (i + 3 * k as i32).unsigned_abs() as usize + (rnd(id, 51) * 2.0) as usize;
            let band = (-((centre.x / half.x * 0.5 + 0.5 - sweep) / 0.16).powi(2)).exp();
            let near_side = 0.22 + 0.78 * smooth(centre.x.abs() / (half.x * 0.85));
            let far = 1.0 - 0.55 * (k as f32 / 11.0);
            let strong = (0.08 + (0.14 + 0.3 * e) * band) * near_side * far;
            // (A tile is a little smaller than its square, so dark grout lies between.)
            let shrink = |v: Vec2| centre + (v - centre) * 0.93;
            cx.out.fill(&pts.map(|v| on(shrink(v))), holo::a(holo::mix(ground, tones[which % 3], 0.5 + 0.3 * band), strong));
        }
    }
    // (The glow the floor throws up at the sides.)
    for sx in [-1.0f32, 1.0] {
        cx.out.net(2, 2, &|a, b| (on(vec2(sx * half.x * mix(1.05, 0.55, a), mix(half.y * 0.2, half.y, b))), holo::a(holo::mix(pink, violet, b), (1.0 - a) * b * (0.05 + 0.1 * e))));
    }
    // (The ball: a chain from the top, its glow, then its mirrors turning slowly, lit from one side.)
    let radius = half.y * 0.17;
    let centre = vec2(0.0, -half.y * 0.76);
    cx.out.stroke(&[on(vec2(0.0, -half.y * 1.05)), on(centre - vec2(0.0, radius))], false, 2.0 * u, holo::a(Color32::WHITE, 0.5));
    cx.out.haze(holo::a(holo::mix(pink, cyan, 0.4), 0.22 * (0.4 + 0.6 * e)), &|x| haze_ring(on(centre), radius * u * (1.1 + 2.6 * x)));
    let (rows, cols) = (9usize, 18usize);
    let spin = t * 0.25;
    let light = Vec2::angled(t * 0.3);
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
            let lamp = (mid_th.cos() * mid_ph.sin() * light.x + mid_th.sin() * light.y + facing * 0.6).clamp(0.0, 1.0);
            // (A mirror takes the light by how it faces it, never by chance.)
            let k = (0.3 + 0.6 * lamp + 0.1 * rnd(id, 61)).clamp(0.0, 1.0);
            let tone = holo::mix(holo::mix(violet, cyan, 0.7 * lamp), Color32::WHITE, (0.7 * k).min(0.95));
            let at = |a: f32, b: f32| {
                let (th, ph) = (mix(th0, th1, b), mix(ph0, ph1, a));
                centre + vec2(th.cos() * ph.sin(), th.sin()) * radius * 0.96
            };
            cx.out.net(2, 2, &|a, b| (on(at(a, b)), holo::a(holo::mix(ground, tone, (k * if (a + b) > 1.0 { 0.8 } else { 1.0 }).min(1.0)), 0.96)));
        }
    }
    // (A few soft beams of the ball's light, standing out over the room and turning very slowly,
    // each ending in a faint spot.)
    for k in 0..8 {
        let dir = if k % 2 == 0 { 1.0 } else { -1.0 };
        let (spin, far) = (k as f32 * TAU * 0.618 + t * dir * 0.015, 700.0 + 250.0 * rnd(k, 71));
        let at = centre + Vec2::angled(spin) * vec2(far * 1.5, far * 0.85);
        if at.x.abs() > half.x * 1.04 || at.y.abs() > half.y * 1.04 {
            continue;
        }
        let side = 0.22 + 0.78 * smooth(at.x.abs() / (half.x * 0.75));
        let tone = [pink, cyan, violet, Color32::WHITE][k % 4];
        let r = 16.0 + 18.0 * rnd(k, 72);
        cx.out.haze(holo::a(holo::mix(tone, Color32::WHITE, 0.25), 0.3 * side * (0.5 + 0.5 * e)), &|x| haze_ring(on(at), r * u * (0.5 + 2.4 * x)));
        let normal = vec2(-(at - centre).y, (at - centre).x).normalized();
        cx.out.net(2, 2, &|a, b| (on(centre + (at - centre) * b + normal * (a * 2.0 - 1.0) * (3.0 + 9.0 * b)), holo::a(tone, (1.0 - (a * 2.0 - 1.0).abs()) * 0.09 * side * (0.4 + e) * (1.0 - 0.5 * b))));
    }
}
