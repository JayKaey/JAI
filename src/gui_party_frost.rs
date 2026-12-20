//! Snowman's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::{haze_ring, rod, sparkle};
use super::backdrops::ellipse;
use super::north::lay;
use super::*;
use std::f32::consts::TAU;

/// One branch of frost standing on a letter: from `from` (ems, from the word's middle) along
/// `angle` for `len` ems, `depth` more times forked. Each piece grows once `grown` (0-1) reaches
/// it; `put` draws a piece from one point to the next.
fn branch(from: Vec2, angle: f32, len: f32, depth: u32, seed: usize, grown: f32, put: &mut dyn FnMut(Vec2, Vec2, u32)) {
    let reach = (grown * (1.0 + 0.5 * depth as f32)).clamp(0.0, 1.0);
    if reach <= 0.0 {
        return;
    }
    let to = from + Vec2::angled(angle) * len * reach;
    put(from, to, depth);
    if depth == 0 {
        return;
    }
    // (Forks come in pairs along the stem, leaning forward as ferns of ice do.)
    for (i, at) in [0.45, 0.75].into_iter().enumerate() {
        let base = from + (to - from) * at;
        let (a, b) = (rnd(seed, 120 + i as u32) - 0.5, 0.9 + 0.3 * rnd(seed, 124 + i as u32));
        for side in [-1.0f32, 1.0] {
            branch(base, angle + side * (0.95 + 0.25 * a), len * 0.42 * b, depth - 1, seed * 3 + i * 2 + (side > 0.0) as usize, ((reach - 0.4 - 0.15 * i as f32) * 1.8).clamp(0.0, 1.0), put);
        }
    }
}

