//! Back In Black's own show (`party_shows`): the inside of an iron suit's helmet. The visor boots
//! with the count-in and its arc reactor powers up coil by coil; in the verses it reads the flight
//! (heading, altitude, speed, the song's clock, lines and locks) on the visor's edges, inside the
//! faceplate's outline; before a chorus the repulsors charge, and in the chorus the suit flies on under
//! a dusk sky, each word cast in red and gold armour. While nothing is sung the reactor takes the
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
    let f = feel(cx);
    let first = ph.first().map(|p| p.from);
    // (The studio take's words come 26.7 s in, give or take two: then its riff and its end are
    // known. Another take boots in a few seconds.)
    let studio = first.filter(|f| (f - 26.67).abs() <= 2.0);
    let drop = studio.map_or_else(|| first.map_or(4.0, |f| (0.15 * f).min(4.0)), |f| (f - RIFF).max(0.0));
    // (A chorus begins after a verse, or after a gap of four seconds; the last to begin is the
    // overdrive.)
    let starts = ph.iter().enumerate().filter(|(i, p)| p.chorus && (*i == 0 || !ph[i - 1].chorus || p.from - ph[i - 1].until > 4.0)).map(|(_, p)| p.from);
    let overdrive = f.parts[3] * starts.last().map_or(0.0, |s| smooth((t - s + 0.3) / 0.6));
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
    let (at, ru, t) = (cx.mid + c * cx.u, r * cx.u, cx.t);
    let al = |c: Color32| holo::a(c, alpha);
    let hair = (0.009 * ru).max(1.0);
    // (A steady hum in the light; a heavy hit brightens it by a seventh at most.)
    let glow = power * (0.95 + 0.05 * (t * 1.9).sin());
    // (Only the core takes the heavy hit, so the halo and the room stay as they are.)
    let core = glow * (1.0 + 0.15 * hit);
    cx.out.haze(holo::a(BLUE, alpha * (0.08 + 0.16 * glow)), &|x| ellipse(at, Vec2::splat(ru * (0.95 + 1.9 * x)), 40));
    cx.out.haze(holo::a(CYAN, alpha * (0.04 + 0.14 * glow)), &|x| ellipse(at, Vec2::splat(ru * (0.9 + 0.8 * x)), 40));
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
        for i in 0..9 {
            let rr = mix(0.56, 0.735, i as f32 / 8.0) * ru;
            cx.out.stroke(&arc(at, rr, a[0] + 0.012, a[1] - 0.012), false, 0.011 * ru, al(holo::a(Color32::BLACK, 0.5)));
            cx.out.stroke(&arc(at, rr + 0.009 * ru, a[0] + 0.012, a[1] - 0.012), false, 0.006 * ru, al(holo::a(holo::mix(COPPER_LIT, ICE, 0.25 * lit), 0.3 + 0.2 * l)));
        }
        cx.out.stroke(&arc(at, 0.5 * ru, a[0], a[1]), false, 0.012 * ru, al(holo::a(CYAN, 0.9 * lit * glow.min(1.0))));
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
    cx.out.haze(holo::a(ICE, alpha * 0.1 * glow.min(1.2)), &|x| ellipse(at, Vec2::splat(ru * (0.3 + 0.9 * x)), 40));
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

