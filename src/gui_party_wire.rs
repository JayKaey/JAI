//! Money for Nothing's own show (`party_shows`): its style and what stands behind it.

use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::TAU;

/// How deep a letter's solid is, half of it (ems), and how far the picture leans it up (an
/// oblique view, as the first computer pictures drew solids).
const DEPTH: f32 = 0.15;
const OBLIQUE: f32 = 0.3;

/// A letter turned about its own upright by `turn`: where a point of its outline (ems of the
/// word) at depth `z` (ems, towards the eye) is seen.
fn turned(centre: Vec2, [sin, cos]: [f32; 2], v: Vec2, z: f32) -> Vec2 {
    vec2(centre.x + (v.x - centre.x) * cos + z * sin, v.y - OBLIQUE * z)
}

/// Light on a flat face whose outward direction (in the letter's plane) is `n`, the letter
/// turned by `[sin, cos]`: dark away from the light, bright towards it, 0.25-1.
fn lit(n: Vec2, [sin, cos]: [f32; 2]) -> f32 {
    let (x, z) = (n.x * cos, -n.x * sin);
    (0.25 + 0.75 * (x * -0.45 + n.y * -0.5 + z * 0.74).max(0.0)).min(1.0)
}

/// Words built as the first computer pictures built solids: each letter a wireframe, its front,
/// its back and the edges between them, that turns into place as the word is sung while a
/// bright line of the picture's rendering runs across the word and fills the solid in flat
/// shades. Words already sung stand as shaded solids that turn slowly, those to come as dim
/// wireframes.
pub(super) fn polygon(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let (face, sung) = (cx.face(), cx.own(phrase, 0).start);
    let (cyan, pink, gold) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.mark));
    // (On a light ground the wire is drawn dark: white-hot would vanish there.)
    let (blue, ember) = if cx.bright() { (holo::mix(cyan, Color32::BLACK, 0.3), holo::mix(cyan, Color32::BLACK, 0.5)) } else { (holo::mix(rgb(cx.look.next), cyan, 0.5), holo::mix(cyan, Color32::WHITE, 0.55)) };
    let said: Vec<String> = score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let rows = block(face, &words, (half.x * 1.55).min(1380.0), (half.y * 1.2).min(900.0), 1.3);
    for (range, size, dy) in rows {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let (j, w) = (p.first + i, &score.words[p.first + i]);
            let own = text(face, words[i]);
            let at = vec2((text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size, dy);
            let since = t - w.from;
            let alpha = smooth((t - p.from + 0.2) / 0.3) * fade;
            let (hot, base) = if j == sung { (true, cyan) } else { (false, holo::mix(Color32::BLACK, pink, 0.88)) };
            let width = own.width.max(0.3);
            for (k, (shape, org)) in own.letters.iter().enumerate() {
                let c = *org + shape.mid;
                // (It spins in from side-on, each letter a beat after the one before, and
                // overshoots a little; then it rocks slowly.)
                let rest = 0.55 * (t * 0.7 + j as f32 * 1.3 + 0.4 * k as f32).sin();
                let angle = if since < 0.0 { 0.5 * (t * 0.9 + j as f32 * 0.7 + 0.3 * k as f32).sin() + 0.25 } else { rest - 2.6 * (1.0 - spring(since - 0.05 * k as f32, 0.7, 0.55)) };
                let (sin, cos) = angle.sin_cos();
                let turn = [sin, cos];
                // (The rendering line passes over the word a moment after it is sung: left of
                // it solid, right of it still wire.)
                let across = (c.x + width / 2.0) / width;
                let sweep = if since < 0.0 { 0.0 } else if j == sung { smooth((since - 0.2) / 0.55) } else { 1.0 };
                let solid = smooth((sweep * 1.25 - across) / 0.25);
                let to = |v: Vec2, z: f32| mid + (at + turned(c, [sin, cos], v, z) * size) * u;
                let loops = {
                    let cut = shape.cut(0.006);
                    let mut start = 0;
                    cut.ends.iter().map(|end| { let l: Vec<Vec2> = cut.points[start..*end].iter().map(|q| *org + *q).collect(); start = *end; l }).collect::<Vec<_>>()
                };
                if solid > 0.02 {
                    // (The sides that face the eye, the farthest first, each in one flat shade.)
                    let mut sides: Vec<(f32, [Pos2; 4], Color32)> = Vec::new();
                    for line in &loops {
                        if line.len() < 3 {
                            continue;
                        }
                        let along = (line[1] - line[0]).normalized();
                        let out = if shape.holds((line[0] + line[1]) / 2.0 - *org + vec2(along.y, -along.x) * 0.012) { -1.0 } else { 1.0 };
                        for e in 0..line.len() {
                            let (a, b) = (line[e], line[(e + 1) % line.len()]);
                            let n = (b - a).normalized();
                            let n = vec2(n.y, -n.x) * out;
                            if -n.x * sin <= 0.0 {
                                continue;
                            }
                            let shade = lit(n, turn);
                            let colour = holo::mix(Color32::BLACK, base, shade);
                            sides.push((-((a.x + b.x) / 2.0 - c.x) * sin, [to(a, DEPTH), to(b, DEPTH), to(b, -DEPTH), to(a, -DEPTH)], colour));
                        }
                    }
                    sides.sort_by(|a, b| a.0.total_cmp(&b.0));
                    for (_, quad, colour) in &sides {
                        cx.out.fill(quad, holo::a(*colour, solid * alpha));
                    }
                    // (The cap that faces the eye, as bright as it faces it.)
                    let z = if cos >= 0.0 { DEPTH } else { -DEPTH };
                    let cap = holo::mix(Color32::BLACK, if hot { holo::mix(base, Color32::WHITE, 0.25) } else { base }, 0.62 + 0.38 * cos.abs());
                    cx.out.word(&own, size * u, holo::a(cap, solid * alpha), Blur::None, &|l, _| (l.i == k).then_some(Pose { wide: cos, by: vec2(z * sin, -OBLIQUE * z), ..STILL }), &|v| Some(mid + (at + v * size) * u));
                }
                // (The wire: front and back with the edges between; the sung word's is white-hot
                // and thin, a filled solid's back edges hardly show.)
                let wire = if hot || since < 0.0 { 1.0 } else { 0.0 };
                if wire > 0.0 {
                    let colour = if hot { ember } else { blue };
                    let (front, back, edge) = (alpha * if hot { 0.95 } else { 0.9 }, alpha * (1.0 - 0.85 * solid) * 0.55, alpha * (1.0 - 0.9 * solid) * 0.5);
                    let width = (if hot { 2.0 } else { 1.6 }) * u;
                    for line in &loops {
                        let near: Vec<Pos2> = line.iter().map(|q| to(*q, DEPTH)).collect();
                        let far: Vec<Pos2> = line.iter().map(|q| to(*q, -DEPTH)).collect();
                        cx.out.stroke(&near, true, width, holo::a(colour, front));
                        if hot || since < 0.0 {
                            cx.out.stroke(&far, true, width * 0.8, holo::a(colour, back));
                            for (a, b) in near.iter().zip(&far).step_by(2) {
                                cx.out.stroke(&[*a, *b], false, width * 0.7, holo::a(colour, edge));
                            }
                        }
                    }
                }
            }
            // (The rendering line itself: a bright rule up the word, gold, with a glow.)
            if j == sung && since > 0.2 && since < 0.78 {
                let [up, down] = own.reach();
                let x = at.x + (mix(-width / 2.0, width / 2.0, smooth((since - 0.2) / 0.55)) + 0.0) * size;
                let (top, low) = (mid + vec2(x, at.y - (up + 0.12) * size) * u, mid + vec2(x, at.y + (down + 0.12) * size) * u);
                let k = (1.0 - ((since - 0.5) / 0.28).abs().min(1.0)) * fade;
                cx.out.haze(holo::a(gold, 0.35 * k), &|s| vec![top + vec2(-8.0, 0.0) * u * (1.0 + 3.0 * s), top + vec2(8.0, 0.0) * u * (1.0 + 3.0 * s), low + vec2(8.0, 0.0) * u * (1.0 + 3.0 * s), low + vec2(-8.0, 0.0) * u * (1.0 + 3.0 * s)]);
                cx.out.stroke(&[top, low], false, 2.2 * u, holo::a(Color32::WHITE, 0.9 * k));
            }
        }
    }
}

