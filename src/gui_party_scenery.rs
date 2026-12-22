//! Foregrounds shared by the song shows. Coordinates span -1 to 1 from the
//! centre. Use the short side for round objects, the full width for horizons.
//! All motion is a function of song time, including the lights on the keys.

use super::super::draw::{haze_ring, sparkle};
use super::backdrops::{beam, ellipse};
use super::*;
use crate::party_scenes::Scenery::{self, *};
use std::f32::consts::{PI, TAU};

fn light(out: &mut Canvas, at: Pos2, radius: f32, c: Color32) {
    out.haze(holo::a(c, 0.4), &|x| haze_ring(at, radius * (1.0 + 5.0 * x)));
    out.fill(&haze_ring(at, radius), c);
}

fn filament(out: &mut Canvas, points: &[Pos2], u: f32, colour: Color32) {
    for (width, strength) in [(23.0, 0.06), (9.0, 0.16), (2.8, 0.91)] {
        out.stroke(points, false, width * u, holo::a(colour, strength));
    }
}

pub(super) fn paint(cx: &mut Cx, set: Scenery, [a, b]: [Color32; 2], alpha: f32) {
    let (mid, mut half, u, t) = (cx.mid, cx.half, cx.u, cx.t);
    if cx.score.stage == Stage::Cinema {
        half.y = picture(half);
    }
    let p = |x, y| mid + vec2(x, y) * half * u;
    let unit = half.min_elem() * u;
    let ink = |c, opacity| holo::a(c, opacity * alpha);
    let dark = holo::mix(Color32::BLACK, b, 0.12);
    let mark = cx.out.mark();
    let out = &mut cx.out;
    match set {
        Water { reflection, horizon } => {
            // Broken reflections. The more distant ripples are thinner and closer together.
            out.net(15, 6, &|x, y| {
                let x = 2.0 * x - 1.0;
                let glow = 1.0 / (1.0 + ((x - reflection) * (8.0 - 4.0 * y)).powi(2));
                (p(x, mix(horizon, 1.0, y)), ink(holo::mix(dark, b, glow * (0.66 - 0.5 * y)), 0.88))
            });
            for i in 0..98 {
                let v = rnd(i, 813);
                let x = if i % 3 == 0 { rnd(i, 3) * 2.0 - 1.0 } else { reflection + (rnd(i, 8) - 0.5) * (0.1 + 0.66 * v) };
                let y = mix(horizon, 1.0, v * v);
                let wave = (6.0 * rnd(i, 1) + t * (0.36 + v)).sin();
                let w = 0.008 + 0.059 * v * rnd(i, 7);
                let x = x + w * wave;
                out.stroke(&[p(x - w, y), p(x + w, y)], false, u * (1.2 + 3.5 * v), ink(if i % 3 == 0 { b } else { a }, 0.4 + 0.31 * wave));
            }
        }
        Bridge => {
            // The deck, paired towers, suspension cables and the lights of a passing train.
            for side in [-1.0, 1.0] {
                let x = 0.71 * side;
                for d in [-0.03, 0.03] {
                    out.stroke(&[p(x + d, 0.04), p(x + d, 1.0)], false, 17.0 * u, ink(dark, 1.0));
                    out.stroke(&[p(x + d, 0.04), p(x + d, 0.79)], false, 2.0 * u, ink(a, 0.65));
                }
                for y in [0.09, 0.22, 0.49] {
                    out.stroke(&[p(x - 0.03, y), p(x + 0.03, y)], false, 10.0 * u, ink(dark, 0.96));
                }
                light(out, p(x, 0.04), 4.0 * u, ink(b, 1.0));
                let wire = |s: f32| p(side * s, 0.62 - 0.56 * (s.min(1.42 - s) / 0.71).powi(2));
                for i in 0..28 {
                    let s = i as f32 / 28.0;
                    out.stroke(&[wire(s), p(side * s, 0.76)], false, 1.8 * u, ink(a, 0.48));
                    out.stroke(&[wire(s), wire(s + 1.0 / 28.0)], false, 3.0 * u, ink(a, 0.88));
                }
            }
            out.stroke(&[p(-1.0, 0.77), p(1.0, 0.77)], false, 25.0 * u, ink(dark, 0.98));
            out.stroke(&[p(-1.0, 0.74), p(1.0, 0.74)], false, 2.0 * u, ink(b, 0.9));
            for i in 0..22 {
                let x = (0.11 * t - 0.033 * i as f32).rem_euclid(3.0) - 1.5;
                out.stroke(&[p(x, 0.722), p(x + 0.021, 0.722)], false, 6.0 * u, ink(a, 0.92));
            }
        }
        Rails | Streetlights { .. } => {
            let y = if let Streetlights { horizon } = set { horizon } else { 0.36 };
            let at = |s, z| p(s * z, mix(y, 1.0, z));
            let phase = (0.26 * t).fract();
            if set == Rails {
                for k in 1..18 {
                    let z = 2.0 / (k as f32 + 1.0 - phase);
                    out.stroke(&[at(-0.88, z), at(0.88, z)], false, 15.0 * z * u, ink(b, 0.42 * smooth((z - 0.11) * 12.0)));
                }
                for side in [-0.56, 0.56] {
                    out.net(4, 2, &|x, z| (at(side + 0.047 * x, z), ink(if x < 0.4 { a } else { dark }, 0.95)));
                }
                light(out, p(0.0, y), unit * 0.042, ink(a, 0.97));
            }
            for side in [-1.0, 1.0] {
                for i in (0..8).rev() {
                    let z = 1.65 / (1.28 + i as f32 - phase);
                    if z > 1.37 { continue; }
                    let fade = smooth((z - 0.21) * 6.0) * smooth((1.37 - z) / 0.18);
                    let c = ink(if side < 0.0 { a } else { b }, fade);
                    let top = p(side * z, y - z * (y + 0.58));
                    let arm = top - vec2(side * 0.2 * half.x, 38.0) * z * u;
                    out.stroke(&[at(side, z), top, arm], false, 9.0 * z * u, ink(dark, fade));
                    out.stroke(&[at(side, z), top, arm], false, 2.5 * z * u, c);
                    light(out, arm, z * 10.0 * u, c);
                }
            }
        }
        Pines | Reeds | Reef => {
            // Two depths of silhouettes. Keep the taller branches against the sides.
            for row in 0..2 {
                for i in 0..23 {
                    let x = (i as f32 + rnd(i, row) * 0.8) / 11.4 - 1.0;
                    let base = p(x, 0.988 + 0.04 * row as f32);
                    let h = unit * (0.15 + 0.78 * x.abs().powi(4)) * (0.48 + 0.88 * rnd(i, row + 2));
                    let c = ink(if row == 0 { holo::mix(b, a, 0.38) } else { b }, 0.94);
                    let lean = h * (0.09 * (4.0 * x + 0.48 * t).sin() + 0.23 * (rnd(i, 8) - 0.5));
                    if set == Pines {
                        out.stroke(&[base, base - vec2(0.0, h)], false, 0.038 * h, c);
                        for k in 0..6 {
                            let y = k as f32 * 0.137;
                            let tip = base - vec2(0.0, (1.0 - y) * h);
                            let foot = tip + vec2(0.0, h * 0.235);
                            let w = vec2(h * (0.076 + 0.19 * y), 0.0);
                            let branches = [foot + w, tip, foot - w];
                            out.fill(&branches, c);
                            out.stroke(&branches, false, 1.6 * u, ink(a, 0.45));
                        }
                    } else if set == Reeds {
                        for j in -2..=2 {
                            let blade = j as f32 * h * 0.073;
                            out.net(2, 6, &|x, v| {
                                let dx = v * v * (lean + blade) + (x - 0.5) * h * 0.034 * (1.0 - v);
                                (base + vec2(dx, -v * (0.64 * h - blade.abs())), c)
                            });
                        }
                        let tip = base + vec2(lean, -0.75 * h);
                        out.stroke(&[base, tip], false, 2.0 * u, c);
                        out.fill(&ellipse(tip, vec2(3.0, 12.0) * u, 8), ink(a, 0.86));
                    } else {
                        let tip = base + vec2(lean, -h * 0.55);
                        out.stroke(&[base, tip], false, 8.0 * u, c);
                        for k in 1..=4 {
                            let from = base.lerp(tip, k as f32 * 0.18);
                            let end = from + vec2(if k % 2 == 0 { 0.11 } else { -0.11 }, -0.11) * h;
                            let bud = end - vec2(0.0, h * 0.09);
                            out.stroke(&[from, end, bud], false, 6.0 * u, c);
                            out.fill(&haze_ring(bud, 4.0 * u), ink(a, 0.94));
                        }
                        out.fill(&haze_ring(tip, 5.0 * u), ink(a, 0.76));
                    }
                }
            }
        }
        Palms => {
            for (s, h) in [(-1.0, 0.72), (1.0, 1.16)] {
                let crown = p(s * 0.75, 0.87 - h);
                out.net(2, 14, &|x, y| (crown + vec2(s * y * (0.42 - y * 0.21) + (x - 0.5) * (0.022 + 0.04 * y), y * 1.25 * h) * half * u, ink(b, 1.0)));
                for i in 0..9 {
                    let angle = -3.2 + 0.42 * i as f32 + 0.035 * (t + i as f32).sin();
                    let axis = Vec2::angled(angle);
                    out.net(17, 3, &|x, y| {
                        let blade = (PI * x).sin() * (0.068 + 0.055 * (x * 50.0).sin());
                        let pt = axis * (0.54 * x) + axis.rot90() * ((y - 0.5) * blade) + vec2(0.0, 0.31 * x * x);
                        (crown + pt * unit, ink(holo::mix(b, a, 0.3 * y), 0.95))
                    });
                }
            }
        }
        Dunes | Fire | Ripples | Waves => {
            for k in 0..6 {
                let n = k as f32;
                let c = holo::mix(a, b, n / 5.0);
                let crest = |x: f32| {
                    let phase = x * 4.0 - n * 0.77 + t * 0.16;
                    let wave = (phase * 2.3).sin() + 0.43 * (phase * 3.7).sin();
                    match set {
                        Fire => {
                            let flicker = (x * 53.0 + 1.25 * t + n + 2.4 * wave).sin();
                            0.72 + 0.048 * n - (wave + 1.54) * (0.087 + 0.078 * flicker) * (0.22 + x.abs())
                        }
                        Ripples => -1.05 + 0.066 * n + 0.14 * wave,
                        Waves => 0.44 + 0.083 * n + 0.16 * wave * (x.abs() + 0.15),
                        _ => 0.56 + 0.083 * n + 0.13 * phase.cos() + 0.065 * wave,
                    }
                };
                out.net(97, 3, &|x, y| {
                    let x = x * 2.0 - 1.0;
                    let fall = if set == Ripples { -0.28 } else { 0.32 };
                    (p(x, crest(x) + y * fall), ink(holo::mix(c, dark, y.sqrt()), (1.0 - y) * if set == Fire { 0.78 } else { 0.45 }))
                });
                let line = std::array::from_fn::<_, 97, _>(|i| { let x = i as f32 / 48.0 - 1.0; p(x, crest(x)) });
                out.stroke(&line, false, 2.2 * u, ink(c, 0.78));
            }
        }
        Furnaces | Girders => {
            for side in [-1.0, 1.0] {
                if set == Furnaces {
                    for i in 0..5 {
                        let x = side * (0.36 + 0.14 * i as f32);
                        let top = 0.6 - 0.2 * rnd(i, 5) - 0.16 * i as f32;
                        let w = 0.034 + 0.032 * rnd(i, 7);
                        out.fill(&[p(x - w, top), p(x + w, top), p(x + w * 1.3, 1.0), p(x - w * 1.3, 1.0)], ink(dark, 1.0));
                        for k in 0..4 {
                            let y = top + k as f32 * 0.04;
                            out.stroke(&[p(x - w, y), p(x + w, y)], false, u * 5.0, ink(if k == 0 { a } else { b }, 0.85));
                        }
                        for j in -1..=1 {
                            let v = x + j as f32 * 0.55 * w;
                            let y = 0.65 + 0.09 * (t * 0.3 + i as f32 * 1.4 + j as f32).sin();
                            filament(out, &[p(v, y), p(v, 0.97)], u, ink(a, 0.96));
                        }
                    }
                } else {
                    for edge in [0.76, 0.97] {
                        out.stroke(&[p(side * edge, -1.0), p(side * edge, 1.0)], false, 23.0 * u, ink(dark, 0.96));
                    }
                    for i in -1..7 {
                        let y = (i as f32 + (t * 0.09).fract()) * 0.38 - 1.0;
                        for (x, v, c) in [(0.76, 0.97, a), (0.97, 0.76, b)] {
                            let bar = [p(side * x, y), p(side * v, y + 0.38)];
                            out.stroke(&bar, false, 19.0 * u, ink(dark, 0.93));
                            out.stroke(&bar, false, 2.0 * u, ink(c, 0.85));
                        }
                    }
                }
            }
        }
        Windows => {
            // A pair of lancets. Light travels behind the individual panes of glass.
            for s in [-1.0, 1.0] {
                let at = |x: f32, y: f32| p(s * (0.798 + 0.157 * x), mix(-0.88 + 0.45 * x.abs().powf(1.7), 0.88, y));
                for i in 0..6 {
                    for j in 0..9 {
                        let (x, y) = (i as f32 / 3.0 - 1.0, j as f32 / 9.0);
                        let seed = rnd(i * 9 + j, 8);
                        let sun = 0.32 + 0.14 * (t * 0.4 + 2.0 * y + x + s).sin();
                        let c = holo::mix(a, b, seed);
                        out.fill(&[at(x, y), at(x + 0.3, y), at(x + 0.3, y + 0.103), at(x, y + 0.103)], ink(c, sun * (0.42 + seed)));
                    }
                }
                for x in [-1.0f32, 0.0, 1.0] {
                    out.stroke(&[at(x, 0.0), at(x, 1.0)], false, 8.0 * u, ink(dark, 0.97));
                }
                let arch = std::array::from_fn::<_, 25, _>(|i| at(i as f32 / 12.0 - 1.0, 0.0));
                out.stroke(&arch, false, 11.0 * u, ink(dark, 0.95));
                out.stroke(&arch, false, 2.4 * u, ink(a, 0.8));
            }
        }
        Stairs | Seats => {
            for row in 0..8 {
                let z = row as f32 / 8.0;
                let y = 0.38 + z * z * 0.62;
                if set == Stairs {
                    let r = 0.17 + 0.79 * z * z;
                    out.fill(&[p(-r, y), p(r, y), p(r, 1.0), p(-r, 1.0)], ink(dark, 0.87));
                    filament(out, &[p(-r, y), p(r, y)], u, ink(a, 0.52 + 0.36 * (t * 0.57 + 6.0 * z).cos()));
                    for s in [-r, r] { light(out, p(s, y), 4.0 * u, ink(b, 0.98)); }
                } else {
                    let at = |x: f32| p(x, y - x.powi(4) * 0.65);
                    let line = std::array::from_fn::<_, 41, _>(|i| at(i as f32 / 20.0 - 1.0));
                    out.stroke(&line, false, (12.0 + 26.0 * z) * u, ink(dark, 0.96));
                    out.stroke(&line, false, 2.0 * u, ink(b, 0.38));
                    for j in 0..32 {
                        let x = j as f32 / 16.0 - 0.97;
                        if x.abs() < 0.45 && row < 5 { continue; }
                        let c = ink(a, 0.52 + 0.39 * (t * 0.56 + rnd(j + 32 * row, 70) * TAU).cos());
                        out.fill(&haze_ring(at(x), (2.1 + 4.0 * z) * u), c);
                    }
                }
            }
        }
        Curtains => {
            for (s, c) in [(-1.0, a), (1.0, b)] {
                // The folds bunch together at the tie and catch the edge of a stage light.
                let cloth = |x: f32, y: f32| {
                    let open = 0.34 + 0.14 * (0.25 * t + s).sin();
                    p(s * (1.0 - x * (0.085 + open * (y - 0.68).powi(2) * 1.64)), 2.0 * y - 1.0)
                };
                out.net(49, 18, &|x, y| {
                    let fold = (x * 36.0 + (3.0 * y + t * 0.3).sin()).cos();
                    (cloth(x, y), ink(holo::mix(dark, c, 0.08 + 0.38 * (0.5 + 0.5 * fold).powi(2)), 1.0))
                });
                let hem = std::array::from_fn::<_, 33, _>(|j| cloth(1.0, j as f32 / 32.0));
                out.stroke(&hem, false, 3.2 * u, ink(b, 0.8));
                out.stroke(&[cloth(0.0, 0.69), cloth(1.0, 0.67)], false, 10.0 * u, ink(b, 0.85));
            }
        }
        Piano => {
            // Seven white keys to five black. Each word leaves a short pool of colour
            // on its key. Looking back by time gives the same decay after a seek.
            let n = if half.x > half.y { 28 } else { 14 };
            let end = cx.score.words.partition_point(|word| word.from <= t);
            let mut keys = [0.0f32; 28];
            for j in (0..end).rev().take(12) {
                let dt = t - cx.score.words[j].from;
                if dt > 1.8 { break; }
                let k = (rnd(j, 26) * n as f32) as usize % n;
                keys[k] = keys[k].max(smooth(dt / 0.16) * smooth(1.0 - dt / 1.8));
            }
            let at = |x: f32, y| p((2.0 * x / n as f32 - 1.0) * (1.0 + 0.14 * y), 0.75 + 0.27 * y);
            for (k, &held) in keys[..n].iter().enumerate() {
                let x = k as f32;
                out.net(2, 4, &|v, y| {
                    let c = holo::mix(holo::mix(dark, a, 0.23 + 0.53 * y), b, held);
                    (at(x + 0.05 + 0.90 * v, y), ink(c, 0.94))
                });
            }
            for k in 1..n {
                if matches!(k % 7, 0 | 3) { continue; }
                let x = k as f32;
                let key = [at(x - 0.32, 0.0), at(x + 0.32, 0.0), at(x + 0.32, 0.61), at(x - 0.32, 0.61)];
                out.fill(&key, ink(dark, 1.0));
                out.stroke(&key[2..], false, 3.0 * u, ink(b, 0.6));
            }
        }
        Speakers => {
            let r = unit * 0.22;
            for s in [-1.0, 1.0] {
                for y in [-0.29, 0.29] {
                    let centre = p(0.842 * s, y);
                    let frame = rounded(centre, Vec2::splat(2.32 * r), 0.12 * r);
                    out.fill(&frame, ink(dark, 0.92));
                    out.stroke(&frame, true, 2.0 * u, ink(b, 0.7));
                    out.net(41, 9, &|x, y| {
                        let d = Vec2::angled(TAU * x);
                        let edge = [0.4, 0.2, 0.65, 0.0, 0.08, 0.2, 0.29, 0.04, 0.57][(y * 8.0).round() as usize];
                        let lamp = 0.59 + 0.4 * (TAU * x + 0.33 * t).sin();
                        (centre + d * y * r, ink(holo::mix(dark, if d.x * s > 0.0 { b } else { a }, edge * lamp), 1.0))
                    });
                }
            }
        }
        Strings | Footlights => {
            for row in 0..2 {
                let at = |x: f32| {
                    let y = if set == Footlights { 0.82 + 0.12 * x * x } else { -0.96 + 0.23 * (PI * (x + 0.16)).sin().abs() };
                    p(x, y + row as f32 * 0.09)
                };
                let wire = std::array::from_fn::<_, 65, _>(|i| at(i as f32 / 32.0 - 1.0));
                out.stroke(&wire, false, 3.0 * u, ink(dark, 0.85));
                for i in 0..18 {
                    let x = (i as f32 - 8.5) / 9.0;
                    let c = ink(if (i + row) % 3 == 0 { b } else { a }, 0.72 + 0.27 * (t * 0.65 + x * 5.0).cos());
                    light(out, at(x), (if set == Footlights { 9.0 } else { 5.0 }) * u, c);
                }
            }
        }
        Record => {
            let c = p(-0.985, 0.53);
            let r = unit * 0.77;
            out.fill(&circle(c, r), ink(dark, 0.96));
            out.net(65, 17, &|x, y| {
                let angle = x * TAU;
                let shine = ((angle + 0.18 * t) * 2.0).cos().powi(12);
                let groove = if (y * 16.0).round() as i32 % 2 == 0 { 0.035 } else { 0.17 };
                (c + Vec2::angled(angle) * r * (0.34 + 0.65 * y), ink(holo::mix(dark, a, groove + shine * 0.4), 1.0))
            });
            out.fill(&circle(c, r * 0.32), ink(b, 0.96));
            out.fill(&circle(c, r * 0.05), ink(dark, 1.0));
            let angle = t * 0.25;
            out.fill(&circle(c + Vec2::angled(angle) * r * 0.2, r * 0.044), ink(a, 0.92));
        }
        Wheel => {
            // The cabins stay upright as the wheel turns.
            let c = p(0.68, 0.34);
            let r = unit * 0.56;
            for s in [-1.0, 1.0] {
                out.stroke(&[c, c + vec2(s * r * 0.54, half.y * u * 0.72)], false, 9.0 * u, ink(a, 0.75));
            }
            for k in [0.24, 0.9, 1.0] { out.stroke(&ellipse(c, Vec2::splat(r * k), 64), true, 3.4 * u, ink(a, 0.84)); }
            for i in 0..16 {
                let d = Vec2::angled(i as f32 * TAU / 16.0 + t * 0.085);
                let tip = c + d * r;
                out.stroke(&[c, tip], false, 2.2 * u, ink(b, 0.78));
                light(out, tip, 4.0 * u, ink(a, 1.0));
                let car = rounded(tip + vec2(0.0, 0.09 * r), vec2(0.14, 0.13) * r, 0.04 * r);
                out.fill(&car, ink(dark, 0.9));
                out.stroke(&car, true, 2.8 * u, ink(b, 0.95));
            }
        }
        Film => {
            for s in [-1.0, 1.0] {
                let rail = 0.951 * s;
                cx.out.stroke(&[p(rail, -1.0), p(rail, 1.0)], false, half.x * 0.098 * u, ink(dark, 0.86));
                for j in -4..15 {
                    let y = (j as f32 + (t * 0.41).rem_euclid(4.0)) / 7.0 - 1.0;
                    let hole = rounded(p(rail, y), vec2(0.048, 0.067) * unit, 4.0 * u);
                    cx.out.fill(&hole, ink(a, 0.32 + 0.17 * (4.0 * y + t * 0.27).sin()));
                    if j % 4 == 0 {
                        cx.out.stroke(&[p(0.903 * s, y), p(0.84 * s, y)], false, 2.0 * u, ink(b, 0.62));
                    }
                }
            }
        }
        Paper => {
            for s in [-1.0, 1.0] {
                let tear = |x: f32| 0.86 + s * 0.08 * x + 0.083 * rnd(((x + 1.0) * 55.0).round() as usize, 37);
                for (offset, c) in [(-0.027, a), (0.0, b)] {
                    cx.out.net(111, 2, &|x, y| {
                        let x = 2.0 * x - 1.0;
                        (p(x, s * mix(tear(x) + offset, 1.02, y)), ink(c, 0.88))
                    });
                }
                for k in 0..16 {
                    let x = k as f32 * 0.121 - 0.93;
                    cx.out.stroke(&[p(x, s * 0.97), p(x + 0.053, s * 0.97)], false, 2.0 * u, ink(a, 0.8));
                }
            }
        }
        Ink => {
            let done = (t / cx.score.phrases.last().map_or(180.0, |p| p.until.max(1.0))).clamp(0.0, 1.0);
            for i in 0..72 {
                let x = i as f32 / 36.0 - 0.986;
                let depth = (0.19 + 0.67 * x.abs().powi(3)) * (0.25 + 0.75 * rnd(i, 3));
                let y = -1.0 + depth * (0.44 + 0.56 * smooth(done * 1.7 - 0.69 * rnd(i, 93)));
                let w = 3.0 + 28.0 * rnd(i, 74);
                let body = [p(x, -1.04), p(x, y)];
                cx.out.stroke(&body, false, w * u, ink(a, 0.82));
                cx.out.fill(&haze_ring(body[1], w * u * 0.5), ink(a, 0.82));
                cx.out.stroke(&[p(x, y - 0.045), p(x, y)], false, 2.1 * u, ink(b, 0.71));
            }
        }
        Glass => {
            cx.out.net(2, 4, &|x, y| (p(2.0 * x - 1.0, 0.81 + 0.19 * y), ink(holo::mix(a, dark, y.sqrt()), 0.69)));
            for (x, height, width, level) in [(-0.86, 0.56, 0.092, 0.27), (-0.64, 0.31, 0.105, 0.52), (0.77, 0.41, 0.125, 0.43)] {
                let centre = p(x, 0.84);
                let base = |v: f32| centre - vec2(0.0, v * height * unit);
                let radius = |v| vec2(width * (0.82 + 0.18 * v), 0.025) * unit;
                for (v, c) in [(0.0, b), (level, a), (1.0, b)] {
                    cx.out.stroke(&ellipse(base(v), radius(v), 24), true, 2.4 * u, ink(c, 0.89));
                }
                cx.out.net(17, 7, &|x, y| {
                    let glint = (x * 9.0 + 0.1 * (t * 0.51).sin()).cos().powi(16);
                    let c = if y <= level { a } else { b };
                    (base(y) + vec2((2.0 * x - 1.0) * radius(y).x, 0.0), ink(c, (if y <= level { 0.67 } else { 0.08 }) + 0.3 * glint))
                });
            }
        }
        Facets => {
            for (s, c) in [(-1.0, a), (1.0, b)] {
                let at = |i: usize, k: usize| {
                    let x = 1.06 - k as f32 * 0.162 + 0.094 * rnd(i + k * 11, 76);
                    p(x * s, -1.32 + i as f32 * 0.32 + 0.21 * rnd(i + k * 43, 9))
                };
                for i in 0..8 {
                    for j in 0..3 {
                        let points = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)];
                        for k in 0..2 {
                            let gloss = (t * 0.25 + 4.0 * rnd(i + j * 31 + 87 * k, 87)).sin().powi(8);
                            let f = (3 - j) as f32 / 3.0;
                            cx.out.fill(&points[k..k + 3], ink(c, f * (0.11 + 0.54 * gloss)));
                            cx.out.stroke(&points[k..k + 3], true, u * 1.9, ink(c, f * 0.47));
                        }
                    }
                }
            }
        }
        Tiles | Blinds => {
            for s in [-1.0, 1.0] {
                for i in 0..12 {
                    let y = i as f32 / 6.0 - 1.0;
                    let tilt = (0.24 * t + y * 1.25).sin();
                    if set == Blinds {
                        cx.out.net(5, 2, &|x, v| {
                            let pt = p(s * (1.0 - x * 0.6), y - 0.24 * x + v * (0.084 + tilt * 0.054));
                            (pt, ink(holo::mix(a, b, v), 0.55 * (1.0 - x).powi(2)))
                        });
                    } else {
                        for j in 0..4 {
                            let x = 0.98 - j as f32 * 0.089;
                            let c = if rnd(i + j * 12, 41) < 0.5 { a } else { b };
                            let f = (t * 0.46 + 2.3 * tilt + 2.0 * rnd(j + i * 4, 97)).sin().powi(4);
                            cx.out.fill(&[p(s * x, y), p(s * (x - 0.078), y), p(s * (x - 0.078), y + 0.146), p(s * x, y + 0.146)], ink(c, (0.12 + f * 0.58) * (1.0 - j as f32 * 0.22)));
                        }
                    }
                }
            }
        }
        Neon | Pulse => {
            for s in [-1.0, 1.0] {
                let curve = std::array::from_fn::<_, 161, _>(|i| {
                    let x = i as f32 / 80.0 - 1.0;
                    if set == Pulse {
                        let q = (x * 1.6 - t * 0.068).rem_euclid(1.0);
                        let peak = |centre: f32, w: f32| (1.0 - (q - centre).abs() / w).max(0.0);
                        let y = 0.075 * peak(0.24, 0.07) - 0.065 * peak(0.4, 0.03) + 0.29 * peak(0.45, 0.048) - 0.12 * peak(0.515, 0.036) + 0.1 * peak(0.69, 0.09);
                        p(x, 0.73 - y + s * 0.013)
                    } else {
                        let q = 3.7 * PI * x + t * 0.28;
                        p(1.14 * x + 0.17 * q.cos(), s * (0.73 + 0.16 * q.sin()))
                    }
                });
                filament(&mut cx.out, &curve, u, ink(if s < 0.0 { a } else { b }, if s < 0.0 { 0.96 } else { 0.63 }));
            }
        }
        Peaks => {
            for row in 0..10 {
                let z = row as f32 * 0.1;
                let at = |x: f32, z: f32| {
                    let rise = (x.abs() - 0.22).max(0.0);
                    let y = 0.34 + 0.57 * z - rise * (0.79 + 0.33 * (x * 19.0 - z * 4.0 + t * 0.2).sin() + 0.25 * (x * 41.0 + z * 4.0).cos());
                    p(x, y)
                };
                let line = std::array::from_fn::<_, 41, _>(|i| at(i as f32 / 20.0 - 1.0, z));
                cx.out.stroke(&line, false, 1.9 * u, ink(holo::mix(a, b, z), 0.79 - 0.53 * z));
                for (i, start) in line.iter().enumerate() {
                    cx.out.stroke(&[*start, at(i as f32 / 20.0 - 1.0, z + 0.1)], false, u, ink(b, 0.42));
                }
            }
        }
        Confetti | Stars => {
            for i in 0..48 {
                let v = (rnd(i, 19) + t * (0.023 + 0.032 * rnd(i, 24))).fract();
                let x = if i % 2 == 0 { -1.0 } else { 1.0 } * (0.58 + 0.42 * rnd(i, 3));
                let c = ink(if i % 3 == 0 { a } else { b }, 0.94 * (PI * v).sin());
                if set == Stars {
                    let tip = p(x + 0.18 * v, -0.96 + 0.39 * rnd(i, 15) + 0.15 * v);
                    cx.out.stroke(&[tip, tip - vec2(72.0, 34.0) * u * v], false, 1.6 * u, ink(c, 0.53));
                    cx.out.fill(&sparkle(tip, unit * 0.025 * v), c);
                } else {
                    let at = p(x + 0.12 * (TAU * v).sin(), v * 2.0 - 1.0);
                    let edge = Vec2::angled(13.0 * v + i as f32) * unit * 0.027;
                    let side = edge.rot90() * (0.52 * (v * 19.0).cos());
                    cx.out.fill(&[at - edge - side, at + edge - side, at + edge + side, at - edge + side], c);
                }
            }
        }
        Spotlights => {
            for (s, c) in [(-1.0, a), (1.0, b)] {
                let from = vec2(0.78 * s, 0.77) * half;
                for i in 0..4 {
                    let angle = -FRAC_PI_2 - s * (i as f32 * 0.23 + 0.22 * (t * 0.31).sin());
                    beam(cx, from, Vec2::angled(angle), half.y * 2.35, 0.11, c, 0.49 * alpha);
                }
                light(&mut cx.out, mid + from * u, 14.0 * u, ink(c, 0.9));
            }
        }
    }
    // Let the light fall away near the reading area. No pulse as a line appears.
    let extent = half * u;
    cx.out.dim(mark, &|pos| {
        let d = ((pos - mid) / extent).abs();
        0.29 + 0.71 * smooth((d.max_elem() - 0.43) / 0.42)
    });
}
