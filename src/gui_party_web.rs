//! Loser (Tame Impala): a comic over a city's rooftops at dusk. The backdrop is a dusk sky, a
//! skyline of rooftops along the lower edge, still web strands in the top corners and a barely
//! seen Ben-Day halftone in the shadows; nothing of it moves but a slow breath of the dusk.
//! The words are condensed capitals: in a verse each line stands in an angled caption box (paper
//! white, a hard crimson shadow), in a chorus they are borderless paper-white print with a
//! cobalt extrusion. A strong word is printed out of register, red and cyan, never jittering.

use super::super::draw::circle;
use super::backdrops::ellipse;
use super::rock::laid;
use super::*;
use crate::party_styles::Part;

const CYAN: Color32 = Color32::from_rgb(0x28, 0xD0, 0xF0);
/// The panel grid's tilt, the same for every box and every word (radians).
const TILT: f32 = -0.035;

/// The rooftops' silhouette: building `i` of a row standing `gap` apart, as its width and its height (units above the floor), the same at every frame.
fn building(i: usize, salt: u32, wide: f32, high: f32) -> (f32, f32) {
    (wide * (0.7 + 0.9 * rnd(i, salt)), high * (0.35 + 0.65 * rnd(i, salt + 1)))
}

/// One row of rooftops from edge to edge: filled blocks on `floor`, each with a cornice ledge,
/// and on some a water tower on stilts, a fire escape down the face or an antenna, in `colour`.
fn row(cx: &mut Cx, floor: f32, wide: f32, high: f32, salt: u32, colour: Color32, drift: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let iron = holo::mix(colour, rgb(cx.look.sung), 0.16);
    let (mut x, mut i) = (-half.x - 60.0 + drift, 0);
    while x < half.x + 60.0 {
        let (w, h) = building(i, salt, wide, high);
        let (l, r, top) = (x, x + w, floor - h);
        let c = (l + r) / 2.0;
        let quad = |l: f32, r: f32, a: f32, b: f32| [mid + vec2(l, a) * u, mid + vec2(r, a) * u, mid + vec2(r, b) * u, mid + vec2(l, b) * u];
        cx.out.fill(&quad(l, r, top, half.y + 40.0), colour);
        // (The ledge: a cornice a little wider than the wall.)
        cx.out.fill(&quad(l - 3.0, r + 3.0, top - 5.0, top), colour);
        let k = rnd(i, salt + 2);
        if k < 0.24 {
            // (A water tower: a banded tank under a cone on four braced stilts.)
            let (tw, th, leg) = (w * 0.26, high * 0.16, high * 0.14);
            let base = top - leg;
            cx.out.fill(&quad(c - tw, c + tw, base - th, base), colour);
            cx.out.fill(&[mid + vec2(c - tw * 1.12, base - th) * u, mid + vec2(c + tw * 1.12, base - th) * u, mid + vec2(c, base - th * 1.9) * u], colour);
            for s in [-0.85f32, -0.28, 0.28, 0.85] {
                cx.out.stroke(&[mid + vec2(c + tw * s, base) * u, mid + vec2(c + tw * s, top - 5.0) * u], false, 2.0 * u, colour);
            }
            cx.out.stroke(&[mid + vec2(c - tw * 0.85, base) * u, mid + vec2(c + tw * 0.85, top - 5.0) * u], false, 1.2 * u, colour);
            cx.out.stroke(&[mid + vec2(c + tw * 0.85, base) * u, mid + vec2(c - tw * 0.85, top - 5.0) * u], false, 1.2 * u, colour);
            for band in [0.33f32, 0.66] {
                cx.out.stroke(&[mid + vec2(c - tw, base - th * band) * u, mid + vec2(c + tw, base - th * band) * u], false, 1.4 * u, iron);
            }
        } else if k < 0.42 {
            // (An antenna with a crossbar.)
            let a = c + w * (rnd(i, salt + 3) - 0.5) * 0.4;
            cx.out.stroke(&[mid + vec2(a, top - 5.0) * u, mid + vec2(a, top - high * 0.3) * u], false, 2.2 * u, colour);
            cx.out.stroke(&[mid + vec2(a - 14.0, top - high * 0.22) * u, mid + vec2(a + 14.0, top - high * 0.22) * u], false, 1.6 * u, colour);
        } else if k < 0.5 {
            cx.out.fill(&quad(l + w * 0.1, l + w * 0.4, top - high * 0.07, top), colour);
        }
        if rnd(i, salt + 5) < 0.45 && h > high * 0.45 {
            // (A fire escape: landings with a stair zigzagging between them, in iron.)
            let (xa, xb) = (l + w * 0.2, r - w * 0.2);
            let step = (h * 0.2).min(36.0);
            for n in 0..3 {
                let y = top + 22.0 + step * n as f32;
                cx.out.stroke(&[mid + vec2(xa, y) * u, mid + vec2(xb, y) * u], false, 1.8 * u, iron);
                cx.out.stroke(&[mid + vec2(xa, y - 9.0) * u, mid + vec2(xb, y - 9.0) * u], false, 0.8 * u, iron);
                let (from, to) = if n % 2 == 0 { (xb, xa) } else { (xa, xb) };
                cx.out.stroke(&[mid + vec2(from, y) * u, mid + vec2(to, y + step) * u], false, 1.2 * u, iron);
            }
        }
        x = r + wide * 0.04 * rnd(i, salt + 4);
        i += 1;
    }
}

