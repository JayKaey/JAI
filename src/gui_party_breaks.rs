//! What the party lyrics show while nobody sings: the song's title among the music itself,
//! another picture at every break, and how long it is until the words go on.

use super::super::draw::rod;
use super::*;
use std::f32::consts::TAU;

/// A title without what a shop writes behind it: "(feat. …)", "- Remastered".
pub(super) fn name(title: &str) -> &str {
    let end = [" - ", " (", " ["].iter().filter_map(|cut| title.find(cut)).filter(|at| *at > 0).min();
    title[..end.unwrap_or(title.len())].trim()
}

/// The title as a block of lines about `at`, its letters lifting with the bands: by how much
/// louder their band is than the whole song, so heavy bass alone does not keep them jumping.
fn title(cx: &mut Cx, words: &str, at: Vec2, wide: f32, high: f32) {
    let face = cx.face();
    let words: Vec<&str> = words.split_whitespace().collect();
    // (In seven pieces at most.)
    let words: Vec<String> = words.chunks(words.len().div_ceil(7).max(1)).map(|w| w.join(" ")).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let (sung, past, t) = (rgb(cx.look.sung), rgb(cx.look.past), cx.t);
    for (k, (line, size, y)) in block(face, &words, wide, high, 1.0).into_iter().enumerate() {
        let text = text(face, &words[line].join(" "));
        let level = (0..6).map(|k| cx.loud(k as f32 / 5.0)).sum::<f32>() / 6.0;
        let jumps: Vec<f32> = (0..text.letters.len()).map(|i| (cx.loud(i as f32 / text.letters.len().max(2) as f32) - level).clamp(0.0, 0.6)).collect();
        let colour = if k % 2 == 1 { past } else { sung };
        cx.spell(None, &text, &|l, mid| {
            let jump = jumps[l.i as usize];
            let sway = 0.012 * (t * 1.9 + l.i as f32 * 0.8 + k as f32).sin();
            Some((at + vec2(mid.x * size, y + mid.y * size - (0.11 * jump + sway) * size), size * (1.0 + 0.08 * jump), sway, colour, 1.0))
        });
    }
}

/// A bar's or a ray's own share of its band: neighbours that a loud band fills alike would stand as
/// one flat block under heavy bass.
fn ripple(k: usize, t: f32) -> f32 {
    0.78 + 0.22 * (k as f32 * 1.7 + t * 2.3).sin()
}

/// Who sings it, in one line that fits (a song often has several).
fn singer(cx: &mut Cx, face: Face, name: &str, y: f32, size: f32) {
    let size = size.min(cx.half.x * 1.8 / text(face, name).width.max(0.1));
    cx.line(face, name, vec2(0.0, y), [size, 1.0, 0.0, 0.5], rgb(cx.look.past));
}

/// Rays of the bands about a ring, the title inside it, the artist running round.
fn burst(cx: &mut Cx, s: &Scene) {
    const RAYS: usize = 132;
    let (sung, past, t) = (rgb(cx.look.sung), rgb(cx.look.past), cx.t);
    let (at, ring) = (vec2(0.0, -30.0), 268.0 + 12.0 * cx.kick);
    for k in 0..RAYS {
        // (The lows below, the highs above, alike on both sides.)
        let round = k as f32 / RAYS as f32;
        let loud = cx.loud(1.0 - (round * 2.0 - 1.0).abs()) * ripple(k, t);
        let way = Vec2::angled(round * TAU + FRAC_PI_2 + 0.06 * t);
        let ray = rod(cx.on(at + way * (ring + 26.0)), cx.on(at + way * (ring + 34.0 + 140.0 * loud)), 7.0 * cx.u);
        cx.out.fill(&ray, holo::a(holo::mix(past, sung, loud * 1.6), cx.fade));
    }
    title(cx, name(s.title), at, 380.0, 250.0);
    let around = text(Face::Wide, &s.artist.to_uppercase());
    let (size, radius) = (34.0f32.min(TAU * 225.0 / (around.width + 1.0)), 232.0 + 12.0 * cx.kick);
    cx.spell(None, &around, &|_, mid| {
        let a = mid.x * size / radius - 0.12 * t;
        Some((at + Vec2::angled(a - FRAC_PI_2) * (radius - mid.y * size), size, a, past, 0.9))
    });
}

