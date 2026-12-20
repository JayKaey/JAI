//! Take Me Out's own show (`party_shows`): its style and what stands behind it.

use super::super::draw::{haze_ring, rod};
use super::*;
use crate::party_styles::Part;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;

/// A word of the phrase: which word of the song it is, its letters, where its middle stands in
/// the turned block (units, before it is turned), how large it is, and its row.
struct Slab {
    j: usize,
    text: Rc<Text>,
    at: Vec2,
    size: f32,
    row: usize,
}

/// Black letters on a light colour, white ones on a dark one.
fn ink_on(ground: Color32) -> Color32 {
    if u32::from(ground.r()) * 3 + u32::from(ground.g()) * 6 + u32::from(ground.b()) > 1300 { Color32::BLACK } else { Color32::WHITE }
}

/// Narrow capitals along a steep diagonal, each word slammed onto a bar: cream while it is sung,
/// red after it. A thin arrow under each row grows with the sung word and ends in a point; a dot
/// marks where it began. The line leans one way, the next the other, the chorus steeper.
pub(super) fn diagonal(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let (cream, red, ground, next) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.ground), rgb(cx.look.next));
    let face = cx.face();
    let said: Vec<String> = score.words[p.first..p.first + p.n].iter().map(|w| w.text.to_uppercase()).collect();
    let words: Vec<&str> = said.iter().map(String::as_str).collect();
    let (wide, high) = ((half.x * 1.5).min(1500.0), (half.y * 1.1).min(900.0));
    let mut laid = Vec::with_capacity(words.len());
    for (row, (range, size, y)) in block(face, &words, wide, high, 1.7).into_iter().enumerate() {
        let full = text(face, &words[range.clone()].join(" ")).width;
        for i in range.clone() {
            let own = text(face, words[i]);
            let x = (text(face, &words[range.start..=i].join(" ")).width - (own.width + full) / 2.0) * size;
            laid.push(Slab { j: p.first + i, text: own, at: vec2(x, y), size, row });
        }
    }
    // (Steeper in the chorus; the lean changes with every line.)
    let lean = (if p.chorus { 0.62 } else { 0.46 } + 0.1 * rnd(phrase, 5)) * if phrase % 2 == 0 { -1.0 } else { 1.0 };
    let (sin, cos) = lean.sin_cos();
    let turn = |v: Vec2| vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
    let dir = turn(vec2(1.0, 0.0));
    let cap = text(face, "H").reach();
    let (low, top) = (laid.iter().map(|l| l.at.y + l.size * (cap[1] + 0.75)).fold(f32::MIN, f32::max), laid.iter().map(|l| l.at.y - l.size * (cap[0] + 0.32)).fold(f32::MAX, f32::min));
    let reach = laid.iter().map(|l| l.at.x.abs() + l.text.width * l.size / 2.0 + 0.45 * l.size).fold(0.0, f32::max);
    let (bx, by) = (reach * cos + low.max(-top) * sin.abs(), reach * sin.abs() + low.max(-top) * cos);
    let fit = (0.86 * half.x / bx.max(1.0)).min(0.86 * half.y / by.max(1.0)).min(1.0);
    let to = |v: Vec2| mid + turn(v * fit) * u;
    let mut shock = 0.0f32;
    for l in &laid {
        let (w, size) = (&score.words[l.j], l.size * fit);
        let since = t - w.from;
        let (bar_w, bar_h) = (l.text.width * l.size + 0.28 * l.size, (cap[0] + cap[1] + 0.32) * l.size);
        let centre = l.at;
        let corners = |c: Vec2, grown: f32| [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(sx, sy)| to(c + vec2(sx * bar_w * grown / 2.0, sy * bar_h / 2.0)));
        if since < 0.0 {
            let ring = corners(centre, 1.0);
            let come = smooth((t - p.from) / 0.25) * fade;
            cx.out.stroke(&ring, true, 1.6 * u, holo::a(next, 0.7 * come));
            cx.out.outline(&l.text, size * u, holo::a(next, 0.5 * come), 1.2 * u, 1.0, &|v| Some(to(l.at + v * l.size)));
            continue;
        }
        // (Slammed on from the side along the row: the bar first, the letters a beat after.)
        let s = (since / 0.1).min(1.0);
        let slide = (1.0 - s).powi(3);
        shock = shock.max((1.0 - since / 0.12).max(0.0).powi(2));
        let gone = smooth((t - w.to + 0.02) / 0.15);
        let (bar, letters) = (holo::mix(cream, red, gone), holo::mix(ink_on(cream), ink_on(red), gone));
        let c = centre - vec2(1.3 * l.size * slide, 0.0);
        let ring = corners(c, 1.0);
        let drop = (vec2(0.07, 0.07) * l.size + vec2(0.25, 0.0) * l.size * slide) * fit;
        let shade: Vec<Pos2> = ring.iter().map(|q| *q + turn(drop) * u).collect();
        cx.out.fill(&shade, holo::a(Color32::BLACK, 0.55 * fade));
        cx.out.fill(&ring, holo::a(bar, fade));
        let c2 = centre - vec2(0.9 * l.size * slide.powi(2), 0.0);
        cx.out.word(&l.text, size * u, holo::a(letters, fade * smooth(since / 0.05)), Blur::None, &|_, _| Some(STILL), &|v| Some(to(c2 + v * l.size)));
        // (The bar's white edge, thin, as of a plate pasted down.)
        cx.out.stroke(&ring, true, 1.4 * u, holo::a(holo::mix(ground, Color32::WHITE, 0.55), 0.6 * fade));
    }
    // (A row's arrow: from a dot at the row's start under the row to a point at the sung word.)
    for row in 0..=laid.last().map_or(0, |l| l.row) {
        let words: Vec<&Slab> = laid.iter().filter(|l| l.row == row).collect();
        let (first, size) = (words[0], words[0].size);
        let begun = words.iter().filter(|l| t >= score.words[l.j].from).last();
        let Some(last) = begun else { continue };
        let w = &score.words[last.j];
        let on_it = if t < w.to { smooth((t - w.from) / (w.to - w.from).max(0.05)) } else { 1.0 };
        let left = first.at.x - first.text.width * first.size / 2.0 - 0.14 * first.size;
        let (a, b) = (last.at.x - last.text.width * last.size / 2.0 - 0.14 * last.size, last.at.x + last.text.width * last.size / 2.0 + 0.14 * last.size);
        let end = mix(a, b, on_it);
        let y = first.at.y + (cap[1] + 0.32) * size + 0.2 * size;
        let (tail, tip) = (to(vec2(left, y)), to(vec2(end, y)));
        let thick = 0.05 * size * fit * u;
        cx.out.fill(&rod(tail, tip, thick), holo::a(cream, 0.9 * fade));
        cx.out.fill(&circle(tail, 0.1 * size * fit * u), holo::a(red, fade));
        let (head, side) = (0.22 * size * fit * u, vec2(-dir.y, dir.x));
        cx.out.fill(&[tip + dir * head * 1.3, tip - dir * head * 0.2 + side * head * 0.7, tip - dir * head * 0.2 - side * head * 0.7], holo::a(cream, fade));
    }
    // (The whole picture takes the blow, along the lean.)
    if shock > 0.0 {
        let by = dir * 6.0 * shock * u;
        cx.out.sway(&|q| q + by);
    }
}