/// An art-deco spire: stepped tiers narrowing to a needle, standing at `x` on `floor` and `high`
/// tall.
fn spire(cx: &mut Cx, x: f32, floor: f32, high: f32, colour: Color32) {
    let (mid, u) = (cx.mid, cx.u);
    let mut y = floor + 80.0;
    for (w, rise) in [(0.2f32, 0.5f32), (0.14, 0.7), (0.095, 0.84), (0.055, 0.94)] {
        let (side, top) = (w * high, floor - rise * high);
        cx.out.fill(&[mid + vec2(x - side, top) * u, mid + vec2(x + side, top) * u, mid + vec2(x + side, y) * u, mid + vec2(x - side, y) * u], colour);
        y = top;
    }
    let tip = floor - 1.18 * high;
    cx.out.fill(&[mid + vec2(x - 0.04 * high, y) * u, mid + vec2(x + 0.04 * high, y) * u, mid + vec2(x, tip) * u], colour);
    cx.out.stroke(&[mid + vec2(x, tip) * u, mid + vec2(x, tip - 0.16 * high) * u], false, 2.0 * u, colour);
}

/// A web in a corner: strands out of it and silk between the strands, hairlines that keep still.
fn web(cx: &mut Cx, corner: Vec2, towards: Vec2, reach: f32, alpha: f32) {
    let (mid, u) = (cx.mid, cx.u);
    let colour = holo::a(rgb(cx.look.sung), alpha);
    let spokes = [-0.12f32, 0.2, 0.5, 0.82, 1.1];
    let at = |s: f32, d: f32| corner + Rot2::from_angle((s - 0.55) * std::f32::consts::FRAC_PI_2 * 0.9) * towards * d;
    for s in spokes {
        cx.out.stroke(&[mid + corner * u, mid + at(s, reach) * u], false, 1.4 * u, colour);
    }
    for (n, d) in [0.16f32, 0.3, 0.46, 0.64, 0.84].into_iter().enumerate() {
        // (Each ring of silk sags between the strands.)
        let line: Vec<Pos2> = spokes.windows(2).flat_map(|w| (0..=4).map(move |k| (w[0], w[1], k as f32 / 4.0))).map(|(a, b, k)| {
            let p = at(a + (b - a) * k, reach * d);
            mid + (p - (p - corner) * 0.12 * (k * (1.0 - k)) * 4.0 * (1.0 + n as f32 * 0.1)) * u
        }).collect();
        cx.out.stroke(&line, false, 1.1 * u, holo::a(colour, 0.7));
    }
}

