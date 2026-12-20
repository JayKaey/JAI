//! Welcome to the Jungle's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

/// A word of a phrase laid out with the others: which word of the song it is, its letters, the
/// row it stands in, where its middle stands (units) and how large it is.
pub(super) struct Laid {
    pub(super) j: usize,
    pub(super) text: Rc<Text>,
    pub(super) row: usize,
    pub(super) at: Vec2,
    pub(super) size: f32,
}

/// The words of `phrase` in capitals as a block at most `wide` by `high` about the middle, its
/// rows `lead` of their size apart.
pub(super) fn laid(cx: &Cx, phrase: usize, face: Face, [wide, high, lead]: [f32; 3]) -> Vec<Laid> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(words.len());
    for (row, (range, size, dy)) in block(face, &words, wide, high, lead).into_iter().enumerate() {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            out.push(Laid { j: p.first + i, text: own, row, at: vec2(x, dy), size });
        }
    }
    out
}

/// How lit the night is now (0-1): it builds through the intro, stands high in the chorus and in
/// a long solo, and winds down after the last line. (Averaged over the last second, so a change
/// of part is a rise, not a jump.)
pub(super) fn energy(cx: &Cx) -> f32 {
    let at = |t: f32| match cx.score.part(t) {
        Part::Intro { left } => 0.3 + 0.3 * (1.0 - (left / 8.0).min(1.0)),
        Part::Verse => 0.62,
        Part::Chorus => 1.0,
        Part::Break { long, .. } => if long > 6.0 { 1.0 } else { 0.66 },
        Part::Outro { since } => 0.1 + 0.45 * (1.0 - smooth(since / 8.0)),
    };
    (0..6).map(|k| at(cx.t - 0.2 * k as f32)).sum::<f32>() / 6.0
}

/// Where the vine of a row standing at `y`, its letters `s` large, runs at `x`: under the letters,
/// weaving a little.
fn vine_y(x: f32, y: f32, s: f32, seed: usize) -> f32 {
    y + 0.58 * s + 0.07 * s * (x / (1.3 * s) + seed as f32 * 1.7).sin() + 0.03 * s * (x / (0.5 * s) + 2.0 * seed as f32).sin()
}

/// A flower of six petals about `c` (units), `r` across once open (`open`, 0-1, over 1 as it
/// springs), turned by `turn`: its glow (`glow`, how strong), its petals, its heart.
fn flower(cx: &mut Cx, c: Vec2, r: f32, open: f32, turn: f32, [petal, heart]: [Color32; 2], glow: f32) {
    let (mid, u, fade) = (cx.mid, cx.u, cx.fade);
    let r = r * open.max(0.0);
    if r < 1.0 {
        return;
    }
    let on = |v: Vec2| mid + (c + v) * u;
    if glow > 0.0 {
        cx.out.haze(holo::a(petal, glow * fade), &|x| haze_ring(on(Vec2::ZERO), r * u * (0.4 + 2.2 * x)));
    }
    for k in 0..6 {
        let dir = Vec2::angled(turn + k as f32 * TAU / 6.0);
        let side = vec2(-dir.y, dir.x);
        let width = |f: f32| r * 0.36 * (PI * f).sin().abs().powf(0.9);
        let lens: Vec<Pos2> = (0..=6).map(|i| i as f32 / 6.0).map(|f| on(dir * r * f + side * width(f))).chain((1..6).rev().map(|i| i as f32 / 6.0).map(|f| on(dir * r * f - side * width(f)))).collect();
        cx.out.fill(&lens, holo::a(petal, 0.88 * fade));
    }
    cx.out.fill(&haze_ring(on(Vec2::ZERO), r * u * 0.26), holo::a(heart, fade));
}

