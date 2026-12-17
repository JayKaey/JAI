//! The party lyrics' styles that stand in a room of their own: Blocks, Tumble, Highway,
//! Departures and Arcade.

use super::super::draw::haze_ring;
use super::super::type_::in_order;
use super::*;

/// Letters of solid block that fall onto a floor which mirrors them; the words before stand
/// further back, and the eye swings to the other side with every word.
pub(super) fn blocks(cx: &mut Cx, phrase: usize) {
    const FAR: f32 = 1700.0;
    const DEEP: f32 = 0.34;
    const FLOOR: f32 = 205.0;
    let (score, look) = (cx.score, *cx.look);
    let own = cx.own(phrase, 2);
    cx.shutter = QUICK;
    let (word, first) = (own.end - 1, score.phrases[phrase].first);
    let side = |j: usize| if j % 2 == 0 { 0.4 } else { -0.4 };
    let turn = move |t: f32| side(first) + (first + 1..=word).map(|j| (side(j) - side(j - 1)) * spring(t - score.words[j].from, 0.55, 0.95)).sum::<f32>() + 0.06 * (t * 0.6).sin();
    let (sung, past, depth, ground) = (rgb(look.sung), rgb(look.past), rgb(look.depth), rgb(look.ground));
    for j in own {
        let w = &score.words[j];
        let front = j == word;
        let set = Set { falls: Some(w.from), ..cx.word(j, false) };
        let size = cx.fit(&set, 350.0, (cx.half.x * 1.35).min(1250.0));
        let face = if front { sung } else { past };
        let layers = if front { 22 } else { 9 };
        for mirrored in [true, false] {
            let (mid, u) = (cx.mid, cx.u);
            if mirrored {
                // (The floor shows them fainter the deeper they go.)
                let (face, fade) = (holo::mix(ground, face, 0.42), cx.fade);
                cx.out.tint = Some(Box::new(move |at| { let down = ((at.y - mid.y) / u - FLOOR) / 210.0; holo::a(face, fade * (1.0 - smooth(down)) * 0.6) }));
            }
            for k in (0..=layers).rev().filter(|k| !mirrored || *k == 0) {
                let deep = k as f32 / layers as f32;
                let colour = if k == 0 { face } else { holo::mix(holo::mix(ground, if front { depth } else { face }, 0.85), ground, deep * 0.55) };
                let place = |t: f32| {
                    let back = (flow(&score.words, t, first, 0.36) - j as f32).max(0.0) * 1050.0;
                    let pose = [turn(t), 0.3];
                    let way: Way = Box::new(move |v| {
                        let up = (0.36 - v.y) * size;
                        seen([v.x * size, FLOOR + if mirrored { up + 10.0 } else { -up }, back + (deep - 0.5) * DEEP * size], pose, FAR).map(|(at, _)| at)
                    });
                    Stand { size, way, colour, alpha: 1.0 - smooth((back - 1300.0) / 800.0) }
                };
                let now = place(cx.t);
                cx.stamp(&set, now, 1.0, if k == 0 { Blur::None } else { Blur::Few });
            }
            cx.out.tint = None;
        }
    }
}

