//! The party lyrics' styles that look printed: Ticker, Ribbons, Poster and Stickers.

use super::*;

/// A wall of words: every row says one of them again and again, the rows run past one another,
/// and with each word the wall rolls up a row. The sung one is lit in the middle.
pub(super) fn ticker(cx: &mut Cx, phrase: usize) {
    const SIZE: f32 = 240.0;
    const ROW: f32 = 202.0;
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let word = cx.own(phrase, 0).start;
    let face = cx.face();
    let (sung, past) = (rgb(look.sung), rgb(look.past));
    let (tilt, reach) = (if rnd(phrase, 61) < 0.5 { -0.1 } else { 0.1 }, cx.half.length());
    let turn = Rot2::from_angle(tilt);
    let rows = (cx.half.y / ROW) as usize + 2;
    let rolled = |t: f32| flow(&score.words, t, 0, 0.3);
    for j in word.saturating_sub(rows)..(word + rows + 1).min(score.words.len()) {
        let w = &score.words[j];
        let once = text(face, &w.text).width + 0.5;
        let size = SIZE.min(cx.half.x * 1.7 / once);
        // (Through the middle as it is half sung, and no faster than leaves it on the screen till the next.)
        let long = (score.words.get(j + 1).filter(|n| n.phrase == w.phrase).map_or(score.phrases[w.phrase].until, |n| n.from) - w.from).max(0.1);
        let way = if j % 2 == 0 { 1.0 } else { -1.0 } * (2.0 * (cx.half.x * 0.96 - (once - 0.5) * size / 2.0) / long).clamp(0.0, 80.0);
        let run = move |t: f32| way * (t - w.from - long / 2.0);
        let y = move |t: f32| (j as f32 - rolled(t)) * ROW;
        // (How far it is the sung one: the middle row lights up as it comes there.)
        let lit = if j <= word { 1.0 - smooth((y(t) / ROW).abs() * 1.5) } else { 0.0 };
        let dim = 0.4 - 0.06 * (y(t) / ROW).abs().min(4.0);
        let step = once * size;
        let (first, n) = (run(t).rem_euclid(step), (reach / step) as i32 + 1);
        let own = ((run(t) - first) / step).round() as i32;
        for c in -n..=n {
            let at = turn * vec2(first + c as f32 * step, y(t));
            if c == own && lit > 0.0 {
                continue;
            }
            cx.line(face, &w.text, at, [size, 1.0, tilt, 0.5], holo::a(past, dim * (1.0 - 0.85 * lit)));
            if lit > 0.02 {
                let (mid, u, colour) = (cx.mid, cx.u, holo::a(sung, 0.7 * lit * cx.fade));
                cx.out.outline(&text(face, &w.text), size * u, colour, 2.2 * u, 1.0, &|v| Some(mid + (at + turn * (v * size)) * u));
            }
        }
        if lit > 0.0 {
            let beat = 1.0 + 0.06 * cx.kick;
            cx.show(&cx.word(j, false), |t| Some(Stand { size: size * beat, way: flat(turn * vec2(run(t), y(t)), size * beat, tilt), colour: holo::mix(past, sung, lit), alpha: mix(dim, 1.0, lit) }));
        }
    }
}

