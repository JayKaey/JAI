//! The party lyrics' style that cuts from picture to picture: Cutscene. Every phrase is a small
//! scene of its own on one card: a selected line, a map, a pile of photographs, running rows, a
//! camera, a window, a wheel, a button.

use super::*;

const BLUE: Color32 = Color32::from_rgb(0x1A, 0x6F, 0xEE);

/// The card's colours: the card itself, the type on it, gold on it, a selection on it.
struct Tone {
    card: Color32,
    ink: Color32,
    gold: Color32,
    pick: Color32,
}

pub(super) fn cutscene(cx: &mut Cx, phrase: usize) {
    let (score, look) = (cx.score, *cx.look);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (scene, i, half, u) = (phrase % 8, word - p.first, cx.half, cx.u);
    let dark = matches!(scene, 1 | 4) || (scene == 0 && i > 1) || (scene == 6 && i == 0 && p.n > 1);
    let (sung, past) = (rgb(look.sung), rgb(look.past));
    let tone = if dark {
        let card = if cx.bright() { Color32::from_rgb(0x0E, 0x0C, 0x10) } else { cx.sheet().0 };
        Tone { card, ink: holo::mix(sung, Color32::WHITE, 0.25), gold: rgb(look.mark), pick: holo::mix(card, rgb(look.mark), 0.45) }
    } else {
        let card = Color32::from_rgb(0xEA, 0xE8, 0xEC);
        Tone { card, ink: holo::mix(sung, Color32::BLACK, 0.72), gold: holo::mix(card, past, 0.75), pick: holo::mix(card, past, 0.28) }
    };
    // (The scenes are drawn for a card of one size; a narrow screen gets it smaller.)
    let zoom = (half.x * 1.92 / 1252.0).min(1.0);
    (cx.u, cx.half) = (u * zoom, half / zoom);
    cx.slab(Vec2::ZERO, CARD, [22.0, 0.0], tone.card);
    cx.out.clip(Rect::from_center_size(cx.mid, CARD * cx.u));
    [selection, map, photos, rows, camera, window, wheel, button][scene](cx, phrase, word, &tone);
    cx.out.clip(Rect::EVERYTHING);
    (cx.u, cx.half) = (u, half);
}

const CARD: Vec2 = vec2(1252.0, 941.0);

/// The size at which a line keeps within `room`.
fn fits(face: Face, words: &str, size: f32, room: f32) -> f32 {
    size.min(room / text(face, words).width.max(0.1))
}

/// The line typed, its newest word selected; a round blue button follows it.
fn selection(cx: &mut Cx, phrase: usize, word: usize, tone: &Tone) {
    let (score, t) = (cx.score, cx.t);
    let p = &score.phrases[phrase];
    let size = fits(Face::Wide, &cx.said(p.first..p.first + p.n), 142.0, 1000.0);
    let wide = |j: usize| (text(face_of(score, p.first, j), &score.words[j].text).width + 0.2) * size;
    let mut x = -(p.first..p.first + p.n).map(wide).sum::<f32>() / 2.0;
    for j in p.first..=word {
        let (w, face) = (&score.words[j], face_of(score, p.first, j));
        let long = wide(j) - 0.2 * size;
        let over = long * smooth((t - w.from) / (w.to - w.from).clamp(0.08, 0.3));
        if j == word {
            cx.slab(vec2(x + over / 2.0, 0.0), vec2(over + 14.0, size * 0.92), [0.0, 0.0], tone.pick);
            for (x, y) in [(x - 8.0, -0.5), (x + over + 8.0, 0.5)] {
                cx.slab(vec2(x, 0.0), vec2(3.0, size * 0.92), [0.0, 0.0], tone.gold);
                cx.slab(vec2(x, y * size * 0.92), Vec2::splat(20.0), [10.0, 0.0], tone.gold);
            }
        }
        let typed: String = w.text.chars().take(1 + ((t - w.from) / 0.035) as usize).collect();
        cx.line(face, &typed, vec2(x, 0.0), [size, 1.0, 0.0, 0.0], tone.ink);
        x += wide(j);
    }
    let last = &score.words[p.first + p.n - 1];
    let pop = spring(t - last.from - 0.15, 0.35, 0.65);
    if pop > 0.0 {
        let at = vec2((x + 70.0).min(CARD.x / 2.0 - 70.0), 0.0);
        cx.slab(at, Vec2::splat(92.0 * pop), [46.0 * pop, 0.0], BLUE);
        for line in [[vec2(-18.0, 0.0), vec2(18.0, 0.0)], [vec2(4.0, -14.0), vec2(18.0, 0.0)], [vec2(4.0, 14.0), vec2(18.0, 0.0)]] {
            let ends = line.map(|v| cx.on(at + v * pop));
            cx.out.stroke(&ends, false, 5.0 * cx.u, holo::a(Color32::WHITE, cx.fade));
        }
    }
}

