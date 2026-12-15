//! The party lyrics' looks (`party_lyrics::Motion`): how the line being sung moves, one look a
//! song. Each draws into `Cx`: words (`Cx::put`), the shapes about them (`Cx::shape`, `Cx::tag`)
//! and light (`Cx::light`), timed by `Cx::words` and `Cx::hero`.

use super::{back, ease, flow, pitch, q, rnd, seen, wobble, yaw, Cx, Move};
use crate::holo::{self, Face};
use crate::party_lyrics::{self, Motion};
use eframe::egui::{emath::Rot2, epaint::Mesh, pos2, vec2, Color32, Galley, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// The line being sung, in the song's look.
pub(super) fn sing(cx: &mut Cx) {
    // (A line of no words, a pause written into the song, shows nothing.)
    if cx.words().is_empty() {
        return;
    }
    match cx.style.motion {
        Motion::Sweep => sweep(cx),
        Motion::Ship => ship(cx),
        Motion::Visual => visual(cx, false),
        Motion::FisheyeVisual => visual(cx, true),
        Motion::Scatter => scatter(cx),
        Motion::Reel => reel(cx),
        Motion::Mosaic => mosaic(cx),
        Motion::Slant => slant(cx),
        Motion::Elastic => elastic(cx),
        Motion::Stomp => stomp(cx),
        Motion::Warp => warp(cx),
        Motion::Recoil => recoil(cx),
        Motion::Flex => flex(cx),
        Motion::Fisheye => fisheye(cx),
        Motion::Glide => glide(cx),
        Motion::Iris => iris(cx),
        Motion::FollowFocus => follow_focus(cx),
        Motion::Constellation => constellation(cx),
        Motion::Echo => echo(cx),
        Motion::Prism => prism(cx),
        Motion::Hinge => hinge(cx),
        Motion::Torque => torque(cx),
        Motion::Rush => rush(cx),
        Motion::Broadside => broadside(cx),
        Motion::Typeset => typeset(cx),
        Motion::Clippings => clippings(cx),
        Motion::SilverType => silver_type(cx),
        Motion::Highlighter => highlighter(cx),
        Motion::Portal => portal(cx),
        Motion::Storyboard => storyboard(cx),
        Motion::Script => script(cx),
        Motion::Cutscene => cutscene(cx),
        Motion::Block => block(cx),
        Motion::Flip => flip(cx),
        Motion::Drum => drum(cx),
        Motion::Fly => fly(cx),
        Motion::Floor => floor(cx),
        Motion::Orbit => orbit(cx),
        Motion::Neon => neon(cx),
    }
}

/// A symbol for a word, for the looks that set pictures beside words (from the symbol fonts
/// every face falls back to).
fn icon(word: &str) -> Option<&'static str> {
    const ICONS: [(&str, &str); 30] = [
        ("love", "\u{2665}"), ("heart", "\u{2665}"), ("kiss", "\u{2665}"), ("star", "\u{2605}"), ("night", "\u{263E}"), ("moon", "\u{263E}"), ("dream", "\u{263E}"), ("sun", "\u{2600}"), ("day", "\u{2600}"), ("light", "\u{2600}"),
        ("rain", "\u{2602}"), ("tear", "\u{2602}"), ("storm", "\u{26A1}"), ("thunder", "\u{26A1}"), ("cloud", "\u{2601}"), ("sky", "\u{2601}"), ("music", "\u{266B}"), ("song", "\u{266B}"), ("danc", "\u{266B}"), ("fire", "\u{2739}"),
        ("burn", "\u{2739}"), ("fly", "\u{2708}"), ("butterfl", "\u{2740}"), ("flower", "\u{2740}"), ("city", "\u{2302}"), ("home", "\u{2302}"), ("snow", "\u{2744}"), ("time", "\u{25F7}"), ("world", "⊕"), ("eye", "\u{25C9}"),
    ];
    let word = word.to_lowercase();
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    ICONS.iter().find(|(key, _)| word.starts_with(key)).map(|(_, symbol)| *symbol)
}

// ------------------------------------------------------------------------- word layouts ----

/// The whole line stands, and the singing runs through it: the word being sung white-hot, those
/// sung in the song's colour, the rest waiting faintly; the line before leaves upwards.
fn sweep(cx: &mut Cx) {
    let (r, since, length) = (cx.r, cx.since, cx.length);
    let intro = ease(since / 0.35);
    if since < 0.3 {
        let k = ease(since / 0.3);
        for w in flow(cx.p, cx.style.face, cx.line(-1).unwrap_or(""), r.width() * 0.84, cx.base, r.center()) {
            let colour = holo::a(cx.main, 0.8 * (1.0 - k));
            cx.put(w.galley, w.at - vec2(0.0, w.size * 0.8 * k), colour);
        }
    }
    let sung = since / length;
    for w in flow(cx.p, cx.style.face, cx.line(0).unwrap_or(""), r.width() * 0.84, cx.base, r.center()) {
        let begun = since >= w.from * length;
        let singing = begun && sung < w.to;
        let colour = if singing { holo::mix(cx.main, Color32::WHITE, 0.55) } else if begun { cx.main } else { holo::a(cx.ink, 0.3) };
        cx.put(w.galley, w.at + vec2(0.0, (1.0 - intro) * w.size * 0.4), holo::a(colour, intro)).glow(if singing { 1.0 } else if begun { 0.3 } else { 0.0 });
    }
}

/// One word at a time on an upright ticker: the word before small above, the next small below,
/// some on a box; each comes up from below, all smeared vertically by their speed.
fn ship(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let k = ease(age / 0.22);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    for j in i.saturating_sub(2)..(i + 3).min(words.len()) {
        // (Its place on the ticker: 0 the middle, 1 a step below.)
        let d = j as f32 - i as f32 + 1.0 - k;
        let far = d.abs();
        let scale = if far < 1.0 { 1.0 - 0.7 * far } else { 0.3 - 0.1 * (far - 1.0) };
        let alpha = (2.0 - far).clamp(0.0, 1.0);
        if scale <= 0.05 || alpha <= 0.0 {
            continue;
        }
        let g = cx.fit(cx.style.face, words[j].0, b * 1.5, r.width() * 0.9);
        let at = c + vec2(0.0, d * r.height() * 0.18);
        let boxed = rnd(j as u32 + cx.index as u32 * 97, 11) < 0.3;
        if boxed {
            let size = (g.rect.size() + vec2(0.6, 0.2) * g.rect.height()) * scale;
            cx.tag(at, size, 0.0, holo::a(cx.high, alpha));
        }
        let colour = if boxed { Color32::BLACK } else { holo::mix(cx.main, cx.support, far.min(1.0)) };
        let smear = vec2(0.0, (1.0 - k) * b * 0.8);
        cx.put(g, at, holo::a(colour, alpha)).scale(scale, scale).smear(smear).glow(if far < 0.5 && !boxed { 0.5 } else { 0.0 });
    }
}

/// The words of the line stacked as they are sung: the one being sung large in the song's colour,
/// those before it smaller above, a symbol beside a word that has one. Through a lens (`lens`)
/// the stack bulges, leaning, and the older words shrink away.
fn visual(cx: &mut Cx, lens: bool) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    let enter = ease(age / 0.25);
    // From the newest up: each word, and its middle's height above the stack's foot.
    let mut stack = Vec::new();
    let mut height = 0.0;
    let spacing = if lens { 0.9 } else { 1.4 };
    for j in (i.saturating_sub(3)..=i).rev() {
        let size = if j == i {
            1.3
        } else if !lens {
            0.55
        } else if j + 1 == i {
            0.62
        } else {
            0.42
        };
        let g = cx.fit(cx.style.face, words[j].0, b * size, r.width() * 0.66);
        let h = g.rect.height();
        stack.push((j, g, height + h / 2.0));
        height += h * spacing;
    }
    let rise = (1.0 - enter) * b * 0.6;
    let smear = vec2(0.0, (1.0 - enter) * b * 0.5);
    let lens_radius = r.height() * 0.75;
    for (j, g, up) in stack {
        let (w, h) = (g.rect.width(), g.rect.height());
        let mut at = pos2(c.x, c.y + height / 2.0 - up + rise);
        let hero = j == i;
        let colour = if hero { holo::a(cx.main, enter.max(0.05)) } else { cx.support };
        if let Some(symbol) = icon(words[j].0) {
            let sg = cx.text(Face::Body, symbol, h * 0.75);
            let iw = sg.rect.width();
            let gap = h * 0.12;
            let side = if rnd(j as u32 + cx.index as u32 * 97, 3) < 0.5 { -1.0 } else { 1.0 };
            at.x -= side * (iw + gap) / 2.0;
            let piece = cx.put(sg, at + vec2(side * (w / 2.0 + gap + iw / 2.0), 0.0), colour).turn(if hero { 0.2 * side } else { 0.0 }).smear(smear);
            if lens {
                piece.bulge(c, lens_radius, 0.35, 0.2);
            }
        }
        let piece = cx.put(g, at, colour).smear(smear).glow(if hero { 0.5 } else { 0.0 });
        if lens {
            piece.bulge(c, lens_radius, 0.35, 0.2);
        }
    }
}

/// The word being sung in a snug leaning frame with a small star at its corner, low and right of
/// the middle; the three words before it sit smaller at fixed places above and left of it, each
/// gliding there, shrinking with its frame, as the next word comes.
fn scatter(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, now) = (cx.r, cx.r.center(), cx.s.now);
    let (seed, face, size) = (cx.index as u32 * 131, cx.style.face, r.size());
    let home = c + vec2(0.05, 0.14) * size;
    let slots = [vec2(-0.2, -0.07), vec2(0.14, -0.23), vec2(-0.2, -0.28)];
    for j in i.saturating_sub(4)..=i {
        let tilt = (rnd(j as u32 + seed, 5) - 0.5) * 0.16;
        let (away, pop) = if j == i { (0.0, back(age / 0.3).max(0.01)) } else { (ease((cx.since - words[j + 1].1) / 0.35), 1.0) };
        let fade = if i - j == 4 { 1.0 - ease(age / 0.3) } else { 1.0 };
        let (k, live) = (pop * (1.0 - 0.5 * away), 1.0 - away);
        let at = home + (c + slots[(j + cx.index) % 3] * size - home) * away;
        let g = cx.fit(face, words[j].0, cx.base * 1.2, r.width() * 0.34);
        let turn = Rot2::from_angle(tilt);
        let boxed = (g.rect.size() + vec2(0.5, 0.1) * g.rect.height()) * k;
        let corners: Vec<Pos2> = [vec2(-0.5, -0.5), vec2(0.5, -0.5), vec2(0.5, 0.5), vec2(-0.5, 0.5)].iter().map(|v| at + turn * (*v * boxed)).collect();
        let star = cx.text(Face::Body, "\u{2731}", g.rect.height() * 0.3);
        cx.tag(at, boxed, tilt, holo::a(cx.high, 0.07 * live * fade));
        cx.shape(Shape::closed_line(corners.clone(), Stroke::new(2.0_f32, holo::a(cx.high, 0.8 * live * fade))));
        cx.put(star, corners[1], holo::a(cx.high, live * fade)).turn(now * 0.8).scale(k, k);
        cx.put(g, at, holo::a(holo::mix(cx.main, cx.support, away), fade)).turn(tilt).scale(k, k).glow(0.5 * live);
    }
}

/// A column of three words in one colour: the next grows into the one being sung, large between
/// its small neighbours; the line before and after lend their last and first word.
fn reel(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let k = ease(age / 0.3);
    let (r, c, b, face) = (cx.r, cx.r.center(), cx.base, cx.style.face);
    let before = cx.line(-1).and_then(|l| party_lyrics::words_of(l).last().map(|w| w.0));
    let after = cx.line(1).and_then(|l| party_lyrics::words_of(l).first().map(|w| w.0));
    let list: Vec<&str> = before.into_iter().chain(words.iter().map(|w| w.0)).chain(after).collect();
    let here = i + usize::from(before.is_some());
    // (The largest last, on top.)
    let mut order: Vec<(f32, usize)> = (0..list.len()).map(|j| (j as f32 - here as f32 + 1.0 - k, j)).filter(|(d, _)| d.abs() < 1.8).collect();
    order.sort_by(|x, y| y.0.abs().total_cmp(&x.0.abs()));
    for (d, j) in order {
        let far = d.abs();
        let grow = (1.0 - far).max(0.0);
        let (scale, alpha) = if far <= 1.0 {
            (0.34 + 0.66 * grow * grow, 1.0)
        } else {
            let f = 1.0 - (far - 1.0) / 0.8;
            (0.34 * f, f)
        };
        let y = d.signum() * (b * 0.95 * far.min(1.0) + (far - 1.0).max(0.0) * b * 0.45);
        let g = cx.fit(face, list[j], b * 1.5, r.width() * 0.6);
        cx.put(g, c + vec2(0.0, y), holo::a(cx.main, alpha * (0.8 + 0.2 * grow))).scale(scale, scale).glow(grow * 0.5);
    }
}

