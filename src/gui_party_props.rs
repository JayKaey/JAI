//! The party lyrics' styles with things in them: Constellation, Clippings and Storyboard.

use super::super::draw::haze_ring;
use super::*;

// ------------------------------------------------------------------------- constellation ----

/// Words that climb a stair of their own, or stand at the four corners of the screen, or one by one
/// in the middle; what is sung glows.
pub(super) fn constellation(cx: &mut Cx, phrase: usize) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let own = cx.own(phrase, 6);
    let word = own.end - 1;
    // (On a light ground the gold is a yellow.)
    let gold = holo::mix(rgb(look.past), Color32::from_rgb(0xE8, 0xE0, 0x30), if cx.bright() { 0.3 } else { 0.0 });
    let (sung, past) = (rgb(look.sung), gold);
    let (wide, face) = (cx.half.x / 889.0, cx.face());
    let on = |j: usize| smooth((t - score.words[j].from) / 0.16);
    let red = |j: usize| if j < word { holo::mix(sung, past, on(j + 1)) } else { sung };
    let long = p.n == 1 && score.words[p.first].text.chars().count() > 7;
    let scene = if long || p.n == 1 { 3 } else { phrase % 2 * 2 };
    // (Where each stands, and where the eye rests as it is the newest.)
    let spots: &[(f32, f32)] = match scene {
        0 => &[(-60.0, 0.0), (-260.0, 252.0), (230.0, 504.0), (-190.0, 758.0), (240.0, 1010.0), (-200.0, 1262.0), (120.0, 1514.0)],
        2 => &[(-425.0, -190.0), (425.0, -195.0), (-430.0, 195.0), (430.0, 197.0)],
        _ => &[(0.0, 0.0)],
    };
    let eye = |k: usize| if scene == 0 { vec2(-0.75 * spots[k % 7].0, if k == 0 { -20.0 } else { 152.0 } - spots[k % 7].1) } else { Vec2::ZERO };
    let eye = (p.first + 1..=word).fold(eye(0), |at, j| at + (eye(j - p.first) - eye(j - 1 - p.first)) * smooth((t - score.words[j].from) / 0.6));
    for j in own {
        let (k, w) = (j - p.first, &score.words[j]);
        let text = text(face, &w.text);
        let (x, y) = spots[k % spots.len()];
        let age: f32 = (j + 1..=word).map(on).sum();
        let size = [275.0f32, 275.0, 195.0, 150.0][scene].min(cx.half.x * if scene == 2 { 0.72 } else { 1.2 } / text.width) * along(age, 0.0, &[1.0, 0.84, 0.74, 0.66, 0.6]);
        // (About the middle: a long word stands further out, and its tails are still on the screen.)
        let half = text.width * size / 2.0;
        let spot = if scene == 2 { vec2(x.signum() * (x.abs() * wide + (half - 150.0 * wide).max(0.0)).min(cx.half.x * 0.88 - half), y) } else { vec2(x * wide, y) };
        let (at, since, colour) = (spot + eye, t - w.from, cx.named(&w.text, red(j)).unwrap_or(red(j)));
        // (Words the stair carries towards an edge fade before they reach it.)
        let alpha = (1.0 - smooth((age - 2.6) / 1.2)) * (1.0 - smooth((at.y.abs() + size * 0.45 - cx.half.y * 0.88) / 70.0));
        // A regular lattice inside the actual glyphs. In small windows the underprint
        // carries the outline as the points drop below one physical pixel.
        let tilt = (age * 0.11 + 0.16) * if k % 2 == 0 { -1.0 } else { 1.0 };
        let rot = Rot2::from_angle(tilt);
        let arch = |v: Vec2| v + vec2(0.0, v.x * v.x * 0.18 / half.max(1.0));
        let (mid, u) = (cx.mid, cx.u);
        let onto = |v: Vec2| Some(mid + (at + rot * arch(v * size)) * u);
        let alpha = alpha * smooth(since / 0.12) * cx.fade;
        if alpha < 0.01 { continue }
        let step = (size / 24.0).clamp(4.0, 10.0) * u;
        let tint = holo::a(colour, alpha * mix(0.78, 0.24, smooth((step - 1.0) / 3.0)));
        cx.out.word(&text, size * u, tint, Blur::None, &|_, _| Some(STILL), &onto);
        let dots = cx.out.mark();
        cx.out.word(&text, size * u, Color32::WHITE, Blur::None, &|_, _| Some(STILL), &onto);
        let origin = cx.on(at);
        cx.out.dust(dots, 0.28 * step * step, &|_, point| {
            let offset = (point - origin) / step;
            let q = origin + vec2(offset.x.round(), offset.y.round()) * step;
            Some((q, step * 0.56, holo::a(colour, alpha)))
        });
        let (to, glow) = (cx.on(at), 0.2 * alpha * on(j) * cx.fade);
        cx.out.haze(holo::a(sung, glow), &|x| haze_ring(to, size * cx.u * mix(0.22, 0.62, x)));
    }
}

