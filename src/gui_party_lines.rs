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
    // Fairy uses its original two-line composition when 3D is unavailable.
    let (font, top, bottom, rise, speed, drop, ink, lightness) = if score.phrases[phrase].kind == Kind::World {
        (Face::Book, 250.0, 290.0, -250.0, 14.0, 150.0, look.third(), 0.75)
    } else {
        (Face::Light, 334.0, 315.0, -206.0, 10.0, 208.0, look.mark, 0.46)
    };
    let pale = holo::mix(rgb(look.ground), rgb(look.sung), lightness);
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
        let (light, heavy) = (sized(font, &first, top), sized(face, &second, bottom));
        let up = move |t: f32| 130.0 * smooth((t - leaves) / 0.2);
        let shows = move |t: f32, from: f32| smooth((t - from) / 0.08) * (1.0 - smooth((t - leaves) / 0.2));
        let joined = move |t: f32| spring(t - joins, 0.55, 0.95);
        let colour = holo::mix(rgb(look.sung), pale, smooth((t - joins) / 0.35));
        cx.line(font, &first, vec2(-8.0, mix(0.0, rise, joined(t)) - speed * (t - starts) - up(t)), [light * mix(0.25, 1.0, spring(t - starts, 0.3, 0.9)), 1.0, turn * 0.7, 0.5], holo::a(colour, shows(t, starts)));
        if t > joins {
            cx.line(face, &second, vec2(mix(140.0, -5.0, joined(t)), mix(300.0, drop, joined(t)) - 8.0 * (t - joins) - up(t)), [heavy * mix(0.28, 1.0, joined(t)), 1.0, turn, 0.5], holo::a(rgb(ink), shows(t, joins)));
        }
    }
}

/// Short, lowercase statements are typed at the caret. Keep the last two statements in the
/// depth of field, and stop at a break. Measure the complete line so typing never reflows it.
pub(super) fn script(cx: &mut Cx, phrase: usize) {
    let (score, t, face) = (cx.score, cx.t, Face::Wide);
    let first = score.words[cx.near(24, 0).start].phrase.max(phrase.saturating_sub(2));
    let up = smooth((t - score.phrases[phrase].from) / 0.22);
    for q in first..=phrase {
        let p = &score.phrases[q];
        let age = (phrase - q) as f32;
        let mut tokens = Vec::new();
        let mut width = 0.0;
        for i in 0..p.n {
            let w = &score.words[p.first + i];
            let prefix = match i {
                0 if q == first && q == 0 => "// ",
                0 => "",
                2 if q % 2 == 1 => "(",
                _ => ".",
            };
            let suffix = if i + 1 < p.n || q == 0 { "" } else if q % 2 == 1 && i >= 2 { ");" } else { ";" };
            let token = format!("{prefix}{}{suffix}", w.text.to_lowercase());
            let symbol = cx.symbol(w);
            width += text(face, &token).width + if symbol.is_some() { 1.0 } else { 0.0 };
            tokens.push((token, symbol));
        }
        let size = 94.0f32.min(cx.half.x * 1.72 / (width + 0.55));
        let y = 84.0 - 120.0 * if q == phrase { 0.0 } else { age - 1.0 + up };
        let depth = if q == phrase { 0.0 } else { age - 1.0 + up };
        let alpha = 0.32f32.powf(depth);
        cx.blurred(5.5 * depth, |cx| {
            let mut x = -width * size * 0.5;
            for (i, (token, symbol)) in tokens.iter().enumerate() {
                let j = p.first + i;
                if score.words[j].from > t { break }
                let ink = rgb(if i % 3 == 2 { cx.look.mark } else { cx.look.sung });
                if let Some(sign) = symbol {
                    let at = vec2(x + size * 0.48, y);
                    cx.stamp(&cx.sign(sign), Stand { size, way: flat(at, size * 0.8, 0.0), colour: ink, alpha }, 1.0, Blur::None);
                    x += size;
                }
                let n = (score.progress(j, t) * 1.45 * token.chars().count() as f32) as usize;
                let visible: String = token.chars().take(1 + n).collect();
                x += cx.line(face, &visible, vec2(x, y), [size, 1.0, 0.0, 0.0], holo::a(ink, alpha));
            }
            if q == phrase {
                let caret = vec2(x + 0.27 * size, y);
                cx.slab(caret, vec2(0.44, 0.84) * size, [0.0, 0.0], holo::a(rgb(cx.look.mark), 0.83 + 0.17 * (t * 6.0).sin()));
            }
        });
    }
}
