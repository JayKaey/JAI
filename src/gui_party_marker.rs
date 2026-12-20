//! The party lyrics' style of a book and a marker: Highlighter.

use super::*;

/// What stands round the sung line.
const BOOK: &str = "The lamps were lit along the harbour before the boats came in, and nobody spoke for a while. \
A window stood open on the second floor, and the curtain moved whenever a tram went by. By noon the market had \
packed up its crates and the square belonged to the pigeons again. She kept the tickets in a tin with the buttons, \
under the maps and a key that fitted no door they knew. It had rained in the night, so the steps shone and the \
gutters ran for an hour after. Somebody in the house across the yard was learning the piano, always the same eight \
bars. The last bus waited with its doors open until the driver had finished his coffee. On the far side of the \
river the fields began, flat and pale, with one row of poplars. He wrote the date at the top of the page and then \
nothing else for a long time. When the fog lifted they could see the bridge, and after the bridge the hills. ";

/// A page of a book under a lamp: the sung line stands bold in it, the marker follows the voice.
pub(super) fn highlighter(cx: &mut Cx, phrase: usize) {
    let (score, look, t, u, mid, fade) = (cx.score, *cx.look, cx.t, cx.u, cx.mid, cx.fade);
    let p = &score.phrases[phrase];
    let (sung, face) = (rgb(look.sung), Face::Wide);
    let (paper, type_, other, lit) = if cx.bright() { (Color32::from_rgb(0xD6, 0xDB, 0xE7), holo::mix(sung, Color32::BLACK, 0.2), Color32::from_rgb(0x4A, 0x4C, 0x22), sung) } else { (cx.sheet().0, holo::mix(cx.sheet().0, cx.sheet().1, 0.5), holo::mix(cx.sheet().0, rgb(look.past), 0.5), cx.sheet().1) };
    let half = cx.half;
    cx.out.net(40, 14, &|x, y| { let (i, j) = ((x * 39.0).round() as usize, (y * 13.0).round() as usize); let grain = rnd(i, 81) * 0.7 + rnd(i * 14 + j, 83) * 0.3; (mid + vec2((x * 2.0 - 1.0) * half.x, (y * 2.0 - 1.0) * half.y) * u, holo::a(holo::mix(paper, Color32::BLACK, 0.06 * grain), fade)) });
    let since = t - p.from;
    let comes = 1.0 - spring(since + 0.1, 0.34, 1.0);
    // (On its way to the next line the page is only streaks.)
    let streaks = |cx: &mut Cx, strong: f32| {
        let way = Rot2::from_angle(0.2);
        let far = half.length() * 1.05;
        cx.out.net(26, 90, &|x, y| { let (i, j) = ((x * 25.0).round() as usize, (y * 89.0).round() as usize); let ink = rnd(j, 91) * 0.5 + rnd(i / 3 * 97 + j, 92) * 0.5; (mid + way * vec2((x * 2.0 - 1.0) * far, (y * 2.0 - 1.0) * far) * u, holo::a(holo::mix(paper, type_, 0.5 * ink * ink), strong * fade)) });
    };
    let pans = if phrase > 0 { smooth((comes - 0.03) / 0.3) } else { 0.0 };
    if pans > 0.97 {
        return streaks(cx, 1.0);
    }
    // (How far the voice is in the line, in ems; the page follows it.)
    let mut ends = Vec::new();
    let mut x = 0.0;
    for w in &score.words[p.first..p.first + p.n] {
        let wide = text(face, &w.text).width;
        ends.push((x, x + wide));
        x += wide + 0.27;
    }
    let long = x - 0.27;
    let at = |t: f32| (p.first..p.first + p.n).zip(&ends).filter(|(j, _)| score.words[*j].from <= t)
        .map(|(j, (from, to))| mix(*from, *to, score.progress(j, t))).fold(0.0, f32::max);
    // Let long phrases pass under the marker. Shrinking a whole book to fit the longest
    // line made portrait screens unreadable and tessellated hundreds of unnecessary rows.
    let size = mix(88.0, 99.0, smooth(since / 4.0));
    let (step, read) = (size * 1.03, (0..6).map(|k| at(t - 0.06 * k as f32)).sum::<f32>() / 6.0);
    let left = 120.0 - read * size - 14.0 * since + comes * 900.0;
    let tilt = Rot2::from_angle(-0.006);
    let rows = ((half.y + 60.0) / step) as i32 + 1;
    let drift = comes * 260.0;
    let draw = |cx: &mut Cx, face: Face, words: &str, x: f32, y: f32, size: f32, colour: Color32, shear: f32| {
        let text = text(face, words);
        let shift = x + text.width * size / 2.0;
        let visible = |_: Letter, at: Vec2| ((shift + at.x * size).abs() <= half.x + size).then_some(STILL);
        cx.out.word(&text, size * u, holo::a(colour, fade), Blur::Few, &visible, &|v| Some(mid + tilt * vec2(shift + (v.x - v.y * shear) * size, y + v.y * size) * u));
    };
    let letters: Vec<char> = BOOK.chars().collect();
    // (A stretch of the book that begins with a word, long enough for what it has to fill.)
    let piece = |salt: usize, room: f32| -> String {
        let mut from = (rnd(salt, 87) * letters.len() as f32) as usize % letters.len();
        while letters[(from + letters.len() - 1) % letters.len()] != ' ' {
            from += 1;
        }
        (0..(room / 0.36).max(0.0) as usize).map(|k| letters[(from + k) % letters.len()]).collect()
    };
    let room = cx.half.x * 2.0 / size;
    for r in -rows..=rows {
        let (y, slanted) = (r as f32 * step + drift, (phrase as i32 * 7 + r).rem_euclid(13) > 10 && r.abs() > 2);
        if y.abs() > half.y + size { continue }
        let colour = if slanted { other } else { type_ };
        if r == 0 {
            let before = piece(phrase * 31 + 5, room);
            let before = before.rsplit_once(' ').map_or("", |(line, _)| line);
            draw(cx, Face::Book, before, left - (text(Face::Book, before).width + 0.3) * size, y, size * 0.98, colour, 0.0);
            draw(cx, Face::Book, &piece(phrase * 31 + 9, room), left + (long + 0.32) * size, y, size * 0.98, colour, 0.0);
        } else {
            let salt = phrase * 128 + (r + rows) as usize;
            let slide = left * 0.9 - cx.half.x * 1.3 - size * (2.0 + 6.0 * rnd(salt, 89));
            draw(cx, Face::Book, &piece(salt, room * 1.6 + long), slide, y, size * 0.98, colour, if slanted { 0.22 } else { 0.0 });
        }
    }
    let to = at(t);
    if to > 0.0 {
        let (from, to) = (left - 0.12 * size, left + (to + 0.12) * size);
        let ring: Vec<Pos2> = rounded(Pos2::ZERO, vec2(to - from, 0.98 * size), 0.36 * size).iter().map(|v| mid + tilt * (v.to_vec2() + vec2((from + to) / 2.0, drift)) * u).collect();
        cx.out.fill(&ring, holo::a(rgb(look.mark), 0.94 * fade));
    }
    // (As far as the marker has come the type is that on it, from there on the page's.)
    for (under, colour) in [(false, lit), (true, if cx.bright() { lit } else { rgb(look.on_mark) })] {
        let mark = cx.out.mark();
        for (w, (from, _)) in score.words[p.first..p.first + p.n].iter().zip(&ends) {
            let x = left + (from + text(face, &w.text).width / 2.0) * size;
            cx.hued(face, &w.text, size * u, holo::a(colour, fade), &|v| Some(mid + tilt * vec2(x + v.x * size, drift + v.y * size) * u));
        }
        let end = mid.x + (left + (to + 0.12) * size) * u;
        cx.out.keep(mark, &|at| if under { end - at.x } else if to > 0.0 { at.x - end } else { 1.0 });
    }
    if pans > 0.0 {
        streaks(cx, pans);
    }
}