/// A box that turns its next side to Sir with every word, as wide as that word.
pub(super) fn tumble(cx: &mut Cx, phrase: usize) {
    const FAR: f32 = 2300.0;
    const HALF: f32 = 215.0;
    let (score, look, t) = (cx.score, *cx.look, cx.t);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (from, ground) = (score.words[word].from, rgb(look.ground));
    let sizes: Vec<f32> = (word.saturating_sub(1).max(p.first)..=word).map(|j| cx.fit(&cx.word(j, false), 345.0, (cx.half.x * 1.34).min(1280.0))).collect();
    let wide = |j: usize, size: f32| cx.wide(&cx.word(j, false)) * size / 2.0 + 80.0;
    let (last, now) = (wide(word.saturating_sub(1).max(p.first), sizes[0]), wide(word, *sizes.last().unwrap_or(&200.0)));
    let half = mix(last, now, spring(t - from, 0.3, 0.8)) * (1.0 + 0.02 * cx.kick);
    // (A quarter turn to each word; seen from a little above, from the left and the right in turn.)
    let turned = flow(&score.words, t, p.first, 0.34) - word as f32;
    let aside = |j: usize| if j % 2 == 0 { 0.3 } else { -0.3 };
    let pose = [mix(aside(word + 1), aside(word), spring(t - from, 0.45, 0.95)) + 0.05 * (t * 0.7).sin(), 0.24 + 0.04 * (t * 0.9).cos()];
    let hop = -70.0 * (((t - from) / 0.3).clamp(0.0, 1.0) * std::f32::consts::PI).sin();
    let on = move |x: f32, y: f32, angle: f32| {
        let (sin, cos) = angle.sin_cos();
        seen([x, y * cos + HALF * sin, y * sin - HALF * cos], pose, FAR).map(|(at, _)| at + vec2(0.0, 10.0 + hop))
    };
    let side = |cx: &mut Cx, ring: [Option<Vec2>; 4], colour: Color32| {
        let Some(ring) = ring.into_iter().collect::<Option<Vec<Vec2>>>() else { return false };
        // (Only what faces the eye.)
        if (ring[1] - ring[0]).rot90().dot(ring[2] - ring[1]) >= 0.0 {
            return false;
        }
        let ring: Vec<Pos2> = ring.into_iter().map(|v| cx.on(v)).collect();
        cx.out.fill(&ring, holo::a(colour, cx.fade));
        cx.out.stroke(&ring, true, 3.0 * cx.u, holo::a(Color32::WHITE, 0.35 * cx.fade));
        true
    };
    let shade = holo::mix(rgb(look.depth), ground, 0.55);
    for end in [-1.0, 1.0] {
        let corner = |y: f32, z: f32| { let (sin, cos) = (turned * -FRAC_PI_2).sin_cos(); seen([end * half, y * cos - z * sin, y * sin + z * cos], pose, FAR).map(|(at, _)| at + vec2(0.0, 10.0 + hop)) };
        let ring = [corner(-HALF, end * HALF), corner(-HALF, -end * HALF), corner(HALF, -end * HALF), corner(HALF, end * HALF)];
        side(cx, ring, shade);
    }
    for (k, j) in (word as i64 - 2..=word as i64 + 1).enumerate() {
        let angle = (j as f32 - word as f32 - turned) * FRAC_PI_2;
        let (colour, ink) = [(look.sung, look.ground), (look.mark, look.on_mark), (look.past, look.ground)][j.rem_euclid(3) as usize];
        // (The light falls on what faces the eye.)
        let light = 0.45 + 0.55 * angle.cos().max(0.0);
        let shows = side(cx, [on(-half, -HALF, angle), on(half, -HALF, angle), on(half, HALF, angle), on(-half, HALF, angle)], holo::mix(ground, rgb(colour), light));
        if shows && (p.first..=word).contains(&(j as usize)) && k > 0 {
            let size = if j as usize == word { sizes[sizes.len() - 1] } else { sizes[0] }.min((2.0 * half - 60.0) / cx.wide(&cx.word(j as usize, false)));
            let way: Way = Box::new(move |v| on(v.x * size, v.y * size, angle));
            cx.stamp(&Set { on: Some(rgb(colour)), ..cx.word(j as usize, false) }, Stand { size, way, colour: rgb(ink), alpha: 1.0 }, 1.0, Blur::None);
        }
    }
}

