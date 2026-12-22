//! Back In Black's own show (`party_shows`): the inside of an iron suit's helmet. The visor boots
//! with the count-in and its arc reactor powers up coil by coil. Two scales on the rim track the
//! lines and words. The score runs along the brow. The visor projects the words in blue light
//! and red and gold armour by turns. While nothing is sung the reactor takes the
//! middle, large, with readings called out from it; after the last words the suit lands, vents,
//! and the visor goes to standby. Nothing moves with the beat: the sky drifts, the alignment ticks
//! turn a hair a second, and only the reactor's light gains a little on a heavy hit. All of it is a
//! function of the song's moment: a seek shows at once what belongs there.

use super::super::draw::haze_ring;
use super::backdrops::ellipse;
use super::kit::feel;
use super::rock::laid;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::{PI, TAU};

/// The visor's light (the reactor's #38E8FF, its #0B6EFF halo and #E8FFFF heart), the telemetry's
/// amber, the armour's red and gold, and the metals: titanium, gunmetal, copper and palladium.
const CYAN: Color32 = Color32::from_rgb(0x38, 0xE8, 0xFF);
const BLUE: Color32 = Color32::from_rgb(0x0B, 0x6E, 0xFF);
const ICE: Color32 = Color32::from_rgb(0xE8, 0xFF, 0xFF);
const AMBER: Color32 = Color32::from_rgb(0xFF, 0xB0, 0x20);
const ORANGE: Color32 = Color32::from_rgb(0xFF, 0x6A, 0x1A);
const CRIMSON: Color32 = Color32::from_rgb(0xB3, 0x12, 0x1B);
const GOLD: Color32 = Color32::from_rgb(0xE6, 0xB8, 0x5C);
const STEEL: Color32 = Color32::from_rgb(0x5E, 0x6E, 0x78);
const GUNMETAL: Color32 = Color32::from_rgb(0x1C, 0x22, 0x28);
const TITAN_DARK: Color32 = Color32::from_rgb(0x12, 0x17, 0x1C);
const TITAN_LIT: Color32 = Color32::from_rgb(0xA2, 0xAE, 0xB8);
const COPPER_DARK: Color32 = Color32::from_rgb(0x3E, 0x1C, 0x10);
const COPPER_LIT: Color32 = Color32::from_rgb(0xF4, 0xA0, 0x58);
const PALLADIUM: Color32 = Color32::from_rgb(0xAE, 0xB5, 0xBC);

/// Where the studio take's riff comes in before its first words (s), and when its visor starts to
/// go to standby after them.
const RIFF: f32 = 24.1;
const AFTER: f32 = 228.8;
/// The direction the reactor's metal is lit from: the upper left.
const LIGHT: f32 = -2.4;

/// Where the song stands for the suit.
struct Suit {
    /// When the riff comes in (s): the visor has booted by then.
    drop: f32,
    /// How hard the music hits now (0-1): only the reactor's light reads it.
    hit: f32,
    /// How much of each part it is now (they add up to 1): the intro, a verse, the climb to a
    /// chorus, a chorus, a solo, after the last words.
    parts: [f32; 6],
    /// How much nothing is sung now (0-1): the reactor takes the middle.
    free: f32,
    /// How much of the last chorus it is (0-1): overdrive.
    overdrive: f32,
    /// Seconds since the last words.
    since: Option<f32>,
    /// How far the visor has gone to standby (0-1).
    standby: f32,
}

fn suit(cx: &Cx) -> Suit {
    let (t, ph) = (cx.t, &cx.score.phrases);
    let mut f = feel(cx);
    let first = ph.first().map(|p| p.from);
    if first.is_none() {
        f.parts = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    }
    // (The studio take's words come 26.7 s in, give or take two: then its riff and its end are
    // known. Another take boots in a few seconds.)
    let studio = first.filter(|f| (f - 26.67).abs() <= 2.0);
    let drop = studio.map_or_else(|| first.map_or(4.0, |f| (0.15 * f).min(4.0)), |f| (f - RIFF).max(0.0));
    // (A chorus begins after a verse, or after a gap of four seconds; the last to begin is the
    // overdrive.)
    let mut starts = ph.iter().enumerate().filter(|(i, p)| p.chorus && (*i == 0 || !ph[i - 1].chorus || p.from - ph[i - 1].until > 4.0)).map(|(_, p)| p.from);
    let overdrive = f.parts[3] * starts.next_back().map_or(0.0, |s| smooth((t - s + 0.3) / 0.6));
    let since = match cx.score.part(t) {
        Part::Outro { since } if !ph.is_empty() => Some(since),
        _ => None,
    };
    let standby = since.map_or(0.0, |since| match studio {
        Some(first) => smooth((t - (first + AFTER - 16.0)) / 12.0),
        None => smooth((since - 24.0) / 12.0),
    });
    Suit { drop, hit: cx.kick.clamp(0.0, 1.0), parts: f.parts, free: f.free, overdrive, since, standby }
}

/// A readout in narrow capitals `size` units high, its left end, middle or right end (`align` 0,
/// 0.5, 1) at `at`.
fn readout(cx: &mut Cx, words: &str, at: Vec2, size: f32, align: f32, colour: Color32, alpha: f32) {
    if alpha > 0.01 {
        cx.line(Face::Narrow, words, at, [size, 1.1, 0.0, align], holo::a(colour, alpha.min(1.0)));
    }
}

// ------------------------------------------------------------------------------ the reactor ----

/// The point `r` px from `at` in direction `a`.
fn polar(at: Pos2, r: f32, a: f32) -> Pos2 {
    at + Vec2::angled(a) * r
}