/// Snowman's own: frost grows out of each letter slowly as its word is sung, fine branches that
/// fork again and again, the word itself glittering; when the line is about to go the frost
/// melts, shrinking and letting go of drops that fall. The words to come stand in a pale ice blue.
pub(super) fn frost(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let laid = lay(cx, phrase, cx.face(), false, [(half.x * 1.55).min(1400.0), (half.y * 1.0).min(780.0), 1.0, 0.0]);
    let (sung, past, ice) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.mark));
    let on = |v: Vec2| mid + v * u;
    // (The melt comes over the last second of the line.)
    let melt = smooth((t - (p.until - 1.0)) / 0.9);
    for l in &laid {
        let w = &score.words[l.j];
        let since = t - w.from;
        let [up, down] = l.text.reach();
        let size = l.size;
        let at = l.at;
        let onto = |v: Vec2| Some(on(at + v * size));
        // (Not yet sung: the word stands at two fifths of its light, in the same size.)
        let come = smooth((t - p.from + 0.3) / 0.6);
        if since < 0.0 {
            cx.out.word(&l.text, size * u, holo::a(sung, 0.4 * fade * come), Blur::None, &|_, _| Some(STILL), &onto);
            continue;
        }
        let glow = if t < w.to + 0.2 { 1.0 } else { (-(t - w.to - 0.2) / 1.4).exp() };
        let rise = smooth(since / 0.5);
        // (A soft light about the word while it is sung; the frozen word brightens from within.)
        if glow > 0.03 {
            let round = vec2(l.text.width * size / 2.0 + 0.4 * size, (up + down) * size / 2.0 + 0.3 * size) * u;
            cx.out.haze(holo::a(ice, 0.3 * glow * rise * fade), &|x| ellipse(on(at), round * (0.6 + 0.7 * x), 24));
        }
        let colour = holo::mix(past, sung, 0.35 + 0.65 * glow);
        cx.out.word(&l.text, size * u, holo::a(colour, (0.4 + 0.6 * rise) * fade), Blur::None, &|_, _| Some(STILL), &onto);
        // (The word glitters: a lit edge, and sparkles that open and close.)
        cx.out.outline(&l.text, size * u, holo::a(sung, (0.25 + 0.4 * glow) * rise * fade), 1.0 * u, 1.0, &onto);
        let grow = smooth(since / 1.6) * (1.0 - melt);
        let n = l.text.letters.len();
        for (i, (shape, lat)) in l.text.letters.iter().enumerate() {
            let seed = l.j * 29 + i;
            let cut = shape.cut(0.002);
            let pts = &cut.points;
            if pts.is_empty() {
                continue;
            }
            // (The roots of the frost: points of the edge that stand out from the letter.)
            if grow > 0.01 {
                for q in 0..2 {
                    let at_i = (rnd(seed, 110 + q) * pts.len() as f32) as usize % pts.len();
                    let root = *lat + pts[at_i];
                    let out = (root - (*lat + shape.mid)).normalized();
                    let angle = out.angle() + (rnd(seed, 114 + q) - 0.5) * 0.7;
                    // (Late letters of a word start a little later, as the frost spreads along it.)
                    let wave = smooth((since - 0.35 * i as f32 / n as f32) / 1.4) * (1.0 - melt);
                    let mut lines: Vec<(Vec2, Vec2, u32)> = Vec::new();
                    branch(root, angle, 0.14 + 0.08 * rnd(seed, 118 + q), 2, seed * 7 + q as usize, wave, &mut |a, b, d| lines.push((a, b, d)));
                    for (a, b, d) in lines {
                        let (a, b) = (on(at + (a) * size), on(at + b * size));
                        cx.out.stroke(&[a, b], false, (0.6 + 0.5 * d as f32) * u, holo::a(holo::mix(ice, sung, 0.5), (0.25 + 0.1 * d as f32) * fade));
                    }
                }
            }
            // (A sparkle of the frost, opening and closing slowly.)
            if rnd(seed, 130) < 0.7 {
                let twinkle = (t * (0.25 + 0.3 * rnd(seed, 131)) + rnd(seed, 132) * TAU).sin().max(0.0).powi(6) * rise * (1.0 - melt);
                if twinkle > 0.05 {
                    let spot = on(at + (*lat + pts[(rnd(seed, 133) * pts.len() as f32) as usize % pts.len()]) * size);
                    cx.out.haze(holo::a(ice, 0.35 * twinkle * fade), &|x| haze_ring(spot, (4.0 + 14.0 * x) * u));
                    cx.out.fill(&sparkle(spot, (0.025 + 0.05 * twinkle) * size * u), holo::a(Color32::WHITE, twinkle * fade));
                }
            }
            // (The melt: drops gather at the foot of the letter, grow and fall.)
            if melt > 0.02 && rnd(seed, 140) < 0.75 {
                let x = shape.mid.x + (rnd(seed, 141) - 0.5) * 0.3;
                let foot = (0..40).map(|k| down + 0.05 - k as f32 * 0.03).find(|y| shape.holds(vec2(x, y - lat.y))).unwrap_or(down);
                let start = at + vec2(lat.x + x, foot) * size;
                let age = (melt - 0.1 - 0.4 * rnd(seed, 142)) / 0.8;
                if age > 0.0 {
                    let fall = (age * age * 260.0).min(300.0) * (size / 200.0).max(0.5);
                    let r = (0.028 + 0.02 * rnd(seed, 143)) * size * (1.0 - 0.3 * age.min(1.0));
                    let head = start + vec2(0.0, fall);
                    cx.out.fill(&rod(on(start), on(head), r * 0.5 * u), holo::a(ice, 0.45 * smooth(age * 6.0) * (1.0 - age.min(1.0) * 0.6) * fade));
                    cx.out.fill(&circle(on(head), r * u), holo::a(holo::mix(ice, sung, 0.5), 0.8 * smooth(age * 6.0) * fade * (1.0 - smooth(age - 0.7))));
                }
            }
        }
    }
}

