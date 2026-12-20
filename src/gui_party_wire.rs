//! Money for Nothing's own show (`party_shows`): its style and what stands behind it.

use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::PI;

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
    let (cyan, white, green) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.mark));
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
            let (hot, base) = if j == sung { (true, cyan) } else { (false, holo::mix(Color32::BLACK, white, 0.88)) };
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
                if since < 0.0 {
                    // (A word to come is filled faintly, so it reads as well as it is drawn.)
                    cx.out.word(&own, size * u, holo::a(blue, 0.3 * alpha), Blur::None, &|l, _| (l.i == k).then_some(Pose { wide: cos, by: vec2(DEPTH * sin, -OBLIQUE * DEPTH), ..STILL }), &|v| Some(mid + (at + v * size) * u));
                }
                if wire > 0.0 {
                    let colour = if hot { ember } else { blue };
                    let (front, back, edge) = (alpha * if hot { 0.95 } else { 0.9 }, alpha * (1.0 - 0.85 * solid) * 0.55, alpha * (1.0 - 0.9 * solid) * 0.5);
                    let width = (if hot { 2.8 } else { 2.4 }) * u;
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
            // (The rendering line itself: a bright rule up the word, green, with a glow.)
            if j == sung && since > 0.2 && since < 0.78 {
                let [up, down] = own.reach();
                let x = at.x + (mix(-width / 2.0, width / 2.0, smooth((since - 0.2) / 0.55)) + 0.0) * size;
                let (top, low) = (mid + vec2(x, at.y - (up + 0.12) * size) * u, mid + vec2(x, at.y + (down + 0.12) * size) * u);
                let k = (1.0 - ((since - 0.5) / 0.28).abs().min(1.0)) * fade;
                cx.out.haze(holo::a(green, 0.35 * k), &|s| vec![top + vec2(-8.0, 0.0) * u * (1.0 + 3.0 * s), top + vec2(8.0, 0.0) * u * (1.0 + 3.0 * s), low + vec2(8.0, 0.0) * u * (1.0 + 3.0 * s), low + vec2(-8.0, 0.0) * u * (1.0 + 3.0 * s)]);
                cx.out.stroke(&[top, low], false, 2.2 * u, holo::a(Color32::WHITE, 0.9 * k));
            }
        }
    }
}

/// Where the song is in its three parts for the grid: how lively it is, and how far into a long
/// instrumental break it is (0-1).
fn pulse(cx: &Cx) -> (f32, f32) {
    // (Averaged over about three seconds, so a new part brings a rise, never a jump.)
    (0..9).map(|k| pulse_at(cx, cx.t + (k as f32 - 4.0) * 0.4)).fold((0.0, 0.0), |s, (a, b)| (s.0 + a / 9.0, s.1 + b / 9.0))
}

/// The grid's liveliness at `t` before it is smoothed.
fn pulse_at(cx: &Cx, t: f32) -> (f32, f32) {
    match cx.score.part(t) {
        Part::Intro { left } => (0.4 + 0.4 * smooth(1.0 - left / 40.0), 0.0),
        Part::Verse => (0.65, 0.0),
        Part::Chorus => (1.0, 0.0),
        Part::Break { long, into } if long > 6.0 => (1.0, smooth(into / 2.0) * smooth((long - into) / 2.0)),
        Part::Break { .. } => (0.8, 0.0),
        Part::Outro { since } => ((1.0 - since / 10.0).clamp(0.2, 1.0) * 0.5, 0.0),
    }
}

