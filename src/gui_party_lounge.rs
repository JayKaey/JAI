//! My Way's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::{haze_ring, rod, sparkle};
use super::backdrops::ellipse;
use super::opera::{lit, Laid};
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

/// The words of `phrase` as lines of lowercase type flush to the left at `left`, each line at most
/// `wide` across and the block at most `high` tall, a little more than the face's space between
/// the words.
fn flush(cx: &Cx, phrase: usize, face: Face, [left, wide, high]: [f32; 3]) -> Vec<Laid> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<&str> = cx.score.words[p.first..p.first + p.n].iter().map(|w| w.text.as_str()).collect();
    let mut out = Vec::with_capacity(said.len());
    for (range, size, dy) in block(face, &said, wide, high, 1.15) {
        for i in range.clone() {
            let own = text(face, said[i]);
            let end = text(face, &said[range.start..=i].join(" ")).width + 0.1 * (i - range.start) as f32;
            out.push(Laid { j: p.first + i, at: vec2(left + (end - own.width / 2.0) * size, dy), text: own, size });
        }
    }
    out
}

/// A crooner's words in a smoky club, in a high-contrast serif flush to the left of the line: the
/// words to come stand in a mid gold, each sung word warms to the light and settles among the
/// others in brass. A soft pool of amber lies behind the line and grows with the song, slowly.
pub(super) fn spotlight(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (warm, brass, ground) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.ground));
    let paper = cx.bright();
    let glow = 0.6 + 0.2 * finale(cx);
    // (The line starts well right of the microphone and leaves the right edge room.)
    let laid = flush(cx, phrase, Face::Didone, [-0.46 * half.x, (1.3 * half.x).min(1500.0), half.y * 0.8]);
    let wait = holo::mix(ground, brass, 0.85);
    let (mut low, mut wide, mut high) = (f32::MIN, f32::MIN, f32::MAX);
    for l in &laid {
        let [up, down] = l.text.reach();
        low = low.max(l.at.y + down * l.size);
        high = high.min(l.at.y - up * l.size);
        wide = wide.max(l.at.x + l.text.width * l.size * 0.5);
    }
    let arrive = smooth((t - p.from) / 0.5) * fade;
    if !paper && !laid.is_empty() {
        let round = vec2((wide + 0.46 * half.x) * 0.5 + 120.0, (low - high) * 0.5 + 110.0) * u;
        let c = mid + vec2(-0.46 * half.x + (wide + 0.46 * half.x) * 0.5, (low + high) * 0.5) * u;
        cx.out.haze(holo::a(warm, 0.1 * glow * arrive), &|x| ellipse(c, round * (0.4 + 0.7 * x), 30));
    }
    for l in &laid {
        let w = &score.words[l.j];
        let since = t - w.from;
        let [up, down] = l.text.reach();
        let held = (w.to - w.from).max(0.3);
        let (at, size) = (l.at, l.size);
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        // (Mid gold while it waits, warm while it is sung, brass once it is past.)
        let warmth = smooth(since / 0.5) * (1.0 - smooth((since - held - 0.2) / 1.6));
        let body = holo::mix(wait, holo::mix(brass, warm, warmth), smooth(since / 0.5));
        if l.j == word && since >= 0.0 && !paper {
            let round = vec2(l.text.width * size * 0.5 + 0.6 * size, (up + down) * size * 0.5 + 0.5 * size) * u;
            cx.out.haze(holo::a(warm, 0.3 * glow * arrive * smooth(since / 0.4)), &|x| ellipse(mid + at * u, round * (0.5 + 0.7 * x), 24));
        }
        let (top, bottom) = (holo::mix(body, Color32::WHITE, 0.3 * warmth + 0.05), holo::mix(body, rgb(cx.look.depth), 0.1));
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, bottom, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, arrive), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
    }
}