/// (A first word of a letter or two stands in slanted type.)
fn face_of(score: &Score, first: usize, j: usize) -> Face {
    if j == first && score.words[j].text.chars().count() < 3 { Face::Serif } else { Face::Wide }
}

/// Streets at night: a way lights up to where one stands, and a pin drops there.
fn map(cx: &mut Cx, phrase: usize, word: usize, tone: &Tone) {
    let (score, t, u, fade) = (cx.score, cx.t, cx.u, cx.fade);
    let p = &score.phrases[phrase];
    let last = &score.words[p.first + p.n - 1];
    let whole = (last.to - p.from).max(0.4);
    let part = smooth((t - p.from) / whole);
    let turn = Rot2::from_angle(mix(-0.2, 0.0, part));
    let near = mix(0.86, 1.0, part);
    let here = vec2(0.0, -32.0);
    let on = |v: Vec2| here + turn * (v * near);
    let street = |cx: &mut Cx, points: &[Vec2], width: f32, strong: f32| {
        let points: Vec<Pos2> = points.iter().map(|v| cx.on(on(*v))).collect();
        cx.out.stroke(&points, false, width * u, holo::a(holo::mix(tone.card, tone.gold, strong), fade));
    };
    for k in -7..=7 {
        let k = k as f32 * 146.0 + 40.0;
        street(cx, &[vec2(k, -1000.0), vec2(k, 1000.0)], 6.0, 0.2);
        street(cx, &[vec2(-1100.0, k), vec2(1100.0, k)], 6.0, 0.2);
    }
    for (x, y) in [(220.0, -215.0), (-500.0, 215.0), (405.0, 330.0)] {
        cx.slab(on(vec2(x, y)), Vec2::splat(146.0 * near), [4.0, turn.angle()], holo::mix(tone.card, tone.gold, 0.16));
    }
    street(cx, &[vec2(-900.0, 400.0), vec2(0.0, 0.0), vec2(900.0, -640.0)], 25.0, 0.34);
    street(cx, &[vec2(0.0, -1000.0), vec2(0.0, 1000.0)], 25.0, 0.45);
    street(cx, &[vec2(-1100.0, 0.0), vec2(1100.0, 0.0)], 25.0, 0.45);
    // (The way there, drawn as the line is sung.)
    let way = [vec2(-700.0, 285.0), vec2(-430.0, 285.0), vec2(-430.0, 0.0), vec2(0.0, 0.0)];
    let mut rest = way.windows(2).map(|w| (w[1] - w[0]).length()).sum::<f32>() * smooth((t - p.from) / (whole * 0.8));
    let mut gone = vec![way[0]];
    for leg in way.windows(2) {
        let long = (leg[1] - leg[0]).length();
        if rest <= 0.0 {
            break;
        }
        gone.push(leg[0] + (leg[1] - leg[0]) * (rest / long).min(1.0));
        rest -= long;
    }
    street(cx, &gone, 15.0, 1.0);
    let beat = 0.5 + 0.5 * (t * 4.0).sin();
    cx.slab(here, Vec2::splat(70.0 + 26.0 * beat), [48.0, 0.0], holo::a(BLUE, 0.22));
    cx.slab(here, Vec2::splat(48.0), [24.0, 0.0], Color32::WHITE);
    cx.slab(here, Vec2::splat(36.0), [18.0, 0.0], BLUE);
    let drop = spring(t - last.from, 0.4, 0.6);
    if drop > 0.0 {
        let tip = here + vec2(0.0, -26.0 - 240.0 * (1.0 - drop));
        let red = holo::a(Color32::from_rgb(0xF5, 0x18, 0x3D), smooth((t - last.from) / 0.1));
        let pin: Vec<Pos2> = (0..=40).map(|k| { let a = -std::f32::consts::PI * (1.16 - 1.32 * k as f32 / 40.0); tip + vec2(0.0, -74.0) + vec2(a.cos(), a.sin()) * 40.0 }).chain([tip]).map(|v| cx.on(v)).collect();
        cx.out.fill(&pin, holo::a(red, fade));
        cx.slab(tip + vec2(0.0, -74.0), Vec2::splat(26.0), [13.0, 0.0], Color32::WHITE);
    }
    // (The sign at the bottom: the last words sung.)
    cx.slab(vec2(-165.0, 285.0), vec2(790.0, 195.0), [16.0, 0.0], holo::mix(tone.card, tone.gold, 0.045));
    for k in 0..5 {
        cx.slab(vec2(-520.0 + 30.0 * k as f32, 215.0), vec2(19.0, 6.0), [3.0, 0.0], tone.gold);
    }
    let from = word.saturating_sub((word - p.first) % 2);
    let size = fits(Face::Wide, &cx.said(from..(from + 2).min(p.first + p.n)), 104.0, 700.0);
    let typed = cx.typed(from..word + 1);
    cx.line(Face::Wide, &typed, vec2(-535.0, 300.0), [size, 1.0, 0.0, 0.0], tone.ink);
}

