//! Enter Sandman's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::bell::lay;
use super::*;
use crate::party_styles::Part;

/// How long a word takes to pour together (s), and how long its sand takes to slip away.
const POUR: f32 = 0.42;
const SLIP: f32 = 0.5;

/// Enter Sandman's own: each word pours together out of grains of sand falling from above, in
/// streams that settle into its letters from the foot up; it stands, the sung one lit by the
/// moon; and as the line goes its grains slip and run down, the top first, and it crumbles away.
pub(super) fn sand(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let laid = lay(cx, phrase, [(half.x * 1.55).min(1400.0), (half.y * 1.1).min(860.0), 1.0, 0.0], Some(if p.n <= 3 { 2 } else { 4 }));
    let (moon, grain, dusk, deep) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.next), rgb(cx.look.depth));
    let halo = rgb(cx.look.glow[0]);
    let lift = if rgb(cx.look.ground).g() < 128 { Color32::WHITE } else { Color32::BLACK };
    for (i, l) in laid.iter().enumerate() {
        let w = &score.words[l.j];
        let (since, at, size) = (t - w.from, l.at, l.size);
        let [up, down] = l.text.reach();
        let (top, foot) = ((at.y - up * size) * u + mid.y, (at.y + down * size) * u + mid.y);
        let tall = (foot - top).max(1.0);
        // (When it begins to pour, and when it begins to slip away: the sung word is the last to go.)
        let begin = (p.from + 0.07 * i as f32).min(w.from);
        let slip = (p.until - SLIP + 0.04 * i as f32).max(w.from + 0.28).min(p.until - 0.12);
        let (made, gone) = ((t - begin) / POUR, (t - slip) / SLIP);
        // (Dim sand to come, the moon's light on the one sung, the sand's own gold after.)
        let heat = if since < 0.0 { 0.0 } else { (-since / 0.9).exp() };
        let ink = if since < 0.0 { holo::mix(grain, dusk, 0.35) } else { holo::mix(grain, holo::mix(moon, lift, 0.3 * heat), heat) };
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let wide = l.text.width * size;
        let round = vec2(wide / 2.0 + 0.5 * size, (up + down) * size / 2.0 + 0.3 * size) * u;
        if heat > 0.02 && gone < 0.3 {
            cx.out.haze(holo::a(halo, 0.34 * heat * fade * smooth(made * 2.0 - 0.6) * (1.0 - smooth(gone * 3.5))), &|x| ellipse(mid + at * u, round * (0.7 + 0.6 * x), 24));
        }
        // (The body, once the grains have settled in it, and until they slip.)
        let body = smooth((made - 0.7) / 0.3) * (1.0 - smooth(gone * 4.0));
        if body > 0.01 {
            let (high, low) = (holo::mix(ink, lift, 0.15 + 0.25 * heat), holo::mix(ink, deep, 0.28));
            cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(high, low, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
            cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, body * fade), Blur::None, &|_, _| Some(STILL), &onto);
            cx.out.shade = None;
        }
        // (The grains: falling in while it pours, a few glinting while it stands, running down as it goes.)
        if made >= 1.4 && gone <= 0.0 && body >= 0.99 && heat < 0.02 {
            continue;
        }
        let mark = cx.out.mark();
        cx.out.word(&l.text, size * u, Color32::WHITE, Blur::None, &|_, _| Some(STILL), &onto);
        let each = (4.4 * u) * (4.4 * u);
        let seed = l.j * 131;
        cx.out.dust(mark, each, &|k, q| {
            let (r, s) = (|salt: u32| rnd(seed + k, salt), (q.y - top) / tall);
            let colour = holo::mix(ink, holo::mix(lift, grain, 0.3), r(7) * 0.5 + 0.35 * heat);
            // (Falling: each from above its place, the lowest first, faster as it goes.)
            let s_in = ((made * POUR - (1.0 - s) * 0.12 - 0.05 * r(3)) / (POUR - 0.14)).clamp(0.0, 1.0);
            let fall = (300.0 + 500.0 * r(4)) * (1.0 - s_in * s_in);
            let mut at = q + vec2((r(5) - 0.5) * 18.0 * (1.0 - s_in), -fall) * u;
            let mut alpha = (s_in * 7.0).min(1.0);
            let mut size = (1.5 + 1.3 * r(6)) * u;
            // (Slipping away: the grains at the top first, each running aside as it falls.)
            let g = (gone * SLIP - s * 0.14 - 0.14 * r(8)) / (SLIP - 0.3);
            if g > 0.0 {
                at += vec2((r(9) - 0.3) * 160.0 * g, (320.0 + 520.0 * r(10)) * g * g) * u;
                alpha *= 1.0 - smooth(g);
            } else if made >= 1.0 && body >= 0.99 {
                // (Standing: only the odd grain glints.)
                let glint = (t * (1.5 + 2.0 * r(11)) + 9.0 * r(12)).sin();
                if r(13) > 0.07 || glint < 0.3 {
                    return None;
                }
                size *= 0.8;
                alpha = glint;
            }
            (alpha > 0.02).then(|| (at, size, holo::a(colour, alpha * fade)))
        });
        // (A little spray of sand thrown up as the word is sung.)
        if (0.0..0.6).contains(&since) {
            for k in 0..14 {
                let n = l.j * 17 + k;
                let (s, way) = (since / (0.35 + 0.25 * rnd(n, 21)), Vec2::angled(-FRAC_PI_2 + (rnd(n, 22) - 0.5) * 1.6) * (200.0 + 360.0 * rnd(n, 23)));
                if s < 1.0 {
                    let from = at + vec2((rnd(n, 24) - 0.5) * wide, -up * size * 0.5);
                    let pos = from + way * s * 0.5 + vec2(0.0, 700.0 * s * s * 0.5);
                    cx.out.fill(&haze_ring(mid + pos * u, 2.6 * u), holo::a(holo::mix(moon, grain, 0.3), (1.0 - s) * fade));
                }
            }
        }
    }
}

