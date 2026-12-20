//! The styles of the songs with a show of their own (`party_shows`) that is no world of blocks:
//! Forge (Highway to Hell), Vinyl (Back In Black's first), Brushwork (Paint It, Black), Pow (...Baby One
//! More Time) and Deal (Ace of Spades). Each lays its whole line out at once, so quick words can
//! be read in them too (`CALM`); what stands behind them is the song's backdrop.

use super::super::draw::rod;
use super::backdrops::ellipse;
use super::*;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

/// A word of a phrase laid out with the others: which word of the song it is, its letters, where
/// its middle stands (units) and how large it is.
pub(super) struct Laid {
    pub(super) j: usize,
    pub(super) text: Rc<Text>,
    pub(super) at: Vec2,
    pub(super) size: f32,
}

/// The words of `phrase` in `face` (in capitals where `upper`) as a block at most `wide` by
/// `high` about `y`, its rows `lead` of their size apart: as `block` lays them, or (`most` words
/// a row at most) all as large, a row no more than half of it.
pub(super) fn laid(cx: &Cx, phrase: usize, face: Face, upper: bool, [wide, high, lead, y]: [f32; 4], most: Option<usize>) -> Vec<Laid> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| if upper { w.text.to_uppercase() } else { w.text.clone() }).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(words.len());
    let rows = match most {
        None => block(face, &words, wide, high, lead),
        Some(most) => {
            let (n, count) = (words.len(), words.len().div_ceil(most));
            let ranges: Vec<_> = (0..count).map(|r| r * n / count..(r + 1) * n / count).collect();
            let size = ranges.iter().fold(high / (count.max(2) as f32 * lead), |s, r| s.min(wide / text(face, &words[r.clone()].join(" ")).width.max(0.3)));
            ranges.into_iter().enumerate().map(|(k, r)| (r, size, (k as f32 - (count - 1) as f32 / 2.0) * size * lead)).collect()
        }
    };
    for (range, size, dy) in rows {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            out.push(Laid { j: p.first + i, text: own, at: vec2(x, y + dy), size });
        }
    }
    out
}

/// How iron looks as hot as `heat` (0 cold, 1 white-hot): grey, dull red, red, orange, yellow,
/// white.
fn glowing(heat: f32) -> Color32 {
    const RAMP: [(f32, [f32; 3]); 6] = [(0.0, [70.0, 64.0, 60.0]), (0.14, [118.0, 34.0, 18.0]), (0.32, [204.0, 48.0, 12.0]), (0.52, [255.0, 114.0, 20.0]), (0.76, [255.0, 200.0, 70.0]), (1.0, [255.0, 250.0, 228.0])];
    let h = heat.clamp(0.0, 1.0);
    let k = RAMP.iter().rposition(|(at, _)| *at <= h).unwrap_or(0).min(RAMP.len() - 2);
    let ((a, low), (b, high)) = (RAMP[k], RAMP[k + 1]);
    let x = (h - a) / (b - a);
    Color32::from_rgb(mix(low[0], high[0], x) as u8, mix(low[1], high[1], x) as u8, mix(low[2], high[2], x) as u8)
}

