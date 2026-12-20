//! Seven Nation Army's own show (`party_shows`): its style and what stands behind it.

use super::*;
use crate::party_styles::Part;
use std::rc::Rc;

/// One beat of the riff (s): a hundred and twenty-four to the minute.
const BEAT: f32 = 60.0 / 124.0;

/// A word of the phrase: which word of the song it is, its letters, where its middle stands
/// (units), how large it is, and the row it stands in.
struct Step {
    j: usize,
    text: Rc<Text>,
    at: Vec2,
    size: f32,
    row: usize,
}

/// The words of `phrase` in capitals as a block about the middle, at most `wide` by `high`.
fn steps(cx: &Cx, phrase: usize, face: Face, wide: f32, high: f32) -> Vec<Step> {
    let p = &cx.score.phrases[phrase];
    let said: Vec<String> = cx.score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(words.len());
    for (row, (range, size, y)) in block(face, &words, wide, high, 1.2).into_iter().enumerate() {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            out.push(Step { j: p.first + i, text: own, at: vec2(x, y), size, row });
        }
    }
    out
}

/// Black letters on a light colour, white ones on a dark one.
fn on(ground: Color32) -> Color32 {
    if u32::from(ground.r()) * 3 + u32::from(ground.g()) * 6 + u32::from(ground.b()) > 1300 { Color32::BLACK } else { Color32::WHITE }
}

