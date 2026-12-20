//! The party lyrics' styles that build a scene out of a phrase: Mosaic, Slant and Recoil.

use super::super::draw::sparkle;
use super::*;

/// The eases the scenes move with: quick off, soft landing.
fn land(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

/// The sung word as large as the screen, its letters unsteady; or, for
/// a phrase, a wall of panels, one for each word.
pub(super) fn mosaic(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let own = cx.own(phrase, 1);
    let word = own.end - 1;
    if phrase % 3 == 1 && score.phrases[phrase].n > 1 {
        return wall(cx, phrase);
    }
    // (The last symbol sung stays in the corner.)
    if let Some(symbol) = score.words[score.phrases[phrase].first..=word].iter().rev().find_map(|w| cx.symbol(w)) {
        let at = vec2(cx.half.x * 0.73, -335.0);
        cx.stamp(&cx.sign(symbol), Stand { size: 190.0, way: flat(at, 190.0, 0.0), colour: rgb(look.sung), alpha: 1.0 }, 1.0, Blur::None);
    }
    for j in own {
        let w = &score.words[j];
        let text = text(cx.face(), &w.text);
        let (since, edge) = (t - w.from, cx.half.x / 889.0);
        if j < word {
            // (The last one is small again and slips out at the left, along an arc.)
            let gone = t - score.words[j + 1].from;
            let (size, end) = (150.0, -440.0 * edge - 900.0 * gone);
            cx.spell(None, &text, &|_, mid| Some((vec2(end + (mid.x - text.width / 2.0) * size, -15.0 + mid.y * size + 60.0 * (mid.x / text.width).powi(2)), size, 0.28 * mid.x / text.width, rgb(look.past), 1.0 - gone / 0.3)));
            continue;
        }
        let come = smooth(since / 0.42);
        // (As large as the screen has room for all of it.)
        let full = 800.0f32.min(cx.half.x * 1.8 / text.width.max(0.1));
        let size = mix(0.4, 1.0, come) * full * (1.0 + 0.02 * since.min(3.0));
        let end = text.width * size / 2.0;
        cx.spell(Some(j), &text, &|l, mid| {
            let (k, i) = (l.i as f32 / l.n as f32, (l.i + j) as f32);
            let size = size * (1.0 + 0.35 * k * (1.0 - come));
            let at = vec2(end + (mid.x - text.width / 2.0) * size * (1.0 + 0.16 * (1.0 - come)), (mid.y + 0.04 * (i * 2.1).sin() * (2.0 - come) - 0.048) * size);
            Some((at, size, 0.06 * (i * 2.7).sin(), rgb(look.sung), smooth((since - l.i as f32 * 0.027) / 0.12)))
        });
    }
}

/// The wall of panels of `mosaic`: each word's panel lies over a corner of the last one, and the
/// eye follows.
fn wall(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let edge = cx.half.x / 889.0;
    let panel = |k: usize| vec2(1360.0 * edge, if k % 4 == 2 { 653.0 } else { 359.0 });
    let spot = |k: usize| (1..=k).fold(Vec2::ZERO, |at, k| at + match k % 4 { 1 => vec2(1010.0 * edge, 18.0), 2 => vec2(-870.0 * edge, -385.0), 3 => vec2(90.0 * edge, 268.0), _ => vec2(-960.0 * edge, -30.0) });
    // (Each panel has its place on the screen as its word is sung.)
    let rests = |k: usize| spot(k) - [vec2(-215.0 * edge, 75.0), vec2(110.0 * edge, 83.0), vec2(-111.0 * edge, -160.0), vec2(-90.0 * edge, 95.0)][k % 4];
    let mid = -(p.first + 1..=word).fold(rests(0), |at, j| at + (rests(j - p.first) - rests(j - 1 - p.first)) * smooth((t - score.words[j].from) / 0.3)) - vec2(14.0, -8.0) * (t - p.from);
    let rect = |cx: &Cx, at: Vec2, size: Vec2| [vec2(-0.5, -0.5), vec2(0.5, -0.5), vec2(0.5, 0.5), vec2(-0.5, 0.5)].map(|c| cx.on(at + c * size));
    // (The wall behind moves by half as much.)
    for (x, wide, colour, strong) in [(-1500.0, 3000.0, look.mark, 0.14), (600.0, 140.0, look.past, 0.2)] {
        let shape = rect(cx, vec2((x + wide / 2.0) * edge + mid.x * 0.12, 0.0), vec2(wide * edge, 1100.0));
        cx.out.fill(&shape, holo::a(rgb(colour), strong * cx.fade));
        cx.out.stroke(&shape, true, 1.6 * cx.u, holo::a(rgb(look.past), 0.4 * cx.fade));
    }
    for j in p.first..=word {
        let (k, w) = (j - p.first, &score.words[j]);
        let (size, since) = (panel(k), t - w.from);
        let over = if j < word { smooth((t - score.words[j + 1].from) / 0.2) } else { 0.0 };
        let at = mid + spot(k) + vec2(190.0, 0.0) * (1.0 - smooth(since / 0.3));
        let shape = rect(cx, at, size);
        cx.out.fill(&shape, holo::a(rgb(look.mark), mix(0.94, 0.32, over) * smooth(since / 0.06) * cx.fade));
        cx.out.stroke(&shape, true, 1.8 * cx.u, holo::a(rgb(look.past), 0.7 * cx.fade));
        let text = text(cx.face(), &w.text);
        let large = (size.y * 0.55).min(size.x * 0.82 / text.width);
        let colour = holo::mix(rgb(look.on_mark), rgb(look.sung), over);
        let under = 1.0 - 0.85 * score.words.get(j + 2).filter(|_| j + 2 <= word).map_or(0.0, |n| smooth((t - n.from) / 0.2));
        cx.spell(Some(j), &text, &|l, m| Some((at + m * large, large, 0.0, colour, under * smooth((since - l.i as f32 * 0.035) / 0.1))));
        if let Some(symbol) = cx.symbol(w) {
            cx.stamp(&cx.sign(symbol), Stand { size: 72.0, way: flat(at + vec2(size.x / 2.0 - 75.0, 55.0 - size.y / 2.0), 72.0, 0.0), colour, alpha: 1.0 - over }, 1.0, Blur::None);
        }
    }
}

/// Narrow capitals that fly in from the screen's edges and lean against one another; the
/// newest is the largest.
pub(super) fn slant(cx: &mut Cx, phrase: usize) {
    let (score, look) = (cx.score, *cx.look);
    let p = &score.phrases[phrase];
    let own = cx.own(phrase, 5);
    let word = own.end - 1;
    // (Where each stands from the first one, as the newest and when others have come.)
    let rise = |t: f32| (p.first + 1..=word).map(|j| [0.0, 67.0, 83.0, 22.0].get(j - p.first).copied().unwrap_or(95.0) * smooth((t - score.words[j].from) / 0.16)).sum::<f32>();
    for j in own {
        let (k, w) = (j - p.first, &score.words[j]);
        let caps = w.text.to_uppercase();
        let set = Set { crisp: true, spell: Some(w.from), own: Some(j), ..Set::plain(&caps, Face::Narrow) };
        let colour = if k == 0 { look.past } else if k + 1 == p.n && p.n > 2 { look.third() } else { look.sung };
        let turn = [-0.09, -0.24, 0.14, -0.17, 0.1, -0.2, 0.08][k % 7];
        let (from, takes) = [(vec2(-545.0, 110.0), 0.3), (vec2(-40.0, 475.0), 0.45), (vec2(-420.0, 440.0), 0.45), (vec2(380.0, 440.0), 0.45)][k % 4];
        // (Left and right in turn, each in its own half: none covers another.)
        let full = cx.fit(&set, if k == 0 { 330.0 } else { 285.0 }, cx.half.x * 0.9);
        let (wide, half) = (cx.wide(&set), cx.half.x);
        cx.show(&set, |t| {
            let age: f32 = (j + 1..=word).map(|n| smooth((t - score.words[n].from) / 0.14)).sum();
            let size = full * along(age, 0.0, &if k == 0 { [1.0, 0.69, 0.55, 0.5, 0.42, 0.36] } else { [1.0, 0.82, 0.74, 0.62, 0.5, 0.42] });
            let x = (wide * size / 2.0 + 6.0) * if k == 0 { -age.min(1.0) } else if k % 2 == 1 { 1.0 } else { -1.0 };
            let y = 70.0 + [0.0, 88.0, 193.0, 337.0].get(k).copied().unwrap_or(337.0 + 110.0 * (k as f32 - 3.0)) - rise(t);
            let at = vec2(x, y) + from * vec2((half / 889.0).min(1.0), 1.0) * (1.0 - smooth((t - w.from) / takes));
            Some(Stand { size, way: flat(at, size, turn), colour: rgb(colour), alpha: smooth((t - w.from) / 0.08) * (1.0 - smooth((y + 330.0) / -90.0)) })
        });
    }
}

/// Very heavy words that knock into place: one swings in, flattens and opens into an arc, or two
/// run into each other and spring back to stand side by side.
pub(super) fn recoil(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    // (Every second word of a phrase runs into the one before it, where both are short.)
    let pairs = |k: usize| k % 3 == 1 && k + 1 < p.n && cx.wide(&cx.word(p.first + k, false)) + cx.wide(&cx.word(p.first + k + 1, false)) < 7.5;
    let k = word - p.first;
    let first = if k > 0 && pairs(k - 1) { word - 1 } else { word };
    if pairs(first - p.first) {
        let (a, b) = (cx.word(first, true), cx.word(first + 1, true));
        let meets = score.words[first + 1].from;
        let wide = (cx.wide(&a), cx.wide(&b));
        let size = 157.0f32.min(cx.half.x * 1.6 / (wide.0 + wide.1 + 0.3));
        // (Where each is once they stand together: the second comes on past it and is thrown back.)
        let rest = vec2(-(wide.1 + 0.3) / 2.0, (wide.0 + 0.3) / 2.0) * size * 0.9;
        let hit = (t - meets - 0.08).max(0.0);
        let knock = (-hit * 16.0).exp() * (hit * 34.0).sin();
        let alone = vec2(-(cx.half.x - wide.0 * size / 2.0 - 30.0).clamp(0.0, 190.0), 10.0);
        let met = smooth(hit / 0.12);
        let y = mix(10.0, -78.0, met);
        let come = land((t - score.words[first].from) / 0.2);
        let s = mix(size, size * 0.9, met);
        for (set, j) in [(&Set { crisp: true, ..a }, 0), (&Set { crisp: true, ..b }, 1)] {
            let x = if j == 0 { mix(alone.x - 420.0 * (1.0 - come), rest.x, met) - 46.0 * knock } else { mix(620.0, rest.y, land((t - meets) / 0.16)) + 46.0 * knock };
            let shows = if j == 0 { smooth((t - score.words[first].from) / 0.06) } else { smooth((t - meets) / 0.05) };
            let squash = 1.0 - 0.16 * knock.abs();
            cx.stamp(set, Stand { size: s, way: Box::new(move |v| Some(vec2(x + v.x * s * squash, y + v.y * s * (2.0 - squash)))), colour: rgb(look.sung), alpha: shows }, 1.0, Blur::None);
        }
        return;
    }
    let w = &score.words[word];
    let since = t - w.from;
    let symbol = cx.symbol(w);
    let text = text(cx.face(), &w.text);
    let wide = text.width + symbol.map_or(0.0, |_| 1.05);
    let size = 245.0f32.min(cx.half.x * 1.5 / wide);
    let side: f32 = if word % 2 == 0 { -1.0 } else { 1.0 };
    // (In from the side on a slope, flat with a bounce, then open like a fan.)
    let come = land(since / 0.16);
    let flat_by = spring(since - 0.16, 0.2, 0.45);
    let open = if text.letters.len() > 3 && rnd(word, 91) < 0.45 && word + 1 < score.words.len() && score.words[word + 1].from - w.from > 0.45 { spring(since - 0.3, 0.3, 0.6) } else { 0.0 };
    let squash = 0.2 * (-(since - 0.16).max(0.0) * 14.0).exp() * ((since - 0.16).max(0.0) * 30.0).sin();
    let slope = 0.25 * (1.0 - flat_by) * side;
    let reach = wide * size / 2.0;
    let place = |mid: Vec2| {
        let x = (mid.x - if symbol.is_some() { 0.44 } else { 0.0 }) * size * (1.0 + 0.1 * open) * (1.0 + squash);
        let arc = (x / reach.max(1.0)).powi(2) * 62.0 * open;
        let at = vec2(x, mid.y * size * (1.0 - squash) + arc - 25.0 * open + x * slope) + vec2(side * 760.0, 60.0) * (1.0 - come);
        (at, slope.atan() + (x / reach.max(1.0)) * 0.3 * open)
    };
    cx.spell(Some(word), &text, &|_, mid| { let (at, turn) = place(mid); Some((at, size * (1.0 - 0.1 * open), turn, rgb(look.sung), smooth(since / 0.05))) });
    if let Some(symbol) = symbol {
        let (at, turn) = place(vec2(text.width / 2.0 + 0.44, 0.0));
        cx.stamp(&cx.sign(symbol), Stand { size: size * 0.82, way: flat(at, size * 0.82, turn), colour: rgb(look.sung), alpha: smooth(since / 0.05) }, 1.0, Blur::None);
    }
    for side in [-1.0, 1.0] {
        let spark = vec2(side * (reach * 1.2 + 42.0), -120.0);
        cx.out.fill(&sparkle(cx.on(spark), 30.0 * open.min(1.0) * cx.u), holo::a(rgb(look.mark), cx.fade));
    }
}
