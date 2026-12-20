//! What the party lyrics show while nobody sings: the song's title as a still card, and how long
//! it is until the words go on. Nothing of it moves with the music (2026-12-20: letters jumping on
//! the bands and spectrum pictures drew the eye like a visualiser): it is drawn in, and it stands.

use super::*;
use crate::party_styles::{Backdrop, Stage};

/// A title without what a shop writes behind it: "(feat. …)", "- Remastered".
pub(super) fn name(title: &str) -> &str {
    let end = [" - ", " (", " ["].iter().filter_map(|cut| title.find(cut)).filter(|at| *at > 0).min();
    title[..end.unwrap_or(title.len())].trim()
}

/// The title as a block of lines about `at`, in the song's letters, every other line in the
/// colour of the words gone by.
fn title(cx: &mut Cx, words: &str, at: Vec2, wide: f32, high: f32) {
    let face = cx.face();
    let words: Vec<&str> = words.split_whitespace().collect();
    // (In seven pieces at most.)
    let words: Vec<String> = words.chunks(words.len().div_ceil(7).max(1)).map(|w| w.join(" ")).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (sung, past) = (rgb(cx.look.sung), rgb(cx.look.past));
    for (k, (line, size, y)) in block(face, &words, wide, high, 1.0).into_iter().enumerate() {
        cx.line(face, &words[line].join(" "), at + vec2(0.0, y), [size, 1.0, 0.0, 0.5], if k % 2 == 1 { past } else { sung });
    }
}

/// Who sings it, in one line at most `wide` (a song often has several).
fn singer(cx: &mut Cx, face: Face, name: &str, at: Vec2, size: f32, wide: f32) {
    let size = size.min(wide / text(face, name).width.max(0.1));
    // (Lifted toward the words' own light, so a deep colour still reads.)
    cx.line(face, name, at, [size, 1.0, 0.0, 0.5], holo::mix(rgb(cx.look.past), rgb(cx.look.sung), 0.45));
}

/// The title card where the show's words stand (so no two shows hold the same card): the title
/// large, a hairline drawn out from its middle, the artist in wide capitals under it.
fn still(cx: &mut Cx, s: &Scene, since: f32) {
    let (x, y, tall) = (cx.half.x, cx.half.y, cx.half.x < cx.half.y);
    let (at, wide) = match cx.score.stage {
        _ if tall => (Vec2::ZERO, 1.5 * x),
        Stage::Left => (vec2(-0.42 * x, 0.0), 0.8 * x),
        Stage::Right => (vec2(0.42 * x, 0.0), 0.8 * x),
        Stage::Low => (vec2(0.0, 0.3 * y), 1.5 * x),
        Stage::High => (vec2(0.0, -0.32 * y), 1.5 * x),
        _ => (Vec2::ZERO, 1.5 * x),
    };
    title(cx, name(s.title), at + vec2(0.0, -70.0), wide, 300.0);
    let (reach, past) = (0.16 * wide / 1.5 * smooth(since / 0.6), rgb(cx.look.past));
    let rule = [cx.on(at + vec2(-reach, 128.0)), cx.on(at + vec2(reach, 128.0))];
    cx.out.stroke(&rule, false, 1.2 * cx.u, holo::a(past, 0.7 * cx.fade));
    singer(cx, Face::Wide, &s.artist.to_uppercase(), at + vec2(0.0, 190.0), 42.0, 1.2 * wide);
}

/// A scene of the kit carries the break: its title stands low, small, on a pool of dark of its
/// own, so no skyline, crowd or ring behind it muddles it.
fn caption(cx: &mut Cx, s: &Scene) {
    let (title, sung) = (name(s.title), rgb(cx.look.sung));
    let size = 54.0f32.min(cx.half.x * 1.5 / text(Face::Bold, title).width.max(0.1));
    let (c, wide, u) = (cx.mid + vec2(0.0, 0.62 * cx.half.y + 0.3 * size) * cx.u, text(Face::Bold, title).width * size, cx.u);
    cx.out.haze(holo::a(Color32::BLACK, 0.6 * cx.fade), &|x| super::backdrops::ellipse(c, vec2(0.62 * wide + size, 1.3 * size) * (0.4 + 0.9 * x) * u, 24));
    cx.line(Face::Bold, title, vec2(0.0, 0.62 * cx.half.y), [size, 1.0, 0.0, 0.5], sung);
    singer(cx, Face::Bold, s.artist, vec2(0.0, 0.62 * cx.half.y + size * 0.95), size * 0.5, cx.half.x * 1.8);
}

/// What stands while nothing is sung: the title, and the way to the next words.
pub(super) fn card(cx: &mut Cx, s: &Scene) {
    let done = cx.score.phrases.iter().take_while(|p| p.until <= cx.t).count();
    let (from, next) = (done.checked_sub(1).map_or(0.0, |p| cx.score.phrases[p].until), cx.score.next(cx.t).unwrap_or(f32::MAX));
    if next - from < 1.6 {
        return;
    }
    let shows = smooth((cx.t - from) / 0.45) * smooth((next - cx.t) / 0.3);
    cx.fade = shows;
    match cx.score.backdrop {
        // (The helmet, the arena, the rooftops and the cinema carry their own breaks.)
        Some(Backdrop::Helmet | Backdrop::Jukebox | Backdrop::Rooftops | Backdrop::Cinema) => {}
        Some(Backdrop::Scene(_)) => caption(cx, s),
        _ => still(cx, s, cx.t - from),
    }
    let past = rgb(cx.look.past);
    if !s.status.is_empty() {
        cx.line(Face::Bold, s.status, vec2(0.0, 448.0), [40.0, 1.0, 0.0, 0.5], past);
    } else if next < f32::MAX {
        // (Three dots fill with light, a second each, as the words come; none of them grows.)
        for k in 0..3 {
            let full = (3.4 - (next - cx.t) - k as f32).clamp(0.0, 1.0);
            let dot = circle(cx.on(vec2((k as f32 - 1.0) * 58.0, 448.0)), 14.0 * cx.u);
            cx.out.fill(&dot, holo::a(holo::mix(holo::mix(past, rgb(cx.look.ground), 0.3), rgb(cx.look.sung), full), shows));
        }
    }
}