/// Tape wound across the screen: the phrase runs along the thin bands, the broad one draws its
/// words through the middle.
pub(super) fn ribbons(cx: &mut Cx, phrase: usize) {
    cx.shutter = QUICK;
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let face = cx.face();
    let (sung, ground) = (rgb(look.sung), rgb(look.ground));
    let (reach, since) = (cx.half.length() + 90.0, t - p.from);
    let side = if phrase % 2 == 0 { 1.0 } else { -1.0 };
    let line = cx.said(p.first..p.first + p.n);
    let long = text(face, &format!("{line}   {line}")).width - text(face, &line).width;
    let band = |cx: &mut Cx, at: Vec2, high: f32, turn: f32, colour: Color32| {
        // (Its shadow: a strip that fades to both sides.)
        let (along, mid, u, fade) = (Vec2::angled(turn), cx.mid, cx.u, cx.fade);
        cx.out.net(2, 13, &|x, y| {
            let y = (y * 2.0 - 1.0) * (high / 2.0 + 34.0);
            let dark = 0.55 * smooth((high / 2.0 + 34.0 - y.abs()) / 60.0);
            (mid + (at + vec2(0.0, 18.0) + along * ((x * 2.0 - 1.0) * reach) + along.rot90() * y) * u, Color32::BLACK.gamma_multiply(dark * fade))
        });
        cx.slab(at, vec2(2.0 * reach, high), [0.0, turn], colour);
    };
    let tall = cx.half.y / 500.0;
    for (k, (y, turn, colour, ink)) in [(-60.0, -0.5, look.depth, look.ground), (-335.0, 0.19, look.past, look.ground), (345.0, 0.14, look.mark, look.on_mark)].into_iter().enumerate() {
        let (turn, way) = (side * turn, if k % 2 == 0 { 1.0 } else { -1.0 });
        let along = Vec2::angled(turn);
        // (Each is drawn in from its side as the phrase begins.)
        let at = vec2(0.0, y * tall) + along * (2.0 * reach * way * (1.0 - spring(since - 0.04 * k as f32 + 0.05, 0.38, 0.95)));
        band(cx, at, 100.0, turn, rgb(colour));
        let step = long * 76.0;
        let shift = (t * 75.0 * way + 300.0 * k as f32).rem_euclid(step);
        for c in 0..=(2.0 * reach / step) as usize + 1 {
            cx.line(face, &line, at + along * (c as f32 * step - shift - reach), [76.0, 1.0, turn, 0.0], rgb(ink));
        }
    }
    let widths: Vec<f32> = (p.first..p.first + p.n).map(|j| text(face, &score.words[j].text).width).collect();
    let size = 225.0f32.min(cx.half.x * 1.65 / widths.iter().copied().fold(0.1, f32::max));
    let mut x = 0.0;
    let spots: Vec<f32> = widths.iter().map(|w| { x += w + 0.6; (x - w / 2.0) * size }).collect();
    let head = |t: f32| spots[0] + (1..=word - p.first).map(|k| (spots[k] - spots[k - 1]) * spring(t - score.words[p.first + k].from, 0.21, 0.84)).sum::<f32>();
    let turn = -0.1 * side;
    let (along, high) = (Vec2::angled(turn), size * 1.36 + 12.0 * cx.kick);
    let at = vec2(0.0, 12.0) - along * (2.0 * reach * (1.0 - spring(since + 0.05, 0.3, 0.95)));
    band(cx, at, high, turn, sung);
    for edge in [-1.0, 1.0] {
        cx.slab(at + along.rot90() * (edge * (high / 2.0 - 17.0)), vec2(2.0 * reach, 4.0), [0.0, turn], holo::a(ground, 0.5));
    }
    for j in p.first..p.first + p.n {
        let spot = spots[j - p.first];
        let colour = if j == word { ground } else { holo::mix(sung, ground, if j < word { 0.42 } else { 0.3 }) };
        cx.show(&Set { on: Some(sung), ..cx.word(j, false) }, |t| Some(Stand { size, way: flat(at + along * (spot - head(t)), size, turn), colour, alpha: 1.0 }));
    }
}

/// The whole phrase as a poster, every line as wide as the others: its words are drawn as
/// outlines and struck in as they are sung.
pub(super) fn poster(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let face = cx.face();
    // (In capitals, which stand closest; a script has none to set words in.)
    let script = matches!(look.letters, Type::Brush | Type::Retro);
    let said: Vec<String> = score.words[p.first..p.first + p.n].iter().map(|w| if script { w.text.clone() } else { w.text.to_uppercase() }).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let lines = block(face, &words, (cx.half.x * 1.55).min(1380.0), (cx.half.y * 1.72).min(1300.0), if script { 1.0 } else { 0.84 });
    let tilt = if phrase % 2 == 0 { -0.06 } else { 0.06 };
    let turn = Rot2::from_angle(tilt);
    for (row, (range, size, y)) in lines.into_iter().enumerate() {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let (j, own) = (p.first + i, text(face, words[i]));
            let at = turn * vec2((text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size, y);
            let w = &score.words[j];
            if j > word {
                let (mid, u) = (cx.mid, cx.u);
                let colour = holo::a(rgb(look.next), 0.45 * smooth((t - p.from) / 0.2) * cx.fade);
                cx.out.outline(&own, size * u, colour, 2.4 * u, smooth((t - p.from) / 0.35), &|v| Some(mid + (at + turn * (v * size)) * u));
                continue;
            }
            let said = rgb([look.past, look.third(), look.next][row % 3]);
            let colour = if j == word { rgb(look.sung) } else { holo::mix(rgb(look.sung), said, (t - score.words[j + 1].from) / 0.2) };
            cx.show(&Set { own: Some(j), ..Set::plain(words[i], face) }, |t| {
                let size = size * (1.0 + 0.6 * (1.0 - spring(t - w.from, 0.19, 0.72)));
                Some(Stand { size, way: flat(at, size, tilt), colour, alpha: smooth((t - w.from) / 0.05) })
            });
        }
    }
}