/// The words stamped down one to a beat, marching across in strict step: each drops from above
/// and lands hard with a red shadow behind it (black, in the chorus, where a red slab runs under
/// the row, one step longer with every word). The sung word is the whitest; the words to come
/// wait as outlines.
pub(super) fn march(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let (chorus, word) = (p.chorus, cx.own(phrase, 0).start);
    let (white, red, ground) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.ground));
    let laid = steps(cx, phrase, cx.face(), (half.x * 1.4).min(1300.0), (half.y * 1.05).min(860.0));
    let (shadow, fill_on_slab) = if chorus { (Color32::BLACK, on(red)) } else { (red, white) };
    let at = |j: usize| t - score.words[j].from;
    // (A row's slab: from its first word's left to the right of the last one stamped, in steps.)
    for row in 0..=laid.last().map_or(0, |l| l.row) {
        let words: Vec<&Step> = laid.iter().filter(|l| l.row == row).collect();
        let (first, size) = (words[0], words[0].size);
        let left = words.iter().map(|l| l.at.x - l.text.width * l.size / 2.0).fold(f32::MAX, f32::min) - 0.3 * size;
        let [up, down] = words.iter().fold([0.0f32, 0.0], |r, l| { let [a, b] = l.text.reach(); [r[0].max(a * l.size), r[1].max(b * l.size)] });
        let right = words.iter().map(|l| (l, at(l.j))).filter(|(_, s)| *s >= 0.0).map(|(l, s)| (l.at.x + l.text.width * l.size / 2.0 + 0.3 * size, s)).fold(None, |r: Option<(f32, f32)>, c| Some(r.map_or(c, |r| if c.0 > r.0 { c } else { r })));
        let Some((right, since)) = right else { continue };
        let (left, right) = (left.max(12.0 - half.x), right.min(half.x - 12.0));
        let grown = left + (right - left) * smooth(since / 0.07);
        let (top, low) = if chorus { (first.at.y - up - 0.14 * size, first.at.y + down + 0.14 * size) } else { (first.at.y + down + 0.1 * size, first.at.y + down + 0.17 * size) };
        let corner = |x: f32, y: f32| mid + vec2(x, y) * u;
        cx.out.fill(&[corner(left, top), corner(grown, top), corner(grown, low), corner(left, low)], holo::a(red, (if chorus { 0.96 } else { 0.85 }) * fade));
    }
    let mut shock = 0.0f32;
    let mut drawn = Vec::new();
    for l in &laid {
        let (since, size, c) = (at(l.j), l.size, l.at);
        if since < 0.0 {
            let (text, w) = (&l.text, 1.6 * u);
            cx.out.outline(text, size * u, holo::a(rgb(cx.look.next), 0.8 * fade * smooth((t - p.from) / 0.25)), w, 1.0, &|v| Some(mid + (c + v * size) * u));
            continue;
        }
        // (It falls from above and lands hard: bigger and higher until then, its shadow long.)
        let s = (since / 0.09).min(1.0);
        let lift = (1.0 - s).powi(2);
        shock = shock.max((1.0 - since / 0.12).max(0.0).powi(2));
        drawn.push((l, size * (1.0 + 0.45 * lift), 0.07 * size * (1.0 + 5.0 * lift) * if l.j == word { 1.3 } else { 1.0 }, smooth(since / 0.03)));
    }
    for (l, size, off, show) in &drawn {
        let (c, text) = (l.at, &l.text);
        for e in (1..=6).rev() {
            let by = vec2(0.8, 1.0) * *off * e as f32 / 6.0;
            cx.out.word(text, size * u, holo::a(shadow, show * fade), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (c + by + v * *size) * u));
        }
    }
    for (l, size, _, show) in &drawn {
        let (c, text, since) = (l.at, &l.text, at(l.j));
        let onto = |v: Vec2| Some(mid + (c + v * *size) * u);
        let ink = if l.j == word { if chorus { fill_on_slab } else { white } } else { holo::mix(if chorus { fill_on_slab } else { white }, ground, 0.14) };
        cx.out.outline(text, size * u, holo::a(ground, show * fade), 0.09 * size * u, 1.0, &onto);
        cx.out.word(text, size * u, holo::a(ink, show * fade), Blur::None, &|_, _| Some(STILL), &onto);
        // (A square runs out from the landing and is gone.)
        if since < 0.28 {
            let (wide, reach) = (text.width * l.size / 2.0, text.reach());
            let grow = (0.1 + since * 1.6) * l.size;
            let (x0, x1, y0, y1) = (c.x - wide - grow, c.x + wide + grow, c.y - reach[0] * l.size - grow, c.y + reach[1] * l.size + grow);
            let ring = [vec2(x0, y0), vec2(x1, y0), vec2(x1, y1), vec2(x0, y1)].map(|v| mid + v * u);
            cx.out.stroke(&ring, true, 2.4 * u, holo::a(if chorus { Color32::WHITE } else { red }, 0.7 * (1.0 - since / 0.28) * fade));
        }
    }
    // (The whole picture takes the blow.)
    if shock > 0.0 {
        let by = vec2(0.0, 7.0 * shock * u);
        cx.out.sway(&|q| q + by);
    }
}

/// Which step of the riff the song is at: the whole beats so far, and the way a notch is taken
/// (a quick spring).
fn notch(t: f32) -> f32 {
    let beat = (t / BEAT).floor();
    beat - 1.0 + spring(t - beat * BEAT, 0.16, 0.9)
}

/// How hard the song plays at `t` (0-1): an intro that builds, quiet verses, a chorus at full,
/// a long break loud, an outro that dies away.
fn strength(cx: &Cx, t: f32) -> f32 {
    match cx.score.part(t) {
        Part::Intro { left } => 0.2 + 0.5 * (1.0 - (left / 8.0).min(1.0)),
        Part::Verse => 0.38,
        Part::Chorus => 1.0,
        Part::Break { long, .. } => if long > 6.0 { 0.9 } else { 0.55 },
        Part::Outro { since } => 0.4 * (1.0 - since / 6.0).max(0.0),
    }
}

