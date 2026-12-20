//! The party lyrics' styles with a camera: Stomp and Follow Focus.

use super::*;

/// Quick landings at three scales. The last impact hangs behind the new word.
pub(super) fn stomp(cx: &mut Cx, phrase: usize) {
    let (score, t, face) = (cx.score, cx.t, cx.face());
    let word = cx.own(phrase, 0).start;
    for j in cx.near(2, 0).filter(|&j| word - j <= 2) {
        let (w, age) = (&score.words[j], word - j);
        let since = t - w.from;
        let retreat = if age > 0 { smooth((t - score.words[j + 1].from) / 0.13) } else { 0.0 };
        let dir = if j / 3 % 2 == 0 { 1.0 } else { -1.0 };
        let (x, y, em, tilt, ink) = match j % 3 {
            0 => (0.0, -235.0, 156.0, 0.0, cx.look.past),
            1 => (-0.11, 72.0, 368.0, -0.16, cx.look.mark),
            _ => (-0.38, 278.0, 220.0, 0.09, cx.look.sung),
        };
        let size = (em * mix(1.24, 1.0, smooth(since / 0.09))).min(cx.half.x * 1.79 / text(face, &w.text).width.max(0.1));
        let extent = (cx.half.x * 0.92 - size * text(face, &w.text).width / 2.0).max(0.0);
        let at = vec2((dir * x * cx.half.x).clamp(-extent, extent), y + retreat * 18.0);
        let alpha = mix(1.0, if age == 2 { 0.08 } else { 0.2 }, retreat);
        cx.blurred(3.0 * retreat, |cx| cx.said_line(j, face, at, [size, 1.0, dir * tilt, 0.5], rgb(ink), alpha));
    }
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
        let width = text(face, &score.words[j].text).width;
        let near = if far { mix(77.0, 86.0, smooth(at.x / 5.0)) } else { mix(165.0, 215.0, rnd(j, 71)) };
        let near = near.min(cx.half.x * 1.68 / width.max(0.1));
        let left = (-cx.half.x * 0.45).min(cx.half.x * 0.88 - (at.x + width).min(long) * near);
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
        let colour = holo::mix(holo::mix(rgb(look.mark), rgb(look.sung), done), rgb(look.past), gone);
        let alpha = smooth((since + 0.04) / 0.11) * (1.0 - 0.42 * gone);
        let stands = rot * (vec2(at.x + (1.0 - come) * 0.1, at.y - eye[2] + (1.0 - come) * 0.12) * near + vec2(eye[1], mix(-109.0, 25.0, smooth(eye[2]))));
        if stands.y.abs() > cx.half.y + 140.0 || stands.x > cx.half.x * 1.1 || alpha <= 0.0 {
            continue;
        }
        let soft = (1.0 - come) * 3.0 + gone * 2.0 + whip * 3.0;
        cx.blurred(if soft > 0.6 { soft } else { 0.0 }, |cx| cx.said_line(j, face, stands, [near * size, 1.0, eye[3], 0.0], colour, alpha));
    }
}