/// By line: a giant word cropped by the screen, bold and drifting, a symbol at the top right; or
/// panels of faint glass, the word being sung on the large one, the three before it gliding to
/// their places about it.
fn mosaic(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c) = (cx.r, cx.r.center());
    let (w, h) = (r.width(), r.height());
    if cx.index % 2 == 0 {
        let stand = |gw: f32, age: f32| r.left() + w * 0.67 - gw / 2.0 - w * 0.015 * age.min(3.0);
        let g = cx.g(words[i].0, h * 0.85);
        let x = stand(g.rect.width(), age) + (1.0 - ease(age / 0.25)) * w * 0.12;
        cx.put(g, pos2(x, c.y + h * 0.02), cx.main).glow(0.2);
        if i > 0 && age < 0.4 {
            let (gone, last) = (ease(age / 0.4), words[i - 1]);
            let g = cx.g(last.0, h * 0.85);
            let x = stand(g.rect.width(), last.2 - last.1) - gone * w * 0.6;
            cx.put(g, pos2(x, c.y + h * 0.02), holo::a(cx.support, 1.0 - gone));
        }
        let symbol = cx.text(Face::Body, icon(words[i].0).unwrap_or("\u{2726}"), h * 0.2);
        let pop = back(age / 0.3).max(0.01);
        cx.put(symbol, r.min + vec2(w * 0.87, h * 0.17), cx.main).turn(0.2).scale(pop, pop);
        return;
    }
    // (Where each role stands, as fractions of the screen: coming, hero, right, above, leaving.)
    let spots = [[0.0_f32, 1.0, 0.76, 1.36], [0.0, 0.4, 0.76, 0.76], [0.76, 0.4, 1.0, 0.76], [0.0, 0.0, 0.76, 0.4], [0.0, -0.4, 0.76, 0.0]];
    let (fills, shows) = ([0.0_f32, 0.2, 0.1, 0.1, 0.0], [0.0_f32, 1.0, 0.9, 0.8, 0.0]);
    let t = ease(age / 0.4);
    cx.shape(Shape::rect_filled(Rect::from_min_size(r.min + vec2(w * 0.78, 0.0), vec2(w * 0.08, h)), 0.0, holo::a(cx.high, 0.08)));
    for j in i.saturating_sub(3)..=i {
        let role = i - j;
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let s: [f32; 4] = std::array::from_fn(|n| mix(spots[role][n], spots[role + 1][n]));
        let tile = Rect::from_min_max(r.min + vec2(s[0] * w, s[1] * h), r.min + vec2(s[2] * w, s[3] * h)).shrink(3.0);
        let (fill, show) = (mix(fills[role], fills[role + 1]), mix(shows[role], shows[role + 1]));
        let edge = [tile.left_top(), tile.right_top(), tile.right_bottom(), tile.left_bottom()];
        cx.tag(tile.center(), tile.size(), 0.0, holo::a(cx.high, fill));
        cx.shape(Shape::closed_line(edge.to_vec(), Stroke::new(1.0_f32, holo::a(cx.high, fill * 2.5))));
        let lit = if j == i { t } else if j + 1 == i { 1.0 - t } else { 0.0 };
        let g = cx.fit(cx.style.face, words[j].0, h * 0.17 * (0.8 + 0.2 * lit), tile.width() * 0.85);
        cx.put(g, tile.center(), holo::a(holo::mix(cx.support, cx.main, lit), show));
        if j == i {
            let symbol = cx.text(Face::Body, icon(words[j].0).unwrap_or("\u{2726}"), h * 0.06);
            cx.put(symbol, tile.right_top() + vec2(-h * 0.07, h * 0.06), holo::a(cx.main, t));
        }
    }
}

/// Narrow capitals leaning back, their letters rising one by one, the line's words in a zigzag
/// cluster that shrinks as it ages, coloured by place in the line, fading once the line is sung.
fn slant(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, b) = (cx.r, cx.base);
    let (tilt, size) = (-0.1_f32, b * 1.5);
    let t = ease(age / 0.3);
    let fade = 1.0 - ((cx.since - cx.length) / 0.4).clamp(0.0, 1.0);
    let (scales, drop) = ([1.0_f32, 0.78, 0.68, 0.5, 0.4], [0.0_f32, 0.14, 0.28, 0.34, 0.4]);
    let hy = |n: usize| (0.55 + 0.07 * n as f32).min(0.76);
    for j in i.saturating_sub(4)..=i {
        let role = i - j;
        let (from, to) = if role == 0 { (hy(i), hy(i)) } else { (hy(i - 1) - drop[role - 1], hy(i) - drop[role]) };
        let (y, k) = if role == 0 { (to, back(age / 0.22).max(0.01)) } else { (from + (to - from) * t, scales[role - 1] + (scales[role] - scales[role - 1]) * t) };
        let x = if j == 0 { 0.5 } else if j % 2 == 1 { 0.69 } else { 0.43 };
        let tone = if j == 0 { cx.support } else if j + 1 == words.len() { cx.high } else { cx.main };
        let alpha = fade * if role == 4 { 1.0 - t } else { 1.0 };
        let g = cx.fit(cx.style.face, &words[j].0.to_uppercase(), size, r.width() * 0.66 / 0.78);
        let (since, lift) = (cx.since - words[j].1, size * 0.5);
        let at = r.min + vec2(x * r.width(), y * r.height());
        cx.put(g, at, holo::a(tone, alpha)).turn(tilt).scale(0.78 * k, k).each(move |l| {
            let k = ease((since - l.i as f32 * 0.03) / 0.18);
            (k > 0.0).then_some(Move { by: vec2(0.0, (1.0 - k) * lift), alpha: k, ..Move::STILL })
        });
    }
}

// ------------------------------------------------------------------- stretch and impact ----

/// The word being sung on a leaning tag that stretches and settles, two ticks at its corner; the
/// two words before it above.
fn elastic(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    let g = cx.fit(cx.style.face, words[i].0, b * 1.4, r.width() * 0.75);
    let tilt = if i % 2 == 0 { -0.06 } else { 0.05 };
    let turn = Rot2::from_angle(tilt);
    let s = wobble(age);
    let stretch = vec2(1.0 + 0.35 * s, 1.0 - 0.2 * s);
    let size = (g.rect.size() + vec2(0.4, 0.2) * g.rect.height()) * stretch;
    let at = c + vec2(0.0, r.height() * 0.06);
    let so_far = words[i.saturating_sub(2)..i].iter().map(|w| w.0).collect::<Vec<_>>().join(" ");
    let top = at + turn * vec2(-size.x * 0.3, -(size.y * 0.5 + b * 0.8));
    for w in flow(cx.p, cx.style.face, &so_far, r.width() * 0.6, b * 0.42, top) {
        cx.put(w.galley, top + turn * (w.at - top), cx.support).turn(tilt);
    }
    // (A pale tint of the word's own colour, the word itself at full strength on it.)
    cx.tag(at, size, tilt, holo::a(cx.main, 0.3));
    let corner = at + turn * vec2(size.x * 0.5, -size.y * 0.5);
    for k in 0..2 {
        let from = corner + turn * vec2(size.y * (0.12 + 0.16 * k as f32), -size.y * 0.05);
        cx.shape(Shape::line_segment([from, from + turn * vec2(size.y * 0.08, -size.y * 0.2)], Stroke::new(3.0_f32, cx.high)));
    }
    cx.put(g, at, cx.main).turn(tilt).scale(stretch.x, stretch.y);
}

/// Each word lands where it lands, at a size and a lean of its own, its letters popping in from
/// its middle out; three words to a screen, the older ones fading.
fn stomp(cx: &mut Cx) {
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let (r, b, bass) = (cx.r, cx.base, cx.s.bass);
    let seed = cx.index as u32 * 71;
    for j in i / 3 * 3..=i {
        let age = cx.since - words[j].1;
        let n = j as u32 + seed;
        let chance = |salt: u32| rnd(n, salt) - 0.5;
        let size = 0.6 + 1.5 * rnd(n, 1).powi(2);
        let g = cx.fit(cx.style.face, words[j].0, b * 1.3 * size, r.width() * 0.8);
        let row = (j % 3) as f32;
        let at = pos2(r.center().x + chance(2) * r.width() * 0.5, r.top() + r.height() * (0.2 + 0.3 * row + 0.1 * chance(3)));
        let shake = vec2(chance(4), chance(5)) * g.rect.size() * 0.2 * (1.0 - (age / 0.15).min(1.0)) * (1.0 + bass);
        let colour = if j == i { cx.main } else { holo::a(cx.support, if j + 1 == i { 0.6 } else { 0.28 }) };
        let glow = if j == i { 0.7 } else { 0.0 };
        cx.put(g, at + shake, colour).turn(chance(6) * 0.35).glow(glow).each(move |l| {
            let k = ((age - (l.i as f32 - (l.n as f32 - 1.0) / 2.0).abs() * 0.03) / 0.1).clamp(0.0, 1.0);
            (k > 0.0).then_some(Move { size: 1.6 - 0.6 * k, alpha: k, ..Move::STILL })
        });
    }
}

/// Two words at a time, large and a little condensed, flat, waving or arched; a card flashes up
/// behind each pair and stays under some, notes stand at the corners of one in four, and now and
/// then a word stutters.
fn warp(cx: &mut Cx) {
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let (r, c, b, now, bass) = (cx.r, cx.r.center(), cx.base, cx.s.now, cx.s.bass);
    let first = i / 2 * 2;
    let age = cx.since - words[first].1;
    let mode = (i / 2) % 4;
    let mut text = words[first].0.to_string();
    if let Some(l) = words[first].0.chars().last().filter(|l| l.is_alphabetic() && rnd(first as u32 + cx.index as u32 * 53, 1) < 0.35) {
        text = format!("{text} {l} {l} {l}");
    }
    if i > first {
        text = format!("{text} {}", words[i].0);
    }
    let (sx, sy) = (0.85_f32, 1.25_f32);
    let g = cx.fit(cx.style.face, &text, r.height() * 0.3, r.width() * 0.8 / sx);
    let (w, h) = (g.rect.width(), g.rect.height());
    // (The card flashes up once a pair and fades; under every third pair it stays, dim.)
    let flash = 1.0 - ease(age / 0.3);
    if flash > 0.0 {
        cx.tag(c, vec2(r.width() * 0.9, r.height() * 0.9) * (1.0 + 0.04 * flash), 0.0, holo::a(cx.deep, 0.22 * flash));
    }
    if mode == 2 {
        cx.tag(c, vec2(r.width() * 0.78, r.height() * 0.62), 0.0, holo::a(cx.deep, 0.3));
    }
    let colour = holo::a([cx.support, cx.main, cx.main, cx.high][mode], ease((age - 0.12) / 0.2));
    cx.put(g, c, colour).turn(if mode == 0 { -0.03 } else { 0.0 }).scale(sx, sy).each(move |l| {
        let x = l.mid.x / (w / 2.0);
        let k = 2.0 / w;
        let (bend, slope) = match mode {
            3 => (-(1.0 - x * x) * h * 0.4 / sy, 2.0 * x * h * 0.4 / sy * k),
            1 => ((x * 3.0 + now * 4.0).sin() * h * 0.16 / sy, (x * 3.0 + now * 4.0).cos() * 3.0 * h * 0.16 / sy * k),
            _ => (0.0, 0.0),
        };
        Some(Move { by: vec2(0.0, bend), turn: slope.atan(), ..Move::STILL })
    });
    if mode == 3 {
        for (k, corner) in [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(1.0, 1.0)].into_iter().enumerate() {
            let note = cx.text(Face::Body, if k % 2 == 0 { "\u{266A}" } else { "\u{266B}" }, b * 0.6);
            let bob = (now * 4.0 + k as f32).sin() * b * 0.08 * (1.0 + bass);
            cx.put(note, c + corner * vec2(w * 0.5 * sx + b * 0.4, h * 0.75 + b * 0.3) + vec2(0.0, bob), cx.high).turn(0.2 * corner.x);
        }
    }
}