/// Words painted on a road that runs to the horizon, where the music stands as a town before a
/// low sun.
pub(super) fn highway(cx: &mut Cx, phrase: usize) {
    const FAR: f32 = 760.0;
    const EYE: f32 = 350.0;
    const STEP: f32 = 1250.0;
    const HORIZON: f32 = -165.0;
    let (score, look, t, half) = (cx.score, *cx.look, cx.t, cx.half);
    let p = &score.phrases[phrase];
    let own = cx.own(phrase, 1);
    let (sung, past, mark, depth, ground) = (rgb(look.sung), rgb(look.past), rgb(look.mark), rgb(look.depth), rgb(look.ground));
    let on = |x: f32, y: f32, z: f32| seen([x, y, z], [0.0, 0.0], FAR).map(|(at, _)| at + vec2(0.0, HORIZON));
    let gone = |t: f32| flow(&score.words, t, 0, 0.4) * STEP + t * 120.0;
    let deep = gone(t);
    // (The sun, cut by bars that widen downwards.)
    let sun = 235.0 + 14.0 * cx.kick;
    cx.out.haze(holo::a(mark, 0.34 * cx.fade), &|x| haze_ring(cx.mid + vec2(0.0, HORIZON - 40.0) * cx.u, sun * (1.0 + 0.9 * x) * cx.u));
    let bars = 11;
    for k in 0..bars {
        let (top, low) = (-1.0 + 2.0 * k as f32 / bars as f32, -1.0 + 2.0 * (k as f32 + mix(1.0, 0.42, k as f32 / bars as f32)) / bars as f32);
        let edge = |y: f32, side: f32| cx.on(vec2(side * (1.0 - y * y).max(0.0).sqrt() * sun, HORIZON - 40.0 + y * sun));
        let ring: Vec<Pos2> = (0..=8).map(|i| edge(mix(top, low, i as f32 / 8.0), -1.0)).chain((0..=8).rev().map(|i| edge(mix(top, low, i as f32 / 8.0), 1.0))).collect();
        cx.out.fill(&ring, holo::a(holo::mix(mark, sung, k as f32 / bars as f32), cx.fade));
    }
    let town = 64;
    for k in 0..town {
        let x = (k as f32 + 0.5) / town as f32 * 2.0 - 1.0;
        let high = 16.0 + 46.0 * rnd(k, 65) + 170.0 * cx.loud(x.abs());
        let wide = half.x * 2.0 / town as f32;
        cx.slab(vec2(x * half.x, HORIZON - high / 2.0), vec2(wide * 0.92, high), [2.0, 0.0], holo::mix(ground, depth, 0.16 + 0.2 * rnd(k, 66)));
        for floor in 0..(high / 24.0) as usize {
            if rnd(k * 31 + floor, 67) < 0.55 {
                cx.slab(vec2(x * half.x + (rnd(k * 17 + floor, 68) - 0.5) * wide * 0.4, HORIZON - 14.0 - 24.0 * floor as f32), vec2(7.0, 9.0), [1.0, 0.0], holo::mix(ground, mark, 0.75));
            }
        }
    }
    let flat = |cx: &mut Cx, x: [f32; 2], z: [f32; 2], colour: Color32, alpha: f32| {
        let ring = [on(x[0], EYE, z[1]), on(x[1], EYE, z[1]), on(x[1], EYE, z[0]), on(x[0], EYE, z[0])];
        if let Some(ring) = ring.into_iter().collect::<Option<Vec<Vec2>>>() {
            let ring: Vec<Pos2> = ring.into_iter().map(|v| cx.on(v)).collect();
            cx.out.fill(&ring, holo::a(colour, alpha * cx.fade));
        }
    };
    let near = -0.8 * FAR;
    flat(cx, [-860.0, 860.0], [near, 30_000.0], holo::mix(ground, Color32::WHITE, 0.07), 0.92);
    for x in [-835.0, 835.0] {
        flat(cx, [x - 9.0, x + 9.0], [near, 30_000.0], past, 0.9);
    }
    for k in 0..26 {
        let z = near + 320.0 * k as f32 + 320.0 - deep.rem_euclid(320.0);
        let seen_at = 1.0 - smooth((z - 4500.0) / 3500.0);
        for x in [-610.0, 610.0] {
            flat(cx, [x - 8.0, x + 8.0], [z.max(near), (z + 150.0).max(near)], past, 0.55 * seen_at);
        }
        // (Lamps on both sides, every second dash.)
        let post = (deep / 320.0).floor() as i64 + k;
        if post % 2 == 0 {
            for x in [-1010.0, 1010.0] {
                if let (Some(foot), Some(top)) = (on(x, EYE, z), on(x, EYE - 420.0, z)) {
                    let (r, alpha) = (11.0 * FAR / (FAR + z), seen_at * cx.fade);
                    cx.out.stroke(&[cx.on(foot), cx.on(top)], false, r * 0.45 * cx.u, holo::a(past, 0.5 * alpha));
                    let lamp = cx.on(top);
                    let u = cx.u;
                    cx.out.haze(holo::a(mark, 0.5 * alpha), &|x| haze_ring(lamp, r * (1.0 + 5.0 * x) * u));
                    cx.out.fill(&circle(lamp, r * u), holo::a(Color32::WHITE, 0.9 * alpha));
                }
            }
        }
    }
    let word = own.end - 1;
    for j in (own.start..(word + 3).min(p.first + p.n)).rev() {
        let set = cx.word(j, false);
        let size = cx.fit(&set, 375.0, (half.x * 1.24).min(990.0));
        // (Further off where letters that hang low would run off the screen, below or beside it.)
        let near = (EYE / (half.y - 30.0 - HORIZON)).max(cx.wide(&set) * size / (1.92 * half.x)) * FAR - FAR;
        let rest = (near + text(set.face, set.text).reach()[1] * size * 2.2).max(110.0);
        cx.show(&set, |t| {
            let away = j as f32 * STEP + t * 120.0 - gone(t);
            let way: Way = Box::new(move |v| seen([v.x * size, EYE, away + rest - v.y * size * 2.2], [0.0, 0.0], FAR).map(|(at, _)| at + vec2(0.0, HORIZON)));
            let colour = if j == word { sung } else if j < word { past } else { holo::mix(rgb(look.next), ground, 0.25) };
            Some(Stand { size: size * FAR / (FAR + away.max(-400.0)), way, colour, alpha: 1.0 - smooth((away - 2000.0) / 1500.0) })
        });
    }
}