/// A vine along `path` (units) grown as far as `grown` (0-1 of it): a ribbon thinning to its tip,
/// which curls, and leaves that unfurl along it as it passes. `width` is the ribbon's, `leaf` a
/// leaf's length; `seed` tells it which way it curls and which side its first leaf is on.
fn vine(cx: &mut Cx, path: &[Vec2], grown: f32, [width, leaf]: [f32; 2], seed: usize) {
    let (mid, u, t, kick, fade) = (cx.mid, cx.u, cx.t, cx.kick, cx.fade);
    let n = path.len();
    let front = grown.clamp(0.0, 1.0) * (n - 1) as f32;
    if front < 0.6 {
        return;
    }
    let k = (front as usize).min(n - 2);
    let mut pts: Vec<Vec2> = path[..=k].to_vec();
    pts.push(path[k] + (path[k + 1] - path[k]) * (front - k as f32));
    // (The tip curls over: a spiral to one side, growing as the vine does.)
    let grow = smooth(front / 5.0);
    let (tip, way) = (pts[pts.len() - 1], (pts[pts.len() - 1] - pts[pts.len() - 2]).normalized());
    let spin = if seed % 2 == 0 { 1.0 } else { -1.0 };
    let r0 = leaf * 0.4 * grow;
    let heart = tip + vec2(-way.y, way.x) * spin * r0;
    let a0 = (tip - heart).angle();
    let curl = 14;
    pts.extend((1..=curl).map(|m| m as f32 / curl as f32).map(|f| heart + Vec2::angled(a0 + spin * f * TAU * 1.05) * r0 * (1.0 - 0.8 * f)));
    // (The ribbon: thick at its root, a soft edge to each side.)
    let m = pts.len();
    let (green, body) = (rgb(cx.look.glow[0]), holo::mix(rgb(cx.look.depth), rgb(cx.look.glow[0]), 0.34));
    let thick = |i: usize| width * (1.0 - 0.8 * (i.min(n) as f32 / n as f32)) * (1.0 - 0.45 * (i.saturating_sub(m - curl - 1)) as f32 / curl as f32) * (1.0 + 0.1 * kick);
    cx.out.net(3, m, &|a, b| {
        let i = (b * (m - 1) as f32).round() as usize;
        let (before, after) = (pts[i.saturating_sub(1)], pts[(i + 1).min(m - 1)]);
        let dir = (after - before).normalized();
        let side = a * 2.0 - 1.0;
        (mid + (pts[i] + vec2(-dir.y, dir.x) * side * thick(i) * 1.5) * u, holo::a(body, (1.0 - side.abs()).powf(0.8) * 0.8 * fade))
    });
    // (And a neon filament down its middle.)
    let line: Vec<Pos2> = pts.iter().map(|v| mid + *v * u).collect();
    cx.out.stroke(&line, false, (width * 0.35).max(1.6) * u, holo::a(holo::mix(green, Color32::WHITE, 0.3), 0.6 * fade));
    // (A leaf every fourth point, alternating sides, unfurling once the front has passed.)
    for i in (3..=k).step_by(4) {
        let born = smooth((front - i as f32) / 7.0);
        if born < 0.03 {
            continue;
        }
        let side = if (i / 4 + seed) % 2 == 0 { 1.0 } else { -1.0 };
        let tangent = (pts[i + 1] - pts[i - 1]).normalized();
        let ang = tangent.angle() + side * (1.45 - 0.7 * born) + 0.2 * (t * 1.7 + i as f32 * 0.9 + seed as f32).sin() + 0.14 * kick * side;
        let (dir, long) = (Vec2::angled(ang), leaf * (0.6 + 0.4 * rnd(seed * 97 + i, 9)) * born);
        let normal = vec2(-dir.y, dir.x);
        let wide = |f: f32| long * 0.3 * (PI * f).sin().abs().powf(0.8);
        let at = |f: f32, s: f32| mid + (pts[i] + dir * long * f + normal * wide(f) * s) * u;
        let lens: Vec<Pos2> = (0..=6).map(|q| at(q as f32 / 6.0, 1.0)).chain((1..6).rev().map(|q| at(q as f32 / 6.0, -1.0))).collect();
        let tone = holo::mix(rgb(cx.look.depth), green, 0.6 + 0.35 * rnd(seed * 31 + i, 8));
        cx.out.fill(&lens, holo::a(tone, 0.62 * fade));
        cx.out.stroke(&[at(0.0, 0.0), at(0.9, 0.0)], false, 1.2 * u, holo::a(green, 0.5 * fade));
    }
}