/// Where the song is in its three parts for the grid: how lively it is, and how far into a long
/// instrumental break it is (0-1).
fn pulse(cx: &Cx) -> (f32, f32) {
    match cx.score.part(cx.t) {
        Part::Intro { left } => (0.4 + 0.4 * smooth(1.0 - left / 40.0), 0.0),
        Part::Verse => (0.65, 0.0),
        Part::Chorus => (1.0, 0.0),
        Part::Break { long, into } if long > 6.0 => (1.0, smooth(into / 2.0) * smooth((long - into) / 2.0)),
        Part::Break { .. } => (0.8, 0.0),
        Part::Outro { since } => ((1.0 - since / 10.0).clamp(0.2, 1.0) * 0.5, 0.0),
    }
}

/// One television in the wall: its dark frame, its glass, and what the glass shows (`k`
/// chooses: bars of the music, a turning wire solid, a scan, a trace), a line when it switches on.
fn television(cx: &mut Cx, k: usize, [x0, y0, x1, y1]: [f32; 4], on: f32, strength: f32, colour: Color32) {
    let (mid, u, t) = (cx.mid, cx.u, cx.t);
    let p = |x: f32, y: f32| mid + vec2(x, y) * u;
    let frame = [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)];
    cx.out.fill(&frame, holo::a(holo::mix(Color32::BLACK, rgb(cx.look.next), 0.35), 0.95));
    cx.out.stroke(&frame, true, 1.4 * u, holo::a(rgb(cx.look.depth), 0.7 * strength.max(0.3)));
    let (inx, iny) = ((x1 - x0) * 0.1, (y1 - y0) * 0.12);
    let (gx0, gx1, c) = (x0 + inx, x1 - inx, (y0 + y1) / 2.0);
    let rise = smooth(on) * ((y1 - y0) / 2.0 - iny);
    let (gy0, gy1) = (c - rise.max(1.0), c + rise.max(1.0));
    let (w, h) = (gx1 - gx0, gy1 - gy0);
    let a = strength * smooth(on * 3.0);
    let flicker = 0.85 + 0.15 * (t * (11.0 + 7.0 * rnd(k, 4)) + k as f32).sin();
    let a = a * flicker;
    cx.out.fill(&[p(gx0, gy0), p(gx1, gy0), p(gx1, gy1), p(gx0, gy1)], holo::a(colour, 0.08 * a));
    cx.out.haze(holo::a(colour, 0.14 * a), &|s| ellipse(p((gx0 + gx1) / 2.0, c), vec2(w, h + 8.0) * u * (0.5 + 0.35 * s), 10));
    match k % 4 {
        0 => {
            for b in 0..7 {
                let v = cx.loud((b as f32 + (k % 5) as f32) / 11.0).min(1.0) * 0.9;
                let (bx, bw) = (gx0 + w * (b as f32 + 0.15) / 7.0, w * 0.7 / 7.0);
                cx.out.fill(&[p(bx, gy1), p(bx + bw, gy1), p(bx + bw, gy1 - h * v), p(bx, gy1 - h * v)], holo::a(colour, 0.75 * a));
            }
        }
        1 => {
            // (A wire cube turning.)
            let (s1, c1) = (t * (0.6 + 0.5 * rnd(k, 5)) + k as f32).sin_cos();
            let (s2, c2) = (0.5f32).sin_cos();
            let corner = |i: usize| {
                let (x, y, z) = (if i & 1 == 0 { -1.0f32 } else { 1.0 }, if i & 2 == 0 { -1.0f32 } else { 1.0 }, if i & 4 == 0 { -1.0f32 } else { 1.0 });
                let (x, z) = (x * c1 + z * s1, -x * s1 + z * c1);
                let (y, z) = (y * c2 - z * s2, y * s2 + z * c2);
                let near = 1.0 / (1.0 - z * 0.12);
                p((gx0 + gx1) / 2.0 + x * near * h * 0.26, c + y * near * h * 0.26)
            };
            for (i, j) in (0..8).flat_map(|i| [(i, i ^ 1), (i, i ^ 2), (i, i ^ 4)]).filter(|(i, j)| i < j) {
                cx.out.stroke(&[corner(i), corner(j)], false, 1.4 * u, holo::a(colour, 0.9 * a));
            }
        }
        2 => {
            // (A bar sweeping down it over fine rows.)
            for r in 0..5 {
                let y = gy0 + h * (r as f32 + 0.5) / 5.0;
                cx.out.stroke(&[p(gx0, y), p(gx1, y)], false, 1.0 * u, holo::a(colour, 0.3 * a));
            }
            let y = gy0 + h * (t * (0.35 + 0.3 * rnd(k, 6)) + rnd(k, 7)).fract();
            cx.out.fill(&[p(gx0, y), p(gx1, y), p(gx1, y + h * 0.14), p(gx0, y + h * 0.14)], holo::a(colour, 0.5 * a));
        }
        _ => {
            // (A trace that swings with the music.)
            let (rate, amp) = (1.5 + 2.0 * rnd(k, 8), 0.12 + 0.34 * cx.loud(rnd(k, 9)));
            let line: Vec<Pos2> = (0..20).map(|i| { let x = i as f32 / 19.0; p(gx0 + w * x, c + h * amp * (x * TAU * rate + t * (2.0 + 2.0 * rnd(k, 3))).sin()) }).collect();
            cx.out.stroke(&line, false, 1.6 * u, holo::a(colour, 0.95 * a));
        }
    }
}