/// The arc about `at`, `r` px out, from `a0` to `a1`.
fn arc(at: Pos2, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
    let n = ((a1 - a0).abs() / 0.06).ceil().max(1.0) as usize;
    (0..=n).map(|i| polar(at, r, mix(a0, a1, i as f32 / n as f32))).collect()
}

/// A curved patch between the radii `r` and the angles `a`, each point coloured by `col(across,
/// outward)` (both 0-1): a smooth gradient with no seams, as metal is shaded.
fn patch(cx: &mut Cx, at: Pos2, r: [f32; 2], a: [f32; 2], col: &dyn Fn(f32, f32) -> Color32) {
    let nx = ((a[1] - a[0]).abs() / 0.06).ceil().max(1.0) as usize + 1;
    cx.out.net(nx, 2, &|x, y| (polar(at, mix(r[0], r[1], y), mix(a[0], a[1], x)), col(x, y)));
}

/// Titanium at angle `a`, lit from `LIGHT`: `out` for a face turned away from the middle, else
/// towards it; a specular edge where the light grazes it.
fn metal(a: f32, out: bool) -> Color32 {
    let l = (a - LIGHT).cos() * if out { 1.0 } else { -1.0 };
    holo::mix(holo::mix(TITAN_DARK, TITAN_LIT, 0.5 + 0.5 * l), Color32::WHITE, 0.55 * l.max(0.0).powi(14))
}

/// Palladium at angle `a`: lighter and cooler than the titanium.
fn palladium(a: f32) -> Color32 {
    let l = (a - LIGHT).cos();
    holo::mix(holo::mix(Color32::from_rgb(0x46, 0x4C, 0x52), PALLADIUM, 0.5 + 0.5 * l), Color32::WHITE, 0.5 * l.max(0.0).powi(10))
}

