//! What the words of the party lyrics do that name a colour, a fortune or one of the seven sins,
//! and the man of the bats (`party_styles::Act`; `gui_party_acts` has the others and the pen). The
//! pictures are his own, each told as a path (`type_::drawn`).

use super::super::super::draw::{circle, haze_ring, mix, rnd, smooth, sparkle, spring};
use super::super::super::type_::Text;
use super::beings::{landing, oval};
use super::{puff, round, Doing, Pen, WHITE};
use crate::holo;
use crate::party_styles::Act;
use eframe::egui::{emath::Rot2, vec2, Color32, Pos2, Vec2};
use std::f32::consts::{PI, TAU};

const NIGHT_BAT: &str = "M 0 -60 L 8 -62 L 15 -90 L 25 -58 C 40 -52 66 -50 92 -56 C 104 -60 112 -68 116 -80 C 140 -72 160 -50 172 -20 C 158 -12 148 6 146 36 C 132 26 112 34 104 62 C 88 49 62 49 52 72 C 36 58 14 68 0 100 W";
const NOTE: &str = "M -33 -16 L 33 -16 L 33 16 L -33 16 L -33 -16";
const NOTE_LINE: &str = "M -28 -11 L 28 -11 L 28 11 L -28 11 L -28 -11 O 0 0 9 9";
const TOP_HAT: &str = "M 0 -66 C 12 -66 24 -64 32 -59 C 28 -40 27 -20 29 -2 C 18 4 8 5 0 5 W";
const TOP_HAT_BAND: &str = "M 0 -9 C 10 -9 20 -10 28 -13 L 29 -2 C 18 4 8 5 0 5 W";
const TOP_HAT_BRIM: &str = "M 0 5 C 10 5 20 4 29 -2 C 40 -2 52 -6 60 -12 C 58 6 34 18 0 18 W";
const LIP_HIGH: &str = "M 0 -8 C 8 -21 20 -25 32 -16 C 42 -9 50 -4 60 0 C 44 1 22 -4 0 1 W";
const LIP_LOW: &str = "M 0 5 C 20 1 40 3 57 4 C 46 23 22 32 0 32 W";
const FORK: &str = "M 0 -24 L 3 -24 L 4 -50 L 7 -50 L 8 -24 L 11 -24 L 12 -50 L 15 -50 L 15 -18 C 15 -5 10 1 4 4 L 5 46 C 5 53 2 54 0 54 W";
const KNIFE: &str = "M -4 50 L -3 4 L -6 4 C -7 -16 -5 -42 5 -53 C 9 -40 9 -14 7 4 L 4 4 L 5 50 C 3 55 -2 55 -4 50";
const JEALOUS_EYE: &str = "M -31 3 C -22 -5 -8 -15 10 -15 C 23 -14 31 -6 35 1 C 25 15 8 19 -6 17 C -18 15 -27 9 -31 3";
const JEALOUS_LID: &str = "M -36 5 C -26 -12 -8 -25 11 -24 C 27 -22 37 -10 41 3 C 27 -5 4 -7 -36 5";
const EYE_PATCH: &str = "M 4 -7 C 12 -13 24 -9 33 5 C 30 14 16 12 8 5 C 4 2 2 -3 4 -7";

/// How a word that names a colour lights up: whether it is as good as black, and whether white
/// paper swallows it.
fn black(colour: Color32) -> bool {
    holo::contrast(colour, Color32::BLACK) < 1.6
}

pub(super) fn faint_on_paper(act: Act) -> bool {
    matches!(act, Act::Colour(r, g, b) if holo::contrast(Color32::from_rgb(r, g, b), WHITE) < 2.6)
}

/// Where the bites are taken out of a word that is eaten (s after it is sung; in halves of its
/// width and ems from its middle).
pub(super) const BITES: [(f32, Vec2); 3] = [(0.14, vec2(0.98, -0.2)), (0.42, vec2(-0.52, 0.37)), (0.7, vec2(0.4, 0.37))];

/// Where somebody envious looks: to one side, and after a while to the other (-1 to 1).
pub(super) fn glance(t: f32) -> f32 {
    ((t * 1.9).sin() * 2.6).clamp(-1.0, 1.0)
}

