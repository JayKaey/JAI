//! The party lyrics' styles that set words like a compositor: Hinge and Typeset.

use super::*;

/// Wide flat words on one another; then the wall folds, and the next ones stand on the other side
/// of the corner, each slamming in below the last.
pub(super) fn hinge(cx: &mut Cx, phrase: usize) {
    let (score, look) = (cx.score, *cx.look);
    let word = cx.own(phrase, 0).start;
    // (Four phrases to a pair of walls, then a new one.)
    let run = (0..=phrase).rev().take_while(|q| score.phrases[*q].kind == Kind::Hinge).count().max(1) - 1;
    let start = &score.phrases[phrase - run % 4];
    let (first, flat, face) = (start.first, start.first + start.n, cx.face());
    // (The second phrase opens the corner, however long its first word is.)
    let left = |j: usize| j < flat || j > flat && score.words[j].text.chars().count() > 7;
    let opens = (flat..=word).find(|j| !left(*j)).map_or(f32::MAX, |j| score.words[j].from);
    let (zoom, edge, caps) = ((cx.half.x / 889.0).min(1.0), cx.half.y - 30.0, |j: usize| score.words[j].text.to_uppercase());
    let place = |j: usize, t: f32| -> Way {
        let come = |k: usize| spring(t - score.words[k].from, 0.3, 0.72);
        // (With every word on the right wall all before it goes back by a fifth.)
        let after = |k: usize| 0.8f32.powf((k + 1..=word).filter(|i| !left(*i)).map(|i| come(i).min(1.0)).sum::<f32>());
        let open = smooth((t - opens + 0.08) / 0.5);
        let swing = (flat..=word).filter(|k| left(*k) && score.words[*k].from > opens).map(|k| smooth((t - score.words[k].to + 0.12) / 0.14) * (1.0 - smooth((t - score.words[k].to - 0.06) / 0.16))).fold(0.0, f32::max);
        let rows = |j: usize| -> f32 { (first..j).filter(|k| !left(*k)).map(|k| 252.0 * after(k) * come(k)).sum() };
        let top = -rows(word + 1) / 2.0;
        // (As near as leaves every row on the screen.)
        let zoom = zoom * (880.0 / (rows(word + 1) * zoom * open).max(880.0));
        let grown = come(flat - 1);
        let (slope, narrow) = (mix(mix(0.2, 0.5, smooth((t - opens) / 1.2)), 0.1, swing) * open, mix(1.0, mix(0.8, 1.2, swing), open));
        let scale = mix(1.0, 0.6, open) * after(first);
        let sized = |k: usize| match k {
            _ if k + 1 == flat => vec2(1590.0, 237.0) * mix(0.35, 1.0, come(k)),
            _ if k < flat => vec2(510.0, 62.0) * vec2(1.0, come(k)),
            _ => { let then = 0.6 * 0.8f32.powi((flat..k).filter(|i| !left(*i)).count() as i32); vec2(560.0, 92.0) / then * come(k) }
        };
        let above = |j: usize| (first..j).filter(|k| left(*k)).map(|k| sized(k).y * 1.13).sum::<f32>();
        // (A high left wall stands higher, so that the foot of it is still on the screen.)
        let foot = (first..=word).filter(|k| left(*k)).map(|k| (above(k) + sized(k).y + sized(k).x * slope) * scale).fold(0.0, f32::max);
        let corner = vec2(mix(mix(273.0, 777.0, grown), -210.0, open) + 560.0 * swing, mix(-75.0, top, open).min(edge / zoom - foot));
        let wide = text(face, &caps(j)).width.max(0.1);
        if left(j) {
            let (size, above) = (sized(j), above(j));
            Box::new(move |v| { let s = (0.5 - v.x / wide) * size.x * scale; Some((corner + vec2(-s * narrow, (above + (v.y / 0.8 + 0.5) * size.y) * scale + s * slope)) * zoom) })
        } else {
            let high = 232.0 * after(j) * come(j);
            let long = (wide / 0.7 * high * 0.64).min(900.0);
            let y = rows(j);
            Box::new(move |v| { let s = (v.x / wide + 0.5) * long; Some((corner + vec2(s * (1.0 - 0.72 * swing), (y + (v.y / 0.8 + 0.5) * high) * (1.0 - 0.00016 * s) + s * 0.17)) * zoom) })
        }
    };
    let held = cx.held(word);
    for j in first..=word {
        let caps = caps(j);
        let (sung, ground) = (rgb(look.sung), rgb(look.ground));
        let colour = if j == word { sung } else { holo::mix(sung, ground, 0.12) };
        let set = Set { own: Some(j), ..Set::plain(&caps, face) };
        let stand = |t: f32| Stand { size: 100.0, way: place(j, t), colour, alpha: if j == word { 1.0 } else { 1.0 - 0.62 * held } };
        // (Only the word that slams in is smeared.)
        if j == word && cx.t - score.words[j].from < 0.3 {
            cx.show(&set, |t| (t >= score.words[j].from).then(|| stand(t)));
        } else {
            cx.stamp(&set, stand(cx.t), 1.0, Blur::None);
        }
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