/// The title stands on the music, which is mirrored below it.
fn skyline(cx: &mut Cx, s: &Scene) {
    const BARS: usize = 96;
    let (sung, past) = (rgb(cx.look.sung), rgb(cx.look.past));
    let step = cx.half.x * 2.0 / BARS as f32;
    for k in 0..BARS {
        let x = (k as f32 + 0.5) * step - cx.half.x;
        let loud = cx.loud((x / cx.half.x).abs()) * ripple(k, cx.t);
        let colour = holo::mix(past, sung, loud * 1.5);
        for (up, high, strong) in [(-1.0, 250.0, 1.0), (1.0, 120.0, 0.22)] {
            let ray = rod(cx.on(vec2(x, 228.0 + up * 8.0)), cx.on(vec2(x, 228.0 + up * (10.0 + high * loud))), step * 0.5 * cx.u);
            cx.out.fill(&ray, holo::a(colour, strong * cx.fade));
        }
    }
    title(cx, name(s.title), vec2(0.0, -165.0), cx.half.x * 1.6, 370.0);
    singer(cx, Face::Wide, &s.artist.to_uppercase(), 372.0, 44.0);
}

/// Strings that swing with the bands, the title above them.
fn strings(cx: &mut Cx, s: &Scene) {
    const STRINGS: usize = 11;
    let (sung, past, mark, t) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.mark), cx.t);
    for k in 0..STRINGS {
        let x = k as f32 / (STRINGS - 1) as f32;
        let swing = 26.0 + 210.0 * cx.loud(x);
        let line: Vec<Pos2> = (0..=110).map(|i| {
            let v = i as f32 / 55.0 - 1.0;
            let held = (1.0 - v * v).max(0.0).powf(1.4);
            let wave = (v * (3.2 + 2.6 * x) + t * (1.1 + 0.9 * x) + x * 2.4).sin() + 0.45 * (v * (8.0 + 5.0 * x) - t * (2.1 + x) + x * 5.0).sin();
            // (However loud: below the artist's name.)
            cx.on(vec2(v * cx.half.x * 1.02, 255.0 + 145.0 * (held * swing * wave / 234.0).tanh()))
        }).collect();
        let colour = if k % 4 == 2 { mark } else { holo::mix(sung, past, x) };
        cx.out.stroke(&line, false, mix(5.5, 2.0, x) * cx.u, holo::a(colour, mix(0.95, 0.5, x) * cx.fade));
    }
    title(cx, name(s.title), vec2(0.0, -190.0), cx.half.x * 1.55, 360.0);
    singer(cx, Face::Light, s.artist, 66.0, 58.0);
}

/// The title in rows that run past one another, the middle one lit. The music only breathes in
/// the others, as loud as the whole song is: rows that each flashed with a band and a middle one
/// that grew with every kick strobed under heavy bass and ran into one another (Sir, 2026-12-18).
fn rows(cx: &mut Cx, s: &Scene) {
    const PITCH: f32 = 172.0;
    let (sung, past, ground, t) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.ground), cx.t);
    let (face, name) = (cx.face(), name(s.title));
    let words = text(face, name);
    // (As large as leaves room between the rows for every letter's reach.)
    let [up, down] = words.reach();
    let size = (PITCH * 0.86 / (up + down).max(0.1)).min(175.0);
    let count = (cx.half.x * 2.0 / ((words.width + 0.5) * size)) as usize + 3;
    let line = format!("{name}  ").repeat(count);
    let long = text(face, &format!("{name}  {name}")).width - words.width;
    let level = (0..6).map(|k| cx.loud(k as f32 / 5.0)).sum::<f32>() / 6.0;
    for row in -3i32..=3 {
        let way = if row % 2 == 0 { 1.0 } else { -1.0 };
        let shift = (t * 0.55 * way + row as f32 * 0.37).rem_euclid(long);
        let colour = if row == 0 { sung } else { holo::a(holo::mix(ground, past, 0.45 + 0.15 * level), 0.75) };
        cx.line(face, &line, vec2(-cx.half.x - (shift + long * 0.5) * size, row as f32 * PITCH), [size, 1.0, 0.0, 0.0], colour);
    }
}