// ----------------------------------------------------------------------------- clippings ----

/// A page that is another at every word, the sung one always marked in the same place.
pub(super) fn clippings(cx: &mut Cx, phrase: usize) {
    let (score, look, u) = (cx.score, *cx.look, cx.u);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let bright = cx.bright();
    let (paper, shade, print) = if bright { (Color32::from_rgb(0xEC, 0xE7, 0xF5), Color32::from_rgb(0x3C, 0x3B, 0x40), Color32::from_rgb(0x52, 0x1C, 0x18)) } else { (holo::mix(rgb(look.ground), rgb(look.past), 0.2), Color32::BLACK, holo::mix(rgb(look.past), Color32::WHITE, 0.35)) };
    let (mid, half, fade) = (cx.mid, cx.half, cx.fade);
    cx.out.net(25, 41, &|x, y| {
        let (i, v) = ((y * 40.0).round() as usize * 25 + (x * 24.0).round() as usize, (y - 0.5) * 2.0);
        let far = v.abs() + 0.1 * ((x - 0.5) * 2.0).powi(2);
        let dim = smooth((far - if v < 0.0 { 0.42 } else { 0.24 }) / 0.74) + 0.05 * (rnd(i, 7) - 0.5);
        (mid + vec2((x - 0.5) * 2.0 * half.x, v * half.y) * u, holo::a(holo::mix(paper, shade, dim.clamp(0.0, 1.0)), fade))
    });
    let c = word;
    for k in 0..3 {
        // (Cracks in it.)
        let mut at = vec2((rnd(c * 3 + k, 11) - 0.7) * 500.0, 40.0 + 60.0 * rnd(c * 3 + k, 12));
        let mut way = -0.9 - 1.1 * rnd(c * 3 + k, 13);
        let line: Vec<Pos2> = (0..9).map(|i| { way += (rnd(c * 27 + k * 9 + i, 14) - 0.5) * 0.9; at += Vec2::angled(way) * 26.0; cx.on(at) }).collect();
        cx.out.stroke(&line, false, 1.5 * u, holo::a(shade, 0.28 * fade));
    }
    // (Two words share a mark.)
    let a = word - (word - p.first) % 2;
    let all = score.words.len();
    let run = |from: usize, n: usize| (from..from + n).map(|i| &*score.words[i % all].text).collect::<Vec<_>>().join(" ");
    // The lines above and below, the farther the more out of focus; a little red and blue beside
    // each letter, as an old lens shows it.
    let left = -546.0 * half.x / 889.0;
    let print_line = |cx: &mut Cx, words: &str, y: f32, [size, blur, strong]: [f32; 3], face: Face| {
        let stretch = (half.x * 1.35 / (text(face, words).width * size)).min(1.0);
        cx.blurred(blur, |cx| {
            for (off, colour) in [(-2.6, holo::a(holo::mix(print, Color32::from_rgb(0, 190, 190), 0.75), 0.22)), (2.6, holo::a(rgb(look.sung), 0.3)), (0.0, print)].into_iter().skip(if blur > 2.0 { 2 } else { 0 }) {
                cx.line(face, words, vec2(left + off, y), [size, stretch, 0.0, 0.0], holo::a(colour, strong));
            }
        });
    };
    let (near, zoom) = (rnd(c, 21) < 0.25, 0.78 + 0.24 * rnd(c, 27));
    print_line(cx, &run(a + 5 + (rnd(c, 22) * 9.0) as usize, 9), -305.0 - 70.0 * rnd(c, 23), [50.0, 8.0, 0.4], Face::Plain);
    if near {
        print_line(cx, &run(a + 11, 2), -150.0, [92.0, 5.0, 0.95], Face::Wide);
    }
    print_line(cx, &run(a + 3, 9), 76.0 + 10.0 * rnd(c, 24), [46.0, 1.2, 0.72], Face::Plain);
    if rnd(c, 25) < 0.75 {
        print_line(cx, &run(a + 12, 5), 164.0, [52.0, 6.0, 0.6], Face::Plain);
    }
    // The sung ones on their label, those about them beside it.
    let set = score.words[a..=word].iter().map(|w| &*w.text).collect::<Vec<_>>().join(" ");
    let (size, stretch) = (70.0 * zoom, if word > a { 1.0f32 } else { 1.2 }.min(half.x / (text(Face::Wide, &set).width * 70.0)));
    let wide = text(Face::Wide, &set).width * size * stretch / 2.0 + 20.0;
    let beside = (46.0 + 18.0 * rnd(c, 26)) * zoom;
    let grey = holo::mix(print, paper, 0.42);
    for (words, x, align) in [(score.words[a.saturating_sub(2)..a].iter().map(|w| &*w.text).collect::<Vec<_>>().join(" "), -wide - 24.0, 1.0), (score.words[(word + 1).min(all)..(word + 3).min(all)].iter().map(|w| &*w.text).collect::<Vec<_>>().join(" "), wide + 24.0, 0.0)] {
        cx.blurred(1.4, |cx| { cx.line(Face::Plain, &words, vec2(x, 2.0), [beside, 1.0, 0.0, align], grey); });
    }
    let label = rounded(cx.on(Vec2::ZERO), vec2(wide * 2.0, 84.0 * zoom) * u, 0.1);
    cx.out.fill(&label, holo::a(rgb(look.mark), fade));
    cx.line(Face::Wide, &set, Vec2::ZERO, [size, stretch, 0.0, 0.5], rgb(look.on_mark));
}