/// The arc reactor about `c` (units), `r` its radius, lit as far as `power` (0-1) has come: a
/// machined titanium housing with bevels and recessed seams, twelve copper coils between
/// palladium caps, a crystalline emitter ring of cut facets crossed by struts, a white-hot core in
/// a cyan and blue halo, and alignment ticks turning slowly about it. `hit` (0-1) adds light, only
/// light, on a heavy hit.
fn reactor(cx: &mut Cx, c: Vec2, r: f32, power: f32, hit: f32, alpha: f32) {
    if alpha < 0.01 || r * cx.u < 2.0 {
        return;
    }
    let (at, ru, t) = (cx.on(c), r * cx.u, cx.t);
    let al = |c: Color32| holo::a(c, alpha);
    let hair = (0.009 * ru).max(1.0);
    // (A steady hum in the light; a heavy hit brightens it by a seventh at most.)
    let glow = power * (0.95 + 0.05 * (t * 1.9).sin());
    // (Only the core takes the heavy hit, so the halo and the room stay as they are.)
    let core = glow * (1.0 + 0.15 * hit);
    cx.out.haze(holo::lit(BLUE, alpha * (0.05 + 0.24 * glow)), &|x| ellipse(at, Vec2::splat(ru * (0.95 + 1.9 * x)), 40));
    cx.out.haze(holo::lit(CYAN, alpha * (0.04 + 0.18 * glow)), &|x| ellipse(at, Vec2::splat(ru * (0.9 + 0.8 * x)), 40));
    // (The housing: a bevel outwards, a flat face with a groove, a bevel inwards, the recess.)
    cx.out.fill(&ellipse(at, Vec2::splat(0.9 * ru), 64), al(Color32::from_rgb(5, 8, 11)));
    patch(cx, at, [0.985 * ru, ru], [0.0, TAU], &|x, _| al(metal(TAU * x, true)));
    patch(cx, at, [0.84 * ru, 0.88 * ru], [0.0, TAU], &|x, _| al(metal(TAU * x, false)));
    patch(cx, at, [0.88 * ru, 0.985 * ru], [0.0, TAU], &|x, y| {
        let l = 0.5 + 0.5 * (TAU * x - LIGHT).cos();
        al(holo::mix(Color32::from_rgb(0x1E, 0x25, 0x2C), Color32::from_rgb(0x46, 0x51, 0x5B), 0.75 * l + 0.08 * y))
    });
    cx.out.fill(&ellipse(at, Vec2::splat(0.84 * ru), 64), al(Color32::from_rgb(5, 8, 11)));
    for (rr, a0, spread, colour, wide) in [(0.992, LIGHT, 0.9, Color32::WHITE, 0.55), (0.846, LIGHT + PI, 0.9, ICE, 0.35)] {
        cx.out.stroke(&arc(at, rr * ru, a0 - spread, a0 + spread), false, 0.012 * ru, al(holo::a(colour, wide)));
    }
    for (rr, shade) in [(0.905f32, 0.7f32), (0.918, -0.2)] {
        cx.out.stroke(&ellipse(at, Vec2::splat(rr * ru), 96), true, hair, al(holo::a(if shade > 0.0 { Color32::BLACK } else { Color32::WHITE }, shade.abs() * 0.9)));
    }
    for k in 0..8 {
        // (A seam cut into the face, its far wall lit; a bolt between each two.)
        let a = k as f32 * TAU / 8.0 + TAU / 16.0;
        for (da, wide, colour) in [(0.0, 0.016, holo::a(Color32::BLACK, 0.9)), (0.016, 0.008, holo::a(Color32::WHITE, 0.25))] {
            cx.out.stroke(&[polar(at, 0.88 * ru, a + da), polar(at, 0.985 * ru, a + da)], false, wide * ru, al(colour));
        }
        let b = polar(at, 0.945 * ru, k as f32 * TAU / 8.0);
        cx.out.fill(&ellipse(b, Vec2::splat(0.034 * ru), 14), al(Color32::from_rgb(8, 11, 14)));
        cx.out.fill(&ellipse(b, Vec2::splat(0.026 * ru), 14), al(holo::mix(TITAN_DARK, TITAN_LIT, 0.6)));
        cx.out.fill(&ellipse(b + Vec2::angled(LIGHT) * 0.01 * ru, Vec2::splat(0.009 * ru), 8), al(holo::a(Color32::WHITE, 0.7)));
        let slot = Vec2::angled(k as f32 * 0.9) * 0.022 * ru;
        cx.out.stroke(&[b - slot, b + slot], false, 0.007 * ru, al(Color32::from_rgb(8, 11, 14)));
    }
    // (Twelve copper coils, each wound in rings between two palladium caps and parted by palladium
    // bars; they take their light one after another as the power comes.)
    for k in 0..12 {
        let lit = smooth((power * 12.0 - k as f32) / 1.5);
        let a = [k as f32 * TAU / 12.0 - PI / 2.0 + 0.05, (k + 1) as f32 * TAU / 12.0 - PI / 2.0 - 0.05];
        let l = 0.5 + 0.5 * ((a[0] + a[1]) / 2.0 - LIGHT).cos();
        for r in [[0.5, 0.545], [0.745, 0.78]] {
            patch(cx, at, [r[0] * ru, r[1] * ru], a, &|x, _| al(palladium(mix(a[0], a[1], x))));
        }
        patch(cx, at, [0.545 * ru, 0.745 * ru], a, &|x, y| {
            let shade = (0.12 + 0.6 * l) * (0.55 + 0.45 * (x * PI).sin().powf(0.7)) + 0.12 * rnd(k, 63);
            al(holo::mix(holo::mix(COPPER_DARK, COPPER_LIT, shade.clamp(0.0, 1.0)), CYAN, 0.2 * lit * (1.0 - y) * (1.0 - y)))
        });
        // A winding smaller than a pixel turns to grey when drawn on top of its neighbour.
        let turns = (ru * 0.09).clamp(2.0, 9.0) as usize;
        for i in 0..turns {
            let rr = mix(0.56, 0.735, i as f32 / (turns - 1) as f32) * ru;
            cx.out.stroke(&arc(at, rr, a[0] + 0.012, a[1] - 0.012), false, 0.011 * ru, al(holo::a(Color32::BLACK, 0.5)));
            cx.out.stroke(&arc(at, rr + 0.009 * ru, a[0] + 0.012, a[1] - 0.012), false, 0.006 * ru, al(holo::a(holo::mix(COPPER_LIT, ICE, 0.25 * lit), 0.3 + 0.2 * l)));
        }
        for (rr, width, colour) in [(0.51, 0.052, CYAN), (0.51, 0.022, ICE), (0.81, 0.028, CYAN)] {
            cx.out.stroke(&arc(at, rr * ru, a[0], a[1]), false, width * ru, al(holo::a(colour, lit * glow)));
        }
        patch(cx, at, [0.5 * ru, 0.78 * ru], [a[1], a[1] + 0.1], &|x, _| al(palladium(a[1] + 0.1 * x)));
    }
    // (The crystalline emitter ring: an outer table and a crown of staggered facets, #0B6EFF at
    // its rim to #38E8FF to the #E8FFFF of the core.)
    let facets = 24;
    for k in 0..facets {
        let w = TAU / facets as f32;
        for (r, shift, deep) in [([0.4, 0.485], 0.0, true), ([0.3, 0.4], 0.5, false)] {
            let a0 = k as f32 * w + shift * w;
            let s = (0.5 + 0.5 * (a0 + w / 2.0 - LIGHT + 1.6 * rnd(k, 71 + shift as u32 * 4)).cos()).powf(1.4);
            patch(cx, at, [r[0] * ru, r[1] * ru], [a0, a0 + w], &|_, y| {
                let lit = if deep { holo::mix(BLUE, CYAN, (0.3 + 0.7 * s) * (1.0 - 0.5 * y)) } else { holo::mix(CYAN, ICE, (1.0 - y) * (0.4 + 0.6 * s)) };
                al(holo::mix(Color32::from_rgb(4, 16, 34), lit, (glow * (0.45 + 0.55 * s)).clamp(0.0, 1.0)))
            });
            cx.out.stroke(&[polar(at, r[0] * ru, a0), polar(at, r[1] * ru, a0)], false, hair * 0.8, al(holo::a(ICE, 0.3 * glow.min(1.0))));
            if deep {
                cx.out.stroke(&[polar(at, 0.4 * ru, a0), polar(at, 0.3 * ru, a0 + w / 2.0), polar(at, 0.4 * ru, a0 + w)], false, hair * 0.7, al(holo::a(ICE, 0.22 * glow.min(1.0))));
            }
        }
    }
    for rr in [0.485, 0.4, 0.3] {
        cx.out.stroke(&ellipse(at, Vec2::splat(rr * ru), 96), true, hair, al(holo::a(ICE, 0.45 * glow.min(1.0))));
    }
    patch(cx, at, [0.485 * ru, 0.5 * ru], [0.0, TAU], &|x, _| al(metal(TAU * x, false)));
    patch(cx, at, [0.27 * ru, 0.3 * ru], [0.0, TAU], &|x, _| al(metal(TAU * x, true)));
    // (The core: a dark well filled by light, white-hot at its middle.)
    cx.out.fill(&ellipse(at, Vec2::splat(0.27 * ru), 48), al(Color32::from_rgb(2, 12, 26)));
    cx.out.haze(holo::a(CYAN, alpha * 0.85 * core.min(1.2)), &|x| ellipse(at, Vec2::splat(ru * (0.05 + 0.22 * x)), 32));
    cx.out.haze(holo::a(ICE, alpha * 0.9 * core.min(1.2)), &|x| ellipse(at, Vec2::splat(ru * (0.03 + 0.15 * x)), 32));
    for (rr, colour, spin) in [(0.17, CYAN, 0.0), (0.1, ICE, PI / 6.0)] {
        let hex: Vec<Pos2> = (0..6).map(|k| polar(at, rr * ru, spin + k as f32 * TAU / 6.0)).collect();
        cx.out.stroke(&hex, true, hair, al(holo::a(colour, 0.7 * glow.min(1.0))));
    }
    cx.out.fill(&ellipse(at, Vec2::splat(0.055 * ru), 24), al(holo::a(ICE, core.min(1.0))));
    // (Six struts hold the aperture, darker metal with one lit edge.)
    for k in 0..6 {
        let a = k as f32 * TAU / 6.0 + PI / 6.0;
        let side = Vec2::angled(a + PI / 2.0);
        let (base, tip) = (polar(at, 0.2 * ru, a), polar(at, 0.5 * ru, a));
        let bar = [base - side * 0.024 * ru, tip - side * 0.015 * ru, tip + side * 0.015 * ru, base + side * 0.024 * ru];
        cx.out.fill(&bar, al(holo::mix(GUNMETAL, TITAN_LIT, 0.18)));
        let toward = (a + PI / 2.0 - LIGHT).cos();
        let (lit_edge, dark_edge) = if toward > 0.0 { ([bar[2], bar[3]], [bar[0], bar[1]]) } else { ([bar[0], bar[1]], [bar[2], bar[3]]) };
        cx.out.stroke(&[lit_edge[1], lit_edge[0]], false, hair, al(holo::a(Color32::WHITE, 0.55 * toward.abs().max(0.3))));
        cx.out.stroke(&dark_edge, false, hair, al(holo::a(Color32::BLACK, 0.7)));
        cx.out.fill(&ellipse(tip, Vec2::splat(0.02 * ru), 10), al(holo::mix(TITAN_DARK, TITAN_LIT, 0.55)));
    }
    cx.out.haze(holo::lit(CYAN, alpha * 0.5 * glow), &|x| ellipse(at, Vec2::splat(ru * (0.18 + 0.6 * x)), 40));
    cx.out.haze(holo::lit(ICE, alpha * 0.7 * core), &|x| ellipse(at, Vec2::splat(ru * (0.08 + 0.23 * x)), 28));
    cx.out.haze(holo::lit(CYAN, alpha * 0.43 * glow), &|x| ellipse(at, vec2(3.2, 0.045) * ru * x, 28));
    // (The alignment ticks and their dashed ring turn a hair a second, and four brackets keep
    // watch.)
    let on = alpha * smooth(power * 3.0);
    for k in 0..72 {
        let a = 0.02 * t + k as f32 * TAU / 72.0;
        let major = k % 6 == 0;
        cx.out.stroke(&[polar(at, 1.1 * ru, a), polar(at, if major { 1.2 } else { 1.145 } * ru, a)], false, hair, holo::a(ICE, on * if major { 0.7 } else { 0.32 }));
    }
    for k in 0..36 {
        let a = -0.012 * t + k as f32 * TAU / 36.0;
        cx.out.stroke(&arc(at, 1.27 * ru, a, a + 0.09), false, hair, holo::a(CYAN, on * 0.4));
    }
    for k in 0..4 {
        let a = 0.006 * t + k as f32 * PI / 2.0 + PI / 4.0;
        cx.out.stroke(&arc(at, 1.35 * ru, a - 0.2, a + 0.2), false, 1.6 * hair, holo::a(ICE, on * 0.8));
    }
}

