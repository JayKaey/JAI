//! The party lyrics' looks (`party_lyrics::Motion`): how the line being sung moves, one look a
//! song, each one idea made as Apple makes its own. Each draws into `Cx`: words (`Cx::put`), the
//! shapes about them (`Cx::shape`) and light (`Cx::light`), timed by `Cx::words`, `Cx::hero` and
//! `Cx::sung`; lines are set by `Cx::block`, and `column` is Apple's own column of lines.

use super::{dots, go, pitch, rnd, seen, smooth, spring, yaw, Block, Cx, Draw, Letter, Move, Text};
use crate::holo::{self, party_face, Face};
use crate::party_lyrics::{self, Motion};
use eframe::egui::{emath::Rot2, epaint::Mesh, pos2, vec2, Color32, Pos2, Rect, Shape, Stroke, Vec2};
use std::cmp::Ordering;
use std::f32::consts::{PI, TAU};

/// The line being sung, in the song's look.
pub(super) fn sing(cx: &mut Cx) {
    if cx.words().is_empty() {
        // (A pause written into the song: Apple's three dots, lighting towards the next line.)
        let wait = cx.lines.get(cx.index + 1).map_or(cx.length, |next| next.0 - cx.lines[cx.index].0);
        let progress = (cx.age() / wait.max(0.5)).clamp(0.0, 1.0);
        let at = pos2(cx.r.left() + cx.r.width() * 0.08, cx.r.top() + cx.r.height() * 0.42);
        dots(cx, at, progress);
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
        Motion::Block => solid(cx),
        Motion::Flip => flip(cx),
        Motion::Drum => drum(cx),
        Motion::Fly => fly(cx),
        Motion::Floor => floor(cx),
        Motion::Orbit => orbit(cx),
        Motion::Neon => neon(cx),
    }
}

// ------------------------------------------------------------------------------- the column ----

/// How a column of lines is drawn (`column`).
struct Column {
    left: f32,
    width: f32,
    /// Where the top of the line being sung stands.
    anchor: f32,
    size: f32,
    face: Face,
    centred: bool,
    /// The words' colour, and how strongly the lines about the sung one show.
    ink: Color32,
    others: f32,
    /// Whether those lines are out of focus (not on paper).
    blur: bool,
}

/// Apple's lyrics: the lines in a column, the one being sung at `anchor`, those before above it
/// and those to come below, smaller, dimmer and softer the further they are. As a line begins
/// the column glides up on a spring, each line a moment after the one above it (a wave through
/// it), and the line fills word by word. Returns where each line stands (lines from the sung one,
/// top left, scale, its block) for a look to draw about.
fn column(cx: &mut Cx, col: &Column) -> Vec<(isize, Pos2, f32, Block)> {
    let gap = col.size * 0.5;
    let blocks: Vec<(isize, Block)> = (-3..=4).filter_map(|d| cx.line(d).map(|line| (d, cx.block(col.face, line, col.size, col.width, 3, col.centred)))).collect();
    let heights: Vec<(isize, f32)> = blocks.iter().map(|(d, b)| (*d, b.size.y.max(col.size * 0.7))).collect();
    let height = |d: isize| heights.iter().find(|(e, _)| *e == d).map_or(0.0, |(_, h)| *h);
    let step = if cx.line(-1).is_some() { height(-1) + gap } else { 0.0 };
    let (age, r) = (cx.age(), cx.r);
    let mut placed = Vec::new();
    for (d, block) in blocks {
        let top = if d >= 0 { (0..d).map(|e| height(e) + gap).sum::<f32>() } else { -(d..0).map(|e| height(e) + gap).sum::<f32>() };
        let g = go(age - 0.04 * (d + 1).max(0) as f32);
        let y = col.anchor + top + step * (1.0 - g);
        let near = d.unsigned_abs() as f32;
        let (scale, alpha, soft) = match d {
            0 => (0.94 + 0.06 * g, 1.0, col.size * 0.03 * (1.0 - g).max(0.0)),
            -1 => (1.0 - 0.06 * g, 1.0 - (1.0 - col.others) * g.min(1.0), col.size * 0.03 * g),
            _ => (0.94, col.others / (1.0 + 0.45 * (near - 1.0)), col.size * 0.03 * near),
        };
        // (Faded towards the screen's edges.)
        let fade = smooth((y - r.top()) / (r.height() * 0.1)) * smooth((r.bottom() - y - block.size.y * scale) / (r.height() * 0.1));
        let x = if col.centred { col.left + (col.width - block.size.x * scale) / 2.0 } else { col.left };
        let origin = pos2(x, y);
        let soft = if col.blur { soft } else { 0.0 };
        if fade > 0.0 {
            if d == 0 {
                sing_words(cx, &block, origin, scale, fade, col.ink, soft);
            } else {
                for w in &block.words {
                    let piece = cx.put(w.text.clone(), origin + w.at * scale, holo::a(col.ink, alpha * fade));
                    piece.scale(scale, scale);
                    if soft > 0.5 {
                        piece.soft(soft);
                    }
                }
            }
        }
        placed.push((d, origin, scale, block));
    }
    placed
}

/// The line being sung, from its `block` set at `origin` (`scale` about it): sung words in
/// `ink`, the one being sung filling from the left with a soft edge, the rest waiting faintly;
/// a word held long glows and lifts a little, as Apple's do.
fn sing_words(cx: &mut Cx, block: &Block, origin: Pos2, scale: f32, alpha: f32, ink: Color32, soft: f32) {
    let glow = holo::mix(ink, cx.main, 0.4);
    let (length, kick, since) = (cx.length, cx.s.kick, cx.since);
    for w in &block.words {
        let (from, to) = (w.from * length, w.to * length);
        let k = cx.sung(from, to);
        let held = if to - from > 1.0 { smooth((since - from - 0.35) / 0.8) * (1.0 - smooth((since - to) / 0.5)) } else { 0.0 };
        let grow = scale * (1.0 + 0.035 * held);
        let at = origin + w.at * scale - vec2(0.0, w.text.height() * 0.05 * held * scale);
        let piece = cx.put(w.text.clone(), at, holo::a(ink, 0.34 * alpha));
        piece.scale(grow, grow).fill(k, holo::a(ink, alpha));
        if held > 0.0 || (k > 0.0 && k < 1.0) {
            piece.glow_in(glow, 0.7 * held + 0.3 * kick * k);
        }
        if soft > 0.5 {
            piece.soft(soft);
        }
    }
}

/// Words of their own sizes flowed into rows no wider than `width`, left to right, each row as
/// tall as its tallest word and the words standing on its foot: each word's middle from the top
/// left, and the height of them all.
fn rows(texts: &[Text], width: f32, gap: f32) -> (Vec<Vec2>, f32) {
    let (mut row_of, mut xs, mut x, mut row) = (Vec::new(), Vec::new(), 0.0, 0);
    for t in texts {
        if x > 0.0 && x + t.width() > width {
            row += 1;
            x = 0.0;
        }
        row_of.push(row);
        xs.push(x + t.width() / 2.0);
        x += t.width() + gap;
    }
    let tall: Vec<f32> = (0..=row).map(|k| texts.iter().zip(&row_of).filter(|(_, r)| **r == k).map(|(t, _)| t.height()).fold(0.0, f32::max)).collect();
    let tops: Vec<f32> = tall
        .iter()
        .scan(0.0, |y, h| {
            let top = *y;
            *y += h * 0.98;
            Some(top)
        })
        .collect();
    let at = texts.iter().enumerate().map(|(k, t)| vec2(xs[k], tops[row_of[k]] + tall[row_of[k]] - t.height() / 2.0)).collect();
    (at, tall.iter().sum::<f32>() * 0.98)
}

// ---------------------------------------------------------------------------------- the looks ----

/// Apple's own lyrics: a column at the left, the sung line large and filling word by word, the
/// lines before and after it dimmer and out of focus, the whole gliding up as a line begins.
fn sweep(cx: &mut Cx) {
    let r = cx.r;
    let col = Column { left: r.left() + r.width() * 0.08, width: r.width() * 0.7, anchor: r.top() + r.height() * 0.38, size: cx.base, face: cx.style.face, centred: false, ink: cx.ink, others: 0.34, blur: true };
    column(cx, &col);
}

/// The iPhone's picker wheel: the words of this line and those about it on a turning drum, the
/// one being sung in the band across the middle; it clicks on to each word on a spring.
fn ship(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center();
    let size = cx.base * 1.2;
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let before = cx.line(-1).map(party_lyrics::words_of).unwrap_or_default();
    let after = cx.line(1).map(party_lyrics::words_of).unwrap_or_default();
    let all: Vec<&str> = before.iter().map(|w| w.0).chain(words.iter().map(|w| w.0)).chain(after.iter().map(|w| w.0)).collect();
    let now = before.len() + i;
    let rolled = now as f32 - 1.0 + spring(age, 0.42, 0.8);
    let (step, radius, eye) = (0.34, size * 2.7, r.height() * 1.8);
    let band = Rect::from_center_size(c, vec2(r.width() * 0.8, size * 1.45));
    cx.shape(Shape::rect_filled(band, size * 0.32, holo::a(ink, 0.07 + 0.03 * cx.s.kick)));
    let fill = cx.sung(words[i].1, words[i].2);
    for (k, word) in all.iter().enumerate() {
        let angle = (rolled - k as f32) * step;
        if angle.abs() > 1.4 {
            continue;
        }
        let t = cx.fit(face, word, size, r.width() * 0.76);
        let colour = holo::a(ink, if k == now { 0.38 } else { 0.55 * angle.cos().powi(3) });
        let piece = cx.put(t, c, colour);
        piece.onto(move |v| {
            let [x, y, z] = pitch([v.x, v.y, -radius], angle);
            seen(c, eye, [x, y, z + radius])
        });
        if k == now {
            piece.fill(fill, ink);
        }
    }
}