/// The words grow out of vines that curl in from the edges and flower. A vine runs under each
/// row from the left, its tip going with the words (it gets to a word as that word is sung) and
/// its leaves unfurling as it passes; the sung word flares white-hot and a neon flower opens on
/// the vine under it, a smaller one staying when it is past. Vines curl in at the corners, too.
pub(super) fn vines(cx: &mut Cx, phrase: usize) {
    // (It arrives over a fifth of a second, so a new line is drawn in, not switched on.)
    cx.fade *= 0.3 + 0.7 * smooth((cx.t - cx.score.phrases[phrase].from) / 0.2);
    let (score, t, mid, u, fade, half, kick) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half, cx.kick);
    let p = &score.phrases[phrase];
    let words = laid(cx, phrase, cx.face(), [(half.x * 1.6).min(1500.0), half.y * 1.15, 1.16]);
    if words.is_empty() {
        return;
    }
    let (bright, ground) = (cx.bright(), rgb(cx.look.ground));
    let [sung, past, next, bloom, glow] = [cx.look.sung, cx.look.past, cx.look.next, cx.look.mark, cx.look.glow[1]].map(rgb);
    let rows = words.iter().map(|l| l.row).max().unwrap_or(0) + 1;
    // (Vines curling in at the corners of the screen, outside where the words stand.)
    for c in 0..4usize {
        let (sx, sy) = (if c % 2 == 0 { -1.0 } else { 1.0 }, if c < 2 { -1.0 } else { 1.0 });
        let long = (half.x * 0.36).clamp(150.0, 600.0);
        let y0 = sy * half.y * (0.8 + 0.1 * rnd(phrase * 4 + c, 41));
        let path: Vec<Vec2> = (0..40).map(|k| k as f32 / 39.0).map(|s| vec2(sx * (half.x * 1.06 - long * s), y0 - sy * long * 0.1 * s + long * 0.1 * (s * TAU * 1.3 + c as f32 + phrase as f32).sin())).collect();
        vine(cx, &path, smooth((t - p.from + 0.8 + 0.12 * c as f32) / 1.5), [0.03 * long, 0.2 * long], phrase + c);
    }
    // (A vine for each row: its front is where the row has been sung to.)
    for r in 0..rows {
        let row: Vec<&Laid> = words.iter().filter(|l| l.row == r).collect();
        let (s, y) = (row[0].size, row[0].at.y);
        let right = row.iter().map(|l| l.at.x + l.text.width * l.size / 2.0).fold(f32::MIN, f32::max);
        let (x0, x1) = (-half.x * 1.08, right + 0.5 * s);
        let (first, last) = (&score.words[row[0].j], &score.words[row[row.len() - 1].j]);
        let mut keys = vec![(first.from - 1.0, x0)];
        keys.extend(row.iter().map(|l| (score.words[l.j].from, l.at.x)));
        keys.push((last.to + 0.2, x1));
        let x = match keys.iter().rposition(|k| k.0 <= t) {
            None => x0,
            Some(i) if i + 1 == keys.len() => keys[i].1,
            Some(i) => mix(keys[i].1, keys[i + 1].1, smooth((t - keys[i].0) / (keys[i + 1].0 - keys[i].0).max(0.01))),
        };
        let path: Vec<Vec2> = (0..56).map(|k| k as f32 / 55.0).map(|f| { let x = mix(x0, x1, f); vec2(x, vine_y(x, y, s, r)) }).collect();
        vine(cx, &path, (x - x0) / (x1 - x0), [(0.055 * s).clamp(6.0, 20.0), (0.42 * s).clamp(34.0, 130.0)], r);
    }
    // (The words: the ones to come as outlines, the one sung white-hot, those before it settled.)
    let mut flowers = Vec::new();
    for l in &words {
        let (w, at, size) = (&score.words[l.j], l.at, l.size);
        let since = t - w.from;
        let [up, down] = l.text.reach();
        let pop = if since < 0.0 { 1.0 } else { 1.0 + 0.12 * (1.0 - spring(since, 0.25, 0.5)) + if t < w.to { 0.04 * kick } else { 0.0 } };
        let size = size * pop;
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        if since < 0.0 {
            let line = holo::mix(next, if bright { Color32::BLACK } else { Color32::WHITE }, 0.5);
            cx.out.word(&l.text, size * u, holo::a(next, 0.35 * fade), Blur::None, &|_, _| Some(STILL), &onto);
            cx.out.outline(&l.text, size * u, holo::a(line, fade), 2.2 * u, 1.0, &onto);
            continue;
        }
        let done = smooth((t - w.to) / 0.12);
        let flash = 1.0 - smooth(since / 0.3);
        let colour = holo::mix(holo::mix(sung, if bright { Color32::BLACK } else { Color32::WHITE }, 0.75 * flash), past, done);
        if done < 1.0 && !bright {
            let round = vec2(l.text.width * size / 2.0 + 0.5 * size, (up + down) * size / 2.0 + 0.35 * size) * u;
            cx.out.haze(holo::a(glow, 0.3 * (1.0 - done) * fade), &|x| ellipse(mid + at * u, round * (0.7 + 0.6 * x), 24));
        }
        cx.out.outline(&l.text, size * u, holo::a(ground, 0.85 * fade), 0.12 * size * u, 1.0, &onto);
        cx.out.word(&l.text, size * u, holo::a(colour, fade), Blur::None, &|_, _| Some(STILL), &onto);
        flowers.push((l, done, since));
    }
    for (l, done, since) in flowers {
        let (w, c) = (&score.words[l.j], vec2(l.at.x, vine_y(l.at.x, l.at.y, l.size, l.row)));
        let r = (0.24 * l.size).clamp(10.0, 90.0) * (1.0 + 0.16 * kick * (1.0 - done)) * mix(1.0, 0.6, done);
        flower(cx, c, r, spring(since, 0.4, 0.55), rnd(l.j, 51) * TAU + 0.25 * (t * 0.8 + w.from).sin(), [holo::mix(bloom, Color32::WHITE, 0.3), Color32::WHITE], 0.45 * (1.0 - done));
    }
}