/// A heavy word, its letters bouncing in from its middle, turning; its symbol standing behind it,
/// two sparks about it, a short word before it kept and the longer one thrown up and out.
fn recoil(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b, now) = (cx.r, cx.r.center(), cx.base, cx.s.now);
    let seed = cx.index as u32 * 37 + i as u32 * 7;
    let join = i > 0 && words[i - 1].0.chars().count() < 7 && rnd(seed, 9) < 0.35;
    let held = if join { words[i - 1].0.chars().count() } else { 0 };
    if i > 0 && !join && age < 0.25 {
        let k = ease(age / 0.25);
        let g = cx.fit(cx.style.face, words[i - 1].0, b * 1.5, r.width() * 0.8);
        cx.put(g, c - vec2(0.0, k * r.height() * 0.6), holo::a(cx.support, 1.0 - k)).smear(vec2(0.0, b * k));
    }
    let symbol = icon(words[i].0);
    let text = if join { format!("{} {}", words[i - 1].0, words[i].0) } else { words[i].0.to_string() };
    let g = cx.fit(cx.style.face, &text, b * 1.5, r.width() * if symbol.is_some() { 0.65 } else { 0.8 });
    let (w, h) = (g.rect.width(), g.rect.height());
    let at = c - vec2(if symbol.is_some() { h * 0.35 } else { 0.0 }, 0.0);
    cx.put(g, at, cx.main).glow(0.3).each(move |l| {
        if l.i < held {
            return Some(Move::STILL);
        }
        // (Out of the word's middle, dropping in from above, turning, bouncing.)
        let k = ((age - (l.i - held) as f32 * 0.035) / 0.3).clamp(0.0, 1.0);
        (k > 0.0).then(|| Move { by: -l.mid * 0.5 * (1.0 - k) - vec2(0.0, (1.0 - back(k)) * h * 0.8), turn: (1.0 - k) * (rnd(l.i as u32 + seed, 1) - 0.5) * 1.6, size: 1.0, alpha: (k * 3.0).min(1.0) })
    });
    for n in 0..2_u32 {
        let pop = back((age - 0.12 - n as f32 * 0.05) / 0.25).max(0.01);
        let spark = cx.text(Face::Body, "\u{2726}", h * 0.22);
        let side = if n == 0 { -1.0 } else { 1.0 };
        cx.put(spark, at + vec2(side * (w * 0.5 + h * 0.15), -h * 0.6), cx.high).scale(pop, pop).turn(now * 2.0);
    }
    if let Some(symbol) = symbol {
        let pop = back((age - 0.2) / 0.3).max(0.01);
        let g = cx.text(Face::Body, symbol, h * 0.75);
        cx.put(g, at + vec2(w * 0.5 + h * 0.55, 0.0), cx.high).scale(pop, pop);
    }
}

/// The line's words set in rows of up to three, the row being sung with the one before it above;
/// a row of one word is huge, of three small; heavy leaning words and lighter upright ones in turn.
fn flex(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    let row = i / 3;
    let rows: Vec<usize> = (row.saturating_sub(1)..=row).collect();
    for (k, &ri) in rows.iter().enumerate() {
        let (a, z) = (ri * 3, (ri * 3 + 3).min(words.len()));
        let size = b * [1.6, 1.2, 0.95][z - a - 1];
        let gs: Vec<_> = (a..z).map(|j| cx.text(if j % 2 == 1 { Face::Body } else { cx.style.face }, words[j].0, size)).collect();
        let gap = size * 0.3;
        let total = gs.iter().map(|g| g.rect.width()).sum::<f32>() + gap * (gs.len() - 1) as f32;
        let s = (r.width() * 0.7 / total.max(1.0)).min(1.4);
        let y = c.y + (k as f32 - (rows.len() - 1) as f32 / 2.0) * b * 1.5;
        let mut x = c.x - total * s / 2.0;
        for (m, g) in gs.into_iter().enumerate() {
            let j = a + m;
            let w = g.rect.width() * s;
            let colour = if ri < row { cx.support } else if j == i { cx.main } else if j < i { cx.support } else { holo::a(cx.high, 0.55) };
            let pop = if j == i { 1.0 + 0.12 * wobble(age) } else { 1.0 };
            let at = pos2(x + w / 2.0, y);
            x += w + gap * s;
            cx.put(g, at, colour).scale(s * pop, s * pop).glow(if j == i { 0.4 } else { 0.0 }).bulge(c, 1.0, 0.0, if j % 2 == 0 { 0.22 } else { 0.0 });
        }
    }
}

// ---------------------------------------------------------------------- camera and lens ----

/// Two words stacked, the sung one strong and its pair pale, both seen through a barrel lens; at
/// each word the sung one spins in, blurred by copies trailing it.
fn fisheye(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    let radius = r.height() * 0.5;
    let other = if i % 2 == 0 { i + 1 } else { i - 1 };
    let has = other < words.len();
    let dy = if !has { 0.0 } else if i % 2 == 0 { -b * 0.55 } else { b * 0.55 };
    if has {
        let g = cx.fit(cx.style.face, words[other].0, b * 1.0, r.width() * 0.4);
        cx.put(g, pos2(c.x, c.y - dy), holo::a(cx.high, 0.6)).bulge(c, radius, 0.3, 0.0);
    }
    let g = cx.fit(cx.style.face, words[i].0, b * 1.15, r.width() * 0.4);
    let spin = (1.0 - ease(age / 0.25)) * 0.9;
    for n in (0..if spin > 0.01 { 4 } else { 1 }).rev() {
        let colour = holo::a(cx.main, if n == 0 { 1.0 } else { 0.25 });
        cx.put(g.clone(), pos2(c.x, c.y + dy), colour).turn(-spin - n as f32 * 0.08 * spin).glow(if n == 0 { 0.5 } else { 0.0 }).bulge(c, radius, 0.3, 0.0);
    }
}

/// A thin first word, then heavy words under it; the view glides down to each as it is sung, with
/// only the sung word and the ones just before it showing, fading, and the whole tilting one way a
/// line and the other the next.
fn glide(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    let mut laid = Vec::new();
    let mut y = 0.0;
    for (j, w) in words.iter().enumerate() {
        let (face, size) = if j == 0 { (Face::Figure, b * 0.9) } else { (cx.style.face, b * 1.0) };
        let g = cx.fit(face, w.0, size, r.width() * 0.7);
        let h = g.rect.height();
        laid.push((g, y + h / 2.0));
        y += h * 0.95;
    }
    let from = laid[i.saturating_sub(1)].1;
    let view = from + (laid[i].1 - from) * ease(age / 0.45);
    let tilt = if cx.index % 2 == 0 { -0.07 } else { 0.06 };
    let turn = Rot2::from_angle(tilt + 0.02 * (view / r.height() * 2.0).sin());
    for (j, (g, y)) in laid.into_iter().enumerate() {
        if j > i {
            continue;
        }
        let d = (i - j) as f32;
        let fade = if d == 0.0 { 1.0 } else { 0.55 - 0.2 * (d - 1.0) };
        if fade <= 0.0 {
            continue;
        }
        let colour = if j == i { cx.main } else { holo::a(cx.high, fade) };
        cx.put(g, c + turn * vec2(0.0, y - view), colour).turn(turn.angle()).glow(if j == i { 0.5 } else { 0.0 });
    }
}

/// A small ring drawn by a wavering hand round the word being sung; each word before it rides
/// onto the inside of the ring as the next comes, bent along it, and the ring turns.
fn iris(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    let (ax, ay) = (r.width() * 0.2, r.height() * 0.3);
    for k in [0.0, 1.0] {
        let ring = (0..=120)
            .map(|n| {
                let a = n as f32 / 120.0 * TAU;
                c + vec2(a.cos() * ax, a.sin() * ay) * (1.0 + 0.015 * (a * 3.0 + k * 2.0).sin() + 0.012 * k)
            })
            .collect();
        cx.shape(Shape::line(ring, Stroke::new(1.5_f32, holo::a(cx.ink, 0.4 - 0.2 * k))));
    }
    let (spin, mean) = (cx.s.now * 0.12, (ax + ay) / 2.0);
    for j in 0..i {
        let g = cx.g(words[j].0, b * (0.4 + 0.1 * ((j * 7) % 3) as f32));
        let h = g.rect.height();
        let out = ease((cx.since - words[j + 1].1) / 0.4);
        let a0 = spin + j as f32 * 0.9 - PI / 2.0;
        cx.put(g, c, holo::a(cx.support, out)).onto(move |v| {
            let a = a0 + v.x / mean;
            let normal = vec2(a.cos() * ay, a.sin() * ax).normalized();
            Some(c + vec2(a.cos() * ax, a.sin() * ay) - normal * (v.y + h / 2.0))
        });
    }
    let g = cx.fit(cx.style.face, words[i].0, b * 1.0, ax * 1.4);
    let pop = back(age / 0.3).max(0.01);
    cx.put(g, c, cx.main).scale(pop, pop).glow(0.6);
}

/// The song's lines set as a page, each word coming in, soft and pale, as it is sung; the view
/// follows the singing, closing in on the line and leaning as it goes, and the lines before fall
/// back out of focus.
fn follow_focus(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, since) = (cx.r, cx.r.center(), cx.since);
    let size = cx.base * 0.8;
    let (gap, pitch, width) = (size * 0.3, size * 1.15, r.width() * 0.8);
    // The page: the two lines before and this one, in rows from the left.
    let mut page = Vec::new();
    let mut y = 0.0;
    for d in -2..=0_isize {
        let Some(line) = cx.line(d) else { continue };
        let mut x = 0.0;
        for (j, (w, _)) in party_lyrics::words_of(line).into_iter().enumerate() {
            let g = cx.g(w, size);
            let gw = g.rect.width();
            if x > 0.0 && x + gw > width {
                (x, y) = (0.0, y + pitch);
            }
            page.push((g, vec2(x + gw / 2.0, y), d, j));
            x += gw + gap;
        }
        y += pitch;
    }
    // The view rests a little left of the word being sung, coming from the one before (at a new
    // line, the last of the line before), closing in as the line goes on.
    let spot = |d: isize, j: Option<usize>| page.iter().rev().find(|w| w.2 == d && j.map_or(true, |j| w.3 == j)).map(|w| w.1 - vec2(size * 1.2, 0.0));
    let here = spot(0, Some(i)).unwrap_or(Vec2::ZERO);
    let from = if i > 0 { spot(0, Some(i - 1)) } else { spot(-1, None) }.unwrap_or(here);
    let view = from + (here - from) * ease(age / 0.35);
    let zoom = (1.0 + 0.45 * ease(since / cx.length)).max(1.45 - 0.45 * ease(since / 0.4));
    let turn = Rot2::from_angle((1.0 - zoom) * 0.1);
    for (g, at, d, j) in page {
        let (colour, soft) = match d {
            0 if j > i => continue,
            0 if j == i => (holo::a(holo::mix(cx.high, cx.main, ease(age / 0.4)), ease(age / 0.2)), if age < 0.12 { size * 0.05 } else { 0.0 }),
            0 => (cx.main, 0.0),
            _ => (holo::a(cx.support, 0.4), size * 0.05),
        };
        cx.put(g, c + turn * ((at - view) * zoom), colour).turn(turn.angle()).scale(zoom, zoom).soft(soft).glow(if d == 0 && j == i { 0.4 } else { 0.0 });
    }
}

/// Stars drifting, joined by lines where they come near; the words sung so far along a great arc
/// over the middle, softening as they fall back, a square turning about the word being sung,
/// which is printed in dots; an eye watching above.
fn constellation(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b, now) = (cx.r, cx.r.center(), cx.base, cx.s.now);
    let stars: Vec<Pos2> = (0..18_u32).map(|n| pos2(r.left() + r.width() * rnd(n, 21), r.top() + r.height() * rnd(n, 22)) + vec2((now * 0.3 + n as f32).sin(), (now * 0.25 + n as f32 * 1.7).cos()) * 20.0).collect();
    for (k, p) in stars.iter().enumerate() {
        cx.light.spark(*p, 3.0, holo::lit(cx.ink, 0.8));
        for o in &stars[k + 1..] {
            if (*p - *o).length() < r.height() * 0.3 {
                cx.shape(Shape::line_segment([*p, *o], Stroke::new(1.0_f32, holo::a(cx.ink, 0.2))));
            }
        }
    }
    let side = r.height() * 0.6;
    let turn = Rot2::from_angle(PI / 4.0 + now * 0.1);
    let square = [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)].iter().map(|v| c + turn * (*v * side / 2.0)).collect();
    cx.shape(Shape::closed_line(square, Stroke::new(1.5_f32, holo::a(cx.high, 0.5))));
    eye(cx, pos2(c.x, r.top() + r.height() * 0.1), b * 0.45);
    // The words so far along a great arc whose crown stands above the middle.
    let laid: Vec<Arc<Galley>> = words[..i].iter().map(|w| cx.g(w.0, b * 0.5)).collect();
    let gap = b * 0.2;
    let total = laid.iter().map(|g| g.rect.width() + gap).sum::<f32>();
    let (hub, radius) = (c + vec2(0.0, r.height() * 0.85), r.height() * 1.05);
    let mut along = -total;
    let soft = b * 0.035;
    for (n, g) in laid.into_iter().enumerate() {
        let mid = along + g.rect.width() / 2.0;
        along += g.rect.width() + gap;
        let back = (i - n) as f32;
        let colour = holo::a(cx.support, (1.0 - back * 0.12).max(0.35));
        cx.put(g, c, colour).soft(soft).onto(move |v| Some(hub + Vec2::angled(-PI / 2.0 + (mid + v.x + total / 2.0) / radius) * (radius - v.y)));
    }
    let g = cx.fit(cx.style.face, words[i].0, b * 1.5, side * 1.15);
    let rect = Rect::from_center_size(c, g.rect.size());
    cx.put(g, c, holo::a(cx.main, ease(age / 0.3))).glow(0.5);
    halftone(cx, rect, (b * 0.09).max(4.0));
}