/// The words pile up as they are sung, the newest largest at the bottom, those before shrinking
/// upwards; each new word rises in, the pile springing up to make room. Through a lens and
/// leaning, for `FisheyeVisual`.
fn visual(cx: &mut Cx, lens: bool) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let g = go(age);
    let big = cx.base * 1.9;
    let left = r.left() + r.width() * if lens { 0.26 } else { 0.1 };
    let bottom = r.top() + r.height() * 0.66;
    let first = cx.out.len();
    for k in (0..=i).rev() {
        let rank = if k == i { 0.0 } else { (i - k) as f32 - (1.0 - g) };
        if rank > 6.0 {
            break;
        }
        let scale = 0.6f32.powf(rank);
        let below = big * 1.05 * (1.0 - scale) / 0.4;
        let t = cx.fit(face, words[k].0, big, r.width() * 0.8);
        let (w, h) = (t.width() * scale, t.height() * scale);
        let enter = if k == i { g.clamp(0.0, 1.0) } else { 1.0 };
        let alpha = (0.22 + 0.78 * 0.5f32.powf(rank)) * smooth(6.0 - rank) * enter;
        let at = pos2(left + w / 2.0, bottom - below - h / 2.0 + (1.0 - enter) * big * 0.3);
        let fill = if k == i { cx.sung(words[k].1, words[k].2) } else { 1.0 };
        let piece = cx.put(t, at, holo::a(ink, 0.34 * alpha));
        piece.scale(scale, scale * (1.0 + 0.2 * (1.0 - enter))).fill(fill, holo::a(ink, alpha));
        if enter < 0.98 {
            piece.soft(big * 0.05 * (1.0 - enter));
        }
    }
    if lens {
        let (c, radius) = (r.center(), r.size().length() * 0.55);
        for d in &mut cx.out[first..] {
            if let Draw::Word(piece) = d {
                piece.turn(-0.1).bulge(c, radius, 0.4, 0.12);
            }
        }
    }
}

/// The word being sung in the middle; those sung before it drift out into the dark around it,
/// further back and softer (out of focus) the longer ago they were sung.
fn scatter(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center();
    let size = cx.base * 1.5;
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let reach = r.width().min(r.height());
    let seed = cx.index as u32 * 31;
    let before = cx.line(-1).map(party_lyrics::words_of).unwrap_or_default();
    let mut gone: Vec<(&str, f32, u32)> = before.iter().rev().take(5).enumerate().map(|(j, w)| (w.0, cx.age() + 0.5 + 0.35 * j as f32, seed.wrapping_sub(j as u32 + 1))).collect();
    gone.extend((0..i).map(|k| (words[k].0, cx.since - words[k].2, seed + 1000 + k as u32)));
    for (word, ago, n) in gone {
        // (Off quickly and far, so a word gone never stands on the one being sung.)
        let launch = spring(ago, 0.45, 0.9);
        let z = launch * (1.0 + 1.4 * rnd(n, 2)) + 0.06 * ago;
        let depth = 1.0 / (1.0 + z);
        let alpha = 0.45 * depth * (1.0 - smooth((ago - 2.5) / 2.0));
        if ago < 0.0 || alpha <= 0.01 {
            continue;
        }
        let at = c + Vec2::angled(rnd(n, 1) * TAU) * reach * (0.3 + 0.22 * rnd(n, 3)) * launch * vec2(1.5, 1.0);
        let t = cx.t(word, size);
        cx.put(t, at, holo::a(ink, alpha)).scale(depth, depth).soft(size * 0.07 * z);
    }
    let enter = go(age + 0.12);
    let t = cx.fit(face, words[i].0, size, r.width() * 0.8);
    let fill = cx.sung(words[i].1, words[i].2);
    let s = 0.75 + 0.25 * enter;
    let piece = cx.put(t, c, holo::a(ink, 0.36 * enter.min(1.0)));
    piece.scale(s, s).fill(fill, holo::a(ink, enter.min(1.0)));
    if enter < 0.98 {
        piece.soft(size * 0.06 * (1.0 - enter));
    }
}

/// A column of small words that swell under the singing, as the Dock swells under the pointer:
/// the word being sung largest, its neighbours half way, the column making room for them.
fn reel(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let small = cx.base * 0.58;
    let cursor = i as f32 - 1.0 + go(age);
    let swell: Vec<f32> = (0..words.len()).map(|k| 1.0 + 1.8 * (-((k as f32 - cursor) / 1.05).powi(2)).exp()).collect();
    let (mut centres, mut y) = (Vec::with_capacity(words.len()), 0.0);
    for s in &swell {
        let h = small * 1.12 * s;
        centres.push(y + h / 2.0);
        y += h;
    }
    let at = |x: f32| {
        let k = x.clamp(0.0, (centres.len() - 1) as f32);
        let (a, f) = (k.floor() as usize, k.fract());
        centres[a] + (centres[(a + 1).min(centres.len() - 1)] - centres[a]) * f
    };
    let shift = r.top() + r.height() * 0.45 - at(cursor);
    let left = r.left() + r.width() * 0.12;
    let fill = cx.sung(words[i].1, words[i].2);
    for (k, w) in words.iter().enumerate() {
        let y = centres[k] + shift;
        if y < r.top() - small * 3.0 || y > r.bottom() + small * 3.0 {
            continue;
        }
        let t = cx.fit(face, w.0, small, r.width() * 0.3);
        let s = swell[k];
        let colour = holo::a(ink, if k < i { 0.62 } else if k == i { 0.34 } else { 0.28 });
        let wide = t.width() * s;
        let piece = cx.put(t, pos2(left + wide / 2.0, y), colour);
        piece.scale(s, s);
        if k == i {
            piece.fill(fill, ink);
        }
    }
}

/// A giant crop of the word being sung drifts across the back in the song's colour, crossing to
/// the next as it comes; the line is set over it in a clean block, filling.
fn mosaic(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center();
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    for (k, alpha) in [(i.checked_sub(1), 1.0 - go(age)), (Some(i), go(age + 0.1))] {
        let Some(k) = k else { continue };
        if alpha <= 0.01 {
            continue;
        }
        let giant = cx.tf(party_face::BLACK, &words[k].0.to_uppercase(), r.height() * 1.05);
        let drift = (cx.since - words[k].1) * r.width() * 0.035;
        cx.put(giant, pos2(c.x + r.width() * 0.12 - drift, c.y + r.height() * 0.04), holo::a(main, 0.17 * alpha.min(1.0)));
    }
    let block = cx.block(face, cx.line(0).unwrap_or(""), cx.base * 1.05, r.width() * 0.74, 3, true);
    let enter = go(cx.age());
    let origin = c - block.size / 2.0 + vec2(0.0, (1.0 - enter) * cx.base * 0.25);
    sing_words(cx, &block, origin, 1.0, enter.clamp(0.0, 1.0), ink, 0.0);
}

/// Tall condensed capitals leaning forward, laid back into the screen like a title on a road;
/// their letters rise one by one into place as the line comes, then fill as it is sung.
fn slant(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center();
    let line = cx.line(0).unwrap_or("").to_uppercase();
    let block = cx.block(face, &line, cx.base * 1.55, r.width() * 0.72, 3, true);
    let origin = c - block.size / 2.0;
    let (eye, age, length) = (r.height() * 1.5, cx.age(), cx.length);
    let mut letters = 0;
    for w in &block.words {
        let centre = origin + w.at;
        let rel = centre - c;
        let fill = cx.sung(w.from * length, w.to * length);
        let first = letters;
        letters += w.text.set.word.chars().count();
        let rise = w.text.size * 0.7;
        let piece = cx.put(w.text.clone(), centre, holo::a(ink, 0.34));
        piece
            .fill(fill, ink)
            .zoom(1.1)
            .each(move |l: Letter| {
                let t = age - 0.02 * (first + l.i) as f32;
                (t > 0.0).then(|| Move { by: vec2(0.0, (1.0 - spring(t, 0.45, 0.75)) * rise), alpha: smooth(t / 0.15), ..Move::STILL })
            })
            .onto(move |v| {
                let p = rel + v;
                seen(c, eye, pitch([p.x - p.y * 0.21, p.y, 0.0], 0.42))
            });
    }
}

/// The word in a black capsule, as the island at the top of a phone holds what is happening: it
/// stretches to each new word on a lively spring, the word coming in soft and settling sharp,
/// the song's colour glowing about it; the line so far beneath.
fn elastic(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center() - vec2(0.0, r.height() * 0.05);
    let size = cx.base * 1.1;
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let t = cx.fit(face, words[i].0, size, r.width() * 0.7);
    let before = if i > 0 { cx.fit(face, words[i - 1].0, size, r.width() * 0.7).width() } else { size };
    let g = spring(age + 0.05, 0.45, 0.52);
    let height = size * 1.6 * (1.0 - 0.06 * (g - 1.0).clamp(-0.5, 0.5));
    let island = Rect::from_center_size(c, vec2(before + (t.width() - before) * g + size * 1.1, height));
    let kick = cx.s.kick;
    for k in 1..=4 {
        let e = island.expand(size * 0.1 * k as f32);
        cx.shape(Shape::rect_filled(e, e.height() / 2.0, holo::lit(main, (0.05 + 0.06 * kick) / k as f32)));
    }
    cx.shape(Shape::rect_filled(island, height / 2.0, Color32::BLACK));
    cx.shape(Shape::rect_stroke(island, height / 2.0, holo::stroke(1.0, holo::a(ink, 0.16))));
    let enter = smooth((age + 0.05) / 0.25);
    let fill = cx.sung(words[i].1, words[i].2);
    let s = 0.92 + 0.08 * g.min(1.0);
    let piece = cx.put(t, c, holo::a(ink, 0.36 * enter));
    piece.fill(fill, holo::a(ink, enter)).scale(s, s);
    if enter < 1.0 {
        piece.soft(size * 0.06 * (1.0 - enter));
    }
    let so_far = words[..i].iter().map(|w| w.0).collect::<Vec<_>>().join(" ");
    if !so_far.is_empty() {
        let block = cx.block(party_face::MEDIUM, &so_far, cx.base * 0.42, r.width() * 0.66, 2, true);
        let origin = pos2(c.x - block.size.x / 2.0, island.bottom() + size * 0.55);
        for w in &block.words {
            cx.put(w.text.clone(), origin + w.at, holo::a(ink, 0.5));
        }
    }
}

