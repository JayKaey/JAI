//! Back In Black's own show (`party_shows`): the inside of an iron suit's helmet. The visor boots
//! with the count-in and comes alive when the riff hits; in the verses it reads the flight
//! (heading, altitude, speed, the music as thrust) and locks onto every word as it is sung; before
//! a chorus the repulsors charge, and in the chorus the suit breaks the sound barrier, each word
//! slammed down in red and gold by a repulsor's blast. In the solo a hologram of the arc reactor
//! turns in the middle while targets are locked and fired on; after the last words the suit
//! lands, vents, and the visor goes to standby. All of it is a function of the song's moment: a
//! seek shows at once what belongs there, and it looks the same at any frame rate.

use super::super::draw::{haze_ring, sparkle};
use super::backdrops::ellipse;
use super::kit::feel;
use super::rock::laid;
use super::*;
use crate::party_styles::Part;
use std::f32::consts::{PI, TAU};

/// The visor's light (the arc reactor's cyan and its white heart), the telemetry's amber, the
/// repulsors' orange, the armour's red and gold, and gunmetal lit and in the dark.
const CYAN: Color32 = Color32::from_rgb(0x4C, 0xF4, 0xFF);
const ICE: Color32 = Color32::from_rgb(0xE8, 0xFF, 0xFF);
const AMBER: Color32 = Color32::from_rgb(0xFF, 0xB0, 0x20);
const ORANGE: Color32 = Color32::from_rgb(0xFF, 0x6A, 0x1A);
const CRIMSON: Color32 = Color32::from_rgb(0xB3, 0x12, 0x1B);
const GOLD: Color32 = Color32::from_rgb(0xE6, 0xB8, 0x5C);
const STEEL: Color32 = Color32::from_rgb(0x5E, 0x6E, 0x78);
const GUNMETAL: Color32 = Color32::from_rgb(0x1C, 0x22, 0x28);

/// One beat of the studio take (s); its riff comes in this long before its first words, after a
/// count-in of four clicks, and it ends this long after them.
const BEAT: f32 = 60.0 / 93.47;
const RIFF: f32 = 24.1;
const AFTER: f32 = 228.8;

/// Where the song stands for the suit.
struct Suit {
    /// When the riff comes in (s): the visor has booted by then.
    drop: f32,
    /// The beat (counted from the drop on the studio take) and how far into it (0-1); how hard
    /// the music hits now (0-1).
    beat: i64,
    phase: f32,
    hit: f32,
    /// How much of each part it is now (they add up to 1): the intro, a verse, the climb to a
    /// chorus, a chorus, a solo, after the last words.
    parts: [f32; 6],
    /// How much nothing is sung now (0-1): the reactor takes the middle.
    free: f32,
    /// How much of the last chorus it is (0-1): overdrive.
    overdrive: f32,
    /// Seconds since the chorus now on began (its sonic boom), and since the last words.
    boom: f32,
    since: Option<f32>,
    /// How far the visor has gone to standby (0-1).
    standby: f32,
}

fn suit(cx: &Cx) -> Suit {
    let (t, ph) = (cx.t, &cx.score.phrases);
    let f = feel(cx, 60.0 / BEAT);
    let first = ph.first().map(|p| p.from);
    // (The studio take's words come 26.7 s in, give or take two: then its count-in, its riff and
    // its end are known to the beat. Another take boots in a few seconds and keeps to its kicks.)
    let studio = first.filter(|f| (f - 26.67).abs() <= 2.0);
    let drop = studio.map_or_else(|| first.map_or(4.0, |f| (0.15 * f).min(4.0)), |f| (f - RIFF).max(0.0));
    let (mut beat, mut phase, mut hit) = (f.beat, f.phase, f.hit);
    if let Some(first) = studio {
        let b = (t - drop) / BEAT;
        (beat, phase) = (b.floor() as i64, b.rem_euclid(1.0));
        // (Its four clicks, then until the words the riff's stabs, then the beat itself.)
        let e = (t - drop) / (BEAT / 2.0);
        hit = cx.kick.max(0.55 * (-phase * BEAT * 8.0).exp() * f32::from(u8::from(t > first)));
        for back in 0..4 {
            let k = e.floor() as i64 - back;
            let w = match k {
                -8..=-1 if k % 2 == 0 => 0.8,
                k if k >= 0 && t < first => [1.0, 0.0, 0.0, 0.8, 0.9, 0.0, 0.7, 0.0][k as usize % 8],
                _ => 0.0,
            };
            hit = hit.max(w * (-(e - k as f32) * BEAT / 2.0 * 9.0).exp());
        }
    }
    // (A chorus begins after a verse, or after a gap of four seconds; the last to begin is the
    // overdrive.)
    let starts = ph.iter().enumerate().filter(|(i, p)| p.chorus && (*i == 0 || !ph[i - 1].chorus || p.from - ph[i - 1].until > 4.0)).map(|(_, p)| p.from);
    let boom = starts.clone().filter(|s| *s <= t).last().map_or(f32::MAX, |s| t - s);
    let overdrive = f.parts[3] * starts.last().map_or(0.0, |s| smooth((t - s + 0.3) / 0.6));
    let since = match cx.score.part(t) {
        Part::Outro { since } if !ph.is_empty() => Some(since),
        _ => None,
    };
    let standby = since.map_or(0.0, |since| match studio {
        Some(first) => smooth((t - (first + AFTER - 16.0)) / 12.0),
        None => smooth((since - 24.0) / 12.0),
    });
    Suit { drop, beat, phase, hit, parts: f.parts, free: f.free, overdrive, boom, since, standby }
}

/// A readout in narrow capitals `size` units high, its left end, middle or right end (`align` 0,
/// 0.5, 1) at `at`.
fn readout(cx: &mut Cx, words: &str, at: Vec2, size: f32, align: f32, colour: Color32, alpha: f32) {
    if alpha > 0.01 {
        cx.line(Face::Narrow, words, at, [size, 1.1, 0.0, align], holo::a(colour, alpha.min(1.0)));
    }
}