/// Photographs fall on a pile, one to a word, over the line.
fn photos(cx: &mut Cx, phrase: usize, word: usize, tone: &Tone) {
    let (score, look, t, u, fade) = (cx.score, *cx.look, cx.t, cx.u, cx.fade);
    let p = &score.phrases[phrase];
    for k in 0..(word - p.first + 2).min(6) {
        let from = score.words[(p.first + k).saturating_sub(1).max(p.first)].from + if k == 0 { -0.2 } else { 0.0 };
        let fall = spring(t - from, 0.4, 0.72);
        let turn = [-0.13, 0.09, -0.06, 0.2, -0.17, 0.05][k] + 0.25 * (1.0 - fall);
        let at = vec2([-70.0, 60.0, -10.0, 40.0, -40.0, 20.0][k], -65.0 + [10.0, -14.0, 6.0, -4.0, 12.0, 0.0][k]);
        let size = vec2(900.0, 585.0) * mix(1.5, 1.0, fall);
        let shown = smooth((t - from) / 0.08);
        let rot = Rot2::from_angle(turn);
        let shape = |grow: f32| rounded(Pos2::ZERO, size + Vec2::splat(grow), 8.0 + grow.max(0.0) / 2.0).iter().map(|v| cx.mid + (at + rot * v.to_vec2()) * u).collect::<Vec<_>>();
        let photo = shape(-34.0);
        cx.out.haze(Color32::from_black_alpha((70.0 * shown * fade) as u8), &|x| rounded(Pos2::ZERO, size + Vec2::splat(80.0 * x - 25.0), 14.0 + 36.0 * x).iter().map(|v| cx.mid + (at + vec2(0.0, 14.0) + rot * v.to_vec2()) * u).collect());
        cx.slab(at, size, [8.0, turn], holo::a(Color32::WHITE, shown));
        cx.out.fill(&photo, holo::a(Color32::from_rgb(0x1A, 0x1B, 0x1E), shown * fade));
        // (What is on it: the song's own light, low on a black evening.)
        let inner = size - Vec2::splat(34.0);
        let (glow, mid) = (rgb(look.glow[k % 3]), cx.mid);
        cx.out.net(9, 7, &|x, y| { let v = vec2((x - 0.5) * inner.x, (y - 0.5) * inner.y); let light = (1.0 - ((x - 0.25 - 0.5 * rnd(k, 93)) * 1.5).powi(2)).max(0.0) * smooth(y * 1.3 - 0.2); (mid + (at + rot * v) * u, holo::a(glow, 0.62 * light * shown * fade)) });
    }
    let size = fits(Face::Wide, &cx.said(p.first..p.first + p.n), 122.0, 1120.0);
    let all = text(Face::Wide, &cx.said(p.first..p.first + p.n)).width * size;
    let typed = cx.typed(p.first..word + 1);
    cx.line(Face::Wide, &typed, vec2(-all / 2.0, 342.0), [size, 1.0, 0.0, 0.0], tone.ink);
}

