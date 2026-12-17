//! The party lyrics' styles Silver Type and Iris.

use super::*;

/// Tall narrow capitals of silver on black; a cut, and the next ones stand black on white, or
/// small in a round light before their own grey shadow.
pub(super) fn silver_type(cx: &mut Cx, phrase: usize) {
    let (score, t, u) = (cx.score, cx.t, cx.u);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    // (One or two words to a picture.)
    let letters = |j: usize| score.words[j].text.chars().count();
    let (mut from, mut to, mut g) = (p.first, p.first, 0);
    while to <= word {
        from = to;
        to += if to + 1 < p.first + p.n && letters(to) + letters(to + 1) < 11 { 2 } else { 1 };
        g += 1;
    }
    let (picture, fade, mid, wide) = ((phrase * 2 + g - 1) % 6, cx.fade, cx.mid, cx.half.x / 889.0);
    if picture == 3 {
        cx.ground(holo::a(Color32::from_gray(0xC2), fade));
        cx.out.haze(holo::a(Color32::from_gray(0xFC), fade), &|x| (0..64).map(|k| mid + Vec2::angled(k as f32 * std::f32::consts::TAU / 64.0) * vec2(wide, 1.0) * mix(770.0, 880.0, x) * u).collect());
        let said = cx.said(from..word + 1);
        let size = 138.0f32.min(cx.half.x / text(Face::Plain, &cx.said(from..to)).width.max(0.1));
        let left = -text(Face::Plain, &cx.said(from..to)).width / 2.0;
        cx.blurred(8.0, |cx| { cx.line(Face::Plain, &said, vec2(left * size * 2.8 * 0.64 - 6.0 * (t - score.words[from].from), 0.0), [size * 2.8, 0.64, 0.0, 0.0], Color32::from_gray(0xCE)); });
        cx.line(Face::Plain, &said, vec2(left * size, 0.0), [size, 1.0, 0.0, 0.0], Color32::from_gray(0x1C));
        return;
    }
    let white = picture == 1 || picture == 4;
    cx.ground(holo::a(Color32::from_gray(if white { 0xF9 } else { 0x02 }), fade));
    let set: Vec<String> = (from..to).map(|j| score.words[j].text.to_uppercase()).collect();
    let total: f32 = set.iter().map(|w| text(Face::Didone, w).width + 0.32).sum::<f32>() - 0.32;
    let size = 500.0;
    let narrow = 0.43f32.min(cx.half.x * 1.77 / (total * size).max(1.0));
    // (A short word alone stands in the middle, the others from the left.)
    let mut x = if to - from == 1 && letters(from) < 7 { -total * size * narrow / 2.0 } else { -783.0 * wide };
    let lean = if phrase % 2 == 1 { -0.022 } else { 0.008 };
    for (j, caps) in (from..=word).zip(&set) {
        let text = text(Face::Didone, caps);
        let at = x + text.width * size * narrow / 2.0;
        x += (text.width + 0.32) * size * narrow;
        let since = t - score.words[j].from;
        let each = |l: Letter, _: Vec2| (since > l.i as f32 * 0.05).then_some(STILL);
        let onto = |v: Vec2| { let at = vec2(at + v.x * size * narrow, v.y * size - 22.0); Some(mid + (at + vec2(0.0, at.x * lean)) * u) };
        let own = cx.named(&score.words[j].text, if white { Color32::BLACK } else { Color32::WHITE });
        cx.out.tint = Some(Box::new(move |p| {
            let v = (p - mid) / u;
            let shine = 0.5 + 0.5 * (v.x * 0.0125 + v.y * 0.0045 + t * 0.5).sin();
            let silver = Color32::from_gray(if white { 70.0 * (1.0 - shine) } else { 150.0 + 105.0 * shine } as u8);
            own.map_or(silver, |own| holo::mix(own, silver, 0.35 * shine))
        }));
        let mark = cx.out.mark();
        cx.out.word(&text, size * u, holo::a(Color32::WHITE, 0.75 * fade), Blur::Few, &each, &onto);
        cx.out.soften(mark, 22.0 * u);
        cx.out.word(&text, size * u, holo::a(Color32::WHITE, 0.94 * fade), Blur::None, &each, &onto);
        cx.out.tint = None;
    }
}

