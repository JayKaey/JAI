//! The party lyrics' styles that set words like a compositor: Hinge and Typeset.

use super::*;

/// Where each word of a phrase sung so far stands when the whole phrase is set large in a few
/// lines (`caps` in capitals): the word, the middle of it and its size.
pub(super) fn rows(cx: &Cx, phrase: usize, caps: bool) -> Vec<(usize, Vec2, f32)> {
    let (score, face) = (cx.score, cx.face());
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let said: Vec<String> = (p.first..p.first + p.n).map(|j| if caps { score.words[j].text.to_uppercase() } else { score.words[j].text.to_string() }).collect();
    let refs: Vec<&str> = said.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    // (No line is a headline of its own: at most 25% of the height.)
    for (range, size, y) in block(face, &refs, cx.half.x * 1.7, 560.0f32.min(cx.half.y * 1.3), 1.15) {
        let size = size.min(250.0);
        let left = -text(face, &refs[range.clone()].join(" ")).width * size / 2.0;
        for k in range.clone().filter(|k| p.first + k <= word) {
            let before = if k > range.start { text(face, &format!("{} ", refs[range.start..k].join(" "))).width } else { 0.0 };
            out.push((p.first + k, vec2(left + (before + text(face, refs[k]).width / 2.0) * size, y), size));
        }
    }
    out
}

/// The phrase set large in a few lines; the wall they stand on folds from one lean to the other
/// with every phrase, and each word slides in along it.
pub(super) fn hinge(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let (p, word, face) = (&score.phrases[phrase], cx.own(phrase, 0).start, cx.face());
    // (Leaning one way for one phrase and the other for the next, over about half a second.)
    let side = if phrase % 2 == 0 { 1.0 } else { -1.0 };
    let slope = 0.07 * side * (2.0 * smooth((t - p.from) / 0.6) - 1.0);
    let (sung, ground) = (rgb(look.sung), rgb(look.ground));
    for (j, mid, size) in rows(cx, phrase, true) {
        let come = smooth((t - score.words[j].from) / 0.25);
        let at = mid - vec2(side * size * 0.5 * (1.0 - come), 0.0);
        let colour = if j == word { sung } else { holo::mix(sung, ground, 0.12) };
        let held = if j == word { 1.0 } else { 1.0 - 0.38 * cx.held(word) };
        let shear = flat(at, size, 0.0);
        let way: Way = Box::new(move |v| shear(v).map(|q| q + vec2(0.0, (q.x - at.x) * slope)));
        cx.stamp(&Set { own: Some(j), ..Set::plain(&score.words[j].text.to_uppercase(), face) }, Stand { size, way, colour, alpha: come * held }, 1.0, Blur::None);
    }
}

/// Thin type on a soft black pill while the others run by; then a heavy word in a selection that
/// opens over it; or each word alone and small in the middle.
pub(super) fn typeset(cx: &mut Cx, phrase: usize) {
    let (score, look, t, u) = (cx.score, *cx.look, cx.t, cx.u);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (i, w, face) = (word - p.first, &score.words[word], cx.face());
    let (since, sung, mark) = (t - w.from, rgb(look.sung), rgb(look.mark));
    let boxed = if phrase % 4 == 2 && p.n > 2 { p.n - 2 } else { p.n - 1 };
    let half = cx.half.x;
    let sized = move |face: Face, words: &str, size: f32, room: f32| size.min(half * room / text(face, words).width.max(0.1));
    if phrase % 2 == 1 {
        let size = sized(face, &w.text, 105.0, 1.6);
        let typed: String = w.text.chars().take(1 + (since / 0.03) as usize).collect();
        let left = -text(face, &w.text).width * size / 2.0;
        cx.line(face, &typed, vec2(left, 0.0), [size * mix(1.12, 1.0, smooth(since / 0.12)), 1.0, 0.0, 0.0], sung);
    } else if i < boxed {
        let (pill, word_colour) = if cx.bright() { (Color32::BLACK, sung) } else { (mark, rgb(look.on_mark)) };
        let size = sized(Face::Light, &w.text, 114.0, 1.5);
        let wide = (text(Face::Light, &w.text).width * size + 60.0).max(470.0);
        let (mid, fade) = (cx.on(vec2(0.0, 8.0)), cx.fade);
        cx.out.haze(holo::a(pill, fade), &|x| rounded(mid, (vec2(wide, 170.0) + Vec2::splat(190.0 * x - 100.0)) * u, (34.0 + 90.0 * x) * u));
        cx.line(Face::Light, &w.text, vec2(260.0 * (1.0 - spring(since, 0.2, 0.9)) - 10.0 * since, 10.0), [size, 1.0, 0.0, 0.5], word_colour);
        // (The other words run through a window beside it.)
        let others: String = score.words[p.first..p.first + p.n].iter().enumerate().filter(|(k, _)| *k != i).map(|(_, w)| format!("{} ", w.text)).collect();
        let (from, to) = if i % 2 == 0 { (-cx.half.x * 0.95, -wide / 2.0 - 90.0) } else { (wide / 2.0 + 90.0, cx.half.x * 0.95) };
        if to - from > 120.0 {
            let room = 480.0f32.min(to - from);
            let x = if i % 2 == 0 { from } else { to - room };
            let loop_ = text(Face::Plain, &others).width.max(0.5) * 84.0;
            let line = others.repeat((room / loop_) as usize + 2);
            let (mark, left, right) = (cx.out.mark(), cx.on(vec2(x, 0.0)).x, cx.on(vec2(x + room, 0.0)).x);
            cx.line(Face::Plain, &line, vec2(x - loop_ + (t * 300.0) % loop_, -80.0), [84.0, 1.0, 0.0, 0.0], rgb(look.past));
            // (It comes out of nothing at one side of it and goes into nothing at the other.)
            cx.out.dim(mark, &|at| smooth((at.x - left) / (90.0 * u)) * smooth((right - at.x) / (90.0 * u)));
        }
    } else {
        let two = p.n - boxed > 1;
        for j in p.first + boxed..=word {
            let (w, since) = (&score.words[j], t - score.words[j].from);
            let y = if !two { 0.0 } else if j == p.first + boxed { -72.0 } else { 78.0 };
            let size = sized(face, &w.text, 138.0, 1.5);
            let long = text(face, &w.text).width * size;
            let big = smooth((since - 0.08) / 0.12);
            if j == word {
                // (The selection opens from the left as the word is sung.)
                let over = smooth((since - 0.1) / (w.to - w.from - 0.1).clamp(0.12, 0.5));
                let (left, tall) = (-long / 2.0 - 42.0, size * 1.12);
                let right = mix(left, long / 2.0 + 42.0, over);
                let shown = smooth((since - 0.1) / 0.05);
                cx.slab(vec2((left + right) / 2.0, y), vec2(right - left, tall), [0.0, 0.0], holo::a(mark, 0.34 * shown));
                for (x, end) in [(left, -0.5), (right, 0.5)] {
                    cx.slab(vec2(x, y), vec2(5.0, tall), [0.0, 0.0], holo::a(mark, shown));
                    cx.slab(vec2(x, y + end * tall), Vec2::splat(19.0), [9.0, 0.0], holo::a(mark, shown));
                }
            }
            let typed: String = w.text.chars().take(1 + (since / 0.025) as usize).collect();
            cx.line(face, &typed, vec2(-long * mix(0.5, 1.0, big) / 2.0, y), [size * mix(0.5, 1.0, big), 1.0, 0.0, 0.0], sung);
        }
    }
}
