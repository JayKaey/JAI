//! What the words of the party lyrics do that name the sky or what lives under it: the sun comes up
//! behind its word, the moon fills, a globe turns, the wind carries leaves past (`party_styles::Act`;
//! `gui_party_acts` has the others, and the pen all of them are drawn with).

use super::super::super::draw::{circle, haze_ring, mix, rnd, smooth, sparkle, spring};
use super::super::super::type_::Text;
use super::beings::burst;
use super::{puff, round, Doing, Pen, WHITE};
use crate::holo;
use crate::party_styles::Act;
use eframe::egui::{emath::Rot2, vec2, Color32, Pos2, Vec2};
use std::f32::consts::{PI, TAU};

const CLOUD: &str = "M -58 24 C -86 24 -88 -8 -64 -10 C -68 -36 -38 -46 -26 -28 C -16 -56 24 -54 28 -24 C 46 -38 68 -22 58 -6 C 86 -6 82 24 56 24";
const LEAF: &str = "M -30 2 C -16 -16 10 -18 32 0 C 10 16 -16 18 -30 2";
const BUTTERFLY: &str = "M 2 -2 C 10 -36 46 -58 64 -46 C 72 -26 54 0 28 4 C 48 8 50 32 36 42 C 18 46 4 24 2 8";
const BUTTERFLY_SPOTS: &str = "M 16 -12 C 24 -30 40 -42 54 -40 C 56 -28 42 -12 16 -12 M 14 10 C 26 12 38 22 33 32 C 24 34 16 22 14 10";

/// Where there is land, from the north to the south and from the west to the east, 7.5 degrees a bit.
const LAND: [u64; 24] = [
    0, 0x000f_fc00_0000, 0x00c8_7000_3ff0, 0x3ff0_003f_ffff, 0x03f3_000f_ffc0, 0x00fc_00ff_ffc0, 0x00fc_033f_ff00, 0x00fc_03cf_ff20,
    0x0030_03ff_ff00, 0x0000_03ff_3c00, 0x0000_03fc_0000, 0x0003_003c_0660, 0x0003_c03c_0360, 0x0003_f03c_0000, 0x0003_c038_00f0, 0x0003_c030_03f0,
    0x0003_0000_0030, 0x0003_0000_0000, 0, 0, 0, 0x0003_03ff_fffc, 0xffff_ffff_ffff, 0xffff_ffff_ffff,
];

/// The colours of the rainbow, red outermost.
const RAINBOW: [[u8; 3]; 6] = [[96, 84, 255], [40, 170, 255], [60, 214, 110], [255, 224, 50], [255, 146, 30], [255, 56, 70]];

impl Doing {
    /// The colour a point `x` across a word of the rainbow has at this moment.
    pub(super) fn hue(&self, x: f32) -> Color32 {
        let at = (x * 0.9 - self.t * 2.4).rem_euclid(RAINBOW.len() as f32);
        let one = |i: usize| { let [r, g, b] = RAINBOW[i % RAINBOW.len()]; Color32::from_rgb(r, g, b) };
        holo::mix(one(at as usize), one(at as usize + 1), smooth(at.fract()))
    }

