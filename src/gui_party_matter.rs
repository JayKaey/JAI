//! The party lyrics' styles whose letters are made of something: Tide, Stardust, Swing, Neon
//! Sign and Equaliser.

use super::*;
use std::f32::consts::TAU;

/// The word stands in the sea, which rises through its letters as it is sung, and sinks before
/// the next as far as there is time for: between quick words it only heaves. It ebbs away as the
/// singing rests. (It fell to the ground for every word and was cut short by the next one: Sir,
/// 2026-12-17.)
pub(super) fn tide(cx: &mut Cx, phrase: usize) {
    let (score, look, t, half) = (cx.score, *cx.look, cx.t, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let w = &score.words[word];
    let set = Set { own: cx.bare(word), ..cx.word(word, false) };
    let size = cx.fit(&set, 430.0, (half.x * 1.6).min(1420.0));
    let (sung, past, depth, ground, crest) = (rgb(look.sung), rgb(look.past), rgb(look.depth), rgb(look.ground), holo::mix(rgb(look.mark), Color32::WHITE, 0.35));
    // (How high it is: from where the last word left it, it sinks and rises over this one.)
    let risen = |j: usize, t: f32, before: f32| {
        let w = &score.words[j];
        let long = (w.to - w.from).clamp(0.2, 1.6);
        let low = before.min((1.1 - 1.4 * long).clamp(0.0, 0.8));
        mix(before, low, smooth((t - w.from) / (0.45 * long).min(0.4))).max(mix(low, 1.0, smooth((t - w.from) / long)))
    };
    let last = phrase.checked_sub(1).map(|i| &score.phrases[i]).filter(|last| last.kind == Kind::Tide && p.from - last.until < 0.01);
    let first = last.map_or(p.first, |last| last.first).max(word.saturating_sub(6));
    let before = (first..word).fold(0.0, |before, j| risen(j, score.words[j + 1].from, before));
    let ebbs = if score.phrases.get(phrase + 1).is_some_and(|n| n.from - p.until < 0.01) { 0.0 } else { smooth((t - p.until + 1.1) / 1.0) };
    let risen = risen(word, t, before) * (1.0 - ebbs);
    let level = mix(size * 0.36 + 60.0, -size * 0.36 - 45.0, risen);
    let sea = move |x: f32, back: f32| level + 17.0 * (x * 0.0062 + t * 2.4 + back).sin() + 10.0 * (x * 0.0131 - t * 3.3 + 2.0 * back).sin() - 16.0 * back;
    let water = |cx: &mut Cx, back: f32, colour: Color32, top: f32, low: f32| {
        let (mid, u, fade) = (cx.mid, cx.u, cx.fade);
        cx.out.net(90, 14, &|x, y| {
            let x = (x * 2.0 - 1.0) * half.x * 1.06;
            let from = sea(x, back);
            // (The light comes from above and is soon lost.)
            (mid + vec2(x, mix(from, half.y * 1.08, y * y)) * u, holo::a(colour, mix(low, top, (-5.5 * y * y).exp()) * fade))
        });
    };
    let edge = |cx: &mut Cx, back: f32, width: f32, colour: Color32| {
        let line: Vec<Pos2> = (0..=90).map(|k| { let x = (k as f32 / 45.0 - 1.0) * half.x * 1.06; cx.on(vec2(x, sea(x, back))) }).collect();
        cx.out.stroke(&line, false, width * cx.u, holo::a(colour, cx.fade));
    };
    let behind = holo::mix(ground, depth, 0.85);
    water(cx, 1.2, behind, 0.6, 0.0);
    edge(cx, 1.2, 3.0, holo::a(behind, 0.8));
    let size = size * mix(0.8, 1.0, spring(t - w.from, 0.24, 0.7));
    let stand = |colour: Color32, alpha: f32| Stand { size, way: flat(Vec2::ZERO, size, 0.0), colour, alpha: alpha * smooth((t - w.from) / 0.05) };
    cx.stamp(&Set { own: None, ..set }, stand(holo::mix(ground, sung, 0.26), 0.95), 1.0, Blur::None);
    let (mid, u, fade) = (cx.mid, cx.u, cx.fade);
    if set.own.is_none() || w.act.is_none() || !cx.acts {
        cx.out.outline(&text(set.face, set.text), size * u, holo::a(sung, 0.9 * fade), 2.6 * u, 1.0, &|v| Some(mid + v * size * u));
    }
    water(cx, 0.0, depth, 0.78, 0.07);
    // (What is under water shines.)
    let mark = cx.out.mark();
    cx.stamp(&set, stand(sung, 1.0), 1.0, Blur::None);
    cx.out.keep(mark, &|at| { let v = (at - mid) / u; v.y - sea(v.x, 0.0) });
    for k in 0..34 {
        let x = (rnd(k, 83) * 2.0 - 1.0) * half.x;
        let way = (t * (0.16 + 0.2 * rnd(k, 84)) + rnd(k, 85)).fract();
        let (from, to) = (half.y * 1.05, sea(x, 0.0) + 14.0);
        let at = cx.on(vec2(x + 12.0 * (t * 3.0 + k as f32).sin(), mix(from, to, way)));
        cx.out.stroke(&circle(at, (4.0 + 11.0 * rnd(k, 86)) * u), true, 2.0 * u, holo::a(crest, 0.5 * smooth(way / 0.1) * fade));
    }
    edge(cx, 0.0, 5.0 + 4.0 * cx.kick, holo::a(crest, 0.9));
    if word > p.first {
        let said = cx.said(p.first..word);
        let size = 84.0f32.min(half.x * 1.7 / text(set.face, &said).width);
        cx.line(set.face, &said, vec2(0.0, -half.y * 0.76), [size, 1.0, 0.0, 0.5], past);
    }
}

/// The word gathers out of dust as it is sung, and the next one blows it away.
pub(super) fn stardust(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (sung, mark) = (rgb(look.sung), holo::mix(rgb(look.mark), Color32::WHITE, 0.4));
    let (mid, u, kick) = (cx.mid, cx.u, cx.kick);
    for j in word.saturating_sub(1).max(p.first)..(word + 2).min(p.first + p.n) {
        let w = &score.words[j];
        let lead = if j > p.first { ((w.from - score.words[j - 1].from) * 0.45).min(0.26) } else { 0.26 };
        let comes = (t - w.from + lead) / (lead + 0.08);
        let leaves = if j < word { (t - score.words[j + 1].from + 0.04) / 0.5 } else { 0.0 };
        if comes <= 0.0 || leaves >= 1.0 {
            continue;
        }
        let set = Set { own: cx.bare(j), ..cx.word(j, false) };
        let size = cx.fit(&set, 430.0, (cx.half.x * 1.6).min(1450.0));
        let (wide, way) = (cx.wide(&set) * size, flat(Vec2::ZERO, size, 0.0));
        let sung = cx.named(&w.text, sung).unwrap_or(sung);
        if j == word {
            // (A breath of the letters themselves, so it is read at once.)
            cx.stamp(&set, Stand { size, way: flat(Vec2::ZERO, size, 0.0), colour: sung, alpha: 0.5 * smooth((t - w.from + 0.04) / 0.1) }, 1.0, Blur::None);
        }
        let grain = cx.out.mark();
        cx.stamp(&Set { own: None, ..set }, Stand { size, way, colour: sung, alpha: 1.0 }, 1.0, Blur::None);
        let fade = cx.fade;
        // (Thousands of grains a word, three words at a time: what a grain at rest or out of sight
        // would only multiply by nothing is not worked out, or 180 Hz has no time for it.)
        cx.out.dust(grain, 21.0 * u * u, &|k, home| {
            let chance = |salt: u32| rnd(k + j * 911, salt);
            let mut at = (home - mid) / u;
            // (Out of a whirl about the word, each at its own time.)
            let far = (1.0 - smooth((comes * 1.35 - 0.35 * chance(87)).min(1.0))).powi(2);
            if far > 0.0 {
                at = Rot2::from_angle(far * 1.7) * (at * (1.0 + 0.9 * far)) + Vec2::angled(chance(88) * TAU) * (far * (160.0 + 520.0 * chance(89)));
            }
            // (The wind takes the right end first.)
            let gone = (leaves * 1.6 - 0.6 * (0.5 - at.x / wide).clamp(0.0, 1.0) - 0.15 * chance(90)).clamp(0.0, 1.0);
            let alpha = (1.0 - far).max(0.12) * (1.0 - gone) * if leaves > 0.0 { 0.55 } else { 1.0 } * fade * smooth(comes * 4.0);
            if alpha <= 0.02 {
                return None;
            }
            if gone > 0.0 {
                at += vec2(620.0 * gone * gone, (chance(91) - 0.62) * 420.0 * gone * gone + 26.0 * gone * (gone * 9.0 + chance(92) * TAU).sin());
            }
            at += Vec2::angled(t * (0.7 + chance(93)) + chance(94) * TAU) * (1.6 + 11.0 * kick * chance(95));
            let alpha = alpha * (0.62 + 0.38 * (t * (3.0 + 6.0 * chance(96)) + chance(97) * TAU).sin());
            let colour = if chance(98) > 0.86 { mark } else { sung };
            (alpha > 0.02).then(|| (mid + at * u, (2.3 + 2.5 * chance(99)) * u, holo::a(colour, alpha)))
        });
    }
}

/// The letters hang on strings: they drop in and swing out, and are cut loose as the next word comes.
pub(super) fn swing(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let top = -cx.half.y - 80.0;
    for j in word.saturating_sub(1).max(p.first)..=word {
        let w = &score.words[j];
        let loose = if j < word { (t - score.words[j + 1].from) / 0.26 } else { 0.0 };
        if loose >= 1.0 {
            continue;
        }
        let (word, set) = (text(cx.face(), &w.text), cx.word(j, false));
        // (How far it swings is told in units, whatever the length of its strings: never off the screen.)
        let (s, kick, room, far) = (t - w.from, cx.kick, (cx.half.x / 889.0).min(1.0), 45.0 - top);
        let size = cx.fit(&set, 430.0, (1.87 * (cx.half.x - 195.0 * room * room - 25.0)).min(1450.0));
        let side = if j % 2 == 0 { 1.0 } else { -1.0 };
        let hang = move |l: Letter, at: Vec2| {
            let i = l.i as f32;
            let q = s + 0.07 - 0.024 * i;
            let turn = (side * 218.0 * room * room * (-1.0 * q.max(0.0)).exp() * (q * 4.6 + 0.07 * i).sin() + 19.0 * room * (t * 1.7 + i * 0.35).sin() + 0.04 * size * kick * if l.i % 2 == 0 { 1.0 } else { -1.0 }) / far;
            let long = far * mix(0.25, 1.0, spring(q, 0.32, 0.6)) + (520.0 + 2100.0 * loose) * loose;
            (vec2(at.x * size * 1.07, top), turn, long, smooth(q / 0.05))
        };
        let colour = holo::a(holo::mix(rgb(look.past), rgb(look.ground), 0.25), 0.85 * cx.fade);
        for (i, (shape, at)) in word.letters.iter().enumerate() {
            let high = shape.cut(0.002).points.iter().map(|v| at.y + v.y).fold(f32::MAX, f32::min);
            let (pin, turn, long, shown) = hang(Letter { i, n: word.letters.len() }, *at + shape.mid);
            if high < f32::MAX && shown > 0.0 && loose == 0.0 {
                let line = [cx.on(pin), cx.on(pin + Vec2::angled(FRAC_PI_2 - turn) * (long + high * size + 4.0))];
                cx.out.stroke(&line, false, 3.0 * cx.u, colour);
            }
        }
        cx.spell(Some(j), &word, &|l, at| {
            let (pin, turn, long, shown) = hang(l, at);
            Some((pin + Vec2::angled(FRAC_PI_2 - turn) * (long + at.y * size), size, 1.5 * loose * (rnd(l.i, 102) - 0.5) - turn, rgb(look.sung), shown))
        });
    }
}

/// Tubes of light on a brick wall, flickering on as the word is sung, over a wet street.
pub(super) fn neon_sign(cx: &mut Cx, phrase: usize) {
    const STREET: f32 = 300.0;
    let (score, look, t, half) = (cx.score, *cx.look, cx.t, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let w = &score.words[word];
    let (ground, hot) = (rgb(look.ground), |c: Color32| holo::mix(c, Color32::WHITE, 0.62));
    // (On with a stutter, then steady; louder where the music kicks. Each word after the first only
    // shivers: a screen that flashes with every word would hurt.)
    let s = t - w.from;
    let on = if s < 0.3 && rnd((t * 28.0) as usize, 101) < 0.42 * (1.0 - s / 0.3) + 0.1 { if word == p.first { 0.3 } else { 0.74 } } else { 0.86 + 0.14 * cx.kick };
    let sign = w.text.to_uppercase();
    let set = Set { own: cx.fixed(word), ..Set::plain(&sign, Face::Tubes) };
    // (What has accents is set smaller and lower: they stay within the frame.)
    let accents = |sign: &str| sign.chars().any(|c| !c.is_ascii() && c.is_alphabetic());
    let sized = |sign: &str| cx.fit(&Set::plain(sign, Face::Tubes), if accents(sign) { 262.0 } else { 330.0 }, (half.x * 1.38).min(1250.0));
    let (size, low) = (sized(&sign), if accents(&sign) { 47.0 } else { 25.0 });
    let frame = |j: usize| { let sign = score.words[j].text.to_uppercase(); (text(Face::Tubes, &sign).width * sized(&sign) / 2.0 + 85.0).max(230.0) };
    let wide = mix(frame(word.saturating_sub(1).max(p.first)), frame(word), spring(s + 0.02, 0.17, 0.9)).max(frame(word));
    let (sung, past, mark) = (rgb(look.sung), rgb(look.past), rgb(look.mark));
    // (The wall shows where the sign lights it.)
    let (brick, high) = (148.0, 58.0);
    let wall = cx.out.mark();
    let grout = holo::a(holo::mix(ground, sung, 0.55), cx.fade);
    let (rows, columns) = (((STREET + half.y) / high) as i32 + 1, (half.x / brick) as i32 + 1);
    for row in 0..rows {
        let y = STREET - row as f32 * high;
        let line: Vec<Pos2> = (-2 * columns..=2 * columns).map(|k| cx.on(vec2(k as f32 * brick / 2.0, y))).collect();
        cx.out.stroke(&line, false, 2.6 * cx.u, grout);
        for k in -columns..=columns {
            let x = (k as f32 + if row % 2 == 0 { 0.0 } else { 0.5 }) * brick;
            let line = [cx.on(vec2(x, y)), cx.on(vec2(x, y - high))];
            cx.out.stroke(&line, false, 2.6 * cx.u, grout);
        }
    }
    let (mid, u) = (cx.mid, cx.u);
    cx.out.dim(wall, &|at| { let v = (at - mid) / u + vec2(0.0, 30.0); 0.95 * on * (-vec2(v.x.abs() - wide * 0.7, v.y).max(Vec2::ZERO).length_sq().max(v.y * v.y) / 190_000.0).exp() });
    let light = |cx: &mut Cx, mirrored: bool| {
        let to = move |v: Vec2| if mirrored { vec2(v.x + 9.0 * (v.y * 0.05 + t * 2.0).sin(), STREET + (STREET - v.y) * 0.62) } else { v };
        let dim = if mirrored { 0.42 } else { 1.0 };
        let tube = |cx: &mut Cx, colour: Color32, alpha: f32| {
            let way: Way = Box::new(move |v| Some(to(v * size + vec2(0.0, low))));
            cx.stamp(&if mirrored { Set { own: None, ..set } } else { set }, Stand { size, way, colour, alpha }, 1.0, Blur::None);
        };
        let ring = |cx: &mut Cx, width: f32, colour: Color32, alpha: f32| {
            let line: Vec<Pos2> = dense(&rounded(Pos2::ZERO, vec2(2.0 * wide, 330.0) / 100.0, 0.6)).iter().map(|v| cx.on(to(v.to_vec2() * 100.0 + vec2(0.0, 25.0)))).collect();
            cx.out.stroke(&line, true, width * cx.u, holo::a(colour, alpha * cx.fade));
        };
        cx.blurred(30.0, |cx| { tube(cx, sung, 0.85 * on * dim); ring(cx, 30.0, mark, 0.5 * dim); });
        if !mirrored {
            cx.blurred(9.0, |cx| { tube(cx, sung, 0.7 * on); ring(cx, 14.0, mark, 0.6); });
            tube(cx, holo::mix(holo::mix(ground, sung, 0.4), hot(sung), (on - 0.3) / 0.6), 1.0);
            ring(cx, 7.0, hot(mark), 1.0);
        }
        if word > p.first {
            // (The word before it glows on above, in a hand's writing.)
            let before = &score.words[word - 1].text;
            let at = move |v: Vec2| Some(to(Rot2::from_angle(-0.05) * (v * 130.0) + vec2(0.0, -235.0)));
            for (radius, colour, alpha) in [(20.0, past, 0.8 * dim), (0.0, hot(past), if mirrored { 0.0 } else { 0.95 })] {
                cx.blurred(radius, |cx| cx.stamp(&Set::plain(before, Face::Brush), Stand { size: 130.0, way: Box::new(at), colour, alpha }, 1.0, Blur::None));
            }
        }
    };
    let street = cx.out.mark();
    light(cx, true);
    cx.out.dim(street, &|at| 1.0 - smooth(((at.y - mid.y) / u - STREET) / (half.y - STREET).max(1.0) * 0.9));
    let curb = [cx.on(vec2(-half.x * 1.05, STREET)), cx.on(vec2(0.0, STREET)), cx.on(vec2(half.x * 1.05, STREET))];
    cx.out.stroke(&curb, false, 3.0 * u, holo::a(holo::mix(ground, sung, 0.5), 0.6 * on * cx.fade));
    light(cx, false);
}

/// The letters stand as high as the music is loud where they are: the lows at the left, the
/// highs at the right, mirrored in the floor.
pub(super) fn equaliser(cx: &mut Cx, phrase: usize) {
    const FOOT: f32 = 200.0;
    let (score, look, t, half) = (cx.score, *cx.look, cx.t, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (sung, past, depth) = (rgb(look.sung), rgb(look.past), rgb(look.depth));
    // (Evened out, so that no letter is torn.)
    let loud: Vec<f32> = (0..=32).map(|k| (-3..=3).map(|d| cx.loud((k as f32 + d as f32 * 1.6) / 32.0)).sum::<f32>() / 7.0).collect();
    let bars = 56;
    for k in 0..bars {
        let x = (k as f32 + 0.5) / bars as f32;
        let high = 26.0 + 560.0 * cx.loud(x);
        cx.slab(vec2((x * 2.0 - 1.0) * half.x, FOOT - high / 2.0), vec2(half.x * 2.0 / bars as f32 * 0.6, high), [6.0, 0.0], holo::a(holo::mix(past, depth, x), 0.2));
    }
    for j in word.saturating_sub(1).max(p.first)..=word {
        let gone = if j < word { (t - score.words[j + 1].from) / 0.1 } else { 0.0 };
        if gone >= 1.0 {
            continue;
        }
        let (set, s) = (cx.word(j, false), t - score.words[j].from);
        let (size, wide) = (cx.fit(&set, 345.0, (half.x * 1.72).min(1560.0)), cx.wide(&set));
        // (A short word hears the middle of the bands, a long one all of them.)
        let part = (wide * size / (half.x * 1.72)).clamp(0.3, 1.0);
        let grown = spring(s + 0.02, 0.24, 0.68) * (1.0 - smooth(gone));
        for mirrored in [true, false] {
            let loud = loud.clone();
            let way: Way = Box::new(move |v| {
                let x = (0.5 + v.x / wide.max(0.1) * part).clamp(0.0, 1.0) * 32.0;
                let k = (x as usize).min(31);
                let tall = grown * (0.8 + 1.9 * mix(loud[k], loud[k + 1], smooth(x - k as f32)));
                let up = (0.36 - v.y) * size * tall;
                Some(vec2(v.x * size, if mirrored { FOOT + 14.0 + up * 0.42 } else { FOOT - up }))
            });
            let mark = cx.out.mark();
            cx.stamp(&if mirrored { Set { own: None, ..set } } else { set }, Stand { size, way, colour: if mirrored { holo::mix(sung, depth, 0.4) } else { sung }, alpha: if mirrored { 0.4 } else { 1.0 } }, 1.0, Blur::None);
            if mirrored {
                let (mid, u) = (cx.mid, cx.u);
                cx.out.dim(mark, &|at| 1.0 - smooth(((at.y - mid.y) / u - FOOT) / 190.0));
            }
        }
    }
    let line = [cx.on(vec2(-half.x * 1.05, FOOT + 7.0)), cx.on(vec2(half.x * 1.05, FOOT + 7.0))];
    cx.out.stroke(&line, false, 3.0 * cx.u, holo::a(past, 0.7 * cx.fade));
    if word > p.first {
        let said = cx.said(p.first..word);
        let face = cx.face();
        let size = 84.0f32.min(half.x * 1.7 / text(face, &said).width);
        cx.line(face, &said, vec2(0.0, (FOOT + half.y) * 0.5 + 62.0), [size, 1.0, 0.0, 0.5], past);
    }
}