/// A wireframe floor of early computer pictures running at Sir, a wireframe globe turning slowly
/// on its horizon, flat-shaded boxes riding in on the floor's sides. The floor keeps going through
/// a long intro; in the choruses all brightens; in a long break the floor rises slowly into a
/// rolling landscape.
pub(super) fn grid(cx: &mut Cx) {
    let (t, u, half, mid) = (cx.t, cx.u, cx.half, cx.mid);
    let [cyan, white, green] = cx.look.glow.map(rgb);
    let (lively, solo) = pulse(cx);
    let horizon = -0.12 * half.y;
    let on = |x: f32, y: f32, z: f32| mid + (vec2(0.0, horizon) + vec2(x, y) * 300.0 / z) * u;
    // (How far the floor has run: very slowly at first, quickening over the first minute.)
    let run = 0.3 * (0.5 * t + t + 45.0 * ((-t / 45.0).exp() - 1.0));
    // (The globe: latitudes and meridians of thin wire, turning slowly on the horizon.)
    let (c, r) = (mid + vec2(0.0, horizon - 0.34 * half.y) * u, 0.3 * half.y * u);
    let wire = holo::a(cyan, (0.16 + 0.16 * lively) * smooth(t / 4.0));
    for lat in -3..=3 {
        let a = lat as f32 * 0.38;
        cx.out.stroke(&ellipse(c + vec2(0.0, r * a.sin()), vec2(r * a.cos(), r * a.cos() * 0.16), 40), true, 1.2 * u, wire);
    }
    for m in 0..6 {
        let turn = t * 0.12 + m as f32 * PI / 6.0;
        cx.out.stroke(&ellipse(c, vec2(r * turn.cos().abs(), r), 40), true, 1.2 * u, wire);
    }
    cx.out.stroke(&ellipse(c, vec2(r, r), 48), true, 1.8 * u, holo::a(white, 0.4 * lively));
    // (The floor's glow where it meets the wall.)
    cx.out.haze(holo::a(cyan, (0.1 + 0.1 * lively) * smooth(t / 3.0)), &|s| ellipse(mid + vec2(0.0, horizon) * u, vec2(half.x * (0.5 + 0.7 * s), 70.0 * (0.3 + s)) * u, 24));
    // (The floor: lines running away, and lines running across that come at Sir, every fourth
    // brighter; in a long break they roll like hills.)
    let (near, far, reach, n) = (0.55f32, 36.0f32, 14, 36);
        let hill = |x: f32, z: f32| {
        -2.2 * solo * (0.5 + 0.5 * (x * 0.25 + 0.2 * z + t * 0.2).sin())
    };
    let seen = 0.4 + 0.6 * smooth(t / 4.0);
    let tint = |hot: bool, a: f32| holo::a(if hot { green } else { cyan }, a * seen);
    let across = |cx: &mut Cx, x0: f32, x1: f32, z: f32, width: f32, colour: Color32| {
        let pts: Vec<Pos2> = if solo > 0.01 { (0..=28).map(|i| { let x = mix(x0, x1, i as f32 / 28.0); on(x, 1.0 + hill(x, z), z) }).collect() } else { vec![on(x0, 1.0, z), on(x1, 1.0, z)] };
        cx.out.stroke(&pts, false, width * u, colour);
    };
    for k in 0..n {
        let m = (k as f32 + run).rem_euclid(n as f32);
        let z = far - m * (far - near) / n as f32;
        let hot = k % 4 == 0;
        let a = smooth((far - z) / 16.0) * smooth((z - near) / 0.5) * (0.6 + 0.2 * lively) * (0.45 + 0.55 * smooth((300.0 / z - 90.0) / 230.0));
        if hot {
            across(cx, -reach as f32, reach as f32, z, 5.0, tint(true, a * 0.18));
        }
        across(cx, -reach as f32, reach as f32, z, if hot { 1.8 } else { 1.2 }, tint(hot, a * if hot { 1.2 } else { 0.8 }));
    }
    for i in -reach..=reach {
        let x = i as f32;
        let hot = i % 4 == 0;
        let a = (1.0 - x.abs() / (reach as f32 + 2.0)) * (0.6 + 0.2 * lively);
        // (Dimmer where the words stand, bright again near the bottom of the picture.)
        for (z0, z1, dim) in [(far, 1.5, 0.45), (1.5, near, 1.0)] {
            let pts: Vec<Pos2> = if solo > 0.01 { (0..=16).map(|s| { let z = mix(z0, z1, s as f32 / 16.0); on(x, 1.0 + hill(x, z), z) }).collect() } else { vec![on(x, 1.0, z0), on(x, 1.0, z1)] };
            if hot {
                cx.out.stroke(&pts, false, 5.0 * u, tint(true, a * 0.18 * dim));
            }
            cx.out.stroke(&pts, false, if hot { 1.8 } else { 1.2 } * u, tint(hot, a * dim * if hot { 1.2 } else { 0.8 }));
        }
    }
    // (Flat-shaded boxes stand far off at the horizon along the floor's sides, three shades each.)
    let mut boxes: Vec<(f32, usize, f32)> = (0..10).map(|k| ((rnd(k, 2) * n as f32 + run).rem_euclid(n as f32), k, if k % 2 == 0 { -1.0 } else { 1.0 })).map(|(m, k, side)| (far - m * (far - near) / n as f32, k, side)).collect();
    boxes.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (z, k, side) in boxes {
        let (size, tall) = (0.9 + 0.8 * rnd(k, 3), 0.8 + 1.4 * rnd(k, 5));
        let x = side * (3.4 + 6.0 * rnd(k, 1));
        // (Only far away, small at the horizon, fading in out of the dark and out again before they
        // grow large enough to cross the words; the song's life says how many are in view.)
        let a = smooth((far - z) / 8.0) * smooth((z - 17.0) / 5.0) * seen * smooth(4.0 + 6.0 * lively - k as f32);
        if a < 0.01 {
            continue;
        }
        let base = [cyan, white, green][k % 3];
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