/// Highway to Hell's own: each word struck into place white-hot, sparks flying from the blow and
/// molten drops running from it; it cools through yellow and red to iron, whose crust cracks open
/// over the glow still within. The words to come wait as their moulds.
pub(super) fn forge(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade) = (cx.score, cx.t, cx.mid, cx.u, cx.fade);
    let p = &score.phrases[phrase];
    let laid = laid(cx, phrase, cx.face(), true, [(cx.half.x * 1.62).min(1420.0), (cx.half.y * 1.3).min(1000.0), 0.96, 0.0], None);
    let mould = holo::a(rgb(cx.look.next), 0.45 * fade * smooth((t - p.from) / 0.3));
    let mut shimmer = 0.0f32;
    for l in &laid {
        let w = &score.words[l.j];
        let (since, at) = (t - w.from, l.at);
        if since < 0.0 {
            let size = l.size;
            cx.out.outline(&l.text, size * u, mould, 1.6 * u, 1.0, &|v| Some(mid + (at + v * size) * u));
            continue;
        }
        let heat = if t < w.to + 0.15 { 1.0 } else { (-(t - w.to - 0.15) / 1.3).exp() };
        shimmer = shimmer.max(heat);
        // (Struck: it lands larger and settles.)
        let size = l.size * (1.0 + 0.22 * (1.0 - spring(since, 0.2, 0.62)));
        let [up, down] = l.text.reach();
        let wide = l.text.width * size;
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        // (Its glow on the dark about it, and the flash of the blow.)
        let round = vec2(wide / 2.0 + 0.5 * size, (up + down) * size / 2.0 + 0.3 * size) * u;
        cx.out.haze(holo::a(glowing(0.45 + 0.15 * heat), 0.38 * heat.powf(1.4) * fade), &|x| ellipse(mid + at * u, round * (0.7 + 0.6 * x), 24));
        if since < 0.2 {
            cx.out.haze(holo::a(glowing(0.8), 0.3 * (1.0 - since / 0.2) * fade), &|x| ellipse(mid + at * u, round * (0.5 + 0.6 * x), 24));
        }
        // (The molten core, seen where the crust has cracked; the crust over it, lighter above.)
        cx.out.word(&l.text, size * u, holo::a(glowing(0.42 + 0.58 * heat), fade), Blur::None, &|_, _| Some(STILL), &onto);
        let hot = smooth(heat * 1.7);
        let (top, low) = (holo::mix(Color32::from_rgb(66, 62, 60), glowing(heat * 0.9), hot), holo::mix(Color32::from_rgb(112, 38, 16), glowing(heat * 0.7), hot));
        let mark = cx.out.mark();
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, low, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, fade), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
        let gap = smooth((0.9 - heat) / 0.5) * 2.4 * u;
        if gap > 0.05 {
            let lines: Vec<(Pos2, Vec2)> = (0..4).map(|k| (mid + (at + vec2((rnd(l.j * 5 + k, 70) - 0.5) * 0.9 * wide, (rnd(l.j * 5 + k, 71) - 0.5) * 0.4 * size)) * u, Vec2::angled(1.1 + 0.95 * k as f32 + 0.5 * rnd(l.j * 5 + k, 72)))).collect();
            let apart: Vec<Vec2> = lines.iter().map(|(_, way)| vec2(-way.y, way.x) * gap / 2.0).collect();
            cx.out.cut(mark, &lines, &|code, q| q + apart.iter().enumerate().fold(Vec2::ZERO, |sum, (k, by)| if code >> k & 1 == 1 { sum - *by } else { sum + *by }));
        }
        // (Molten drops running from the feet of its letters while it is hot.)
        if heat > 0.05 {
            for (k, (shape, origin)) in l.text.letters.iter().enumerate() {
                let n = l.j * 17 + k;
                let x = shape.mid.x + (rnd(n, 74) - 0.5) * 0.2;
                let grow = ((since - 0.15 - 0.6 * rnd(n, 75)) / 0.9).clamp(0.0, 1.0);
                // (From the lowest point of its ink there.)
                let foot = (0..40).map(|i| down + 0.05 - i as f32 * 0.03).find(|y| shape.holds(vec2(x, y - origin.y)));
                let (Some(foot), true) = (foot, rnd(n, 73) < 0.4 && grow > 0.0) else { continue };
                let top = at + vec2(origin.x + x, foot) * size;
                let end = top + vec2(0.0, (0.03 + 0.11 * grow) * size);
                let colour = holo::a(glowing(0.3 + 0.7 * heat), smooth(heat / 0.3) * fade);
                cx.out.fill(&rod(mid + top * u, mid + end * u, 0.035 * size * u), colour);
                cx.out.fill(&circle(mid + end * u, (0.03 + 0.02 * grow) * size * u), colour);
            }
        }
        // (Sparks from the blow: thrown up and out, falling, cooling as they go.)
        for k in 0..22 {
            let n = l.j * 31 + k;
            let s = since / (0.45 + 0.45 * rnd(n, 76));
            if s >= 1.0 {
                continue;
            }
            let way = Vec2::angled(-FRAC_PI_2 + (rnd(n, 77) - 0.5) * 2.8) * (420.0 + 760.0 * rnd(n, 78));
            let from = at + vec2((rnd(n, 79) - 0.5) * wide, down * size * 0.7);
            let pos = |q: f32| from + way * q + vec2(0.0, 1100.0 * q * q);
            cx.out.fill(&rod(mid + pos((since - 0.03).max(0.0)) * u, mid + pos(since) * u, (3.6 * (1.0 - s) + 0.9) * u), holo::a(glowing(1.0 - 0.6 * s), (1.0 - s * s) * fade));
        }
    }
    // (The air over hot iron shimmers.)
    if shimmer > 0.05 {
        let amp = 1.4 * shimmer * u;
        cx.out.sway(&|q| q + vec2((q.y / u * 0.05 + t * 13.0).sin() * amp, 0.0));
    }
}