/// Snow falling in layers (large soft flakes near, small ones far), the edges of a frosted
/// window, a warm light far off; a long solo is a
/// thicker fall of them, and the outro lets them thin out.
pub(super) fn snowfall(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (white, ice) = (rgb(cx.look.sung), rgb(cx.look.mark));
    let phrases = &cx.score.phrases;
    let (chorus, solo) = (
        phrases.iter().filter(|p| p.chorus).map(|p| smooth((t - p.from + 0.8) / 1.5) * smooth((p.until + 2.0 - t) / 2.0)).fold(0.0, f32::max),
        phrases.windows(2).filter(|w| w[1].from - w[0].until > 6.0).map(|w| smooth((t - w[0].until) / 1.5) * smooth((w[1].from - t) / 1.5)).fold(0.0, f32::max),
    );
    let thin = phrases.last().map_or(1.0, |p| smooth((p.until + 8.0 - t) / 8.0).max(0.15));
    let calm = (0.5 + 0.35 * chorus + 0.5 * solo) * thin;
    // (Far snow, small and slow; then the middle layer; then a few near flakes, large and soft.
    // Each fades where the words stand, and as the song gets calm or lively flakes come and go
    // one by one, each fading in.)
    for (layer, (count, size, fall, strength)) in [(110usize, 1.6f32, 14.0f32, 0.7f32), (60, 3.4, 26.0, 0.75), (10, 15.0, 36.0, 0.45)].into_iter().enumerate() {
        let wanted = count as f32 * (0.55 + 0.6 * calm);
        for s in 0..(count as f32 * 1.15).ceil() as usize {
            let i = layer * 100 + s;
            let (span_x, span_y) = (2.3 * half.x, 2.2 * half.y);
            let x = ((rnd(i, 22) - t * (4.0 + 5.0 * layer as f32) / span_x).rem_euclid(1.0) - 0.5) * span_x + 22.0 * (t * (0.2 + 0.2 * rnd(i, 23)) + rnd(i, 24) * TAU).sin() * (1.0 + layer as f32 * 0.5);
            let y = ((rnd(i, 25) + t * fall * (0.8 + 0.4 * rnd(i, 26)) / span_y).rem_euclid(1.0) - 0.5) * span_y;
            // (Thin out over the text: the box where the words stand.)
            let over = smooth((0.85 * half.x - x.abs()) / 90.0) * smooth((0.6 * half.y - y.abs()) / 70.0);
            let r = size * (0.7 + 0.6 * rnd(i, 27)) * u;
            let seen = strength * (1.0 - 0.85 * over) * smooth(wanted - s as f32) * smooth((half.y * 1.05 - y.abs()) / 40.0);
            if seen < 0.01 {
                continue;
            }
            if layer == 2 {
                cx.out.haze(holo::a(white, seen * 0.9), &|q| haze_ring(on(x, y), r * (0.5 + 2.4 * q)));
            } else {
                cx.out.fill(&haze_ring(on(x, y), r), holo::a(white, seen));
            }
        }
    }
    // (The frosted edges of the pane: ice thick along the glass's rim, thinning inwards.)
    for (side, (ax, ay)) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].into_iter().enumerate() {
        let (edge, depth) = (vec2(ax * half.x, ay * half.y), 0.1 * half.y.min(half.x * 1.2) * (1.0 + 0.2 * (t * 0.3 + side as f32).sin()));
        let along = vec2(ay.abs(), ax.abs());
        cx.out.net(12, 2, &|a, b| {
            let wave = 1.0 + 0.5 * (a * 17.0 + side as f32 * 3.0).sin() * (a * 5.0).cos();
            (on(edge.x + along.x * (a * 2.0 - 1.0) * half.x - ax * b * depth * wave, edge.y + along.y * (a * 2.0 - 1.0) * half.y - ay * b * depth * wave), holo::a(holo::mix(ice, white, 0.3), 0.34 * (1.0 - b).powi(2) * calm))
        });
    }
    // (The panes of a frosted window: ice thick in the corners, fine ferns reaching in.)
    for (c, (sx, sy)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].into_iter().enumerate() {
        let corner = vec2(sx * (half.x - 40.0), sy * (half.y - 40.0));
        let (reach, grown) = (0.13 * half.y.min(half.x * 1.3), 0.85 + 0.15 * (t * 0.1 + c as f32).sin());
        for s in 0..5 {
            let toward = -vec2(sx, sy).normalized();
            let dir = (toward * 0.8 + vec2(-toward.y, toward.x) * (s as f32 - 2.0) * 0.34).normalized();
            let len = reach * (0.8 + 0.5 * rnd(c * 7 + s, 30)) * grown;
            let mut lines: Vec<(Vec2, Vec2, u32)> = Vec::new();
            branch(corner, dir.angle(), len, 3, c * 7 + s, grown, &mut |a, b, d| lines.push((a, b, d)));
            for (a, b, d) in lines {
                cx.out.stroke(&[on(a.x, a.y), on(b.x, b.y)], false, (0.7 + 0.5 * d as f32) * u, holo::a(holo::mix(ice, white, 0.4), (0.16 + 0.07 * d as f32) * (0.7 + 0.5 * calm)));
            }
        }
    }
}