/// How many sections of the song have begun by `t` (a verse, a chorus, or a stretch after a long
/// pause), and when the last began.
fn section(cx: &Cx, t: f32) -> (usize, f32) {
    let ps = &cx.score.phrases;
    ps.iter().enumerate().filter(|(i, p)| p.from <= t && (*i == 0 || p.chorus != ps[i - 1].chorus || p.from - ps[i - 1].until > 3.0)).fold((0, 0.0), |(n, _), (_, p)| (n + 1, p.from))
}

/// A wedge pointing at the middle from `angle` (the way round a clock runs), its point `apex` out
/// from the middle across (`half` of the screen) and its base `wide` across far beyond the edge;
/// clearest where it leaves the screen.
fn wedge(cx: &mut Cx, angle: f32, apex: f32, wide: f32, colour: Color32, edge: Option<Color32>, body: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let dir = Vec2::angled(angle);
    let side = vec2(-dir.y, dir.x);
    let far = half.length() * 1.5;
    let tip = dir * apex * half.length();
    cx.out.net(3, 6, &|a, b| {
        (mid + (tip + (dir * far - tip) * b + side * (a * 2.0 - 1.0) * wide * b) * u, holo::a(colour, (0.15 + 0.85 * b.powf(0.9)) * body))
    });
    if let Some(edge) = edge {
        for sign in [-1.0f32, 1.0] {
            let end = dir * far + side * wide * sign;
            cx.out.stroke(&[mid + tip * u, mid + end * u], false, 2.0 * u, holo::a(edge, 0.55));
        }
    }
}

/// The song's strength (0-1): a fast intro, quiet verses, a loud chorus, a long break full.
fn push(cx: &Cx) -> f32 {
    match cx.score.part(cx.t) {
        Part::Intro { .. } => 0.6,
        Part::Verse => 0.35,
        Part::Chorus => 1.0,
        Part::Break { long, .. } => if long > 6.0 { 0.9 } else { 0.5 },
        Part::Outro { since } => 0.4 * (1.0 - since / 6.0).max(0.0),
    }
}

