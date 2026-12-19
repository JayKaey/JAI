//! My Way's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::{haze_ring, rod, sparkle};
use super::backdrops::ellipse;
use super::opera::{laid, lit, swell};
use super::*;
use crate::party_styles::Part;
use std::f32::consts::TAU;

/// How far the song has come to its last line's swell (0-1): from a few seconds before it, held,
/// and let go in the outro.
fn finale(cx: &Cx) -> f32 {
    let Some(last) = cx.score.phrases.last() else { return 0.0 };
    let gone = if let Part::Outro { since } = cx.score.part(cx.t) { 1.0 - smooth(since / 10.0) } else { 1.0 };
    smooth((cx.t - last.from + 5.0) / 6.0) * gone
}

/// A crooner's words in one warm spotlight on a dark stage, in an elegant serif line: the words
/// to come are faint, each sung word warms to the light and lifts a little, then settles back
/// among the others in brass. A soft pool of light lies behind the line and grows with the song.
pub(super) fn spotlight(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (warm, brass, dim) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.next));
    let paper = cx.bright();
    let glow = 0.5 + 0.3 * swell(cx) + 0.2 * finale(cx);
    let laid = laid(cx, phrase, false, [(half.x * 1.5).min(1300.0), half.y * 0.8]);
    let breath = vec2(0.0, 4.0 * (t * 0.4).sin());
    let (mut low, mut wide, mut high) = (f32::MIN, 1.0f32, f32::MAX);
    for l in &laid {
        let [up, down] = l.text.reach();
        low = low.max(l.at.y + down * l.size);
        high = high.min(l.at.y - up * l.size);
        wide = wide.max(l.at.x.abs() + l.text.width * l.size * 0.5);
    }
    if !paper {
        let round = vec2(wide + 120.0, (low - high) * 0.5 + 110.0) * u;
        let c = mid + (breath + vec2(0.0, (low + high) * 0.5)) * u;
        cx.out.haze(holo::a(warm, 0.13 * glow * fade * smooth((t - p.from + 0.4) / 0.8)), &|x| ellipse(c, round * (0.4 + 0.7 * x), 30));
    }
    for l in &laid {
        let w = &score.words[l.j];
        let since = t - w.from;
        let [up, down] = l.text.reach();
        let wait = smooth((t - p.from) / 0.5) * fade;
        if since < 0.0 {
            let at = l.at + breath;
            cx.out.word(&l.text, l.size * u, holo::a(dim, 0.55 * wait), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + v * l.size) * u));
            continue;
        }
        let now = l.j == word;
        // (It lifts as it is sung, slowly, and settles back a little once it is past.)
        let held = (w.to - w.from).max(0.3);
        let lift = 20.0 * smooth(since / 0.8) * (1.0 - 0.55 * smooth((since - held) / 2.5));
        let at = l.at + breath - vec2(0.0, lift);
        let size = l.size * (1.0 + 0.05 * smooth(since / 0.6) * (1.0 - smooth((since - held) / 2.0)));
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let warmth = smooth(since / 0.5) * (1.0 - smooth((since - held - 0.2) / 1.6));
        let body = holo::mix(holo::mix(dim, brass, smooth(since / 0.6)), warm, warmth);
        if now && !paper {
            let round = vec2(l.text.width * size * 0.5 + 0.6 * size, (up + down) * size * 0.5 + 0.5 * size) * u;
            cx.out.haze(holo::a(warm, 0.3 * glow * fade), &|x| ellipse(mid + at * u + vec2(0.0, 0.0), round * (0.5 + 0.7 * x), 24));
        }
        let (top, bottom) = (holo::mix(body, Color32::WHITE, 0.3 * warmth + 0.05), holo::mix(body, rgb(cx.look.depth), if paper { 0.1 } else { 0.25 }));
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, bottom, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, smooth(since / 0.35) * fade), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
    }
}