/// A curve from the first of four points to the last, drawn out.
fn curve([a, b, c, d]: [Vec2; 4]) -> Vec<Vec2> {
    (0..=12).map(|k| { let (t, s) = (k as f32 / 12.0, 1.0 - k as f32 / 12.0); a * s * s * s + b * 3.0 * s * s * t + c * 3.0 * s * t * t + d * t * t * t }).collect()
}

impl Pen<'_> {
    /// A line as thick as a finger, round at both its ends.
    fn limb(&mut self, points: &[Vec2], width: f32, colour: Color32, strong: f32) {
        self.line(points, width, colour, strong);
        for end in [points[0], points[points.len() - 1]] {
            self.shape(&circle(end.to_pos2(), width / 2.0), colour, strong);
        }
    }
}

impl Doing {
    /// What is about such a word: behind it, or before it.
    pub(super) fn vice(&self, pen: &mut Pen, word: &Text, behind: bool) {
        let Some(act) = self.act else { return };
        let (e, s, t, j, half) = (self.on, self.s, self.t, self.j, self.wide / 2.0);
        let c = Color32::from_rgb;
        let (k, pop) = (self.size(), spring(s, 0.34, 0.6) * e);
        let dir = if j % 2 == 0 { 1.0f32 } else { -1.0 };
        let many = |each: f32| ((self.wide / each) as usize).clamp(3, 26);
        let across = |i: usize, n: usize| (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        const SIDES: [f32; 2] = [-1.0, 1.0];
        match (act, behind) {
            (Act::Colour(r, g, b), true) => {
                // (Its own light; what is black stands before a pale one, what paper swallows before a dark one.)
                let own = c(r, g, b);
                let light = if self.light > 0.0 && faint_on_paper(act) { c(52, 58, 84) } else if black(own) && !self.paper { c(222, 230, 255) } else { own };
                let beat = 0.9 + 0.1 * (t * 3.0).sin() + 0.1 * self.kick;
                pen.glow(word, 0.46, light, beat * e);
                pen.glow(word, 0.13, light, beat * e);
                if light != own {
                    (0..8).for_each(|i| pen.ghost(word, Vec2::angled(i as f32 * TAU / 8.0) * 0.022, holo::a(light, e)));
                }
            }
            (Act::Bat, true) => {
                // (The searchlight finds it: a bat as broad as its word, dark in the light.)
                let on = e * mix(0.3, 1.0, smooth(s / 0.16));
                let (gold, stretch) = (c(255, 222, 70), (half + 0.16) / 1.08);
                let reach = vec2(1.72 * stretch + 0.2, 1.14);
                let foot = vec2(-dir * (half * 0.6 + 0.6), 2.7);
                let chord: Vec<Vec2> = (0..=18).map(|i| vec2((i as f32 / 9.0 - 1.0) * reach.x * 0.97, 0.24)).collect();
                pen.sheet(&chord, |v| foot + vec2(v.x * 0.09, 0.0), |v, low| holo::a(gold, (1.0 - (v.x / reach.x).powi(2)).max(0.0) * if low { 0.6 } else { 0.2 } * on));
                pen.halo(vec2(0.0, 0.02), reach * 0.9, reach * 1.32, gold, 0.5 * on);
                pen.shape(&oval(vec2(0.0, 0.02), reach), gold, on);
                pen.halo(vec2(0.0, 0.02), reach * 0.2, reach * 0.96, c(255, 248, 190), 0.75 * on);
                let open = mix(0.62, 1.0, pop) * (1.0 + 0.012 * (t * 4.0).sin());
                pen.picture(NIGHT_BAT, Vec2::ZERO, 1.0, (stretch * open, 0.0), [c(30, 32, 48), c(6, 6, 12)], e);
            }
            (Act::Mogul, true) => for i in 0..many(0.3).min(11) {
                // (Notes sail down, turning over.)
                let p = round(t * (0.34 + 0.14 * rnd(i, 210)), i, 211);
                let swing = t * 1.7 + i as f32 * 2.0;
                let at = vec2((rnd(i + j, 212) * 2.0 - 1.0) * (half + 0.5) + 0.2 * swing.sin(), -1.25 + 2.5 * p);
                let way = ((t * (2.4 + 1.4 * rnd(i, 213)) + i as f32).cos(), 0.5 * swing.cos());
                let (size, strong) = (0.95 * k, puff(p * 0.8) * e);
                pen.picture(NOTE, at, size, way, [c(178, 232, 160), c(84, 168, 96)], strong);
                pen.frame(NOTE_LINE, at, size, way, 0.016, c(24, 92, 48), 0.9 * strong);
                if way.0.abs() > 0.35 {
                    pen.letter("$", at, 0.17 * size, way.1, c(24, 92, 48), strong);
                }
            },
            (Act::Mogul, false) => {
                // (It stands on bars of gold and wears a top hat.)
                let wide = self.wide + 0.36;
                let n = ((wide / 0.52) as usize).clamp(3, 16);
                for i in 0..n {
                    let up = spring(s - 0.025 * i as f32, 0.26, 0.75).clamp(0.0, 1.1);
                    let at = vec2((i as f32 + 0.5) * wide / n as f32 - wide / 2.0, 0.6 + 0.35 * (1.0 - up));
                    let on = |x: f32, y: f32| (at + vec2(x * wide / n as f32, y)).to_pos2();
                    let strong = up.min(1.0) * e;
                    pen.shape(&[on(-0.49, 0.13), on(-0.41, -0.07), on(0.41, -0.07), on(0.49, 0.13)], c(232, 158, 26), strong);
                    pen.shape(&[on(-0.41, -0.07), on(-0.36, -0.14), on(0.46, -0.14), on(0.41, -0.07)], c(255, 238, 156), strong);
                    pen.shape(&[on(-0.28, 0.07), on(-0.25, 0.0), on(0.25, 0.0), on(0.28, 0.07)], c(255, 204, 70), strong);
                }
                let x = dir * (half - 0.34 * k).max(0.0);
                let (at, size, way) = (vec2(x, word.top(x - 0.3 * k, x + 0.3 * k) - 0.09 + landing(s)), 0.92 * k, (1.0, 0.16 * dir));
                for (part, colours) in [(TOP_HAT, [c(104, 108, 140), c(30, 31, 46)]), (TOP_HAT_BAND, [c(255, 226, 110), c(220, 146, 20)]), (TOP_HAT_BRIM, [c(92, 96, 126), c(26, 27, 40)])] {
                    pen.picture(part, at, size, way, colours, e);
                }
                for i in 0..many(0.5) {
                    let p = round(t * 0.8, i, 214);
                    pen.shape(&sparkle(Pos2::new(across(i, many(0.5)) * half, 0.5 * (rnd(i + j, 215) - 0.5)), 0.2 * (PI * p).sin().powi(4)), if self.paper { c(255, 190, 40) } else { c(255, 252, 232) }, e);
                }
            }
            (Act::Pride, true) => {
                // (A peacock opens its fan: an eye at the end of every feather.)
                let open = spring(s, 0.5, 0.72) * e;
                for (n, far) in [(15, 1.0), (12, 0.74)] {
                    for i in 0..n {
                        let u = across(i, n);
                        let (root, a) = (vec2(u * half * 0.3, 0.34), -PI / 2.0 + u * 1.5 * open + 0.025 * (t * 2.4 + i as f32 * 0.9).sin());
                        let tip = root + vec2(a.cos() * (half + 0.8), a.sin() * 1.5) * far * mix(0.4, 1.0, open);
                        let way = (tip - root).normalized();
                        let plume: Vec<Pos2> = (0..=20).map(|q| { let q = q as f32 / 10.0; let (u, side) = if q < 1.0 { (q, 1.0) } else { (2.0 - q, -1.0) }; (root + (tip - root) * u * 1.04 + way.rot90() * side * 0.15 * k * (PI * u.powf(1.6)).sin().max(0.0)).to_pos2() }).collect();
                        pen.shape(&plume, c(12, 118, 88), 0.8 * e);
                        pen.line(&[root, tip], 0.016, c(206, 184, 80), 0.75 * e);
                        for (size, colour) in [(0.19, c(70, 200, 96)), (0.15, c(250, 200, 70)), (0.108, c(36, 214, 220)), (0.062, c(26, 28, 140))] {
                            let eye: Vec<Pos2> = (0..26).map(|q| { let v = Vec2::angled(q as f32 * TAU / 26.0) * size * k * far; (tip + way * v.x * 1.25 + way.rot90() * v.y).to_pos2() }).collect();
                            pen.shape(&eye, colour, e);
                        }
                    }
                }
            }
            (Act::Envy, true) => {
                // (It peers over its word, first at one neighbour, then at the other.)
                for side in SIDES {
                    let x = side * 0.46 * k;
                    let at = vec2(x, word.top(x - 0.28 * k, x + 0.28 * k) - mix(-0.3, 0.16, pop.min(1.1)) * k);
                    pen.haze(at.to_pos2(), 0.1, 0.55 * k, c(80, 255, 90), 0.3 * e);
                    pen.picture(JEALOUS_EYE, at, 1.15 * k, (-side, 0.0), [c(240, 255, 170), c(190, 232, 90)], e);
                    let look = at + vec2(0.13 * glance(t), 0.02) * k;
                    pen.shape(&circle(look.to_pos2(), 0.125 * k), c(16, 150, 60), e);
                    pen.shape(&oval(look, vec2(0.03, 0.115) * k), c(4, 24, 10), e);
                    pen.picture(JEALOUS_LID, at, 1.15 * k, (-side, -0.1 * side), [c(60, 176, 76), c(10, 84, 40)], e);
                }
            }
            (Act::Envy, false) => for i in 0..9 {
                let p = round(t * 0.2, i, 216);
                let at = vec2(dir * mix(-half - 0.4, half + 0.4, p), 0.42 + 0.07 * (t * 1.7 + i as f32).sin());
                pen.haze(at.to_pos2(), 0.04, 0.4, c(70, 232, 80), 0.36 * (PI * p).sin() * e);
            },
            (Act::Greed, true) => for i in 0..many(0.13) {
                // (Coins fly to it from all sides.)
                let p = round(t * (0.6 + 0.4 * rnd(i, 217)), i, 218);
                let (way, far) = (Vec2::angled(rnd(i + j, 219) * TAU), 1.0 - p * p);
                let (at, flip) = (vec2(way.x * (half * 0.8 + 1.1 * far), way.y * (0.15 + 1.1 * far)), (t * 8.0 + i as f32 * 2.0).cos());
                for (size, colour) in [(0.12, c(196, 124, 10)), (0.09, c(255, 212, 80))] {
                    pen.shape(&oval(at, vec2(size * flip.abs().max(0.14), size)), colour, smooth(p / 0.2) * e);
                }
            },
            (Act::Greed, false) => for side in SIDES {
                // (Two hands close about it.)
                let (away, clench) = (0.7 * (1.0 - smooth(s / 0.2)), 0.035 * (t * 5.0 + side).sin());
                let on = |x: f32, y: f32| vec2(side * (half + 0.12 + x * k + away), y * k);
                let (skin, shade) = (c(158, 184, 92), c(62, 84, 34));
                pen.limb(&[on(0.5, 0.04), on(1.15, 0.2)], 0.3 * k, shade, e);
                pen.limb(&[on(0.5, 0.04), on(1.15, 0.2)], 0.24 * k, c(126, 152, 70), e);
                pen.shape(&oval(on(0.4, 0.02), vec2(0.23, 0.33) * k), shade, e);
                pen.shape(&oval(on(0.4, 0.02), vec2(0.2, 0.3) * k), skin, e);
                for f in 0..4 {
                    let y = -0.29 + 0.195 * f as f32;
                    let finger = curve([on(0.34, y * 0.9), on(0.12, y - 0.16), on(-0.12 + clench, y - 0.13), on(-0.24 + clench, y + 0.04)]);
                    pen.limb(&finger, 0.155 * k, shade, e);
                    pen.limb(&finger, 0.115 * k, skin, e);
                    let nail = [on(-0.185 + clench, y + 0.05), on(-0.295 + clench, y + 0.03), on(-0.285 + clench, y + 0.15)];
                    pen.shape(&nail.map(Vec2::to_pos2), c(255, 244, 200), e);
                }
            },
            (Act::Lust, true) => {
                let beat = 0.8 + 0.2 * (t * 4.4).sin();
                pen.glow(word, 0.4, c(230, 0, 60), 0.85 * beat * e);
                self.kisses(pen, 0..4, k);
            }
            (Act::Lust, false) => self.kisses(pen, 4..5, k),
            (Act::Gluttony, true) => {
                // (Served: the cover is lifted off the plate, and it steams.)
                pen.shape(&oval(vec2(0.0, 0.5), vec2(half + 0.44, 0.19)), c(176, 188, 212), e);
                pen.shape(&oval(vec2(0.0, 0.485), vec2(half + 0.42, 0.17)), c(236, 241, 250), e);
                pen.shape(&oval(vec2(0.0, 0.5), vec2(half + 0.2, 0.09)), c(198, 208, 228), e);
                for i in 0..5 {
                    let wisp: Vec<Vec2> = (0..=16).map(|q| { let q = q as f32 / 16.0; vec2(across(i, 5) * half * 0.9 + 0.07 * (q * 7.0 - t * 4.0 + i as f32 * 1.9).sin(), -0.45 - 0.75 * q) }).collect();
                    pen.line(&wisp, 0.05, if self.paper { c(170, 178, 200) } else { WHITE }, 0.28 * e * (0.6 + 0.4 * (t * 2.0 + i as f32).sin()));
                }
                let (up, there) = (smooth(s / 0.42), 1.0 - smooth((s - 0.5) / 0.4));
                let (at, turn) = (vec2(0.5 * dir * up, 0.46 - 1.2 * up), Rot2::from_angle(0.32 * dir * up));
                let on = |x: f32, y: f32| at + turn * vec2(x * (half + 0.3), y);
                let dome: Vec<Pos2> = (0..=26).map(|q| { let a = Vec2::angled(-PI * q as f32 / 26.0); on(a.x, a.y * 0.94).to_pos2() }).collect();
                pen.shape(&dome, c(184, 196, 220), there * e);
                pen.line(&(0..=10).map(|q| { let a = Vec2::angled(-PI * (0.56 + 0.032 * q as f32)); on(a.x * 0.84, a.y * 0.78) }).collect::<Vec<_>>(), 0.06, WHITE, 0.9 * there * e);
                pen.line(&[on(-1.04, 0.0), on(1.04, 0.0)], 0.07, c(232, 238, 250), there * e);
                pen.shape(&circle(on(0.0, -1.0).to_pos2(), 0.08), c(232, 238, 250), there * e);
            }
            (Act::Gluttony, false) => {
                for (side, path) in [(-1.0, FORK), (1.0, KNIFE)] {
                    let at = vec2(side * (half + 0.3 + 0.3 * k), 0.02 - 0.12 * (t * 6.5 + side).sin().abs());
                    pen.picture(path, at, 1.1 * k * pop, (1.0, 0.1 * side), [WHITE, c(150, 162, 186)], e);
                }
                for (i, (from, at)) in (0..21).map(|i| (i, BITES[i % 3])).filter(|(_, b)| s > b.0) {
                    let (age, way) = (s - from, Vec2::angled(rnd(i + j, 220) * TAU));
                    let at = vec2(at.x * half, at.y) + way * (0.12 + 0.6 * age) + vec2(0.0, 2.4 * age * age);
                    pen.shape(&haze_ring(at.to_pos2(), 0.022 + 0.03 * rnd(i, 221)), c(250, 190, 100), (1.0 - smooth((age - 0.25) / 0.4)) * e);
                }
            }
            (Act::Sloth, false) => {
                // (It hangs from its word, which gives way, and swings a little.)
                let (turn, up) = (Rot2::from_angle(0.08 * (t * 1.3).sin()), mix(0.7, 1.0, pop.min(1.05)));
                let root = vec2(0.0, 0.36 + self.sags(0.0));
                let on = |x: f32, y: f32| root + turn * vec2(x, y) * 1.15 * k * up;
                let (fur, dark, face) = (c(160, 122, 82), c(104, 76, 50), c(238, 218, 180));
                let size = |x: f32, y: f32| vec2(x, y) * 1.15 * k * up;
                pen.shape(&oval(on(0.0, 0.68), size(0.43, 0.36)), dark, e);
                for side in SIDES {
                    pen.limb(&curve([on(side * 0.26, 0.82), on(side * 0.62, 0.72), on(side * 0.56, 0.2), on(side * 0.4, 0.0)]), 0.17 * k * up, fur, e);
                    for claw in [-0.07, 0.0, 0.07] {
                        pen.limb(&curve([on(side * 0.4 + claw, 0.0), on(side * 0.42 + claw, -0.12), on(side * 0.38 + claw, -0.17), on(side * 0.33 + claw, -0.1)]), 0.032 * k, c(250, 240, 214), e);
                    }
                }
                pen.shape(&oval(on(0.0, 0.5), size(0.35, 0.31)), fur, e);
                pen.shape(&oval(on(0.0, 0.53), size(0.28, 0.24)), face, e);
                let shut = (t * 0.45 + 0.3).fract() > 0.72;
                for side in SIDES {
                    pen.picture(EYE_PATCH, on(0.0, 0.5), 0.76 * 1.15 * k * up, (side, 0.0), [c(96, 66, 42), c(70, 46, 30)], e);
                    let eye = on(side * 0.115, 0.5);
                    if shut {
                        pen.line(&[eye - size(0.035, 0.0), eye + size(0.0, 0.014), eye + size(0.035, 0.0)], 0.018, c(20, 12, 8), e);
                    } else {
                        pen.shape(&circle(eye.to_pos2(), 0.036 * k), c(16, 10, 8), e);
                        pen.shape(&circle((eye - size(0.01, 0.012)).to_pos2(), 0.012 * k), WHITE, e);
                    }
                }
                pen.shape(&oval(on(0.0, 0.565), size(0.05, 0.036)), c(44, 28, 22), e);
                pen.line(&curve([on(-0.11, 0.63), on(-0.05, 0.69), on(0.05, 0.69), on(0.11, 0.63)]), 0.02, c(90, 58, 40), e);
            }
            (Act::Wrath, true) => {
                pen.glow(word, 0.4, c(255, 34, 8), (0.75 + 0.25 * (t * 9.0).sin()) * e);
                for i in 0..36 {
                    // (Steam shoots from its ears, in thrusts.)
                    let (p, side) = (round(t * 1.7, i, 222), if i % 2 == 0 { 1.0 } else { -1.0 });
                    let thrust = smooth(0.5 + 1.4 * ((t - p / 1.7) * 6.0).sin());
                    let at = vec2(side * (half + 0.05 + 1.15 * p.powf(0.7)), -0.16 - 0.3 * p * p + (rnd(i + j, 223) - 0.5) * 0.36 * p);
                    pen.haze(at.to_pos2(), 0.0, 0.12 + 0.34 * p, if self.paper { c(140, 146, 164) } else { c(240, 236, 236) }, 0.55 * thrust * puff(p * 0.9) * e);
                }
            }
            (Act::Wrath, false) => {
                let (at, size) = (vec2(dir * (half - 0.02), word.top(-half, half) - 0.16 * k), 1.25 * k * pop * (1.0 + 0.14 * (t * 11.0).sin()));
                for q in 0..4 {
                    let turn = Rot2::from_angle(q as f32 * PI / 2.0 + 0.2);
                    let on = |x: f32, y: f32| at + turn * vec2(x, y) * size;
                    let arc = curve([on(0.06, 0.27), on(0.06, 0.1), on(0.1, 0.06), on(0.27, 0.06)]);
                    pen.limb(&arc, 0.1 * k, c(120, 0, 0), e);
                    pen.limb(&arc, 0.066 * k, c(255, 64, 40), e);
                }
            }
            _ => {}
        }
    }

    /// The prints lips have left about it, one after another.
    fn kisses(&self, pen: &mut Pen, which: std::ops::Range<usize>, k: f32) {
        const AT: [(Vec2, f32); 5] = [(vec2(0.82, -0.66), 0.3), (vec2(-0.72, 0.64), -0.2), (vec2(-0.5, -0.72), -0.32), (vec2(0.36, 0.7), 0.14), (vec2(1.04, 0.2), 0.5)];
        for i in which {
            let ((at, turn), since) = (AT[i], self.s - 0.05 - 0.14 * i as f32);
            if since > 0.0 {
                let (at, size) = (vec2(at.x * self.wide / 2.0, at.y), (0.82 - 0.08 * (i % 3) as f32) * k * spring(since, 0.2, 0.5));
                for lip in [LIP_HIGH, LIP_LOW] {
                    pen.picture(lip, at, size, (1.0, turn), [Color32::from_rgb(255, 44, 96), Color32::from_rgb(176, 0, 46)], 0.95 * self.on);
                }
            }
        }
    }

    /// How far the word sags where `u` is (-1 to 1 across it), as something hangs from it.
    pub(super) fn sags(&self, u: f32) -> f32 {
        0.2 * self.on * smooth(self.s / 0.5) * (1.0 - u * u) * (1.0 + 0.08 * (self.t * 2.6).sin())
    }
}