/// The line in black lacquer rimmed in light, the word being sung white-hot
/// in a bloom of ember with sparks from each blow, a gleam running over each as it comes and over
/// them all now and then, their reflections on the black below. The words to come are engraved lines.
pub(super) fn vinyl(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (gold, deep, ember) = (rgb(cx.look.sung), rgb(cx.look.depth), rgb(cx.look.glow[0]));
    let laid = laid(cx, phrase, cx.face(), true, [(half.x * 1.55).min(1380.0), (half.y * 0.92).min(760.0), 0.94, -0.3 * half.y], None);
    // (The black they stand on mirrors them, from just below the lowest.)
    let floor = laid.iter().map(|l| l.at.y + l.text.reach()[1] * l.size).fold(f32::MIN, f32::max) + 12.0;
    for (k, l) in laid.iter().enumerate() {
        let w = &score.words[l.j];
        let (since, at) = (t - w.from, l.at);
        if since < 0.0 {
            let size = l.size;
            cx.out.outline(&l.text, size * u, holo::a(gold, 0.18 * fade * smooth((t - p.from) / 0.3)), 1.2 * u, 1.0, &|v| Some(mid + (at + v * size) * u));
            continue;
        }
        let now = l.j == word;
        let size = l.size * (1.0 + 0.16 * (1.0 - spring(since, 0.26, 0.6)) + if l.j == word { 0.03 * cx.kick } else { 0.0 });
        let [up, down] = l.text.reach();
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let come = smooth(since / 0.06) * fade;
        if now {
            // (The sung word burns: a bloom of ember behind it, a wider glow on its rim, and sparks from the blow.)
            let c = mid + at * u;
            let wide = l.text.width * size;
            cx.out.haze(holo::a(ember, (0.28 + 0.2 * cx.kick) * come), &|x| ellipse(c, vec2(wide * 0.6, size * 0.65) * (0.4 + 0.9 * x) * u, 24));
            cx.out.outline(&l.text, size * u, holo::a(ember, 0.35 * come), (0.12 * size).min(10.0) * u, 1.0, &onto);
            for i in 0..6 {
                let (dir, speed) = (Vec2::angled(-FRAC_PI_2 + (rnd(l.j * 6 + i, 31) - 0.5) * 2.4), 320.0 + 380.0 * rnd(l.j * 6 + i, 32));
                let head = at + vec2((rnd(l.j * 6 + i, 33) - 0.5) * wide, down * size * 0.4) + dir * speed * (1.0 - (-since * 4.0).exp()) / 4.0 + vec2(0.0, 600.0 * since * since);
                cx.out.stroke(&[mid + head * u, mid + (head - dir * speed * 0.03) * u], false, 2.2 * u, holo::a(holo::mix(ember, Color32::WHITE, (1.0 - since * 2.5).max(0.0)), (1.0 - since / 0.7).max(0.0) * fade));
            }
        }
        let mark = cx.out.mark();
        cx.out.word(&l.text, size * u, holo::a(if now { gold } else { Color32::from_gray(96) }, if now { 0.2 } else { 0.09 } * come), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + vec2(at.x + v.x * size, 2.0 * floor - at.y - v.y * size) * u));
        let (below, reach) = (mid.y + floor * u, (up + down) * size * u * 0.7);
        cx.out.dim(mark, &|q| 1.0 - (q.y - below) / reach);
        // (A rim of gold; within it the lacquer, or the gold, lighter above.)
        cx.out.outline(&l.text, size * u, holo::a(gold, 0.9 * come), (0.045 * size).min(4.5) * u, 1.0, &onto);
        let (top, low) = if now { (Color32::WHITE, holo::mix(ember, deep, 0.5)) } else { (Color32::from_rgb(52, 50, 48), Color32::from_rgb(7, 7, 8)) };
        cx.out.shade = Some(Box::new(move |v: Vec2| holo::mix(top, low, ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0))));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, come), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
        // (The gleam: a slanted band of light across it as it comes, and across all of them now
        // and then, one after another.)
        let pass = if since < 0.6 { since / 0.6 } else { (t * 0.3 - 0.12 * k as f32).fract() * 2.6 };
        if pass < 1.0 {
            let wide = l.text.width * size;
            let c = mid + (at + vec2(mix(-wide / 2.0 - size, wide / 2.0 + size, smooth(pass)), 0.0)) * u;
            let across = Vec2::angled(1.2 + FRAC_PI_2);
            let band = 0.16 * size * u;
            let mark = cx.out.mark();
            cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, if since < 0.6 { 0.55 } else { 0.22 } * come), Blur::None, &|_, _| Some(STILL), &onto);
            cx.out.keep(mark, &|q| band - (q - c).dot(across).abs());
        }
    }
}

/// The colours a wall is painted in before it is painted black.
const PAINTS: [[u8; 3]; 5] = [[0xD8, 0x1E, 0x26], [0xF2, 0x9C, 0x1C], [0x2C, 0x70, 0xDA], [0x30, 0xA2, 0x4E], [0xEC, 0xCC, 0x2C]];