/// A target lock about `c` (units), `r` its half size: four corner brackets turned by `turn`.
fn reticle(cx: &mut Cx, c: Vec2, r: Vec2, turn: f32, colour: Color32, alpha: f32) {
    if alpha < 0.01 {
        return;
    }
    let (spin, leg) = (Rot2::from_angle(turn), 0.34 * r.x.min(r.y));
    let (mid, u) = (cx.mid, cx.u);
    let on = |v: Vec2| mid + v * u;
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let corner = vec2(sx * r.x, sy * r.y);
        let pts = [corner - vec2(0.0, sy * leg), corner, corner - vec2(sx * leg, 0.0)].map(|v| on(c + spin * v));
        cx.out.stroke(&pts, false, 2.2 * u, holo::a(colour, alpha));
    }
}

/// The arc reactor about `c` (units), `r` its radius: its housing, ten coils lit as far as
/// `power` (0-1) has come round, and a white core that burns brighter on `pulse`, in a bloom.
fn reactor(cx: &mut Cx, c: Vec2, r: f32, power: f32, pulse: f32, alpha: f32) {
    if alpha < 0.01 {
        return;
    }
    let (at, u) = (cx.mid + c * cx.u, cx.u);
    cx.out.haze(holo::a(CYAN, alpha * (0.12 + 0.2 * power + 0.3 * pulse)), &|x| haze_ring(at, r * u * (0.7 + 2.4 * x)));
    cx.out.fill(&haze_ring(at, r * u), holo::a(GUNMETAL, 0.9 * alpha));
    cx.out.stroke(&haze_ring(at, r * u), true, 0.07 * r * u, holo::a(STEEL, alpha));
    cx.out.stroke(&haze_ring(at, 1.04 * r * u), true, 1.2 * u, holo::a(ICE, 0.5 * alpha));
    for k in 0..10 {
        let lit = smooth((power * 10.0 - k as f32) / 0.8);
        let (a0, a1) = (k as f32 * TAU / 10.0 - PI / 2.0 + 0.07, (k + 1) as f32 * TAU / 10.0 - PI / 2.0 - 0.07);
        let coil = [(a0, 0.6), (mix(a0, a1, 0.5), 0.6), (a1, 0.6), (a1, 0.88), (mix(a0, a1, 0.5), 0.88), (a0, 0.88)].map(|(a, m)| at + Vec2::angled(a) * r * m * u);
        cx.out.fill(&coil, holo::a(holo::mix(STEEL, CYAN, lit), alpha * (0.35 + 0.55 * lit)));
    }
    cx.out.stroke(&haze_ring(at, 0.5 * r * u), true, 0.05 * r * u, holo::a(ICE, alpha * (0.3 + 0.6 * power)));
    let core = power * (0.75 + 0.25 * pulse);
    cx.out.haze(holo::a(ICE, 0.6 * alpha * core), &|x| haze_ring(at, r * u * (0.25 + 0.5 * x)));
    cx.out.fill(&haze_ring(at, 0.3 * r * u), holo::a(holo::mix(CYAN, ICE, core), alpha * (0.3 + 0.7 * core)));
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
/// out at its middle; the heading across the top; the music's bands as thrust along the foot,
/// either side of the reactor.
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
    let span = 0.42 * smooth((sweep - 0.05) / 0.7);
    if span > 0.01 {
        for (base, scroll, words) in [(PI, altitude / 50.0, format!("ALT {:>6}", (altitude / 10.0).round() as i32 * 10)), (0.0, mach * 25.0, format!("MACH {mach:.2}"))] {
            let arc = |a: f32, m: f32| on(vec2(a.cos() * r.x * m, a.sin() * r.y * m));
            let rim: Vec<Pos2> = (0..=32).map(|k| arc(base + (k as f32 / 32.0 * 2.0 - 1.0) * span, 1.0)).collect();
            cx.out.stroke(&rim, false, 18.0 * u, holo::a(CYAN, 0.06 * show));
            cx.out.stroke(&rim, false, 1.6 * u, holo::a(ICE, 0.7 * show));
            let inner: Vec<Pos2> = rim.iter().map(|p| mid + (*p - mid) * 0.965).collect();
            cx.out.stroke(&inner, false, 1.0 * u, holo::a(CYAN, 0.3 * show));
            let (whole, part) = (scroll.floor() as i64, scroll.fract());
            for k in -14i64..=14 {
                let a = base + (k as f32 - part) * 0.03 * if base == 0.0 { -1.0 } else { 1.0 };
                if (a - base).abs() > span {
                    continue;
                }
                let major = (whole + k).rem_euclid(5) == 0;
                cx.out.stroke(&[arc(a, 0.968), arc(a, if major { 0.995 } else { 0.982 })], false, 1.2 * u, holo::a(ICE, (if major { 0.7 } else { 0.4 }) * show));
            }
            // (Each reading stands under its tape's foot, where no line of the song ever reaches.)
            let foot = vec2(0.42f32.cos() * r.x, 0.42f32.sin() * r.y + 0.16 * side);
            let (at, align) = if base == 0.0 { (foot, 1.0) } else { (vec2(-foot.x, foot.y), 0.0) };
            readout(cx, &words, at, 0.042 * side, align, ICE, 0.85 * show * smooth((sweep - 0.5) / 0.3));
        }
    }
    // (The heading, across the top.)
    let heading = 312.0 + 24.0 * (t * 0.045).sin() + 9.0 * (t * 0.13).sin();
    let (y, wide) = (-0.86 * half.y, 0.3 * half.x);
    for d in ((heading - 40.0) / 5.0).ceil() as i32..=((heading + 40.0) / 5.0).floor() as i32 {
        let x = (d as f32 * 5.0 - heading) / 40.0 * wide;
        let edge = (1.0 - (x / wide).powi(2)) * show * smooth((sweep - 0.3) / 0.4);
        let tall = if d % 3 == 0 { 14.0 } else { 7.0 };
        cx.out.stroke(&[on(vec2(x, y)), on(vec2(x, y + tall))], false, 1.2 * u, holo::a(ICE, 0.6 * edge));
        if d.rem_euclid(9) == 0 {
            let name = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][(d.rem_euclid(72) / 9) as usize];
            readout(cx, name, vec2(x, y - 0.022 * side), 0.03 * side, 0.5, ICE, 0.8 * edge);
        }
    }
    let caret = [vec2(0.0, y + 18.0), vec2(-7.0, y + 30.0), vec2(7.0, y + 30.0)].map(|v| on(v));
    cx.out.fill(&caret, holo::a(AMBER, 0.9 * show * smooth((sweep - 0.3) / 0.4)));
    // (Thrust: the music's bands either side of the reactor, low notes nearest it.)
    let n = 12;
    let bars = show * smooth((sweep - 0.6) / 0.4);
    if bars > 0.01 {
        for way in [-1.0, 1.0] {
            for k in 0..n {
                let x = way * (0.1 + 0.34 * (k as f32 + 0.5) / n as f32) * half.x;
                let level = cx.loud(k as f32 / (n - 1) as f32);
                let base = 0.93 * half.y - 0.05 * half.y * (x / (0.45 * half.x)).powi(2);
                let (h, w) = ((0.012 + 0.11 * level) * half.y * bars, 0.2 * half.x / n as f32);
                let bar = [vec2(x - w / 2.0, base), vec2(x + w / 2.0, base), vec2(x + w / 2.0, base - h), vec2(x - w / 2.0, base - h)].map(|v| on(v));
                cx.out.fill(&bar, holo::a(holo::mix(AMBER, CRIMSON, smooth((level - 0.45) / 0.4)), 0.85 * show));
                cx.out.stroke(&[bar[3], bar[2]], false, 1.5 * u, holo::a(ICE, 0.8 * show));
            }
        }
    }
}