/// The dusk: ink sky into cobalt, a thin crimson glow along the horizon that breathes with the
/// clock, two rows of New York rooftops (the far one lighter) with an art-deco spire, the corners'
/// webs and the Ben-Day halftone in the lower sky and the shadows. Between the sung words the
/// title stands in a comic caption box.
pub(super) fn rooftops(cx: &mut Cx) {
    let (mid, half, u, t) = (cx.mid, cx.half, cx.u, cx.t);
    let (ink, cobalt, crimson) = (rgb(cx.look.ground), rgb(cx.look.depth), rgb(cx.look.past));
    let breath = 0.9 + 0.1 * (t * 0.25).sin();
    let floor = half.y * 0.84;
    cx.ground(ink);
    // (Sky: ink high, cobalt low, no other hue.)
    let sky = [ink, holo::mix(ink, cobalt, 0.4), holo::mix(ink, cobalt, 0.85), holo::mix(cobalt, ink, 0.1)];
    let top = -half.y;
    cx.out.net(2, 4, &|x, y| (mid + vec2((x * 2.0 - 1.0) * half.x, top + y * (floor + 20.0 - top)) * u, sky[(y * 3.0).round() as usize]));
    // (The crimson horizon glow: a thin band low along the roofs.)
    let c = mid + vec2(0.0, floor - half.y * 0.12) * u;
    cx.out.haze(holo::a(crimson, 0.2 * breath), &|x| ellipse(c, vec2(half.x * 1.1, half.y * 0.1) * (0.3 + 0.7 * x) * u, 28));
    let far = holo::mix(ink, cobalt, 0.3);
    let near = holo::mix(ink, cobalt, 0.08);
    // (The far row creeps a little: a parallax of the clock, a unit in a minute.)
    row(cx, floor - half.y * 0.07, half.x * 0.12, half.y * 0.3, 11, far, -t * 0.02);
    spire(cx, half.x * 0.84, floor - half.y * 0.06, half.y * 0.34, holo::mix(far, near, 0.5));
    row(cx, floor + half.y * 0.1, half.x * 0.16, half.y * 0.26, 29, near, 0.0);
    // (Ben-Day dots: ink ones in the lower half of the sky, growing towards the roofs, and pale
    // cobalt ones in the shadows below them; still and subtle.)
    let pitch = (half.y * 0.05).max(16.0);
    let mut y = 0.0;
    while y < half.y {
        let sky_part = y < floor - half.y * 0.1;
        let size = pitch * 0.3 * if sky_part { (y / floor).clamp(0.0, 1.0) } else { ((y - floor) / (half.y - floor)).clamp(0.2, 1.0) };
        let colour = if sky_part { holo::a(ink, 0.3) } else { holo::a(holo::mix(cobalt, rgb(cx.look.sung), 0.2), 0.28) };
        let row = ((y / pitch).round() as i32).rem_euclid(2) as f32;
        let mut x = -half.x + pitch * 0.5 * row;
        while x < half.x {
            if size > 1.0 {
                cx.out.fill(&circle(mid + vec2(x, y) * u, size * u), colour);
            }
            x += pitch;
        }
        y += pitch * 0.5;
    }
    let reach = half.x.min(half.y * 1.6) * 0.75;
    web(cx, vec2(-half.x - 2.0, -half.y - 2.0), vec2(1.0, 0.4), reach, 0.85);
    web(cx, vec2(half.x + 2.0, -half.y - 2.0), vec2(-1.0, 0.4), reach, 0.85);
    // (The title card: while nothing is sung the title stands in a caption box, paper with a hard
    // crimson shadow, on the same tilted grid as the verses.)
    let free = match cx.score.part(t) {
        Part::Verse | Part::Chorus => 0.0,
        _ => super::kit::feel(cx).free,
    };
    if free > 0.01 && !cx.title.is_empty() {
        let title = cx.title.to_uppercase();
        let width = text(Face::Narrow, &title).width.max(0.5);
        let size = (0.26 * half.y).min(half.x * 1.2 / width);
        let (w, pad) = (width * size, 0.28 * size);
        let turn = Rot2::from_angle(TILT);
        let place = |v: Vec2| mid + (turn * v + vec2(0.0, -0.05 * half.y)) * u;
        let rect = |dx: f32| [vec2(-w / 2.0 - pad + dx, -0.6 * size + dx), vec2(w / 2.0 + pad + dx, -0.6 * size + dx), vec2(w / 2.0 + pad + dx, 0.6 * size + dx), vec2(-w / 2.0 - pad + dx, 0.6 * size + dx)].map(place);
        cx.out.fill(&rect(0.12 * size), holo::a(crimson, 0.95 * free));
        cx.out.fill(&rect(0.0), holo::a(rgb(cx.look.sung), 0.97 * free));
        cx.out.stroke(&rect(0.0), true, 2.2 * u, holo::a(ink, free));
        let word = text(Face::Narrow, &title);
        let d = 0.045 * size;
        for (dx, dy, c) in [(-d, -d * 0.6, crimson), (d, d * 0.6, CYAN), (0.0, 0.0, ink)] {
            cx.out.word(&word, size * u, holo::a(c, free), Blur::None, &|_, _| Some(STILL), &|v: Vec2| Some(place(vec2(dx, dy) + v * size)));
        }
    }
}