/// A board of flaps, as in an old station: each letter of a word turns through a few others and
/// stops as the word is sung.
pub(super) fn departures(cx: &mut Cx, phrase: usize) {
    /// A flap's height for its width.
    const TALL: f32 = 1.5;
    let (score, look, t, half) = (cx.score, *cx.look, cx.t, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let said: Vec<Vec<char>> = score.words[p.first..p.first + p.n].iter().map(|w| in_order(&w.text.to_uppercase())).collect();
    // (As many flaps to a row as make them largest.)
    let rows = |columns: usize| {
        let mut rows: Vec<(Vec<usize>, usize)> = vec![(Vec::new(), 0)];
        for (i, letters) in said.iter().enumerate() {
            let last = rows.last_mut().expect("never empty");
            if last.1 > 0 && last.1 + 1 + letters.len() > columns {
                rows.push((vec![i], letters.len()));
            } else {
                last.1 += letters.len() + usize::from(last.1 > 0);
                last.0.push(i);
            }
        }
        rows
    };
    let longest = said.iter().map(Vec::len).max().unwrap_or(1).max(5);
    let (flap, columns, rows) = (longest..=longest.max(18)).map(|n| { let rows = rows(n); ((half.x * 1.86 / n as f32).min(half.y * 1.76 / (rows.len() as f32 * TALL * 1.07)).min(205.0), n, rows) }).max_by(|a, b| a.0.total_cmp(&b.0)).expect("one at least");
    let bright = cx.bright();
    let (board, ink) = (if bright { Color32::from_gray(38) } else { holo::mix(rgb(look.ground), Color32::WHITE, 0.11) }, if bright { rgb(look.mark) } else { rgb(look.past) });
    let turns = 7.0;
    for (r, (row, _)) in rows.iter().enumerate() {
        let letters: Vec<Option<(char, usize, usize)>> = row.iter().enumerate().flat_map(|(k, i)| (k > 0).then_some(None).into_iter().chain(said[*i].iter().enumerate().map(move |(n, c)| Some((*c, p.first + i, n))))).collect();
        for c in 0..columns {
            let at = vec2((c as f32 - (columns - 1) as f32 / 2.0) * flap, (r as f32 - (rows.len() - 1) as f32 / 2.0) * flap * TALL * 1.07);
            let cell = letters.get(c).copied().flatten();
            let lit = cell.is_some_and(|c| c.1 == word);
            let ground = if lit { holo::mix(board, rgb(look.sung), 0.2) } else { board };
            cx.slab(at, vec2(flap * 0.93, flap * TALL), [flap * 0.08, 0.0], ground);
            // (When it stops: with its letter, or, empty, as the board is set.)
            let stops = cell.map_or(p.from + 0.02 * ((c * 7 + r * 5) % 9) as f32, |(_, j, n)| score.words[j].from + 0.016 * n as f32);
            let left = (stops - t) * turns / 0.3;
            let (shown, squash) = if left <= 0.0 { (cell.map(|c| c.0), 1.0) } else if left < turns { (Some((b'A' + (rnd(c * 31 + r * 7 + left as usize, 69) * 25.9) as u8) as char), (left.fract() * std::f32::consts::PI).cos().abs().max(0.08)) } else { (None, 1.0) };
            if let Some(letter) = shown {
                let letter = letter.to_string();
                let set = Set::plain(&letter, Face::Narrow);
                // (All as high; a broad one is drawn in.)
                let size = flap * 1.62;
                let narrow = (flap * 0.8 / (cx.wide(&set) * size)).min(1.0);
                let colour = if left > 0.0 { holo::mix(ink, board, 0.45) } else if lit { rgb(look.sung) } else { ink };
                let colour = cell.filter(|_| left <= 0.0).and_then(|(_, j, _)| cx.named(&score.words[j].text, Color32::WHITE)).unwrap_or(colour);
                let way = Box::new(move |v: Vec2| Some(at + vec2(v.x * narrow, v.y * squash) * size));
                cx.stamp(&set, Stand { size, way, colour, alpha: 1.0 }, 1.0, Blur::None);
            }
            // (The gap between its two flaps, and the pins that hold them.)
            let gap = [cx.on(at - vec2(flap * 0.465, 0.0)), cx.on(at + vec2(flap * 0.465, 0.0))];
            cx.out.stroke(&gap, false, flap * 0.022 * cx.u, holo::a(holo::mix(board, Color32::BLACK, 0.75), cx.fade));
            for side in [-1.0, 1.0] {
                cx.slab(at + vec2(side * flap * 0.45, 0.0), vec2(flap * 0.035, flap * 0.15), [2.0, 0.0], holo::mix(board, Color32::WHITE, 0.25));
            }
        }
    }
}

/// A game of square dots: the words are ledges over the stars, and a small fellow jumps from one
/// to the next, landing on each as it is sung.
pub(super) fn arcade(cx: &mut Cx, phrase: usize) {
    /// The fellow, row by row: 1 his body, 2 his eyes.
    const FELLOW: [[u8; 9]; 9] = [[0, 0, 0, 0, 1, 0, 0, 0, 0], [0, 0, 1, 1, 1, 1, 1, 0, 0], [0, 1, 1, 1, 1, 1, 1, 1, 0], [0, 1, 2, 1, 1, 2, 1, 1, 0], [0, 1, 2, 1, 1, 2, 1, 1, 0], [0, 1, 1, 1, 1, 1, 1, 1, 0], [1, 0, 1, 1, 1, 1, 1, 0, 1], [0, 0, 1, 1, 0, 1, 1, 0, 0], [0, 0, 1, 0, 0, 0, 1, 0, 0]];
    const DOT: f32 = 12.0;
    const FOOT: f32 = 105.0;
    /// Half as high as the capitals, in ems.
    const CAP: f32 = 0.4375;
    let (score, look, t, half) = (cx.score, *cx.look, cx.t, cx.half);
    let own = cx.own(phrase, 2);
    let (word, first) = (own.end - 1, own.start);
    let last = (word + 3).min(score.phrases[phrase].first + score.phrases[phrase].n);
    let sizes: Vec<f32> = (first..last).map(|j| 180.0f32.min((half.x * 1.5).min(1300.0) / text(Face::Pixel, &score.words[j].text).width.max(0.1))).collect();
    let wide = |j: usize| text(Face::Pixel, &score.words[j].text).width * sizes[j - first];
    let gap = |j: usize| (wide(j - 1) + wide(j)) / 2.0 + 130.0;
    // (Where a ledge stands from the sung one, and how far the eye has still to go there.)
    let from_sung = |j: usize| if j > word { (word + 1..=j).map(gap).sum::<f32>() } else { -(j + 1..=word).map(gap).sum::<f32>() };
    let to_go = |t: f32| (first + 1..=word).map(|j| gap(j) * (1.0 - spring(t - score.words[j].from, 0.4, 0.95))).sum::<f32>();
    let high = |j: usize| FOOT + (rnd(j, 70) - 0.5) * 170.0;
    let (sung, past, mark, depth, ground) = (rgb(look.sung), rgb(look.past), rgb(look.mark), rgb(look.depth), rgb(look.ground));
    let moved = to_go(t);
    let square = |cx: &mut Cx, at: Vec2, size: f32, colour: Color32| cx.slab(at, Vec2::splat(size), [0.0, 0.0], colour);
    for k in 0..90 {
        let near = 0.25 + 0.75 * rnd(k, 71);
        let x = (rnd(k, 72) * 2.0 * half.x + (moved - word as f32 * 420.0) * 0.35 * near).rem_euclid(2.0 * half.x) - half.x;
        let shine = 0.35 + 0.65 * (t * (1.0 + 2.0 * rnd(k, 73)) + k as f32).sin().abs();
        square(cx, vec2(x, (rnd(k, 74) * 2.0 - 1.0) * half.y), 5.0 + 6.0 * near, holo::a(holo::mix(past, Color32::WHITE, 0.4), 0.55 * near * shine));
    }
    for j in first..last {
        let w = &score.words[j];
        let (x, size) = (from_sung(j) + moved, sizes[j - first]);
        let since = t - w.from;
        // (It gives under him as he lands.)
        let dip = if since > 0.0 { 34.0 * (-since * 7.0).exp() * (since * 16.0).sin() } else { 0.0 };
        let at = vec2(x, high(j) + dip);
        let colour = if j == word { sung } else if j < word { past } else { holo::mix(rgb(look.next), ground, 0.35) };
        let bricks = (wide(j) / 40.0).ceil() as i32 + 1;
        for (row, k) in (0..2).flat_map(|row| (0..bricks).map(move |k| (row, k))) {
            let brick = vec2(x + (k as f32 - (bricks - 1) as f32 / 2.0) * 40.0, at.y + size * CAP + 44.0 + 40.0 * row as f32);
            square(cx, brick, 36.0, holo::mix(ground, if j == word { mark } else { depth }, if row == 0 { 0.75 } else { 0.45 }));
        }
        cx.show(&Set { crisp: true, ..Set { own: Some(j), ..Set::plain(&w.text, Face::Pixel) } }, |_| Some(Stand { size, way: flat(at, size, 0.0), colour, alpha: 1.0 }));
        // (A coin over each word still to be sung; he takes it.)
        let taken = (since / 0.3).max(0.0);
        if taken < 1.0 {
            let (dot, spin, up) = (DOT * (1.0 - taken * taken), (t * 5.0 + j as f32).cos().abs().max(0.15), vec2(x, at.y - size * CAP - 92.0 - 130.0 * taken));
            for (k, wide) in [2, 4, 4, 4, 2].into_iter().enumerate() {
                cx.slab(up + vec2(0.0, (k as f32 - 2.0) * dot), vec2(wide as f32 * dot * spin, dot + 0.5), [0.0, 0.0], holo::mix(mark, Color32::WHITE, 0.25 * (k % 2) as f32));
            }
        }
    }
    // (He leaves as late as he can and lands with the word.)
    let top = |j: usize| vec2(from_sung(j) + moved, high(j) - sizes[j - first] * CAP);
    let leap = |j: usize| (score.words[j].from - score.words[j - 1].from).min(0.34);
    let jumping = (word + 1 < last).then(|| 1.0 - (score.words[word + 1].from - t) / leap(word + 1)).filter(|x| *x > 0.0);
    let since = t - score.words[word].from;
    let dip = if since > 0.0 { 34.0 * (-since * 7.0).exp() * (since * 16.0).sin() } else { 0.0 };
    let feet = match jumping {
        Some(x) => { let (a, b) = (top(word), top(word + 1)); a + (b - a) * x - vec2(0.0, 4.0 * x * (1.0 - x) * 190.0) }
        None => top(word) + vec2(0.0, dip - 16.0 * cx.kick),
    };
    for (y, row) in FELLOW.iter().enumerate() {
        for (x, dot) in row.iter().enumerate().filter(|(_, dot)| **dot > 0) {
            let at = feet + vec2(x as f32 - 4.0, y as f32 - 8.5) * DOT;
            square(cx, at, DOT + 0.6, if *dot == 2 { ground } else { holo::mix(mark, Color32::WHITE, 0.35) });
        }
    }
}
