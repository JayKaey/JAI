//! Virtual Insanity's own show (`party_shows`): its style and what stands behind it.

use super::backdrops::ellipse;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::TAU;

/// How fast the dancers sway (turns a second): slow, by the clock.
const SWAY: f32 = 0.12;

/// The words keep their place while the floor slides away under them: they glide and lean like a
/// dancer on a moving floor, one phase behind the next, each with a soft grey shadow on the
/// floor below. The word being sung is the darkest.
pub(super) fn floor(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let (face, sung) = (cx.face(), cx.own(phrase, 0).start);
    let (ink, past) = (rgb(cx.look.sung), rgb(cx.look.past));
    let said: Vec<&str> = score.words[p.first..p.first + p.n].iter().map(|w| w.text.as_str()).collect();
    let rows = block(face, &said, (half.x * 1.5).min(1300.0), (half.y * 1.2).min(900.0), 1.22);
    let beat = t * TAU * SWAY;
    for (r, (range, size, dy)) in rows.into_iter().enumerate() {
        let full = text(face, &said[range.clone()].join(" ")).width;
        for i in range.clone() {
            let (j, w) = (p.first + i, &score.words[p.first + i]);
            let own = text(face, said[i]);
            let x = (text(face, &said[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            // (The floor carries each word in as the line begins, fading in over 0.4 s while it
            // glides a short way, a row from one side, the next from the other, then lets it
            // ride a little to and fro.)
            let come = smooth((t - p.from - 0.05 * r as f32 - 0.012 * i as f32) / 0.4);
            let side = if r % 2 == 0 { -1.0 } else { 1.0 };
            let at = vec2(x + side * (1.0 - come) * 70.0 + 16.0 * (t * 0.62 + 0.9 * r as f32 + 0.3 * i as f32).sin(), dy);
            let alpha = come * fade;
            let since = t - w.from;
            let now = j == sung && since >= 0.0;
            let colour = if since < 0.0 { holo::mix(past, rgb(cx.look.ground), 0.15) } else if now { ink } else { past };
            let [up, down] = own.reach();
            let drift = (come - 1.0) * side * 0.6;
            let lean = |l: Letter| 0.1 * (beat * 0.5 - 0.45 * l.i as f32 + 1.3 * r as f32).sin() + drift + if now { 0.08 } else { 0.0 };
            // (Its shadow lies flat on the floor below, flat and soft.)
            let flat = 0.24;
            let base = at.y + (down + 0.16) * size + up * flat * size;
            let tone = Color32::from_gray(70);
            let shadow = holo::a(tone, (if now { 0.3 } else { 0.17 }) * alpha);
            cx.out.word(&own, size * u, shadow, Blur::Few, &|l, _| Some(Pose { lean: lean(l) * 1.4 - 0.6, ..STILL }), &|v| Some(mid + vec2(at.x + v.x * size, base + v.y * flat * size) * u));
            let bob = |l: Letter| -0.03 * (0.5 + 0.5 * (beat - 0.45 * l.i as f32).sin());
            cx.out.word(&own, size * u, holo::a(colour, alpha), Blur::None, &|l, _| Some(Pose { lean: lean(l), by: vec2(0.0, bob(l)), ..STILL }), &|v| Some(mid + (at + v * size) * u));
        }
    }
}

/// A point of the room (right, down, away) on the screen: the room's far end stands a little
/// above the middle.
fn at(cx: &Cx, [x, y, z]: [f32; 3]) -> Pos2 {
    cx.mid + (vec2(0.0, -0.1 * cx.half.y) + vec2(x, y) * 330.0 / z) * cx.u
}

/// A shape of the room's floor, `size` large, standing at `x` right and `z` away, far to near.
fn solid(cx: &mut Cx, k: usize, x: f32, z: f32, size: f32, fade: f32) {
    let (ink, red) = (rgb(cx.look.sung), rgb(cx.look.mark));
    let u = cx.u;
    // (Its shadow on the floor, the light a little above and before it.)
    let foot = at(cx, [x + size * 0.35, 1.0, z + size * 0.3]);
    let reach = size * 330.0 / z * u;
    cx.out.haze(holo::a(Color32::from_gray(60), 0.26 * fade), &|s| ellipse(foot, vec2(1.15, 0.28) * reach * (0.55 + 0.7 * s), 20));
    let edge = holo::a(ink, 0.5 * fade);
    if k % 3 == 1 {
        // (A cube: its top, its front, the side that faces the room's middle.)
        let (a, b) = (x - size / 2.0, x + size / 2.0);
        let p = |x: f32, y: f32, z: f32| at(cx, [x, y, z]);
        let top = [p(a, 1.0 - size, z), p(b, 1.0 - size, z), p(b, 1.0 - size, z + size), p(a, 1.0 - size, z + size)];
        let front = [p(a, 1.0 - size, z), p(b, 1.0 - size, z), p(b, 1.0, z), p(a, 1.0, z)];
        let sx = if x > 0.0 { a } else { b };
        let side = [p(sx, 1.0 - size, z), p(sx, 1.0 - size, z + size), p(sx, 1.0, z + size), p(sx, 1.0, z)];
        for (face, grey) in [(side, 190), (top, 244), (front, 214)] {
            cx.out.fill(&face, holo::a(Color32::from_gray(grey), fade));
            cx.out.stroke(&face, true, 1.2 * u, edge);
        }
    } else {
        // (A ball, lit from above and left; one of them is red.)
        let c = at(cx, [x, 1.0 - size / 2.0, z]);
        let r = size / 2.0 * 330.0 / z * u;
        let body = if k % 5 == 0 { red } else { Color32::from_gray(206) };
        cx.out.fill(&circle(c, r), holo::a(body, fade));
        let lit = holo::mix(body, Color32::WHITE, 0.75);
        cx.out.haze(holo::a(lit, 0.9 * fade), &|s| ellipse(c + vec2(-0.3, -0.34) * r, Vec2::splat(r * (0.12 + 0.5 * s)), 16));
        cx.out.stroke(&circle(c, r), true, 1.2 * u, edge);
    }
}

/// How lively the room is at `t` (0-1) and whether it is a long solo (0 or 1).
fn mood(cx: &Cx, t: f32) -> (f32, f32) {
    match cx.score.part(t) {
        Part::Intro { .. } => (0.55, 0.0),
        Part::Verse => (0.8, 0.0),
        Part::Chorus => (1.0, 0.0),
        Part::Break { long, .. } if long > 6.0 => (1.0, 1.0),
        Part::Break { .. } => (0.85, 0.0),
        Part::Outro { since } => ((1.0f32 - since / 8.0).clamp(0.3, 1.0) * 0.6, 0.0),
    }
}

/// A bright empty room in perspective whose floor slides slowly away: seams crossing it and
/// running along it, soft shapes gliding over it and their shadows. In the choruses more of
/// them come; in a long break the floor's tiles glow in a slow wave.
pub(super) fn room(cx: &mut Cx) {
    let (t, u) = (cx.t, cx.u);
    let (ink, grey) = (rgb(cx.look.sung), rgb(cx.look.depth));
    let part = cx.score.part(t);
    // (Averaged over three seconds about now, so the room's life rises and falls and never jumps.)
    let (lively, solo) = (0..9).map(|k| mood(cx, t + (k as f32 - 4.0) * 0.4)).fold((0.0, 0.0), |s, (a, b)| (s.0 + a / 9.0, s.1 + b / 9.0));
    let (mid, cy) = (cx.mid, cx.half.y);
    let on = |[x, y, z]: [f32; 3]| mid + (vec2(0.0, -0.1 * cy) + vec2(x, y) * 330.0 / z) * u;
    let (near, far, wall) = (0.6f32, 5.6f32, 3.6f32);
    let (sky, floor) = (-2.6f32, 1.0f32);
    // (The walls and ceiling darken a breath towards the far end; the far wall is the greyest.)
    let tone = Color32::from_gray(120);
    let shade = |a: f32| holo::a(tone, a);
    for sign in [-1.0f32, 1.0] {
        cx.out.net(2, 6, &|a, b| {
            let z = near + (far - near) * b * b;
            (on([sign * wall, mix(sky, floor, a), z]), shade(0.03 + 0.12 * b))
        });
    }
    cx.out.net(2, 2, &|a, b| (on([mix(-wall, wall, a), mix(sky, floor, b), far]), shade(0.15)));
    cx.out.net(2, 6, &|a, b| (on([mix(-wall, wall, a), sky, near + (far - near) * b * b]), shade(0.02 + 0.1 * b)));
    cx.out.net(2, 6, &|a, b| (on([mix(-wall, wall, a), floor, near + (far - near) * b * b]), shade(0.0 + 0.1 * b)));
    // (Where the room's planes meet.)
    let hair = holo::a(ink, 0.3);
    for (x, y) in [(-wall, floor), (wall, floor), (-wall, sky), (wall, sky)] {
        cx.out.stroke(&[on([x, y, near]), on([x, y, far])], false, 1.3 * u, hair);
    }
    let corners = [(-wall, sky), (wall, sky), (wall, floor), (-wall, floor)].map(|(x, y)| on([x, y, far]));
    cx.out.stroke(&corners, true, 1.3 * u, hair);
    // (The seams: boards running away from Sir drift sideways, the joins between them slide
    // away; both fade at the walls and in the distance.)
    let (seam, long) = (0.6f32, 12);
    for k in 0..long {
        let slide = (k as f32 + t * 0.02).rem_euclid(long as f32);
        let x = -wall + slide * seam * 1.0;
        let edge = smooth(slide * 3.0) * smooth((long as f32 - slide) * 3.0);
        cx.out.stroke(&[on([x, floor, near]), on([x, floor, far])], false, 1.2 * u, holo::a(ink, (0.1 + 0.05 * lively) * edge));
    }
    let joins = 12;
    for k in 0..joins {
        let slide = (k as f32 + t * 0.08).rem_euclid(joins as f32);
        let z = near + slide * 0.5;
        let strong = smooth((far - z) / 2.5) * smooth((z - near) / 0.3);
        cx.out.stroke(&[on([-wall, floor, z]), on([wall, floor, z])], false, 1.2 * u, holo::a(ink, (0.1 + 0.05 * lively) * strong));
    }
    // (A long break: the floor's tiles, each a board between two joins, glow in a slow wave.)
    if solo > 0.0 {
        let into = if let Part::Break { into, .. } = part { smooth(into / 1.5) } else { 1.0 };
        for c in 0..12 {
            for r in 0..12 {
                let (x0, slide) = (-wall + c as f32 * seam, (r as f32 + t * 0.08).rem_euclid(12.0));
                let z = near + slide * 0.5;
                let strength = (0.5 + 0.5 * (t * 0.2 - 0.5 * c as f32 + 0.4 * r as f32).sin()).powf(1.4) * smooth((far - z) / 2.5) * into;
                if (c + r) % 2 == 0 && strength > 0.04 {
                    let quad = [[x0, z], [x0 + seam, z], [x0 + seam, z + 0.5], [x0, z + 0.5]].map(|[x, z]| at(cx, [x, floor, z]));
                    cx.out.fill(&quad, holo::a(grey, 0.13 * strength));
                }
            }
        }
    }
    // (Soft shapes glide over the floor from one wall to the other, each at its own pace and
    // depth; the nearest are drawn last.)
    // (Nine of them stand ready; the room's life says how many are in view, each fading in at a wall.)
    let count = 3.0 + 4.0 * lively + 2.0 * solo;
    let mut shapes: Vec<(f32, usize, f32, f32, f32)> = (0..9)
        .map(|k| {
            let pace = 0.008 + 0.006 * rnd(k, 3);
            let run = (t * pace + rnd(k, 1)).rem_euclid(1.0);
            let x = mix(-wall - 0.5, wall + 0.5, run);
            // (Small and near, so they stand low on the floor, below the words.)
            let size = 0.14 + 0.12 * rnd(k, 2);
            let edge = smooth((wall - 0.1 - x.abs()) / 0.5) * smooth(count - k as f32);
            (0.62 + 0.18 * rnd(k, 4), k, x, size, edge)
        })
        .collect();
    shapes.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (z, k, x, size, edge) in shapes {
        if edge > 0.01 {
            solid(cx, k, x, z, size, edge);
        }
    }
}