// ---------------------------------------------------------------------------- storyboard ----

/// A message being written, its answer, words that fly out of the dark, and a plain line: each
/// phrase is the next picture.
pub(super) fn storyboard(cx: &mut Cx, phrase: usize) {
    let (score, look, t, u) = (cx.score, *cx.look, cx.t, cx.u);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (since, sung) = (t - p.from, rgb(look.sung));
    let all = p.first..p.first + p.n;
    // (The type on a bubble: on a dark screen the bubbles are the light.)
    let (on_mark, on_past) = if cx.bright() { (sung, sung) } else { (rgb(look.on_mark), holo::mix(rgb(look.ground), Color32::BLACK, 0.5)) };
    match phrase % 5 {
        0 => field(cx, vec2(36.0, -38.0), 1.0 + 0.045 * since, -0.011 - 0.006 * since, &cx.typed(all)),
        1 => {
            // (The last word comes again and again, the one before it too near to be read.)
            let much = if p.n > 3 { all.end - 1 } else { usize::MAX };
            let near = if p.n > 4 { all.end - 2 } else { usize::MAX };
            if word >= much {
                let grows = 1.0 + 0.16 * (t - score.words[much].from);
                for i in 0..9 {
                    let (x, y, size) = [(-15.0, 0.0, 17.0), (-276.0, -190.0, 21.0), (77.0, -110.0, 17.0), (-369.0, 20.0, 25.0), (282.0, 8.0, 25.0), (-108.0, 168.0, 25.0), (-276.0, 304.0, 20.0), (84.0, -345.0, 56.0), (189.0, 330.0, 42.0)][i];
                    let at = vec2(x * cx.half.x / 889.0, y) * grows;
                    let come = smooth((t - score.words[much].from - 0.012 * i as f32) / 0.08);
                    cx.blurred([0.0, 0.0, 1.5, 4.0, 0.0, 0.0, 1.5, 15.0, 13.0][i], |cx| bubble(cx, &score.words[much].text, at, [size, 0.5 * (rnd(i, 32) - 0.5), 0.5, come], look.mark, on_mark));
                }
            } else if word >= near {
                let x = t - score.words[near].from;
                cx.blurred(44.0 - 12.0 * smooth(x / 0.3), |cx| bubble(cx, &score.words[near].text.to_uppercase(), vec2(30.0, -30.0), [150.0 * (1.0 + 0.5 * x), 0.14, 0.5, smooth(x / 0.07)], look.mark, holo::a(on_mark, 0.45)));
            } else {
                field(cx, vec2(30.0, 24.0), 1.06 + 0.03 * since, -0.013, "");
                let said = cx.typed(all.start..much.min(near).min(all.end));
                bubble(cx, &said, vec2(440.0f32.min(cx.half.x - 45.0), -155.0), [61.0, 0.022, 1.0, smooth(since / 0.08)], look.past, on_past);
            }
        }
        2 => {
            let at = cx.on(vec2(12.0, 4.0));
            // (Of the three lights the one nearest to the words: a dark yellow would look dirty.)
            let light = look.glow.into_iter().min_by_key(|g| g.iter().zip(look.sung).map(|(a, b)| u32::from(a.abs_diff(b))).sum::<u32>()).unwrap_or(look.sung);
            let dark = if cx.bright() { Color32::from_rgb(0x2A, 0x18, 0x10) } else { holo::mix(rgb(look.ground), rgb(light), 0.34) };
            let come = smooth(since / 0.1) * cx.fade;
            cx.out.haze(holo::a(dark, 0.94 * come), &|x| circle(at, mix(40.0, 445.0, x) * u));
            // (Each comes out of the middle and passes; the last stays, below those it ends.)
            let last = all.end - 1;
            for j in all.start.max(word.saturating_sub(3))..=word {
                let w = &score.words[j];
                let x = t - w.from;
                let wide = |face: Face, j: usize| super::text(face, &score.words[j].text).width;
                if j == last && p.n > 2 {
                    let size = 150.0f32.min(cx.half.x * 1.7 / wide(Face::Wide, j).max(0.1));
                    cx.line(Face::Wide, &w.text, vec2(0.0, 150.0), [size * spring(x, 0.35, 0.7).max(0.01), 1.0, 0.0, 0.5], rgb(look.third()));
                    continue;
                }
                let (pair, stays) = ((j - all.start) % 2, j + 2 >= all.end.min(last + 1));
                let gone = score.words.get(j + 2 - pair).filter(|_| !stays && j + 2 - pair <= word).map_or(0.0, |n| t - n.from);
                let text = text(Face::Plain, &w.text);
                // (Two stand side by side, without the one that comes below them.)
                let mate = if pair == 0 { j + 1 } else { j - 1 };
                let other = if mate < last + usize::from(p.n < 3) { wide(Face::Plain, mate) + 0.28 } else { 0.0 };
                let side = if score.words.get(mate).is_none_or(|w| w.from > t) { 0.0 } else if pair == 0 { -other / 2.0 } else { other / 2.0 };
                let most = 128.0f32.min(cx.half.x * 1.75 / (text.width + other));
                let size = mix(50.0, most, smooth(x / 0.5)) * (1.0 + 2.2 * gone);
                cx.blurred(60.0 * gone, |cx| {
                    cx.spell(Some(j), &text, &|l, mid| Some((vec2(12.0 + (side + mid.x) * size, mid.y * size - 330.0 * gone), size, 0.0, sung, smooth((x - l.i as f32 * 0.03) / 0.08) * (1.0 - smooth(gone / 0.2)))));
                });
            }
        }
        3 => {
            let half = all.start + p.n.div_ceil(2).min(3);
            if word < half {
                let said = cx.typed(all.start..half);
                let size = (cx.half.x * 1.3 / text(Face::Plain, &cx.said(all.start..half)).width.max(0.1)).min(74.0);
                cx.line(Face::Plain, &said, vec2(0.0, 0.0), [size * (1.0 + 0.2 * since).min(1.4), 1.0, 0.0, 0.5], sung);
                return;
            }
            field(cx, vec2(32.0, 290.0), 0.72, 0.0, "");
            for a in (half..all.end).step_by(2).filter(|a| *a <= word) {
                let up = (half..all.end).step_by(2).filter(|b| *b > a && *b <= word).map(|b| spring(t - score.words[b].from, 0.3, 0.9)).sum::<f32>();
                let said = cx.typed(a..(a + 2).min(all.end));
                bubble(cx, &said, vec2(352.0f32.min(cx.half.x - 45.0), 175.0 - 100.0 * up), [43.0, 0.0, 1.0, smooth((t - score.words[a].from) / 0.08)], look.past, if cx.bright() { Color32::BLACK } else { on_past });
            }
        }
        _ => {
            let last = if p.n > 2 { all.end - 1 } else { all.end };
            let set = score.words[all.start..last].iter().map(|w| &*w.text).collect::<Vec<_>>().join(" ");
            let come = spring(since, 0.7, 0.9);
            let up = if word >= last { spring(t - score.words[last].from, 0.4, 0.85) } else { 0.0 };
            let size = mix(60.0, 125.0f32.min(cx.half.x * 1.7 / text(Face::Wide, &set).width), come) * (1.0 - if cx.half.x < cx.half.y { 0.1 } else { 0.36 } * up);
            let turn = Rot2::from_angle(mix(0.12 * come, 0.0, up));
            let at = vec2(-10.0, mix(310.0, 60.0, come) + 25.0 * up);
            let mut x = -text(Face::Wide, &set).width / 2.0;
            for j in all.start..=word.min(last - 1) {
                let w = &score.words[j];
                let text = text(Face::Wide, &w.text);
                let from = x + text.width / 2.0;
                x += text.width + 0.28;
                cx.spell(Some(j), &text, &|l, mid| Some((at + turn * (vec2(from + mid.x, mid.y) * size), size, turn.angle(), sung, smooth((t - w.from - l.i as f32 * 0.035) / 0.1))));
            }
            if word >= last {
                cx.line(Face::Plain, &score.words[last].text.to_uppercase(), at + vec2(0.0, size * 0.92), [size * 0.98, 1.0, 0.0, 0.5], holo::a(sung, up));
            }
        }
    }
}