/// An eye drawn in lines, its pupil in the song's colour.
fn eye(cx: &mut Cx, at: Pos2, size: f32) {
    let stroke = Stroke::new(2.0_f32, holo::a(cx.ink, 0.7));
    for side in [-1.0, 1.0] {
        let lid = (0..=24)
            .map(|n| {
                let x = n as f32 / 12.0 - 1.0;
                at + vec2(x * size, side * (1.0 - x * x) * size * 0.45)
            })
            .collect();
        cx.shape(Shape::line(lid, stroke));
    }
    cx.shape(Shape::circle_stroke(at, size * 0.28, stroke));
    cx.shape(Shape::circle_filled(at, size * 0.12, cx.main));
}

/// Dots of black over `rect`, from none at its left to large at its right: printed in halftone
/// over whatever lies under.
fn halftone(cx: &mut Cx, rect: Rect, step: f32) {
    let mut dots = Mesh::default();
    let (mut y, mut odd) = (rect.top(), false);
    while y < rect.bottom() {
        let mut x = rect.left() + if odd { step / 2.0 } else { 0.0 };
        while x < rect.right() {
            let s = step * (0.1 + 0.35 * (x - rect.left()) / rect.width().max(1.0));
            let n = dots.vertices.len() as u32;
            for v in [vec2(0.0, -s), vec2(s, 0.0), vec2(0.0, s), vec2(-s, 0.0)] {
                dots.colored_vertex(pos2(x, y) + v, Color32::BLACK);
            }
            dots.add_triangle(n, n + 1, n + 2);
            dots.add_triangle(n, n + 2, n + 3);
            x += step;
        }
        (y, odd) = (y + step * 0.87, !odd);
    }
    cx.shape(dots);
}

// --------------------------------------------------------------------- layers and depth ----

/// The word being sung with faint hollow ghosts of itself trailing up and to the right, closing in
/// on it as it settles; the line so far small above it.
fn echo(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, bass) = (cx.r, cx.r.center(), cx.s.bass);
    let so_far = words[..i].iter().map(|w| w.0).collect::<Vec<_>>().join(" ");
    for w in flow(cx.p, cx.style.face, &so_far, r.width() * 0.8, cx.base * 0.4, pos2(c.x, r.top() + r.height() * 0.2)) {
        cx.put(w.galley, w.at, cx.support);
    }
    let g = cx.fit(cx.style.face, words[i].0, cx.base * 1.4, r.width() * 0.7);
    let h = g.rect.height();
    let k = 1.0 - ease(age / 0.6);
    let at0 = c + vec2(0.0, r.height() * 0.1);
    for n in (1..=3).rev() {
        let n = n as f32;
        let at = at0 + vec2(1.0, -1.0) * h * 0.1 * n * k * (1.0 + 0.3 * bass);
        cx.put(g.clone(), at, holo::a(cx.high, (0.6 - n * 0.14) * k)).scale(1.0 - 0.03 * n, 1.0 - 0.03 * n).hollow();
    }
    cx.put(g, at0, cx.main).glow(0.5);
}

/// The word being sung, tilted a little, over layers of itself in the song's colours stepping
/// down and to the right; a spark at its corner, the line so far just above.
fn prism(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b, now, bass) = (cx.r, cx.r.center(), cx.base, cx.s.now, cx.s.bass);
    let so_far = words[..i].iter().map(|w| w.0).collect::<Vec<_>>().join(" ");
    for w in flow(cx.p, cx.style.face, &so_far, r.width() * 0.8, b * 0.5, pos2(c.x, c.y - r.height() * 0.2)) {
        cx.put(w.galley, w.at, cx.support);
    }
    let g = cx.fit(cx.style.face, words[i].0, b * 1.4, r.width() * 0.75);
    let (w, h) = (g.rect.width(), g.rect.height());
    let k = ease(age / 0.3);
    let at = c + vec2(0.0, r.height() * 0.08);
    let tilt = -0.05 * (1.0 - 0.5 * k);
    for (n, colour) in [cx.deep, cx.support, cx.high].into_iter().enumerate() {
        let step = (3 - n) as f32 * h * 0.045 * k * (1.0 + 0.4 * bass);
        cx.put(g.clone(), at + vec2(step, step), colour).turn(tilt);
    }
    cx.put(g, at, cx.main).glow(0.5).turn(tilt);
    let spark = cx.text(Face::Body, "\u{2726}", h * 0.28);
    let twinkle = 0.6 + 0.4 * (now * 5.0).sin().abs();
    cx.put(spark, at + vec2(w * 0.55, -h * 0.5), holo::a(cx.high, 0.7)).scale(twinkle, twinkle);
}

/// The line's words in capitals, each as wide as one column and hinged to the one before: the
/// newest folds down from under it and faces Sir at the foot in the song's colour, the older ones
/// curl away up and to the left, darker the further back.
fn hinge(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c) = (cx.r, cx.r.center());
    let (eye, col, tallest) = (r.width() * 1.2, r.width() * 0.34, r.height() * 0.3);
    let fit = |g: &Arc<Galley>| (col / g.rect.width()).min(tallest / g.rect.height());
    // Each word on the column's width, the newest first: its galley and the scale that fits it.
    let mut strips: Vec<(Arc<Galley>, f32)> = (i.saturating_sub(5)..=i)
        .rev()
        .map(|j| {
            let word = words[j].0.to_uppercase();
            let g = cx.text(cx.style.face, &word, q(64.0 * fit(&cx.text(cx.style.face, &word, 64.0))));
            let k = fit(&g);
            (g, k)
        })
        .collect();
    let (newest, k0) = strips.remove(0);
    let h0 = newest.rect.height() * k0;
    // (The newest's middle a little below the screen's; the chain turned a little, its older end
    // away to the left.)
    let top = r.height() * 0.14 - h0 / 2.0;
    let place = move |p: [f32; 3]| seen(c, eye, yaw(p, -0.25));
    let (mut base, mut lean) = ([0.0_f32, top, 0.0], 0.0_f32);
    let mut chain = Vec::new();
    for (g, k) in strips {
        lean = (lean + 0.38).min(1.2);
        let h = g.rect.height() * k;
        chain.push((g, k, base, lean));
        base = [base[0] - col * 0.08, base[1] - h * lean.cos(), base[2] + h * lean.sin()];
    }
    // (The far end first; each hangs from its foot, which is the top edge of the one after it.)
    for (n, (g, k, base, lean)) in chain.into_iter().enumerate().rev() {
        let h = g.rect.height() * k;
        let colour = holo::a(holo::mix(cx.main, cx.deep, 0.45), (0.72 - 0.12 * n as f32).max(0.2));
        cx.put(g, c, colour).onto(move |v| {
            let d = h / 2.0 - v.y * k;
            place([base[0] + v.x * k, base[1] - d * lean.cos(), base[2] + d * lean.sin()])
        });
    }
    // The newest swings down from edge-on about its top edge, where the older ones hang.
    let swing = PI / 2.0 * (1.0 - ease(age / 0.4));
    cx.put(newest, c, cx.main).glow(0.4).onto(move |v| {
        let d = v.y * k0 + h0 / 2.0;
        place([v.x * k0, top + d * swing.cos(), -d * swing.sin()])
    });
}

/// The line's words round a drum rolling about its level axis, a step a word: the one being sung
/// faces Sir as a large, slightly tilted solid block; the others are smaller, those before rolling
/// over and upside down behind.
fn torque(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c) = (cx.r, cx.r.center());
    let (radius, eye) = (r.height() * 0.34, r.width() * 1.1);
    let turned = i as f32 - 1.0 + ease(age / 0.4);
    let mut order: Vec<(f32, usize)> = (0..words.len()).map(|j| ((turned - j as f32) * 0.55, j)).filter(|(a, _)| a.abs() < PI * 0.95).collect();
    // (The far side first.)
    order.sort_by(|x, y| x.0.cos().total_cmp(&y.0.cos()));
    for (phi, j) in order {
        let hero = j == i;
        let g = cx.fit(cx.style.face, words[j].0, cx.base * if hero { 1.5 } else { 0.85 }, r.width() * 0.8);
        let front = phi.cos().max(0.0);
        let colour = if hero { cx.main } else if j < i { cx.support } else { holo::a(cx.high, 0.9) };
        // (The one being sung is a block: layers of the deep tone behind its face, down and right.)
        let (depth, layers) = (g.rect.height() * 0.045, if hero { 8 } else { 0 });
        let (sr, cr) = (if hero { -0.1_f32 } else { 0.0 }).sin_cos();
        for n in (0..=layers).rev() {
            let off = vec2(1.0, 1.0) * (n as f32 * depth * 0.5);
            let colour = if n == 0 { holo::a(colour, 0.25 + 0.75 * front) } else { holo::mix(cx.deep, Color32::BLACK, 0.1 * n as f32) };
            cx.put(g.clone(), c, colour).glow(if n == 0 && hero { 0.5 } else { 0.0 }).onto(move |v| {
                let (x, y) = (v.x * cr - v.y * sr, v.x * sr + v.y * cr);
                let th = phi + y / radius;
                seen(c, eye, [x, radius * th.sin(), radius * (1.0 - th.cos())]).map(|p| p + off)
            });
        }
    }
}

/// The words coming down a road out of the distance: the next ones small up the road, the one
/// being sung in front with its symbol beside it, the one before rushing past the camera, smeared;
/// a few faint speed lines streaming, strongest as a word changes.
fn rush(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b, now) = (cx.r, cx.r.center(), cx.base, cx.s.now);
    let far = c - vec2(0.0, r.height() * 0.3);
    let burst = 0.3 + (1.0 - age / 0.4).clamp(0.0, 1.0);
    for n in 0..16_u32 {
        let dir = Vec2::angled(rnd(n, 31) * TAU);
        let d = (now * (0.8 + rnd(n, 32)) + rnd(n, 33)).fract();
        let from = far + dir * r.height() * (0.1 + d * d * 1.1);
        cx.light.seg(from, from + dir * r.height() * 0.18 * d, 1.0 + d, holo::lit(cx.ink, 0.2 * d * burst));
    }
    let k = ease(age / 0.3);
    for j in (i.saturating_sub(1)..(i + 4).min(words.len())).rev() {
        // (How far up the road: the one being sung comes from 1 to 0, the one before from 0 past
        // the camera.)
        let z = j as f32 - i as f32 + 1.0 - k;
        let g = cx.fit(cx.style.face, words[j].0, b * 1.8, r.width() * 0.8);
        if z >= 0.0 {
            let s = 1.0 / (1.0 + z * 2.5);
            let colour = if z < 0.5 { cx.main } else { holo::a(cx.support, 0.9) };
            // (Up the road they stand to either side in turn, never on one another.)
            let side = if j % 2 == 0 { 1.0 } else { -1.0 };
            let at = far + (c - far) * s + vec2(side * (1.0 - s) * r.width() * 0.06, 0.0);
            let w = g.rect.width() * s;
            cx.put(g, at, colour).scale(s, s).glow(if z < 0.5 { 0.5 } else { 0.0 });
            if let Some(symbol) = icon(words[j].0).filter(|_| j == i) {
                let mark = cx.text(Face::Body, symbol, b * 0.5 * s);
                cx.put(mark, at + vec2(w / 2.0 + b * 0.35 * s, 0.0), cx.high).scale(k.max(0.01), k.max(0.01));
            }
        } else {
            let s = 1.0 - z * 2.5;
            cx.put(g, c + (c - far) * -z * 2.0, holo::a(cx.support, 1.0 + z * 1.5)).scale(s, s).smear(vec2(0.0, -z * b * 2.0));
        }
    }
}

// ---------------------------------------------------------------------- paper and print ----