/// The diagnostic rings about the reactor while the visor boots (`boot` 0-1): dashed rings that
/// spin, then lock one after another, a bracket at each quarter once locked.
fn diagnostics(cx: &mut Cx, c: Vec2, r: f32, boot: f32, show: f32) {
    let (mid, t, u) = (cx.mid, cx.t, cx.u);
    let on = |v: Vec2| mid + v * u;
    for k in 0..3 {
        let lock = smooth((boot - 0.35 - 0.18 * k as f32) / 0.2);
        let radius = r * (1.45 + 0.42 * k as f32);
        let n = 24 + 12 * k;
        let way = if k % 2 == 0 { 1.0 } else { -1.0 };
        let turn = (1.0 - lock) * t * (2.0 + k as f32) * way + 0.03 * (t * 0.5 + k as f32).sin();
        let alpha = show * (0.25 + 0.45 * lock) * smooth((boot - 0.1 * k as f32) / 0.2);
        if alpha < 0.01 {
            continue;
        }
        for d in 0..n {
            let a0 = turn + d as f32 * TAU / n as f32;
            let dash: Vec<Pos2> = (0..4).map(|i| on(c + Vec2::angled(a0 + i as f32 / 3.0 * 0.55 * TAU / n as f32) * radius)).collect();
            cx.out.stroke(&dash, false, (1.2 + 0.8 * lock) * u, holo::a(CYAN, alpha));
        }
        for q in 0..4 {
            let a = q as f32 * PI / 2.0 + PI / 4.0;
            cx.out.stroke(&[on(c + Vec2::angled(a) * radius * 1.04), on(c + Vec2::angled(a) * radius * 1.12)], false, 2.0 * u, holo::a(ICE, show * lock));
        }
    }
}

/// The sky the suit flies through in a chorus (`power` 0-1.5): dusk above a golden horizon that
/// banks with the flight, clouds and streaks rushing past from the middle, the vapour cone of the
/// sound barrier as a chorus begins, and a ring of the repulsors' light on every bar's first beat.
fn sky(cx: &mut Cx, s: &Suit, power: f32) {
    if power < 0.01 {
        return;
    }
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let (side, p) = (half.min_elem(), power.min(1.0));
    let bank = Rot2::from_angle(0.09 * (t * 0.31).sin() + 0.04 * (t * 0.83).sin());
    let h = 0.2;
    let rows = [(-1.5, Color32::from_rgb(8, 16, 34), 0.9), (h - 0.3, Color32::from_rgb(34, 30, 52), 0.75), (h, GOLD, 0.26), (h + 0.05, ORANGE, 0.1), (1.5, Color32::from_rgb(8, 6, 6), 0.85)];
    for k in 0..rows.len() - 1 {
        let ((y0, c0, a0), (y1, c1, a1)) = (rows[k], rows[k + 1]);
        cx.out.net(2, 2, &|x, y| (mid + (bank * vec2((x * 2.0 - 1.0) * half.x * 1.7, mix(y0, y1, y) * half.y)) * u, if y < 0.5 { holo::a(c0, a0 * p) } else { holo::a(c1, a1 * p) }));
    }
    let speed = 1.0 + 0.6 * s.overdrive;
    for k in 0..14 {
        let z = (t * 0.3 * speed * (0.8 + 0.4 * rnd(k, 3)) + rnd(k, 1)).fract();
        let at = bank * (Vec2::angled(TAU * rnd(k, 2)) * half * (0.12 + 1.4 * z * z));
        let r = side * (0.05 + 0.5 * z * z);
        let c = mid + at * u;
        cx.out.haze(holo::a(holo::mix(STEEL, ICE, 0.3 + 0.4 * rnd(k, 4)), 0.14 * p * (PI * z).sin()), &|x| ellipse(c, vec2(r, 0.6 * r) * (0.4 + 0.9 * x) * u, 20));
    }
    for k in 0..48 {
        let z = (t * 0.85 * speed * (0.7 + 0.6 * rnd(k, 5)) + rnd(k, 6)).fract();
        let way = Vec2::angled(TAU * rnd(k, 7)) * half / side;
        let r0 = side * (0.14 + 1.6 * z * z);
        cx.out.stroke(&[mid + bank * (way * r0) * u, mid + bank * (way * r0 * (1.1 + 0.3 * z)) * u], false, (1.0 + 2.2 * z) * u, holo::a(ICE, 0.5 * p * z * (1.0 - z).sqrt()));
    }
    if s.boom < 1.4 {
        let e = smooth(s.boom / 1.4);
        let r = side * (0.15 + 1.8 * e);
        cx.out.stroke(&ellipse(mid, vec2(r, 0.8 * r) * u, 72), true, (14.0 * (1.0 - e) + 2.0) * u, holo::a(ICE, 0.35 * p * (1.0 - s.boom / 1.4).powf(1.5)));
        cx.out.haze(holo::a(ICE, 0.3 * p * (1.0 - s.boom / 0.35).max(0.0)), &|x| ellipse(mid, vec2(side, side) * (0.2 + 1.4 * x) * u, 24));
    }
    let bar = s.beat.rem_euclid(4) as f32 + s.phase;
    for back in 0..2 {
        let age = (bar + 4.0 * back as f32) * BEAT;
        if age > 1.6 {
            continue;
        }
        let e = smooth(age / 1.6);
        let r = side * (0.12 + 1.4 * e);
        cx.out.stroke(&ellipse(mid, vec2(r, 0.92 * r) * u, 72), true, (5.0 * (1.0 - e) + 1.0) * u, holo::a(ICE, 0.6 * p * (1.0 - e).powf(1.5)));
        cx.out.stroke(&ellipse(mid, vec2(1.04 * r, 0.96 * r) * u, 72), true, 10.0 * u, holo::a(CYAN, 0.16 * p * (1.0 - e)));
    }
}