/// A poster set word by word: each word lands in its place at its own size (short words largest),
/// heavy, on a quick spring, the screen giving a little under it, its letters popping in.
fn stomp(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let width = r.width() * 0.82;
    let scale_of = |w: &str| match w.chars().count() {
        0..=3 => 2.1,
        4..=5 => 1.65,
        _ => 1.3,
    };
    let mut texts: Vec<Text> = words.iter().map(|w| cx.fit(face, &w.0.to_uppercase(), cx.base * scale_of(w.0), width)).collect();
    let mut gap = cx.base * 0.3;
    let (mut at, mut height) = rows(&texts, width, gap);
    // (Too tall for the screen: all of it a size smaller.)
    if height > r.height() * 0.84 {
        let k = r.height() * 0.84 / height;
        texts = texts.iter().map(|t| t.sized(cx.p, t.size * k)).collect();
        gap *= k;
        (at, height) = rows(&texts, width, gap);
    }
    let origin = pos2(r.left() + r.width() * 0.09, r.center().y - height / 2.0);
    let land = cx.since - words[i].1;
    let shake = if land >= 0.0 { (-land * 16.0).exp() * (land * 70.0).sin() * cx.base * 0.025 } else { 0.0 };
    for k in 0..=i {
        let t = cx.since - words[k].1 + 0.04;
        if t < 0.0 {
            continue;
        }
        let s = 1.0 + 0.4 * (1.0 - spring(t, 0.3, 0.62));
        let fill = cx.sung(words[k].1, words[k].2);
        let strength = if k == i { 1.0 } else { 0.62 };
        let piece = cx.put(texts[k].clone(), origin + at[k] + vec2(shake, shake * 0.6), holo::a(ink, 0.34 * strength));
        piece.scale(s, s).fill(fill, holo::a(ink, strength)).each(move |l: Letter| {
            let u = t - 0.018 * l.i as f32;
            (u > 0.0).then(|| Move { size: 0.55 + 0.45 * spring(u, 0.25, 0.6), alpha: smooth(u / 0.1), ..Move::STILL })
        });
    }
}

/// The line on a travelling wave that runs through it, growing with the music, each letter bent
/// with it and the words stretched tall; the word being sung lies still and a little larger.
fn warp(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center();
    let block = cx.block(face, cx.line(0).unwrap_or(""), cx.base * 1.15, r.width() * 0.78, 3, true);
    let origin = c - block.size / 2.0;
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let length = cx.length;
    let amp = cx.base * (0.22 + 0.3 * cx.s.level + 0.45 * cx.s.kick + 0.8 * (1.0 - go(cx.age())).max(0.0));
    let (phase, wave, reach) = (cx.s.now * 2.2, TAU / (r.width() * 0.42), cx.base * 2.2);
    let calm_at = origin + block.words[i].at;
    for (k, w) in block.words.iter().enumerate() {
        let centre = origin + w.at;
        let fill = cx.sung(w.from * length, w.to * length);
        let calm = 1.0 - (-((centre - calm_at).length() / reach).powi(2)).exp();
        let grow = if k == i { 1.08 } else { 1.0 };
        let piece = cx.put(w.text.clone(), centre, holo::a(ink, 0.34));
        piece.fill(fill, ink).zoom(grow * (1.0 + 0.3 * calm)).onto(move |v| {
            let p = centre + vec2(v.x, v.y * (1.0 + 0.3 * calm)) * grow;
            Some(p + vec2(0.0, amp * calm * (p.x * wave - phase).sin()))
        });
    }
}

/// A heavy word whose letters drop in turning and bounce to rest; the word before is thrown back
/// into the dark as it comes; every kick sends a ring of light out from the word.
fn recoil(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center();
    let size = cx.base * 1.75;
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let g = go(age);
    let before = if i > 0 { Some(words[i - 1].0) } else { cx.line(-1).and_then(|l| l.split_whitespace().last()) };
    if let Some(word) = before.filter(|_| age < 0.9) {
        let t = cx.fit(face, word, size, r.width() * 0.86);
        // (It sinks away as the new one drops in from above, and is gone before they meet.)
        let s = 1.0 - 0.5 * g.min(1.0);
        cx.put(t, c + vec2(0.0, size * 1.2 * g), holo::a(ink, 0.45 * (1.0 - 2.2 * g).clamp(0.0, 1.0))).scale(s, s).soft(size * 0.08 * g.min(1.0));
    }
    let t = cx.fit(face, words[i].0, size, r.width() * 0.86);
    let fill = cx.sung(words[i].1, words[i].2);
    let drop = size * 0.9;
    cx.put(t, c, holo::a(ink, 0.36)).fill(fill, ink).each(move |l: Letter| {
        let t = age + 0.1 - 0.035 * l.i as f32;
        (t > 0.0).then(|| {
            let g = spring(t, 0.4, 0.45);
            Move { by: vec2(0.0, -(1.0 - g) * drop), turn: (1.0 - g) * 0.45 * l.mid.x.signum(), size: 1.0, alpha: smooth(t / 0.1) }
        })
    });
    let kick = cx.s.kick;
    if kick > 0.05 {
        cx.light.ring(c, size * (0.8 + 1.5 * (1.0 - kick)), 1.2 + 2.0 * kick, holo::lit(main, 0.55 * kick));
    }
}

/// A row a word, every row stretched to one width, light and heavy in turn, as a magazine sets a
/// cover line; the rows scroll up as the words are sung.
fn flex(cx: &mut Cx) {
    let (r, ink) = (cx.r, cx.ink);
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let width = (r.width() * 0.6).min(r.height() * 1.2);
    let left = r.center().x - width / 2.0;
    let (mut set, mut y) = (Vec::new(), 0.0);
    for (k, w) in words.iter().enumerate() {
        let face = if k % 2 == 0 { party_face::MEDIUM } else { party_face::BLACK };
        let t = cx.tf(face, &w.0.to_uppercase(), cx.base);
        let scale = (width / t.width()).min(r.height() * 0.24 / t.height());
        let h = t.height() * scale * 0.9;
        set.push((t, scale, y + h / 2.0));
        y += h;
    }
    let focus = match i {
        0 => set[0].2,
        _ => set[i - 1].2 + (set[i].2 - set[i - 1].2) * go(age),
    };
    let shift = r.center().y - focus;
    let fill = cx.sung(words[i].1, words[i].2);
    for (k, (t, scale, y)) in set.into_iter().enumerate() {
        let y = y + shift;
        // (Faded towards the screen's edges, never cut by them.)
        let fade = smooth((y - r.top()) / (r.height() * 0.2)) * smooth((r.bottom() - y) / (r.height() * 0.25));
        if fade <= 0.0 {
            continue;
        }
        let wide = t.width() * scale;
        let piece = cx.put(t, pos2(left + wide / 2.0, y), holo::a(ink, fade * if k < i { 0.62 } else if k == i { 0.34 } else { 0.22 }));
        piece.scale(scale, scale);
        if k == i {
            piece.fill(fill, ink);
        }
    }
}

/// The word being sung swelling under a lens in the middle; the words to come wait bent round
/// the top of its rim, and each slides in off the rim as it is sung.
fn fisheye(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center();
    let radius = r.width().min(r.height()) * 0.34;
    let rim = radius * 1.12;
    cx.shape(Shape::circle_filled(c, radius, holo::a(Color32::WHITE, 0.035)));
    cx.light.ring(c, radius, 1.2, holo::lit(ink, 0.3 + 0.25 * cx.s.kick));
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let g = go(age).min(1.0);
    let small = cx.base * 0.5;
    let mut a = -PI * 0.5 + (1.0 - g).max(0.0) * (cx.t(words[i].0, small).width() + small * 0.4) / rim;
    for word in words.iter().skip(i + 1) {
        let t = cx.t(word.0, small);
        let span = (t.width() + small * 0.4) / rim;
        let mid = a + span / 2.0;
        a += span;
        if mid > 0.2 {
            break;
        }
        cx.put(t, c, holo::a(ink, 0.42 * smooth((0.2 - mid) / 0.4))).onto(move |v| Some(c + Vec2::angled(mid + v.x / rim) * (rim - v.y)));
    }
    let t = cx.fit(face, words[i].0, cx.base * 1.45, radius * 1.7);
    let from = c + Vec2::angled(-PI * 0.5) * rim;
    let s = 0.36 + 0.64 * g;
    let fill = cx.sung(words[i].1, words[i].2);
    cx.put(t, from + (c - from) * g, holo::a(ink, 0.38)).fill(fill, ink).scale(s, s).bulge(c, radius, 0.3 * g, 0.0);
}

/// A light first word and heavy ones under it, down the left of the screen; the view glides
/// down to each word as it is sung, and a fine rule beside them fills with the line.
fn glide(cx: &mut Cx) {
    let (r, ink, main) = (cx.r, cx.ink, cx.main);
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let left = r.left() + r.width() * 0.13;
    let (mut set, mut y) = (Vec::new(), 0.0);
    for (k, w) in words.iter().enumerate() {
        let (face, size) = if k == 0 { (party_face::MEDIUM, cx.base * 0.95) } else { (party_face::BLACK, cx.base * 1.45) };
        let t = cx.fit(face, w.0, size, r.width() * 0.76);
        let h = t.height() * 0.96;
        set.push((t, y + h / 2.0));
        y += h;
    }
    let focus = match i {
        0 => set[0].1,
        _ => set[i - 1].1 + (set[i].1 - set[i - 1].1) * go(age),
    };
    let shift = r.top() + r.height() * 0.46 - focus;
    let (top, bottom) = (shift, y + shift);
    let x = left - cx.base * 0.45;
    let sung = (cx.since / cx.length).clamp(0.0, 1.0);
    cx.light.seg(pos2(x, top), pos2(x, bottom), 1.0, holo::lit(ink, 0.14));
    cx.light.seg(pos2(x, top), pos2(x, top + (bottom - top) * sung), 2.0, holo::lit(main, 0.85));
    let (fill, blur) = (cx.sung(words[i].1, words[i].2), cx.base * 0.02);
    for (k, (t, y)) in set.into_iter().enumerate() {
        let y = y + shift;
        // (Faded towards the screen's edges, and clear of the music's bars at its foot.)
        let fade = smooth((y - r.top()) / (r.height() * 0.16)) * smooth((r.bottom() - r.height() * 0.14 - y) / (r.height() * 0.14));
        if fade <= 0.0 {
            continue;
        }
        let wide = t.width();
        let piece = cx.put(t, pos2(left + wide / 2.0, y), holo::a(ink, fade * if k < i { 0.8 } else if k == i { 0.34 } else { 0.2 }));
        if k == i {
            piece.fill(fill, holo::a(ink, fade));
        }
        if k > i + 1 {
            piece.soft(blur * (k - i) as f32);
        }
    }
}