/// A huge heavy word with a hard shadow; the next waits on a vertical ticket at the right, slides
/// to the middle on a small turned ticket while this one goes soft, then snaps up big; its
/// neighbours huge, cut by the screen's edges.
fn broadside(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    for (d, x) in [(-1_isize, r.left()), (1, r.right())] {
        let Some(w) = usize::try_from(i as isize + d).ok().and_then(|j| words.get(j)) else { continue };
        let g = cx.g(w.0, r.height() * 0.42);
        cx.put(g, pos2(x, c.y + d as f32 * r.height() * 0.28), holo::a(cx.support, 0.2));
    }
    let waits = pos2(r.right() - b * 0.6, c.y);
    if let Some(w) = words.get(i + 1) {
        let g = cx.text(cx.style.face, w.0, q(b * 0.3));
        cx.tag(waits, g.rect.size() + vec2(b * 0.2, b * 0.1), PI / 2.0, holo::a(cx.high, 0.35));
        cx.put(g, waits, holo::a(cx.main, 0.6)).turn(PI / 2.0);
    }
    let g = cx.fit(cx.style.face, words[i].0, r.height() * 0.4, r.width() * 0.86);
    let h = g.rect.height();
    let slide = ease(age / 0.3);
    let ticket = 1.0 - ease((age - 0.3) / 0.15);
    if i > 0 && age < 0.5 {
        let before = cx.fit(cx.style.face, words[i - 1].0, r.height() * 0.4, r.width() * 0.86);
        cx.put(before, c, holo::a(cx.main, 1.0 - ease(age / 0.35))).soft(1.0 + h * 0.05 * slide);
    }
    if ticket > 0.0 {
        let small = cx.text(cx.style.face, words[i].0, q(b * 0.3));
        let angle = PI / 2.0 * (1.0 - slide) + 0.1 * slide;
        let at = waits.lerp(c, slide);
        cx.tag(at, small.rect.size() + vec2(b * 0.2, b * 0.1), angle, holo::a(cx.high, 0.9 * ticket));
        cx.put(small, at, holo::a(Color32::BLACK, ticket)).turn(angle);
    }
    if age >= 0.3 {
        let pop = back((age - 0.3) / 0.25).max(0.01);
        cx.put(g.clone(), c + vec2(h, h) * 0.06 * pop, cx.deep).scale(pop, pop);
        cx.put(g, c, cx.main).scale(pop, pop).glow(0.4);
    }
}

/// The word being sung, coloured text that cuts from place to place and size to size, some in a
/// faint box, a soft wipe sweeping over it as it comes; the words before and after it run as a
/// small ticker beside it.
fn typeset(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, b) = (cx.r, cx.base);
    const SPOTS: [(f32, f32); 5] = [(0.5, 0.5), (0.32, 0.4), (0.62, 0.58), (0.4, 0.62), (0.6, 0.38)];
    let (fx, fy) = SPOTS[(i + cx.index) % SPOTS.len()];
    let at = pos2(r.left() + r.width() * fx, r.top() + r.height() * fy);
    let (scale, boxed): (f32, bool) = [(0.55, false), (1.0, true), (0.4, false)][(i + cx.index) % 3];
    let g = cx.fit(cx.style.face, words[i].0, b * scale, r.width() * 0.5);
    let h = g.rect.height();
    let size = g.rect.size() + vec2(0.6, 0.3) * h;
    let side = q(b * 0.22);
    let ahead = words[i + 1..].iter().map(|w| w.0).collect::<Vec<_>>().join(" ");
    if !ahead.is_empty() {
        let t = cx.text(Face::Body, &ahead, side);
        let x = at.x + size.x / 2.0 + b * 0.15 + t.rect.width() / 2.0 + (1.0 - ease(age / 0.3)) * side * 3.0;
        cx.put(t, pos2(x, at.y), holo::a(cx.high, 0.7));
    }
    let behind = words[..i].iter().map(|w| w.0).collect::<Vec<_>>().join(" ");
    if !behind.is_empty() {
        let t = cx.text(Face::Body, &behind, side);
        let x = at.x - size.x / 2.0 - b * 0.15 - t.rect.width() / 2.0;
        cx.put(t, pos2(x, at.y), holo::a(cx.high, 0.4));
    }
    if boxed {
        cx.tag(at, size, 0.0, holo::a(cx.high, 0.22));
    }
    let k = (age / 0.3).min(1.0);
    if (i + cx.index) % 3 == 0 && k < 1.0 {
        let left = at.x - size.x / 2.0;
        let (from, to) = (left + size.x * (k * 2.0 - 1.0).max(0.0), left + size.x * (k * 2.0).min(1.0));
        for (grow, alpha) in [(6.0, 0.08), (3.0, 0.12), (0.0, 0.2)] {
            let bar = Rect::from_x_y_ranges((from - grow)..=(to + grow), (at.y - size.y / 2.0 - grow)..=(at.y + size.y / 2.0 + grow));
            cx.shape(Shape::rect_filled(bar, 0.0, holo::a(cx.high, alpha)));
        }
    }
    cx.put(g, at, cx.main);
}

/// Newsprint, light in the middle and darker toward its edges, creased across; the line's words
/// as small print in one row, the one being sung larger and bold on a box of the song's colour,
/// the lines before and after it as faint print above and below.
fn clippings(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, b, index, since, main) = (cx.r, cx.base, cx.index, cx.since, cx.main);
    paper(cx, Color32::from_gray(240));
    let (a, z) = (pos2(r.left() + r.width() * 0.22, r.top()), pos2(r.left() + r.width() * 0.7, r.bottom()));
    cx.shape(Shape::line_segment([a, z], Stroke::new(1.5_f32, Color32::from_gray(200))));
    for (top, from) in [(0.17, index.saturating_sub(1)), (0.64, index + 1)] {
        let block = Rect::from_min_size(pos2(r.left() + r.width() * 0.22, r.top() + r.height() * top), vec2(r.width() * 0.56, r.height() * 0.11));
        print(cx, block, Face::Body, b * 0.2, Color32::from_gray(150), from);
    }
    if words.is_empty() {
        return;
    }
    let (lo, hi) = (i.saturating_sub(2), (i + 4).min(words.len()));
    let row: Vec<_> = (lo..hi).map(|j| (j, if j == i { cx.text(Face::Strong, words[j].0, b * 0.5) } else { cx.text(Face::Body, words[j].0, b * 0.38) })).collect();
    let gap = b * 0.12;
    let wide = |j: usize, g: &Galley| g.rect.width() + if j == i { g.rect.height() * 0.7 } else { 0.0 };
    let total: f32 = row.iter().map(|(j, g)| wide(*j, g)).sum::<f32>() + gap * row.len().saturating_sub(1) as f32;
    let mut x = r.center().x - total / 2.0 - since * r.width() * 0.004;
    for (j, g) in row {
        let (w, h) = (wide(j, &g), g.rect.height());
        let at = pos2(x + w / 2.0, r.center().y);
        x += w + gap;
        if j == i {
            let pop = back(age / 0.2).max(0.01);
            cx.tag(at, vec2(w, h * 1.1) * pop, 0.0, main);
            cx.put(g, at, Color32::from_gray(20)).scale(pop, pop);
        } else {
            cx.put(g, at, Color32::from_gray(if j < i { 120 } else { 50 }));
        }
    }
}

/// Paper over the whole screen in `tone`, falling darker toward its edges and darkest in its
/// corners.
fn paper(cx: &mut Cx, tone: Color32) {
    let r = cx.r;
    let mut sheet = Mesh::default();
    sheet.colored_vertex(r.center(), tone);
    for (k, p) in [r.left_top(), r.center_top(), r.right_top(), r.right_center(), r.right_bottom(), r.center_bottom(), r.left_bottom(), r.left_center()].into_iter().enumerate() {
        sheet.colored_vertex(p, holo::mix(tone, Color32::BLACK, if k % 2 == 0 { 0.45 } else { 0.2 }));
    }
    for k in 0..8 {
        sheet.add_triangle(0, 1 + k, 1 + (k + 1) % 8);
    }
    cx.shape(sheet);
}

/// Small print filling `rect` with the song's own lines, from line `from` on.
fn print(cx: &mut Cx, rect: Rect, face: Face, size: f32, colour: Color32, from: usize) {
    let (lines, pitch, gap) = (cx.lines, size * 1.45, size * 0.3);
    let (mut x, mut y) = (rect.left(), rect.top() + pitch / 2.0);
    for (_, line) in lines.iter().cycle().skip(from % lines.len().max(1)).take(lines.len() * 4) {
        for w in line.split_whitespace() {
            let g = cx.text(face, w, size);
            let gw = g.rect.width();
            if x > rect.left() && x + gw > rect.right() {
                (x, y) = (rect.left(), y + pitch);
            }
            if y > rect.bottom() {
                return;
            }
            cx.put(g, pos2(x + gw / 2.0, y), colour);
            x += gw + gap;
        }
    }
}

/// Black and white alone: tall narrow serif capitals in a row that fills up word by word, each
/// resolving out of a blur and glowing softly; the ground turns from black to white with each line
/// (left-aligned on black, centred on white).
fn silver_type(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    let white = cx.index % 2 == 1;
    if white {
        cx.shape(Shape::rect_filled(r, 0.0, Color32::from_gray(238)));
        cx.shape(fan(c, r.width() * 0.7, Color32::from_gray(250), Color32::from_gray(238)));
    }
    let ink = if white { Color32::from_gray(14) } else { Color32::from_gray(236) };
    let (size, squeeze, limit) = (r.height() * 0.36, 0.62_f32, r.width() * 0.9);
    let galleys: Vec<_> = words.iter().map(|w| cx.text(Face::Party(0), &w.0.to_uppercase(), size)).collect();
    if galleys.is_empty() {
        return;
    }
    let (gap, wide) = (size * 0.12, |j: usize| galleys[j].rect.width() * squeeze);
    let (mut lo, mut total) = (i, wide(i));
    while lo > 0 && total + gap + wide(lo - 1) <= limit {
        lo -= 1;
        total += gap + wide(lo);
    }
    let f = (limit / total).min(1.0);
    let mut x = if white { c.x - total * f / 2.0 } else { r.left() + r.width() * 0.05 };
    for j in lo..=i {
        let w = wide(j) * f;
        let at = pos2(x + w / 2.0, c.y);
        x += w + gap * f;
        let k = if j == i { ease(age / 0.22) } else { 1.0 };
        let (sx, sy) = (squeeze * f, 1.2 * f);
        cx.put(galleys[j].clone(), at, holo::a(ink, 0.5)).scale(sx, sy).soft(b * 0.03 + (1.0 - k) * b * 0.1);
        cx.put(galleys[j].clone(), at, holo::a(ink, k)).scale(sx, sy);
    }
}

/// A disc of light: `inner` in its middle, fading to `outer` at `radius`.
fn fan(c: Pos2, radius: f32, inner: Color32, outer: Color32) -> Mesh {
    let mut disc = Mesh::default();
    disc.colored_vertex(c, inner);
    for n in 0..=48 {
        disc.colored_vertex(c + Vec2::angled(n as f32 / 48.0 * TAU) * radius, outer);
    }
    for n in 0..48 {
        disc.add_triangle(0, 1 + n, 2 + n);
    }
    disc
}

/// A whole page of type with the line being sung set bold in it, a marker running along it as it
/// is sung; each line comes on a new page, swiped in and blurred.
fn highlighter(cx: &mut Cx) {
    let words = cx.words();
    let (r, b, since, main) = (cx.r, cx.base, cx.since, cx.main);
    let (ground, body) = (holo::mix(Color32::from_gray(236), cx.high, 0.1), holo::mix(cx.support, Color32::BLACK, 0.4));
    cx.shape(Shape::rect_filled(r, 0.0, ground));
    let lines = cx.lines;
    if lines.is_empty() {
        return;
    }
    let swipe = 1.0 - ease(since / 0.35);
    let size = b * 0.36;
    let (pitch, gap) = (size * 1.55, size * 0.28);
    let (left, right) = (r.left() + r.width() * 0.03, r.right() - r.width() * 0.03);
    let mut page = Vec::new();
    let (mut x, mut y) = (left, 0.0);
    for d in -12..=12_isize {
        let line = lines[(cx.index as isize + d).rem_euclid(lines.len() as isize) as usize].1.as_str();
        let face = if d == 0 { Face::Strong } else { Face::Body };
        for (j, (w, _)) in party_lyrics::words_of(line).into_iter().enumerate() {
            let g = cx.text(face, w, size);
            let gw = g.rect.width();
            if x > left && x + gw > right {
                (x, y) = (left, y + pitch);
            }
            page.push((g, pos2(x + gw / 2.0, y), d, j));
            x += gw + gap;
        }
    }
    // (The line being sung stands in the middle of the screen; a new page comes in from the right.)
    let lift = vec2(swipe * r.width() * 0.6, r.center().y - page.iter().find(|w| w.2 == 0).map_or(0.0, |w| w.1.y));
    let near = |at: Pos2| (at.y + lift.y - r.center().y).abs() < r.height() * 0.58;
    for (g, at, d, j) in &page {
        let Some(word) = words.get(*j).filter(|_| *d == 0) else { continue };
        let sung = ((since - word.1) / (word.2 - word.1).max(0.05)).clamp(0.0, 1.0);
        if sung > 0.0 {
            let (w, h) = (g.rect.width() + gap, g.rect.height());
            let rect = Rect::from_min_size(*at + lift - vec2(w / 2.0, h * 0.45), vec2(w * sung, h * 0.9));
            cx.shape(Shape::rect_filled(rect.expand(h * 0.1), h * 0.25, holo::a(main, 0.25)));
            cx.shape(Shape::rect_filled(rect, h * 0.1, holo::a(main, 0.9)));
        }
    }
    for (g, at, d, _) in page {
        if near(at) {
            cx.put(g, at + lift, if d == 0 { Color32::from_gray(15) } else { body }).smear(vec2(swipe * r.width() * 0.2, 0.0));
        }
    }
}