/// Readings called out from the large reactor (`w` 0-1): four leaders from its housing, each ending
/// in a slow reading.
fn callouts(cx: &mut Cx, c: Vec2, r: f32, w: f32) {
    let (mid, u, t) = (cx.mid, cx.u, cx.t);
    let side = cx.half.min_elem();
    let on = |v: Vec2| mid + v * u;
    let items: [(f32, String); 4] = [
        (-2.45, format!("CORE OUTPUT {:.2} GJ/S", 3.0 + 0.03 * (t * 0.31).sin())),
        (2.45, format!("COIL 07  {} K", 410 + (6.0 * (t * 0.2).sin()).round() as i32)),
        (-0.69, format!("PALLADIUM {:.1} %", 99.2 + 0.1 * (t * 0.17).sin())),
        (0.69, "FIELD STABLE".to_string()),
    ];
    for (a, words) in items {
        let way = if a.cos() < 0.0 { -1.0 } else { 1.0 };
        let from = c + Vec2::angled(a) * 0.985 * r;
        let knee = vec2(way * 1.6 * r, c.y + a.sin() * 1.2 * r);
        let end = knee + vec2(way * 0.34 * side, 0.0);
        cx.out.stroke(&[on(from), on(knee), on(end)], false, 1.2 * u, holo::a(ICE, 0.5 * w));
        cx.out.fill(&haze_ring(on(from), 3.0 * u), holo::a(ICE, 0.85 * w));
        readout(cx, &words, knee + vec2(way * 0.01 * side, -0.035 * side), 0.03 * side, if way < 0.0 { 1.0 } else { 0.0 }, ICE, 0.85 * w);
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
    for (y0, bow) in [(-0.95, 0.1), (0.97, -0.08)] {
        let rim: Vec<Pos2> = (0..=48).map(|k| { let x = k as f32 / 48.0 * 2.0 - 1.0; on(vec2(x * half.x, (y0 + bow * x * x) * half.y)) }).collect();
        cx.out.stroke(&rim, false, 1.2 * u, holo::a(STEEL, 0.4 * show));
    }
}

/// How far the suit has flown by now: a second of a chorus counts four.
fn flown(cx: &Cx) -> f32 {
    cx.t + 3.0 * cx.score.phrases.iter().filter(|p| p.chorus && p.from < cx.t).map(|p| p.until.min(cx.t) - p.from).sum::<f32>()
}

/// The flight read on the visor's rim (`show` 0-1; the arcs drawn as far as `sweep`): altitude
/// along the left arc and speed along the right, their ticks running as they change, each read
/// out at its foot; the heading across the top.
fn telemetry(cx: &mut Cx, s: &Suit, show: f32, sweep: f32) {
    if show < 0.01 {
        return;
    }
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let side = half.min_elem();
    let [_, _, build, chorus, solo, _] = s.parts;
    let altitude = 1200.0 + 38.0 * flown(cx);
    let mach = 0.58 + 0.38 * build + chorus * (0.72 + 0.08 * (t * 0.7).sin()) + 1.1 * s.overdrive + 0.2 * solo;
    let r = vec2(0.9 * half.x, 0.84 * half.y);
    // (Gold in a chorus, so the visor and the red-and-gold words read as one helmet.)
    let (cyan, ice) = (holo::mix(CYAN, GOLD, chorus.min(1.0)), holo::mix(ICE, GOLD, chorus.min(1.0)));
    let span = 0.42 * smooth((sweep - 0.05) / 0.7);
    if span > 0.01 {
        for (base, scroll, words) in [(PI, altitude / 50.0, format!("ALT {:>6}", (altitude / 10.0).round() as i32 * 10)), (0.0, mach * 25.0, format!("MACH {mach:.2}"))] {
            let arc = |a: f32, m: f32| on(vec2(a.cos() * r.x * m, a.sin() * r.y * m));
            let rim: Vec<Pos2> = (0..=32).map(|k| arc(base + (k as f32 / 32.0 * 2.0 - 1.0) * span, 1.0)).collect();
            cx.out.stroke(&rim, false, 18.0 * u, holo::a(cyan, 0.06 * show));
            cx.out.stroke(&rim, false, 1.6 * u, holo::a(ice, 0.7 * show));
            let inner: Vec<Pos2> = rim.iter().map(|p| mid + (*p - mid) * 0.965).collect();
            cx.out.stroke(&inner, false, 1.0 * u, holo::a(cyan, 0.3 * show));
            let (whole, part) = (scroll.floor() as i64, scroll.fract());
            for k in -14i64..=14 {
                let a = base + (k as f32 - part) * 0.03 * if base == 0.0 { -1.0 } else { 1.0 };
                if (a - base).abs() > span {
                    continue;
                }
                let major = (whole + k).rem_euclid(5) == 0;
                cx.out.stroke(&[arc(a, 0.968), arc(a, if major { 0.995 } else { 0.982 })], false, 1.2 * u, holo::a(ice, (if major { 0.7 } else { 0.4 }) * show));
            }
            // (Each reading stands under its tape's foot, where no line of the song ever reaches.)
            let foot = vec2(0.42f32.cos() * r.x, 0.42f32.sin() * r.y + 0.16 * side);
            let (at, align) = if base == 0.0 { (foot, 1.0) } else { (vec2(-foot.x, foot.y), 0.0) };
            readout(cx, &words, at, 0.042 * side, align, ice, 0.85 * show * smooth((sweep - 0.5) / 0.3));
        }
    }
    // (The heading, across the top.)
    let heading = 312.0 + 24.0 * (t * 0.045).sin() + 9.0 * (t * 0.13).sin();
    let (y, wide) = (-0.86 * half.y, 0.3 * half.x);
    for d in ((heading - 40.0) / 5.0).ceil() as i32..=((heading + 40.0) / 5.0).floor() as i32 {
        let x = (d as f32 * 5.0 - heading) / 40.0 * wide;
        let edge = (1.0 - (x / wide).powi(2)) * show * smooth((sweep - 0.3) / 0.4);
        let tall = if d % 3 == 0 { 14.0 } else { 7.0 };
        cx.out.stroke(&[on(vec2(x, y)), on(vec2(x, y + tall))], false, 1.2 * u, holo::a(ice, 0.6 * edge));
        if d.rem_euclid(9) == 0 {
            let name = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][(d.rem_euclid(72) / 9) as usize];
            readout(cx, name, vec2(x, y - 0.022 * side), 0.03 * side, 0.5, ice, 0.8 * edge);
        }
    }
    // (Two leaders tie the tapes to the lyric block in a chorus.)
    let lead = chorus.min(1.0) * show;
    for sgn in [-1.0f32, 1.0] {
        let (from, to) = (on(vec2(sgn * 0.78 * half.x, -0.12 * half.y)), on(vec2(sgn * 0.6 * half.x, -0.12 * half.y)));
        cx.out.stroke(&[from, to], false, 1.2 * u, holo::a(GOLD, 0.6 * lead));
        cx.out.stroke(&[to, on(vec2(sgn * 0.6 * half.x, -0.06 * half.y))], false, 1.2 * u, holo::a(GOLD, 0.6 * lead));
    }
    let caret = [vec2(0.0, y + 18.0), vec2(-7.0, y + 30.0), vec2(7.0, y + 30.0)].map(|v| on(v));
    cx.out.fill(&caret, holo::a(AMBER, 0.9 * show * smooth((sweep - 0.3) / 0.4)));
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
    let h = 0.2;
    let rows = [(-1.5, Color32::from_rgb(8, 16, 34), 0.9), (h - 0.3, Color32::from_rgb(34, 30, 52), 0.75), (h, GOLD, 0.26 + 0.1 * overdrive), (h + 0.05, ORANGE, 0.1 + 0.05 * overdrive), (1.5, Color32::from_rgb(8, 6, 6), 0.85)];
    for k in 0..rows.len() - 1 {
        let ((y0, c0, a0), (y1, c1, a1)) = (rows[k], rows[k + 1]);
        cx.out.net(2, 2, &|x, y| (mid + (bank * vec2((x * 2.0 - 1.0) * half.x * 1.7, mix(y0, y1, y) * half.y)) * u, if y < 0.5 { holo::a(c0, a0 * p) } else { holo::a(c1, a1 * p) }));
    }
    // (Bands of cloud: the nearer lower, larger and faster, each fading in and out as it crosses.)
    for k in 0..9 {
        let depth = (k % 3) as f32;
        let z = (t * (0.006 + 0.004 * depth) + rnd(k, 3)).fract();
        let x = (z * 2.0 - 1.0) * 1.3 * half.x;
        let at = mid + (bank * vec2(x, half.y * (-0.5 + 0.28 * depth + 0.12 * rnd(k, 2)))) * u;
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

/// The inside of the helmet, still and faint: the faceplate's edges down both cheeks and the two
/// eye slits at the upper corners (`show` 0-1). The words stand in the clear between them.
fn faceplate(cx: &mut Cx, show: f32) {
    if show < 0.01 {
        return;
    }
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let on = |x: f32, y: f32| mid + vec2(x * half.x, y * half.y) * u;
    for s in [-1.0f32, 1.0] {
        let slit = [(0.97, -0.7), (0.58, -0.78), (0.4, -0.7), (0.62, -0.62)].map(|(x, y)| on(s * x, y));
        cx.out.fill(&slit, holo::a(CYAN, 0.07 * show));
        cx.out.stroke(&slit, true, 1.4 * u, holo::a(ICE, 0.5 * show));
        let cheek: Vec<Pos2> = [(0.97, -0.5), (0.97, -0.02), (0.84, 0.4), (0.66, 0.74), (0.52, 0.97)].iter().map(|(x, y)| on(s * x, *y)).collect();
        cx.out.stroke(&cheek, false, 1.8 * u, holo::a(PALLADIUM, 0.6 * show));
        cx.out.stroke(&[on(s * 0.52, 0.97), on(s * 0.3, 0.97)], false, 1.8 * u, holo::a(PALLADIUM, 0.6 * show));
        cx.out.stroke(&[on(s * 0.4, -0.7), on(s * 0.26, -0.5), on(s * 0.18, -0.2)], false, 1.4 * u, holo::a(PALLADIUM, 0.45 * show));
        // (The brow ridge, from each slit's inner corner towards the middle.)
        cx.out.stroke(&[on(s * 0.4, -0.7), on(s * 0.2, -0.76), on(0.0, -0.72)], false, 1.6 * u, holo::a(PALLADIUM, 0.5 * show));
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
    let c = vec2(0.0, mix(0.82 * half.y, 0.0, centre));
    let r = side * mix(0.13, 0.36, centre);
    let since_drop = t - s.drop;
    let hum = if standby > 0.0 { 0.15 + 0.85 * (1.0 - standby) * (0.8 + 0.2 * (t * 2.2).sin()) } else { 1.0 };
    reactor(cx, c, r, boot, s.hit, hum);
    if centre > 0.01 {
        callouts(cx, c, r, centre * boot * off(0.3));
    }
    if let Some(since) = s.since {
        landing(cx, since, 1.0);
    }
    glass(cx, off(0.15));
    faceplate(cx, off(0.15) * boot);
    telemetry(cx, &s, off(0.3) * boot, boot);
    // (What it says: the song and the clock at the top left, what it is doing and the reactor's
    // output at the top right, the power while it boots.)
    let edge = vec2(0.9 * half.x, 0.9 * half.y);
    let sung = cx.score.phrases.iter().filter(|p| p.from <= t).count();
    let locked = cx.score.words.iter().filter(|w| w.from <= t).count();
    let clock = format!("T+ {:02}:{:02}  LINE {:02}/{:02}  LOCK {:03}", (t / 60.0) as u32, (t % 60.0) as u32, sung, cx.score.phrases.len(), locked);
    readout(cx, "BACK IN BLACK // AC/DC", vec2(-edge.x, -edge.y), 0.03 * side, 0.0, ICE, 0.6 * boot * off(0.2));
    readout(cx, &clock, vec2(-edge.x, -edge.y + 0.042 * side), 0.026 * side, 0.0, CYAN, 0.5 * boot * off(0.2));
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
    let blink = if standby > 0.3 { f32::from(u8::from((t * 1.6).fract() < 0.6)) } else { 1.0 };
    readout(cx, doing, vec2(edge.x, -edge.y), 0.03 * side, 1.0, if doing == "OVERDRIVE" || standby > 0.3 { AMBER } else { ICE }, 0.75 * boot.max(0.4) * blink);
    let output = format!("OUTPUT {:.2} GJ/S", (2.4 + 0.5 * build + 0.6 * chorus + 0.4 * s.overdrive) * hum.max(0.15));
    readout(cx, &output, vec2(edge.x, -edge.y + 0.042 * side), 0.026 * side, 1.0, CYAN, 0.5 * boot * off(0.2));
    if t < s.drop + 1.5 && centre > 0.5 {
        readout(cx, &format!("POWER {:>3}%", (boot * 100.0).round() as u32), c + vec2(0.0, r * 1.55), 0.04 * side, 0.5, if boot < 1.0 { AMBER } else { ICE }, centre);
    }
}

/// Back In Black's verses: the line projected on the visor as a hologram of wide capitals, bent a
/// little with the glass and swaying with the head. Each word as it is sung comes in as red and
/// cyan light that meet in white; those sung stay cyan, those to come wait in a dim cyan.
pub(super) fn visor(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (sung, past, next) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.next));
    let laid = laid(cx, phrase, Face::Wide, true, [(half.x * 1.6).min(1500.0), (half.y * 0.78).min(620.0), 1.0, -0.06 * half.y], None);
    let sway = vec2(7.0 * (t * 0.5).sin(), 4.0 * (t * 0.37).sin());
    let bend = move |q: Vec2| q + sway + vec2(0.0, 0.07 * q.x * q.x / half.x);
    for l in &laid {
        let w = &score.words[l.j];
        let (since, size, at) = (t - w.from, l.size, l.at);
        let onto = |v: Vec2| Some(mid + bend(at + v * size) * u);
        if since < 0.0 {
            cx.out.word(&l.text, size * u, holo::a(next, fade * smooth((t - p.from + 0.3) / 0.3)), Blur::None, &|_, _| Some(STILL), &onto);
            continue;
        }
        let now = l.j == word;
        let e = smooth(since / 0.4);
        if e < 1.0 {
            let d = 0.12 * size * (1.0 - e);
            for (dx, colour) in [(-d, CRIMSON), (d, CYAN)] {
                cx.out.word(&l.text, size * u, holo::a(colour, 0.6 * (1.0 - e) * fade), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (bend(at + v * size) + vec2(dx, 0.0)) * u));
            }
        }
        if now {
            let c = mid + bend(at) * u;
            cx.out.haze(holo::a(CYAN, 0.2 * fade), &|x| ellipse(c, vec2(l.text.width * size * 0.62, size * 0.7) * (0.4 + 0.9 * x) * u, 24));
        }
        let colour = if now { holo::mix(sung, Color32::WHITE, 0.2) } else { holo::mix(past, sung, (1.0 - (t - w.to) / 0.6).clamp(0.0, 1.0) * 0.5) };
        cx.out.word(&l.text, size * u, holo::a(holo::mix(next, colour, e), fade), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.outline(&l.text, size * u, holo::a(if now { Color32::WHITE } else { CYAN }, (0.2 + 0.4 * e) * fade), 1.2 * u, 1.0, &onto);
    }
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

/// Back In Black's chorus: each word a capital of the armour's red and gold, cast in as it is
/// sung with a gleam running once across it; the sung one stands in a cyan bloom. The words to
/// come wait in dull gold.
pub(super) fn repulsor(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let laid = laid(cx, phrase, Face::Heavy, true, [(half.x * 1.5).min(1360.0), (half.y * 0.86).min(700.0), 0.92, -0.08 * half.y], None);
    for l in &laid {
        let w = &score.words[l.j];
        let (since, at, size) = (t - w.from, l.at, l.size);
        if since < 0.0 {
            cx.out.word(&l.text, size * u, holo::a(holo::mix(GOLD, ICE, 0.2), 0.9 * fade * smooth((t - p.from + 0.3) / 0.3)), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + v * size) * u));
            continue;
        }
        let now = l.j == word;
        let [up, down] = l.text.reach();
        let wide = l.text.width * size;
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let come = smooth(since / 0.25) * fade;
        let c = mid + (at + vec2(0.0, (down - up) * size / 2.0)) * u;
        if now {
            cx.out.haze(holo::a(CYAN, 0.26 * come), &|x| ellipse(c, vec2(wide * 0.62, size * 0.7) * (0.4 + 0.9 * x) * u, 24));
        }
        cx.out.word(&l.text, size * u, holo::a(Color32::from_rgb(40, 6, 10), come), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + vec2(v.x * size + 0.025 * size, v.y * size + 0.05 * size)) * u));
        cx.out.shade = Some(Box::new(move |v: Vec2| armour(((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0), now)));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, come), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
        cx.out.outline(&l.text, size * u, holo::a(if now { ICE } else { GOLD }, 0.85 * come), (0.028 * size).min(3.0) * u, 1.0, &onto);
        // (A gleam across it as it comes in.)
        let pass = since / 0.8;
        if pass < 1.0 {
            let g = mid + (at + vec2(mix(-wide / 2.0 - size, wide / 2.0 + size, smooth(pass)), 0.0)) * u;
            let across = Vec2::angled(1.2 + PI / 2.0);
            let band = 0.14 * size * u;
            let mark = cx.out.mark();
            cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, 0.55 * come), Blur::None, &|_, _| Some(STILL), &onto);
            cx.out.keep(mark, &|q| band - (q - g).dot(across).abs());
        }
    }
}