/// The word in the middle of a ring that fills with the line, as an activity ring fills with the
/// day; the words sung before ride round outside it, fading as they go.
fn iris(cx: &mut Cx) {
    let (r, ink, main, deep, face) = (cx.r, cx.ink, cx.main, cx.deep, cx.style.face);
    let c = r.center();
    let radius = r.width().min(r.height()) * 0.33;
    let band = radius * 0.12;
    let sung = (cx.since / cx.length).clamp(0.0, 1.0) * go(cx.age()).min(1.0);
    cx.light.arc(c, radius, 0.0, TAU, band, holo::lit(main, 0.1));
    if sung > 0.002 {
        let end = -PI / 2.0 + TAU * sung;
        cx.light.arc(c, radius, -PI / 2.0, end, band, holo::lit(holo::mix(deep, main, 0.4 + 0.6 * sung), 0.95));
        cx.light.spark(holo::polar(c, radius, -PI / 2.0), band * 0.5, holo::lit(main, 0.9));
        cx.light.spark(holo::polar(c, radius, end), band * 0.75, holo::lit(main, 0.9 + 0.1 * cx.s.kick));
    }
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let small = cx.base * 0.44;
    let out = radius + band * 1.4 + small * 0.6;
    let mut a = -PI / 2.0 - 0.1 - 0.03 * cx.since;
    for (k, word) in words.iter().enumerate().take(i).rev() {
        let t = cx.t(word.0, small);
        let span = (t.width() + small * 0.4) / out;
        let mid = a - span / 2.0;
        a -= span;
        let fade = 0.5 * (1.0 - smooth((cx.since - words[k].2) / 6.0));
        cx.put(t, c, holo::a(ink, fade)).onto(move |v| Some(c + Vec2::angled(mid + v.x / out) * (out - v.y)));
    }
    let t = cx.fit(face, words[i].0, cx.base * 1.3, radius * 1.55);
    let enter = go(age + 0.1);
    let s = 0.85 + 0.15 * enter;
    let fill = cx.sung(words[i].1, words[i].2);
    cx.put(t, c, holo::a(ink, 0.36 * enter.min(1.0))).scale(s, s).fill(fill, holo::a(ink, enter.min(1.0)));
}

/// The lines as a page, and a camera on it: the view glides to each word as it is sung, close
/// in, the words about it falling out of focus the further they are.
fn follow_focus(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center();
    let size = cx.base * 0.82;
    let width = r.width() * 0.64;
    let gap = size * 0.4;
    let (mut page, mut y) = (Vec::new(), 0.0);
    for d in -2..=3 {
        if let Some(line) = cx.line(d) {
            let block = cx.block(face, line, size, width, 3, false);
            let h = block.size.y.max(size * 0.7);
            page.push((d, y, block));
            y += h + gap;
        }
    }
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let Some((_, top, current)) = page.iter().find(|(d, ..)| *d == 0) else { return };
    let spot = |k: usize| vec2(current.words[k].at.x, top + current.words[k].at.y);
    let before = match i {
        0 => page.iter().find(|(d, ..)| *d == -1).and_then(|(_, top, b)| b.words.last().map(|w| vec2(w.at.x, top + w.at.y))).unwrap_or(spot(0)),
        _ => spot(i - 1),
    };
    let focus = before + (spot(i) - before) * go(age);
    // (The camera leans towards the word, not onto it: the page stays where the eye can follow.)
    let aim = focus * 0.55 + vec2(width / 2.0, y / 2.0) * 0.45;
    let zoom = 1.2;
    let length = cx.length;
    let mut shown = Vec::new();
    for (d, top, block) in &page {
        for (k, w) in block.words.iter().enumerate() {
            let p = vec2(w.at.x, top + w.at.y);
            let away = ((p - focus).length() / (size * 5.0)).min(2.0);
            let (alpha, fill) = match d.cmp(&0) {
                Ordering::Less => (0.4, None),
                Ordering::Equal => (if k < i { 1.0 } else { 0.36 }, (k == i).then(|| cx.sung(w.from * length, w.to * length))),
                Ordering::Greater => (0.3, None),
            };
            shown.push((w.text.clone(), c + (p - aim) * zoom, alpha, fill, away));
        }
    }
    let blur = size * 0.05;
    for (t, at, alpha, fill, away) in shown {
        let piece = cx.put(t, at, holo::a(ink, alpha));
        piece.scale(zoom, zoom);
        if let Some(k) = fill {
            piece.fill(k, ink);
        }
        if away > 0.35 {
            piece.soft(blur * away);
        }
    }
}

/// The line as a constellation: its words along a gentle arch, a star at each, joined by fine
/// lines drawn out as the words are sung, faint stars all about.
fn constellation(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let n = words.len();
    let size = cx.base * 0.78 * (9.0 / n as f32).min(1.0);
    let seed = cx.index as u32 * 17;
    let stars: Vec<Pos2> = (0..n)
        .map(|k| {
            let u = if n == 1 { 0.5 } else { k as f32 / (n - 1) as f32 };
            pos2(r.left() + r.width() * (0.14 + 0.72 * u), r.top() + r.height() * (0.58 - 0.2 * (PI * u).sin() + 0.06 * (rnd(seed + k as u32, 4) - 0.5)))
        })
        .collect();
    for j in 0..80 {
        let twinkle = 0.5 + 0.5 * (cx.s.now * (0.7 + rnd(j, 43)) + j as f32).sin();
        cx.light.spark(pos2(r.left() + rnd(j, 41) * r.width(), r.top() + rnd(j, 42) * r.height()), 0.8 + 1.4 * rnd(j, 44), holo::lit(ink, 0.08 + 0.17 * twinkle + 0.2 * cx.s.snap));
    }
    for k in 0..n.saturating_sub(1) {
        let drawn = go(cx.since - words[k + 1].1 + 0.25).clamp(0.0, 1.0);
        if drawn > 0.0 {
            let (a, b) = (stars[k], stars[k + 1]);
            cx.light.seg(a, a + (b - a) * drawn, 1.1, holo::lit(ink, 0.42));
        }
    }
    let kick = cx.s.kick;
    let fill = cx.sung(words[i].1, words[i].2);
    for (k, w) in words.iter().enumerate() {
        let lit = if k < i { 0.75 } else if k == i { 1.0 } else { 0.25 };
        let star = stars[k];
        let glint = if k == i { holo::mix(main, Color32::WHITE, 0.5) } else { ink };
        cx.light.spark(star, size * if k == i { 0.16 + 0.06 * kick } else { 0.09 }, holo::lit(glint, lit));
        let t = cx.tf(face, w.0, size);
        let side = if k % 2 == 0 { -1.0 } else { 1.0 };
        let at = star + vec2(0.0, side * (t.height() * 0.5 + size * 0.35));
        let piece = cx.put(t, at, holo::a(ink, if k == i { 0.36 } else { lit * 0.8 }));
        if k == i {
            piece.fill(fill, ink);
        }
    }
}

/// The word in a fine serif, ghosts of itself in the song's colour falling back into the dark
/// behind it, fainter and further each; the kick throws the echoes further.
fn echo(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center();
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let t = cx.fit(face, words[i].0, cx.base * 2.0, r.width() * 0.84);
    let g = go(age + 0.08).min(1.0);
    let spread = cx.base * (0.16 + 0.14 * cx.s.kick) * g;
    for k in (1..=4).rev() {
        let kf = k as f32;
        let s = 0.93f32.powf(kf);
        cx.put(t.clone(), c - vec2(0.0, spread * kf), holo::a(holo::mix(ink, main, (kf / 3.0).min(1.0)), 0.3 * 0.62f32.powf(kf) * g)).scale(s, s);
    }
    let fill = cx.sung(words[i].1, words[i].2);
    let s = 0.94 + 0.06 * g;
    cx.put(t, c, holo::a(ink, 0.36 * g.max(0.3))).fill(fill, ink).scale(s, s);
}

/// The word in the heaviest weight over layers of itself in the song's colours, stepping out as
/// the word lands, as Apple's coloured "hello" stood; the kick spreads them.
fn prism(cx: &mut Cx) {
    let (r, ink, main, deep) = (cx.r, cx.ink, cx.main, cx.deep);
    let c = r.center();
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let t = cx.fit(party_face::BLACK, words[i].0, cx.base * 1.9, r.width() * 0.8);
    let step = vec2(1.0, 1.0) * cx.base * (0.055 + 0.03 * cx.s.kick) * spring(age + 0.1, 0.55, 0.7);
    let enter = smooth((age + 0.1) / 0.2);
    let layers = [main, holo::mix(main, deep, 0.35), holo::mix(main, deep, 0.7), deep, holo::mix(deep, Color32::BLACK, 0.35)];
    for (k, colour) in layers.iter().enumerate().rev() {
        cx.put(t.clone(), c + step * (k + 1) as f32, holo::a(*colour, enter));
    }
    let fill = cx.sung(words[i].1, words[i].2);
    cx.put(t, c, holo::a(holo::mix(ink, deep, 0.55), enter)).fill(fill, holo::a(ink, enter));
}

