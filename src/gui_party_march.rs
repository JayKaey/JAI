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

/// The words stamped down one to a beat, marching across in strict step, each with a red
/// shadow behind it. The sung word is the whitest; the words to come stand in the same place
/// as faint white and light up as they are sung.
pub(super) fn march(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (white, red, ground) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.ground));
    let laid = steps(cx, phrase, cx.face(), (half.x * 1.4).min(1300.0), (half.y * 1.05).min(860.0));
    let at = |j: usize| t - score.words[j].from;
    // (The line comes in as one, over a quarter of a second.)
    let arrive = smooth((t - p.from) / 0.25) * fade;
    // (A row's rule: from its first word's left to the right of the last one sung, in steps.)
    for row in 0..=laid.last().map_or(0, |l| l.row) {
        let words: Vec<&Step> = laid.iter().filter(|l| l.row == row).collect();
        let (first, size) = (words[0], words[0].size);
        let left = words.iter().map(|l| l.at.x - l.text.width * l.size / 2.0).fold(f32::MAX, f32::min) - 0.3 * size;
        let [_, down] = words.iter().fold([0.0f32, 0.0], |r, l| { let [a, b] = l.text.reach(); [r[0].max(a * l.size), r[1].max(b * l.size)] });
        let right = words.iter().map(|l| (l, at(l.j))).filter(|(_, s)| *s >= 0.0).map(|(l, s)| (l.at.x + l.text.width * l.size / 2.0 + 0.3 * size, s)).fold(None, |r: Option<(f32, f32)>, c| Some(r.map_or(c, |r| if c.0 > r.0 { c } else { r })));
        let Some((right, since)) = right else { continue };
        let (left, right) = (left.max(12.0 - half.x), right.min(half.x - 12.0));
        let grown = left + (right - left) * smooth(since / 0.2);
        let (top, low) = (first.at.y + down + 0.1 * size, first.at.y + down + 0.17 * size);
        let corner = |x: f32, y: f32| mid + vec2(x, y) * u;
        cx.out.fill(&[corner(left, top), corner(grown, top), corner(grown, low), corner(left, low)], holo::a(red, 0.85 * arrive));
    }
    for l in &laid {
        let (size, c, text) = (l.size, l.at, &l.text);
        let sung = smooth(at(l.j) / 0.25);
        let onto = |v: Vec2| Some(mid + (c + v * size) * u);
        // (The shadow grows out from behind the word as it is sung.)
        for e in (1..=6).rev() {
            let by = vec2(0.8, 1.0) * 0.07 * size * e as f32 / 6.0;
            cx.out.word(text, size * u, holo::a(red, sung * arrive), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (c + by + v * size) * u));
        }
        let ink = if l.j == word { white } else { holo::mix(white, ground, 0.14) };
        cx.out.outline(text, size * u, holo::a(ground, sung * arrive), 0.09 * size * u, 1.0, &onto);
        cx.out.word(text, size * u, holo::a(ink, (0.4 + 0.6 * sung) * arrive), Blur::None, &|_, _| Some(STILL), &onto);
    }
}

/// How far the stripes have drifted, in cells: slowly and steadily, a cell in about eight beats.
fn notch(t: f32) -> f32 {
    t / (8.0 * BEAT)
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
/// drift slowly, the rows taking turns to go left and right: one thin row in the
/// verses, three thick in the chorus. In a long break seven low pillars rise slowly above the bottom rows.
pub(super) fn stripes(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let (red, white) = (rgb(cx.look.past), rgb(cx.look.sung));
    // (Smoothed over a second, so the rows change their layout as a slow cross-fade.)
    let strong = (0..9).map(|k| strength(cx, t - 0.125 * k as f32)).sum::<f32>() / 9.0;
    let part = cx.score.part(t);
    let on = |x: f32, y: f32| mid + vec2(x, y) * u;
    let block = |cx: &mut Cx, x0: f32, y0: f32, x1: f32, y1: f32, colour: Color32| cx.out.fill(&[on(x0, y0), on(x1, y0), on(x1, y1), on(x0, y1)], colour);
    let pick = |i: i32| match i.rem_euclid(3) { 0 => Some(red), 1 => Some(white), _ => None };
    let (cell, alpha) = (half.x * 0.34, 0.4 + 0.58 * strong);
    let step = notch(t);
    // Seven ranks recede into the wings. A single light walks down each flank.
    for s in [-1.0, 1.0] {
        for k in 0..7 {
            let x = 1.02 - 0.049 * k as f32;
            let path = [on(s * (x + 0.21) * half.x, -half.y), on(s * x * half.x, 0.0), on(s * (x + 0.21) * half.x, half.y)];
            let light = (0.5 + 0.5 * (step * 2.0 - k as f32 * 0.77).cos()).powi(3);
            cx.out.stroke(&path, false, u * half.x * 0.043, holo::a(if k % 2 == 0 { red } else { white }, alpha * (0.18 + 0.64 * light)));
        }
    }
    for (side, edge) in [(1.0f32, half.y - 8.0), (-1.0, 8.0 - half.y)] {
        let mut inward = 0.0;
        for row in 0..3 {
            let grown = smooth(strong * 3.4 - row as f32 * 0.9);
            let thick = half.y * 0.085 * grown;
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
                // (Kept a little off the screen's edge, where a block would stand cut.)
                let (x0, x1) = ((x + 3.0).max(8.0 - half.x), (x + cell - 3.0).min(half.x - 8.0));
                if x0 < x1 {
                    block(cx, x0, y0, x1, y1, holo::a(colour, alpha));
                }
            }
            inward += thick + 4.0;
        }
    }
    // (In a long break the bottom shows the music: seven pillars, their colours going round.)
    if let Part::Break { long, into } = part {
        // (They rise as the break begins and sink as it ends.)
        let come = smooth(into / 0.5) * smooth((long - into) / 0.4);
        if long > 6.0 && come > 0.0 {
            let wide = 2.0 * half.x / 7.0;
            for k in 0..7 {
                let tall = come * half.y * (0.03 + 0.1 * (0.5 + 0.5 * (t * 0.35 + k as f32 * 0.9).sin()));
                let Some(colour) = pick(k) else { continue };
                let x = -half.x + k as f32 * wide;
                block(cx, (x + 6.0).max(8.0 - half.x), half.y * 0.7, (x + wide - 6.0).min(half.x - 8.0), half.y * 0.7 - tall, holo::a(colour, 0.9));
            }
        }
    }
}