/// A frond from `base` (units) along `ang`, curving by `bend` over `len`, its leaflets in two
/// rows: they are filled in `body`, its rib drawn in `rim`.
fn frond(cx: &mut Cx, base: Vec2, [ang, bend, len]: [f32; 3], body: Color32, rim: Color32) {
    const N: usize = 13;
    let (mid, u) = (cx.mid, cx.u);
    let (step, mut at) = (len / N as f32, base);
    let mut rib = vec![mid + base * u];
    for i in 1..=N {
        let s = i as f32 / N as f32;
        let a = ang + bend * s;
        at += Vec2::angled(a) * step;
        rib.push(mid + at * u);
        if i < 2 {
            continue;
        }
        let long = len * 0.24 * (1.0 - 0.7 * s);
        for side in [-1.0f32, 1.0] {
            let dir = Vec2::angled(a + side * (1.1 - 0.4 * s));
            let normal = vec2(-dir.y, dir.x);
            cx.out.fill(&[at, at + dir * long * 0.45 + normal * long * 0.15, at + dir * long, at + dir * long * 0.45 - normal * long * 0.15].map(|v| mid + v * u), body);
        }
    }
    if rim.a() > 0 {
        cx.out.stroke(&rib, false, 2.0 * u, rim);
    }
}

/// Welcome to the Jungle's own: the screen's edges are jungle at night, fronds in two layers
/// swaying with the bass over a green and pink glow, a neon city standing in the dark at the
/// bottom, its windows going on as the song builds, its signs flickering, and eyes opening
/// in the leaves on the hits. In a long solo the skyline plays the music (each building's lit
/// floors follow its own band) and searchlights sweep the sky.
pub(super) fn jungle(cx: &mut Cx) {
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let on = |v: Vec2| mid + v * u;
    let [green, pink, _] = cx.look.glow.map(rgb);
    let (leaf, rim, ground) = (rgb(cx.look.depth), green, rgb(cx.look.ground));
    let (e, solo, low) = (energy(cx), matches!(cx.score.part(t), Part::Break { long, .. } if long > 6.0), cx.loud(0.1));
    // (The glow behind the canopy, so the fronds read as shapes against light.)
    for sx in [-1.0f32, 1.0] {
        cx.out.net(2, 3, &|a, b| (on(vec2(sx * half.x * mix(1.05, 0.5, a), mix(-half.y, half.y, b))), holo::a(holo::mix(green, pink, smooth(b * 1.3 - 0.2)), (1.0 - a) * (0.06 + 0.1 * e + 0.05 * kick))));
    }
    cx.out.net(3, 2, &|a, b| (on(vec2(mix(-half.x, half.x, a), mix(-half.y * 1.05, -half.y * 0.55, b))), holo::a(green, (1.0 - b) * (0.05 + 0.08 * e))));
    cx.out.haze(holo::a(pink, 0.12 * e + 0.1 * kick), &|x| ellipse(on(vec2(0.0, half.y)), vec2(half.x * (0.5 + 0.5 * x), 300.0 * (0.5 + 0.8 * x)) * u, 24));
    // (Searchlights from the rooftops, when the song is full.)
    let lights = ((e - 0.55) * 2.2).clamp(0.0, 1.0) * if solo { 2.0 } else { 1.0 };
    for k in 0..2 {
        let side = if k == 0 { -1.0f32 } else { 1.0 };
        let (from, a) = (vec2(side * half.x * 0.6, half.y - 40.0), -FRAC_PI_2 + 0.5 * side * (t * 0.6 + k as f32 * 2.0).sin() * if solo { 1.3 } else { 0.7 });
        let (dir, reach) = (Vec2::angled(a), half.y * 2.1);
        let normal = vec2(-dir.y, dir.x);
        cx.out.net(3, 5, &|x, y| (on(from + dir * y * reach + normal * (x * 2.0 - 1.0) * (10.0 + y * reach * 0.06)), holo::a(holo::mix(pink, Color32::WHITE, 0.3), (1.0 - (x * 2.0 - 1.0).abs()) * 0.12 * lights * (1.0 - y))));
    }
    // (Back fronds: pale, large, lit green.)
    let corners = [(-1.0f32, -1.0f32, 1.0f32), (1.0, -1.0, 1.0), (-1.0, 1.0, 0.62), (1.0, 1.0, 0.62)];
    let reach = (half.x * 0.5).clamp(300.0, 800.0);
    let fronds = |cx: &mut Cx, layer: usize, body: Color32, edge: Color32| {
        for (c, (sx, sy, scale)) in corners.iter().enumerate() {
            for (f, a) in [0.3f32, 0.75, 1.2].into_iter().enumerate() {
                let k = c * 3 + f + layer * 12;
                let sway = (0.06 + 0.05 * e) * (t * 0.9 + k as f32 * 1.3).sin() + 0.08 * low + 0.02 * layer as f32;
                let dir = vec2(-sx * (a + sway * sy).cos(), -sy * (a + sway * sy).sin());
                let len = reach * scale * (1.15 - 0.3 * layer as f32) * (1.0 - 0.15 * f as f32);
                frond(cx, vec2(sx * half.x * 1.04, sy * half.y * 1.04), [dir.y.atan2(dir.x), -sx * 0.9, len], body, edge);
            }
        }
    };
    fronds(cx, 0, holo::a(holo::mix(leaf, green, 0.35), 0.3), holo::a(rim, 0.16));
    // (The city: dark towers with a neon edge, windows going on with the song, signs.)
    let n = (half.x / 110.0).clamp(4.0, 18.0) as i32;
    let bw = half.x / n as f32;
    for i in -n..n {
        let key = (i + n) as usize;
        let x = (i as f32 + 0.5) * bw;
        let (w, h) = (bw * (0.84 + 0.2 * rnd(key, 2)), (70.0 + 250.0 * rnd(key, 1)) * (0.45 + 0.55 * (x.abs() / half.x).min(1.0)));
        let (left, top) = (x - w / 2.0, half.y - h);
        cx.out.fill(&[on(vec2(left, half.y)), on(vec2(left, top)), on(vec2(left + w, top)), on(vec2(left + w, half.y))], holo::a(holo::mix(ground, pink, 0.1), 0.94));
        cx.out.stroke(&[on(vec2(left, half.y)), on(vec2(left, top)), on(vec2(left + w, top)), on(vec2(left + w, half.y))], false, 1.5 * u, holo::a(pink, 0.55 * e));
        let (cols, rows) = (((w - 14.0) / 24.0) as usize, ((h - 16.0) / 32.0) as usize);
        let band = cx.loud((x.abs() / half.x).min(1.0) * 0.8 + 0.05);
        for r in 0..rows {
            for c in 0..cols {
                let id = key * 4096 + r * 64 + c;
                let phase = (t * (0.06 + 0.2 * rnd(id, 4)) + rnd(id, 5) * 7.0) as usize;
                let by_music = solo && (r as f32 + 0.5) / (rows as f32) < band * 1.3;
                if !by_music && rnd(id, 20 + (phase % 997) as u32) > 0.1 + 0.4 * e {
                    continue;
                }
                let tone = [green, pink, holo::mix(pink, Color32::WHITE, 0.6)][(rnd(id, 7) * 3.0) as usize % 3];
                let (wx, wy) = (left + 8.0 + c as f32 * 24.0, top + 10.0 + r as f32 * 32.0);
                cx.out.net(2, 2, &|a, b| (on(vec2(wx + a * 12.0, wy + b * 17.0)), holo::a(tone, if by_music { 0.85 } else { 0.5 + 0.2 * kick })));
            }
        }
        // (A sign down the side of every fifth tower: it flickers, the faster the more is lit.)
        if key % 5 == 2 {
            let flick = 0.5 + 0.5 * (smooth((t * (2.0 + 3.0 * e + 4.0 * solo as u8 as f32) + key as f32 * 1.7).sin() * 3.0 + 0.5));
            let (a, b) = (on(vec2(left + w + 5.0, top + 12.0)), on(vec2(left + w + 5.0, top + h * 0.75)));
            cx.out.haze(holo::a(pink, 0.2 * flick * e), &|f| ellipse(a.lerp(b, 0.5), vec2(26.0 * (0.5 + f * 2.0), h * 0.4 * (0.9 + f * 0.6)) * u, 14));
            cx.out.stroke(&[a, b], false, 4.0 * u, holo::a(holo::mix(pink, Color32::WHITE, 0.4), 0.9 * flick));
        }
    }
    // (Eyes in the leaves: they open now and then, and some open on a hit.)
    for k in 0..7usize {
        let side = if k % 2 == 0 { -1.0 } else { 1.0 };
        let c = vec2(side * half.x * (0.74 + 0.22 * rnd(k, 31)), half.y * (rnd(k, 32) * 1.5 - 0.85));
        let ph = (t * 0.17 + rnd(k, 33) * 9.0).fract();
        let blink = smooth(ph / 0.03) * smooth((0.14 + 0.06 * solo as u8 as f32 - ph) / 0.03);
        let hit = smooth((kick - 0.5) / 0.3) * f32::from(rnd(k + (t * 2.05) as usize * 13, 34) < if solo { 0.7 } else { 0.35 });
        let open = blink.max(hit);
        if open < 0.05 {
            continue;
        }
        let tone = if rnd(k, 35) < 0.5 { pink } else { rim };
        cx.out.haze(holo::a(tone, 0.32 * open), &|x| ellipse(on(c), vec2(70.0, 30.0) * (0.3 + 0.7 * x) * u, 16));
        for eye in [-1.0f32, 1.0] {
            let at = c + vec2(eye * 26.0, eye * -4.0 * side);
            cx.out.fill(&ellipse(on(at), vec2(16.0, 6.5 * open) * u, 12), holo::a(holo::mix(tone, Color32::WHITE, 0.55), open));
        }
    }
    // (Front fronds: dark, near, edged by the glow behind them.)
    fronds(cx, 1, holo::a(holo::mix(ground, leaf, 0.12), 0.94), holo::a(rim, 0.34));
}