/// A wireframe floor of early computer pictures running at Sir, a wall of screens at its far end
/// that switch on one after another and play the music, flat-shaded boxes riding in on the
/// floor's sides. The floor and the wall keep going through a long intro; in the choruses all
/// brightens and flashes with the kick; in a long break the floor rises into a landscape of the
/// music's bands.
pub(super) fn grid(cx: &mut Cx) {
    let (t, u, half, kick, mid) = (cx.t, cx.u, cx.half, cx.kick, cx.mid);
    let [cyan, pink, gold] = cx.look.glow.map(rgb);
    let (lively, solo) = pulse(cx);
    let horizon = -0.12 * half.y;
    let on = |x: f32, y: f32, z: f32| mid + (vec2(0.0, horizon) + vec2(x, y) * 300.0 / z) * u;
    // (How far the floor has run: slowly at first, quickening over the first minute.)
    let run = 0.5 * t + t + 45.0 * ((-t / 45.0).exp() - 1.0);
    // (The wall of screens: three rows from the top of the picture to the horizon.)
    let rows = 3;
    let high = (half.y + horizon) / rows as f32;
    let cols = ((2.0 * half.x) / (high * 1.3)).ceil().max(2.0) as usize;
    let wide = 2.0 * half.x / cols as f32;
    for r in 0..rows {
        for c in 0..cols {
            let k = r * cols + c;
            let x = -half.x + c as f32 * wide;
            let y = -half.y + r as f32 * high;
            // (Each switches on in turn during the first half minute, and goes on playing.)
            let came = smooth((t - rnd(k, 9) * 26.0) / 1.2);
            let away = ((x + wide / 2.0) / half.x).abs();
            let strength = (0.35 + 0.55 * lively) * (0.45 + 0.55 * smooth(away * 1.4)) * (1.0 - 0.4 * r as f32 / (rows - 1) as f32) * (1.0 + 0.2 * kick);
            let colour = [cyan, pink, gold][(k * 7 / 3 + r) % 3];
            television(cx, k, [x + 3.0, y + 3.0, x + wide - 3.0, y + high - 3.0], came, strength.min(1.0), colour);
        }
    }
    // (The floor's glow where it meets the wall.)
    cx.out.haze(holo::a(cyan, (0.1 + 0.1 * lively + 0.1 * kick) * smooth(t / 3.0)), &|s| ellipse(mid + vec2(0.0, horizon) * u, vec2(half.x * (0.5 + 0.7 * s), 70.0 * (0.3 + s)) * u, 24));
    // (The floor: lines running away, and lines running across that come at Sir, every fourth
    // brighter; in a long break each stands as high as its band is loud.)
    let (near, far, reach, n) = (0.55f32, 36.0f32, 14, 36);
    let level: Vec<f32> = (0..=24).map(|i| cx.loud(i as f32 / 24.0)).collect();
    let hill = |x: f32, z: f32| {
        let q = ((x.abs() / 15.0 * 0.8 + 0.05 * z + t * 0.06) % 1.0).abs() * 24.0;
        -2.2 * solo * mix(level[q as usize], level[(q as usize + 1).min(24)], q.fract())
    };
    let seen = 0.4 + 0.6 * smooth(t / 4.0);
    let tint = |hot: bool, a: f32| holo::a(if hot { pink } else { cyan }, a * seen);
    let across = |cx: &mut Cx, x0: f32, x1: f32, z: f32, width: f32, colour: Color32| {
        let pts: Vec<Pos2> = if solo > 0.01 { (0..=28).map(|i| { let x = mix(x0, x1, i as f32 / 28.0); on(x, 1.0 + hill(x, z), z) }).collect() } else { vec![on(x0, 1.0, z), on(x1, 1.0, z)] };
        cx.out.stroke(&pts, false, width * u, colour);
    };
    for k in 0..n {
        let m = (k as f32 + run).rem_euclid(n as f32);
        let z = far - m * (far - near) / n as f32;
        let hot = k % 4 == 0;
        let a = smooth((far - z) / 16.0) * smooth((z - near) / 0.5) * (0.5 + 0.2 * lively + 0.3 * kick) * (0.45 + 0.55 * smooth((300.0 / z - 90.0) / 230.0));
        if hot {
            across(cx, -reach as f32, reach as f32, z, 5.0, tint(true, a * 0.18));
        }
        across(cx, -reach as f32, reach as f32, z, if hot { 1.8 } else { 1.2 }, tint(hot, a * if hot { 1.2 } else { 0.8 }));
    }
    for i in -reach..=reach {
        let x = i as f32;
        let hot = i % 4 == 0;
        let a = (1.0 - x.abs() / (reach as f32 + 2.0)) * (0.5 + 0.2 * lively + 0.3 * kick);
        // (Dimmer where the words stand, bright again near the bottom of the picture.)
        for (z0, z1, dim) in [(far, 1.5, 0.45), (1.5, near, 1.0)] {
            let pts: Vec<Pos2> = if solo > 0.01 { (0..=16).map(|s| { let z = mix(z0, z1, s as f32 / 16.0); on(x, 1.0 + hill(x, z), z) }).collect() } else { vec![on(x, 1.0, z0), on(x, 1.0, z1)] };
            if hot {
                cx.out.stroke(&pts, false, 5.0 * u, tint(true, a * 0.18 * dim));
            }
            cx.out.stroke(&pts, false, if hot { 1.8 } else { 1.2 } * u, tint(hot, a * dim * if hot { 1.2 } else { 0.8 }));
        }
    }
    // (Flat-shaded boxes ride in from the horizon along the floor's sides, three shades each.)
    let count = (4.0 + 6.0 * lively) as usize;
    let mut boxes: Vec<(f32, usize, f32)> = (0..count).map(|k| ((rnd(k, 2) * n as f32 + run).rem_euclid(n as f32), k, if k % 2 == 0 { -1.0 } else { 1.0 })).map(|(m, k, side)| (far - m * (far - near) / n as f32, k, side)).collect();
    boxes.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (z, k, side) in boxes {
        let (size, tall) = (0.9 + 0.8 * rnd(k, 3), 0.8 + 1.4 * rnd(k, 5));
        let x = side * (3.4 + 6.0 * rnd(k, 1));
        let a = smooth((far - z) / 10.0) * smooth((z - 1.0) / 1.2) * seen;
        if a < 0.01 {
            continue;
        }
        let base = [cyan, pink, gold][k % 3];
        let (inner, outer) = (x - side * size / 2.0, x + side * size / 2.0);
        let p = |x: f32, y: f32, z: f32| on(x, y, z);
        let top = [p(inner, 1.0 - tall, z), p(outer, 1.0 - tall, z), p(outer, 1.0 - tall, z + size), p(inner, 1.0 - tall, z + size)];
        let front = [p(inner, 1.0 - tall, z), p(outer, 1.0 - tall, z), p(outer, 1.0, z), p(inner, 1.0, z)];
        let flank = [p(inner, 1.0 - tall, z), p(inner, 1.0 - tall, z + size), p(inner, 1.0, z + size), p(inner, 1.0, z)];
        for (quad, shade) in [(flank, 0.28), (top, 0.8), (front, 0.5)] {
            cx.out.fill(&quad, holo::a(holo::mix(Color32::BLACK, base, shade), 0.9 * a));
            cx.out.stroke(&quad, true, 1.3 * u, holo::a(holo::mix(base, Color32::WHITE, 0.3), 0.8 * a));
        }
    }
}
