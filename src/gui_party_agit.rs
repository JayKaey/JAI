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

/// Narrow capitals along a steep diagonal, each row on one black banner pasted on the cream
/// paper: the words to come stand at two fifths of the paper's light and are lit in turn as they
/// are sung. A thin red rule under each row grows with the sung word. The line leans one way, the
/// next the other.
pub(super) fn diagonal(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let (ink, red, paper) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.ground));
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
    // (A little steeper in the chorus; the lean changes with every line.)
    let lean = (if p.chorus { 0.52 } else { 0.46 } + 0.1 * rnd(phrase, 5)) * if phrase % 2 == 0 { -1.0 } else { 1.0 };
    let (sin, cos) = lean.sin_cos();
    let turn = |v: Vec2| vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos);
    let cap = text(face, "H").reach();
    let (low, top) = (laid.iter().map(|l| l.at.y + l.size * (cap[1] + 0.75)).fold(f32::MIN, f32::max), laid.iter().map(|l| l.at.y - l.size * (cap[0] + 0.32)).fold(f32::MAX, f32::min));
    let reach = laid.iter().map(|l| l.at.x.abs() + l.text.width * l.size / 2.0 + 0.45 * l.size).fold(0.0, f32::max);
    let (bx, by) = (reach * cos + low.max(-top) * sin.abs(), reach * sin.abs() + low.max(-top) * cos);
    let fit = (0.86 * half.x / bx.max(1.0)).min(0.86 * half.y / by.max(1.0)).min(1.0);
    let to = |v: Vec2| mid + turn(v * fit) * u;
    // (The line comes in over a quarter of a second.)
    let arrive = smooth((t - p.from) / 0.25) * fade;
    for row in 0..=laid.last().map_or(0, |l| l.row) {
        let words: Vec<&Slab> = laid.iter().filter(|l| l.row == row).collect();
        let (first, last, size) = (words[0], words[words.len() - 1], words[0].size);
        // (One seamless strip, a thin margin round the words.)
        let (left, right) = (first.at.x - first.text.width * first.size / 2.0 - 0.3 * size, last.at.x + last.text.width * last.size / 2.0 + 0.3 * size);
        let bar_h = (cap[0] + cap[1] + 0.32) * size;
        let corners = |dx: f32, dy: f32| [(left, -1.0), (right, -1.0), (right, 1.0), (left, 1.0)].map(|(x, sy)| to(vec2(x + dx, first.at.y + sy * bar_h / 2.0 + dy)));
        cx.out.fill(&corners(0.07 * size, 0.07 * size), holo::a(Color32::BLACK, 0.16 * arrive));
        cx.out.fill(&corners(0.0, 0.0), holo::a(ink, arrive));
        // (The rule under the strip: from its start to the sung word, in the poster's one red.)
        let Some(sung) = words.iter().filter(|l| t >= score.words[l.j].from).last() else { continue };
        let w = &score.words[sung.j];
        let on_it = if t < w.to { smooth((t - w.from) / (w.to - w.from).max(0.05)) } else { 1.0 };
        let (a, b) = (sung.at.x - sung.text.width * sung.size / 2.0 - 0.3 * size, sung.at.x + sung.text.width * sung.size / 2.0 + 0.3 * size);
        let y = first.at.y + bar_h / 2.0 + 0.14 * size;
        cx.out.fill(&rod(to(vec2(left, y)), to(vec2(mix(a, b, on_it), y)), 0.05 * size * fit * u), holo::a(red, 0.95 * arrive));
    }
    for l in &laid {
        let w = &score.words[l.j];
        // (Lit over a quarter of a second as it is sung; a little dimmer once it is past.)
        let lit = smooth((t - w.from) / 0.25);
        let done = smooth((t - w.to) / 0.4);
        let alpha = (0.4 + 0.6 * lit) * (1.0 - 0.2 * done);
        cx.out.word(&l.text, l.size * fit * u, holo::a(paper, alpha * arrive), Blur::None, &|_, _| Some(STILL), &|v| Some(to(l.at + v * l.size)));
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

/// The song's strength (0-1): a fast intro, quiet verses, a loud chorus, a long break full. It
/// is averaged over about three seconds, so the wedges swell and ebb and never jump.
fn push(cx: &Cx) -> f32 {
    let at = |t: f32| match cx.score.part(t) {
        Part::Intro { .. } => 0.6,
        Part::Verse => 0.35,
        Part::Chorus => 1.0,
        Part::Break { long, .. } => if long > 6.0 { 0.9 } else { 0.5 },
        Part::Outro { since } => 0.4 * (1.0 - since / 6.0).max(0.0),
    };
    (0..9).map(|k| at(cx.t + (k as f32 - 4.0) * 0.4)).sum::<f32>() / 9.0
}

/// A cream poster: big diagonal wedges of red and of pale ink with black edges, a field of
/// halftone dots round one corner, crop marks and registration marks at the edges. The whole
/// composition turns slowly to a new angle at each new section; in a long break a fan of rays
/// comes in and sways by the clock.
pub(super) fn agitprop(cx: &mut Cx) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let (ink, red, paper) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.ground));
    let part = cx.score.part(t);
    let strong = push(cx);
    // (The intro leaves the angle alone: the first section starts the turning from there.)
    let (n, since) = match part {
        Part::Intro { .. } => (0, 0.0),
        _ => { let (n, from) = section(cx, t); (n, t - from) }
    };
    let turned = n.saturating_sub(1) as f32 + smooth(since / 5.0);
    let a0 = 0.45 + turned * 0.55;
    // (Two big red wedges, one pale with black edges, a thin red one.)
    let fresh = 0.6 - 0.16 * strong;
    let body = 0.6 + 0.4 * strong;
    wedge(cx, a0, fresh, 420.0 + 260.0 * strong, red, None, body);
    wedge(cx, a0 + PI * 0.93, fresh + 0.12, 380.0, holo::mix(paper, ink, 0.2), Some(ink), body);
    wedge(cx, a0 + 2.1, 0.75, 90.0 + 50.0 * strong, red, None, body);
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
            let size = pitch * 0.46 * (1.0 - d / reach).powf(0.8);
            if size > 1.0 {
                cx.out.fill(&haze_ring(mid + at * u, size * u), holo::a(ink, 0.5));
            }
        }
    }
    // (A long break: a fan of thin rays that sway slowly, kept to the edges.)
    if let Part::Break { long, into } = part {
        let come = if long > 6.0 { smooth(into / 1.5) * smooth((long - into) / 1.5) } else { 0.0 };
        if come > 0.0 {
            for i in 0..10 {
                let loud = 0.5 + 0.5 * (t * 0.25 + i as f32 * 0.7).sin();
                wedge(cx, a0 + i as f32 * TAU / 10.0 + 0.3, 0.95 - 0.25 * loud, 46.0, red, None, 0.9 * come);
            }
        }
    }
    // (Crop marks at the four corners of a sheet, a registration mark at top and bottom.)
    let (inset, long) = (vec2(half.x * 0.94, half.y * 0.92), half.y * 0.07);
    for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let c = inset * vec2(sx, sy);
        cx.out.stroke(&[mid + (c - vec2(sx * long, 0.0)) * u, mid + c * u, mid + (c - vec2(0.0, sy * long)) * u], false, 2.0 * u, holo::a(ink, 0.55));
    }
    for sy in [-1.0f32, 1.0] {
        let c = mid + vec2(0.0, sy * inset.y) * u;
        cx.out.stroke(&circle(c, long * 0.3 * u), true, 1.6 * u, holo::a(ink, 0.5));
        cx.out.stroke(&[c - vec2(long * 0.5, 0.0) * u, c + vec2(long * 0.5, 0.0) * u], false, 1.6 * u, holo::a(ink, 0.5));
        cx.out.stroke(&[c - vec2(0.0, long * 0.5) * u, c + vec2(0.0, long * 0.5) * u], false, 1.6 * u, holo::a(ink, 0.5));
    }
}
