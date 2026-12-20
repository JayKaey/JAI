//! The party lyrics' style of a book and a marker: Highlighter.

use super::*;

/// What stands round the sung line.
const BOOK: &str = "The lamps were lit along the harbour before the boats came in, and nobody spoke for a while. \
A window stood open on the second floor, and the curtain moved whenever a tram went by. By noon the market had \
packed up its crates and the square belonged to the pigeons again. She kept the tickets in a tin with the buttons, \
under the maps and a key that fitted no door they knew. It had rained in the night, so the steps shone and the \
gutters ran for an hour after. Somebody in the house across the yard was learning the piano, always the same eight \
bars. The last bus waited with its doors open until the driver had finished his coffee. On the far side of the \
river the fields began, flat and pale, with one row of poplars. He wrote the date at the top of the page and then \
nothing else for a long time. When the fog lifted they could see the bridge, and after the bridge the hills. ";

/// A page of a book under a lamp: the sung line stands bold in it, the marker follows the voice.
pub(super) fn highlighter(cx: &mut Cx, phrase: usize) {
    let (score, look, t, u, mid, fade) = (cx.score, *cx.look, cx.t, cx.u, cx.mid, cx.fade);
    let p = &score.phrases[phrase];
    let face = Face::Wide;
    let (paper, lit) = if cx.bright() { (Color32::from_rgb(0xD6, 0xDB, 0xE7), rgb(look.sung)) } else { cx.sheet() };
    let type_ = holo::mix(paper, if cx.bright() { Color32::BLACK } else { lit }, 0.5);
    let other = holo::mix(paper, rgb(look.past), 0.5);
    let half = cx.half;
    cx.out.net(40, 14, &|x, y| { let (i, j) = ((x * 39.0).round() as usize, (y * 13.0).round() as usize); let grain = rnd(i, 81) * 0.7 + rnd(i * 14 + j, 83) * 0.3; (mid + vec2((x * 2.0 - 1.0) * half.x, (y * 2.0 - 1.0) * half.y) * u, holo::a(holo::mix(paper, Color32::BLACK, 0.06 * grain), fade)) });
    let words = &score.words[p.first..p.first + p.n];
    let mut width = 0.0;
    let ends: Vec<_> = words.iter().map(|w| {
        let start = width;
        let end = start + text(face, &w.text).width;
        width = end + 0.27;
        (start, end)
    }).collect();
    let long = width - 0.27;
    let read = progress(words, &ends, p.until, t);

    // Keep the entire line in view. Only the bold type needs to shrink for a long word.
    // The camera glides once along the phrase, independent of how fast each word is sung.
    let page = 94.0_f32;
    let size = page.min(1.74 * half.x / long.max(0.1));
    let span = long * size;
    let travel = (half.x * 0.91 - span * 0.5).min(span * 0.21).min(130.0 * (p.until - p.from));
    let finish = words.last().unwrap().to.min(p.until);
    let left = -0.5 * span + travel * (1.0 - 2.0 * smooth((t - p.from) / (finish - p.from).max(0.2)));
    let tilt = Rot2::from_angle(-0.006);
    let on = |v: Vec2| mid + tilt * (v * u);

    // The same printed page keeps moving between phrases. Set whole words, only as far
    // as the edge, so neither the text nor its cached shapes change as the camera moves.
    let book: Vec<_> = BOOK.split_ascii_whitespace().map(|s| text(Face::Book, s)).collect();
    let space = text(Face::Book, " ").width;
    let scroll = (14.0 * t).rem_euclid(book.iter().map(|w| (w.width + space) * page).sum());
    let step = page * 1.06;
    let rows = ((half.y + half.x * 0.006) / step + 0.6) as i32;
    let mut print = [Vec::new(), Vec::new()];
    for r in -rows..=rows {
        let (y, slanted) = (r as f32 * step, (r + 3).rem_euclid(13) > 10 && r.abs() > 2);
        let mut draw = |mut x: f32, direction: f32, mut k: usize| {
            let edge = half.x + 0.006 * y.abs() + 0.25 * page;
            while direction * x < edge {
                let word = &book[k];
                let centre = x + direction * word.width * page * 0.5;
                x += direction * (word.width + space) * page;
                k = if direction > 0.0 { (k + 1) % book.len() } else { (k + book.len() - 1) % book.len() };
                if direction * x > -edge {
                    print[slanted as usize].push((word.as_ref(), on(vec2(centre, y))));
                }
            }
        };
        if r == 0 {
            draw(left - 0.3 * page, -1.0, (phrase * 31 + 5) % book.len());
            draw(left + span + 0.3 * page, 1.0, (phrase * 31 + 6) % book.len());
        } else {
            let k = (r * 47).rem_euclid(book.len() as i32) as usize;
            draw(-half.x - 0.5 * page - scroll, 1.0, k);
        }
    }
    cx.out.print(&print[0], page * u, tilt, 0.0, holo::a(type_, fade));
    cx.out.print(&print[1], page * u, tilt, 0.22, holo::a(other, fade));

    // Clip the two inks to the actual tilted, rounded band, including low letters.
    let pad = read.min(0.12);
    let centre = vec2(left + read * size * 0.5, 0.06 * size);
    let extent = vec2((read * 0.5 + pad) * size, 0.53 * size);
    let radius = (0.36 * size).min(extent.x);
    if read > 0.0 {
        let ring: Vec<Pos2> = rounded(Pos2::ZERO, extent * 2.0, radius).iter().map(|v| on(centre + v.to_vec2())).collect();
        cx.out.fill(&ring, holo::a(rgb(look.mark), 0.94 * fade));
    }
    let inside = |at: Pos2| {
        let delta = (tilt.inverse() * ((at - mid) / u) - centre).abs();
        radius - (delta - extent + Vec2::splat(radius)).max(Vec2::ZERO).length()
    };
    let ink = marker_ink(look);
    for (w, &(from, to)) in words.iter().zip(&ends) {
        let x = left + (from + to) * size * 0.5;
        let draw = |cx: &mut Cx, colour| cx.hued(face, &w.text, size * u, holo::a(colour, fade), &|v| Some(on(vec2(x, 0.0) + v * size)));
        if read == 0.0 || read + pad < from || ink == lit {
            draw(cx, lit);
        } else if read >= to + 0.24 {
            draw(cx, ink);
        } else {
            let mark = cx.out.mark();
            draw(cx, lit);
            cx.out.keep(mark, &|at| -inside(at));
            let mark = cx.out.mark();
            draw(cx, ink);
            cx.out.keep(mark, &inside);
        }
    }
}