/// Paint It, Black's own: each word is painted on as it is sung, in one broad stroke of colour
/// that lands round and lifts dry, the word light on it (dark on a light paint); a little after, a
/// stroke of glossy black goes over the colour and runs, and only the word is left on it. The
/// words to come wait faintly.
pub(super) fn brushwork(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let (cream, black) = (rgb(cx.look.sung), Color32::from_rgb(14, 14, 16));
    let laid = laid(cx, phrase, cx.face(), true, [(half.x * 1.5).min(1320.0), (half.y * 1.2).min(940.0), 1.3, 0.0], None);
    // (Each word sung so far: its box, its paint, how far that has come, and how far black has.)
    let mut sung = Vec::new();
    for l in &laid {
        let (w, at, size) = (&score.words[l.j], l.at, l.size);
        if t < w.from {
            cx.out.word(&l.text, size * u, holo::a(cream, 0.06 * fade * smooth((t - p.from) / 0.3)), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + v * size) * u));
            continue;
        }
        let [up, down] = l.text.reach();
        let (left, right) = (at.x - l.text.width * size / 2.0, at.x + l.text.width * size / 2.0);
        let after = score.words.get(l.j + 1).filter(|n| n.phrase == w.phrase).map_or(f32::MAX, |n| n.from.max(w.to));
        let cover = smooth((t - after - 0.9) / 0.5);
        let front = mix(left - 0.4 * size, right + 0.6 * size, smooth((t - w.from) / 0.3));
        let reach = if cover > 0.0 { mix(left - 0.8 * size, right + 1.6 * size, cover) } else { f32::MIN };
        sung.push((l, [left, right, at.y - up * size, at.y + down * size], rgb(PAINTS[(l.j - p.first + p.line) % PAINTS.len()]), front, reach, after));
    }
    // (All the colour first, then the black over it, then the words: no stroke covers a word.)
    for (l, [left, right, top, low], paint, front, ..) in &sung {
        let size = l.size;
        brush(cx, l.j, [left - 0.3 * size, right + 0.5 * size, top - 0.2 * size, low + 0.2 * size], *front, *paint, fade, 1.0);
    }
    for (l, [left, right, top, low], _, _, reach, after) in sung.iter().filter(|s| s.4 > f32::MIN) {
        let (size, y1) = (l.size, low + 0.27 * l.size);
        brush(cx, l.j + 5000, [left - 0.6 * size, right + 1.3 * size, top - 0.27 * size, y1], *reach, black, fade, 1.0);
        // (The wet black runs.)
        for d in 0..3 {
            let n = l.j * 7 + d;
            let (x, run) = (mix(*left, *right, rnd(n, 47)), (0.1 + 0.7 * smooth((t - after - 1.2 - 0.5 * rnd(n, 48)) / 2.5)) * size * rnd(n, 49));
            if x < reach - 0.3 * size {
                cx.out.fill(&rod(mid + vec2(x, y1 - 0.08 * size) * u, mid + vec2(x, y1 + run) * u, 0.07 * size * u), holo::a(black, fade));
            }
        }
    }
    // (Each word as far as its paint has come: on the black it is light again.)
    for (l, _, paint, front, reach, _) in &sung {
        let (at, size) = (l.at, l.size);
        let on_paint = if holo::contrast(cream, *paint) < 2.6 { Color32::from_rgb(22, 18, 16) } else { cream };
        let (front, reach) = (mid.x + front * u, mid.x + reach * u);
        for (ink, keep) in [(on_paint, &(|q: Pos2| (front - q.x).min(q.x - reach)) as &dyn Fn(Pos2) -> f32), (holo::mix(cream, black, 0.22), &|q: Pos2| (front - q.x).min(reach - q.x))] {
            let mark = cx.out.mark();
            cx.out.word(&l.text, size * u, holo::a(ink, fade), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + v * size) * u));
            cx.out.keep(mark, keep);
        }
    }
}

/// One stroke of a broad brush over `[left, right, top, low]` (units), laid as far as `front`:
/// bristles run along it in lighter and darker shades of `paint` (as `rough` as it says), with a
/// wet gloss along its upper third where it is rough; it lands round and lifts thin, dry and ragged.
#[allow(clippy::too_many_arguments)]
pub(super) fn brush(cx: &mut Cx, n: usize, [left, right, top, low]: [f32; 4], front: f32, paint: Color32, alpha: f32, rough: f32) {
    const STRANDS: usize = 24;
    let (mid, u, high) = (cx.mid, cx.u, low - top);
    let shade = |k: f32| if k < 0.0 { holo::mix(paint, Color32::BLACK, -k) } else { holo::mix(paint, Color32::WHITE, k) };
    let strand = |i: usize, from: f32, to: f32| -> (f32, f32, f32) {
        let (q, salt) = (i as f32 / STRANDS as f32, n * 53 + i);
        let edge = (q * 2.0 - 1.0).abs();
        let start = left + high * (0.34 * (1.0 - (1.0 - edge * edge).sqrt()) + 0.05 * rnd(salt, 50)) + from;
        let end = (right - rough * high * (0.45 * edge.powi(3) + 0.3 * rnd(salt, 51))).min(front - 0.08 * high * rnd(salt, 52)) - to;
        (start, end, top + high * q)
    };
    let draw = |cx: &mut Cx, (start, end, y): (f32, f32, f32), width: f32, colour: Color32| {
        if end > start {
            let (long, lift) = (end - start, (0.9 * high).min(0.5 * (end - start)));
            cx.out.net(16, 2, &|x, across| {
                let along = x * long;
                let thick = width * (along / (0.5 * width)).min(1.0).sqrt() * (1.0 - 0.8 * smooth((along - long + lift) / lift));
                let at = vec2(start + along, y + 0.012 * high * ((start + along) / high * 3.0 + y).sin() + (across - 0.5) * thick);
                (mid + at * u, holo::a(colour, alpha * (1.0 - 0.45 * smooth((along - long + lift * 0.7) / (lift * 0.7)))))
            });
        }
    };
    for i in 0..=STRANDS {
        draw(cx, strand(i, 0.0, 0.0), high / STRANDS as f32 * 2.0, shade(rough * (0.22 * rnd(n * 53 + i, 53) - 0.14)));
    }
    if rough > 0.5 {
        draw(cx, strand(STRANDS / 4, 0.2 * high, 0.3 * high), high / STRANDS as f32 * 0.9, holo::a(shade(0.45), 0.6));
    }
}