// ------------------------------------------------------------------ interfaces and scenes ----

/// Each word on a capsule with a small ringed arrow standing off its left end, flipping up into
/// place; the ones before stepping up and aside above it, shrinking and fading.
fn portal(cx: &mut Cx) {
    const STACK: [[f32; 4]; 4] = [[0.0, 0.0, 1.0, 1.0], [-0.09, -0.32, 0.58, 0.6], [0.13, -0.4, 0.46, 0.4], [-0.07, -0.46, 0.38, 0.2]];
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c) = (cx.r, cx.r.center());
    let (main, high, face, size) = (cx.main, cx.high, cx.style.face, cx.base * 1.1);
    let k = ease(age / 0.35);
    for j in i.saturating_sub(3)..=i {
        // (How far up the stack: the ones before step up as each comes.)
        let up = if j == i { 0.0 } else { (i - j) as f32 - (1.0 - k) };
        let lo = (up as usize).min(2);
        let (from, to, t) = (STACK[lo], STACK[lo + 1], up - lo as f32);
        let m = |n: usize| from[n] + (to[n] - from[n]) * t;
        let g = cx.fit(face, words[j].0, size, r.width() * 0.5);
        let at = c + vec2(m(0) * r.width(), r.height() * (0.07 + m(1)));
        let tilt = (rnd(j as u32, 7) - 0.5) * 0.06;
        let (fill, flip) = if j == i { (main, (1.0 - back(age / 0.4)) * PI / 2.0) } else { (holo::a(high, m(3)), 0.0) };
        pill(cx, g, at, fill, m(2), tilt, flip);
    }
}

/// A word on a capsule of `fill` with a small ringed arrow standing off its left end, `scale` its
/// size, turned by `tilt` and tipped back by `flip` about its level axis.
fn pill(cx: &mut Cx, g: Arc<Galley>, at: Pos2, fill: Color32, scale: f32, tilt: f32, flip: f32) {
    let h = g.rect.height();
    let eye = cx.r.width() * 1.2;
    let size = vec2(g.rect.width() + h * 0.8, h * 1.3) * scale;
    let turn = Rot2::from_angle(tilt);
    let place = move |v: Vec2| {
        let v = turn * v;
        seen(at, eye, [v.x, v.y * flip.cos(), v.y * flip.sin()])
    };
    let round = size.y / 2.0;
    let dot = vec2(-(size.x / 2.0 + round * 0.5), 0.0);
    let outline = (0..48)
        .filter_map(|n| {
            let a = (n as f32 + 0.5) / 48.0 * TAU;
            place(vec2((size.x / 2.0 - round) * a.cos().signum() + round * a.cos(), round * a.sin()))
        })
        .collect();
    cx.shape(Shape::convex_polygon(outline, fill, Stroke::new(1.5_f32, holo::mix(fill, Color32::WHITE, 0.5))));
    let ring = (0..24).filter_map(|n| place(dot + Vec2::angled(n as f32 / 24.0 * TAU) * round * 0.4)).collect();
    cx.shape(Shape::convex_polygon(ring, holo::a(fill, 0.3), Stroke::new(1.0_f32, holo::a(fill, 0.8))));
    let arrow = cx.text(Face::Body, "↗", h * 0.45 * scale);
    cx.put(arrow, at, fill).onto(move |v| place(dot + v));
    cx.put(g, at, Color32::BLACK).onto(move |v| place(v * scale));
}

/// A chat, a spot of light with typed words, and a big phrase growing word by word, by line: the
/// line typed into a field and sent as a bubble that bursts into tags; the words typed in the middle
/// of a soft disc; the words so far large, swaying, rising from below.
fn storyboard(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b, now) = (cx.r, cx.r.center(), cx.base, cx.s.now);
    let (main, high, ink) = (cx.main, cx.high, cx.ink);
    let p = cx.since / cx.length;
    match cx.index % 3 {
        1 => {
            cx.shape(fan(c, r.height() * 0.5, holo::a(high, 0.16), Color32::TRANSPARENT));
            phrase(cx, &words, i, age, c, (b * 0.6, r.width() * 0.6, 0.0, 1.0), (main, Color32::TRANSPARENT, 0));
        }
        2 => {
            let rise = (1.0 - ease(p / 0.7)) * r.height() * 0.3;
            let look = (b * 1.2, r.width() * 0.7, 0.1 - 0.22 * p, 0.65 + 0.35 * ease(p / 0.8));
            phrase(cx, &words, i, age, c + vec2(0.0, rise), look, (main, Color32::TRANSPARENT, 2));
        }
        _ => {
            let line = cx.line(0).unwrap_or("");
            let field = Rect::from_center_size(pos2(c.x, c.y - r.height() * 0.05), vec2(r.width() * 0.52, b * 0.8));
            let (hh, gone) = (field.height(), ease((p - 0.45) / 0.2));
            let rest = 1.0 - gone;
            let send = pos2(field.right() - hh * 0.5, field.center().y);
            let typing = p < 0.3;
            cx.shape(Shape::rect_filled(field, hh / 2.0, holo::a(ink, 0.07 * rest)));
            cx.shape(Shape::rect_stroke(field, hh / 2.0, Stroke::new(1.5_f32, holo::a(ink, 0.5 * rest))));
            cx.shape(Shape::circle_filled(send, hh * 0.32, if typing { main } else { holo::a(ink, 0.4 * rest) }));
            let arrow = cx.text(Face::Body, "↗", hh * 0.36);
            cx.put(arrow, send, holo::a(Color32::BLACK, rest));
            if typing {
                let (avail, count) = (field.width() - hh * 2.0, line.chars().count());
                let wide = cx.text(Face::Body, line, hh * 0.5).rect.width();
                let size = hh * 0.5 * (avail / wide).min(1.0);
                let typed: String = line.chars().take((count as f32 * p / 0.27).min(count as f32) as usize).collect();
                let g = cx.text(Face::Body, &typed, size);
                let (w, x) = (g.rect.width(), field.left() + hh * 0.5);
                cx.put(g, pos2(x + w / 2.0, field.center().y), ink);
                if (now * 2.0).fract() < 0.6 {
                    cx.shape(Shape::rect_filled(Rect::from_center_size(pos2(x + w + 4.0, field.center().y), vec2(3.0, hh * 0.55)), 0.0, high));
                }
                return;
            }
            let pop = back((p - 0.3) / 0.12);
            let bubble = pos2(c.x + r.width() * 0.03, field.top() - b * 0.8 * pop);
            if gone < 1.0 {
                let laid = flow(cx.p, Face::Body, line, r.width() * 0.5, b * 0.28, bubble);
                let rect = laid.iter().map(|w| Rect::from_center_size(w.at, w.galley.rect.size())).reduce(|x, y| x.union(y)).unwrap_or(Rect::from_center_size(bubble, Vec2::ZERO)).expand(b * 0.2);
                let fill = holo::a(main, rest);
                cx.shape(Shape::rect_filled(rect, b * 0.25, fill));
                let foot = rect.right_bottom();
                cx.shape(Shape::convex_polygon(vec![foot + vec2(-b * 0.8, -1.0), foot + vec2(-b * 0.4, -1.0), foot + vec2(-b * 0.05, b * 0.3)], fill, Stroke::NONE));
                for w in laid {
                    cx.put(w.galley, w.at, holo::a(Color32::BLACK, rest));
                }
            }
            if gone <= 0.0 {
                return;
            }
            for n in 0..12_u32 {
                let (j, z) = (n as usize % words.len(), rnd(n, 2));
                let a = rnd(n + cx.index as u32 * 29, 1) * TAU;
                let size = b * (0.12 + 0.28 * z * z) * if j == i { 1.5 } else { 1.0 };
                let at = bubble + vec2(a.cos() * r.width() * 0.4, a.sin() * r.height() * 0.38) * (0.35 + 0.65 * z) * gone;
                let tilt = (rnd(n, 3) - 0.5) * 0.7;
                let g = cx.text(Face::Body, words[j].0, size);
                let fill = holo::a(if j == i { main } else { holo::mix(main, Color32::BLACK, 0.4) }, gone);
                cx.tag(at, g.rect.size() + vec2(0.5, 0.3) * g.rect.height(), tilt, fill);
                cx.put(g, at, holo::a(Color32::BLACK, gone)).turn(tilt);
            }
        }
    }
}

/// The words sung so far of the line as one phrase, the newest typed in letter by letter. `look` is
/// (size, widest, angle, growth); `paint` is (colour, a box behind the newest word, or transparent,
/// 0 the whole phrase's place centred / 1 its left edge at `at` / 2 the typed part centred).
fn phrase(cx: &mut Cx, words: &[(&str, f32, f32)], i: usize, age: f32, at: Pos2, look: (f32, f32, f32, f32), paint: (Color32, Color32, u8)) {
    let (size, width, angle, grow) = look;
    let face = cx.style.face;
    let head: String = words[..i].iter().map(|w| format!("{} ", w.0)).collect();
    let typed: String = words[i].0.chars().take((age * 22.0) as usize + 1).collect();
    let (full, part) = (format!("{head}{}", words[i].0), format!("{head}{typed}"));
    let wide = cx.text(face, &full, size).rect.width();
    let size = size * (width / wide).min(1.0);
    let (g, t, h) = (cx.text(face, &full, size), cx.text(face, &part, size), cx.text(face, &head, size));
    let left = match paint.2 {
        0 => at.x - g.rect.width() / 2.0,
        1 => at.x,
        _ => at.x - t.rect.width() / 2.0,
    };
    if paint.1 != Color32::TRANSPARENT {
        let w = (t.rect.width() - h.rect.width()).max(size * 0.3);
        cx.tag(pos2(left + h.rect.width() + w / 2.0, at.y), vec2(w + size * 0.2, t.rect.height() * 1.05), 0.0, paint.1);
    }
    let mid = pos2(left + t.rect.width() / 2.0, at.y);
    cx.put(t, mid, paint.0).turn(angle).scale(grow, grow);
}