/// Every word a sticker, slapped on beside the last ones, which stay until the phrase is over.
pub(super) fn stickers(cx: &mut Cx, phrase: usize) {
    let (score, look, t, half) = (cx.score, *cx.look, cx.t, cx.half);
    let p = &score.phrases[phrase];
    let begins = rnd(phrase, 63) * 6.3;
    // (Paper is never seen through: they shrink away.)
    let there = std::mem::replace(&mut cx.fade, 1.0).sqrt();
    for j in p.first..cx.own(phrase, 0).end {
        let (w, k) = (&score.words[j], j - p.first);
        let set = Set { own: cx.fixed(j), on: Some(Color32::WHITE), ..cx.word(j, false) };
        let usual = if p.n > 4 { 245.0 } else { 290.0 };
        let size = cx.fit(&set, if p.n == 1 { 350.0 } else if w.strong { usual + 55.0 } else { usual }, (half.x * 1.5).min(1200.0));
        // (Round the middle, each far from the last, and whole on the screen, tilted as it is.)
        let (tilt, wide, [up, down]) = ((rnd(j, 64) - 0.5) * 0.34, cx.wide(&set) * size / 2.0, text(set.face, set.text).reach());
        let room = vec2((half.x * 0.93 - wide).max(0.0), (half.y * 0.96 - (up.max(down) + 0.12) * size - wide * tilt.abs()).max(0.0));
        let at = if p.n == 1 { Vec2::ZERO } else { let way = Vec2::angled(begins + k as f32 * 2.4); vec2(way.x * half.x * 0.56, way.y * half.y * 0.58).clamp(-room, room) };
        let land = spring(t - w.from, 0.2, 0.66);
        let (size, turn) = (size * there * mix(1.7, 1.0, land), tilt + 0.3 * (1.0 - land));
        // (Dark enough to be read on white.)
        let ink = rgb([look.sung, look.depth, look.past][k % 3]);
        let ink = (0..10).map(|k| holo::mix(ink, Color32::BLACK, k as f32 * 0.08)).find(|ink| holo::contrast(*ink, Color32::WHITE) >= 3.0).unwrap_or(ink);
        // (The last ones step back.)
        let paper = Color32::from_gray(if j + 1 < cx.own(phrase, 0).end { 196 } else { 255 });
        let (word, rot) = (text(set.face, set.text), Rot2::from_angle(turn));
        let (mid, u) = (cx.mid, cx.u);
        let onto = |by: Vec2| move |v: Vec2| mid + (at + by + rot * (v * size)) * u;
        // (Its shadow, as far off as it still is from the wall; its rim of paper; the print.)
        let shade = holo::mix(rgb(look.ground), Color32::BLACK, if cx.bright() { 0.3 } else { 0.7 });
        cx.out.rim(&word, shade, 0.24 * size * u, &onto(vec2(8.0, 12.0) + vec2(30.0, 60.0) * (1.0 - land).max(0.0)));
        cx.out.rim(&word, paper, 0.24 * size * u, &onto(Vec2::ZERO));
        cx.stamp(&set, Stand { size, way: flat(at, size, turn), colour: ink, alpha: 1.0 }, 1.0, Blur::None);
        if let Some(symbol) = cx.symbol(w) {
            let pop = spring(t - w.from - 0.14, 0.26, 0.55);
            let (to, r) = (at + rot * (vec2(word.width / 2.0 + 0.1, -0.52) * size), 74.0 * pop * there);
            let to = to.clamp(-half * 0.92 + Vec2::splat(74.0), half * 0.92 - Vec2::splat(74.0));
            if pop > 0.02 {
                cx.out.fill(&circle(cx.on(to), r * u), paper);
                cx.stamp(&cx.sign(symbol), Stand { size: r * 1.25, way: flat(to, r * 1.25, turn + 0.12), colour: rgb(look.sung), alpha: 1.0 }, 1.0, Blur::None);
            }
        }
    }
}