/// When the emitter has the stage to itself, its leads identify the active parts.
fn callouts(cx: &mut Cx, c: Vec2, r: f32, w: f32) {
    let (mid, u, side) = (cx.mid, cx.u, cx.half.min_elem());
    let on = |v: Vec2| mid + v * u;
    let room = (0.79 * cx.half.x - 1.35 * r).min(0.52 * side);
    for (a, words, radius) in [(-2.45f32, "ARC CORE", 0.3), (2.45, "12 COILS", 0.64), (-0.69, "EMITTER", 0.45), (0.69, "TITANIUM", 0.93)] {
        let way = a.cos().signum();
        let from = c + Vec2::angled(a) * radius * r;
        let knee = vec2(way * 1.35 * r, c.y + a.sin() * 1.15 * r);
        let end = knee + vec2(way * room, 0.0);
        cx.out.stroke(&[on(from), on(knee), on(end)], false, 1.7 * u, holo::a(ICE, 0.67 * w));
        cx.out.fill(&haze_ring(on(from), 4.0 * u), holo::a(ICE, w));
        readout(cx, words, knee + vec2(way * 0.016 * side, -0.041 * side), (0.05 * side).min(room / 4.3), if way < 0.0 { 1.0 } else { 0.0 }, ICE, 0.88 * w);
    }
}

