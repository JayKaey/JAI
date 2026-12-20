//! The party lyrics' styles with a camera: Stomp and Follow Focus.

use super::*;

/// Three words to a picture, small, huge and middling, each letter popping out of a dot; the eye
/// whips on to the next picture.
pub(super) fn stomp(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let word = cx.own(phrase, 0).start;
    let face = cx.face();
    let before = phrase.checked_sub(1).filter(|b| score.phrases[*b].kind == Kind::Stomp);
    let pictures: Vec<(usize, usize)> = before.into_iter().chain([phrase]).flat_map(|q| { let p = &score.phrases[q]; (p.first..p.first + p.n).step_by(3).map(move |first| (first, (first + 3).min(p.first + p.n))) }).collect();
    let Some(here) = pictures.iter().rposition(|p| p.0 <= word) else { return };
    let apart = cx.half.x * 2.0 + 500.0;
    let eye = |t: f32| vec2((1..=here).map(|i| smooth((t - score.words[pictures[i].0].from + 0.06) / 0.2)).sum::<f32>() * apart, 0.0);
    let (half, dim) = (cx.half.x, 1.0 - 0.8 * cx.held(word));
    cx.swept(&eye, &|cx, eye| {
        for (i, &(first, end)) in pictures.iter().enumerate().take(here + 1) {
            let off = i as f32 * apart - eye.x;
            if off.abs() >= apart {
                continue;
            }
            let wide = |j: usize, size: f32, room: f32| size.min(room / text(face, &score.words[j].text).width.max(0.1));
            let (beside, lean) = (first % 2 == 1 && end - first > 1, if first % 4 < 2 { -0.175 } else { 0.2 });
            let small = wide(first, 150.0, half * 0.8);
            let huge = if first + 1 < end { wide(first + 1, 330.0, half * if beside { 1.15 } else { 1.48 }) } else { 0.0 };
            let long = if first + 1 < end { text(face, &score.words[first + 1].text).width * huge } else { 0.0 };
            for j in first..end.min(word + 1) {
                let (w, text) = (&score.words[j], text(face, &score.words[j].text));
                let (at, size, turn, colour) = match j - first {
                    0 if end - first == 1 => (vec2(0.0, 0.0), wide(j, 330.0, half * 1.6), lean, look.third()),
                    0 if beside => (vec2(-half * 0.9 + text.width * small / 2.0, -215.0), small, 0.0, look.past),
                    0 => (vec2(0.0, -245.0), small, 0.0, look.past),
                    1 if beside => (vec2(half * 0.9 - long / 2.0, -150.0), huge, lean, look.third()),
                    1 => (vec2(if end - first > 2 { long / 2.0 - half * 0.9 } else { 0.0 }, 105.0), huge, lean, look.third()),
                    _ if beside => (vec2(-half * 0.2, 225.0), wide(j, 190.0, half * 1.2), -lean * 0.7, look.sung),
                    _ => { let left = long - half * 0.87; let size = wide(j, 170.0, (half * 0.9 - left).max(half * 0.4)); (vec2(left.min(half * 0.9 - text.width * size) + text.width * size / 2.0, 60.0), size, -lean * 0.75, look.sung) }
                };
                let (rot, alpha) = (Rot2::from_angle(turn), if j == word { 1.0 } else { dim });
                cx.spell(Some(j), &text, &|l, mid| {
                    let since = t - w.from - l.i as f32 * 0.035;
                    let pop = if since < -0.035 { return None } else { 0.07 + 0.93 * spring(since, 0.18, 0.62) };
                    Some((vec2(off, 0.0) + at + rot * (mid * size), size * pop, turn, rgb(colour), alpha))
                });
            }
        }
    });
}