/// The words stand about the rim of a ring, the sung one in its middle; the last one ends it in
/// wide capitals below the others.
pub(super) fn iris(cx: &mut Cx, phrase: usize) {
    let (score, look, t, u) = (cx.score, *cx.look, cx.t, cx.u);
    let p = &score.phrases[phrase];
    let own = cx.own(phrase, 4);
    let (word, last) = (own.end - 1, p.first + p.n - 1);
    let ends = if p.n > 2 && word == last { smooth((t - score.words[last].from) / 0.14) } else { 0.0 };
    let place = flow(&score.words, t, p.first, 0.4);
    let round = place - p.first as f32;
    let scale = mix(if cx.half.x < cx.half.y { 0.8 } else { 0.5 }, 1.0, smooth((round - 2.6) / 1.2)) * (cx.half.x / 520.0).min(1.0);
    let (gold, sung, since) = (rgb(look.past), rgb(look.sung), t - p.from);
    let ring = |r: Vec2, turn: f32| (0..72).map(|k| cx.on(Rot2::from_angle(turn) * (Vec2::angled(k as f32 * std::f32::consts::TAU / 72.0) * r))).collect::<Vec<_>>();
    // (A fine double line about the first word, then a broad pale one that grows and turns.)
    let opens = smooth(round);
    let (fine, broad) = ([ring(vec2(200.0, 136.0), -0.55), ring(vec2(206.0, 141.0), -0.52)], ring(vec2(mix(220.0, 440.0 * scale, opens), mix(150.0, 372.0 * scale, opens)), -0.55 - 0.35 * round));
    let drawn = ((72.0 * smooth(since / 0.3)) as usize).min(72);
    for line in fine {
        cx.out.stroke(&line[..drawn], drawn == 72, 1.8 * u, holo::a(gold, 0.75 * (1.0 - opens) * cx.fade));
    }
    let mark = cx.out.mark();
    cx.out.stroke(&broad, true, 16.0 * u, holo::a(gold, 0.11 * opens * (1.0 - ends) * cx.fade));
    cx.out.soften(mark, 9.0 * u);
    if ends < 1.0 {
        // (The one to come waits below, once the ring is full.)
        let coming = (word + 1..=last).take(usize::from(word > p.first + 2 && word + 1 < last + usize::from(p.n < 3)));
        let age = |j: usize| place - j as f32 + 1.0;
        let size = |j: usize| { let wide = text(Face::WideSlanted, &score.words[j].text).width.max(0.1); let size = along(age(j), 0.0, &[125.0, 200.0, 150.0, 105.0, 150.0, 90.0]).min(mix(540.0, 330.0, (age(j) - 1.0).clamp(0.0, 1.0)) / wide); (size, size * wide) };
        // (The rim, an oval, `back` units from its upper right: each stands as far on as those
        // after it are long.)
        let rim = |back: f32| {
            let along = |a: f32| vec2(-330.0 * a.sin(), 215.0 * a.cos());
            let a = (0..24).fold(-0.61, |a, _| a - back / 24.0 / along(a).length());
            (vec2(330.0 * a.cos(), 215.0 * a.sin()), along(a).angle())
        };
        for j in own.clone().chain(coming) {
            let (w, back) = (&score.words[j], (j + 1..=word).map(|k| ((size(k).1 + size(k - 1).1) / 2.0 + 58.0) * smooth((age(k) - 1.0) / 0.6)).sum());
            let (age, size, (onto, bent), out) = (age(j), size(j).0 * scale, rim(back), smooth(age(j) - 1.0));
            let face = if (0.3..1.5).contains(&age) || age > 2.6 { cx.face() } else { Face::WideSlanted };
            let inside = vec2(5.0 * age, mix(172.0, -10.0, age));
            let at = (inside + (onto - inside) * out) * scale;
            let turn = mix(0.03, bent, out);
            let alpha = if j > word { smooth((t - score.words[word].from) / 0.12) } else if j == word && j < p.first + 4 { smooth((t - w.from) / 0.08) } else { 1.0 };
            cx.said_line(j, face, at, [size, 1.0, turn, 0.5], sung, alpha * (1.0 - ends) * (1.0 - smooth(age - 4.0)));
        }
    }
    if ends > 0.0 {
        let caps = score.words[last].text.to_uppercase();
        let size = 132.0f32.min(cx.half.x * 1.5 / text(Face::Wide, &caps).width.max(0.1));
        let mut small: Vec<(usize, f32)> = (p.first.max(last.saturating_sub(3))..last).enumerate().map(|(i, j)| (j, [0.66, 0.46, 0.5][i % 3] * size)).collect();
        let wide = |(j, size): &(usize, f32)| text(Face::Wide, &score.words[*j].text).width * size;
        let gaps = 26.0 * (small.len().max(1) - 1) as f32;
        let fits = ((cx.half.x * 1.84 - gaps) / small.iter().map(wide).sum::<f32>().max(1.0)).min(1.0);
        small.iter_mut().for_each(|one| one.1 *= fits);
        let mut x = -(small.iter().map(wide).sum::<f32>() + gaps) / 2.0;
        for one in &small {
            cx.blurred(4.0 * (1.0 - ends), |cx| { cx.line(Face::Wide, &score.words[one.0].text, vec2(x, -0.36 * size), [one.1, 1.0, 0.0, 0.0], holo::a(sung, ends)); });
            x += wide(one) + 26.0;
        }
        let text = text(Face::Wide, &caps);
        let come = t - score.words[last].from;
        cx.blurred(9.0 * (1.0 - smooth(come / 0.35)), |cx| cx.spell(Some(last), &text, &|l, mid| Some((vec2(mid.x * size, 0.42 * size + mid.y * size), size, 0.0, rgb(look.third()), smooth((come - 0.025 * l.i as f32) / 0.12)))));
        let (mid, u, fade) = (cx.mid, cx.u, cx.fade);
        cx.out.outline(&text, size * 0.94 * u, holo::a(holo::mix(rgb(look.third()), rgb(look.ground), 0.35), smooth((come - 0.25) / 0.2) * fade), 1.6 * u, 1.0, &|v| Some(mid + vec2(v.x * size, 0.42 * size + v.y * size * 0.94) * u));
    }
}