    /// What is about such a word: behind it, or before it.
    pub(super) fn nature(&self, pen: &mut Pen, word: &Text, behind: bool) {
        let Some(act) = self.act else { return };
        let (e, s, t, j, half) = (self.on, self.s, self.t, self.j, self.wide / 2.0);
        let c = Color32::from_rgb;
        let (k, pop) = (self.size(), spring(s, 0.34, 0.6) * e);
        let dir = if j % 2 == 0 { 1.0f32 } else { -1.0 };
        let many = |each: f32| ((self.wide / each) as usize).clamp(3, 26);
        let across = |i: usize, n: usize| (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        let pale = |a: Color32| if self.paper { holo::mix(a, c(84, 98, 130), 0.5) } else { a };
        // (What stands behind a word is gone where its letters are, so that they read.)
        let sink = |y: f32| 1.0 - smooth((y + 0.5) / 0.5);
        let stars = |pen: &mut Pen, n: usize, strong: f32| for i in 0..n {
            let at = vec2((rnd(i * 3 + j, 211) * 2.0 - 1.0) * (half + 0.5), (rnd(i * 5 + j, 212) * 2.0 - 1.0) * 1.05);
            let twinkle = 0.5 + 0.5 * (t * (3.0 + 4.0 * rnd(i, 213)) + i as f32 * 2.0).sin();
            pen.shape(&sparkle(at.to_pos2(), (0.05 + 0.1 * rnd(i, 214)) * (0.5 + 0.5 * twinkle)), if i % 4 == 0 { c(255, 226, 150) } else { WHITE }, strong * (0.35 + 0.65 * twinkle) * e);
        };
        match (act, behind) {
            (Act::Sun, true) => {
                // (The word is its horizon: it comes up behind it.)
                let r = (half * 0.62).clamp(0.5, 0.9);
                let mid = vec2(0.0, mix(0.75, -0.34, smooth(s / 0.45)));
                let shown = smooth(s / 0.2) * e;
                pen.haze(mid.to_pos2(), r * 0.85, r * 2.3, c(255, 130, 20), 0.36 * shown);
                for i in 0..20 {
                    let way = Vec2::angled(i as f32 * TAU / 20.0 + t * 0.4);
                    let (near, far) = (mid + way * r * 1.12, mid + way * r * (1.36 + 0.2 * (i % 2) as f32 + 0.07 * (t * 4.0 + i as f32 * 1.7).sin()));
                    let side = way.rot90() * 0.07 * r;
                    pen.shape(&[near + side, far, near - side].map(Vec2::to_pos2), c(255, 190, 60), sink(near.y.max(far.y)) * shown);
                }
                let dome: Vec<Vec2> = (0..=48).map(|i| mid + Vec2::angled(-PI + PI * i as f32 / 48.0) * r).collect();
                let down = |to: f32| dome.iter().map(|v| vec2(v.x, v.y.max(to))).collect::<Vec<_>>();
                pen.sheet(&dome, |v| vec2(v.x, v.y.max(-0.3)), |_, foot| holo::a(if foot { c(255, 150, 40) } else { c(255, 232, 120) }, shown));
                pen.sheet(&down(-0.3), |v| vec2(v.x, v.y.max(0.2)), |_, foot| holo::a(c(255, 150, 40), if foot { 0.0 } else { shown }));
                pen.line(&dome.iter().copied().filter(|v| v.y < -0.3).collect::<Vec<_>>(), 0.02, c(255, 248, 200), shown);
            }
            (Act::Moon, true) => {
                // (It fills from a thin crescent, and has its seas.)
                let r = (half * 0.6).clamp(0.5, 0.82);
                let mid = vec2(dir * half * 0.3, -0.62 - 0.12 * r);
                let turn = 1.0 - 2.0 * smooth(s / 0.75);
                pen.haze(mid.to_pos2(), r * 0.9, r * 2.0, c(150, 184, 255), 0.3 * e);
                stars(pen, many(0.3), 0.9);
                let limb: Vec<Vec2> = (0..=48).map(|i| mid + Vec2::angled(-PI / 2.0 + PI * i as f32 / 48.0) * r * vec2(dir, 1.0)).collect();
                let light = |y: f32| holo::a(holo::mix(c(255, 255, 250), c(190, 204, 240), (y - mid.y) / r * 0.5 + 0.5), sink(y) * e);
                let shadow = |v: Vec2| vec2(mid.x + (v.x - mid.x) * turn, v.y);
                pen.sheet(&limb, shadow, |v, _| light(v.y));
                if self.paper {
                    for line in [limb.clone(), limb.iter().map(|v| shadow(*v)).collect()] {
                        pen.line(&line.into_iter().filter(|v| v.y < -0.3).collect::<Vec<_>>(), 0.014, c(104, 118, 150), e);
                    }
                }
                for (x, y, size) in [(0.36, -0.42, 0.2), (0.02, -0.56, 0.11), (-0.4, -0.3, 0.24), (0.55, 0.04, 0.13), (0.06, -0.06, 0.28), (-0.62, 0.1, 0.12), (-0.12, 0.42, 0.16)] {
                    if x > turn * (1.0f32 - y * y).sqrt() + size * 0.6 {
                        let at = mid + vec2(x * dir, y) * r;
                        pen.shape(&circle(at.to_pos2(), size * r), c(170, 184, 222), 0.55 * sink(at.y + size * r) * e);
                    }
                }
            }
            (Act::Star, true) => {
                stars(pen, many(0.13), 1.0);
                let star: Vec<Vec2> = burst(vec2(0.0, -0.1), 1.1 * k * pop, 0.46, 5, -PI / 2.0 + 0.16 * (t * 1.4).sin()).iter().map(|p| p.to_vec2()).collect();
                pen.ring(&star, 0.16 * k, c(255, 196, 60), 0.2 * e);
                pen.ring(&star, 0.045 * k, c(255, 216, 96), 0.95 * e);
                // (One falls across the sky, and another a little later.)
                let q = (s % 1.5) / 0.5;
                if q < 1.5 {
                    let at = |q: f32| vec2(dir * mix(half + 0.8, -half - 0.6, q), mix(-1.1, -0.1, q));
                    let (head, way) = (at(q), (at(1.0) - at(0.0)).normalized());
                    for (wide, long, colour) in [(0.1, 1.5, c(120, 170, 255)), (0.05, 1.1, c(255, 250, 226))] {
                        pen.shape(&[head + way.rot90() * wide, head - way * long, head - way.rot90() * wide, head + way * wide].map(Vec2::to_pos2), colour, 0.8 * (1.0 - smooth((q - 1.1) / 0.4)) * e);
                    }
                    pen.shape(&sparkle(head.to_pos2(), 0.3), WHITE, (1.0 - smooth((q - 1.1) / 0.4)) * e);
                }
            }
            (Act::Star | Act::Moon, false) => for i in 0..many(0.45) {
                let (n, p) = ((t * 0.9 + rnd(i, 215)) as usize, round(t * 0.9, i, 215));
                let at = vec2((rnd(i * 5 + n + j, 216) * 2.0 - 1.0) * half, (rnd(i * 3 + n * 7 + j, 217) - 0.5) * 0.8);
                pen.shape(&sparkle(at.to_pos2(), 0.2 * (PI * p).sin().powi(2)), WHITE, e);
            },
            (Act::Space, _) => {
                // (A planet with its ring, and a moon that goes round the word.)
                let (orbit, a) = (vec2(half + 0.42, 0.62), t * 1.5 + j as f32);
                if (a.sin() > 0.0) != behind {
                    let at = vec2(a.cos() * orbit.x, a.sin() * orbit.y);
                    pen.haze(at.to_pos2(), 0.06, 0.26, c(150, 170, 255), 0.4 * e);
                    pen.shape(&circle(at.to_pos2(), 0.1 * (1.0 + 0.25 * a.sin())), c(226, 232, 255), e);
                }
                if !behind {
                    return;
                }
                stars(pen, many(0.2), 0.9);
                pen.ring(&circle(Pos2::ZERO, 1.0).iter().map(|p| p.to_vec2() * orbit).collect::<Vec<_>>(), 0.012, self.other, 0.5 * e);
                let (mid, r) = (vec2(-dir * (half * 0.5), -0.6), 0.5 * k * pop);
                let ring = |from: f32| -> Vec<Vec2> { (0..=30).map(|i| { let a = from + PI * i as f32 / 30.0; mid + Rot2::from_angle(-0.35 * dir) * vec2(a.cos() * 1.95, a.sin() * 0.5) * r }).collect() };
                let rings = |pen: &mut Pen, from: f32| for (wide, colour) in [(0.17, c(214, 160, 255)), (0.05, c(255, 236, 210))] {
                    pen.line(&ring(from), wide * r / 0.5, pale(colour), 0.85 * e);
                };
                rings(pen, PI);
                let top: Vec<Vec2> = (0..=40).map(|i| mid + Vec2::angled(-PI + PI * i as f32 / 40.0) * r).collect();
                pen.sheet(&top, |v| vec2(v.x, 2.0 * mid.y - v.y), |v, foot| holo::a(holo::mix(if foot { c(150, 40, 110) } else { c(255, 206, 120) }, c(40, 14, 70), smooth((v.x - mid.x) / r * 0.5 * dir + 0.2) * 0.75), e));
                rings(pen, 0.0);
            }
            (Act::World, true) => {
                // (A globe of dots that turns behind it, as his own does on the big screen.)
                let r = (half * 0.66).clamp(0.75, 1.1) * pop;
                let (sin, cos) = 0.36f32.sin_cos();
                let on = |lat: f32, lon: f32| { let (x, y, z) = (lat.cos() * lon.sin(), -lat.sin(), lat.cos() * lon.cos()); (vec2(x, y * cos + z * sin) * r, z * cos - y * sin) };
                pen.haze(Pos2::ZERO, r * 0.5, r * 1.35, c(40, 130, 255), 0.3 * e);
                pen.ring(&circle(Pos2::ZERO, r).iter().map(|p| p.to_vec2()).collect::<Vec<_>>(), 0.022, pale(c(150, 206, 255)), 0.9 * e);
                let spin = t * 0.9;
                for line in (0..6).map(|m| (0..=48).map(|i| on(i as f32 * TAU / 48.0, spin + m as f32 * PI / 6.0)).collect::<Vec<_>>()).chain((-2..=2).map(|p| (0..=48).map(|i| on(p as f32 * 0.52, i as f32 * TAU / 48.0)).collect())) {
                    for part in line.chunk_by(|a, b| (a.1 > 0.0) == (b.1 > 0.0)) {
                        pen.line(&part.iter().map(|p| p.0).collect::<Vec<_>>(), 0.01, pale(c(120, 180, 255)), if part[0].1 > 0.0 { 0.4 } else { 0.12 } * e);
                    }
                }
                for (row, bits) in LAND.iter().enumerate() {
                    let lat = (86.25 - row as f32 * 7.5).to_radians();
                    for col in (0..48).filter(|col| bits >> (47 - col) & 1 == 1) {
                        // (As many to a ring as its length has room for.)
                        let (at, near) = on(lat, (col as f32 * 7.5 - 176.25).to_radians() + spin);
                        if near > 0.0 && (lat.cos() > 0.4 || col % 3 == 0) {
                            pen.shape(&haze_ring(at.to_pos2(), 0.042 * r * (0.5 + 0.5 * near)), pale(c(110, 255, 190)), (0.25 + 0.6 * near) * e);
                        }
                    }
                }
            }
            (Act::Cloud, _) => for i in (0..5).filter(|i| (*i < 3) == behind) {
                let far = [1.25, 0.9, 1.05, 0.72, 0.56][i] * k;
                let at = vec2([-0.62, 0.66, 0.05, -0.7, 0.72][i] * half + 0.24 * (t * 0.5 + i as f32 * 1.9).sin(), [-0.34, -0.42, -0.62, 0.5, 0.46][i] + 0.04 * (t * 1.1 + i as f32).sin());
                let grown = spring(s - 0.04 * i as f32, 0.45, 0.65) * e;
                pen.picture(CLOUD, at, far * grown, (if i % 2 == 0 { 1.0 } else { -1.0 }, 0.0), [WHITE, c(150, 176, 222)], if behind { 0.62 } else { 0.92 } * e);
            },
            (Act::Wind, _) => {
                // (Gusts that run past and curl, and the leaves they carry.)
                for i in (0..5).filter(|i| (i % 2 == 0) == behind) {
                    let (p, y) = (round(t * 0.7, i, 218) * 1.9, [-0.62, -0.2, 0.5, 0.2, -0.85][i]);
                    let run = half * (0.9 + 0.5 * rnd(i, 219)) + 1.2;
                    let at = |u: f32| {
                        let end = vec2(-half - 0.6 + run, y);
                        if u < 1.0 {
                            return vec2(-half - 0.6 + run * u, y + 0.05 * (u * 8.0 + i as f32).sin() * (1.0 - u));
                        }
                        let (a, r) = ((u - 1.0) * 9.0, 0.2 * (1.0 - (u - 1.0) * 0.8));
                        end + vec2(0.0, -0.2) + vec2(a.sin(), a.cos()) * r
                    };
                    let line: Vec<Vec2> = (0..=44).map(|q| p - 0.75 * (1.0 - q as f32 / 44.0)).filter(|u| (0.0..1.75).contains(u)).map(at).collect();
                    pen.line(&line, 0.034, pale(c(222, 236, 250)), 0.75 * e);
                }
                for i in (0..many(0.34)).filter(|i| (i % 2 == 0) == behind) {
                    let p = round(t * (0.75 + 0.3 * rnd(i, 220)), i, 221);
                    let at = vec2(mix(-half - 0.7, half + 0.7, p), (rnd(i + j, 222) - 0.5) * 1.7 + 0.16 * (t * 4.0 + i as f32 * 2.0).sin());
                    let colours = [[c(255, 190, 60), c(230, 110, 20)], [c(190, 226, 80), c(90, 160, 40)], [c(255, 120, 60), c(196, 50, 30)]][i % 3];
                    pen.picture(LEAF, at, 0.3, ((t * 2.0 + i as f32).cos(), t * 1.5 + i as f32), colours, puff(p) * e);
                }
            }
            (Act::Rainbow, true) => {
                let come = smooth(s / 0.4);
                for (b, [red, green, blue]) in RAINBOW.into_iter().enumerate() {
                    let r = vec2(half + 0.12, 0.66) + Vec2::splat(0.085 * b as f32);
                    let arc: Vec<Vec2> = (0..=48).map(|i| vec2(0.0, 0.24) + Vec2::angled(PI + PI * come * i as f32 / 48.0) * r).collect();
                    pen.line(&arc, 0.09, c(red, green, blue), 0.9 * e);
                }
                for side in [-1.0f32, 1.0] {
                    let grown = spring(s - if side < 0.0 { 0.0 } else { 0.3 }, 0.4, 0.6) * e;
                    pen.picture(CLOUD, vec2(side * (half + 0.3), 0.3), 0.62 * grown, (side, 0.0), [WHITE, c(170, 192, 232)], e);
                }
            }
            (Act::Butterfly, _) => {
                let n = many(0.36).min(11);
                for i in (0..n).filter(|i| (i % 2 == 0) == behind) {
                    // (They sit among the letters, take off one by one and flutter about.)
                    let (age, f) = (smooth((s - 0.05 * i as f32) / 0.7), i as f32);
                    let at = vec2(across(i, n) * half * (1.0 + 0.16 * age) + 0.3 * age * (t * 1.6 + f * 2.4).sin(), -0.1 + age * (0.72 * (t * 1.1 + f * 2.1).sin() - 0.12));
                    let (size, turn) = ((0.42 + 0.3 * rnd(i, 223)) * k * smooth(s * 8.0), 0.4 * (t * 1.6 + f * 2.4).cos());
                    let flap = 0.18 + 0.82 * (t * (8.0 + 3.0 * rnd(i, 224)) + f).sin().abs();
                    let [top, foot, spot] = [[c(255, 190, 70), c(240, 90, 30), c(255, 240, 190)], [c(130, 206, 255), c(50, 90, 230), c(220, 244, 255)], [c(255, 160, 220), c(190, 60, 200), c(255, 226, 246)]][i % 3];
                    for side in [-1.0f32, 1.0] {
                        pen.picture(BUTTERFLY, at, size, (side * flap, turn), [top, foot], e);
                        pen.picture(BUTTERFLY_SPOTS, at, size, (side * flap, turn), [spot, spot], 0.75 * e);
                    }
                    let up = Rot2::from_angle(turn) * vec2(0.0, 0.2 * size);
                    pen.line(&[at - up, at + up * 1.2], 0.05 * size, pale(c(60, 34, 40)), e);
                }
            }
            (Act::Bloom, true) => {
                // (A vine runs along under it, leaf by leaf.)
                let (from, long) = (-half - 0.2, self.wide + 0.4);
                let at = |u: f32| vec2(from + long * u, 0.5 + 0.06 * (u * long * 4.0).sin());
                let come = smooth(s / 0.45);
                pen.line(&(0..=40).map(|i| at(come * i as f32 / 40.0)).collect::<Vec<_>>(), 0.04, c(70, 176, 70), e);
                let n = many(0.2);
                for i in 0..n {
                    let u = (i as f32 + 0.5) / n as f32;
                    let up = if i % 2 == 0 { 1.0f32 } else { -1.0 };
                    let turn = -0.7 * up;
                    let grown = 0.34 * smooth((come - u) / 0.12);
                    pen.picture(LEAF, at(u) + Rot2::from_angle(turn) * vec2(0.3 * grown, 0.0), grown, (1.0, turn), [c(150, 226, 90), c(50, 150, 60)], e);
                }
            }
            (Act::Bloom, false) => {
                let n = many(0.34);
                for i in 0..n {
                    let x = across(i, n) * half;
                    let y = if i % 2 == 0 { word.top(x - 0.08, x + 0.08) } else { 0.4 };
                    let size = (0.15 + 0.08 * rnd(i + j, 225)) * spring(s - 0.05 * i.min(9) as f32, 0.36, 0.55) * e;
                    let petals = 5 + i % 2;
                    let turn = 0.2 * (t * 1.4 + i as f32).sin() + i as f32;
                    let flower: Vec<Pos2> = (0..60).map(|q| { let a = q as f32 * TAU / 60.0; (vec2(x, y) + Vec2::angled(a + turn) * size * (0.5 + 0.5 * (a * petals as f32 / 2.0).cos().abs().sqrt())).to_pos2() }).collect();
                    pen.shape(&flower, [c(255, 90, 140), c(255, 250, 250), c(255, 196, 60), c(190, 120, 255)][(i + j) % 4], e);
                    pen.shape(&circle(Pos2::new(x, y), size * 0.3), if (i + j) % 4 == 2 { c(150, 70, 20) } else { c(255, 206, 60) }, e);
                }
                for i in 0..many(0.5) {
                    let p = round(t * 0.45, i, 226);
                    let at = vec2((rnd(i + j, 227) * 2.0 - 1.0) * (half + 0.2) + 0.15 * (t * 2.0 + i as f32).sin(), -0.7 + 1.7 * p);
                    pen.picture(LEAF, at, 0.2, ((t * 3.0 + i as f32).cos(), t * 1.5 + i as f32), [c(255, 190, 214), c(255, 110, 160)], 0.9 * puff(p) * e);
                }
            }
            _ => {}
        }
    }
}