/// A page of lines that the eye follows from close by: the next word is out of focus until it is
/// sung, what is done turns gold behind it.
pub(super) fn follow_focus(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let word = cx.own(phrase, 0).start;
    let face = cx.face();
    // (Two phrases to a page; those of the page before it are gold.)
    let nth = |q: usize| score.phrases[..q].iter().rev().take_while(|p| p.kind == Kind::FollowFocus).count();
    let page_of = |q: usize| nth(q) / 2;
    let turned = phrase - (nth(phrase) % 2);
    let first = turned - nth(turned).min(2);
    // (Where each word stands on the page, in ems: its left end, its line, its size, its line's width.)
    let mut page: Vec<(usize, usize, Vec2, f32, f32)> = Vec::new();
    let mut line = 0.0;
    for q in first..=phrase {
        let p = &score.phrases[q];
        let (mut x, mut from) = (0.0, page.len());
        for j in p.first..p.first + p.n {
            let n = score.words[j].text.chars().count();
            let size = if n > 8 { 0.76 } else { 1.0 };
            let wide = text(face, &score.words[j].text).width * size;
            if x > 0.0 && x + wide > 9.5 {
                (x, line) = (0.0, line + 1.0);
                from = page.len();
            }
            page.push((j, q, vec2(x, line), size, 0.0));
            x += wide + 0.26;
            for w in &mut page[from..] {
                w.4 = x - 0.26;
            }
        }
        line += 1.06;
    }
    // (The camera goes on with every word: how near it is, where it looks, how it leans.)
    let mut eye = [0.0; 4];
    for (i, &(j, q, at, _, _)) in page.iter().enumerate().filter(|(_, w)| w.0 <= word) {
        let long = page.iter().filter(|l| l.0 <= word + 6 && (l.2.y - at.y).abs() < 2.3).map(|l| l.4).fold(0.1, f32::max);

        let far = nth(q) == 0 && at.y == 0.0;
        // (Near enough to read, far enough for the whole line.)
        let near = if far { 130.0 } else { mix(165.0, 215.0, rnd(j, 71)) }.min(cx.half.x * 1.76 / long.max(0.1));
        let left = if far { -long * near / 2.0 } else { (-cx.half.x * 0.56).min(cx.half.x * 0.88 - long * near) };
        let to = [near.ln(), left, at.y, if far { 0.0 } else if q % 2 == 0 { 0.05 } else { -0.055 }];
        let go = if i == 0 { 1.0 } else { smooth((t - score.words[j].from + 0.08) / 0.42) };
        for (now, to) in eye.iter_mut().zip(to) {
            *now = mix(*now, to, go);
        }
    }
    let (near, rot) = (eye[0].exp(), Rot2::from_angle(eye[3]));
    let whip = if turned > first { let since = t - score.phrases[turned].from; smooth((since + 0.08) / 0.1) * (1.0 - smooth((since - 0.08) / 0.16)) } else { 0.0 };
    for &(j, q, at, size, _) in &page {
        let (w, since) = (&score.words[j], t - score.words[j].from);
        let come = smooth(since / 0.3);
        let done = smooth((t - w.to + 0.04) / 0.1);
        let gone = if page_of(q) < page_of(phrase) { smooth((t - score.phrases[turned].from) / 0.15) } else { 0.0 };
        let colour = holo::mix(holo::mix(rgb(look.third()), rgb(look.sung), done), rgb(look.past), gone);
        // (What is still to come is there, out of focus, as soon as its phrase is.)
        let alpha = mix(0.2 * smooth((t - score.phrases[q].from) / 0.3), 1.0, come) * (1.0 - 0.42 * gone);
        let stands = rot * (vec2(at.x + (1.0 - come) * 0.1, at.y - eye[2] + (1.0 - come) * 0.12) * near + vec2(eye[1], 25.0));
        if stands.y.abs() > cx.half.y + 140.0 || stands.x > cx.half.x * 1.1 || alpha <= 0.0 {
            continue;
        }
        let soft = (1.0 - come) * 15.0 + gone * 4.5 + whip * 9.0;
        cx.blurred(if soft > 0.4 { soft } else { 0.0 }, |cx| cx.said_line(j, face, stands, [near * size, 1.0, eye[3], 0.0], colour, alpha));
    }
}