/// The glass of the visor: darker towards its rim, which curves across its top and its foot.
fn glass(cx: &mut Cx, show: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let on = |v: Vec2| mid + v * u;
    let depth = 0.3 * half.min_elem();
    let shade = holo::a(Color32::BLACK, 0.6);
    for (from, inward) in [(vec2(0.0, -half.y), vec2(0.0, 1.0)), (vec2(0.0, half.y), vec2(0.0, -1.0)), (vec2(-half.x, 0.0), vec2(1.0, 0.0)), (vec2(half.x, 0.0), vec2(-1.0, 0.0))] {
        let along = vec2(inward.y, inward.x) * (half.length() + 4.0);
        cx.out.net(2, 2, &|x, y| (mid + (from - inward * 4.0 + along * (x * 2.0 - 1.0) + inward * (depth + 4.0) * y) * u, if y < 0.5 { shade } else { Color32::TRANSPARENT }));
    }
    for (y0, bow) in [(-0.99, 0.02), (0.99, -0.04)] {
        let rim: Vec<Pos2> = (0..=48).map(|k| { let x = k as f32 / 48.0 * 2.0 - 1.0; on(vec2(x * half.x, (y0 + bow * x * x) * half.y)) }).collect();
        cx.out.stroke(&rim, false, 1.2 * u, holo::a(STEEL, 0.4 * show));
    }
}

/// The left scale counts sung lines, the right individual words. The score across
/// the brow runs by time, with longer marks for the start of each chorus.
fn telemetry(cx: &mut Cx, s: &Suit, show: f32) {
    if show < 0.01 {
        return;
    }
    let (mid, u, half, score) = (cx.mid, cx.u, cx.half, cx.score);
    let side = half.min_elem();
    let on = |x: f32, y: f32| mid + vec2(x * half.x, y * half.y) * u;
    let phrases = &score.phrases;
    let Some(last) = phrases.last() else { return };
    let lines = last.line + 1;
    let sung = phrases.partition_point(|p| p.from <= cx.t);
    let line = sung.checked_sub(1).map_or(0, |i| phrases[i].line + 1);
    let word = score.words.partition_point(|w| w.from <= cx.t);
    let accent = holo::mix(CYAN, AMBER, s.parts[3]);
    for (sign, k, n, label) in [(-1.0, line, lines, "LINE"), (1.0, word, score.words.len(), "WORD")] {
        let scale = |t: f32, depth: f32| {
            let a = (t - 0.5) * 1.04;
            on(sign * (0.47 + 0.45 * a.cos() - depth), 0.91 * a.sin())
        };
        let progress = k as f32 / n.max(1) as f32;
        let tape: Vec<_> = (0..=32).map(|i| scale(i as f32 / 32.0, 0.0)).collect();
        cx.out.stroke(&tape, false, 1.6 * u, holo::a(ICE, 0.6 * show));
        let filled: Vec<_> = (0..=32).map(|i| scale(i as f32 / 32.0 * progress, 0.0)).collect();
        if k > 0 {
            cx.out.stroke(&filled, false, 18.0 * u, holo::a(accent, 0.16 * show));
            cx.out.stroke(&filled, false, 4.0 * u, holo::a(accent, show));
        }
        for i in 0..=40 {
            let (t, major) = (i as f32 / 40.0, i % 5 == 0);
            let ink = if t <= progress { accent } else { TITAN_LIT };
            cx.out.stroke(&[scale(t, 0.01), scale(t, if major { 0.035 } else { 0.021 })], false, if major { 2.4 } else { 1.4 } * u, holo::a(ink, show * if major { 0.95 } else { 0.56 }));
        }
        let lock = [scale(progress, -0.005), scale(progress - 0.019, -0.025), scale(progress + 0.019, -0.025)];
        cx.out.fill(&lock, holo::a(ICE, show));
        let at = vec2(sign * 0.8 * half.x, 0.54 * half.y);
        let align = if sign < 0.0 { 0.0 } else { 1.0 };
        readout(cx, &format!("{label}  {k:02} / {n:02}"), at, 0.047 * side, align, ICE, 0.87 * show);
    }
    let span = last.until.max(1.0);
    let x = |t: f32| 0.56 * (t / span).clamp(0.0, 1.0) - 0.28;
    let rail = |t| on(x(t), -0.84);
    cx.out.stroke(&[rail(0.0), rail(span)], false, 2.0 * u, holo::a(ICE, 0.38 * show));
    if cx.t > 0.0 {
        cx.out.stroke(&[rail(0.0), rail(cx.t)], false, 3.0 * u, holo::a(accent, show));
    }
    for (i, p) in phrases.iter().enumerate() {
        let start = p.chorus && (i == 0 || !phrases[i - 1].chorus);
        let tick = vec2(0.0, if start { 22.0 } else { 9.0 }) * u;
        cx.out.stroke(&[rail(p.from), rail(p.from) - tick], false, 2.0 * u, holo::a(if p.chorus { AMBER } else { ICE }, 0.7 * show));
    }
    let here = rail(cx.t);
    cx.out.fill(&[here, here + vec2(-7.0, 11.0) * u, here + vec2(7.0, 11.0) * u], holo::a(ICE, show));
    let seconds = cx.t as u32;
    readout(cx, &format!("{:02}:{:02}", seconds / 60, seconds % 60), vec2(0.0, -0.94 * half.y), 0.068 * side, 0.5, ICE, show);
}