/// The repulsors charging before a chorus (`b` 0-1): rings drawn in to the middle, the palms'
/// light swelling at the corners, heat shimmering up from below, the charge counted in amber and
/// an overdrive warning at its end.
fn charge(cx: &mut Cx, s: &Suit, b: f32) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let side = half.min_elem();
    for k in 0..6 {
        let x = (t * 0.8 + k as f32 / 6.0).fract();
        let r = side * (1.3 - 1.1 * x);
        cx.out.stroke(&ellipse(mid, vec2(r, 0.86 * r) * u, 72), true, (1.0 + 2.5 * x) * u, holo::a(holo::mix(CYAN, AMBER, x), 0.4 * b * (PI * x).sin()));
    }
    for k in 0..5 {
        let y = half.y * (1.0 - 1.3 * (t * 0.22 + k as f32 / 5.0).fract());
        let wave: Vec<Pos2> = (0..=40).map(|i| { let x = (i as f32 / 40.0 * 2.0 - 1.0) * half.x; on(vec2(x, y + 7.0 * (x * 0.013 + t * 3.1 + k as f32).sin())) }).collect();
        cx.out.stroke(&wave, false, 2.0 * u, holo::a(ORANGE, 0.1 * b));
    }
    readout(cx, &format!("REPULSOR CHARGE {:>3}%", (b * 100.0).round() as u32), vec2(0.0, -0.66 * half.y), 0.034 * side, 0.5, AMBER, 0.9 * smooth(b * 3.0));
    if b > 0.6 && s.phase < 0.5 {
        readout(cx, "OVERDRIVE", vec2(0.0, -0.74 * half.y), 0.05 * side, 0.5, if s.beat % 2 == 0 { AMBER } else { CYAN }, smooth((b - 0.6) / 0.15));
    }
}

/// The repulsors in the palms, raised at the foot of the visor (`b` 0-1): their light swells as
/// they charge.
fn palms(cx: &mut Cx, s: &Suit, b: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    for way in [-1.0, 1.0] {
        let c = mid + vec2(way * 0.86 * half.x, 0.92 * half.y) * u;
        let r = half.min_elem() * (0.04 + 0.14 * b) * (1.0 + 0.15 * s.hit);
        cx.out.haze(holo::a(CYAN, 0.5 * b), &|x| haze_ring(c, r * u * (0.3 + 1.7 * x)));
        cx.out.haze(holo::a(ICE, 0.9 * b), &|x| haze_ring(c, r * u * (0.1 + 0.35 * x)));
    }
}