/// ...Baby One More Time's own: every word hits like a punch in a comic, in a burst with its
/// shadow, its dots and its lines of speed, the page shaking; the bursts stay until the line is
/// over.
pub(super) fn pow(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let (letters, deep, until) = (rgb(cx.look.sung), rgb(cx.look.depth), cx.own(phrase, 0).end);
    let (ink, bursts) = (Color32::from_rgb(16, 8, 18), [Color32::from_rgb(255, 226, 62), Color32::from_rgb(252, 248, 242), rgb(cx.look.mark)]);
    let laid = laid(cx, phrase, cx.face(), true, [(half.x * 1.4).min(1240.0), (half.y * 1.2).min(920.0), 1.55, 0.0], Some(3));
    let mut shake = 0.0f32;
    let mut said = Vec::new();
    for l in laid.iter().filter(|l| l.j < until && t >= score.words[l.j].from) {
        let (j, since, size) = (l.j, t - score.words[l.j].from, l.size);
        let [up, down] = l.text.reach();
        let r = vec2(l.text.width * size / 2.0 + 0.3 * size, (up + down) * size / 2.0 + 0.3 * size);
        // (Where a burst's edge is that way: about the word as a box is, not an ellipse.)
        let edge = move |a: f32| {
            let (c, s) = (a.cos(), a.sin());
            vec2(c * r.x, s * r.y) * (c.powi(4) + s.powi(4)).powf(-0.25)
        };
        // (It hits large and turned, and bounces into place, a little off its row.)
        let at = l.at + vec2(0.0, (rnd(j, 69) - 0.5) * 0.14 * size);
        let punch = 1.0 + 0.4 * (1.0 - spring(since, 0.22, 0.42));
        let turn = Rot2::from_angle((rnd(j, 64) - 0.5) * 0.24 + 0.3 * (1.0 - spring(since, 0.3, 0.5)));
        let to = move |v: Vec2| mid + (at + turn * (v * punch)) * u;
        shake = shake.max(1.0 - smooth(since / 0.22));
        if since < 0.4 {
            let s = since / 0.4;
            for i in 0..30 {
                let n = j * 41 + i;
                let a = i as f32 / 30.0 * TAU + 0.15 * rnd(n, 66);
                let (way, r0) = (Vec2::angled(a), edge(a).length() * (1.35 + 0.25 * s));
                let r1 = r0 + (240.0 + 420.0 * rnd(n, 67)) * (0.5 + s);
                let side = vec2(way.y, -way.x) * (3.0 + 6.0 * rnd(n, 68));
                cx.out.fill(&[mid + (at + way * r0 + side) * u, mid + (at + way * r1) * u, mid + (at + way * r0 - side) * u], holo::a(Color32::WHITE, 0.45 * (1.0 - s) * fade));
            }
        }
        let shown: Vec<Pos2> = (0..44).map(|i| to(edge(i as f32 / 44.0 * TAU) * if i % 2 == 0 { 1.2 + 0.22 * rnd(j * 37 + i, 65) } else { 1.0 })).collect();
        cx.out.fill(&shown.iter().map(|q| *q + vec2(16.0, 20.0) * u).collect::<Vec<_>>(), holo::a(ink, 0.8 * fade));
        let paper = bursts[(j - p.first) % bursts.len()];
        cx.out.fill(&shown, holo::a(paper, fade));
        // (Its dots, larger toward the lower right.)
        let (dot, step) = (holo::a(holo::mix(paper, ink, 0.2), fade), 30.0);
        for gy in -(r.y / step) as i32..=(r.y / step) as i32 {
            for gx in -(r.x / step) as i32..=(r.x / step) as i32 {
                let v = vec2(gx as f32 * step + if gy % 2 == 0 { 0.0 } else { step / 2.0 }, gy as f32 * step);
                if (v.x / r.x).powi(4) + (v.y / r.y).powi(4) <= 0.7 {
                    let big = 2.0 + 5.0 * smooth(0.5 + 0.4 * (v.x / r.x + v.y / r.y));
                    cx.out.fill(&(0..10).map(|i| to(v + Vec2::angled(i as f32 / 10.0 * TAU) * big)).collect::<Vec<_>>(), dot);
                }
            }
        }
        cx.out.stroke(&shown, true, 6.0 * u * punch, holo::a(ink, fade));
        said.push((l, to, if paper == letters { Color32::WHITE } else { letters }, punch));
    }
    // (The words over every burst, so none hides another: deep behind, rimmed in ink, in their
    // colour; on a burst of their colour, white.)
    for (l, to, fill, punch) in said {
        let size = l.size;
        for e in (1..=6).rev() {
            let by = vec2(2.2, 2.6) * e as f32;
            cx.out.word(&l.text, size * u, holo::a(deep, fade), Blur::None, &|_, _| Some(STILL), &|v| Some(to(v * size + by)));
        }
        cx.out.outline(&l.text, size * u, holo::a(ink, fade), 0.1 * size * punch * u, 1.0, &|v| Some(to(v * size)));
        cx.out.word(&l.text, size * u, holo::a(fill, fade), Blur::None, &|_, _| Some(STILL), &|v| Some(to(v * size)));
    }
    if shake > 0.0 {
        let by = vec2((t * 97.0).sin(), (t * 71.0).cos()) * 9.0 * shake * u;
        cx.out.sway(&|q| q + by);
    }
}