/// What stands while nothing is sung: the title and the music, and the way to the next words.
pub(super) fn card(cx: &mut Cx, s: &Scene) {
    /// A longer break shows another picture after so many seconds.
    const EACH: f32 = 18.0;
    let done = cx.score.phrases.iter().take_while(|p| p.until <= cx.t).count();
    let (from, next) = (done.checked_sub(1).map_or(0.0, |p| cx.score.phrases[p].until), cx.score.next(cx.t).unwrap_or(f32::MAX));
    if next - from < 1.6 {
        return;
    }
    let shows = smooth((cx.t - from) / 0.45) * smooth((next - cx.t) / 0.3);
    let spells = ((next - from) / EACH).round().max(1.0);
    let each = if next == f32::MAX { EACH } else { (next - from) / spells };
    let spell = (cx.t - from) / each;
    let turns = smooth(spell.fract() * each / 0.45) * smooth((1.0 - spell.fract()) * each / 0.3);
    cx.fade = shows * if spells > 1.0 { turns } else { 1.0 };
    let first = crate::party_styles::seed(s.title, s.artist) as usize % 4;
    if cx.score.backdrop == Some(crate::party_styles::Backdrop::Helmet) {
        // (The helmet reads out the song itself.)
    } else if cx.score.backdrop.is_some_and(crate::party_styles::Backdrop::owns_breaks) {
        // (The song's own scene carries the break: its title stands low, small.)
        let (title, sung) = (name(s.title), rgb(cx.look.sung));
        let size = 54.0f32.min(cx.half.x * 1.5 / text(Face::Bold, title).width.max(0.1));
        // (On a pool of dark of its own, so no skyline, crowd or ring behind it muddles it.)
        let (c, wide, u) = (cx.mid + vec2(0.0, 0.62 * cx.half.y + 0.3 * size) * cx.u, text(Face::Bold, title).width * size, cx.u);
        cx.out.haze(holo::a(Color32::BLACK, 0.6 * cx.fade), &|x| super::backdrops::ellipse(c, vec2(0.62 * wide + size, 1.3 * size) * (0.4 + 0.9 * x) * u, 24));
        cx.line(Face::Bold, title, vec2(0.0, 0.62 * cx.half.y), [size, 1.0, 0.0, 0.5], sung);
        singer(cx, Face::Bold, s.artist, 0.62 * cx.half.y + size * 0.95, size * 0.5);
    } else {
        [burst, skyline, strings, rows][(first + done + spell as usize) % 4](cx, s);
    }
    cx.fade = shows;
    let past = rgb(cx.look.past);
    if !s.status.is_empty() {
        cx.line(Face::Bold, s.status, vec2(0.0, 448.0), [40.0, 1.0, 0.0, 0.5], past);
    } else if next < f32::MAX {
        // (Three dots fill, a second each, as the words come.)
        for k in 0..3 {
            let full = (3.4 - (next - cx.t) - k as f32).clamp(0.0, 1.0);
            let dot = circle(cx.on(vec2((k as f32 - 1.0) * 58.0, 448.0)), (11.0 + 6.0 * smooth(full) + 3.0 * cx.kick) * cx.u);
            cx.out.fill(&dot, holo::a(holo::mix(holo::mix(past, rgb(cx.look.ground), 0.55), rgb(cx.look.sung), full), shows));
        }
    }
}