/// The line over and over in slanting rows that run against each other, the sung word on a pill.
fn rows(cx: &mut Cx, phrase: usize, word: usize, tone: &Tone) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let line = format!("{}. ", cx.said(p.first..p.first + p.n));
    let long = text(Face::Wide, &line).width * 108.0;
    let row = line.repeat((1700.0 / long).ceil() as usize + 1);
    let pale = holo::mix(tone.card, tone.gold, 0.6);
    let rot = Rot2::from_angle(-0.155);
    for r in -3i32..=3 {
        let run = if r.rem_euclid(2) == 0 { 1.0 } else { -1.0 } * (t - p.from) * 130.0 + rnd((r + 9) as usize, 97) * long;
        let colour = [pale, tone.gold, tone.ink, tone.ink, pale, tone.gold, pale][(r + 3) as usize];
        cx.line(Face::Wide, &row, rot * vec2(-850.0 - long + run.rem_euclid(long), r as f32 * 174.0 + 70.0), [108.0, 1.0, -0.155, 0.0], colour);
    }
    let w = &score.words[word];
    let size = fits(Face::Wide, &w.text, 100.0, 900.0);
    let pop = mix(0.6, 1.0, spring(t - w.from, 0.25, 0.65));
    let typed = cx.typed(word..word + 1);
    let wide = text(Face::Wide, &typed).width * size + 74.0;
    cx.slab(Vec2::ZERO, vec2(wide, size * 1.22) * pop, [size * 0.52 * pop, 0.0], rgb(look.mark));
    cx.line(Face::Wide, &typed, Vec2::ZERO, [size * pop, 1.0, 0.0, 0.5], holo::mix(rgb(look.on_mark), rgb(look.sung), 0.3));
}

/// A camera's screen: words cut out of paper stuck on the picture.
fn camera(cx: &mut Cx, phrase: usize, word: usize, tone: &Tone) {
    let (score, t, u, fade) = (cx.score, cx.t, cx.u, cx.fade);
    let p = &score.phrases[phrase];
    let i = word - p.first;
    let title = cx.said(p.first..p.first + p.n);
    cx.line(Face::Wide, &title, vec2(0.0, -400.0), [fits(Face::Wide, &title, 50.0, 480.0), 1.0, 0.0, 0.5], tone.ink);
    let faint = holo::a(tone.ink, 0.7 * fade);
    for (a, b) in [(vec2(-9.0, -9.0), vec2(9.0, 9.0)), (vec2(-9.0, 9.0), vec2(9.0, -9.0))] {
        let ends = [a, b].map(|v| cx.on(vec2(-290.0, -400.0) + v));
        cx.out.stroke(&ends, false, 2.5 * u, faint);
    }
    for k in 0..4 {
        cx.slab(vec2(276.0 + 14.0 * (k % 2) as f32, -407.0 + 14.0 * (k / 2) as f32), Vec2::splat(9.0), [1.0, 0.0], holo::a(tone.ink, 0.7));
    }
    let snap = spring(t - score.words[word].from, 0.3, 0.7);
    cx.slab(vec2(0.0, -22.0), vec2(606.0, 594.0), [130.0, 0.0], holo::mix(holo::mix(tone.card, Color32::WHITE, 0.06), tone.ink, if i > 0 { 0.17 } else { 0.0 }));
    // (Two words to a picture, a plus between them.)
    let from = p.first + i / 2 * 2;
    for j in from..=word {
        let (w, side) = (&score.words[j], if (j - from) == 0 { -1.0 } else { 1.0 });
        let caps = text(Face::Narrow, &w.text.to_uppercase());
        let size = 215.0f32.min(430.0 / caps.width.max(0.1));
        let at = vec2(side * (303.0 - caps.width * size * 0.5).max(30.0), -22.0 + side * 150.0);
        let turn = side * 0.085;
        let rot = Rot2::from_angle(turn);
        cx.spell(Some(j), &caps, &|l, mid| {
            let pop = spring(t - w.from - 0.05 * l.i as f32, 0.22, 0.6);
            let off = rnd(j * 16 + l.i as usize, 99) - 0.5;
            (pop > 0.0).then(|| (at + rot * (mid * size + vec2(0.0, off * 0.12 * size)), size * pop * (1.0 + 0.14 * off), turn + off * 0.24, tone.ink, 1.0))
        });
    }
    if word > from {
        for size in [vec2(104.0, 22.0), vec2(22.0, 104.0)] {
            cx.slab(vec2(8.0, -22.0), size * snap, [11.0 * snap, 0.0], tone.gold);
        }
    }
    let press = 1.0 - 0.22 * (1.0 - smooth((t - score.words[word].from) / 0.25));
    let ring = circle(cx.on(vec2(0.0, 366.0)), 53.0 * u);
    cx.out.stroke(&ring, true, 3.0 * u, holo::a(tone.ink, fade));
    cx.slab(vec2(0.0, 366.0), Vec2::splat(92.0 * press), [46.0 * press, 0.0], tone.ink);
}