/// The sky the suit flies through in a chorus (`power` 0-1.5): dusk above a golden horizon that
/// banks slowly with the flight, and long bands of cloud drifting past at three depths.
fn sky(cx: &mut Cx, overdrive: f32, power: f32) {
    if power < 0.01 {
        return;
    }
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let p = power.min(1.0);
    let bank = Rot2::from_angle(0.09 * (t * 0.31).sin() + 0.04 * (t * 0.83).sin());
    let h = 0.63;
    let rows = [(-1.5, TITAN_DARK, 0.9), (h - 0.28, Color32::BLACK, 0.72), (h, ORANGE, 0.24 + 0.09 * overdrive), (h + 0.05, CRIMSON, 0.28 + 0.12 * overdrive), (1.5, Color32::BLACK, 0.85)];
    for k in 0..rows.len() - 1 {
        let ((y0, c0, a0), (y1, c1, a1)) = (rows[k], rows[k + 1]);
        cx.out.net(2, 2, &|x, y| (mid + (bank * vec2((x * 2.0 - 1.0) * half.x * 1.7, mix(y0, y1, y) * half.y)) * u, if y < 0.5 { holo::a(c0, a0 * p) } else { holo::a(c1, a1 * p) }));
    }
    // (Bands of cloud: the nearer lower, larger and faster, each fading in and out as it crosses.)
    for k in 0..9 {
        let depth = (k % 3) as f32;
        let z = (t * (0.006 + 0.004 * depth) + rnd(k, 3)).fract();
        let x = (z * 2.0 - 1.0) * 1.3 * half.x;
        let at = mid + (bank * vec2(x, half.y * (0.46 + 0.1 * depth + 0.08 * rnd(k, 2)))) * u;
        let wide = half.x * (0.35 + 0.2 * depth);
        cx.out.haze(holo::a(holo::mix(STEEL, ICE, 0.3 + 0.1 * depth), 0.1 * p * (PI * z).sin()), &|x| ellipse(at, vec2(wide, 0.05 * half.y * (1.0 + depth)) * (0.4 + 0.9 * x) * u, 24));
    }
}

/// The repulsors charging before a chorus (`b` 0-1): warmth rising from the foot of the visor (what
/// it is doing is read in the visor's corner).
fn charge(cx: &mut Cx, b: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let on = |v: Vec2| mid + v * u;
    cx.out.net(2, 2, &|x, y| (on(vec2((x * 2.0 - 1.0) * half.x, mix(half.y, 0.3 * half.y, y))), holo::a(ORANGE, if y < 0.5 { 0.14 * b } else { 0.0 })));
}

/// Raked armour at the rim. Each strip has its own surface normal, so the narrow
/// reflection crosses the folds at different angles as the visor closes.
fn faceplate(cx: &mut Cx, show: f32, power: f32) {
    if show < 0.01 {
        return;
    }
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let sweep = 0.48 + 0.18 * (cx.t * 0.38).sin();
    for sign in [-1.0, 1.0] {
        let on = |x: f32, y: f32| mid + vec2(sign * (x + 0.16 * (1.0 - show)), y) * half * u;
        let mut plate = |a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32), paint: Color32, tilt: f32| {
            let [a, b, c, d] = [a, b, c, d].map(|(x, y)| on(x, y));
            cx.out.net(24, 6, &|x, y| {
                let v = (x - sweep + (y - 0.5) * tilt).abs();
                let gloss = 0.16 + 0.63 * (1.0 - v * 1.6).max(0.0).powi(2) + 0.38 * y;
                let lit = holo::mix(Color32::BLACK, paint, gloss.min(1.0));
                let shine = holo::mix(lit, ICE, (1.0 - v * 10.0).max(0.0).powi(2) * 0.37 + 0.18 * y.powi(9));
                (a.lerp(b, x).lerp(d.lerp(c, x), y), holo::a(shine, show))
            });
            cx.out.stroke(&[a, b, c], false, 1.6 * u, holo::a(GUNMETAL, show));
            cx.out.stroke(&[d, c], false, 1.7 * u, holo::a(holo::mix(paint, ICE, 0.42), show));
        };
        // Brow, temple, cheek and lower rail. The slits light up from the inside out.
        plate((0.18, -0.75), (0.92, -0.87), (0.82, -0.77), (0.30, -0.67), CRIMSON, 0.11);
        plate((0.30, -0.67), (0.82, -0.77), (0.78, -0.73), (0.39, -0.65), GOLD, -0.08);
        plate((0.92, -0.87), (1.02, -0.98), (1.02, -0.36), (0.88, -0.64), CRIMSON, -0.21);
        plate((0.88, -0.64), (1.02, -0.36), (1.02, -0.22), (0.89, -0.58), GOLD, 0.15);
        plate((0.972, -0.32), (1.02, -0.22), (1.02, 0.38), (0.96, 0.34), CRIMSON, -0.1);
        plate((0.96, 0.34), (1.02, 0.38), (0.73, 1.02), (0.68, 0.93), CRIMSON, 0.34);
        plate((0.94, 0.33), (0.96, 0.34), (0.68, 0.93), (0.65, 0.90), GOLD, -0.28);
        plate((0.17, 0.97), (0.58, 0.73), (0.68, 0.93), (0.30, 1.01), CRIMSON, 0.14);
        plate((0.21, 0.92), (0.59, 0.68), (0.58, 0.73), (0.17, 0.97), GOLD, -0.1);
        let slit = [on(0.35, -0.602), on(0.85, -0.71), on(0.78, -0.642), on(0.41, -0.57)];
        let lamp = |x: f32, y: f32| slit[0].lerp(slit[1], x).lerp(slit[3].lerp(slit[2], x), y);
        let bright = show * (0.68 + 0.32 * power);
        for (height, colour, light) in [(0.19, BLUE, 0.38), (0.085, CYAN, 0.82)] {
            cx.out.net(21, 9, &|x, y| {
                let end = smooth((show * 1.3 - x) / 0.3) * smooth(x / 0.16) * smooth((1.0 - x) / 0.16);
                let v = 2.0 * y - 1.0;
                (lamp(x, 0.5) + vec2(0.0, v * height * half.min_elem()) * u, holo::lit(colour, bright * light * end * (1.0 - v.abs()).powi(2)))
            });
        }
        cx.out.net(11, 3, &|x, y| (lamp(x, y), holo::a(holo::mix(ICE, CYAN, y.powi(3)), bright * smooth((show * 1.3 - x) / 0.3))));
        cx.out.stroke(&slit, true, 1.3 * u, holo::a(ICE, bright));
        let edge = [(0.23, -0.65), (0.38, -0.53), (0.77, -0.6), (0.85, -0.45)].map(|(x, y)| on(x, y));
        cx.out.stroke(&edge, false, 1.5 * u, holo::a(CYAN, 0.55 * show));
        let base = [(0.10, 0.79), (0.32, 0.79), (0.57, 0.64), (0.74, 0.64)].map(|(x, y)| on(x, y));
        cx.out.stroke(&base, false, 2.0 * u, holo::a(GOLD, 0.8 * show));
    }
}