/// The field a message is written in, with a cursor after what is `typed`, and its button.
fn field(cx: &mut Cx, at: Vec2, zoom: f32, turn: f32, typed: &str) {
    let (u, fade, turned) = (cx.u, cx.fade, Rot2::from_angle(turn));
    let (paper, ink) = cx.sheet();
    let (size, mid, long) = (vec2(860.0f32.min(cx.half.x * 1.7), 122.0) * zoom, cx.mid, text(Face::Plain, typed).width * 54.0 * zoom);
    let on = move |v: Vec2| mid + (at + turned * v) * u;
    let ring = |grow: f32| rounded(Pos2::ZERO, size + Vec2::splat(grow), 56.0 * zoom + grow / 2.0).iter().map(|v| on(v.to_vec2())).collect::<Vec<_>>();
    let shade = if cx.bright() { 0.11 } else { 0.5 };
    cx.out.haze(holo::a(Color32::from_black_alpha(255), shade * fade), &|x| ring(26.0 * x - 4.0).into_iter().map(|p| p + vec2(0.0, 7.0 * u)).collect());
    cx.out.fill(&ring(0.0), holo::a(paper, fade));
    // (A breath darker across the middle of its upper half.)
    let inner = vec2(size.x - 70.0 * zoom, size.y * 0.9);
    cx.out.net(5, 7, &|x, y| (on(vec2((x - 0.5) * inner.x, (y - 0.5) * inner.y)), holo::a(holo::mix(paper, ink, 0.035), fade * (1.0 - smooth((y - 0.35).abs() / 0.35)))));
    cx.out.stroke(&ring(0.0), true, 1.6 * u, holo::a(holo::mix(paper, ink, 0.3), 0.8 * fade));
    // (Too long for it, the line runs out at the left.)
    let room = size.x - 165.0 * zoom;
    let shown: String = if long > room { let n = typed.chars().count(); typed.chars().skip(n - (n as f32 * room / long) as usize).collect() } else { typed.into() };
    let left = vec2(-size.x / 2.0 + 48.0 * zoom, 0.0);
    let wide = cx.line(Face::Plain, &shown, at + turned * left, [54.0 * zoom, 1.0, turn, 0.0], ink);
    if !typed.is_empty() {
        let x = left.x + wide + 5.0 * zoom;
        cx.out.stroke(&[on(vec2(x, -34.0 * zoom)), on(vec2(x, 34.0 * zoom))], false, 4.0 * zoom * u, holo::a(Color32::from_rgb(0x32, 0x98, 0xF4), fade));
    }
    let centre = vec2(size.x / 2.0 - 58.0 * zoom, 0.0);
    let button = if typed.is_empty() { holo::mix(Color32::from_rgb(0x9C, 0xA8, 0xA4), paper, 0.05) } else { Color32::from_rgb(0x30, 0xBE, 0x4C) };
    cx.out.fill(&circle(on(centre), 41.0 * zoom * u), holo::a(button, fade));
    let arrow = |points: &[(f32, f32)]| points.iter().map(|(x, y)| on(centre + vec2(*x, *y) * zoom)).collect::<Vec<_>>();
    for line in [arrow(&[(-13.0, 13.0), (13.0, -13.0)]), arrow(&[(-10.0, -14.0), (14.0, -14.0), (14.0, 10.0)])] {
        cx.out.stroke(&line, false, 6.0 * zoom * u, holo::a(Color32::WHITE, fade));
    }
}