/// A smoky club: a vintage microphone on its stand at the left in silhouette with a rim of
/// amber light, a cone of that light from above it with dust drifting in it, slow banks of cool
/// blue smoke, the blurred lights of a bar far off on the right. All of it brightens with the
/// final swell.
pub(super) fn lounge(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let (warm, [amber, blue, pale]) = (rgb(cx.look.sung), cx.look.glow.map(rgb));
    let (energy, _) = lit(cx);
    let glow = (0.35 + 0.4 * energy + 0.5 * finale(cx)).clamp(0.0, 1.0);
    let floor = 0.8 * half.y;
    let mic_x = -0.88 * half.x;
    // (Smoke: broad banks of cool blue, each drifting a few units in a minute.)
    for k in 0..5 {
        let (x, y) = ((rnd(k, 31) * 2.0 - 1.0) * half.x + 60.0 * (t * 0.02 + rnd(k, 32) * TAU).sin(), (rnd(k, 33) * 2.0 - 1.0) * half.y * 0.8 + 30.0 * (t * 0.017 + rnd(k, 34) * TAU).cos());
        let size = vec2(0.55 + 0.4 * rnd(k, 35), 0.3 + 0.25 * rnd(k, 36)) * half.length();
        cx.out.haze(holo::a(holo::mix(blue, pale, 0.2 * rnd(k, 37)), 0.07 + 0.04 * glow), &|s| ellipse(on(x, y), size * u * (0.4 + 0.7 * s), 30));
    }
    // (The bar far off: out-of-focus lamps along the right and the top, amber and pale blue.)
    for k in 0..14 {
        let right = k < 9;
        let (x, y) = if right { (mix(0.5, 1.02, rnd(k, 11)) * half.x, (rnd(k, 12) * 2.0 - 1.0) * 0.5 * half.y) } else { ((rnd(k, 11) * 2.0 - 1.0) * half.x, mix(-0.95, -0.72, rnd(k, 12)) * half.y) };
        let r = 22.0 + 40.0 * rnd(k, 13);
        let twinkle = 0.75 + 0.25 * (t * (0.2 + 0.2 * rnd(k, 14)) + rnd(k, 15) * TAU).sin();
        let colour = if rnd(k, 16) < 0.5 { amber } else { pale };
        let c = on(x, y);
        cx.out.haze(holo::a(colour, 0.12 * twinkle * (0.5 + 0.7 * glow)), &|s| haze_ring(c, r * (0.5 + 0.6 * s) * u));
    }
    // (The cone: from a lamp above the microphone, wide at the boards, brightest down its middle.)
    cx.out.net(3, 7, &|a, b| (on(mic_x + (a * 2.0 - 1.0) * (50.0 + b * 330.0), -half.y - 20.0 + b * (floor + half.y + 20.0)), holo::a(amber, (1.0 - (a * 2.0 - 1.0).abs()).powf(1.6) * (0.06 + 0.1 * glow) * (1.0 - 0.4 * b))));
    // (Dust in the light: rising slowly, each lit for a moment.)
    for k in 0..16 {
        let rise = (t * (0.018 + 0.016 * rnd(k, 21)) + rnd(k, 22)).fract();
        let y = floor - rise * (floor + half.y);
        let x = mic_x + (rnd(k, 23) * 2.0 - 1.0) * (30.0 + 200.0 * rise) + 10.0 * (t * 0.2 + k as f32).sin();
        let blink = 0.7 + 0.3 * (t * 0.5 + k as f32 * 2.1).sin();
        cx.out.fill(&sparkle(on(x, y), (2.0 + 3.0 * rnd(k, 24)) * u), holo::a(warm, 0.55 * blink * (1.0 - (rise * 2.0 - 1.0).abs()) * (0.4 + 0.6 * glow)));
    }
    // (The microphone: a vintage one on a round foot, black against the light, a rim on its side.)
    let s = (half.x / 889.0).clamp(0.55, 1.0);
    let (x, head) = (mic_x, -0.02 * half.y);
    let (cap_w, cap_h) = (74.0 * s, 124.0 * s);
    let black = holo::mix(rgb(cx.look.ground), Color32::BLACK, 0.7);
    let rim = holo::a(amber, 0.35 + 0.45 * glow);
    cx.out.haze(holo::a(amber, 0.08 + 0.12 * glow), &|k| haze_ring(on(x + 14.0 * s, head - cap_h * 0.2), (cap_h * 0.5 + 90.0 * k) * u));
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
        cx.out.stroke(&[on(x - reach, y), on(x + reach, y)], false, 1.2 * u, holo::a(amber, 0.18 + 0.22 * glow));
    }
}