/// The steam of the vents and the settling dust after the landing (`since` s): slow smoke at the
/// ground and at the sides.
fn landing(cx: &mut Cx, since: f32, show: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let rise = smooth(since / 3.0) * show;
    for (k, x) in [-0.8f32, 0.0, 0.8].into_iter().enumerate() {
        let drift = 0.04 * half.x * (0.03 * cx.t + k as f32 * 2.0).sin();
        let c = mid + vec2(x * half.x + drift, 0.92 * half.y) * u;
        cx.out.haze(holo::a(PALLADIUM, 0.12 * rise), &|v| ellipse(c, vec2(0.55 * half.x, 0.3 * half.y) * (0.4 + 0.7 * v) * u, 28));
    }
}

/// Back In Black's backdrop: the helmet (see the module's head).
pub(super) fn helmet(cx: &mut Cx) {
    let s = suit(cx);
    let [_, _, build, chorus, _, _] = s.parts;
    let (t, half) = (cx.t, cx.half);
    let side = half.min_elem();
    let boot = smooth(t / s.drop.max(0.4));
    let standby = s.standby;
    let off = |at: f32| 1.0 - smooth((standby - at) / 0.25);
    sky(cx, s.overdrive, chorus * (1.0 + 0.5 * s.overdrive));
    if build > 0.01 {
        charge(cx, build);
    }
    // (The reactor: large in the middle while nothing is sung, small below the words while they
    // are.)
    let centre = s.free;
    let c = vec2(0.0, mix(0.78 * half.y, 0.0, centre));
    let r = side * mix(0.15, 0.415, centre);
    let since_drop = t - s.drop;
    let hum = if standby > 0.0 { 0.15 + 0.85 * (1.0 - standby) * (0.8 + 0.2 * (t * 2.2).sin()) } else { 1.0 };
    if let Some(since) = s.since {
        landing(cx, since, 1.0);
    }
    glass(cx, off(0.15));
    faceplate(cx, off(0.15) * boot, build + chorus);
    reactor(cx, c, r, boot, s.hit, hum);
    if centre > 0.45 {
        callouts(cx, c, r, smooth((centre - 0.45) / 0.55) * boot * off(0.3));
    }
    telemetry(cx, &s, off(0.3) * boot);
    let edge = vec2(0.90 * half.x, 0.93 * half.y);
    readout(cx, "AC/DC  //  BACK IN BLACK", vec2(-edge.x, -edge.y), 0.054 * side, 0.0, ICE, 0.92 * boot * off(0.2));
    let doing = if let Some(since) = s.since {
        if standby > 0.3 { "STANDBY" } else if since < 3.0 { "TOUCHDOWN" } else if since < 12.0 { "VENTING" } else { "DIAGNOSTICS" }
    } else if t < s.drop {
        "BOOT SEQUENCE"
    } else {
        let most = (0..6).max_by(|a, b| s.parts[*a].total_cmp(&s.parts[*b])).unwrap_or(1);
        match most {
            0 if since_drop < 4.0 => "ALL SYSTEMS ONLINE",
            0 => "FLIGHT READY",
            2 => "REPULSORS CHARGING",
            3 if s.overdrive > 0.5 => "OVERDRIVE",
            3 => "SUPERSONIC",
            4 => "TARGETS LOCKED",
            _ => "CRUISE",
        }
    };
    readout(cx, doing, vec2(edge.x, -edge.y), 0.054 * side, 1.0, if chorus > 0.5 || standby > 0.3 { AMBER } else { CYAN }, boot.max(0.4));
    if t < s.drop + 1.5 && centre > 0.5 {
        readout(cx, &format!("POWER {:>3}%", (boot * 100.0).round() as u32), c + vec2(0.0, r * 1.55), 0.04 * side, 0.5, if boot < 1.0 { AMBER } else { ICE }, centre);
    }
    let left = match cx.score.part(t) {
        Part::Intro { left } => left,
        Part::Break { long, into } if long > 3.0 => long - into,
        _ => return,
    };
    if left < 2.5 {
        let visible = (1.0 - centre) * smooth(left / 0.35) * smooth((2.5 - left) / 0.4);
        readout(cx, "VOCAL LOCK", vec2(0.0, -0.13 * side), 0.06 * side, 0.5, CYAN, visible);
        readout(cx, &format!("T - {left:.1}"), vec2(0.0, 0.05 * side), 0.24 * side, 0.5, ICE, visible);
    }
}

/// A single filament runs the length of the word in its allotted singing time.
fn track(cx: &mut Cx, a: Pos2, b: Pos2, progress: f32, ink: Color32) {
    let (u, fade) = (cx.u, cx.fade);
    let at = a.lerp(b, progress.clamp(0.0, 1.0));
    cx.out.stroke(&[a, b], false, 1.8 * u, holo::a(ink, 0.48 * fade));
    if at != a {
        cx.out.stroke(&[a, at], false, 4.0 * u, holo::a(ink, fade));
    }
    cx.out.haze(holo::lit(ink, 0.8 * fade), &|x| ellipse(at, vec2(48.0, 9.0) * u * x, 16));
    cx.out.fill(&haze_ring(at, 3.8 * u), holo::a(ICE, fade));
}