/// The words in capitals on glass panels hung one under another, each folding down into view on
/// its hinge as it comes to be sung, lit along its top edge.
fn hinge(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center();
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let n = words.len();
    let size = cx.base * 0.95;
    let (width, h) = (r.width() * 0.56, size * 1.45);
    let visible = ((r.height() * 0.8) / h).floor().max(1.0) as usize;
    let first = (i + 1).saturating_sub(visible);
    let top = c.y - (n - first).min(visible) as f32 * h / 2.0;
    let (eye, left) = (r.height() * 1.6, c.x - width / 2.0);
    for k in first..n.min(first + visible) {
        let open = spring(cx.since - words[k].1 + 0.2, 0.5, 0.68);
        if open <= 0.0 {
            continue;
        }
        let hinge_y = top + (k - first) as f32 * h;
        let (sin, cos) = ((1.0 - open) * PI / 2.0).sin_cos();
        let corner = move |x: f32, down: f32| seen(c, eye, [x - c.x, hinge_y - c.y + down * cos, -down * sin]);
        let panel: Vec<Pos2> = [(left, 0.0), (left + width, 0.0), (left + width, h * 0.94), (left, h * 0.94)].iter().filter_map(|&(x, d)| corner(x, d)).collect();
        if panel.len() == 4 {
            cx.light.seg(panel[0], panel[1], 1.0, holo::lit(ink, 0.3 * open.min(1.0)));
            cx.shape(Shape::convex_polygon(panel, holo::a(ink, 0.05 + 0.05 * open.min(1.0)), Stroke::NONE));
        }
        let t = cx.fit(face, &words[k].0.to_uppercase(), size, width * 0.9);
        let fill = cx.sung(words[k].1, words[k].2);
        let mid = h * 0.47;
        let piece = cx.put(t, pos2(c.x, hinge_y + mid), holo::a(ink, if k < i { 0.7 } else if k == i { 0.36 } else { 0.4 }));
        if k == i {
            piece.fill(fill, ink);
        }
        piece.onto(move |v| corner(c.x + v.x, mid + v.y));
    }
}

/// The words round a great drum rolling about its level axis, in tall capitals; it rolls each
/// word down to the front, blurred as it turns, onto a band of the song's colour where the word
/// stands in black.
fn torque(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center();
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let size = cx.base * 1.9;
    let g = spring(age, 0.5, 0.72);
    let rolled = i as f32 - 1.0 + g;
    let speed = (spring(age + 0.016, 0.5, 0.72) - g) / 0.016;
    // (A word a step round the drum stands clear of the band and of the next.)
    let (step, radius, eye) = (0.95, size * 1.15, r.height() * 1.5);
    cx.shape(Shape::rect_filled(Rect::from_center_size(c, vec2(r.width(), size * 1.2)), 0.0, holo::a(main, 0.92)));
    let fill = cx.sung(words[i].1, words[i].2);
    for (k, w) in words.iter().enumerate() {
        let angle = (rolled - k as f32) * step;
        if angle.abs() > 1.45 {
            continue;
        }
        let t = cx.fit(face, &w.0.to_uppercase(), size, r.width() * 0.9);
        let on_band = angle.abs() < step * 0.5;
        let colour = if on_band { holo::a(Color32::BLACK, if k == i { 0.45 } else { 1.0 }) } else { holo::a(ink, 0.6 * angle.cos().powi(2)) };
        let piece = cx.put(t, c, colour);
        piece
            .onto(move |v| {
                let [x, y, z] = pitch([v.x, v.y, -radius], angle);
                seen(c, eye, [x, y, z + radius])
            })
            .smear(vec2(0.0, speed.abs() * size * 0.12));
        if on_band && k == i {
            piece.fill(fill, Color32::BLACK);
        }
    }
}

/// A road at night running to the horizon: the words come down it out of the distance, stop at
/// the front to be sung, and rush past; the marks down its middle run with the music.
fn rush(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center();
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let vanish = pos2(c.x, r.top() + r.height() * 0.38);
    let (eye, ground) = (r.height() * 0.85, r.height() * 0.42);
    let size = cx.base * 1.5;
    let speed = size * 7.0;
    let width = r.width() * 0.5;
    for side in [-1.0f32, 1.0] {
        if let (Some(a), Some(b)) = (seen(vanish, eye, [side * width, ground, eye * 30.0]), seen(vanish, eye, [side * width, ground, -eye * 0.5])) {
            cx.light.seg(a, b, 1.2, holo::lit(ink, 0.16));
        }
    }
    for j in 0..16 {
        let z = (j as f32 / 16.0 - cx.s.drift * 0.35).rem_euclid(1.0);
        let near = z * eye * 12.0 - eye * 0.4;
        if let (Some(a), Some(b)) = (seen(vanish, eye, [0.0, ground, near]), seen(vanish, eye, [0.0, ground, near + eye * 0.35])) {
            cx.light.seg(a, b, 2.0 * eye / (eye + near.max(0.0)), holo::lit(ink, 0.3 * (1.0 - z)));
        }
    }
    let (fill, since) = (cx.sung(words[i].1, words[i].2), cx.since);
    for (k, w) in words.iter().enumerate().rev() {
        let z = if since < w.1 && k != i {
            (w.1 - since) * speed
        } else if k >= i {
            0.0
        } else {
            -(since - w.2) * speed * 2.5
        };
        if z > eye * 25.0 || z < -eye * 0.85 {
            continue;
        }
        let lane = if k % 2 == 0 { -0.12 } else { 0.12 } * r.width() * smooth(z / (eye * 3.0));
        let t = cx.fit(face, &w.0.to_uppercase(), size, r.width() * 0.8);
        let lift = ground - t.height() * 0.62;
        let shown = (1.0 - smooth((z - eye * 12.0) / (eye * 10.0))) * (1.0 - smooth(-z / (eye * 0.6)));
        let piece = cx.put(t, vanish, holo::a(ink, if k == i { 0.38 } else { 0.62 } * shown));
        piece.zoom(eye / (eye + z)).onto(move |v| seen(vanish, eye, [lane + v.x, lift + v.y, z]));
        if k == i {
            piece.fill(fill, holo::a(ink, shown));
        }
        if z < 0.0 {
            piece.smear(vec2(0.0, -z * 0.15));
        }
    }
}

/// One huge word across the screen in tall capitals, its depth falling away behind it in the
/// song's colours as a film's title stands; the next word waits small in the corner.
fn broadside(cx: &mut Cx) {
    let (r, ink, main, deep, face) = (cx.r, cx.ink, cx.main, cx.deep, cx.style.face);
    let c = r.center() - vec2(0.0, r.height() * 0.04);
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let t = cx.fit(face, &words[i].0.to_uppercase(), r.height() * 0.4, r.width() * 0.86);
    let g = spring(age + 0.08, 0.5, 0.75);
    let enter = smooth((age + 0.08) / 0.18);
    let vanish = c + vec2(0.0, r.height() * 1.1);
    let layers = 14;
    for k in (1..=layers).rev() {
        let f = 1.0 - 0.009 * k as f32 * g.min(1.2);
        let depth = k as f32 / layers as f32;
        let shade = holo::mix(holo::mix(main, deep, depth), Color32::BLACK, 0.25 + 0.5 * depth);
        cx.put(t.clone(), vanish + (c - vanish) * f, holo::a(shade, enter)).scale(f, f);
    }
    let fill = cx.sung(words[i].1, words[i].2);
    let s = 1.06 - 0.06 * g.min(1.0);
    cx.put(t, c, holo::a(holo::mix(ink, deep, 0.5), enter)).fill(fill, holo::a(ink, enter)).scale(s, s);
    if let Some(next) = words.get(i + 1).map(|w| w.0).or_else(|| cx.line(1).and_then(|l| l.split_whitespace().next())) {
        let t = cx.fit(face, &next.to_uppercase(), cx.base * 0.45, r.width() * 0.3);
        let at = pos2(r.right() - r.width() * 0.08 - t.width() / 2.0, r.bottom() - r.height() * 0.1);
        cx.put(t, at, holo::a(ink, 0.45));
    }
}

/// Type on a page: the whole song set small at the right, rolling up as it goes; the line being
/// sung set large at the left, a box jumping to each word as it is sung, a cursor after it.
fn typeset(cx: &mut Cx) {
    let (r, ink, main, face, lines) = (cx.r, cx.ink, cx.main, cx.style.face, cx.lines);
    let small = cx.base * 0.3;
    let lh = small * 1.5;
    let top = r.center().y - (cx.index as f32 + (cx.since / cx.length).clamp(0.0, 1.0)) * lh;
    for (j, (_, line)) in lines.iter().enumerate() {
        let y = top + j as f32 * lh;
        if y < r.top() - lh || y > r.bottom() + lh || line.is_empty() {
            continue;
        }
        let t = cx.fit(face, line, small, r.width() * 0.36);
        let wide = t.width();
        cx.put(t, pos2(r.left() + r.width() * 0.58 + wide / 2.0, y), holo::a(ink, if j == cx.index { 0.6 } else { 0.2 }));
    }
    let size = cx.base * 0.92;
    let block = cx.block(face, cx.line(0).unwrap_or(""), size, r.width() * 0.44, 4, false);
    let origin = pos2(r.left() + r.width() * 0.07, r.center().y - block.size.y / 2.0);
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let rect_of = |k: usize| Rect::from_center_size(origin + block.words[k].at, vec2(block.words[k].text.width(), block.words[k].text.height()) + vec2(size * 0.3, size * 0.1));
    let (to, from) = (rect_of(i), rect_of(i.saturating_sub(1)));
    let g = spring(age, 0.35, 0.8);
    let lerp = |a: f32, b: f32| a + (b - a) * g;
    let mark = Rect::from_min_max(pos2(lerp(from.min.x, to.min.x), lerp(from.min.y, to.min.y)), pos2(lerp(from.max.x, to.max.x), lerp(from.max.y, to.max.y)));
    cx.shape(Shape::rect_filled(mark, size * 0.12, holo::a(main, 0.24)));
    cx.shape(Shape::rect_stroke(mark, size * 0.12, holo::stroke(1.0, holo::a(main, 0.6))));
    let length = cx.length;
    for (k, w) in block.words.iter().enumerate() {
        let fill = cx.sung(w.from * length, w.to * length);
        let piece = cx.put(w.text.clone(), origin + w.at, holo::a(ink, if k < i { 1.0 } else { 0.2 }));
        if k == i {
            piece.fill(fill, ink);
        }
    }
    let w = &block.words[i];
    let fill = cx.sung(w.from * length, w.to * length);
    let x = origin.x + w.at.x - w.text.width() / 2.0 + w.text.width() * fill;
    let blink = if (fill > 0.0 && fill < 1.0) || (cx.s.now * 2.0).fract() < 0.5 { 1.0 } else { 0.0 };
    cx.shape(Shape::rect_filled(Rect::from_center_size(pos2(x + size * 0.06, origin.y + w.at.y), vec2(size * 0.07, w.text.height() * 0.8)), 0.0, holo::a(main, blink)));
}