/// Big diagonal wedges of red and of dark with cream edges, rings and a red disc, a field of
/// halftone dots round one corner, crop marks and registration marks at the edges. The whole
/// composition turns a notch at each new section (quick ticks through the intro); in a long break
/// it sweeps round, with a fan of rays that follow the music.
pub(super) fn agitprop(cx: &mut Cx) {
    let (mid, u, half, t, kick) = (cx.mid, cx.u, cx.half, cx.t, cx.kick);
    let (cream, red, ground) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.ground));
    let part = cx.score.part(t);
    let strong = push(cx);
    let (n, since) = match part {
        Part::Intro { .. } => ((t / 0.6) as usize, t % 0.6),
        _ => { let (n, from) = section(cx, t); (n, t - from) }
    };
    let turned = n.saturating_sub(1) as f32 + spring(since, 0.5, if matches!(part, Part::Intro { .. }) { 1.0 } else { 0.85 });
    let sweep = if let Part::Break { long, into } = part { if long > 6.0 { into * 0.09 } else { 0.0 } } else { 0.0 };
    let a0 = 0.45 + turned * 0.55 + sweep;
    // (Two big red wedges, one dark with cream edges, a thin red one.)
    let (fresh, kicked) = (0.6 - 0.16 * strong, 1.0 + 0.06 * kick);
    let body = 0.6 + 0.4 * strong;
    wedge(cx, a0, fresh * kicked, 420.0 + 260.0 * strong, red, None, body);
    wedge(cx, a0 + PI * 0.93, (fresh + 0.12) * kicked, 380.0, holo::mix(ground, cream, 0.2), Some(cream), body);
    wedge(cx, a0 + 2.1, 0.75, 90.0 + 50.0 * strong, red, None, body);
    // (A ring and a red disc where the first wedge leaves the screen's side.)
    let ring_at = Vec2::angled(a0 + 1.15) * vec2(half.x * 0.8, half.y * 0.82);
    let r = half.y * (0.2 + 0.06 * strong);
    cx.out.stroke(&circle(mid + ring_at * u, r * u), true, 3.0 * u, holo::a(cream, 0.4 + 0.3 * strong));
    cx.out.fill(&circle(mid + (ring_at + Vec2::angled(a0 + 1.15 + PI) * r * 0.55) * u, r * 0.28 * u), holo::a(red, 0.95));
    // (Halftone dots round the corner opposite, small where they are far from it.)
    let corner = Vec2::angled(a0 + 1.15 + PI) * vec2(half.x * 1.02, half.y * 1.02);
    let (pitch, reach) = (half.y * 0.055, half.y * (0.55 + 0.25 * strong));
    for gy in -30i32..=30 {
        for gx in -30i32..=30 {
            let at = corner + vec2((gx as f32 + if gy % 2 == 0 { 0.0 } else { 0.5 }) * pitch, gy as f32 * pitch * 0.87);
            let d = (at - corner).length();
            if d > reach || at.x.abs() > half.x - 9.0 || at.y.abs() > half.y - 9.0 {
                continue;
            }
            let size = pitch * 0.46 * (1.0 - d / reach).powf(0.8) * (1.0 + 0.3 * kick);
            if size > 1.0 {
                cx.out.fill(&haze_ring(mid + at * u, size * u), holo::a(cream, 0.5));
            }
        }
    }
    // (A long break: a fan of thin rays that rise and fall with the music, kept to the edges.)
    if matches!(part, Part::Break { long, .. } if long > 6.0) {
        for i in 0..10 {
            let loud = cx.loud(i as f32 / 9.0);
            wedge(cx, a0 + i as f32 * TAU / 10.0 + 0.3, 0.95 - 0.25 * loud, 46.0, red, None, 0.9);
        }
    }
    // (Crop marks at the four corners of a sheet, a registration mark at top and bottom.)
    let (inset, long) = (vec2(half.x * 0.94, half.y * 0.92), half.y * 0.07);
    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let c = inset * vec2(sx, sy);
        cx.out.stroke(&[mid + (c - vec2(sx * long, 0.0)) * u, mid + c * u, mid + (c - vec2(0.0, sy * long)) * u], false, 2.0 * u, holo::a(cream, 0.55));
    }
    for sy in [-1.0f32, 1.0] {
        let c = mid + vec2(0.0, sy * inset.y) * u;
        cx.out.stroke(&circle(c, long * 0.3 * u), true, 1.6 * u, holo::a(cream, 0.5));
        cx.out.stroke(&[c - vec2(long * 0.5, 0.0) * u, c + vec2(long * 0.5, 0.0) * u], false, 1.6 * u, holo::a(cream, 0.5));
        cx.out.stroke(&[c - vec2(0.0, long * 0.5) * u, c + vec2(0.0, long * 0.5) * u], false, 1.6 * u, holo::a(cream, 0.5));
    }
}