/// The line typed in bold as code, centred, a pale block cursor at its end, symbols for its words;
/// the lines before it above, smaller, softer and fading, each moving up a place as a new one starts.
fn script(cx: &mut Cx) {
    let (r, c, now, h) = (cx.r, cx.r.center(), cx.s.now, cx.r.height());
    let (main, high) = (cx.main, cx.high);
    let lines: Vec<(isize, Vec<(String, u8)>)> = (-4..=0).filter_map(|d| cx.line(d).map(|line| (d, code(line, cx.index as isize + d)))).collect();
    let longest = lines.iter().map(|(_, code)| code.iter().map(|t| t.0.chars().count()).sum::<usize>()).max().unwrap_or(1).max(1);
    let size = (cx.base * 0.62).min(r.width() * 0.85 / (longest as f32 * 0.56));
    let typed = (cx.since / (cx.length * 0.7)).min(1.0);
    let k = ease(cx.since / 0.45);
    let slot = |x: f32| -> (f32, f32, f32) {
        let t = (x + 1.0).clamp(0.0, 5.0);
        let (n, f) = (t as usize, t.fract());
        let m = (n + 1).min(5);
        let pick = |a: [f32; 6]| a[n] + (a[m] - a[n]) * f;
        (pick([0.2, 0.08, -0.04, -0.135, -0.2, -0.25]), pick([1.0, 1.0, 0.55, 0.42, 0.32, 0.25]), pick([0.0, 1.0, 0.75, 0.45, 0.25, 0.0]))
    };
    for (d, code) in lines {
        let rank = (-d) as f32 - 1.0 + k;
        let (up, scale, fade) = slot(rank);
        let (sz, y) = (size * scale, c.y + h * up);
        let galleys: Vec<_> = code.iter().map(|t| cx.text(Face::Strong, &t.0, sz)).collect();
        let width: f32 = galleys.iter().map(|g| g.rect.width()).sum();
        let total: usize = code.iter().map(|t| t.0.chars().count()).sum();
        let mut left = if d < 0 { total } else { (total as f32 * typed).ceil() as usize };
        let soft = rank.max(0.0) * sz * 0.06;
        let mut x = c.x - width / 2.0;
        for (text, role) in code {
            if left == 0 {
                break;
            }
            let shown: String = text.chars().take(left).collect();
            left -= shown.chars().count();
            let g = cx.text(Face::Strong, &shown, sz);
            let w = g.rect.width();
            let colour = [main, main, holo::a(main, 0.7), high][usize::from(role)];
            cx.put(g, pos2(x + w / 2.0, y), holo::a(colour, fade)).soft(soft);
            x += w;
        }
        if d == 0 && (typed < 1.0 || (now * 2.0).fract() < 0.6) {
            cx.shape(Shape::rect_filled(Rect::from_min_size(pos2(x + 2.0, y - sz * 0.5), vec2(sz * 0.45, sz)), 0.0, holo::a(high, 0.6)));
        }
    }
}

/// A line of the song as a line of code, one of three ways by `n`: a comment, a call, a chain.
/// Each piece with its role: 0 a word, 1 punctuation, 2 the comment's mark, 3 a symbol.
fn code(line: &str, n: isize) -> Vec<(String, u8)> {
    let words: Vec<String> = line.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'').to_lowercase()).filter(|w| !w.is_empty()).collect();
    let mut out: Vec<(String, u8)> = Vec::new();
    let word = |out: &mut Vec<(String, u8)>, w: &str| {
        if let Some(symbol) = icon(w) {
            out.push((format!("{symbol} "), 3));
        }
        out.push((w.to_string(), 0));
    };
    match n.rem_euclid(3) {
        0 => {
            out.push(("// ".to_string(), 2));
            for w in &words {
                word(&mut out, w);
                out.push((" ".to_string(), 1));
            }
        }
        1 => {
            let split = words.len().saturating_sub(2).max(1);
            for (k, w) in words.iter().enumerate() {
                let mark = if k == 0 { "" } else if k == split { "(" } else if k > split { " " } else { "." };
                if !mark.is_empty() {
                    out.push((mark.to_string(), 1));
                }
                word(&mut out, w);
            }
            out.push((if split < words.len() { ");" } else { "();" }.to_string(), 1));
        }
        _ => {
            for (k, w) in words.iter().enumerate() {
                if k > 0 {
                    out.push((".".to_string(), 1));
                }
                word(&mut out, w);
            }
            out.push((";".to_string(), 1));
        }
    }
    out
}

/// Cuts from scene to scene with each word, each in a rounded card: the line typed in bold with the
/// newest word boxed; a night map with a route to a pin; stacked photographs; a wall of the line with
/// the word on a capsule; a phone's viewfinder; a tilted window.
fn cutscene(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b, now, bass) = (cx.r, cx.r.center(), cx.base, cx.s.now, cx.s.bass);
    let (main, high, ink, support, face, since) = (cx.main, cx.high, cx.ink, cx.support, cx.style.face, cx.since);
    let word = words[i].0;
    let k = ease(age / 0.25);
    let typed: String = word.chars().take((age * 22.0) as usize + 1).collect();
    let card = Rect::from_center_size(c, vec2(r.height() * 1.24, r.height() * 0.94));
    let scene = (i + cx.index) % 6;
    let tone = [30, 12, 30, 30, 12, 30][scene];
    cx.shape(Shape::rect_filled(card, b * 0.15, Color32::from_gray(tone)));
    match scene {
        0 => {
            let look = (b * 0.8, card.width() * 0.8, 0.0, 1.0);
            phrase(cx, &words, i, age, c, look, (ink, holo::a(high, 0.35), 2));
        }
        1 => {
            let (step, w, h) = (b * 0.5, card.width(), card.height());
            for n in 0..=(w / step) as i32 {
                let x = card.left() + (n as f32 * step + since * b * 0.2) % w;
                cx.shape(Shape::line_segment([pos2(x, card.top() + 1.0), pos2(x, card.bottom() - 1.0)], Stroke::new(1.0_f32, holo::a(ink, 0.07))));
            }
            for n in 0..=(h / step) as i32 {
                let y = card.top() + (n as f32 * step + since * b * 0.08) % h;
                cx.shape(Shape::line_segment([pos2(card.left() + 1.0, y), pos2(card.right() - 1.0, y)], Stroke::new(1.0_f32, holo::a(ink, 0.07))));
            }
            let street = Stroke::new(b * 0.1, holo::a(main, 0.2));
            cx.shape(Shape::line_segment([pos2(card.left() + 1.0, c.y), pos2(card.right() - 1.0, c.y)], street));
            cx.shape(Shape::line_segment([pos2(c.x, card.top() + 1.0), pos2(c.x, card.bottom() - 1.0)], street));
            cx.shape(Shape::line_segment([pos2(card.left() + 1.0, c.y + h * 0.3), pos2(card.right() - 1.0, c.y - h * 0.3)], street));
            let (y0, xa) = (c.y + h * 0.2, c.x - w * 0.28);
            let route = [pos2(card.left() + 1.0, y0), pos2(xa, y0), pos2(xa, c.y), c];
            // (Shapes, not light: the card would hide the light layer under it.)
            cx.shape(Shape::line(route.to_vec(), Stroke::new(b * 0.16, holo::a(main, 0.2))));
            cx.shape(Shape::line(route.to_vec(), Stroke::new(b * 0.05, main)));
            cx.shape(Shape::circle_filled(c, b * 0.07, high));
            cx.shape(Shape::circle_stroke(c, b * (0.12 + 0.06 * (now * 3.0).sin().abs()), Stroke::new(2.0_f32, holo::a(ink, 0.7))));
            let pin = words.get(2).filter(|w| since >= w.1).map_or(0.0, |w| back((since - w.1) / 0.3));
            if pin > 0.0 {
                cx.shape(Shape::convex_polygon(vec![c, c + vec2(-b * 0.12, -b * 0.26) * pin, c + vec2(b * 0.12, -b * 0.26) * pin], main, Stroke::NONE));
                cx.shape(Shape::circle_filled(c - vec2(0.0, b * 0.3 * pin), b * 0.14 * pin, main));
            }
            let g = cx.text(face, word, b * 0.4);
            let (gw, left, y) = (g.rect.width(), card.left() + b * 0.25, card.bottom() - b * 0.4);
            cx.shape(Shape::rect_filled(Rect::from_min_size(pos2(left - b * 0.15, y - b * 0.4), vec2((gw + b * 0.3).max(w * 0.3), b * 0.75)), b * 0.08, Color32::from_gray(6)));
            for n in 0..4_u32 {
                let x = left + n as f32 * b * 0.14;
                cx.shape(Shape::line_segment([pos2(x, y - b * 0.3), pos2(x + b * 0.08, y - b * 0.3)], Stroke::new(1.5_f32, holo::a(ink, 0.6))));
            }
            cx.put(g, pos2(left + gw / 2.0, y), main);
        }
        2 => {
            let size = vec2(r.height() * 0.7, r.height() * 0.48);
            for n in 0..3_u32 {
                let tilt = (rnd(n + i as u32, 46) - 0.5) * 0.4;
                let drop = if n == 2 { (1.0 - k) * r.height() * 0.3 } else { 0.0 };
                let at = c + vec2((n as f32 - 1.0) * r.height() * 0.05, -r.height() * 0.1 + drop);
                cx.tag(at, size, tilt, Color32::from_gray(230));
                photo(cx, at, size - Vec2::splat(r.height() * 0.03), tilt, n + i as u32);
            }
            let at = pos2(card.left() + card.width() * 0.06, card.bottom() - b * 0.55);
            phrase(cx, &words, i, age, at, (b * 0.6, card.width() * 0.85, 0.0, 1.0), (ink, Color32::TRANSPARENT, 1));
        }
        3 => {
            let line = cx.line(0).unwrap_or("").to_lowercase();
            let mut unit = String::new();
            for w in line.split_whitespace() {
                if !unit.is_empty() && unit.chars().count() + w.len() > 20 {
                    break;
                }
                unit.push_str(w);
                unit.push(' ');
            }
            let unit = cx.text(face, &format!("{}. ", unit.trim_end()), b * 0.55);
            let (w, pitch, turn) = (unit.rect.width().max(1.0), b * 0.9, Rot2::from_angle(-0.2));
            let cols = (card.width() / w) as i32 + 2;
            for row in -6..=6_i32 {
                let drift = (now * b * 0.35) % w * if row % 2 == 0 { 1.0 } else { -1.0 };
                let colour = if row % 2 == 0 { ink } else { holo::a(high, 0.5) };
                for col in -cols..=cols {
                    let at = c + turn * vec2(col as f32 * w + drift, row as f32 * pitch);
                    if card.expand(w).contains(at) {
                        // (Cut at the card's edge, a third of a letter at a time.)
                        cx.put(unit.clone(), at, colour).onto(move |v| Some(at + turn * v).filter(|p| card.contains(*p)));
                    }
                }
            }
            let t = cx.g(&typed, b * 0.55);
            let round = (t.rect.height() + b * 0.25) / 2.0;
            let ends = ((t.rect.width() + b * 0.5) / 2.0 - round).max(0.0);
            let outline = (0..32)
                .map(|n| {
                    let a = (n as f32 + 0.5) / 32.0 * TAU;
                    c + turn * vec2(ends * a.cos().signum() + round * a.cos(), round * a.sin())
                })
                .collect();
            cx.shape(Shape::convex_polygon(outline, main, Stroke::NONE));
            cx.put(t, c, Color32::BLACK).turn(-0.2);
        }
        4 => {
            let head = cx.text(Face::Strong, &cx.line(0).unwrap_or("").to_lowercase(), b * 0.17);
            cx.put(head, pos2(c.x, card.top() + b * 0.3), main);
            let panel = Rect::from_center_size(pos2(c.x, c.y + card.height() * 0.02), vec2(card.width() * 0.5, card.height() * 0.7));
            cx.shape(Shape::rect_filled(panel, b * 0.4, Color32::from_gray(26)));
            let at = pos2(panel.left() + b * 0.15, panel.top() + b * 0.55);
            phrase(cx, &words, i, age, at, (b * 0.7, panel.width() - b * 0.3, -0.12, 1.0), (main, Color32::TRANSPARENT, 1));
            cx.shape(Shape::circle_filled(pos2(c.x, card.bottom() - b * 0.4), b * 0.28 * (1.0 + 0.08 * bass), main));
        }
        _ => {
            let ang = -0.12 - 0.2 * (1.0 - k);
            let (rot, size, mid) = (Rot2::from_angle(ang), vec2(card.width() * 0.62, card.height() * 0.5), c - vec2(0.0, b * 0.1));
            let place = |v: Vec2| mid + rot * v;
            let corners = |top: f32, bottom: f32| -> Vec<Pos2> { [(-0.5, top), (0.5, top), (0.5, bottom), (-0.5, bottom)].iter().map(|&(x, y)| place(vec2(x * size.x, y * size.y))).collect() };
            cx.shape(Shape::convex_polygon(corners(-0.5, 0.5), Color32::from_gray(22), Stroke::new(1.5_f32, holo::a(ink, 0.8))));
            cx.shape(Shape::convex_polygon(corners(-0.5, -0.36), holo::a(ink, 0.85), Stroke::NONE));
            for (n, colour) in [main, high, support].into_iter().enumerate() {
                cx.shape(Shape::circle_filled(place(vec2(-0.5 * size.x + b * (0.2 + 0.17 * n as f32), -0.43 * size.y)), b * 0.045, colour));
            }
            let tg = cx.g(&typed, b * 0.22);
            let at = place(vec2(-0.5 * size.x + b * 0.8 + tg.rect.width() / 2.0, -0.43 * size.y));
            cx.put(tg, at, Color32::BLACK).turn(ang);
            cx.shape(Shape::rect_filled(Rect::from_min_size(pos2(card.left() + b * 0.2, card.bottom() - b * 0.5), vec2(card.width() * 0.3, b * 0.3)), b * 0.15, holo::a(ink, 0.5)));
            cx.shape(Shape::circle_filled(card.right_top() + vec2(-b * 0.25, b * 0.3), b * 0.07, high));
        }
    }
}