/// A message in its bubble, its tail at the lower right; `at` is its right end, or its middle.
fn bubble(cx: &mut Cx, said: &str, at: Vec2, [size, turn, align, alpha]: [f32; 4], colour: [u8; 3], ink: Color32) {
    if said.is_empty() || alpha <= 0.0 {
        return;
    }
    let (u, fade, mid, turned) = (cx.u, cx.fade * alpha, cx.mid, Rot2::from_angle(turn));
    let wide = text(Face::Plain, said).width + 1.1;
    // (One that grows to the left stops at the screen's edge and grows smaller instead.)
    let size = if align == 1.0 { size.min((at.x + cx.half.x - 30.0) / wide) } else { size };
    let off = (0.5 - align) * wide;
    let on = move |v: Vec2| mid + (at + turned * (v * size)) * u;
    let (base, deep) = (rgb(colour), holo::mix(rgb(colour), rgb(cx.look.sung), 0.28));
    let hue = |y: f32| holo::a(holo::mix(deep, base, smooth((y + 0.85) / 1.2)), fade);
    let shape: Vec<Vec2> = rounded(Pos2::ZERO, vec2(wide, 1.7), 0.62).iter().map(|v| v.to_vec2() + vec2(off, 0.0)).collect();
    let tail = [vec2(wide / 2.0 - 0.62, 0.72), vec2(wide / 2.0 - 0.02, 0.3), vec2(wide / 2.0 - 0.02, 0.75), vec2(wide / 2.0 + 0.1, 1.12), vec2(wide / 2.0 - 0.2, 1.02)].map(|v| on(v + vec2(off, 0.0)));
    cx.out.fill(&tail, hue(0.8));
    let points: Vec<Pos2> = shape.iter().map(|v| on(*v)).collect();
    cx.out.fill(&points, hue(0.4));
    cx.out.net(2, 8, &|x, y| { let v = (y - 0.5) * 1.7; let cut = (0.62 - (0.85 - v.abs())).max(0.0); let inset = 0.62 - (0.62f32.powi(2) - cut.powi(2)).max(0.0).sqrt(); (on(vec2(off + (x * 2.0 - 1.0) * (wide / 2.0 - inset), v)), hue(v)) });
    cx.line(Face::Plain, said, at + turned * (vec2(off, 0.02) * size), [size, 1.0, turn, 0.5], holo::a(ink, alpha));
}