/// A board of paper: each word on a card of its own, pinned a little askew, in black type; the
/// word being sung lifts off the board, its shadow deepening.
fn clippings(cx: &mut Cx) {
    let r = cx.r;
    let (paper, card, type_) = (Color32::from_rgb(0xEC, 0xE8, 0xDF), Color32::from_rgb(0xFB, 0xFA, 0xF7), Color32::from_rgb(0x1C, 0x1C, 0x1E));
    cx.shape(Shape::rect_filled(r, 0.0, paper));
    let size = cx.base * 1.05;
    let block = cx.block(cx.style.face, cx.line(0).unwrap_or(""), size, r.width() * 0.7, 3, true);
    let spread = vec2(1.12, 1.25);
    let origin = r.center() - block.size * spread / 2.0;
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let (length, seed) = (cx.length, cx.index as u32 * 13);
    for (k, w) in block.words.iter().enumerate() {
        let arrive = spring(cx.since - w.from * length + 0.25, 0.45, 0.7);
        if arrive <= 0.0 {
            continue;
        }
        let at = origin + w.at * spread;
        let angle = (rnd(seed + k as u32, 7) - 0.5) * 0.09;
        let lift = if k == i { 1.0 } else { 0.0 };
        let half = vec2(w.text.width() + size * 0.36, w.text.height() * 0.95 + size * 0.1) / 2.0;
        let s = (0.9 + 0.1 * arrive) * (1.0 + 0.04 * lift);
        let turn = Rot2::from_angle(angle);
        let corners = |grow: f32, by: Vec2| [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)].map(|d| at + by + turn * (d * (half + Vec2::splat(grow)) * s)).to_vec();
        for (grow, drop, alpha) in [(size * 0.06, 0.05 + 0.08 * lift, 0.1), (size * 0.02, 0.02 + 0.03 * lift, 0.12)] {
            cx.shape(Shape::convex_polygon(corners(grow, vec2(0.0, size * drop)), Color32::from_black_alpha((alpha * 255.0 * arrive.min(1.0)) as u8), Stroke::NONE));
        }
        cx.shape(Shape::convex_polygon(corners(0.0, Vec2::ZERO), card, Stroke::NONE));
        let fill = cx.sung(w.from * length, w.to * length);
        let piece = cx.put(w.text.clone(), at, if k < i { type_ } else { holo::mix(type_, card, 0.55) });
        piece.turn(angle).scale(s, s);
        if k == i {
            piece.fill(fill, type_);
        }
    }
}

/// Black and white and nothing else: tall narrow serif capitals in the middle, and with each
/// line the ground turns over, white for one line and black for the next, wiping up from below.
fn silver_type(cx: &mut Cx) {
    let r = cx.r;
    let (white, black) = (Color32::from_rgb(0xF2, 0xF2, 0xF0), Color32::from_rgb(0x0E, 0x0E, 0x0E));
    let (ground, type_) = if cx.index % 2 == 0 { (white, black) } else { (black, white) };
    let g = spring(cx.age(), 0.55, 0.9).min(1.0);
    cx.shape(Shape::rect_filled(r, 0.0, type_));
    cx.shape(Shape::rect_filled(Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * g), r.max), 0.0, ground));
    let line = cx.line(0).unwrap_or("").to_uppercase();
    let block = cx.block(cx.style.face, &line, cx.base * 1.05, r.width() * 0.76, 3, true);
    let tall = 1.22;
    let origin = r.center() - vec2(block.size.x, block.size.y * tall) / 2.0;
    let (length, enter) = (cx.length, smooth((cx.age() - 0.15) / 0.3));
    for w in &block.words {
        let fill = cx.sung(w.from * length, w.to * length);
        cx.put(w.text.clone(), origin + vec2(w.at.x, w.at.y * tall), holo::a(holo::mix(type_, ground, 0.62), enter)).scale(0.92, tall).fill(fill, holo::a(type_, enter));
    }
}

/// A page of type, the song set on it line by line, and a marker in the song's colour running
/// under the words as they are sung.
fn highlighter(cx: &mut Cx) {
    let r = cx.r;
    let (paper, type_) = (Color32::from_rgb(0xF5, 0xF3, 0xEC), Color32::from_rgb(0x1C, 0x1C, 0x1E));
    cx.shape(Shape::rect_filled(r, 0.0, paper));
    let mark = cx.out.len();
    let col = Column { left: r.left() + r.width() * 0.1, width: r.width() * 0.7, anchor: r.top() + r.height() * 0.4, size: cx.base * 0.95, face: cx.style.face, centred: false, ink: type_, others: 0.5, blur: false };
    let placed = column(cx, &col);
    let Some((_, origin, scale, block)) = placed.iter().find(|(d, ..)| *d == 0) else { return };
    let (length, marker) = (cx.length, holo::a(holo::mix(cx.main, Color32::WHITE, 0.15), 0.55));
    let mut strokes = Vec::new();
    for w in &block.words {
        let k = cx.sung(w.from * length, w.to * length);
        if k <= 0.0 {
            continue;
        }
        let (centre, size) = (*origin + w.at * *scale, vec2(w.text.width(), w.text.height()) * *scale);
        let left = centre.x - size.x / 2.0 - col.size * 0.12;
        let right = left + (size.x + col.size * 0.51) * k;
        strokes.push(Shape::rect_filled(Rect::from_min_max(pos2(left, centre.y - size.y * 0.36), pos2(right, centre.y + size.y * 0.4)), col.size * 0.08, marker));
    }
    for (n, stroke) in strokes.into_iter().enumerate() {
        cx.out.insert(mark + n, Draw::Shape(stroke));
    }
}

/// A ring of light stands in the middle, a portal seen from the side: each word comes out of it
/// turning as through a whirlpool and settles before it; the word before is drawn back in.
fn portal(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center();
    let ring_c = c + vec2(0.0, r.height() * 0.12);
    let rx = (r.width() * 0.3).min(r.height() * 0.5);
    let kick = cx.s.kick;
    let ring: Vec<Pos2> = (0..96).map(|k| ring_c + Vec2::angled(k as f32 / 96.0 * TAU) * vec2(rx, rx * 0.3)).collect();
    cx.light.neon(&ring, true, 2.0 + 2.5 * kick, holo::lit(main, 0.75 + 0.25 * kick), 1.0);
    cx.light.haze(ring_c, 3.0 + 4.0 * kick);
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let size = cx.base * 1.5;
    let rest = c - vec2(0.0, r.height() * 0.08);
    let whirl = |at: Pos2, s: f32, twist: f32, half: f32| move |v: Vec2| Some(at + Rot2::from_angle(twist * (1.0 - (v.length() / half).min(1.0))) * (v * s));
    let g = go(age).min(1.0);
    if i > 0 && g < 1.0 {
        let t = cx.fit(face, words[i - 1].0, size, r.width() * 0.8);
        let (at, s, half) = (rest + (ring_c - rest) * g, 1.0 - 0.95 * g, t.width() / 2.0);
        cx.put(t, at, holo::a(ink, 0.8 * (1.0 - g))).zoom(s).onto(whirl(at, s, -2.4 * g, half));
    }
    let g = spring(age + 0.05, 0.6, 0.85);
    let t = cx.fit(face, words[i].0, size, r.width() * 0.8);
    let (at, s, half) = (ring_c + (rest - ring_c) * g.min(1.0), 0.05 + 0.95 * g, t.width() / 2.0);
    let fill = cx.sung(words[i].1, words[i].2);
    cx.put(t, at, holo::a(ink, 0.36 * g.clamp(0.0, 1.0))).fill(fill, holo::a(ink, g.clamp(0.0, 1.0))).zoom(s.max(0.05)).onto(whirl(at, s, 2.4 * (1.0 - g), half));
}

/// A chat: each line a message, the one being sung just sent in a bubble of the song's colour
/// at the right, its words filling as they are sung; the lines before it the conversation above,
/// answered in grey from the left. A new bubble springs out of its corner.
fn storyboard(cx: &mut Cx) {
    let (r, main, face) = (cx.r, cx.main, cx.style.face);
    let size = cx.base * 0.6;
    let (room, pad, gap) = (r.width() * 0.5, vec2(size * 0.6, size * 0.38), size * 0.4);
    let grey = Color32::from_rgb(0x3A, 0x3A, 0x3C);
    let g = spring(cx.age(), 0.45, 0.72);
    let mut bubbles = Vec::new();
    for d in 0..=5isize {
        let Some(line) = cx.line(-d) else { break };
        if line.trim().is_empty() {
            continue;
        }
        let block = cx.block(face, line, size, room, 4, false);
        let mine = (cx.index as isize - d) % 2 == 0;
        bubbles.push((d, block.size + pad * 2.0, mine, block));
    }
    let rise = bubbles.first().filter(|b| b.0 == 0).map_or(0.0, |b| b.1.y + gap) * (1.0 - g.min(1.0));
    let mut bottom = r.top() + r.height() * 0.74 + rise;
    let length = cx.length;
    for (d, wide, mine, block) in bubbles {
        let top = bottom - wide.y;
        bottom = top - gap;
        if top + wide.y < r.top() {
            break;
        }
        let x = if mine { r.right() - r.width() * 0.07 - wide.x } else { r.left() + r.width() * 0.07 };
        let rect = Rect::from_min_size(pos2(x, top), wide);
        let (ground, ink) = if mine { (main, holo::ink_on(main)) } else { (grey, Color32::WHITE) };
        let pop = if d == 0 { g } else { 1.0 };
        let corner = if mine { rect.right_bottom() } else { rect.left_bottom() };
        let s = 0.4 + 0.6 * pop;
        let shown = Rect::from_min_max(corner + (rect.min - corner) * s, corner + (rect.max - corner) * s);
        let alpha = if d == 0 { pop.clamp(0.0, 1.0) } else { 0.85 / (1.0 + 0.25 * d as f32) };
        cx.shape(Shape::rect_filled(shown, (size * 0.9).min(shown.height() / 2.0), holo::a(ground, alpha)));
        let origin = shown.min + pad * s;
        for w in &block.words {
            let fill = if d == 0 { cx.sung(w.from * length, w.to * length) } else { 1.0 };
            let piece = cx.put(w.text.clone(), origin + w.at * s, holo::a(ink, if d == 0 { 0.5 * alpha } else { alpha }));
            piece.scale(s, s).fill(fill, holo::a(ink, alpha));
        }
    }
}