/// A window opens with the line as its title; the last word comes on a note of its own.
fn window(cx: &mut Cx, phrase: usize, word: usize, tone: &Tone) {
    let (score, look, t, u, fade) = (cx.score, *cx.look, cx.t, cx.u, cx.fade);
    let p = &score.phrases[phrase];
    let opens = spring(t - p.from + 0.1, 0.45, 0.8);
    let (turn, size, at) = (0.085 - 0.02 * (t - p.from), vec2(1040.0, 655.0) * mix(0.8, 1.0, opens), vec2(22.0, 0.0));
    let rot = Rot2::from_angle(turn);
    let (mid, zoom) = (cx.mid, size.x / 1040.0);
    cx.out.haze(Color32::from_black_alpha((80.0 * fade) as u8), &|x| rounded(Pos2::ZERO, size + Vec2::splat(90.0 * x - 25.0), 18.0 + 40.0 * x).iter().map(|v| mid + (at + vec2(0.0, 18.0) + rot * v.to_vec2()) * u).collect());
    cx.slab(at, size, [16.0, turn], Color32::WHITE);
    let glass = vec2(size.x - 26.0, size.y - 98.0 * zoom);
    let inside = at + rot * vec2(0.0, 36.0 * zoom);
    cx.slab(inside, glass, [3.0, turn], Color32::from_rgb(0x1A, 0x1B, 0x1E));
    let glow = rgb(look.glow[1]);
    cx.out.net(13, 9, &|x, y| { let light = (1.0 - ((x - 0.5 - 0.3 * (t * 0.7).sin()) * 1.6).powi(2)).max(0.0) * smooth(y * 1.2 - 0.25); (mid + (inside + rot * vec2((x - 0.5) * glass.x, (y - 0.5) * glass.y)) * u, holo::a(glow, 0.6 * light * fade)) });
    let bar = -size.y / 2.0 + 43.0 * zoom;
    for (k, colour) in [Color32::from_rgb(0xF5, 0x18, 0x3D), tone.gold, BLUE].into_iter().enumerate() {
        cx.slab(at + rot * vec2(-size.x / 2.0 + (36.0 + 28.0 * k as f32) * zoom, bar), Vec2::splat(18.0 * zoom), [9.0 * zoom, 0.0], colour);
    }
    let noted = p.n > 2 && word + 1 == p.first + p.n;
    let titled = p.first..p.first + p.n - usize::from(p.n > 2);
    let big = fits(Face::Wide, &cx.said(titled.clone()), 54.0, 820.0) * zoom;
    let typed = cx.typed(titled);
    let wide = cx.line(Face::Wide, &typed, at + rot * vec2(-size.x / 2.0 + 120.0 * zoom, bar), [big, 1.0, turn, 0.0], tone.ink);
    if !noted && (t * 2.0).fract() < 0.6 {
        cx.slab(at + rot * vec2(-size.x / 2.0 + 126.0 * zoom + wide, bar), vec2(3.0, big), [0.0, turn], tone.ink);
    }
    // (Its tools at the corners.)
    cx.slab(vec2(-345.0, 378.0), vec2(500.0, 78.0), [39.0, 0.0], Color32::WHITE);
    for (k, colour) in [tone.ink, BLUE, tone.gold, rgb(look.sung), rgb(look.mark)].into_iter().enumerate() {
        cx.slab(vec2(-255.0 + 40.0 * k as f32, 378.0), Vec2::splat(24.0), [12.0, 0.0], colour);
        cx.slab(vec2(-548.0 + 48.0 * k as f32, 386.0), vec2(16.0, 34.0), [4.0, 0.0], tone.pick);
    }
    if noted {
        let w = &score.words[word];
        let come = spring(t - w.from, 0.4, 0.75);
        let (turn, at) = (-0.05, vec2(330.0, 250.0 + 420.0 * (1.0 - come)));
        let rot = Rot2::from_angle(turn);
        cx.out.haze(Color32::from_black_alpha((70.0 * fade) as u8), &|x| rounded(Pos2::ZERO, vec2(560.0, 360.0) + Vec2::splat(70.0 * x - 20.0), 26.0 + 30.0 * x).iter().map(|v| mid + (at + vec2(0.0, 12.0) + rot * v.to_vec2()) * u).collect());
        cx.slab(at, vec2(560.0, 360.0), [26.0, turn], Color32::from_rgb(0xFA, 0xF8, 0xEC));
        let typed = cx.typed(word..word + 1);
        cx.line(Face::Wide, &typed, at + rot * vec2(-230.0, -60.0), [fits(Face::Wide, &w.text, 118.0, 470.0), 1.0, turn, 0.0], tone.ink);
        for k in 0..3 {
            cx.slab(at + rot * vec2(-20.0 * k as f32, 40.0 + 40.0 * k as f32), vec2(460.0 - 40.0 * k as f32, 4.0), [2.0, turn], tone.pick);
        }
    }
}

