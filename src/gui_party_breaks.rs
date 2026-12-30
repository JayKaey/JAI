//! What the party lyrics show while nobody sings: the song's title as a still card, and how long
//! it is until the words go on. Nothing of it moves with the music (2026-12-20: letters jumping on
//! the bands and spectrum pictures drew the eye like a visualiser): it is drawn in, and it stands.

use super::*;
use crate::party_styles::Backdrop;

pub(super) use crate::party_shows::name;

/// The title as a block of lines about `at`, in the song's letters, every other line in the
/// colour of the words gone by.
pub(super) fn title(cx: &mut Cx, words: &str, at: Vec2, wide: f32, high: f32) {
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
    let wide = 1.5 * cx.half.x;
    title(cx, name(s.title), vec2(0.0, -70.0), wide, 300.0);
    let (reach, past) = (0.16 * wide / 1.5 * smooth(since / 0.6), rgb(cx.look.past));
    let rule = [cx.on(vec2(-reach, 128.0)), cx.on(vec2(reach, 128.0))];
    cx.out.stroke(&rule, false, 1.2 * cx.u, holo::a(past, 0.7 * cx.fade));
    singer(cx, Face::Wide, &s.artist.to_uppercase(), vec2(0.0, 190.0), 42.0, 1.2 * wide);
}

/// A scene keeps its horizon clear. Let the title use the song's lettering and wrap above
/// the artist, with a soft shadow where it crosses a bright sky.
fn caption(cx: &mut Cx, s: &Scene) {
    let (mid, r) = (cx.mid, vec2(cx.half.x, 340.0) * cx.u);
    cx.out.haze(holo::a(rgb(cx.look.ground), 0.72 * cx.fade), &|x| super::backdrops::ellipse(mid, r * (0.35 + 0.8 * x), 24));
    title(cx, name(s.title), vec2(0.0, -66.0), cx.half.x * 1.44, 244.0);
    singer(cx, Face::Wide, &s.artist.to_uppercase(), vec2(0.0, 134.0), 43.0, cx.half.x * 1.54);
}

/// What stands while nothing is sung: the title, and the way to the next words.
/// How long nobody sings before the title comes (s).
pub(super) const PAUSE: f32 = 1.6;

pub(super) fn card(cx: &mut Cx, s: &Scene) {
    let done = cx.score.phrases.iter().take_while(|p| p.until <= cx.t).count();
    let (from, next) = (done.checked_sub(1).map_or(0.0, |p| cx.score.phrases[p].until), cx.score.next(cx.t).unwrap_or(f32::MAX));
    if next - from < PAUSE {
        if let Some(Backdrop::Concert(set)) = cx.score.backdrop {
            concert::hop(cx, set);
        }
        return;
    }
    let shows = smooth((cx.t - from) / 0.45) * smooth((next - cx.t) / 0.3);
    cx.fade = shows;
    let mut y = 448.0;
    match cx.score.backdrop {
        // (The helmet, the arena, the rooftops and the cinema carry their own breaks.)
        Some(Backdrop::Helmet | Backdrop::Jukebox | Backdrop::Rooftops | Backdrop::Cinema) => {}
        Some(Backdrop::Scene(_)) => caption(cx, s),
        Some(Backdrop::Concert(set)) => y = concert::heading(cx, s, set),
        _ => still(cx, s, cx.t - from),
    }
    let past = rgb(cx.look.past);
    if !s.status.is_empty() {
        cx.line(Face::Bold, s.status, vec2(0.0, y), [40.0, 1.0, 0.0, 0.5], past);
    } else if next < f32::MAX && cx.score.backdrop != Some(Backdrop::Helmet) && s.album.is_none() {
        // (Three dots fill with light, a second each, as the words come; none of them grows.)
        for k in 0..3 {
            let full = (3.4 - (next - cx.t) - k as f32).clamp(0.0, 1.0);
            let dot = circle(cx.on(vec2((k as f32 - 1.0) * 58.0, y)), 14.0 * cx.u);
            cx.out.fill(&dot, holo::a(holo::mix(holo::mix(past, rgb(cx.look.ground), 0.3), rgb(cx.look.sung), full), shows));
        }
    }
}
