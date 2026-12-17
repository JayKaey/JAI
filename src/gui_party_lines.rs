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

/// The first part large and light; it makes way and pales as the second comes, heavy, below it.
pub(super) fn glide(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let word = cx.own(phrase, 0).start;
    let all = pairs(score, phrase);
    let pale = holo::mix(rgb(look.ground), rgb(look.sung), 0.5);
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
        let (light, heavy) = (sized(Face::Light, &first, 322.0), sized(face, &second, 375.0));
        let up = move |t: f32| 130.0 * smooth((t - leaves) / 0.2);
        let shows = move |t: f32, from: f32| smooth((t - from) / 0.08) * (1.0 - smooth((t - leaves) / 0.2));
        let joined = move |t: f32| spring(t - joins, 0.55, 0.95);
        let colour = holo::mix(rgb(look.sung), pale, smooth((t - joins) / 0.35));
        cx.line(Face::Light, &first, vec2(-8.0, mix(8.0, -290.0, joined(t)) - 14.0 * (t - starts) - up(t)), [light * mix(0.25, 1.0, spring(t - starts, 0.3, 0.9)), 1.0, turn * 0.7, 0.5], holo::a(colour, shows(t, starts)));
        if t > joins {
            cx.line(face, &second, vec2(mix(140.0, -5.0, joined(t)), mix(315.0, 172.0, joined(t)) - 8.0 * (t - joins) - up(t)), [heavy * mix(0.28, 1.0, joined(t)), 1.0, turn, 0.5], holo::a(rgb(look.third()), shows(t, joins)));
        }
    }
}

/// A word in small letters. (A Turkish \u{130} becomes an i and a loose dot, which fell on the next letter.)
fn small(word: &str) -> String {
    word.to_lowercase().replace('\u{307}', "")
}

/// A piece of the line of code: what it says, in what, and the word it stands for.
type Piece = (String, Face, Color32, usize);

/// A phrase as a line of code: a comment, a call with its last word, or a chain.
fn code(cx: &Cx, phrase: usize) -> Vec<Piece> {
    let (p, look) = (&cx.score.phrases[phrase], cx.look);
    let (sung, ground) = (rgb(look.sung), rgb(look.ground));
    let (sign, inner, way) = (holo::mix(sung, ground, 0.35), holo::mix(sung, rgb(look.past), 0.55), phrase % 3);
    let mut line = Vec::new();
    for j in p.first..p.first + p.n {
        let (w, last) = (&cx.score.words[j], j + 1 == p.first + p.n);
        let colour = if way == 0 { holo::mix(sung, ground, 0.25) } else if way == 1 && last { inner } else if j == p.first && w.text.chars().count() < 3 { rgb(look.third()) } else { sung };
        let mut put = |said: &str, face: Face, colour: Color32| line.push((said.to_string(), face, colour, j));
        if way == 0 && j == p.first {
            put("// ", Face::Wide, colour);
        }
        if way == 1 && last && p.n > 1 {
            put("(", Face::Wide, sign);
        }
        if let Some(symbol) = cx.symbol(w) {
            put(symbol, Face::Symbols, colour);
        }
        put(&small(&w.text), Face::Wide, colour);
        put(match (way, last) { (0, false) => " ", (0, true) => "", (1, true) if p.n > 1 => ")", (_, true) => ";", _ if way == 1 && j + 2 == p.first + p.n => "", _ => "." }, Face::Wide, sign);
    }
    line
}

/// The words typed as a line of code, those before it above, smaller and out of focus.
pub(super) fn script(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let since = t - score.phrases[phrase].from;
    for back in (0..=phrase.min(3)).rev().filter(|back| score.phrases[phrase - back].kind == Kind::Script) {
        let line = code(cx, phrase - back);
        let slot = if back == 0 { 0.0 } else { back as f32 - 1.0 + spring(since, 0.35, 0.95) };
        let wide = |(said, face, _, _): &Piece| text(*face, said).width * if *face == Face::Symbols { 0.85 } else { 1.0 };
        let total: f32 = line.iter().map(wide).sum();
        let size = 90.0f32.min(cx.half.x * 1.66 / (total + 0.6)) * along(slot, 0.0, &[1.0, 0.58, 0.5, 0.45]);
        let (y, alpha) = (along(slot, 0.0, &[72.0, -40.0, -145.0, -225.0]), along(slot, 0.0, &[1.0, 0.5, 0.22, 0.0]));
        let (mut x, mut typing) = (-total * size / 2.0, false);
        cx.blurred(along(slot, 0.0, &[0.0, 2.2, 5.0, 8.0]), |cx| {
            for piece in &line {
                let (said, face, colour, j) = piece;
                let (w, word) = (&score.words[*j], small(&score.words[*j].text));
                let n = word.chars().count();
                let typed = if back > 0 { n } else { ((t - w.from) / (w.to - w.from).clamp(0.04, 0.05 * n as f32) * n as f32).clamp(0.0, n as f32) as usize };
                typing |= typed < n && t > w.from;
                let own = *said == word;
                // (What comes before a word stands as soon as it begins, what follows it when it is typed.)
                let shown: String = if own { said.chars().take(typed).collect() } else if typed >= n || (t > w.from && (*face == Face::Symbols || said.starts_with(['/', '(']))) { said.clone() } else { String::new() };
                if shown.is_empty() {
                    continue;
                }
                let small = if *face == Face::Symbols { 0.85 } else { 1.0 };
                x += cx.line(*face, &shown, vec2(x, y), [size * small, 1.0, 0.0, 0.0], holo::a(*colour, alpha));
            }
        });
        if back == 0 {
            let blink = if typing || (t * 1.9).fract() < 0.5 { 1.0 } else { 0.45 };
            let block = rounded(cx.on(vec2(x + 0.3 * size, y)), vec2(0.5, 0.92) * size * cx.u, 0.1);
            cx.out.fill(&block, holo::a(rgb(look.mark), blink * cx.fade));
            let last = score.phrases[phrase].first + score.phrases[phrase].n - 1;
            let done = smooth((t - score.words[last].to) / 0.2);
            cx.line(Face::Wide, &format!("// {}:{:02}", t as u32 / 60, t as u32 % 60), vec2(0.0, y + 0.95 * size), [size * 0.25, 1.0, 0.0, 0.5], holo::a(rgb(look.sung), 0.4 * done));
        }
    }
}
