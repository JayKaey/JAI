//! The party lyrics' styles that are lines of type: Glide and Script.

use super::*;

/// The words of a phrase in two parts of about one length, pair after pair where it is long:
/// where each pair begins, where its second part does, and where it ends.
fn pairs(score: &Score, phrase: usize) -> Vec<[usize; 3]> {
    let p = &score.phrases[phrase];
    let (ends, half) = (p.first + p.n, p.first + p.n.div_ceil(2));
    let letters = |from: usize, to: usize| score.words[from..to].iter().map(|w| w.text.chars().count()).sum::<usize>() as i32;
    let groups = if p.n > 4 { vec![(p.first, half), (half, ends)] } else { vec![(p.first, ends)] };
    groups.into_iter().map(|(from, to)| [from, (from + 1..to).min_by_key(|cut| (letters(from, *cut) - letters(*cut, to)).abs()).unwrap_or(to), to]).collect()
}

/// The first part large and pale; it makes way and pales as the second comes, heavy, below it.
pub(super) fn glide(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let word = cx.own(phrase, 0).start;
    let all = pairs(score, phrase);
    let pale = holo::mix(rgb(look.ground), rgb(look.sung), 0.75);
    for (i, [from, cut, to]) in all.iter().copied().enumerate().filter(|(_, pair)| pair[0] <= word) {
        let (first, second, face) = (cx.said(from..cut), cx.said(cut..to), cx.face());
        let (starts, joins) = (score.words[from].from, if cut < to { score.words[cut].from } else { f32::MAX });
        let leaves = all.get(i + 1).map_or(f32::MAX, |next| score.words[next[0]].from);
        if t > leaves + 0.25 {
            continue;
        }
        let k = phrase * 2 + i;
        let turn = (0.035 + 0.075 * rnd(k, 61)) * if k % 2 == 0 { -1.0 } else { 1.0 };
        let sized = |face: Face, words: &str, size: f32| size.min(cx.half.x * 1.5 / text(face, words).width.max(0.1));
        let (light, heavy) = (sized(Face::Book, &first, 250.0), sized(face, &second, 290.0));
        let up = move |t: f32| 130.0 * smooth((t - leaves) / 0.2);
        let shows = move |t: f32, from: f32| smooth((t - from) / 0.08) * (1.0 - smooth((t - leaves) / 0.2));
        let joined = move |t: f32| spring(t - joins, 0.55, 0.95);
        let colour = holo::mix(rgb(look.sung), pale, smooth((t - joins) / 0.35));
        cx.line(Face::Book, &first, vec2(-8.0, mix(0.0, -250.0, joined(t)) - 14.0 * (t - starts) - up(t)), [light * mix(0.25, 1.0, spring(t - starts, 0.3, 0.9)), 1.0, turn * 0.7, 0.5], holo::a(colour, shows(t, starts)));
        if t > joins {
            cx.line(face, &second, vec2(mix(140.0, -5.0, joined(t)), mix(300.0, 150.0, joined(t)) - 8.0 * (t - joins) - up(t)), [heavy * mix(0.28, 1.0, joined(t)), 1.0, turn, 0.5], holo::a(rgb(look.third()), shows(t, joins)));
        }
    }
}

/// The phrase typed in lines of monospaced type with a thin caret, wrapped in two where it is long.
pub(super) fn script(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let face = Face::Wide;
    let em = |from: usize, to: usize| text(face, &cx.said(from..to)).width;
    let longest = (p.first..p.first + p.n).map(|j| em(j, j + 1)).fold(0.1, f32::max);
    // (A line is as wide as the screen allows at a large size; a long phrase is cut in about two.)
    let room = (cx.half.x * 1.7 / 85.0).max(longest);
    let room = if p.n > 3 { room.min(em(p.first, p.first + p.n) * 0.62).max(longest) } else { room };
    let mut lines: Vec<(usize, usize)> = vec![(p.first, p.first + 1)];
    for j in p.first + 1..p.first + p.n {
        let line = lines.last_mut().expect("one line at least");
        if em(line.0, j + 1) <= room { line.1 = j + 1 } else { lines.push((j, j + 1)) }
    }
    let widest = lines.iter().map(|l| em(l.0, l.1)).fold(0.1, f32::max);
    let size = 100.0f32.min(cx.half.x * 1.7 / widest);
    let (high, x0) = (size * 1.2, -widest * size / 2.0);
    let top = -high * (lines.len() as f32 - 1.0) / 2.0;
    // (The caret stands at the end of the line being typed and fades slowly in and out.)
    let live = lines.iter().rposition(|l| score.words[l.0].from <= t).unwrap_or(0);
    let last = p.first + p.n - 1;
    let caret = (0.55 + 0.35 * (t * std::f32::consts::PI).sin()) * (1.0 - smooth((t - score.words[last].to - 0.3) / 0.4));
    for (i, &(from, to)) in lines.iter().enumerate() {
        let (shown, y) = (cx.typed(from..to), top + i as f32 * high);
        let reach = cx.line(face, &shown, vec2(x0, y), [size, 1.0, 0.0, 0.0], rgb(look.sung));
        if i == live {
            let bar = rounded(cx.on(vec2(x0 + reach + 0.12 * size, y)), vec2(0.06, 0.8) * size * cx.u, 0.4);
            cx.out.fill(&bar, holo::a(rgb(look.mark), caret * cx.fade));
        }
    }
}