/// Broad bands of red, white and black along the top and the bottom, rows of blocks that each
/// move one notch on every beat, the rows taking turns to go left and right: one thin row in the
/// verses, three thick in the chorus. Seven squares stand at the sides, one lit to each beat of
/// the riff. In a long break seven pillars rise from the bottom with the music.
pub(super) fn stripes(cx: &mut Cx) {
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let (red, white) = (rgb(cx.look.past), rgb(cx.look.sung));
    let strong = (0..3).map(|k| strength(cx, t - 0.2 * k as f32)).sum::<f32>() / 3.0;
    let part = cx.score.part(t);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let block = |cx: &mut Cx, x0: f32, y0: f32, x1: f32, y1: f32, colour: Color32| cx.out.fill(&[on(x0, y0), on(x1, y0), on(x1, y1), on(x0, y1)], colour);
    let pick = |i: i32| match i.rem_euclid(3) { 0 => Some(red), 1 => Some(white), _ => None };
    let (cell, alpha) = (half.x * 0.34, 0.4 + 0.58 * strong);
    let step = notch(t);
    for (side, edge) in [(1.0f32, half.y - 8.0), (-1.0, 8.0 - half.y)] {
        let mut inward = 0.0;
        for row in 0..3 {
            let grown = smooth(strong * 3.4 - row as f32 * 0.9);
            let thick = half.y * 0.085 * grown * (1.0 + 0.06 * kick);
            if thick < 1.0 {
                break;
            }
            let way = if row % 2 == 0 { 1.0 } else { -1.0 };
            // (The pattern repeats every three cells, so the shift wraps.)
            let shift = (step * cell * way).rem_euclid(3.0 * cell);
            let (y0, y1) = (edge - side * inward, edge - side * (inward + thick));
            for i in -(half.x / cell).ceil() as i32 - 3..=(half.x / cell).ceil() as i32 + 3 {
                let Some(colour) = pick(i + row * 2) else { continue };
                let x = i as f32 * cell + shift;
                let flash = if colour == red { 0.12 * kick } else { 0.0 };
                // (Kept a little off the screen's edge, where a block would stand cut.)
                let (x0, x1) = ((x + 3.0).max(8.0 - half.x), (x + cell - 3.0).min(half.x - 8.0));
                if x0 < x1 {
                    block(cx, x0, y0, x1, y1, holo::a(holo::mix(colour, Color32::WHITE, flash), alpha));
                }
            }
            inward += thick + 4.0;
        }
    }
    // (Seven squares, as many as the notes of the riff, one lit to each beat.)
    let lit = ((t / BEAT).floor() as i32).rem_euclid(7);
    let side = half.y * 0.07;
    for sign in [-1.0f32, 1.0] {
        for k in 0..7 {
            let (x, y) = (sign * (half.x - side * 0.9), (k as f32 - 3.0) * side * 1.75);
            let (a, b) = ((x - side / 2.0, y - side / 2.0), (x + side / 2.0, y + side / 2.0));
            if k == lit {
                block(cx, a.0, a.1, b.0, b.1, holo::a(if sign > 0.0 { red } else { white }, (0.5 + 0.5 * strong).min(1.0)));
            } else {
                cx.out.stroke(&[on(a.0, a.1), on(b.0, a.1), on(b.0, b.1), on(a.0, b.1)], true, 1.6 * u, holo::a(white, 0.14 + 0.18 * strong));
            }
        }
    }
    // (In a long break the bottom shows the music: seven pillars, their colours going round.)
    if let Part::Break { long, into } = part {
        // (They rise as the break begins and sink as it ends.)
        let come = smooth(into / 0.5) * smooth((long - into) / 0.4);
        if long > 6.0 && come > 0.0 {
            let wide = 2.0 * half.x / 7.0;
            for k in 0..7 {
                let tall = come * half.y * (0.05 + 0.4 * cx.loud(k as f32 / 6.0).powf(0.8));
                let Some(colour) = pick(k - step.floor() as i32) else { continue };
                let x = -half.x + k as f32 * wide;
                block(cx, (x + 6.0).max(8.0 - half.x), half.y * 0.6, (x + wide - 6.0).min(half.x - 8.0), half.y * 0.6 - tall, holo::a(colour, 0.9));
            }
        }
    }
}