/// How fierce the sand is at `t` (0-1): calm in the intro and the verses, a storm in the
/// choruses and the long break; sampled a little ahead and behind so that it swells and settles.
fn storm(score: &Score, t: f32) -> f32 {
    (0..6).map(|k| match score.part(t + 0.4 - 0.24 * k as f32) {
        Part::Chorus => 1.0,
        Part::Break { long, .. } if long > 6.0 => 0.8,
        Part::Verse => 0.3,
        _ => 0.1,
    }).sum::<f32>() / 6.0
}

/// A window at night: a large pale moon, stars, the frame's long shadows, and sand drifting
/// through the air in a glittering stream, swept up into storms in the choruses.
pub(super) fn night(cx: &mut Cx) {
    let (score, t, mid, u, half, kick) = (cx.score, cx.t, cx.mid, cx.u, cx.half, cx.kick);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (moon, grain, deep, [sky, gold, _]) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.depth), cx.look.glow.map(rgb));
    let first = score.phrases.first().map_or(8.0, |p| p.from);
    // (The intro grows from near black; the end fades back.)
    let lit = match score.part(t) {
        Part::Intro { .. } => 0.05 + 0.95 * smooth(t / first.max(2.0)),
        Part::Outro { since } => 1.0 - 0.7 * smooth(since / 8.0),
        _ => 1.0,
    };
    let wild = storm(score, t);
    // (The sky in the window: a faint gradient, deeper in the middle where the words stand.)
    cx.out.net(8, 6, &|x, y| {
        let (a, b) = (x * 2.0 - 1.0, y * 2.0 - 1.0);
        (on(a * half.x * 1.05, b * half.y * 1.05), holo::a(holo::mix(sky, deep, 0.5), (0.07 + 0.12 * (a * a * 0.6 + b * b * 0.4).min(1.0)) * lit))
    });
    // (Stars, twinkling; they come first in the intro.)
    for k in 0..90 {
        let at = on((rnd(k, 1) * 2.0 - 1.0) * half.x, (rnd(k, 2) * 2.0 - 1.0) * half.y * 0.95);
        let twinkle = 0.45 + 0.55 * (t * (0.6 + 1.4 * rnd(k, 3)) + 20.0 * rnd(k, 4)).sin();
        let (r, show) = ((0.7 + 1.5 * rnd(k, 5)) * u, (0.2 + 0.8 * lit) * smooth((t * 0.6 - rnd(k, 6) * 3.0) + 0.3));
        cx.out.fill(&haze_ring(at, r), holo::a(holo::mix(moon, Color32::WHITE, 0.4), 0.8 * twinkle * show));
        if rnd(k, 7) < 0.15 {
            cx.out.haze(holo::a(moon, 0.25 * twinkle * show), &|x| haze_ring(at, r * (2.0 + 5.0 * x)));
        }
    }
    // (The moon, large and pale, high at the right, rising slowly: a sphere lit from the left, its
    // halo, a few soft dark seas.)
    let c = vec2(half.x * 0.7 - 0.3 * t.min(240.0), -half.y * 0.5 - 0.15 * t.min(240.0));
    let r = 190.0;
    let rise = 0.12 + 0.88 * smooth(t / (first * 0.8).max(3.0));
    cx.out.haze(holo::a(gold, 0.12 * rise * lit), &|x| haze_ring(on(c.x, c.y), r * (1.1 + 2.4 * x) * u));
    cx.out.haze(holo::a(sky, 0.2 * rise * lit), &|x| haze_ring(on(c.x, c.y), r * (1.0 + 1.5 * x) * u));
    cx.out.fill(&circle(on(c.x, c.y), r * u), holo::a(holo::mix(moon, deep, 0.2), 0.5 * rise * lit));
    for (k, (dx, dy, s)) in [(-0.35, -0.2, 0.3), (0.25, 0.3, 0.24), (0.38, -0.3, 0.15), (-0.1, 0.5, 0.18), (-0.02, -0.05, 0.12)].into_iter().enumerate() {
        cx.out.haze(holo::a(deep, (0.34 + 0.1 * rnd(k, 8)) * rise * lit), &|x| haze_ring(on(c.x + dx * r, c.y + dy * r), s * r * (0.4 + 0.9 * x) * u));
    }
    cx.out.haze(holo::a(Color32::BLACK, 0.45 * rise * lit), &|x| ellipse(on(c.x + 0.62 * r, c.y + 0.1 * r), vec2(0.42, 1.0) * r * (0.6 + 0.5 * x) * u, 20));
    cx.out.stroke(&circle(on(c.x, c.y), r * u), true, 2.0 * u, holo::a(moon, 0.55 * rise * lit));
    // (Moonlight in long slanting shafts through the window, down and to the left, broken by the
    // shadows of its frame.)
    for k in 0..4 {
        let x0 = c.x - r * 0.9 + 0.5 * r * k as f32;
        let wide = 60.0 + 20.0 * k as f32;
        cx.out.net(2, 4, &|a, b| (on(x0 - 1.15 * (b * 2.0 * half.y) + (a - 0.5) * wide * (1.0 + b), c.y + b * 2.2 * half.y), holo::a(moon, 0.032 * rise * lit * (1.0 - b))));
    }
    // (The window's frame against the sky, and its sill: at the edges, so that the middle is clear.)
    let bar = holo::a(Color32::BLACK, 0.8 * lit);
    for side in [-1.0f32, 1.0] {
        cx.out.stroke(&[on(side * half.x * 0.955, -half.y * 1.1), on(side * half.x * 0.955, half.y * 1.1)], false, 36.0 * u, bar);
        cx.out.stroke(&[on(side * half.x * 0.935, -half.y * 1.1), on(side * half.x * 0.935, half.y * 1.1)], false, 1.4 * u, holo::a(moon, 0.22 * lit));
        cx.out.stroke(&[on(-half.x * 1.1, side * half.y * 0.94), on(half.x * 1.1, side * half.y * 0.94)], false, 34.0 * u, bar);
    }
    cx.out.stroke(&[on(-half.x * 1.1, half.y * 0.8), on(half.x * 1.1, half.y * 0.8)], false, 1.6 * u, holo::a(moon, 0.25 * lit));
    cx.out.net(2, 2, &|a, b| (on((a * 2.0 - 1.0) * half.x * 1.1, half.y * (0.8 + 0.4 * b)), holo::a(Color32::BLACK, 0.55 * lit)));
    // (Sand in the air: a slow glittering drift from the left; in a storm it comes thick and
    // fast, in long streaks, with banks of it swept low across the room.)
    for bank in 0..3 {
        let y = half.y * (0.1 + 0.28 * bank as f32);
        let slide = (t * (0.06 + 0.03 * bank as f32) + 0.33 * bank as f32).fract();
        cx.out.haze(holo::a(grain, (0.03 + 0.14 * wild * (0.6 + 0.4 * kick)) * lit), &|x| ellipse(on((slide * 2.0 - 1.0) * half.x * 1.5, y + 20.0 * (t * 0.5 + bank as f32).sin()), vec2(half.x * 0.9, 70.0 + 50.0 * bank as f32) * (0.5 + 0.8 * x) * u, 20));
    }
    let n = 90 + (230.0 * wild) as usize;
    for k in 0..n {
        let speed = (22.0 + 40.0 * rnd(k, 31)) * (1.0 + 4.0 * wild);
        let x = (rnd(k, 32) * 2.4 - 1.2) * half.x + t * speed;
        let x = (x + 1.2 * half.x).rem_euclid(2.4 * half.x) - 1.2 * half.x;
        let y = (rnd(k, 33) * 2.0 - 1.0) * half.y + 30.0 * (t * (0.4 + rnd(k, 34)) + 7.0 * rnd(k, 35)).sin() + t * 8.0 * rnd(k, 36) % (2.0 * half.y);
        let y = (y + half.y).rem_euclid(2.0 * half.y) - half.y;
        let glint = 0.35 + 0.65 * (t * (1.2 + 2.0 * rnd(k, 37)) + 12.0 * rnd(k, 38)).sin().abs();
        let alpha = (0.25 + 0.45 * glint) * lit * (0.5 + 0.5 * smooth(0.5 + 0.5 * (t * 0.3 + rnd(k, 39) * 6.0).sin()));
        let colour = holo::a(holo::mix(grain, moon, rnd(k, 40) * 0.6), alpha);
        if wild > 0.45 && rnd(k, 41) < wild {
            let tail = (10.0 + 30.0 * wild) * (0.5 + rnd(k, 42));
            cx.out.stroke(&[on(x - tail, y + tail * 0.06), on(x, y)], false, (0.9 + 0.8 * rnd(k, 43)) * u, colour);
        } else {
            cx.out.fill(&haze_ring(on(x, y), (1.1 + 1.4 * rnd(k, 44)) * u), colour);
        }
    }
}