/// Keep the theme's ink where it reads well, including on the pale paper preset.
fn marker_ink(look: Look) -> Color32 {
    let (ink, mark) = (rgb(look.on_mark), rgb(look.mark));
    let towards = if holo::contrast(mark, Color32::BLACK) >= 4.5 { Color32::BLACK } else { Color32::WHITE };
    (0..10).map(|k| holo::mix(ink, towards, k as f32 * 0.1)).find(|c| holo::contrast(mark, *c) >= 4.5).unwrap_or(towards)
}

/// A held note uses its full time. Cross the space just before the next onset, even
/// where timestamps overlap, so the first letter starts lighting on that onset.
fn progress(words: &[Word], ends: &[(f32, f32)], until: f32, t: f32) -> f32 {
    let Some(i) = words.partition_point(|w| w.from <= t).checked_sub(1) else { return 0.0 };
    let w = &words[i];
    let mut end = w.to.min(until);
    if let Some(next) = words.get(i + 1) {
        let space = 0.045_f32.min((next.from - w.from) * 0.15);
        end = end.min(next.from - space);
        if t > next.from - space {
            return mix(ends[i].1, ends[i + 1].0, smooth(1.0 - (next.from - t) / space));
        }
    }
    mix(ends[i].0, ends[i].1, ((t - w.from) / (end - w.from).max(0.001)).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric_source::{Line, Lyrics};
    use crate::party_styles::{score, SETS};

    #[test]
    fn highlighter_follows_holds_gaps_overlaps_and_seeks() {
        let line = Line { at: 1.0, text: "I sing again".into(), words: vec![(1.0, 2.5), (3.0, 4.5), (4.0, 4.3)] };
        let lyrics = Lyrics { lines: vec![line], source: "test".into(), placed: true };
        let score = score(&lyrics, &[Kind::Highlighter], 1);
        let words = &score.words;
        let at = |t| progress(words, &[(0.0, 0.4), (0.67, 2.4), (2.67, 5.0)], 5.0, t);
        assert_eq!(at(0.0), 0.0);
        assert!((at((words[0].from + words[0].to) * 0.5) - 0.2).abs() < 0.001);
        assert_eq!(at(2.7), 0.4);
        for (i, start) in [0.0, 0.67, 2.67].into_iter().enumerate() {
            assert_eq!(at(words[i].from), start);
        }
        assert_eq!(at(4.5), 5.0);
        let mut last = 0.0;
        for i in 0..900 {
            let x = at(i as f32 / 180.0);
            assert!((last..=last + 0.06).contains(&x), "{last} to {x}");
            last = x;
        }
        for (_, look) in SETS {
            assert!(holo::contrast(marker_ink(look), rgb(look.mark)) >= 4.5);
        }
    }
}