/// A phrase: condensed comic capitals on a tilted panel grid. A verse sits in a caption box, a
/// chorus is printed bare with a cobalt extrusion; a strong word is out of register, red and cyan.
pub(super) fn comic(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (paper, crimson, cobalt, ink) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.depth), rgb(cx.look.ground));
    let boxed = !p.chorus;
    let laid = laid(cx, phrase, Face::Narrow, true, [(half.x * 1.3).min(1400.0), (half.y * 0.62).min(560.0), 1.05, -half.y * 0.1], None);
    let turn = Rot2::from_angle(TILT);
    let (mut high, mut low, mut left, mut right, mut big) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN, 0.0f32);
    for l in &laid {
        let [up, down] = l.text.reach();
        (high, low, big) = (high.min(l.at.y - up * l.size), low.max(l.at.y + down * l.size), big.max(l.size));
        (left, right) = (left.min(l.at.x - l.text.width * l.size / 2.0), right.max(l.at.x + l.text.width * l.size / 2.0));
    }
    if laid.is_empty() {
        return;
    }
    let centre = vec2((left + right) / 2.0, (high + low) / 2.0);
    let place = move |v: Vec2| mid + (centre + turn * (v - centre)) * u;
    // (The panel turns in from the left like a page: the box wipes open, the bare print slides in.)
    let open = smooth((t - p.from + 0.25) / 0.35);
    if boxed {
        let pad = 0.28 * big;
        let (l, r) = (left - pad, left - pad + (right - left + 2.0 * pad) * open);
        let (a, b) = (high - pad * 0.7, low + pad * 0.7);
        let rect = |dx: f32| [vec2(l + dx, a + dx), vec2(r + dx, a + dx), vec2(r + dx, b + dx), vec2(l + dx, b + dx)].map(&place);
        cx.out.fill(&rect(0.12 * big), holo::a(crimson, 0.95 * fade));
        cx.out.fill(&rect(0.0), holo::a(paper, 0.96 * fade));
        cx.out.stroke(&rect(0.0), true, 2.2 * u, holo::a(ink, fade));
    } else {
        // (A scrim of ink so the print reads over the roofs.)
        let c = mid + centre * u;
        cx.out.haze(holo::a(ink, 0.3 * fade * open), &|x| ellipse(c, vec2((right - left) * 0.62 + 80.0, (low - high) * 0.7 + 60.0) * (0.4 + 0.7 * x) * u, 28));
    }
    for l in &laid {
        let w = &score.words[l.j];
        let since = t - w.from;
        let (size, now) = (l.size, l.j == word);
        let slide = if boxed { 0.0 } else { (1.0 - open) * -0.5 * size };
        let onto = |dx: f32, dy: f32| move |v: Vec2| Some(place(l.at + vec2(slide + dx, dy) + v * size));
        if since < 0.0 {
            // (The words to come: cobalt-grey in a box, paper at 60% in print.)
            let colour = if boxed { holo::mix(paper, cobalt, 0.7) } else { paper };
            cx.out.word(&l.text, size * u, holo::a(colour, (if boxed { 0.9 } else { 0.65 }) * fade * open), Blur::None, &|_, _| Some(STILL), &onto(0.0, 0.0));
            continue;
        }
        let e = smooth(since / 0.2);
        if !boxed {
            cx.out.word(&l.text, size * u, holo::a(cobalt, 0.9 * fade * e), Blur::None, &|_, _| Some(STILL), &onto(0.05 * size, 0.07 * size));
        }
        if w.strong || (now && !boxed) {
            // (Out of register: the red plate left and up, the cyan one right and down, still.)
            let d = 0.045 * size;
            for (dx, dy, c) in [(-d, -d * 0.6, crimson), (d, d * 0.6, CYAN)] {
                cx.out.word(&l.text, size * u, holo::a(c, 0.85 * fade * e), Blur::None, &|_, _| Some(STILL), &onto(dx, dy));
            }
        }
        let colour = match (boxed, now) {
            (true, true) => crimson,
            (true, false) => ink,
            (false, true) => paper,
            (false, false) => paper,
        };
        let colour = if w.strong && boxed && now { ink } else { colour };
        cx.out.word(&l.text, size * u, holo::a(colour, (0.3 + 0.7 * e) * fade), Blur::None, &|_, _| Some(STILL), &onto(0.0, 0.0));
    }
}
