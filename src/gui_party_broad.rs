//! The party lyrics' styles of broad, heavy letters: Flex and Broadside.

use super::*;

/// `x` of a word `half` wide to either side, with the letters about `c` broader by `much` and the
/// others giving way for them.
fn swell(x: f32, half: f32, c: f32, much: f32) -> f32 {
    let push = |x: f32| much * 0.45 * ((x - c) / 0.45).tanh();
    x + push(x) - mix(push(-half), push(half), (x + half) / (2.0 * half).max(0.01))
}

/// Broad letters that come narrow and leaning and stretch; a row of them, rows, or two words as
/// large as the screen.
pub(super) fn flex(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    const BROAD: f32 = 1.32;
    let huge = p.n == 2 && score.words[p.first..p.first + 2].iter().all(|w| w.text.chars().count() < 8);
    let a_row = if huge { 1 } else if p.n > 4 { 3 } else { 4 };
    let come = |j: usize| spring(t - score.words[j].from, 0.24, 0.75);
    let row = (word - p.first) / a_row;
    let rows = (1..=row).map(|r| spring(t - score.words[p.first + r * a_row].from, 0.3, 0.9)).sum::<f32>();
    for r in 0..=row {
        let words = p.first + r * a_row..(p.first + (r + 1) * a_row).min(word + 1);
        let stretch = |j: usize| mix(0.55, BROAD, come(j));
        let natural: f32 = (p.first + r * a_row..(p.first + (r + 1) * a_row).min(p.first + p.n)).map(|j| text(Face::Wide, &score.words[j].text).width * BROAD + 0.33).sum();
        let size = (if huge { 500.0 } else if a_row == 3 { 118.0 } else { 135.0f32 }).min(cx.half.x * if huge { 1.72 } else { 1.8 } / natural.max(0.1));
        // (Two short ones as large as leaves the whole of them on the screen.)
        let spot = [-200.0, 225.0][r.min(1)] * (cx.half.y / 500.0).min(1.0);
        let reach = text(Face::WideSlanted, &score.words[p.first + r * a_row].text).reach()[r.min(1)];
        let size = if huge { size.min((cx.half.y - 15.0 - spot.abs()) / reach.max(0.1)) } else { size };
        let y = if huge { spot } else { (r as f32 - rows / 2.0) * 1.04 * size };
        let total: f32 = words.clone().map(|j| (text(Face::Wide, &score.words[j].text).width * stretch(j) + 0.33 * come(j).min(1.0)) * size).sum();
        let mut x = -total / 2.0;
        for j in words {
            let (w, since) = (&score.words[j], t - score.words[j].from);
            let face = if since < 0.35 || huge { Face::WideSlanted } else { Face::Wide };
            let text = text(face, &w.text);
            let (half, broad) = (text.width / 2.0, stretch(j));
            let at = x + half * broad * size;
            x += (text.width * broad + 0.33) * size;
            let colour = if huge { [look.sung, look.third()][r.min(1)] } else if j == word { look.third() } else if r == row { look.sung } else { look.past };
            // (A wave of width runs through a word that is held.)
            let held = (w.to - w.from).max(0.2);
            let much = if j == word && held > 0.45 && !huge { 0.8 * smooth((since - 0.2) / 0.12) * smooth((held + 0.3 - since) / 0.2) } else { 0.0 };
            let c = mix(-half, half, ((since - 0.2) / held * 1.3).fract());
            let tall = size * mix(0.86, 1.0, come(j).min(1.0));
            cx.stamp(&Set { own: Some(j), ..Set::plain(&w.text, face) }, Stand { size, way: Box::new(move |v| Some(vec2(at + swell(v.x, half, c, much) * broad * size, y + v.y * tall))), colour: rgb(colour), alpha: smooth(since / 0.06) }, 1.0, Blur::None);
        }
    }
}

/// A word across the whole screen with its shadow cast in steps, the small ones stuck on it on
/// labels; then the eye swings on to the next.
pub(super) fn broadside(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let word = cx.own(phrase, 0).start;
    let face = cx.face();
    let before = phrase.checked_sub(1).filter(|b| score.phrases[*b].kind == Kind::Broadside);
    // (Every third word and the last of a phrase are large; where each stands on the long wall.)
    let mut large: Vec<(usize, f32, f32, f32)> = Vec::new();
    for q in before.into_iter().chain([phrase]) {
        let p = &score.phrases[q];
        for j in (p.first..p.first + p.n).filter(|j| (j - p.first) % 3 == 0 || j + 1 == p.first + p.n) {
            let width = text(face, &score.words[j].text).width.max(0.1);
            let size = 530.0f32.min(cx.half.x * 1.45 / width);
            let x = large.last().map_or(0.0, |(_, x, size_before, width_before)| x + (size_before * width_before + size * width) / 2.0 + 330.0);
            large.push((j, x, size, width));
        }
    }
    let Some(here) = large.iter().rposition(|l| l.0 <= word) else { return };
    let eye = |t: f32| { let goes = |i: usize| smooth((t - score.words[large[i].0].from + 0.04) / 0.2); vec2((1..=here).map(|i| (large[i].1 - large[i - 1].1) * goes(i)).sum::<f32>(), 0.0) };
    cx.swept(&eye, &|cx, eye| {
        for (i, &(j, x, size, width)) in large.iter().enumerate().take(here + 2) {
            let at = vec2(x - eye.x, -28.0);
            if at.x.abs() - width * size / 2.0 > cx.half.x {
                continue;
            }
            let pop = if i == 0 { mix(0.83, 1.0, spring(t - score.words[j].from, 0.3, 0.65)) } else { 1.0 };
            for k in (1..=4).rev() {
                let shade = holo::mix(rgb(look.depth), rgb(look.ground), [0.0, 0.08, 0.3, 0.55][k - 1]);
                cx.line(face, &score.words[j].text, at + Vec2::splat(8.0 * k as f32), [size * pop, 1.0, 0.0, 0.5], shade);
            }
            cx.said_line(j, face, at, [size * pop, 1.0, 0.0, 0.5], rgb(look.sung), 1.0);
            // (The words between this one and the next large one.)
            for (n, l) in (j + 1..large.get(i + 1).map_or(j + 1, |next| next.0)).enumerate().filter(|(_, l)| *l <= word) {
                let (w, since) = (&score.words[l], t - score.words[l].from);
                let come = mix(1.35, 1.0, spring(since, 0.16, 0.7));
                let wide = text(face, &w.text).width;
                // (At its foot, where the large word is still read.)
                let (spot, turn, size) = if n == 0 { (at + vec2(0.16 * width * size, 0.34 * size + 95.0), 0.07, 165.0f32.min(cx.half.x * 1.1 / wide.max(0.1))) } else { (at + vec2(width * size / 2.0 + 150.0, 30.0), FRAC_PI_2, 130.0) };
                let spot = if n == 0 { spot } else { vec2(spot.x.min(cx.half.x - 110.0 + (at.x - 0.0).max(0.0)), spot.y) };
                let rot = Rot2::from_angle(turn);
                let box_: Vec<Pos2> = rounded(Pos2::ZERO, vec2(wide + 0.62, 1.42) * size * come, 4.0).iter().map(|v| cx.on(spot + rot * v.to_vec2())).collect();
                let alpha = smooth(since / 0.05);
                cx.out.fill(&box_, holo::a(rgb(look.mark), 0.93 * alpha * cx.fade));
                cx.said_line(l, face, spot, [size * come, 1.0, turn, 0.5], rgb(look.on_mark), alpha);
            }
        }
    });
}
