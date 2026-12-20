//! The party lyrics' styles that set words like a compositor: Hinge and Typeset.

use super::*;

/// Two faces of a fold share the same vertical edge. As the next phrase takes the
/// other face, the previous stack recedes with that edge instead of sliding through it.
pub(super) fn hinge(cx: &mut Cx, phrase: usize) {
    let (score, t, face) = (cx.score, cx.t, cx.face());
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let side = if phrase % 2 == 0 { -1.0 } else { 1.0 };
    let enter = spring(t - p.from, 0.46, 0.88);
    let opening = phrase == 0;
    let pivot = side * cx.half.x * mix(0.25, if opening { -0.51 } else { -0.15 }, enter);
    let rise = (flow(&score.words, t, p.first, 0.32) - p.first as f32).clamp(0.0, (word - p.first) as f32);
    let seam = (rise * if opening { 23.0 } else { 92.0 }).min(246.0);
    for j in cx.near(7, 0).filter(|&j| j <= word) {
        let w = &score.words[j];
        let old = w.phrase < phrase;
        if w.phrase + 1 < phrase || (if old { p.first } else { word + 1 }) - j > 4 { continue }
        let name = w.text.to_uppercase();
        let width = text(face, &name).width.max(0.1);
        let direction = if old { -side } else { side };
        let age = if old { (p.first - 1 - j) as f32 + 1.6 * enter } else { (rise - (j - p.first) as f32).max(0.0) };
        let arrive = spring(t - w.from, 0.32, 0.8);
        let depth = if opening { 0.55f32 } else { 0.78f32 }.powf(age);
        let size = (if opening { 205.0 } else { 323.0 }) * depth;
        let stretch = if opening { 1.34 } else if old { 0.75 - 0.32 * enter } else { 0.75 };
        let size = size.min(cx.half.x * 1.4 / (width * stretch)) * mix(0.72, 1.0, arrive);
        let pitch = if opening { 0.10 * rise.min(1.0) } else if old { 0.52 * enter } else { 0.26 * (rise + 0.5).min(1.0) };
        let x = if opening { mix(-side * width * size * stretch / 2.0, pivot, rise.min(1.0)) } else { pivot };
        let y = seam - (if opening { 273.0 } else { 724.0 }) * (1.0 - depth) - if old { rise * 60.0 } else { 0.0 };
        let way: Way = Box::new(move |v| {
            let along = (width / 2.0 + direction * v.x) * size * stretch;
            let scale = 1.0 / (1.0 + along / if opening { 6200.0 } else { 2100.0 });
            Some(vec2(x + direction * along * scale, y + (v.y * size + along * pitch) * scale))
        });
        let alpha = smooth((t - w.from) / 0.07) * mix(1.0, 0.33, smooth(age)) * (1.0 - smooth((age - 3.0) / 1.5));
        cx.stamp(&Set { own: Some(j), ..Set::plain(&name, face) }, Stand { size, way, colour: rgb(cx.look.sung), alpha }, 1.0, Blur::None);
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