/// A photograph of his own drawing (`n` picks it): a sky darkening upwards, a sun low in it, two
/// hills.
fn photo(cx: &mut Cx, at: Pos2, size: Vec2, angle: f32, n: u32) {
    let (turn, h) = (Rot2::from_angle(angle), size / 2.0);
    let point = |x: f32, y: f32| at + turn * vec2(x * h.x, y * h.y);
    let (top, low) = (holo::mix(cx.deep, Color32::BLACK, 0.6), holo::mix(cx.main, Color32::BLACK, 0.25 + 0.35 * rnd(n, 47)));
    let mut sky = Mesh::default();
    for (p, colour) in [(point(-1.0, -1.0), top), (point(1.0, -1.0), top), (point(-1.0, 1.0), low), (point(1.0, 1.0), low)] {
        sky.colored_vertex(p, colour);
    }
    sky.add_triangle(0, 1, 2);
    sky.add_triangle(2, 1, 3);
    cx.shape(sky);
    cx.shape(Shape::circle_filled(point(-0.5 + rnd(n, 48), 0.05), size.y * 0.12, cx.high));
    let hill = Color32::from_gray(12);
    cx.shape(Shape::convex_polygon(vec![point(-1.0, 1.0), point(-0.35, -0.05), point(0.4, 1.0)], hill, Stroke::NONE));
    cx.shape(Shape::convex_polygon(vec![point(0.0, 1.0), point(0.6, 0.25), point(1.0, 0.55), point(1.0, 1.0)], hill, Stroke::NONE));
}

// ------------------------------------------------------------------------- his own, deep ----

/// The word being sung as a solid block of letters turning slowly in space, swinging round as it
/// comes; its sides fade from the accent into the deep tone.
fn block(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, now) = (cx.r, cx.r.center(), cx.s.now);
    let g = cx.fit(cx.style.face, words[i].0, cx.base * 2.0, r.width() * 0.72);
    let eye = r.width();
    let spin = 0.5 * (now * 0.7).sin() + (1.0 - ease(age / 0.4)) * 0.7;
    let tip = 0.18 * (now * 0.5).cos();
    let (depth, layers) = (g.rect.height() * 0.45, 12);
    for n in (0..=layers).rev() {
        let k = n as f32 / layers as f32;
        let z = depth * k;
        let colour = if n == 0 { cx.main } else { holo::mix(holo::mix(cx.main, cx.deep, (k * 3.0).min(1.0)), Color32::BLACK, 0.15 + 0.6 * k) };
        cx.put(g.clone(), c, colour).glow(if n == 0 { 0.5 } else { 0.0 }).onto(move |v| seen(c, eye, pitch(yaw([v.x, v.y, z], spin), tip)));
    }
}


/// The line stands; each word turns round from edge-on, like a card, as it is sung.
fn flip(cx: &mut Cx) {
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let (r, c) = (cx.r, cx.r.center());
    let eye = r.width() * 1.2;
    for (j, w) in flow(cx.p, cx.style.face, cx.line(0).unwrap_or(""), r.width() * 0.84, cx.base, c).into_iter().enumerate() {
        let age = cx.since - words[j].1;
        let (colour, turn, k) = if age < 0.0 {
            (holo::a(cx.ink, 0.22), 0.0_f32, 1.0_f32)
        } else {
            let turn = (1.0 - back(age / 0.45)) * PI / 2.0;
            let lit = if j == i { cx.main } else { cx.support };
            let k = if j == i { 1.0 + 0.12 * (1.0 - ease(age / 0.5)) } else { 1.0 };
            (holo::mix(Color32::BLACK, lit, 0.35 + 0.65 * turn.cos().max(0.0)), turn, k)
        };
        let at = w.at;
        cx.put(w.galley, at, colour).glow(if j == i { 0.5 } else { 0.0 }).onto(move |v| seen(at, eye, yaw([v.x * k, v.y * k, 0.0], turn)));
    }
}


/// The line's words round an upright drum, turning to bring each to the front as it is sung.
fn drum(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    let (radius, eye) = (r.width() * 0.32, r.width() * 1.1);
    let laid: Vec<Arc<Galley>> = words.iter().map(|w| cx.g(w.0, b)).collect();
    // Each word's middle round the drum, from the first's.
    let (mut mids, mut along) = (Vec::new(), 0.0);
    for g in &laid {
        mids.push(along + g.rect.width() / 2.0);
        along += g.rect.width() + b * 0.35;
    }
    let from = mids[i.saturating_sub(1)];
    let turned = from + (mids[i] - from) * ease(age / 0.4);
    let mut order: Vec<usize> = (0..laid.len()).filter(|&j| ((mids[j] - turned) / radius).abs() < 1.3).collect();
    // (The far side first.)
    order.sort_by(|&x, &y| ((mids[x] - turned) / radius).cos().total_cmp(&((mids[y] - turned) / radius).cos()));
    for j in order {
        let m = mids[j] - turned;
        let front = (m / radius).cos().max(0.0);
        let colour = if j == i { cx.main } else if j < i { cx.support } else { cx.ink };
        cx.put(laid[j].clone(), c, holo::a(colour, (front * 1.5).min(1.0))).glow(if j == i { 0.5 } else { 0.0 }).onto(move |v| {
            let th = (m + v.x) / radius;
            // (Past the drum's edge a letter is behind it.)
            (th.abs() < 1.45).then(|| seen(c, eye, [radius * th.sin(), v.y, radius * (1.0 - th.cos())])).flatten()
        });
    }
}


/// The line's words flying at Sir out of the distance, each arriving as it is sung, creeping
/// closer while it is, then rushing past him.
fn fly(cx: &mut Cx) {
    let words = cx.words();
    let (r, c, since) = (cx.r, cx.r.center(), cx.since);
    let seed = cx.index as u32 * 19;
    // How far off each is (0: here; below 0: past him), how near it has crept, the farthest first.
    let mut order: Vec<(f32, f32, usize)> = words
        .iter()
        .enumerate()
        .map(|(j, w)| {
            if since < w.1 {
                ((w.1 - since) / 0.7, 1.0, j)
            } else if since < w.2 {
                (0.0, 1.0 + 0.15 * ((since - w.1) / (w.2 - w.1).max(0.1)).min(1.0), j)
            } else {
                (-(since - w.2) / 0.35, 1.15, j)
            }
        })
        .filter(|(d, _, _)| (-0.4..2.5).contains(d))
        .collect();
    order.sort_by(|x, y| y.0.total_cmp(&x.0));
    for (d, grow, j) in order {
        // (Each from a side of its own, a wide turn round from the one before: never on top of it.)
        let a = j as f32 * 2.4 + rnd(seed, 1) * TAU;
        let spot = vec2(a.cos() * r.width() * 0.2, a.sin() * r.height() * 0.24) * (0.6 + 0.4 * rnd(j as u32 + seed, 2));
        let s = grow / (1.0 + d).max(0.3);
        let g = cx.fit(cx.style.face, words[j].0, cx.base * 1.4, r.width() * 0.6);
        let colour = if d > 0.0 { holo::a(cx.ink, 0.55 * (1.0 - d / 2.5)) } else { holo::a(cx.main, 1.0 + d * 2.4) };
        cx.put(g, c + spot * s, colour).scale(s, s).glow(if d == 0.0 { 0.6 } else { 0.0 });
    }
}


/// The song's lines laid on a floor leaning away from Sir, rolling on a row at each line; the line
/// being sung nearest, each word lifting off the floor as it is sung.
fn floor(cx: &mut Cx) {
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let (r, c, b, since) = (cx.r, cx.r.center(), cx.base, cx.since);
    let (eye, tilt, near) = (r.width() * 0.9, 1.0_f32, r.height() * 0.28);
    let roll = ease(since / 0.5);
    for d in (-2..=4_isize).rev() {
        let Some(line) = cx.line(d) else { continue };
        let u0 = (d as f32 + 1.0 - roll) * b * 2.6;
        for (j, w) in flow(cx.p, cx.style.face, line, r.width() * 0.84, b * 0.8, Pos2::ZERO).into_iter().enumerate() {
            let colour = match d {
                0 if j == i => cx.main,
                0 if j < i => cx.high,
                0 => holo::a(cx.ink, 0.5),
                d if d < 0 => holo::a(cx.support, 0.5),
                d => holo::a(cx.ink, 0.6 - 0.09 * d as f32),
            };
            let (lift, k) = match words.get(j) {
                Some(t) if d == 0 => {
                    let up = ease((since - t.1) / 0.2) * (1.0 - ease((since - t.2) / 0.25));
                    (b * 0.3 * up, 1.0 + 0.15 * up)
                }
                _ => (0.0, 1.0),
            };
            let (x0, u) = (w.at.x, u0 - w.at.y);
            cx.put(w.galley, c, colour).glow(if d == 0 && j == i { 0.4 } else { 0.0 }).onto(move |v| {
                let u = u - v.y * k;
                seen(c, eye, [x0 + v.x * k, near - u * tilt.cos() - lift, u * tilt.sin()])
            });
        }
    }
}


/// The line's words riding a tilted ring round the middle, the ring turning to bring the word
/// being sung to the front.
fn orbit(cx: &mut Cx) {
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let (r, c, b) = (cx.r, cx.r.center(), cx.base);
    let (radius, tilt, eye) = (r.width() * 0.34, 0.42_f32, r.width() * 1.1);
    let step = TAU / words.len().max(7) as f32;
    let turned = i as f32 - 1.0 + ease(age / 0.45);
    // A point of the ring, `a` round from its front (which stands on the screen).
    let round = move |a: f32| {
        let [x, y, z] = pitch([radius * a.sin(), 0.0, -radius * a.cos()], -tilt);
        [x, y, z + radius * tilt.cos()]
    };
    let ring: Vec<Pos2> = (0..=96).filter_map(|n| seen(c, eye, round(n as f32 / 96.0 * TAU))).collect();
    cx.light.neon(&ring, true, 1.5, holo::lit(cx.deep, 0.7), 0.6);
    let mut order: Vec<(f32, usize)> = (0..words.len()).map(|j| ((j as f32 - turned) * step, j)).collect();
    order.sort_by(|x, y| x.0.cos().total_cmp(&y.0.cos()));
    for (a, j) in order {
        let p = round(a);
        let Some(spot) = seen(c, eye, p) else { continue };
        let near = eye / (eye + p[2]) * if j == i { 1.3 } else { 1.0 };
        let g = cx.fit(cx.style.face, words[j].0, b * 1.05, r.width() * 0.4);
        let colour = if j == i { cx.main } else if j < i { cx.support } else { cx.ink };
        if j == i {
            cx.shape(Shape::circle_filled(spot, b * 0.06, cx.high));
        }
        cx.put(g, spot - vec2(0.0, b * 0.5 * near), holo::a(colour, 0.2 + 0.8 * (0.5 + 0.5 * a.cos()))).scale(near, near).glow(if j == i { 0.5 } else { 0.0 });
    }
}


/// The line in tubes of light: each word's tube strikes up as it is sung, every third with a
/// flicker; the rest dark glass.
fn neon(cx: &mut Cx) {
    let words = cx.words();
    let (r, c) = (cx.r, cx.r.center());
    for (j, w) in flow(cx.p, cx.style.face, cx.line(0).unwrap_or(""), r.width() * 0.84, cx.base * 1.05, c).into_iter().enumerate() {
        let age = cx.since - words[j].1;
        // (One flicker at most a third of the words: never a strobe.)
        let flicker = j % 3 == 0 && (0.06..0.12).contains(&age);
        if age >= 0.0 && !flicker {
            cx.put(w.galley.clone(), w.at, cx.main).hollow().glow(0.9);
            cx.put(w.galley, w.at, holo::a(cx.main, 0.16));
        } else {
            cx.put(w.galley, w.at, holo::a(cx.deep, if age >= 0.0 { 0.55 } else { 0.4 })).hollow();
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// A line becomes code three ways, its words' symbols in front of them.
    #[test]
    fn a_line_becomes_code() {
        let text = |line: &str, n| code(line, n).into_iter().map(|t| t.0).collect::<String>();
        assert_eq!(text("We light the city", 0), "// we \u{2600} light the \u{2302} city ");
        assert_eq!(text("We light the city", 1), "we.\u{2600} light(the \u{2302} city);");
        assert_eq!(text("We light the city", 2), "we.\u{2600} light.the.\u{2302} city;");
        assert_eq!(text("Hey!", 1), "hey();");
        assert_eq!((icon("Tonight!"), icon("Lights,")), (None, Some("\u{2600}")));
    }
}