/// The song as code: a page of an editor, the gutter numbering the lines, each a string in
/// print("…"); the one being sung typed out as it is sung, a block cursor after it, its band lit.
fn script(cx: &mut Cx) {
    let (r, ink, main) = (cx.r, cx.ink, cx.main);
    let size = cx.base * 0.44;
    let lh = size * 1.7;
    let gutter = r.left() + r.width() * 0.08;
    let code = gutter + size * 3.2;
    let room = r.right() - r.width() * 0.06 - code;
    let anchor = r.top() + r.height() * 0.45;
    let g = go(cx.age());
    let length = cx.length;
    cx.shape(Shape::rect_filled(Rect::from_min_max(pos2(r.left(), anchor - lh / 2.0), pos2(r.right(), anchor + lh / 2.0)), 0.0, holo::a(ink, 0.05)));
    for d in -7isize..=6 {
        let Some(line) = cx.line(d) else { continue };
        let y = anchor + (d as f32 + 1.0 - g) * lh;
        if y < r.top() - lh || y > r.bottom() + lh {
            continue;
        }
        let fade = 1.0 / (1.0 + 0.12 * d.unsigned_abs() as f32);
        let number = cx.tf(Face::Mono, &(cx.index as isize + d + 1).to_string(), size);
        let nw = number.width();
        cx.put(number, pos2(gutter + size * 2.2 - nw / 2.0, y), holo::a(ink, if d == 0 { 0.6 } else { 0.25 }));
        let open = cx.tf(Face::Mono, "print(\"", size);
        let ow = open.width();
        cx.put(open, pos2(code + ow / 2.0, y), holo::a(main, 0.9 * fade));
        let body = cx.fit(Face::Mono, line, size, room - ow - size * 1.4);
        let (bw, x0) = (body.width(), code + ow);
        let typed = match d.cmp(&0) {
            Ordering::Less => 1.0,
            Ordering::Equal => (cx.since / length).clamp(0.0, 1.0),
            Ordering::Greater => 0.0,
        };
        let piece = cx.put(body, pos2(x0 + bw / 2.0, y), holo::a(ink, if d > 0 { 0.32 * fade } else { 0.0 }));
        if d <= 0 {
            piece.fill(typed, holo::a(ink, fade));
        }
        let close = cx.tf(Face::Mono, "\")", size);
        let cw = close.width();
        cx.put(close, pos2(x0 + bw + cw / 2.0, y), holo::a(main, 0.9 * fade));
        if d == 0 {
            let blink = if typed < 1.0 || (cx.s.now * 2.0).fract() < 0.5 { 0.9 } else { 0.0 };
            cx.shape(Shape::rect_filled(Rect::from_min_size(pos2(x0 + bw * typed, y - size * 0.55), vec2(size * 0.55, size * 1.1)), 0.0, holo::a(main, blink)));
        }
    }
}

/// Cuts from one composition to the next, a word each, as a film's titles cut: the word alone
/// and huge; set like a magazine with the rest of the line under it; upright down the edge; black
/// on a white card; over itself huge and faint; on a card of the song's colour.
fn cutscene(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center();
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let word = words[i].0;
    let fill = cx.sung(words[i].1, words[i].2);
    // (A slow push in on each shot, as a camera holds on a title.)
    let push = 1.0 + 0.04 * smooth((age + 0.1) / ((words[i].2 - words[i].1).max(0.4) + 0.3));
    let card = Rect::from_center_size(c, vec2(r.width() * 0.62, r.height() * 0.5));
    match (i + cx.index) % 6 {
        0 => {
            let t = cx.fit(party_face::BLACK, word, cx.base * 2.4, r.width() * 0.84);
            cx.put(t, c, holo::a(ink, 0.36)).fill(fill, ink).scale(push, push);
        }
        1 => {
            let t = cx.fit(face, word, cx.base * 1.3, r.width() * 0.8);
            let (wide, h) = (t.width(), t.height());
            let at = pos2(r.left() + r.width() * 0.08 + wide * push / 2.0, r.top() + r.height() * 0.32);
            cx.put(t, at, holo::a(ink, 0.36)).fill(fill, ink).scale(push, push);
            let rest = words[i + 1..].iter().map(|w| w.0).collect::<Vec<_>>().join(" ");
            if !rest.is_empty() {
                let block = cx.block(party_face::MEDIUM, &rest, cx.base * 0.42, r.width() * 0.5, 3, false);
                let origin = pos2(r.left() + r.width() * 0.08, at.y + h * 0.75);
                for w in &block.words {
                    cx.put(w.text.clone(), origin + w.at, holo::a(ink, 0.45));
                }
            }
        }
        2 => {
            let t = cx.fit(party_face::BLACK, &word.to_uppercase(), r.width() * 0.2, r.height() * 0.84);
            let at = pos2(r.left() + r.width() * 0.1 + t.height() / 2.0, c.y);
            cx.put(t, at, holo::a(ink, 0.36)).fill(fill, ink).turn(-PI / 2.0).scale(push, push);
        }
        3 => {
            cx.shape(Shape::rect_filled(card, 0.0, Color32::from_rgb(0xF5, 0xF5, 0xF7)));
            let t = cx.fit(party_face::BLACK, word, cx.base * 1.8, card.width() * 0.84);
            cx.put(t, c, holo::a(Color32::BLACK, 0.3)).fill(fill, Color32::BLACK).scale(push, push);
        }
        4 => {
            let t = cx.tf(party_face::BLACK, &word.to_uppercase(), r.height() * 0.75);
            cx.put(t, c, holo::a(holo::mix(ink, main, 0.3), 0.07)).scale(push, push);
            let t = cx.fit(face, word, cx.base * 1.5, r.width() * 0.7);
            cx.put(t, c, holo::a(ink, 0.36)).fill(fill, ink);
        }
        _ => {
            cx.shape(Shape::rect_filled(card, 0.0, main));
            let on = holo::ink_on(main);
            let t = cx.fit(party_face::BLACK, word, cx.base * 1.8, card.width() * 0.84);
            cx.put(t, c, holo::a(on, 0.35)).fill(fill, on).scale(push, push);
        }
    }
}

/// The word as solid letters in space: type with depth, its sides in the song's colours, turning
/// slowly; it swings round to face Sir as it comes.
fn solid(cx: &mut Cx) {
    let (r, ink, main, deep) = (cx.r, cx.ink, cx.main, cx.deep);
    let c = r.center();
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let t = cx.fit(party_face::BLACK, words[i].0, cx.base * 1.8, r.width() * 0.66);
    let g = spring(age + 0.1, 0.6, 0.75);
    let turn = 0.32 * (cx.s.now * 0.45).sin() + (1.0 - g) * 1.3;
    let tip = -0.16 + 0.06 * (cx.s.now * 0.31).sin();
    let (depth, eye, layers) = (cx.base * 0.55, r.height() * 1.4, 14);
    let fill = cx.sung(words[i].1, words[i].2);
    let enter = smooth((age + 0.1) / 0.2);
    for k in (0..=layers).rev() {
        let z = depth * k as f32 / layers as f32;
        let back = k as f32 / layers as f32;
        let colour = if k == 0 { holo::mix(ink, deep, 0.45) } else { holo::mix(holo::mix(main, deep, back), Color32::BLACK, 0.2 + 0.4 * back) };
        let piece = cx.put(t.clone(), c, holo::a(colour, enter));
        piece.onto(move |v| seen(c, eye, yaw(pitch([v.x, v.y, z], tip), turn)));
        if k == 0 {
            piece.fill(fill, holo::a(ink, enter));
        }
    }
}

/// The line stands in the middle; each word turns over like a card as it comes to be sung, its
/// back dim, its face bright.
fn flip(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center();
    let block = cx.block(face, cx.line(0).unwrap_or(""), cx.base * 1.1, r.width() * 0.8, 3, true);
    let origin = c - block.size / 2.0;
    let (eye, length) = (r.height() * 1.5, cx.length);
    for w in &block.words {
        let at = origin + w.at;
        let angle = PI * (1.0 - spring(cx.since - w.from * length + 0.14, 0.5, 0.7));
        let back = angle.cos() < 0.0;
        let fill = cx.sung(w.from * length, w.to * length);
        let piece = cx.put(w.text.clone(), at, holo::a(ink, if back { 0.3 } else { 0.4 }));
        if !back {
            piece.fill(fill, ink);
        }
        piece.onto(move |v| seen(at, eye, yaw([if back { -v.x } else { v.x }, v.y, 0.0], angle)));
    }
}