/// A dark lounge: a vintage microphone on its stand at the left in silhouette with a rim of
/// light, a soft cone of light from above with dust drifting in it, a velvet curtain's edge at the
/// right, the blurred lights of a bar far behind. All of it brightens with the final swell.
pub(super) fn lounge(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (warm, depth, [amber, _, bright]) = (rgb(cx.look.sung), rgb(cx.look.depth), cx.look.glow.map(rgb));
    let (energy, _) = lit(cx);
    let glow = (0.3 + 0.4 * energy + 0.2 * swell(cx) + 0.5 * finale(cx)).clamp(0.0, 1.0);
    let floor = 0.8 * half.y;
    // (The bar far behind: out-of-focus lamps along a long shelf, stronger at the sides.)
    for k in 0..30 {
        let x = (rnd(k, 11) * 2.0 - 1.0) * half.x * 1.05;
        let y = mix(-0.42, 0.28, rnd(k, 12)) * half.y;
        let r = 22.0 + 46.0 * rnd(k, 13);
        let twinkle = 0.7 + 0.3 * (t * (0.3 + 0.4 * rnd(k, 14)) + rnd(k, 15) * TAU).sin();
        let side = 0.25 + 0.75 * smooth((x.abs() / half.x - 0.35) / 0.4);
        let colour = if rnd(k, 16) < 0.6 { amber } else { bright };
        let c = on(x, y);
        cx.out.haze(holo::a(colour, 0.12 * twinkle * side * (0.5 + 0.7 * glow)), &|s| haze_ring(c, r * (0.5 + 0.6 * s) * u));
        cx.out.stroke(&circle(c, r * 0.7 * u), true, 1.6 * u, holo::a(colour, 0.3 * twinkle * side * (0.5 + 0.7 * glow)));
    }
    // (The cone: from a lamp above, wide at the boards, brightest down its middle.)
    cx.out.net(3, 7, &|a, b| (on((a * 2.0 - 1.0) * (50.0 + b * 440.0), -half.y - 20.0 + b * (floor + half.y + 20.0)), holo::a(warm, (1.0 - (a * 2.0 - 1.0).abs()).powf(1.6) * (0.05 + 0.1 * glow) * (1.0 - 0.4 * b))));
    cx.out.haze(holo::a(warm, 0.1 + 0.2 * glow), &|x| ellipse(on(0.0, floor + 20.0), vec2(520.0, 70.0) * (0.35 + 0.75 * x) * u, 30));
    cx.out.stroke(&ellipse(on(0.0, floor + 20.0), vec2(330.0, 36.0) * u, 40), true, 1.2 * u, holo::a(warm, 0.14 + 0.2 * glow));
    // (Dust in the light: rising slowly, each lit for a moment.)
    for k in 0..34 {
        let rise = (t * (0.018 + 0.016 * rnd(k, 21)) + rnd(k, 22)).fract();
        let y = floor - rise * (floor + half.y);
        let x = (rnd(k, 23) * 2.0 - 1.0) * (60.0 + 380.0 * rise) + 18.0 * (t * 0.3 + k as f32).sin();
        let blink = 0.55 + 0.45 * (t * 1.1 + k as f32 * 2.1).sin();
        cx.out.fill(&sparkle(on(x, y), (2.0 + 3.0 * rnd(k, 24)) * u), holo::a(warm, 0.55 * blink * (1.0 - (rise * 2.0 - 1.0).abs()) * (0.4 + 0.6 * glow)));
    }
    // (The curtain's edge at the right: heavy folds of velvet, gold along its hem.)
    let wide = 0.13 * half.x;
    let hem = |b: f32| half.x - wide + 12.0 * (b * 5.0 + 0.4).sin();
    let velvet = holo::mix(depth, Color32::BLACK, 0.45);
    cx.out.net(8, 9, &|a, b| {
        let shape = (a * 6.0 * TAU + b * 0.9).sin() * 0.5 + 0.5;
        let x = mix(half.x + 30.0, hem(b), a);
        (on(x, mix(-half.y - 10.0, half.y + 10.0, b)), holo::a(holo::mix(velvet, amber, 0.5 * shape * shape * (0.3 + 0.7 * glow)), 0.96 - 0.2 * a))
    });
    let edge: Vec<Pos2> = (0..=24).map(|k| { let b = k as f32 / 24.0; on(hem(b), mix(-half.y, half.y, b)) }).collect();
    cx.out.stroke(&edge, false, 2.0 * u, holo::a(warm, 0.3 + 0.3 * glow));
    // (The microphone: a vintage one on a round foot, black against the light, a rim on its side.)
    let s = (half.x / 889.0).clamp(0.55, 1.0);
    let (x, head) = (-0.88 * half.x, -0.02 * half.y);
    let (cap_w, cap_h) = (74.0 * s, 124.0 * s);
    let black = holo::mix(rgb(cx.look.ground), Color32::BLACK, 0.7);
    let rim = holo::a(warm, 0.35 + 0.45 * glow);
    cx.out.haze(holo::a(warm, 0.08 + 0.12 * glow), &|k| haze_ring(on(x + 14.0 * s, head - cap_h * 0.2), (cap_h * 0.5 + 90.0 * k) * u));
    let foot = ellipse(on(x, floor + 8.0), vec2(110.0 * s, 20.0 * s) * u, 28);
    cx.out.fill(&foot, black);
    cx.out.stroke(&foot[..15], false, 1.8 * u, rim);
    cx.out.fill(&rod(on(x, floor), on(x, head + cap_h * 0.62), 12.0 * s * u), black);
    cx.out.stroke(&[on(x + 6.0 * s, floor - 10.0), on(x + 6.0 * s, head + cap_h * 0.7)], false, 1.6 * u, rim);
    // (The yoke that holds the capsule, then the capsule, its grille ribbed.)
    cx.out.stroke(&ellipse(on(x, head + 8.0 * s), vec2(cap_w * 0.72, cap_h * 0.62) * u, 36), true, 7.0 * s * u, black);
    let capsule = rounded(on(x, head), vec2(cap_w, cap_h) * u, cap_w * 0.42 * u);
    cx.out.fill(&capsule, black);
    cx.out.stroke(&capsule, true, 2.0 * u, rim);
    for k in 1..7 {
        let y = head - cap_h * 0.5 + cap_h * k as f32 / 7.0;
        let reach = cap_w * 0.5 * (1.0 - ((y - head) / (cap_h * 0.5)).powi(4)).max(0.0).sqrt() * 0.88;
        cx.out.stroke(&[on(x - reach, y), on(x + reach, y)], false, 1.2 * u, holo::a(warm, 0.18 + 0.22 * glow));
    }
}