/// Wide holographic capitals projected on the curve of the glass.
pub(super) fn visor(cx: &mut Cx, phrase: usize) {
    project(cx, phrase, false);
}

/// The armour's paint down a capital (0 its top, 1 its foot): polished gold catching the sky, a
/// dark line where the horizon is mirrored, hot-rod red below; the sung one hotter at its top.
fn armour(x: f32, now: bool) -> Color32 {
    const RAMP: [(f32, [f32; 3]); 6] = [(0.0, [255.0, 240.0, 196.0]), (0.3, [230.0, 184.0, 92.0]), (0.45, [110.0, 26.0, 24.0]), (0.52, [214.0, 40.0, 40.0]), (0.8, [178.0, 18.0, 27.0]), (1.0, [104.0, 10.0, 16.0])];
    let k = RAMP.iter().rposition(|(at, _)| *at <= x).unwrap_or(0).min(RAMP.len() - 2);
    let ((a, low), (b, high)) = (RAMP[k], RAMP[k + 1]);
    let y = ((x - a) / (b - a)).clamp(0.0, 1.0);
    let paint = Color32::from_rgb(mix(low[0], high[0], y) as u8, mix(low[1], high[1], y) as u8, mix(low[2], high[2], y) as u8);
    if now { holo::mix(paint, ICE, 0.4 * (1.0 - x)) } else { paint }
}

/// Red lacquer and gold, catching a moving reflection as the word lights up.
pub(super) fn repulsor(cx: &mut Cx, phrase: usize) {
    project(cx, phrase, true);
}

fn project(cx: &mut Cx, phrase: usize, metal: bool) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (face, lamp) = match (metal, p.chorus) {
        (true, _) => (Face::Heavy, AMBER),
        (false, true) => (Face::WideSlanted, GOLD),
        (false, false) => (Face::Wide, CYAN),
    };
    let laid = laid(cx, phrase, face, true, [(half.x * 1.51).min(1570.0), (half.y * 0.91).min(790.0), 1.0, 0.0], None);
    let bend = move |q: Vec2| if metal { q } else { q + vec2(0.0, 0.044 * q.x * q.x / half.x - 0.015 * half.y) };
    for l in &laid {
        let w = &score.words[l.j];
        let (since, at, size) = (t - w.from, l.at, l.size);
        let onto = |v: Vec2| Some(mid + bend(at + v * size) * u);
        let waiting = if metal { holo::mix(GOLD, TITAN_DARK, 0.32) } else { rgb(cx.look.next) };
        if since < 0.0 {
            cx.out.word(&l.text, size * u, holo::a(waiting, fade), Blur::None, &|_, _| Some(STILL), &onto);
            continue;
        }
        let now = l.j == word;
        let [up, down] = l.text.reach();
        let wide = l.text.width * size;
        let come = smooth(since / 0.12);
        if now {
            let centre = mid + bend(at) * u;
            cx.out.haze(holo::lit(lamp, 0.21 * fade), &|x| ellipse(centre, vec2(wide * 0.68, size * 0.7) * (0.25 + 0.95 * x) * u, 24));
            let base = |d| mid + bend(at + vec2(d * wide, (down + 0.06) * size)) * u;
            track(cx, base(-0.49), base(0.49), since / (w.to - w.from).max(0.05), lamp);
        }
        if cx.acts && w.act.is_some() && cx.fixed(l.j).is_some() {
            let upper = w.text.to_uppercase();
            let set = Set { own: Some(l.j), ..Set::plain(&upper, face) };
            cx.stamp(&set, Stand { size, way: Box::new(move |v| Some(bend(at + v * size))), colour: if now { ICE } else { lamp }, alpha: 1.0 }, 1.0, Blur::None);
            continue;
        }
        let ink = if now { rgb(cx.look.sung) } else if p.chorus { GOLD } else { rgb(cx.look.past) };
        if metal {
            cx.out.word(&l.text, size * u, holo::a(holo::mix(CRIMSON, Color32::BLACK, 0.58), fade), Blur::None, &|_, _| Some(STILL), &|v| onto(v + vec2(0.02, 0.035)));
        }
        cx.out.shade = Some(Box::new(move |v: Vec2| {
            let y = ((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0);
            let surface = if metal { armour(y, now) } else { holo::mix(ink, lamp, if now { 0.32 * y } else { 0.6 * y }) };
            holo::mix(waiting, surface, 0.4 + 0.6 * come)
        }));
        cx.out.word(&l.text, size * u, holo::a(ICE, fade), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
        cx.out.outline(&l.text, size * u, holo::a(if now { ICE } else { lamp }, 0.82 * fade), (0.02 * size).min(2.4) * u, 1.0, &onto);
        let pass = since / (w.to - w.from).clamp(0.18, 0.8);
        if now && pass < 1.0 {
            let g = mid + bend(at + vec2(mix(-wide / 2.0 - size, wide / 2.0 + size, smooth(pass)), 0.0)) * u;
            let across = Vec2::angled(1.2 + PI / 2.0);
            let band = 0.14 * size * u;
            let mark = cx.out.mark();
            cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, 0.5 * fade), Blur::None, &|_, _| Some(STILL), &onto);
            cx.out.keep(mark, &|q| band - (q - g).dot(across).abs());
        }
    }
}