/// Cover Flow, with words: the one being sung faces Sir in the middle, the others stand turned
/// in rows to either side, all over a black glass floor that mirrors them; it glides to each word.
fn drum(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let c = r.center() - vec2(0.0, r.height() * 0.06);
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let pos = i as f32 - 1.0 + go(age);
    let size = cx.base * 1.35;
    let (eye, floor) = (r.height() * 1.6, c.y + size * 0.62);
    let fill = cx.sung(words[i].1, words[i].2);
    let texts: Vec<Text> = words.iter().map(|w| cx.fit(face, w.0, size, r.width() * 0.5)).collect();
    let mut order: Vec<usize> = (0..words.len()).collect();
    order.sort_by(|a, b| (*b as f32 - pos).abs().total_cmp(&(*a as f32 - pos).abs()));
    for k in order {
        let off = k as f32 - pos;
        if off.abs() > 5.5 {
            continue;
        }
        let near = off.abs().min(1.0);
        let x = off.signum() * (near * size * 2.3 + (off.abs() - 1.0).max(0.0) * size * 0.7);
        let (turn, z) = (-off.signum() * near * 1.05, near * size * 1.1);
        let t = texts[k].clone();
        let h = t.height();
        let centre = floor - h * 0.5 - c.y;
        let place = move |v: Vec2, mirror: bool| {
            let [px, py, pz] = yaw([v.x, if mirror { h - v.y } else { v.y }, 0.0], turn);
            seen(c, eye, [x + px, centre + py, z + pz])
        };
        let a = if k == i { 1.0 } else { 0.5 * (1.0 - (off.abs() - 1.0).max(0.0) / 5.0) };
        cx.put(t.clone(), c, holo::a(ink, 0.14 * a)).onto(move |v| place(v, true));
        let piece = cx.put(t, c, holo::a(ink, if k == i { 0.38 } else { a }));
        piece.onto(move |v| place(v, false));
        if k == i {
            piece.fill(fill, ink);
        }
    }
    let mut fade = Mesh::default();
    for (y, alpha) in [(floor, 0u8), (floor + size * 1.4, 235)] {
        fade.colored_vertex(pos2(r.left(), y), Color32::from_black_alpha(alpha));
        fade.colored_vertex(pos2(r.right(), y), Color32::from_black_alpha(alpha));
    }
    fade.colored_vertex(pos2(r.left(), r.bottom()), Color32::from_black_alpha(235));
    fade.colored_vertex(pos2(r.right(), r.bottom()), Color32::from_black_alpha(235));
    for k in [0u32, 2] {
        fade.add_triangle(k, k + 1, k + 2);
        fade.add_triangle(k + 1, k + 3, k + 2);
    }
    cx.shape(Shape::mesh(fade));
}

/// The words fly at Sir out of the distance, stop before him to be sung, and pass him, light
/// streaming past all the while.
fn fly(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center();
    let words = cx.words();
    let (i, _) = cx.hero(&words);
    let size = cx.base * 1.4;
    let (eye, since) = (r.height() * 1.2, cx.since);
    let speed = eye * 2.2;
    for j in 0..60 {
        let dir = Vec2::angled(rnd(j, 61) * TAU);
        let d = (cx.s.drift * 0.25 * (0.6 + rnd(j, 62)) + rnd(j, 63)).fract();
        let at = c + dir * (0.05 + d * d * 1.2) * r.width() * 0.5;
        cx.light.seg(at, at + dir * (4.0 + 90.0 * d * d), 0.6 + 1.2 * d, holo::lit(if j % 3 == 0 { main } else { ink }, 0.35 * d));
    }
    let fill = cx.sung(words[i].1, words[i].2);
    let seed = cx.index as u32 * 7;
    for (k, w) in words.iter().enumerate().rev() {
        let z = if since < w.1 && k != i {
            (w.1 - since) * speed
        } else if k >= i {
            0.0
        } else {
            -(since - w.2) * speed * 1.6
        };
        if z > eye * 8.0 || z < -eye * 0.8 {
            continue;
        }
        let depth = eye / (eye + z);
        // (On a cone: a word comes in from round the middle, lands in it to be sung, and flies on
        // past to the other side; the far ones out of focus.)
        let side = Vec2::angled(rnd(seed + k as u32, 64) * TAU) * vec2(1.3, 0.8);
        let shown = (1.0 - smooth((z - eye * 5.0) / (eye * 3.0))) * (1.0 - smooth(-z / (eye * 0.5)));
        let t = cx.fit(face, w.0, size, r.width() * 0.8);
        let piece = cx.put(t, c + side * (0.6 * z * depth), holo::a(ink, if k == i { 0.38 } else { 0.5 } * shown));
        piece.scale(depth, depth);
        if k == i {
            piece.fill(fill, holo::a(ink, shown));
        }
        let blur = if z < 0.0 { size * 0.2 * (-z / eye) } else { size * depth * 0.05 * (z / eye).min(4.0) };
        if blur > 0.5 {
            piece.soft(blur);
        }
    }
}

/// The lines laid on a floor running away to the horizon, the one being sung at the front; as a
/// line ends the floor rolls on, bringing the next to the front.
fn floor(cx: &mut Cx) {
    let (r, ink, face) = (cx.r, cx.ink, cx.style.face);
    let size = cx.base * 1.25;
    let (width, gap) = (r.width() * 0.84, size * 0.35);
    let front = pos2(r.center().x, r.top() + r.height() * 0.72);
    let (tilt, eye) = (0.8, r.height() * 1.25);
    let blocks: Vec<(isize, Block)> = (-1..=5).filter_map(|d| cx.line(d).map(|l| (d, cx.block(face, l, size, width, 2, true)))).collect();
    let heights: Vec<(isize, f32)> = blocks.iter().map(|(d, b)| (*d, b.size.y.max(size * 0.6))).collect();
    let height = |d: isize| heights.iter().find(|(e, _)| *e == d).map_or(0.0, |(_, h)| *h);
    let roll = if cx.line(-1).is_some() { height(-1) + gap } else { 0.0 } * (1.0 - go(cx.age()));
    let length = cx.length;
    for (d, block) in blocks.into_iter().rev() {
        let along = if d >= 0 { (0..d).map(|e| height(e) + gap).sum::<f32>() } else { -(height(-1) + gap) } + roll;
        let fade = if along < 0.0 { 1.0 - smooth(-along / (size * 1.2)) } else { 1.0 - smooth((along - size * 8.0) / (size * 4.0)) };
        if fade <= 0.0 {
            continue;
        }
        let origin = vec2(-block.size.x / 2.0, -along - block.size.y);
        for w in &block.words {
            let p0 = origin + w.at;
            let fill = cx.sung(w.from * length, w.to * length);
            let strength = match d {
                0 => 0.38,
                d if d < 0 => 0.5,
                d => 0.5 / (1.0 + 0.3 * d as f32),
            };
            let piece = cx.put(w.text.clone(), front, holo::a(ink, strength * fade));
            piece.onto(move |v| {
                let p = p0 + v;
                seen(front, eye, pitch([p.x, p.y, 0.0], tilt))
            });
            if d == 0 {
                piece.fill(fill, holo::a(ink, fade));
            }
        }
    }
}

/// The words ride a tilted ring round the middle; the ring turns to bring the word being sung to
/// its front, largest and brightest, the others going round behind, smaller and out of focus.
fn orbit(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center();
    let words = cx.words();
    let (i, age) = cx.hero(&words);
    let n = words.len();
    let pos = i as f32 - 1.0 + go(age);
    let step = TAU / n.max(7) as f32;
    let radius = (r.width() * 0.36).min(r.height() * 0.62);
    let (tilt, eye) = (-0.38, r.height() * 1.4);
    let on_ring = |a: f32| pitch([radius * a.sin(), 0.0, -radius * a.cos()], tilt);
    let ring: Vec<Pos2> = (0..120).filter_map(|k| seen(c, eye, on_ring(k as f32 / 120.0 * TAU))).collect();
    cx.light.neon(&ring, true, 1.0, holo::lit(main, 0.3 + 0.2 * cx.s.kick), 0.6);
    let size = cx.base * 1.1;
    let (fill, blur) = (cx.sung(words[i].1, words[i].2), size * 0.04);
    let mut placed: Vec<(usize, [f32; 3])> = (0..n).map(|k| (k, on_ring((k as f32 - pos) * step))).collect();
    placed.sort_by(|a, b| b.1[2].total_cmp(&a.1[2]));
    for (k, p) in placed {
        let Some(at) = seen(c, eye, p) else { continue };
        let depth = eye / (eye + p[2]);
        let near = (-p[2] / radius).clamp(-1.0, 1.0) * 0.5 + 0.5;
        let t = cx.fit(face, words[k].0, size, r.width() * 0.42);
        let piece = cx.put(t, at - vec2(0.0, size * 0.55 * depth), holo::a(ink, if k == i { 0.38 } else { 0.15 + 0.45 * near }));
        piece.scale(depth, depth);
        if k == i {
            piece.fill(fill, ink);
        }
        if near < 0.5 {
            piece.soft(blur * (1.0 - near));
        }
    }
}

/// The line in tubes of light: each word dark glass until it comes to be sung, then it catches,
/// flickering, and burns white-hot in the song's colour, its glow breathing with the music.
fn neon(cx: &mut Cx) {
    let (r, ink, main, face) = (cx.r, cx.ink, cx.main, cx.style.face);
    let c = r.center();
    let block = cx.block(face, cx.line(0).unwrap_or(""), cx.base * 1.2, r.width() * 0.8, 3, true);
    let origin = c - block.size / 2.0;
    let length = cx.length;
    let breath = 0.85 + 0.15 * cx.s.level + 0.35 * cx.s.kick;
    let tube = holo::mix(main, Color32::WHITE, 0.85);
    for w in &block.words {
        let on = cx.since - w.from * length + 0.05;
        let lit = match on {
            x if x < 0.0 => 0.0,
            x if x < 0.22 => [1.0, 0.0, 1.0, 0.2, 1.0, 0.0][(x / 0.037) as usize % 6],
            _ => 1.0,
        };
        let at = origin + w.at;
        // (A tube lit is white-hot in its colour's glow; one not yet lit is dark glass.)
        if lit > 0.0 {
            cx.put(w.text.clone(), at, holo::a(tube, lit)).glow_in(main, lit * breath);
        } else {
            cx.put(w.text.clone(), at, holo::a(holo::mix(ink, main, 0.4), 0.16));
        }
    }
}