/// The hologram of the arc reactor turning in the middle while nothing is sung (`w` 0-1): its
/// housing, coils and inner ring as lines of light in depth, a scan passing through it, callouts
/// to its readings; about it targets are locked one after another and fired on by the repulsors
/// (as much as `fight`: in the solo), and arcs of energy crawl over its rim on the hits.
fn hologram(cx: &mut Cx, s: &Suit, w: f32, fight: f32) {
    let (mid, u, half, t) = (cx.mid, cx.u, cx.half, cx.t);
    let on = |v: Vec2| mid + v * u;
    let side = half.min_elem();
    let big = 0.4 * side;
    // (It swings to and fro, never edge on, and turns about its own axis.)
    let (yaw, pitch, roll) = (0.75 * (t * 0.35).sin(), 0.45 + 0.15 * (t * 0.27).sin(), t * 0.3);
    let (cy, sy, cp, sp) = (yaw.cos(), yaw.sin(), pitch.cos(), pitch.sin());
    // (A point of the reactor, its middle at the origin, to the screen, and how far back it is.)
    let project = |x: f32, y: f32, z: f32| -> (Pos2, f32) {
        let (x1, z1) = (x * cy - z * sy, x * sy + z * cy);
        let (y2, z2) = (y * cp - z1 * sp, y * sp + z1 * cp);
        (mid + vec2(x1, y2) * (3.2 * big / (3.2 * big + z2)) * u, z2 / big)
    };
    let light = |depth: f32| holo::a(CYAN, w * (0.62 - 0.3 * depth).clamp(0.12, 0.9));
    // (Each ring in twelve pieces, the nearer brighter.)
    let ring = |cx: &mut Cx, r: f32, z: f32, width: f32| {
        for k in 0..12 {
            let pts: Vec<(Pos2, f32)> = (0..=4).map(|i| { let a = (k * 4 + i) as f32 * TAU / 48.0; project(r * a.cos(), r * a.sin(), z) }).collect();
            cx.out.stroke(&pts.iter().map(|p| p.0).collect::<Vec<_>>(), false, width * u, light(pts[2].1));
        }
    };
    let depth = 0.16 * big;
    for z in [-depth, depth] {
        ring(cx, big, z, 1.6);
        ring(cx, 0.93 * big, z, 1.0);
    }
    ring(cx, 0.48 * big, 0.0, 1.4);
    for k in 0..12 {
        let a = roll + k as f32 * TAU / 12.0;
        let (p, q) = (project(big * a.cos(), big * a.sin(), -depth), project(big * a.cos(), big * a.sin(), depth));
        cx.out.stroke(&[p.0, q.0], false, 1.0 * u, light((p.1 + q.1) / 2.0));
    }
    for k in 0..10 {
        let (a0, a1) = (roll + k as f32 * TAU / 10.0 + 0.08, roll + (k + 1) as f32 * TAU / 10.0 - 0.08);
        for z in [-0.1 * big, 0.1 * big] {
            let face: Vec<(Pos2, f32)> = [(a0, 0.6), (a1, 0.6), (a1, 0.86), (a0, 0.86)].iter().map(|(a, m)| project(big * m * a.cos(), big * m * a.sin(), z)).collect();
            cx.out.stroke(&face.iter().map(|p| p.0).collect::<Vec<_>>(), true, 1.1 * u, light(face[0].1));
        }
    }
    // (The scan: a plane of light passing up and down through it.)
    let level = big * (t * 1.3).sin();
    let reach = (big * big - level * level).max(0.0).sqrt();
    let scan: Vec<Pos2> = (0..=24).map(|i| { let a = i as f32 * TAU / 24.0; project(reach * a.cos(), level, reach * a.sin()).0 }).collect();
    cx.out.stroke(&scan, true, 2.0 * u, holo::a(ICE, 0.45 * w));
    // (Callouts to its readings.)
    for (k, (words, x, y)) in [("CORE OUTPUT 3.0 GJ/S", -0.6, -0.34), ("COIL 07  410 K", 0.6, -0.26), ("FIELD STABLE", 0.58, 0.3)].into_iter().enumerate() {
        let a = roll + k as f32 * 2.3 + 0.4;
        let (from, _) = project(0.74 * big * a.cos(), 0.74 * big * a.sin(), -0.1 * big);
        let to = vec2(x * half.x, y * half.y);
        let knee = to - vec2(x.signum() * 0.06 * half.x, 0.0);
        cx.out.stroke(&[from, on(knee), on(to)], false, 1.2 * u, holo::a(ICE, 0.45 * w));
        cx.out.fill(&haze_ring(from, 3.0 * u), holo::a(ICE, 0.8 * w));
        readout(cx, words, to + vec2(x.signum() * 0.01 * half.x, -0.03 * side), 0.03 * side, if x < 0.0 { 1.0 } else { 0.0 }, ICE, 0.8 * w);
    }
    // (Four targets about it, locked in turn, a bar apart; each fired on as it locks.)
    let w = w * fight;
    let bars = (t - s.drop).max(0.0) / (4.0 * BEAT);
    for k in 0..4 {
        let a = k as f32 * TAU / 4.0 + 0.6 + 0.05 * t;
        let p = vec2(a.cos() * 0.62 * half.x, a.sin() * 0.5 * half.y);
        let cycle = (bars / 4.0 + k as f32 / 4.0).fract();
        let lock = smooth(cycle / 0.12);
        let r = side * 0.05 * (1.0 + 1.4 * (1.0 - lock));
        reticle(cx, p, vec2(r, r), 0.9 * (1.0 - lock), if lock > 0.98 { ICE } else { AMBER }, 0.85 * w);
        cx.out.fill(&haze_ring(on(p), 3.0 * u), holo::a(if lock > 0.98 { CRIMSON } else { AMBER }, 0.9 * w));
        if lock > 0.98 {
            readout(cx, &format!("TGT {:02}", k + 1), p + vec2(r * 1.2, -r * 1.2), 0.026 * side, 0.0, AMBER, 0.8 * w);
        }
        let fired = (cycle - 0.14) * 16.0 * BEAT;
        if (0.0..0.35).contains(&fired) {
            let e = 1.0 - fired / 0.35;
            let palm = vec2(p.x.signum() * 0.86 * half.x, 0.92 * half.y);
            let (from, to) = (on(palm), on(p));
            cx.out.stroke(&[from, to], false, 14.0 * u * e, holo::a(CYAN, 0.3 * w * e));
            cx.out.stroke(&[from, to], false, 3.0 * u, holo::a(ICE, 0.9 * w * e));
            cx.out.haze(holo::a(ICE, 0.6 * w * e), &|x| haze_ring(to, side * 0.08 * u * (0.3 + x)));
            cx.out.fill(&sparkle(to, side * 0.05 * u * (1.0 + e)), holo::a(Color32::WHITE, w * e));
        }
    }
    // (Arcs over its rim on the hits, a new path every twelfth of a second.)
    let arc = ((s.hit - 0.45) / 0.55).clamp(0.0, 1.0) * w;
    if arc > 0.02 {
        let bucket = (t * 12.0) as usize;
        for k in 0..2 {
            let n = bucket * 2 + k;
            let a0 = rnd(n, 31) * TAU;
            let a1 = a0 + 0.5 + 0.6 * rnd(n, 32);
            let path: Vec<Pos2> = (0..=10).map(|i| { let a = mix(a0, a1, i as f32 / 10.0); let r = big * (1.0 + 0.16 * (rnd(n * 11 + i, 33) - 0.5)); project(r * a.cos(), r * a.sin(), -depth).0 }).collect();
            cx.out.stroke(&path, false, 5.0 * u, holo::a(CYAN, 0.3 * arc));
            cx.out.stroke(&path, false, 1.6 * u, holo::a(ICE, arc));
        }
    }
}