/// A suit's shape about its middle, `size` high: spades, hearts, diamonds or clubs (0-3).
fn suit(kind: usize, size: f32) -> Vec<Vec<Vec2>> {
    let heart = |down: f32, by: f32| (0..36).map(|k| { let a = k as f32 / 36.0 * TAU; vec2(16.0 * a.sin().powi(3), down * (13.0 * a.cos() - 5.0 * (2.0 * a).cos() - 2.0 * (3.0 * a).cos() - (4.0 * a).cos() + 2.5)) * size / 32.0 + vec2(0.0, by * size) }).collect::<Vec<_>>();
    let stem = |wide: f32| vec![vec2(0.0, 0.08), vec2(wide, 0.5), vec2(-wide, 0.5)].into_iter().map(|v| v * size).collect::<Vec<_>>();
    let ball = |c: Vec2| (0..20).map(|k| (c + Vec2::angled(k as f32 / 20.0 * TAU) * 0.2) * size).collect::<Vec<_>>();
    match kind {
        0 => vec![heart(1.0, -0.08), stem(0.17)],
        1 => vec![heart(-1.0, 0.0)],
        2 => vec![[vec2(0.0, -0.5), vec2(0.37, 0.0), vec2(0.0, 0.5), vec2(-0.37, 0.0)].map(|v| v * size).to_vec()],
        _ => vec![ball(vec2(0.0, -0.22)), ball(vec2(-0.21, 0.08)), ball(vec2(0.21, 0.08)), stem(0.15)],
    }
}

/// Ace of Spades' own: the line dealt face down from above as it begins, a card to each word,
/// each turned over as its word is sung; the last of a line is the ace of spades.
pub(super) fn deal(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let (face, word) = (cx.face(), cx.own(phrase, 0).start);
    let rows = p.n.div_ceil(5).clamp(1, 3);
    let cols = p.n.div_ceil(rows);
    let high = ((half.y * 1.78 - 34.0 * (rows - 1) as f32) / rows as f32).min(((half.x * 1.86 - 26.0 * (cols - 1) as f32) / cols as f32).min(340.0) * 1.4);
    let card = vec2(high / 1.4, high);
    let (paper, red, black, back, gold) = (Color32::from_rgb(246, 242, 232), Color32::from_rgb(198, 22, 34), Color32::from_rgb(18, 18, 20), rgb(cx.look.past), rgb(cx.look.mark));
    let ring: Vec<Vec2> = rounded(Pos2::ZERO, card, card.x * 0.07).into_iter().map(|q| q.to_vec2()).collect();
    for k in 0..p.n {
        let j = p.first + k;
        let w = &score.words[j];
        let (row, col) = (k / cols, k % cols);
        let in_row = (p.n - row * cols).min(cols);
        let target = vec2((col as f32 - (in_row - 1) as f32 / 2.0) * (card.x + 26.0), (row as f32 - (rows - 1) as f32 / 2.0) * (card.y + 34.0)) + vec2(rnd(j, 71) - 0.5, rnd(j, 72) - 0.5) * 12.0;
        // (Dealt face down from the shoe above, one after another as the line begins.)
        let dealt = ((t - p.from + 0.3 - 0.07 * k as f32) / 0.34).min(1.0);
        if dealt <= 0.0 {
            continue;
        }
        let go = 1.0 - (1.0 - dealt).powi(3);
        let from = vec2(0.0, -half.y - card.y);
        let pos = from + (target - from) * go;
        let turn = Rot2::from_angle((rnd(j, 73) - 0.5) * 0.09 + (1.0 - go) * if k % 2 == 0 { 2.4 } else { -2.4 });
        // (Turned over as its word is sung, lifted while it turns.)
        let flip = smooth((t - w.from + 0.05) / 0.17);
        let now = j == word && flip > 0.0;
        let lift = 1.0 + 0.1 * (PI * flip).sin() + 0.07 * (1.0 - go) + if now { 0.04 } else { 0.0 };
        let wide = (PI * flip).cos().abs().max(0.03);
        let to = move |v: Vec2| mid + (pos + turn * vec2(v.x * wide, v.y) * lift) * u;
        let outline: Vec<Pos2> = ring.iter().map(|v| to(*v)).collect();
        let drop = vec2(7.0, 10.0) + vec2(1.0, 1.4) * (40.0 * (1.0 - go) + 120.0 * (lift - 1.0));
        cx.out.fill(&outline.iter().map(|q| *q + drop * u).collect::<Vec<_>>(), holo::a(Color32::BLACK, 0.45 * fade));
        if now {
            let middle = to(Vec2::ZERO);
            cx.out.haze(holo::a(gold, 0.3 * fade), &|x| outline.iter().map(|q| *q + (*q - middle) * 0.14 * x).collect());
        }
        cx.out.fill(&outline, holo::a(paper, fade));
        cx.out.stroke(&outline, true, 1.4 * u, holo::a(Color32::from_rgb(160, 152, 140), fade));
        if flip < 0.5 {
            // (Its back: a lattice of red within a white edge.)
            let inner: Vec<Pos2> = rounded(Pos2::ZERO, card - Vec2::splat(card.x * 0.12), card.x * 0.04).into_iter().map(|q| to(q.to_vec2())).collect();
            cx.out.fill(&inner, holo::a(back, fade));
            let (dark, dx, dy) = (holo::a(holo::mix(back, Color32::BLACK, 0.35), fade), card.x * 0.11, card.x * 0.15);
            let (nx, ny) = ((card.x * 0.38 / dx) as i32, (card.y * 0.4 / dy) as i32);
            for gy in -ny..=ny {
                for gx in -nx..=nx {
                    let c = vec2(gx as f32 * dx + if gy % 2 == 0 { 0.0 } else { dx / 2.0 }, gy as f32 * dy);
                    if c.x.abs() < card.x * 0.38 - dx * 0.4 {
                        cx.out.fill(&[vec2(0.0, -dy * 0.42), vec2(dx * 0.4, 0.0), vec2(0.0, dy * 0.42), vec2(-dx * 0.4, 0.0)].map(|v| to(c + v)), dark);
                    }
                }
            }
            continue;
        }
        // (Its face: rank and suit in two corners, the word across the middle.)
        let last = k + 1 == p.n;
        let kind = if last { 0 } else { (rnd(j, 74) * 4.0) as usize % 4 };
        let ink = if kind == 1 || kind == 2 { red } else { black };
        let rank = if last { "A" } else { ["K", "Q", "J", "10", "9", "7", "5"][(rnd(j, 75) * 7.0) as usize % 7] };
        for sign in [1.0, -1.0] {
            let (c, small) = (vec2(-card.x * 0.38, -card.y * 0.4) * sign, card.x * 0.15);
            cx.out.word(&text(Face::Heavy, rank), small * u, holo::a(ink, fade), Blur::None, &|_, _| Some(STILL), &|v| Some(to(c + v * small * sign)));
            for part in suit(kind, card.x * 0.11) {
                cx.out.fill(&part.iter().map(|v| to(c + (vec2(0.0, card.x * 0.16) + *v) * sign)).collect::<Vec<_>>(), holo::a(ink, fade));
            }
        }
        if last {
            for part in suit(0, card.x * 0.78) {
                cx.out.fill(&part.iter().map(|v| to(*v)).collect::<Vec<_>>(), holo::a(black, 0.1 * fade));
            }
        }
        let said = w.text.to_uppercase();
        let size = (card.x * 0.8 / text(face, &said).width.max(0.1)).min(card.y * 0.2);
        let set = Set { own: cx.fixed(j), ..Set::plain(&said, face) };
        cx.stamp(&set, Stand { size, way: Box::new(move |v| Some(pos + turn * vec2(v.x * size * wide, v.y * size) * lift)), colour: ink, alpha: 1.0 }, 1.0, Blur::None);
    }
}