/// Two wheels roll the words through their windows.
fn wheel(cx: &mut Cx, phrase: usize, word: usize, tone: &Tone) {
    let (score, t) = (cx.score, cx.t);
    let p = &score.phrases[phrase];
    let first = &score.words[p.first];
    let size = fits(Face::Wide, &first.text, 112.0, 420.0);
    if p.n < 2 || word == p.first {
        let typed = cx.typed(p.first..p.first + 1);
        cx.line(Face::Wide, &typed, vec2(-545.0, 0.0), [size, 1.0, 0.0, 0.0], tone.ink);
        return;
    }
    cx.line(Face::Wide, &first.text, vec2(-545.0, 0.0), [size, 1.0, 0.0, 0.0], holo::mix(tone.card, Color32::BLACK, 0.1));
    let place = flow(&score.words, t, p.first, 0.3) - p.first as f32;
    for (column, x) in [(0, 10.0), (1, 345.0)] {
        cx.slab(vec2(x, 0.0), vec2(312.0, 156.0), [16.0, 0.0], tone.pick);
        // (The second wheel is a word ahead.)
        let place = place + column as f32;
        for k in 0..p.n + 2 {
            let off = k as f32 - place;
            if off.abs() > 1.6 {
                continue;
            }
            let said = &score.words[p.first + k % p.n].text;
            let near = 1.0 - smooth(off.abs() * 1.4);
            let size = fits(Face::Wide, said, mix(98.0, 122.0, near), 290.0);
            let colour = holo::mix(holo::a(tone.gold, 0.75), tone.ink, near);
            cx.line(Face::Wide, said, vec2(x, off * 132.0), [size, 1.0, 0.0, 0.5], holo::a(colour, 1.0 - smooth((off.abs() - 0.9) / 0.6)));
        }
    }
}

/// The line on a button that grows with it.
fn button(cx: &mut Cx, phrase: usize, word: usize, _: &Tone) {
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let all = cx.said(p.first..p.first + p.n);
    let size = fits(Face::Wide, &all, 118.0, 1000.0);
    let grown: f32 = (p.first..=word).map(|j| { let w = &score.words[j]; (text(Face::Wide, &w.text).width + if j > p.first { 0.26 } else { 0.0 }) * size * spring(t - w.from, 0.28, 0.75) }).sum();
    let press = 1.0 - 0.06 * (1.0 - smooth((t - score.words[word].from) / 0.2));
    cx.slab(Vec2::ZERO, vec2(grown + 84.0, size * 1.68) * press, [54.0 * press, 0.0], rgb(look.mark));
    let typed = cx.typed(p.first..word + 1);
    cx.line(Face::Wide, &typed, vec2(-grown / 2.0 * press, 0.0), [size * press, 1.0, 0.0, 0.0], holo::mix(rgb(look.on_mark), rgb(look.sung), 0.3));
}