/// The landing after the last words (`since` s): its shock across the ground, a flash, sparks
/// thrown up, dust, and steam from the vents at the sides.
fn landing(cx: &mut Cx, since: f32, show: f32) {
    let (mid, u, half) = (cx.mid, cx.u, cx.half);
    let on = |v: Vec2| mid + v * u;
    let ground = vec2(0.0, 0.8 * half.y);
    let c = on(ground);
    if since < 1.6 {
        let e = smooth(since / 1.6);
        let r = vec2(1.0, 0.14) * half.x * (0.08 + 1.5 * e);
        cx.out.stroke(&ellipse(c, r * u, 72), true, (6.0 * (1.0 - e) + 1.5) * u, holo::a(ICE, show * (1.0 - e).powf(1.3)));
        cx.out.stroke(&ellipse(c, r * 1.06 * u, 72), true, 16.0 * u, holo::a(CYAN, 0.2 * show * (1.0 - e)));
    }
    cx.out.haze(holo::a(ICE, 0.7 * show * (-since * 3.0).exp()), &|x| ellipse(c, vec2(0.5 * half.x, 0.2 * half.y) * (0.2 + x) * u, 24));
    if since < 1.2 {
        let life = since / 1.2;
        for k in 0..28 {
            let way = Vec2::angled(-PI / 2.0 + (rnd(k, 41) - 0.5) * 2.6);
            let speed = (500.0 + 900.0 * rnd(k, 42)) * half.y / 540.0;
            let head = ground + way * speed * since + vec2(0.0, 900.0 * since * since);
            let tail = head - (way * speed + vec2(0.0, 1800.0 * since)) * 0.03;
            cx.out.stroke(&[on(head), on(tail)], false, 2.4 * u * (1.0 - 0.5 * life), holo::a(holo::mix(GOLD, ICE, 1.0 - life), show * (1.0 - life)));
        }
    }
    for k in 0..10 {
        let age = since - 0.06 * k as f32;
        if !(0.0..3.5).contains(&age) {
            continue;
        }
        let way = if k % 2 == 0 { 1.0 } else { -1.0 };
        let at = on(ground + vec2(way * (0.05 + 0.6 * age.powf(0.6) * (0.5 + rnd(k, 43))) * half.x, -0.2 * age * half.y));
        let r = half.y * (0.06 + 0.12 * age);
        cx.out.haze(holo::a(STEEL, 0.16 * show * (1.0 - age / 3.5)), &|x| haze_ring(at, r * u * (0.4 + x)));
    }
    for way in [-1.0, 1.0] {
        for k in 0..3 {
            let puff = since - 0.8 - 1.3 * k as f32;
            let age = puff - (puff / 3.9).floor() * 3.9;
            if puff < 0.0 || since > 12.0 || age > 2.2 {
                continue;
            }
            let at = on(vec2(way * 0.7 * half.x, 0.95 * half.y - 0.25 * half.y * age));
            cx.out.haze(holo::a(ICE, 0.12 * show * (1.0 - age / 2.2)), &|x| haze_ring(at, half.y * (0.04 + 0.08 * age) * u * (0.4 + x)));
        }
    }
}

/// Back In Black's backdrop: the helmet (see the module's head).
pub(super) fn helmet(cx: &mut Cx) {
    let s = suit(cx);
    let [intro, _, build, chorus, solo, _] = s.parts;
    let (t, half) = (cx.t, cx.half);
    let side = half.min_elem();
    let boot = smooth(t / s.drop.max(0.4));
    let standby = s.standby;
    let off = |at: f32| 1.0 - smooth((standby - at) / 0.25);
    // (The landing shakes the whole visor.)
    let (keep, shake) = (cx.mid, s.since.map_or(Vec2::ZERO, |x| vec2((x * 71.0).sin(), (x * 59.0).cos()) * 16.0 * (-x * 4.0).exp()));
    cx.mid += shake * cx.u;
    sky(cx, &s, chorus * (1.0 + 0.5 * s.overdrive));
    if build > 0.01 {
        charge(cx, &s, build);
    }
    // (The hologram in the solo, and after the landing until the standby.)
    let held = solo + s.since.map_or(0.0, |x| smooth((x - 2.0) / 1.5)) * off(0.55);
    if held > 0.01 {
        hologram(cx, &s, held.min(1.0), solo.min(1.0));
    }
    // (The reactor: in the middle while nothing is sung, below the words while they are.)
    let centre = s.free;
    let c = vec2(0.0, mix(0.82 * half.y, 0.0, centre));
    let r = side * mix(0.05, if held > 0.5 { 0.1 } else { 0.15 }, centre);
    let since_drop = t - s.drop;
    let flare = s.hit.max(if (0.0..0.6).contains(&since_drop) { 1.0 - since_drop / 0.6 } else { 0.0 });
    let hum = if standby > 0.0 { 0.15 + 0.85 * (1.0 - standby) * (0.8 + 0.2 * (t * 2.2).sin()) } else { 1.0 };
    if intro > 0.01 {
        diagnostics(cx, c, r, boot, intro * centre);
    }
    reactor(cx, c, r, boot, flare, hum);
    // (The riff hits: the reactor bursts to full, a ring of its light across the visor, sparks.)
    if (0.0..1.6).contains(&since_drop) {
        let (e, at, u) = (smooth(since_drop / 1.6), cx.mid + c * cx.u, cx.u);
        cx.out.haze(holo::a(holo::mix(CYAN, ICE, 0.5), 0.7 * (1.0 - since_drop / 0.35).max(0.0)), &|x| haze_ring(at, side * u * (0.08 + 0.7 * x)));
        let rr = side * (0.15 + 1.6 * e);
        cx.out.stroke(&ellipse(at, vec2(rr, rr) * u, 72), true, (8.0 * (1.0 - e) + 1.0) * u, holo::a(ICE, (1.0 - e).powf(1.5)));
        cx.out.stroke(&ellipse(at, vec2(rr, rr) * 1.05 * u, 72), true, 18.0 * u, holo::a(CYAN, 0.2 * (1.0 - e)));
        for k in 0..24 {
            let way = Vec2::angled(TAU * (k as f32 + rnd(k, 51)) / 24.0);
            let (a, b) = (rr * (0.85 + 0.2 * rnd(k, 52)), rr * (1.0 + 0.25 * rnd(k, 53)));
            cx.out.stroke(&[at + way * a * u, at + way * b * u], false, 2.0 * u, holo::a(ICE, 0.8 * (1.0 - e)));
        }
    }
    if let Some(since) = s.since {
        landing(cx, since, 1.0);
    }
    glass(cx, off(0.15));
    if build.max(held) > 0.01 {
        palms(cx, &s, build.max(0.5 * solo));
    }
    telemetry(cx, &s, off(0.3) * boot, boot);
    // (What it says: the song at the top left, what it is doing at the top right, the power while
    // it boots.)
    let edge = vec2(0.9 * half.x, 0.9 * half.y);
    readout(cx, "BACK IN BLACK // AC/DC", vec2(-edge.x, -edge.y), 0.03 * side, 0.0, ICE, 0.6 * boot * off(0.2));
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
    if t < s.drop + 1.5 && centre > 0.5 {
        readout(cx, &format!("POWER {:>3}%", (boot * 100.0).round() as u32), c + vec2(0.0, r * 3.2), 0.04 * side, 0.5, if boot < 1.0 { AMBER } else { ICE }, centre);
    }
    cx.mid = keep;
}