/// How chrome looks down a capital (0 its top, 1 its foot): a white sky, a dark horizon, a steel
/// floor that takes the ember's warmth (dark ink on a bright ground).
fn chrome(x: f32, warm: Color32, bright: bool) -> Color32 {
    const RAMP: [(f32, f32); 6] = [(0.0, 252.0), (0.34, 196.0), (0.5, 36.0), (0.56, 130.0), (0.78, 218.0), (1.0, 150.0)];
    let k = RAMP.iter().rposition(|(at, _)| *at <= x).unwrap_or(0).min(RAMP.len() - 2);
    let ((a, low), (b, high)) = (RAMP[k], RAMP[k + 1]);
    let g = mix(low, high, ((x - a) / (b - a)).clamp(0.0, 1.0));
    if bright {
        return Color32::from_gray((g * 0.3) as u8 + 8);
    }
    holo::mix(Color32::from_gray(g as u8), warm, 0.5 * smooth((x - 0.52) / 0.4))
}

/// Each word a capital of brushed chrome slammed down on its beat,
/// first larger and from above, landing with a shockwave along the floor and a burst of sparks;
/// the sung word is white-hot in a bloom of ember and the line shakes with the kick. The words
/// to come are engraved lines, those sung stand on the black with their reflections below.
pub(super) fn slam(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half, kick) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half, cx.kick);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let bright = cx.bright();
    let [ember, crimson, gold] = cx.look.glow.map(rgb);
    let ink = if bright { Color32::BLACK } else { Color32::WHITE };
    let hot = holo::mix(rgb(cx.look.sung), ink, 0.6);
    let laid = laid(cx, phrase, Face::Heavy, true, [(half.x * 1.5).min(1360.0), (half.y * 0.9).min(740.0), 0.9, -0.12 * half.y], None);
    let floor = laid.iter().map(|l| l.at.y + l.text.reach()[1] * l.size).fold(f32::MIN, f32::max) + 10.0;
    let shake = vec2((t * 83.0).sin(), (t * 71.0).cos()) * 3.5 * kick;
    for l in &laid {
        let w = &score.words[l.j];
        let (since, at) = (t - w.from, l.at + shake);
        if since < 0.0 {
            let size = l.size;
            cx.out.outline(&l.text, size * u, holo::a(holo::mix(rgb(cx.look.next), ink, 0.3), 0.7 * fade * smooth((t - p.from) / 0.3)), 1.4 * u, 1.0, &|v| Some(mid + (at + v * size) * u));
            continue;
        }
        let now = l.j == word;
        // (The blow: it comes in large and from above, and bounces once.)
        let k = 1.0 - spring(since, 0.2, 0.5);
        let size = l.size * (1.0 + 0.5 * k.max(-0.2));
        let at = at + vec2(0.0, -110.0 * k.max(0.0) * l.size / 200.0);
        let [up, down] = l.text.reach();
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let come = smooth(since / 0.04) * fade;
        let base = vec2(at.x, at.y + down * size * 0.5);
        // (The sung one burns: a bloom behind it.)
        if now {
            let wide = l.text.width * size;
            let c = mid + at * u;
            cx.out.haze(holo::a(ember, (0.3 + 0.25 * kick) * come), &|x| ellipse(c, vec2(wide * 0.62, size * 0.7) * (0.4 + 0.9 * x) * u, 24));
        }
        // (The body: a dark extrusion below and behind, chrome on it, a rim of light about it.)
        let slab = if bright { Color32::from_gray(150) } else { Color32::from_rgb(22, 20, 22) };
        for step in [0.045] {
            cx.out.word(&l.text, size * u, holo::a(slab, come), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + vec2(v.x * size, v.y * size + step * size)) * u));
        }
        let mark = cx.out.mark();
        cx.out.word(&l.text, size * u, holo::a(Color32::from_gray(90), 0.14 * come), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + vec2(at.x + v.x * size, 2.0 * floor - at.y - v.y * size) * u));
        let (below, reach) = (mid.y + floor * u, (up + down) * size * u * 0.7);
        cx.out.dim(mark, &|q| 1.0 - (q.y - below) / reach);
        let warm = if now { holo::mix(ember, Color32::WHITE, 0.3) } else { ember };
        cx.out.shade = Some(Box::new(move |v: Vec2| {
            let x = ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0);
            if now && bright { holo::mix(ember, Color32::BLACK, 0.3 + 0.4 * x) } else if now { holo::mix(holo::mix(hot, Color32::WHITE, 0.6), warm, smooth((x - 0.3) / 0.7)) } else { chrome(x, warm, bright) }
        }));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, (if now { 1.0 } else { 0.94 }) * come), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
        cx.out.outline(&l.text, size * u, holo::a(if now { gold } else { ink }, 0.85 * come), (0.03 * size).min(3.0) * u, 1.0, &onto);
        // (A band of light across it as it lands.)
        let pass = since / 0.35;
        if pass < 1.0 {
            let wide = l.text.width * size;
            let c = mid + (at + vec2(mix(-wide / 2.0 - size, wide / 2.0 + size, smooth(pass)), 0.0)) * u;
            let across = Vec2::angled(1.2 + FRAC_PI_2);
            let band = 0.14 * size * u;
            let mark = cx.out.mark();
            cx.out.word(&l.text, size * u, holo::a(ink, 0.6 * come), Blur::None, &|_, _| Some(STILL), &onto);
            cx.out.keep(mark, &|q| band - (q - c).dot(across).abs());
        }
        // (The shockwave: a flat ring spreading from its foot, and the sparks it throws.)
        if since < 0.55 {
            let e = smooth(since / 0.55);
            let r = vec2(1.0, 0.26) * (l.text.width * size * 0.5 + size * 0.3) * (0.4 + 1.5 * e);
            let ring = |m: f32| (0..40).map(|i| mid + (base + Vec2::angled(i as f32 * TAU / 40.0) * r * m) * u).collect::<Vec<_>>();
            cx.out.stroke(&ring(1.0), true, (4.0 * (1.0 - e) + 1.0) * u, holo::a(ink, 0.7 * (1.0 - e).powf(1.5) * fade));
            cx.out.stroke(&ring(1.25), true, 2.0 * u, holo::a(ember, 0.5 * (1.0 - e) * fade));
        }
        if since < 0.7 {
            let life = since / 0.7;
            let reach = (l.text.width * size).max(size);
            for i in 0..9 {
                let start = base + vec2((rnd(l.j * 9 + i, 21) - 0.5) * reach, 0.0);
                let dir = Vec2::angled(-FRAC_PI_2 + (rnd(l.j * 9 + i, 22) - 0.5) * 2.2);
                let speed = (500.0 + 700.0 * rnd(l.j * 9 + i, 23)) * (0.4 + size / 300.0);
                let head = start + dir * speed * (1.0 - (-since * 4.0).exp()) / 4.0 + vec2(0.0, 700.0 * since * since);
                let tail = head - (dir * speed * (-since * 4.0).exp() + vec2(0.0, 1400.0 * since)) * 0.03;
                let colour = holo::mix(holo::mix(ember, gold, 0.5), Color32::WHITE, (1.0 - life * 1.6).max(0.0));
                cx.out.stroke(&[mid + head * u, mid + tail * u], false, 2.6 * u * (1.0 - 0.5 * life), holo::a(if bright { crimson } else { colour }, (1.0 - life) * fade));
            }
        }
    }
}