/// Back In Black's verses: the line projected on the visor as a hologram of wide capitals, bent a
/// little with the glass and swaying with the head. Each word as it is sung comes in as red and
/// cyan light that meet in white, a reticle turns and snaps onto it and reads its lock; those
/// sung stay cyan, those to come wait as faint outlines; scan lines run over the projection.
pub(super) fn visor(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let (sung, past, next) = (rgb(cx.look.sung), rgb(cx.look.past), rgb(cx.look.next));
    let laid = laid(cx, phrase, Face::Wide, true, [(half.x * 1.6).min(1500.0), (half.y * 0.78).min(620.0), 1.0, -0.06 * half.y], None);
    let sway = vec2(7.0 * (t * 0.5).sin(), 4.0 * (t * 0.37).sin());
    let bend = move |q: Vec2| q + sway + vec2(0.0, 0.07 * q.x * q.x / half.x);
    let (mut top, mut low, mut wide) = (f32::MAX, f32::MIN, 0.0f32);
    for l in &laid {
        let w = &score.words[l.j];
        let (since, size, at) = (t - w.from, l.size, l.at);
        let [up, down] = l.text.reach();
        (top, low, wide) = (top.min(at.y - up * size), low.max(at.y + down * size), wide.max((at.x.abs() + l.text.width * size / 2.0) * 2.0));
        let onto = |v: Vec2| Some(mid + bend(at + v * size) * u);
        if since < 0.0 {
            cx.out.outline(&l.text, size * u, holo::a(next, 0.6 * fade * smooth((t - p.from + 0.3) / 0.3)), 1.3 * u, 1.0, &onto);
            continue;
        }
        let now = l.j == word;
        let e = smooth(since / 0.22);
        if e < 1.0 {
            let d = 0.16 * size * (1.0 - e);
            for (dx, colour) in [(-d, CRIMSON), (d, CYAN)] {
                cx.out.word(&l.text, size * u, holo::a(colour, 0.6 * (1.0 - e) * fade), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (bend(at + v * size) + vec2(dx, 0.0)) * u));
            }
        }
        if now {
            let c = mid + bend(at) * u;
            cx.out.haze(holo::a(CYAN, 0.2 * fade), &|x| ellipse(c, vec2(l.text.width * size * 0.62, size * 0.7) * (0.4 + 0.9 * x) * u, 24));
        }
        let colour = if now { holo::mix(sung, Color32::WHITE, 0.2) } else { holo::mix(past, sung, (1.0 - (t - w.to) / 0.6).clamp(0.0, 1.0) * 0.5) };
        cx.out.word(&l.text, size * u, holo::a(colour, (0.3 + 0.7 * e) * fade), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.outline(&l.text, size * u, holo::a(if now { Color32::WHITE } else { CYAN }, (0.2 + 0.4 * e) * fade), 1.2 * u, 1.0, &onto);
        if now {
            // (The lock: it comes larger and turned, in amber, and snaps onto the word in white.)
            let snap = smooth(since / 0.2);
            let c = bend(at + vec2(0.0, (down - up) * size / 2.0));
            let r = vec2(l.text.width * size / 2.0 + 0.22 * size, (up + down) * size / 2.0 + 0.16 * size) * (1.0 + 0.7 * (1.0 - snap));
            reticle(cx, c, r, 0.7 * (1.0 - snap), holo::mix(AMBER, Color32::WHITE, snap), fade);
            // (Its number stands above the lock, below it on the phrase's lower line; a line between
            // two has no room for it.)
            let (over, under) = (laid.iter().any(|o| o.at.y < l.at.y - 0.5 * l.size), laid.iter().any(|o| o.at.y > l.at.y + 0.5 * l.size));
            if !(over && under) {
                let y = if over { r.y + 0.12 * size } else { -r.y - 0.12 * size };
                readout(cx, &format!("LOCK {:02}", l.j % 100), c + vec2(r.x, y), 0.16 * size, 1.0, AMBER, 0.9 * fade * snap);
            }
        }
    }
    // (Scan lines across the projection, rolling down: dark on the black, they show on the light.)
    if top < low {
        let pitch = ((low - top) / 40.0).max(5.0);
        let roll = (t * 18.0).rem_euclid(pitch);
        let mut y = top - pitch + roll;
        while y < low + pitch {
            let line: Vec<Pos2> = (0..=8).map(|k| mid + bend(vec2((k as f32 / 8.0 - 0.5) * (wide + 40.0), y)) * u).collect();
            cx.out.stroke(&line, false, 0.4 * pitch * u, holo::a(Color32::BLACK, 0.3 * fade));
            y += pitch;
        }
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

/// Back In Black's chorus: each word a capital of the armour's red and gold, slammed down on its
/// beat by a repulsor's blast: it comes larger out of the light, lands with rings of the
/// repulsor's white and cyan light round it and sparks, a gleam running over it; the sung one
/// burns in a cyan bloom, the line shakes with the kick. The words to come are engraved lines.
pub(super) fn repulsor(cx: &mut Cx, phrase: usize) {
    let (score, t, mid, u, fade, half, kick) = (cx.score, cx.t, cx.mid, cx.u, cx.fade, cx.half, cx.kick);
    let p = &score.phrases[phrase];
    let word = cx.own(phrase, 0).start;
    let laid = laid(cx, phrase, Face::Heavy, true, [(half.x * 1.5).min(1360.0), (half.y * 0.86).min(700.0), 0.92, -0.08 * half.y], None);
    let shake = vec2((t * 83.0).sin(), (t * 71.0).cos()) * 4.0 * kick;
    for l in &laid {
        let w = &score.words[l.j];
        let (since, at) = (t - w.from, l.at + shake);
        if since < 0.0 {
            let size = l.size;
            cx.out.outline(&l.text, size * u, holo::a(holo::mix(GOLD, GUNMETAL, 0.4), 0.6 * fade * smooth((t - p.from + 0.3) / 0.3)), 1.4 * u, 1.0, &|v| Some(mid + (at + v * size) * u));
            continue;
        }
        let now = l.j == word;
        let k = 1.0 - spring(since, 0.2, 0.5);
        let size = l.size * (1.0 + 0.45 * k.max(-0.2));
        let [up, down] = l.text.reach();
        let wide = l.text.width * size;
        let onto = |v: Vec2| Some(mid + (at + v * size) * u);
        let come = smooth(since / 0.04) * fade;
        let c = mid + (at + vec2(0.0, (down - up) * size / 2.0)) * u;
        if now {
            cx.out.haze(holo::a(CYAN, (0.24 + 0.2 * kick) * come), &|x| ellipse(c, vec2(wide * 0.62, size * 0.7) * (0.4 + 0.9 * x) * u, 24));
        }
        cx.out.word(&l.text, size * u, holo::a(Color32::from_rgb(40, 6, 10), come), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + vec2(v.x * size + 0.025 * size, v.y * size + 0.05 * size)) * u));
        cx.out.shade = Some(Box::new(move |v: Vec2| armour(((v.y + up) / (up + down).max(0.1)).clamp(0.0, 1.0), now)));
        cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, come), Blur::None, &|_, _| Some(STILL), &onto);
        cx.out.shade = None;
        cx.out.outline(&l.text, size * u, holo::a(if now { ICE } else { GOLD }, 0.85 * come), (0.028 * size).min(3.0) * u, 1.0, &onto);
        // (A gleam across it as it lands.)
        let pass = since / 0.35;
        if pass < 1.0 {
            let g = mid + (at + vec2(mix(-wide / 2.0 - size, wide / 2.0 + size, smooth(pass)), 0.0)) * u;
            let across = Vec2::angled(1.2 + PI / 2.0);
            let band = 0.14 * size * u;
            let mark = cx.out.mark();
            cx.out.word(&l.text, size * u, holo::a(Color32::WHITE, 0.55 * come), Blur::None, &|_, _| Some(STILL), &onto);
            cx.out.keep(mark, &|q| band - (q - g).dot(across).abs());
        }
        // (The repulsor's rings, and the sparks of the blow.)
        if since < 0.6 {
            let e = smooth(since / 0.6);
            let r = vec2(wide * 0.5 + 0.4 * size, 0.6 * size) * (0.7 + 1.2 * e);
            cx.out.stroke(&ellipse(c, r * u, 48), true, (3.5 * (1.0 - e) + 1.0) * u, holo::a(ICE, 0.8 * (1.0 - e).powf(1.5) * fade));
            cx.out.stroke(&ellipse(c, r * 1.12 * u, 48), true, 9.0 * u, holo::a(CYAN, 0.22 * (1.0 - e) * fade));
        }
        if since < 0.7 {
            let life = since / 0.7;
            let base = at + vec2(0.0, down * size * 0.5);
            for i in 0..9 {
                let n = l.j * 9 + i;
                let start = base + vec2((rnd(n, 21) - 0.5) * wide.max(size), 0.0);
                let way = Vec2::angled(-PI / 2.0 + (rnd(n, 22) - 0.5) * 2.2);
                let speed = (500.0 + 700.0 * rnd(n, 23)) * (0.4 + size / 300.0);
                let head = start + way * speed * (1.0 - (-since * 4.0).exp()) / 4.0 + vec2(0.0, 700.0 * since * since);
                let tail = head - (way * speed * (-since * 4.0).exp() + vec2(0.0, 1400.0 * since)) * 0.03;
                let colour = holo::mix(holo::mix(ORANGE, GOLD, rnd(n, 24)), Color32::WHITE, (1.0 - life * 1.6).max(0.0));
                cx.out.stroke(&[mid + head * u, mid + tail * u], false, 2.6 * u * (1.0 - 0.5 * life), holo::a(colour, (1.0 - life) * fade));
            }
        }
    }
}
