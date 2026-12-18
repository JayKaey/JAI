//! What the words of the party lyrics do that name somebody: a goblin grins and flies past, a
//! fairy's light goes round her word, a king is crowned (`party_styles::Act`; `gui_party_acts` has
//! the others, and the pen all of them are drawn with). The pictures are his own, each told as a
//! path (`type_::drawn`).

use super::super::super::draw::{circle, haze_ring, mix, rnd, rod, smooth, sparkle, spring, Letter, Pose};
use super::super::super::type_::{Face, Text};
use super::{puff, round, Doing, Pen, WHITE};
use crate::holo;
use crate::party_styles::Act;
use eframe::egui::{emath::Rot2, vec2, Color32, Pos2, Vec2};
use std::f32::consts::{PI, TAU};

const EAR: &str = "M 0 -16 C 22 -40 58 -50 98 -54 C 80 -28 60 2 38 14 C 24 22 8 22 0 16";
const EAR_INSIDE: &str = "M 10 -6 C 28 -26 52 -37 80 -44 C 62 -22 48 -3 34 6 C 24 11 14 9 10 4";
const EYE: &str = "M -22 12 C -12 -8 8 -18 28 -20 C 24 4 4 16 -22 12";
const GRIN: &str = "M -78 -20 C -52 38 52 38 78 -20 C 44 10 -44 10 -78 -20";
const GLIDER: &str = "M 0 -6 C 10 -12 18 -12 26 -6 C 46 -24 78 -28 112 -20 C 98 -12 94 -2 96 10 C 84 2 74 2 68 12 C 58 4 48 4 40 14 C 28 6 12 8 0 18 W";
const RIDER: &str = "M -8 -4 L -14 -24 C -16 -36 -10 -42 -5 -45 L -18 -56 L -3 -53 C 0 -62 12 -62 14 -52 L 28 -56 L 14 -44 C 20 -40 20 -32 18 -24 L 30 -14 L 16 -18 L 10 -4";
const PUMPKIN: &str = "M 0 -32 C 8 -38 20 -38 28 -32 C 44 -30 50 -12 48 4 C 46 22 36 34 22 34 C 14 38 6 37 0 35 W";
const PUMPKIN_STALK: &str = "M -5 -30 C -6 -42 2 -48 10 -51 L 16 -44 C 8 -42 6 -38 6 -30";
const PUMPKIN_FACE: &str = "M 10 -4 L 30 -12 L 24 6 M -10 -4 L -30 -12 L -24 6 M 0 14 L 9 9 L 19 13 L 33 5 C 28 22 14 27 0 27 W";
const WING_HIGH: &str = "M 0 0 C 4 -38 36 -88 88 -92 C 116 -70 78 -16 0 0";
const WING_LOW: &str = "M 0 2 C 36 -2 78 14 76 46 C 52 66 12 42 0 2";
const HAT: &str = "M -31 0 C -25 -30 -17 -60 -2 -84 C 8 -100 28 -104 48 -88 C 34 -88 22 -80 21 -68 C 25 -44 29 -22 33 0 C 12 9 -12 9 -31 0";
const BRIM: &str = "M -66 3 C -54 -11 -36 -9 -31 -5 C -12 5 14 5 33 -5 C 40 -9 58 -11 68 3 C 50 22 -48 22 -66 3";
const HAT_BAND: &str = "M -31 -5 C -12 5 14 5 33 -5 L 30 -20 C 12 -10 -10 -10 -27 -20";
const GHOST: &str = "M -32 40 C -36 0 -32 -52 0 -52 C 32 -52 36 0 32 40 C 28 50 21 34 16 37 C 10 41 6 52 0 42 C -6 33 -10 37 -15 43 C -21 49 -27 35 -32 40 O -11 -20 6 9 O 12 -20 6 9 O 1 3 5 8";
const HORN: &str = "M -14 5 C -8 -18 8 -32 10 -62 C 32 -44 34 -14 17 6 C 6 11 -6 11 -14 5";
const TAIL: &str = "M 0 -20 C 5 -8 11 0 18 10 C 11 8 6 8 3 12 L -3 12 C -6 8 -11 8 -18 10 C -11 0 -5 -8 0 -20";
const ANGEL_WING: &str = "M 0 10 C 4 -20 22 -58 60 -72 C 90 -82 120 -80 140 -94 C 138 -74 127 -62 113 -56 C 121 -56 126 -54 130 -51 C 120 -36 108 -31 96 -30 C 103 -29 108 -26 111 -22 C 99 -8 87 -7 77 -8 C 82 -5 85 -1 86 4 C 73 14 61 12 53 10 C 56 13 58 17 58 22 C 41 30 14 28 0 10";
const ANGEL_DOWN: &str = "M 4 6 C 10 -16 26 -44 58 -56 C 76 -60 92 -60 104 -68 C 100 -54 88 -46 75 -44 C 81 -43 85 -41 87 -38 C 77 -27 66 -25 57 -26 C 62 -24 65 -21 66 -17 C 53 -7 42 -7 34 -8 C 37 -5 38 -1 37 4 C 26 9 12 10 4 6";
const FEATHER: &str = "M 2 -32 C 16 -18 16 8 4 26 L 1 40 L -2 27 C -14 8 -12 -18 2 -32";
const BAT: &str = "M 0 -11 L 4 -13 L 9 -25 L 13 -10 C 15 -7 15 -4 15 -2 C 25 -20 48 -31 78 -25 C 65 -15 60 -2 62 11 C 52 2 43 4 39 13 C 33 4 23 4 17 15 C 11 12 4 18 0 27 W";
const FANG: &str = "M -10 0 C -9 18 -4 34 3 48 C 10 31 12 14 11 0";
const BIG_WING: &str = "M 0 12 C 10 -22 30 -64 70 -88 C 75 -81 80 -79 86 -81 C 112 -62 130 -30 134 8 C 119 -8 105 -7 97 6 C 90 -5 73 -7 63 10 C 52 -1 37 3 28 20 C 18 11 8 10 0 12";
const CROWN: &str = "M 0 -46 L 13 -19 C 16 -13 21 -13 24 -18 L 46 -40 L 38 14 C 25 20 10 22 0 22 W O 0 -53 6 6 O 49 -45 6 6 O -49 -45 6 6";
const CROWN_BAND: &str = "M 0 8 C 14 8 28 5 39 1 L 37 14 C 25 20 10 22 0 22 W";
const SAUCER_DOME: &str = "M 0 -38 C 20 -38 30 -22 30 -6 C 20 0 8 2 0 2 W";
const SAUCER: &str = "M 0 -14 C 40 -14 76 -3 86 8 C 70 24 34 30 0 30 W";
const CARD: &str = "M 0 -42 L 24 -42 C 29 -42 30 -40 30 -36 L 30 36 C 30 40 29 42 24 42 L 0 42 W";
const SKULL: &str = "M 0 -54 C 36 -54 50 -30 47 -6 C 46 6 39 12 34 16 C 32 22 34 28 30 33 L 0 35 W O -19 -7 12 13 O 19 -7 12 13 M 0 5 L 7 19 L -7 19";
const JAW: &str = "M 0 41 L 27 39 C 28 54 17 63 0 63 W";
const SNAKE: &str = "M -16 -12 C 0 -24 26 -22 38 -4 C 40 0 40 4 37 7 C 24 20 -2 20 -16 12";
const CAP: &str = "M -38 2 C -38 -36 -14 -70 24 -70 C 52 -70 72 -48 76 -20 C 64 -32 48 -36 36 -30 C 40 -20 41 -8 40 2";
const CAP_BRIM: &str = "M 0 -9 L 42 -9 C 54 -9 54 13 42 13 L 0 13 W";

/// When a blade goes through a word (s after it is sung) and how steeply.
pub(super) const SLASHES: [(f32, f32); 2] = [(0.07, -0.3), (0.27, 0.55)];

/// Where the claws go through it: how steeply, and how far apart (ems).
pub(super) const CLAWS: (f32, f32) = (1.12, 0.36);

/// When a dying word's heart beats (s after it is sung), and when its line runs flat.
pub(super) const BEATS: [f32; 2] = [0.14, 0.44];
pub(super) const FLAT: f32 = 0.62;

/// A heartbeat on a monitor's line, `d` ems after its peak (up is less).
fn ecg(d: f32) -> f32 {
    let g = |at: f32, wide: f32| (-((d - at) / wide).powi(2)).exp();
    -0.1 * g(-0.2, 0.045) + 0.1 * g(-0.045, 0.015) - 0.85 * g(0.0, 0.02) + 0.28 * g(0.045, 0.02) - 0.16 * g(0.22, 0.055)
}

/// A gravestone's face: straight sides down to its `foot`, arched `high` over its shoulders.
fn stone(at: Vec2, half: f32, shoulder: f32, high: f32, foot: f32) -> Vec<Pos2> {
    let arch = (0..=24).map(|k| { let a = PI * (1.0 + k as f32 / 24.0); at + vec2(half * a.cos(), shoulder + high * a.sin()) });
    arch.chain([at + vec2(half, foot), at + vec2(-half, foot)]).map(Vec2::to_pos2).collect()
}

/// How far above its place something still is that falls onto a word: it lands and hops once.
pub(super) fn landing(s: f32) -> f32 {
    let q = s / 0.17;
    if q < 1.0 { -1.1 * (1.0 - q * q) } else { -0.13 * (PI * ((q - 1.0) / 1.2).min(1.0)).sin() }
}

pub(super) fn oval(at: Vec2, radii: Vec2) -> Vec<Pos2> {
    circle(Pos2::ZERO, 1.0).iter().map(|p| (at + p.to_vec2() * radii).to_pos2()).collect()
}

/// A star of `n` points.
pub(super) fn burst(at: Vec2, radius: f32, inner: f32, n: usize, turn: f32) -> Vec<Pos2> {
    (0..2 * n).map(|i| (at + Vec2::angled(turn + i as f32 * PI / n as f32) * radius * if i % 2 == 0 { 1.0 } else { inner }).to_pos2()).collect()
}

/// The colours of a word's letters from their top to their foot, where what it names has its own.
pub(super) fn tones(act: Act) -> Option<[Color32; 3]> {
    let tones: [[u8; 3]; 3] = match act {
        Act::Colour(0, 0, 0) => [[58, 62, 82], [14, 14, 20], [0, 0, 0]],
        Act::Colour(r, g, b) => return Some([holo::mix(Color32::from_rgb(r, g, b), WHITE, 0.4), Color32::from_rgb(r, g, b), holo::mix(Color32::from_rgb(r, g, b), Color32::BLACK, 0.22)]),
        Act::Bat => [[255, 248, 180], [255, 220, 50], [240, 158, 0]],
        Act::Mogul => [[255, 248, 200], [255, 204, 64], [196, 118, 14]],
        Act::Pride => [[226, 252, 255], [96, 206, 255], [60, 110, 240]],
        Act::Envy => [[186, 255, 150], [34, 200, 88], [0, 104, 60]],
        Act::Greed => [[255, 236, 130], [230, 168, 28], [138, 84, 10]],
        Act::Lust => [[255, 150, 170], [232, 22, 72], [146, 0, 50]],
        Act::Gluttony => [[255, 232, 170], [250, 158, 60], [190, 84, 24]],
        Act::Sloth => [[240, 228, 192], [190, 158, 114], [120, 94, 62]],
        Act::Wrath => [[255, 232, 120], [255, 78, 22], [172, 0, 0]],
        Act::Goblin => [[206, 250, 84], [92, 206, 52], [20, 112, 44]],
        Act::Fairy => [[255, 228, 246], [255, 146, 218], [160, 134, 255]],
        Act::Magic => [[232, 204, 255], [172, 104, 255], [98, 56, 226]],
        Act::Ghost => [[250, 253, 255], [206, 222, 246], [140, 164, 216]],
        Act::Devil => [[255, 110, 60], [230, 22, 30], [132, 0, 18]],
        Act::Angel => [[255, 255, 255], [255, 246, 214], [255, 216, 128]],
        Act::Vampire => [[255, 92, 96], [206, 14, 38], [112, 0, 28]],
        Act::Monster => [[204, 255, 100], [164, 92, 232], [98, 34, 170]],
        Act::Slime => [[230, 255, 96], [134, 224, 42], [46, 144, 28]],
        Act::Dragon => [[255, 220, 96], [234, 78, 26], [124, 12, 26]],
        Act::King => [[255, 246, 190], [255, 200, 58], [206, 128, 18]],
        Act::Hero => [[255, 244, 130], [255, 208, 30], [244, 150, 0]],
        Act::Webbed => [[255, 74, 62], [220, 18, 36], [34, 78, 214]],
        Act::Hulk => [[194, 250, 104], [88, 194, 62], [26, 106, 42]],
        Act::Armour => [[255, 216, 100], [224, 24, 30], [140, 6, 18]],
        Act::Steel => [[250, 253, 255], [162, 178, 196], [82, 96, 116]],
        Act::Skull => [[255, 252, 236], [228, 218, 188], [166, 152, 118]],
        Act::Grave => [[238, 240, 244], [196, 202, 212], [134, 142, 158]],
        Act::Snake => [[210, 244, 96], [76, 178, 64], [24, 102, 54]],
        Act::Santa => [[255, 66, 56], [220, 16, 32], [184, 2, 24]],
        Act::Sun => [[255, 252, 206], [255, 198, 52], [244, 106, 18]],
        Act::Moon => [[255, 255, 255], [208, 220, 250], [138, 160, 220]],
        Act::Star => [[255, 255, 255], [255, 240, 180], [255, 206, 90]],
        Act::Space => [[238, 226, 255], [166, 138, 255], [82, 84, 222]],
        Act::Cloud => [[255, 255, 255], [226, 236, 252], [166, 190, 230]],
        Act::Bloom => [[255, 220, 232], [255, 134, 176], [234, 66, 126]],
        _ => return None,
    };
    Some(tones.map(|[r, g, b]| Color32::from_rgb(r, g, b)))
}

/// How far beyond the ends of such a word there is something to see (as `Doing::size` goes).
pub(super) fn beside(act: Act) -> f32 {
    match act {
        Act::Angel | Act::Dragon => 1.48,
        Act::Bat => 1.42,
        Act::Wrath | Act::Greed => 1.1,
        Act::Pride => 0.9,
        Act::Gluttony | Act::Dead => 0.75,
        Act::Lust | Act::Mogul => 0.3,
        Act::Fairy | Act::Devil | Act::Grave => 1.0,
        Act::Goblin | Act::Snake | Act::Rainbow => 0.88,
        Act::Spider | Act::Webbed | Act::Space => 0.52,
        Act::Santa | Act::Hero => 0.42,
        Act::Monster => 0.2,
        _ => 0.0,
    }
}

impl Doing {
    /// How a letter of such a word moves.
    pub(super) fn carry(&self, l: Letter, p: &mut Pose) {
        let (e, t, i) = (self.on, self.t, l.i as f32);
        // (Where it stands in its word, -1 to 1.)
        let u = (i + 0.5) / l.n as f32 * 2.0 - 1.0;
        let mut float = |high: f32, fast: f32, each: f32, turn: f32| {
            p.by.y += high * e * (t * fast + i * each).sin();
            p.turn += turn * e * (t * fast * 0.8 + i * each * 1.3).cos();
        };
        match self.act {
            Some(Act::Goblin) => { float(0.0, 7.0, 1.3, 0.05); p.by.y -= 0.06 * e * (t * 7.0 + i * 1.3).sin().abs(); }
            Some(Act::Fairy | Act::Butterfly | Act::Magic) => float(0.045, 3.0, 0.7, 0.04),
            Some(Act::Ghost | Act::Cloud | Act::Moon) => float(0.06, 2.4, 0.8, 0.03),
            Some(Act::Slime) => float(0.03, 2.4, 2.0, 0.12),
            Some(Act::Alien) => { float(0.06, 2.8, 1.1, 0.1); p.by.y -= 0.1 * e * smooth((self.s - 0.05) / 0.4); }
            Some(Act::Rainbow | Act::Bloom) => float(0.04, 4.0, 0.7, 0.03),
            Some(Act::Joker) => { float(0.0, 6.5, PI * 0.8, 0.13); p.by.y -= 0.1 * e * (t * 6.5 + i * PI / 2.0).sin().abs(); }
            Some(Act::Skull) => p.by.y += 0.02 * e * (t * 44.0 + i * PI).sin(),
            // (It sinks a little, crooked as old stones; once its line runs flat it slumps.)
            Some(Act::Grave) => { p.by.y += 0.07 * e * smooth(self.s / 0.9); p.turn += 0.07 * e * (rnd(self.j * 5 + l.i, 246) - 0.5); }
            Some(Act::Dead) => { let gone = e * smooth((self.s - FLAT - 0.04 * i) / 0.35); p.by.y += 0.07 * gone * rnd(self.j + l.i, 247); p.turn += 0.16 * gone * (rnd(self.j * 3 + l.i, 248) - 0.5); }
            Some(Act::Snake) => { let a = i * 0.85 - t * 4.6; (p.by.y, p.turn) = (p.by.y + 0.085 * e * a.sin(), 0.11 * e * a.cos()); }
            Some(Act::Santa) => float(0.02, 8.0, PI * 0.9, 0.06),
            Some(Act::Space) => float(0.08, 1.7, 1.6, 0.13),
            Some(Act::Star) => p.grown *= 1.0 + 0.05 * e * (t * 5.0 + i * 2.1).sin(),
            Some(Act::Hero) => p.lean = 0.16 * e * spring(self.s, 0.3, 0.6),
            Some(Act::Lust) => float(0.035, 2.2, 0.9, 0.03),
            Some(Act::Envy) => p.lean = 0.2 * e * super::vices::glance(t - 0.12),
            Some(Act::Pride) => { p.by.y -= 0.09 * e * (1.0 - u * u); p.turn = 0.07 * e * u; }
            Some(Act::Sloth) => { p.by.y += self.sags(u); p.turn = -0.8 * self.sags(0.0) * u / self.wide; }
            // (It gets fatter and fatter, and wobbles.)
            Some(Act::Gluttony) => { p.wide = 1.0 + 0.1 * e * smooth(self.s / 0.8); p.grown = 1.0 + 0.035 * e * (t * 8.0 + i * 1.1).sin(); }
            Some(Act::Wind) => { p.lean = e * (0.26 + 0.1 * (t * 5.0 - i * 0.6).sin()); p.by.x += 0.02 * e * (t * 31.0 + i * 1.9).sin(); p.turn = 0.05 * e * (t * 6.0 - i * 0.8).sin(); }
            _ => {}
        }
    }

    /// What is about such a word: behind it, or before it.
    pub(super) fn being(&self, pen: &mut Pen, word: &Text, behind: bool) {
        let Some(act) = self.act else { return };
        let (e, s, t, j, half) = (self.on, self.s, self.t, self.j, self.wide / 2.0);
        let c = Color32::from_rgb;
        // (How large what stands about it is, how far that has come up, and which way it goes.)
        let (k, pop) = (self.size(), spring(s, 0.34, 0.6) * e);
        let dir = if j % 2 == 0 { 1.0f32 } else { -1.0 };
        let many = |each: f32| ((self.wide / each) as usize).clamp(3, 26);
        let across = |i: usize, n: usize| (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        // (A white line on black is a grey one on paper.)
        let pale = |a: Color32| if self.paper { holo::mix(a, c(84, 98, 130), 0.5) } else { a };
        const SIDES: [f32; 2] = [-1.0, 1.0];
        match (act, behind) {
            (Act::Goblin, true) => {
                // (Past on its glider, smoke behind it.)
                let at = |p: f32| vec2(dir * mix(-half - 1.2, half + 1.5, p), mix(-0.95, -1.4, p) - 0.22 * (PI * p).sin());
                let p = s / 0.8;
                for i in (0..18).rev() {
                    let (q, old) = (p - 0.04 - i as f32 * 0.03, i as f32 / 18.0);
                    if q > 0.0 && p < 1.6 {
                        pen.haze((at(q) + vec2(0.0, 0.08 + 0.1 * old)).to_pos2(), 0.02, 0.1 + 0.17 * old, c(166, 236, 120), 0.55 * (1.0 - old) * e);
                    }
                }
                if p < 1.4 {
                    let way = (dir, -0.16 * dir);
                    pen.picture(RIDER, at(p) + vec2(0.0, -0.06), 0.95, way, [c(176, 246, 84), c(46, 140, 50)], e);
                    pen.picture(GLIDER, at(p), 0.95, way, [c(190, 130, 250), c(92, 36, 160)], e);
                }
                pen.ghost(word, vec2(0.05, 0.05), holo::a(c(116, 44, 180), 0.9 * e));
                for side in SIDES {
                    let (root, way) = (vec2(side * (half - 0.06), -0.12), (side, side * (0.07 * (t * 8.0).sin() - 0.1)));
                    pen.picture(EAR, root, 0.95 * k * pop, way, [c(170, 238, 78), c(44, 146, 50)], e);
                    pen.picture(EAR_INSIDE, root, 0.95 * k * pop, way, [c(120, 60, 160), c(66, 24, 98)], 0.85 * e);
                }
            }
            (Act::Goblin, false) => {
                // (Eyes above the word and a grin below it, and what it throws.)
                for side in SIDES {
                    let at = vec2(side * 0.36 * k, -0.74);
                    pen.haze(at.to_pos2(), 0.1 * k, 0.46 * k, c(255, 214, 30), 0.3 * pop.min(1.0));
                    pen.picture(EYE, at, 1.15 * k * pop, (side, 0.0), [c(255, 252, 170), c(255, 198, 20)], e);
                    pen.shape(&oval(at + vec2(0.05 * (t * 2.3).sin(), -0.03) * k, vec2(0.024, 0.1) * k * pop), c(34, 12, 8), e);
                }
                let (at, size) = (vec2(0.0, 0.7), 1.1 * k * pop);
                pen.picture(GRIN, at, size, (1.0, 0.0), [c(255, 252, 214), c(236, 216, 116)], e);
                let teeth: Vec<Vec2> = (1..16).map(|i| { let a = i as f32 / 8.0 - 1.0; at + vec2(a * 0.78, mix(0.025 - 0.225 * a * a, 0.235 - 0.435 * a * a, if i % 2 == 0 { 0.12 } else { 0.88 })) * size }).collect();
                pen.line(&teeth, 0.026 * k, c(26, 66, 22), e);
                for i in 0..3 {
                    let q = (s - 0.1 - 0.17 * i as f32) / 0.8;
                    if !(0.0..1.0).contains(&q) {
                        continue;
                    }
                    let (at, size) = (vec2(dir * ((i as f32 - 1.0) * (half * 0.8).max(0.6) + 0.35 * q), -1.25 + 2.2 * q * q), 0.5 * k);
                    if q < 0.78 {
                        let way = (1.0, dir * (0.5 + 3.4 * q));
                        pen.haze(at.to_pos2(), 0.1, 0.42, c(255, 150, 20), 0.35 * e);
                        pen.picture(PUMPKIN_STALK, at, size, way, [c(120, 190, 60), c(60, 120, 30)], e);
                        pen.picture(PUMPKIN, at, size, way, [c(255, 176, 54), c(228, 88, 10)], e);
                        pen.picture(PUMPKIN_FACE, at, size, way, [c(255, 252, 190), c(255, 222, 70)], e);
                    } else {
                        let b = (q - 0.78) / 0.22;
                        pen.shape(&burst(at, 0.2 + 0.5 * b, 0.5, 11, i as f32), c(255, 150, 20), (1.0 - b) * e);
                        pen.shape(&burst(at, 0.1 + 0.3 * b, 0.5, 11, i as f32), c(255, 240, 150), (1.0 - b) * e);
                    }
                }
            }
            (Act::Fairy, true) => for side in SIDES {
                // (Wings so fine that the light goes through them.)
                let (root, beat) = (vec2(side * (half - 0.1), 0.0), side * (0.76 + 0.24 * (t * 17.0).sin()));
                for (wing, size, turn, colours) in [(WING_LOW, 1.15, 0.1, [c(255, 190, 240), c(170, 220, 255)]), (WING_HIGH, 1.2, 0.0, [c(190, 246, 255), c(255, 186, 240)])] {
                    let (size, way) = (size * k * pop, (beat, side * (turn - 0.06 * (t * 17.0).cos())));
                    pen.picture(wing, root, size, way, colours, 0.4 * e);
                    pen.frame(wing, root, size, way, 0.02, pale(c(255, 240, 255)), 0.95 * e);
                    for tip in if wing == WING_HIGH { [vec2(0.5, -0.74), vec2(0.8, -0.7), vec2(0.84, -0.46)] } else { [vec2(0.62, 0.14), vec2(0.64, 0.34), vec2(0.42, 0.42)] } {
                        let on = |v: Vec2| root + Rot2::from_angle(way.1) * vec2(v.x * way.0, v.y) * size;
                        pen.line(&[on(tip * 0.12), on(tip * 0.86)], 0.011, pale(c(255, 240, 255)), 0.6 * e);
                    }
                }
            },
            (Act::Fairy, false) => {
                // (She flies round her word, and what falls from her glitters.)
                let fly = |t: f32| vec2((half + 0.32) * (t * 3.1 + j as f32).cos(), 0.62 * (t * 4.7 + j as f32 * 2.0).sin());
                for i in 0..46 {
                    let (old, age) = (i as f32 / 46.0, i as f32 * 0.022);
                    if age < s {
                        let at = fly(t - age) + vec2(0.16 * (rnd(i * 7 + j, 151) - 0.5) * (0.3 + old), 0.1 * (rnd(i * 5 + j, 152) - 0.5) + 0.5 * age * age);
                        let size = 0.1 * (1.0 - old).sqrt() * (0.55 + 0.45 * (t * 13.0 + i as f32 * 2.4).sin());
                        pen.shape(&sparkle(at.to_pos2(), size.max(0.02)), [c(255, 246, 200), c(255, 176, 236), c(190, 240, 255)][i % 3], (1.0 - old * 0.7) * e);
                    }
                }
                let at = fly(t);
                pen.haze(at.to_pos2(), 0.04, 0.34, c(255, 244, 190), 0.7 * e);
                for side in SIDES {
                    pen.picture(WING_HIGH, at, 0.24, (side * (0.65 + 0.35 * (t * 31.0).sin()), 0.0), [WHITE, c(200, 240, 255)], 0.9 * e);
                }
                pen.shape(&oval(at, vec2(0.035, 0.085)), c(255, 252, 226), e);
                pen.shape(&haze_ring((at - vec2(0.0, 0.1)).to_pos2(), 0.04), c(255, 252, 226), e);
            }
            (Act::Magic, _) => {
                let n = many(0.22);
                for i in 0..n {
                    let a = t * 2.4 + i as f32 * TAU / n as f32;
                    if (a.sin() < 0.0) == behind {
                        let at = vec2(a.cos() * (half + 0.3), 0.08 + 0.46 * a.sin() + 0.1 * (t * 3.0 + i as f32 * 2.0).sin());
                        let size = 0.15 * (1.0 + 0.4 * a.sin()) * (0.75 + 0.25 * (t * 8.0 + i as f32 * 1.9).sin());
                        pen.shape(&sparkle(at.to_pos2(), size), [c(255, 226, 120), c(206, 150, 255), c(150, 255, 206)][i % 3], e);
                    }
                }
                if !behind {
                    let x = -(half - 0.45 * k).max(0.0);
                    let (at, way) = (vec2(x, word.top(x - 0.3 * k, x + 0.3 * k) + 0.04 + landing(s)), (1.0, -0.16));
                    let size = 0.95 * k;
                    pen.picture(HAT, at, size, way, [c(176, 124, 250), c(88, 40, 168)], e);
                    pen.picture(HAT_BAND, at, size, way, [c(255, 216, 90), c(230, 150, 20)], e);
                    pen.picture(BRIM, at, size, way, [c(140, 86, 226), c(70, 28, 140)], e);
                    let star = at + Rot2::from_angle(way.1) * vec2(0.02, -0.46) * size;
                    pen.shape(&burst(star, 0.1 * size, 0.42, 5, -PI / 2.0), c(255, 226, 120), e);
                }
            }
            (Act::Ghost, true) => {
                for i in 0..4 {
                    let p = round(t * 0.6, i, 153);
                    let at = vec2((i as f32 / 1.5 - 1.0) * (half + 0.1) + 0.14 * (t * 2.1 + i as f32 * 1.7).sin(), 0.2 - 1.25 * p);
                    let way = (if rnd(i + j, 154) < 0.5 { 1.0 } else { -1.0 }, 0.16 * (t * 1.8 + i as f32).sin());
                    pen.picture(GHOST, at, (0.5 + 0.3 * rnd(i + j, 155)) * k, way, [c(248, 252, 255), c(150, 174, 230)], 0.85 * puff(p) * e);
                }
                for side in SIDES {
                    pen.ghost(word, vec2(side * 0.12 * (t * 1.3).sin(), -0.09 - 0.05 * (t * 1.9).cos()), holo::a(pale(c(206, 222, 246)), 0.2 * e));
                }
            }
            (Act::Devil, true) => {
                let tail: Vec<Vec2> = (0..=26).map(|i| { let u = i as f32 / 26.0; vec2(half - 0.12 + 0.95 * k * u * pop, 0.16 + (0.32 * (u * 4.4 - t * 4.2).sin() * u + 0.2 * u - 0.5 * u * u) * k) }).collect();
                pen.line(&tail, 0.075 * k, c(214, 18, 30), e);
                let way = tail[26] - tail[23];
                pen.picture(TAIL, tail[26], 1.1 * k * pop, (1.0, way.angle() + PI / 2.0), [c(255, 70, 40), c(190, 10, 24)], e);
                for side in SIDES {
                    pen.haze(vec2(side * half * 0.5, 0.2).to_pos2(), 0.2, half * 0.5 + 0.6, c(255, 40, 10), 0.14 * e);
                }
            }
            (Act::Devil, false) => {
                let x = (half * 0.62).clamp(0.3, 0.95);
                for side in SIDES {
                    let seat = vec2(side * x, word.top(side * x - 0.14, side * x + 0.14) + 0.07);
                    pen.picture(HORN, seat, 0.95 * k * pop, (side, 0.0), [c(255, 226, 180), c(196, 12, 22)], e);
                }
                for i in 0..many(0.2) {
                    let p = round(t * (0.7 + 0.5 * rnd(i, 156)), i, 157);
                    let at = vec2((rnd(i + j, 158) * 2.0 - 1.0) * (half + 0.15) + 0.1 * (t * 3.0 + i as f32).sin(), 0.5 - 1.4 * p);
                    pen.shape(&haze_ring(at.to_pos2(), 0.028 * (1.0 - 0.5 * p)), c(255, 130, 40), puff(p) * e);
                }
            }
            (Act::Angel, true) => {
                pen.haze(Pos2::ZERO, 0.3, half + 0.8, c(255, 232, 170), if self.paper { 0.0 } else { 0.16 * e });
                for side in SIDES {
                    let (root, way) = (vec2(side * (half - 0.14), 0.06), (side, side * (0.12 * (t * 3.6).sin() + 0.5 * (1.0 - pop.min(1.0)))));
                    pen.picture(ANGEL_WING, root, 1.12 * k * pop, way, [WHITE, c(178, 198, 236)], e);
                    pen.picture(ANGEL_DOWN, root, 1.12 * k * pop, way, [c(240, 246, 255), WHITE], e);
                    pen.frame(ANGEL_DOWN, root, 1.12 * k * pop, way, 0.012, pale(c(160, 182, 226)), 0.7 * e);
                }
            }
            (Act::Angel, false) => {
                let at = vec2(0.0, word.top(-0.4 * k, 0.4 * k) - 0.3 + 0.025 * (t * 2.6).sin() - 0.5 * (1.0 - pop.min(1.0)));
                let ring: Vec<Vec2> = oval(at, vec2(0.44, 0.12) * k).iter().map(|p| p.to_vec2()).collect();
                pen.ring(&ring, 0.2 * k, c(255, 206, 90), 0.18 * e);
                pen.ring(&ring, 0.07 * k, c(255, 206, 80), e);
                pen.ring(&ring, 0.025 * k, c(255, 250, 220), e);
                for i in 0..many(0.5) {
                    let p = round(t * 0.42, i, 159);
                    let at = vec2((rnd(i + j, 160) * 2.0 - 1.0) * (half + 0.3) + 0.16 * (t * 1.9 + i as f32).sin(), -0.9 + 1.9 * p);
                    pen.picture(FEATHER, at, 0.34, (1.0, 0.8 * (t * 1.9 + i as f32 * 2.0).cos()), [WHITE, c(200, 214, 244)], 0.9 * puff(p) * e);
                }
            }
            (Act::Vampire, true) => for i in 0..11 {
                // (Bats burst out from behind it.)
                let (way, far) = (Vec2::angled(-PI * (0.04 + 0.92 * rnd(i * 3 + j, 161))), (1.0 - (-s * (2.2 + 1.6 * rnd(i, 162))).exp()) * (0.9 + 1.0 * rnd(i + j, 163)));
                let at = vec2(way.x * (half * 0.75 + far), 0.1 + way.y * far * 0.95 + 0.1 * (t * 5.0 + i as f32).sin());
                let flap = 0.62 + 0.38 * (t * (15.0 + 5.0 * rnd(i, 164)) + i as f32 * 2.0).sin();
                pen.picture(BAT, at, (0.34 + 0.34 * rnd(i, 165)) * k, (flap, 0.3 * way.x), [holo::mix(c(150, 116, 196), self.other, 0.25), c(70, 40, 110)], smooth(s * 9.0) * e);
            },
            (Act::Vampire, false) => for side in SIDES {
                let (at, long) = (vec2(side * 0.2 * k, 0.33), 0.95 * k * smooth(s / 0.14) * e);
                pen.picture(FANG, at, long, (side, 0.0), [c(255, 255, 250), c(226, 220, 200)], e);
                let p = round(t * 0.9, (side > 0.0) as usize, 166);
                let drop = at + vec2(side * 0.03, 0.5 * long + 1.3 * (p - 0.3).max(0.0).powi(2));
                pen.shape(&oval(drop, vec2(0.03, 0.045) * smooth(p / 0.3)), c(210, 4, 24), e * (1.0 - smooth((p - 0.75) / 0.25)));
            },
            (Act::Monster, false) => {
                // (It is between jaws, and they snap.)
                let bite = [0.15, 0.6, 1.05, 1.6, 2.2].iter().map(|at| (-((s - at) / 0.075).powi(2)).exp()).fold(0.0, f32::max);
                let (wide, n, gap) = (half + 0.14, many(0.24).max(5), 0.3 + 0.28 * (1.0 - bite) + 0.4 * (1.0 - pop.min(1.0)));
                for up in SIDES {
                    let root = |x: f32| vec2(x, up * (0.28 + gap + 0.12 * (1.0 - (x / wide).powi(2))));
                    for i in 0..n {
                        let (x, broad, long) = (across(i, n) * wide * 0.97, wide / n as f32 * 0.94, 0.24 + 0.14 * rnd(i + j, 167));
                        let tooth: Vec<Pos2> = [vec2(-1.0, 0.0), vec2(-0.55, 0.55), vec2(0.0, 1.0), vec2(0.55, 0.55), vec2(1.0, 0.0)].map(|v| (root(x + v.x * broad) - vec2(0.0, up * v.y * long)).to_pos2()).to_vec();
                        pen.shape(&tooth, c(255, 250, 226), e);
                    }
                    let gum: Vec<Vec2> = (0..=30).map(|i| root((i as f32 / 15.0 - 1.0) * wide)).collect();
                    pen.line(&gum, 0.15 * k, c(126, 40, 170), e);
                    pen.line(&gum.iter().map(|v| *v + vec2(0.0, up * 0.03)).collect::<Vec<_>>(), 0.04 * k, c(206, 120, 240), 0.8 * e);
                }
                for i in 0..3 {
                    let at = vec2((i as f32 - 1.0) * 0.42 * k, -0.62 - gap - 0.13 * k - if i == 1 { 0.13 } else { 0.0 });
                    let size = [0.12, 0.17, 0.12][i] * k * pop;
                    let look = Vec2::angled(t * 1.7 + i as f32) * size * 0.4;
                    pen.shape(&circle(at.to_pos2(), size), c(255, 255, 240), e);
                    pen.shape(&circle(at.to_pos2(), size).iter().map(|p| at.to_pos2() + (*p - at.to_pos2()) * 0.62 + look * 0.7).collect::<Vec<_>>(), c(120, 220, 40), e);
                    pen.shape(&circle((at + look).to_pos2(), size * 0.32), c(20, 10, 30), e);
                }
            }
            (Act::Slime, false) => {
                for i in 0..many(0.24) {
                    let x = across(i, many(0.24)) * (half - 0.1) + 0.06 * (rnd(i + j, 168) - 0.5);
                    let (long, fat) = (0.75 * rnd(i + j, 169).powf(1.3) * smooth((s - 0.05) / self.long.max(0.9)) + 0.05, 0.08 + 0.04 * rnd(i, 170));
                    pen.shape(&rod(Pos2::new(x, 0.26), Pos2::new(x, 0.33 + long), fat), c(74, 176, 30), e);
                    pen.shape(&circle(Pos2::new(x, 0.35 + long), fat * 0.72), c(74, 176, 30), e);
                    pen.shape(&haze_ring(Pos2::new(x - fat * 0.2, 0.33 + long), fat * 0.2), c(226, 255, 150), 0.9 * e);
                }
                for i in 0..many(0.26) {
                    let p = round(t * (0.6 + 0.3 * rnd(i, 171)), i, 172);
                    let (at, size) = (vec2((rnd(i * 3 + j, 173) * 2.0 - 1.0) * half + 0.04 * (t * 5.0 + i as f32).sin(), 0.1 - 0.95 * p), 0.05 + 0.06 * rnd(i, 174));
                    let grown = if p > 0.9 { 1.0 + 6.0 * (p - 0.9) } else { smooth(p / 0.2) };
                    pen.ring(&oval(at, vec2(size, size) * grown).iter().map(|p| p.to_vec2()).collect::<Vec<_>>(), 0.018, c(190, 255, 90), e * (1.0 - smooth((p - 0.9) / 0.1)));
                }
            }
            (Act::Dragon, true) => for side in SIDES {
                let (root, way) = (vec2(side * (half - 0.16), 0.04), (side * (0.94 + 0.06 * (t * 4.0).sin()), side * (0.2 * (t * 4.0).sin() + 0.5 * (1.0 - pop.min(1.0)))));
                let size = 1.25 * k * pop;
                pen.picture(BIG_WING, root, size, way, [c(206, 44, 30), c(86, 8, 26)], e);
                pen.frame(BIG_WING, root, size, way, 0.018, c(255, 150, 60), 0.8 * e);
                let on = |x: f32, y: f32| root + Rot2::from_angle(way.1) * vec2(x * way.0, y) * size;
                for tip in [on(1.34, 0.08), on(0.97, 0.06), on(0.63, 0.1)] {
                    pen.line(&[on(0.72, -0.84), tip], 0.026, c(255, 150, 60), 0.85 * e);
                }
            },
            (Act::Dragon, false) => for i in 0..30 {
                // (It breathes fire along the word's foot and out past its end.)
                let p = round(t * 1.3, i, 175);
                let far = p * (half + 1.2) * 1.2;
                let at = vec2(dir * (far - half * 0.9), 0.5 + (rnd(i + j, 176) - 0.5) * (0.12 + 0.5 * p) - 0.15 * p);
                let colour = holo::mix(holo::mix(c(255, 250, 190), c(255, 150, 20), smooth(p * 2.2)), c(200, 30, 10), smooth(p * 2.0 - 0.8));
                pen.haze(at.to_pos2(), (0.03 + 0.1 * p) * k, (0.12 + 0.34 * p) * k, colour, 0.9 * puff(p) * e * smooth(s / 0.15));
            },
            (Act::King, _) => {
                if behind {
                    for i in 0..many(0.2) {
                        let p = round(t * 0.7, i, 177);
                        let (at, flip) = (vec2((rnd(i + j, 178) * 2.0 - 1.0) * (half + 0.25), -1.1 + 2.0 * p), (t * 7.0 + i as f32).cos());
                        pen.shape(&[vec2(0.0, -1.0), vec2(0.7 * flip, 0.0), vec2(0.0, 1.0), vec2(-0.7 * flip, 0.0)].map(|v| (at + v * 0.055).to_pos2()), if i % 3 == 0 { c(255, 246, 200) } else { c(255, 190, 50) }, puff(p) * e);
                    }
                    return;
                }
                let size = 1.15 * k;
                let (at, turn) = (vec2(0.0, word.top(-0.36 * k, 0.36 * k) - 0.17 * size + landing(s)), -0.07 + 0.05 * (-s * 5.0).exp() * (s * 30.0).sin());
                pen.picture(CROWN, at, size, (1.0, turn), [c(255, 244, 170), c(230, 150, 24)], e);
                pen.picture(CROWN_BAND, at, size, (1.0, turn), [c(214, 24, 60), c(130, 4, 36)], e);
                let on = |x: f32, y: f32| at + Rot2::from_angle(turn) * vec2(x, y) * size;
                for (x, y, colour) in [(-0.24, 0.11, c(90, 190, 255)), (0.0, 0.145, c(255, 250, 240)), (0.24, 0.11, c(90, 190, 255))] {
                    pen.shape(&oval(on(x, y), vec2(0.045, 0.045) * size), colour, e);
                }
                for (i, (x, y)) in [(-0.49, -0.45), (0.0, -0.53), (0.49, -0.45)].into_iter().enumerate() {
                    let gleam = (PI * round(t * 1.1, i, 179)).sin().powi(6);
                    pen.shape(&sparkle(on(x, y).to_pos2(), 0.26 * size * gleam), WHITE, e);
                }
            }
            (Act::Hero, true) => {
                let (n, open) = (30, pop.min(1.1));
                let top: Vec<Vec2> = (0..=n).map(|i| vec2((i as f32 / n as f32 * 2.0 - 1.0) * (half + 0.06), -0.34)).collect();
                // (Its far end blows out, the near one hangs.)
                let low = |v: Vec2| { let a = v.x / half; vec2(v.x * 1.06 - 0.22 * open * (1.0 - a) + 0.07 * (a * 5.0 + t * 7.0).sin(), 0.2 + 0.8 * open + 0.09 * (a * 8.0 - t * 9.0).sin()) };
                pen.sheet(&top, low, |v, foot| { let fold = 0.5 + 0.5 * (v.x * 7.0 + t * 6.0).sin(); holo::a(holo::mix(c(244, 34, 48), c(120, 2, 20), fold * if foot { 0.85 } else { 0.4 }), e) });
                pen.line(&top.iter().map(|v| low(*v)).collect::<Vec<_>>(), 0.03, c(255, 110, 90), 0.7 * e);
                for i in 0..many(0.3) {
                    let p = round(t * (1.6 + rnd(i, 180)), i, 181);
                    let at = vec2((rnd(i + j, 182) * 2.0 - 1.0) * (half + 0.5), -1.0 + 2.2 * p);
                    pen.line(&[at, at + vec2(0.0, -0.4)], 0.016, pale(WHITE), 0.6 * puff(p) * e);
                }
            }
            (Act::Spider | Act::Webbed, true) => {
                let (come, spokes, colour) = (smooth(s / 0.3), 14, pale(c(232, 240, 250)));
                let way = |i: usize| { let a = (i % spokes) as f32 * TAU / spokes as f32 + 0.22 * (rnd(i % spokes + j, 183) - 0.5); vec2(a.cos() * (half + 0.5), a.sin()) };
                for i in 0..spokes {
                    pen.line(&[Vec2::ZERO, way(i) * come], 0.014, colour, 0.6 * e);
                }
                for far in (1..=5).map(|r| r as f32 / 5.4).filter(|far| *far <= come) {
                    let ring: Vec<Vec2> = (0..spokes).flat_map(|i| { let (a, b) = (way(i) * far, way(i + 1) * far); let dip = (a + b) * 0.42; (0..5).map(move |q| { let u = q as f32 / 5.0; a * (1.0 - u).powi(2) + dip * 2.0 * u * (1.0 - u) + b * u * u }) }).collect();
                    pen.ring(&ring, 0.013, colour, 0.55 * e);
                }
            }
            (Act::Spider | Act::Webbed, false) => {
                // (One lets itself down on its thread.)
                let (x, down) = (dir * half * 0.7, 0.34 + (0.5 + 0.06 * (t * 2.6).sin()) * smooth((s - 0.08) / 0.3));
                let at = vec2(x + 0.09 * (t * 1.9).sin(), down);
                pen.line(&[vec2(x, 0.3), at], 0.016, pale(c(232, 240, 250)), 0.9 * e);
                pen.sign("\u{1F577}", at + vec2(0.0, 0.17 * k), 0.5 * k, PI + 0.2 * (t * 1.9).cos(), if act == Act::Webbed { c(224, 20, 36) } else { pale(c(206, 196, 226)) }, e);
            }
            (Act::Slash, false) => for (i, (from, steep)) in SLASHES.into_iter().enumerate() {
                // (The blade's light runs across, thick in its middle, and is gone.)
                let (p, way) = ((s - from + 0.05) / 0.13, Vec2::angled(steep) * if i == 0 { 1.0 } else { -1.0 });
                let far = (half + 0.5) / way.x.abs();
                if p > 0.0 && s - from < 0.5 {
                    let (head, strong) = (p.min(1.0) * 2.0 - 1.0, 1.0 - smooth((s - from - 0.06) / 0.4));
                    for (wide, colour) in [(0.11, c(120, 190, 255)), (0.045, WHITE)] {
                        let side = |sign: f32| (0..=20).map(move |q| { let u = q as f32 / 20.0; let x = mix(-1.0, head, u); way * x * far + way.rot90() * sign * wide * (PI * u).sin().max(0.0) * strong.max(0.2) });
                        pen.shape(&side(1.0).chain(side(-1.0).collect::<Vec<_>>().into_iter().rev()).map(Vec2::to_pos2).collect::<Vec<_>>(), colour, strong * e);
                    }
                    for q in 0..9 {
                        let (a, age) = (Vec2::angled(rnd(q + i * 9 + j, 184) * TAU), (s - from).max(0.0));
                        let at = way * (rnd(q + j, 185) * 2.0 - 1.0) * far * 0.8 + a * age * 1.9 + vec2(0.0, 1.6 * age * age);
                        pen.line(&[at, at + a * 0.1], 0.02, c(255, 226, 150), (1.0 - smooth(age / 0.45)) * e * smooth(age / 0.03));
                    }
                }
            },
            (Act::Claw, false) => for i in 0..3 {
                // (Three claws tear down through it, one a moment after the other.)
                let (way, age) = (Vec2::angled(CLAWS.0), s - 0.05 - 0.035 * i as f32);
                let (middle, p) = (vec2((i as f32 - 1.0) * CLAWS.1 * k, 0.0), smooth(age / 0.09));
                let strong = e * (1.0 - 0.45 * smooth((age - 0.2) / 0.5));
                for (wide, colour) in [(0.07, c(255, 50, 30)), (0.028, c(255, 226, 190))] {
                    let side = |sign: f32| (0..=16).map(move |q| { let u = q as f32 / 16.0; middle + way * (u * p * 2.0 - 1.0) * 0.74 + way.rot90() * sign * wide * k * (PI * u).sin().max(0.0).powf(0.7) });
                    pen.shape(&side(1.0).chain(side(-1.0).collect::<Vec<_>>().into_iter().rev()).map(Vec2::to_pos2).collect::<Vec<_>>(), colour, if age > 0.0 { strong } else { 0.0 });
                }
            },
            (Act::Alien, _) => {
                let ship = vec2(0.16 * (t * 1.6).sin(), word.top(-0.5, 0.5) - 0.5 * k - 0.05 * (t * 2.7).sin() - 0.9 * (1.0 - pop.min(1.0)));
                if behind {
                    let beam: Vec<Vec2> = (0..=16).map(|i| ship + vec2((i as f32 / 8.0 - 1.0) * 0.2 * k, 0.1)).collect();
                    let low = |v: Vec2| vec2((v.x - ship.x) * (half * 0.85 + 0.3) / (0.2 * k) + ship.x, 0.75);
                    pen.sheet(&beam, low, |v, foot| { let side = 1.0 - ((v.x - ship.x) / (0.2 * k)).powi(2); holo::a(c(130, 255, 170), if foot { 0.0 } else { 0.62 * side.max(0.0) * e * (0.85 + 0.15 * (t * 23.0).sin()) }) });
                    return;
                }
                let (size, way) = (1.0 * k, (1.0, 0.1 * (t * 1.6).cos()));
                pen.picture(SAUCER_DOME, ship, size, way, [c(210, 255, 236), c(80, 200, 160)], 0.9 * e);
                pen.picture(SAUCER, ship, size, way, [c(226, 234, 246), c(96, 108, 136)], e);
                for i in 0..5 {
                    let x = (i as f32 - 2.0) * 0.28;
                    let on = ship + Rot2::from_angle(way.1) * vec2(x, 0.11 - 0.14 * x * x) * size;
                    let lit = ((t * 7.0) as usize + i) % 3 == 0;
                    pen.shape(&circle(on.to_pos2(), 0.04 * size), if lit { c(255, 250, 140) } else { c(60, 210, 120) }, e);
                }
            }
            (Act::Joker, true) => for i in 0..many(0.4).min(9) {
                let p = round(t * (0.55 + 0.25 * rnd(i, 186)), i, 187);
                let at = vec2((rnd(i + j, 188) * 2.0 - 1.0) * (half + 0.4) + 0.25 * dir * p, 0.95 - 2.0 * p);
                let (flip, turn) = ((t * (4.0 + 2.0 * rnd(i, 189)) + i as f32).cos(), i as f32 + t * (rnd(i, 190) - 0.5) * 4.0);
                let strong = puff(p) * e;
                pen.picture(CARD, at, 0.5, (flip, turn), if flip > 0.0 { [WHITE, c(222, 222, 234)] } else { [c(150, 60, 220), c(80, 20, 150)] }, strong);
                pen.frame(CARD, at, 0.5, (flip, turn), 0.014, c(60, 20, 90), 0.8 * strong);
                if flip > 0.35 {
                    let (suit, colour) = [("\u{2660}", c(30, 24, 40)), ("\u{2665}", c(226, 20, 50)), ("\u{2663}", c(30, 24, 40)), ("\u{2666}", c(226, 20, 50))][i % 4];
                    pen.sign(suit, at, 0.3, turn, colour, strong);
                }
            },
            (Act::Joker, false) => for i in 0..4 {
                let p = round(t * 0.95, i, 191);
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let at = vec2(side * (half * (0.35 + 0.6 * rnd(i + j, 192)) + 0.15 * p), if i > 1 { 0.62 + 0.25 * p } else { -0.62 - 0.35 * p });
                pen.small(Face::Marker, "HA", at, (0.28 + 0.16 * rnd(i, 193)) * smooth(p / 0.12), 0.3 * side * (0.4 + rnd(i, 194)), if i % 2 == 0 { c(120, 236, 70) } else { c(200, 110, 255) }, puff(p) * e);
            },
            (Act::Armour, true) => {
                // (The light in its breast: rings, ten coils, and the word before it.)
                let (r, blue) = (0.78 * k * pop.min(1.15), c(120, 214, 255));
                let beat = 0.85 + 0.15 * (t * 5.0).sin() + 0.2 * self.kick;
                pen.haze(Pos2::ZERO, r * 0.3, r * 1.75, blue, 0.5 * beat * e);
                let ring = |r: f32| -> Vec<Vec2> { circle(Pos2::ZERO, r).iter().map(|p| p.to_vec2()).collect() };
                pen.ring(&ring(r), 0.05, pale(c(214, 244, 255)), e);
                pen.ring(&ring(r * 0.66), 0.025, blue, e);
                for i in 0..10 {
                    let a = i as f32 * TAU / 10.0 + t * 0.7;
                    let arc: Vec<Vec2> = (0..=6).map(|q| Vec2::angled(a + (q as f32 / 6.0 - 0.5) * 0.42) * r * 0.83).collect();
                    pen.line(&arc, 0.12 * k, blue, 0.75 * beat * e);
                }
            }
            (Act::Armour | Act::Steel, false) => for i in 0..16 {
                // (Sparks, as the plates shut.)
                let (age, way) = (s - 0.14, Vec2::angled(rnd(i + j, 195) * TAU));
                if age > 0.0 && age < 0.5 {
                    let at = vec2((rnd(i * 3 + j, 196) * 2.0 - 1.0) * half * 0.9, (rnd(i + j, 197) - 0.5) * 0.5) + way * 2.4 * age + vec2(0.0, 2.0 * age * age);
                    pen.line(&[at, at + way * 0.12], 0.022, c(255, 224, 140), (1.0 - smooth(age / 0.5)) * e);
                }
            },
            (Act::Skull, true) => {
                let rise = pop.min(1.15);
                let (at, size) = (vec2(0.0, -0.1 - 0.74 * rise * k.max(0.8)), 1.1 * k);
                let (bone, foot) = (c(240, 234, 212), c(150, 140, 112));
                for side in SIDES {
                    let (a, b) = (at + vec2(-side * 0.78, -0.44) * size, at + vec2(side * 0.78, 0.44) * size);
                    pen.shape(&rod(a.to_pos2(), b.to_pos2(), 0.12 * size), foot, e);
                    for (end, out) in [(a, (a - b).normalized()), (b, (b - a).normalized())] {
                        for q in SIDES {
                            pen.shape(&circle((end + (out * 0.04 + out.rot90() * q * 0.07) * size).to_pos2(), 0.085 * size), foot, e);
                        }
                    }
                }
                let turn = 0.07 * (t * 3.1).sin();
                let chatter = vec2(0.0, 0.07 * (t * 16.0).sin().abs() * size);
                pen.picture(JAW, at + chatter, size, (1.0, turn), [bone, foot], e);
                pen.picture(SKULL, at, size, (1.0, turn), [bone, foot], e);
                for x in [-0.17, -0.06, 0.06, 0.17] {
                    for (y, by) in [(0.27, Vec2::ZERO), (0.43, chatter)] {
                        let on = |y: f32| at + by + Rot2::from_angle(turn) * vec2(x, y) * size;
                        pen.line(&[on(y), on(y + 0.07)], 0.022, c(50, 42, 36), e);
                    }
                }
            }
            (Act::Grave, true) => {
                // (A stone comes up behind it with its epitaph; older ones stand crooked beside it.)
                let by = vec2(0.0, 0.5 * (1.0 - pop.min(1.15)));
                let (w, high) = (half + 0.34, (0.3 * k).min(0.4 * (half + 0.34)));
                let far = c(46, 50, 60);
                for side in SIDES {
                    let x = side * (w + 0.36 * k);
                    if (side > 0.0) == (j % 2 == 0) {
                        let (tilt, foot) = (Rot2::from_angle(0.12 * side), by + vec2(x, 0.62));
                        let at = |v: Vec2| (foot + tilt * (v * k)).to_pos2();
                        pen.shape(&rod(at(Vec2::ZERO), at(vec2(0.0, -1.1)), 0.1 * k), far, 0.9 * e);
                        pen.shape(&rod(at(vec2(-0.24, -0.82)), at(vec2(0.24, -0.82)), 0.1 * k), far, 0.9 * e);
                    } else {
                        pen.shape(&stone(by + vec2(x, 0.0), 0.22 * k, -0.1, 0.16 * k, 0.62), far, 0.9 * e);
                    }
                }
                let lines = |p: Vec<Pos2>| p.iter().map(|p| p.to_vec2()).collect::<Vec<_>>();
                pen.shape(&stone(by, w, -0.5, high, 0.62), c(64, 70, 84), e);
                pen.ring(&lines(stone(by, w, -0.5, high, 0.62)), 0.03, c(124, 132, 150), e);
                pen.ring(&lines(stone(by, w - 0.1, -0.48, high - 0.06, 0.56)), 0.016, c(40, 44, 54), e);
                pen.letter("R.I.P.", by + vec2(0.0, -0.6), 0.24 * k, 0.0, c(160, 168, 184), e);
                let top = -0.48 - high * 0.8;
                let crack = [(0.6, 0.0), (0.66, 0.16), (0.59, 0.3), (0.7, 0.48)].map(|(x, y)| by + vec2(x * w, top + y));
                pen.line(&crack, 0.018, c(32, 36, 44), e);
            }
            (Act::Grave, false) => {
                // (It is laid in the earth: clods fly, grass stands on the mound, a mist drifts over it
                // and a light wanders above.)
                let w = half + 0.34;
                for i in 0..14 {
                    let age = s - 0.03 - 0.03 * rnd(i + j, 241);
                    if age > 0.0 && age < 0.7 {
                        let at = vec2(across(i, 14) * w, 0.6) + vec2(1.1 * (rnd(i + j, 242) - 0.5), -1.6 - 0.8 * rnd(i, 243)) * age + vec2(0.0, 3.2 * age * age);
                        pen.shape(&circle(at.to_pos2(), 0.035 * k), c(110, 76, 46), e * (1.0 - smooth((age - 0.5) / 0.2)));
                    }
                }
                let (mid, radii) = (vec2(0.0, 0.8), vec2(w + 0.55, 0.26));
                pen.shape(&oval(mid, radii), c(56, 38, 26), e);
                let n = many(0.16);
                for i in 0..n {
                    let x = across(i, n) * (w + 0.3);
                    let y = mid.y - radii.y * (1.0 - (x / radii.x).powi(2)).max(0.0).sqrt();
                    let sway = 0.04 * (t * 2.2 + i as f32 * 1.3).sin();
                    for lean in [-0.05, 0.0, 0.06] {
                        pen.line(&[vec2(x + lean * 0.4, y + 0.03), vec2(x + lean + sway, y - 0.09 - 0.05 * rnd(i * 3 + j, 244))], 0.018, c(84, 140, 64), e);
                    }
                }
                for i in 0..4 {
                    let p = round(t * 0.1, i, 245);
                    let at = vec2((p * 2.0 - 1.0) * (w + 0.8), 0.52 + 0.07 * (t * 0.8 + i as f32 * 1.9).sin());
                    pen.halo(at, vec2(0.3, 0.04), vec2(1.15, 0.2), pale(c(200, 212, 234)), 0.3 * (PI * p).sin() * e);
                }
                let (lit, at) = (e * smooth((s - 0.3) / 0.4), vec2((half + 0.1) * (t * 0.7 + j as f32).sin(), -1.05 + 0.14 * (t * 1.9).sin()));
                pen.haze(at.to_pos2(), 0.03, 0.3, c(120, 255, 210), 0.55 * lit);
                pen.shape(&circle(at.to_pos2(), 0.035), c(226, 255, 246), lit);
            }
            (Act::Dead, true) => {
                // (A monitor's line: two beats, and then it runs flat.)
                let (from, to) = (-half - 0.62, half + 0.62);
                let (head, beats) = ((from + 2.6 * s).min(to), BEATS.map(|b| from + 2.6 * b));
                let y = |x: f32| beats.iter().map(|b| ecg(x - b)).sum::<f32>() * k;
                let (mut line, mut x) = (Vec::new(), from);
                while x < head {
                    line.push(vec2(x, y(x)));
                    x += if beats.iter().any(|b| (x - b).abs() < 0.3) { 0.006 } else { 0.05 };
                }
                line.push(vec2(head, y(head)));
                let green = if self.paper { c(24, 150, 74) } else { c(110, 255, 160) };
                pen.line(&line, 0.12, holo::a(green, 0.25), e);
                pen.line(&line, 0.035, green, e);
                pen.haze(vec2(head, y(head)).to_pos2(), 0.03, 0.3, green, 0.8 * e);
                for b in beats.into_iter().filter(|b| head > *b) {
                    pen.haze(vec2(b, -0.85 * k).to_pos2(), 0.05, 0.5, green, 0.6 * e * (-(head - b) / 2.6 * 6.0).exp());
                }
            }
            (Act::Dead, false) => {
                // (And something pale leaves it, upwards.)
                let q = (s - FLAT - 0.1) / 1.5;
                if (0.0..1.0).contains(&q) {
                    let at = vec2(0.12 * (t * 2.6).sin(), -0.35 - 1.2 * smooth(q));
                    pen.haze(at.to_pos2(), 0.05, 0.45, pale(c(210, 226, 255)), 0.4 * e * (1.0 - q));
                    pen.picture(GHOST, at, 0.46 * k, (1.0, 0.12 * (t * 2.0).sin()), [c(250, 252, 255), c(160, 180, 226)], 0.75 * e * smooth(q * 6.0) * (1.0 - q));
                }
            }
            (Act::Snake, _) => {
                // (It winds round the word, behind it and before it.)
                let (from, to) = (-half - 0.55, half + 0.35);
                let head = mix(from, to, smooth(s / 0.35));
                let mid = |x: f32| 0.5 * (x * 2.9 - t * 3.0).sin();
                let thick = |x: f32| 0.085 * k * smooth((x - from) / 0.9) + 0.012;
                let n = 90;
                let xs: Vec<f32> = (0..=n).map(|i| mix(from, to, i as f32 / n as f32)).filter(|x| *x <= head).collect();
                // (Going up it is behind, going down before.)
                for part in xs.chunk_by(|a, b| ((a * 2.9 - t * 3.0).cos() < 0.0) == ((b * 2.9 - t * 3.0).cos() < 0.0)) {
                    if part.len() < 2 || ((part[0] * 2.9 - t * 3.0).cos() < 0.0) != behind {
                        continue;
                    }
                    let last = part[part.len() - 1] + (to - from) / n as f32;
                    let line: Vec<Vec2> = part.iter().copied().chain([last.min(head)]).map(|x| vec2(x, mid(x) - thick(x))).collect();
                    pen.sheet(&line, |v| vec2(v.x, mid(v.x) + thick(v.x)), |v, foot| holo::a(holo::mix(if foot { c(20, 110, 50) } else { c(150, 226, 70) }, c(250, 230, 90), 0.75 * smooth((v.x * 26.0).sin() * 3.0 - 1.4)), e));
                }
                if ((head * 2.9 - t * 3.0).cos() < 0.0) == behind {
                    let (at, turn) = (vec2(head, mid(head)), (0.5 * 2.9 * (head * 2.9 - t * 3.0).cos()).atan() * 0.6);
                    let on = |x: f32, y: f32| at + Rot2::from_angle(turn) * vec2(x, y) * k;
                    let flick = 0.5 + 0.5 * (t * 14.0).sin();
                    pen.line(&[on(0.3, 0.0), on(0.42 + 0.1 * flick, 0.0), on(0.52 + 0.14 * flick, -0.07)], 0.018, c(240, 30, 60), e);
                    pen.line(&[on(0.42 + 0.1 * flick, 0.0), on(0.52 + 0.14 * flick, 0.07)], 0.018, c(240, 30, 60), e);
                    pen.picture(SNAKE, at, 0.95 * k, (1.0, turn), [c(170, 236, 80), c(24, 120, 54)], e);
                    pen.shape(&oval(on(0.16, -0.07), vec2(0.04, 0.035) * k), c(255, 230, 60), e);
                    pen.shape(&oval(on(0.165, -0.07), vec2(0.011, 0.032) * k), c(20, 20, 10), e);
                }
            }
            (Act::Shark, false) => {
                let p = round(t * 0.42, j, 198);
                let x = dir * mix(half + 0.5, -half - 0.5, p);
                let at = vec2(x, 0.1 + 0.07 * (x * 4.0 - t * 5.2).sin());
                pen.picture("M -34 14 C -18 -10 2 -36 32 -50 C 23 -26 25 -2 36 14 C 14 8 -14 8 -34 14", at, 0.95 * k, (-dir, -0.06 * dir), [c(166, 186, 208), c(70, 92, 122)], (smooth(p * 8.0) * (1.0 - smooth(p * 8.0 - 7.0))).min(1.0) * e);
            }
            (Act::Santa, true) => for i in 0..many(0.16) {
                let p = round(t * (0.4 + 0.2 * rnd(i, 199)), i, 200);
                let at = vec2((rnd(i + j, 201) * 2.0 - 1.0) * (half + 0.45) + 0.09 * (t * 1.7 + i as f32).sin(), -1.1 + 2.1 * p);
                pen.shape(&haze_ring(at.to_pos2(), 0.025 + 0.035 * rnd(i, 202)), WHITE, 0.9 * puff(p * 0.85) * e);
            },
            (Act::Santa, false) => {
                // (Its letters are striped like a candy cane, and it wears his cap.)
                let (Some(a), Some(b)) = ((pen.on)(Vec2::ZERO), (pen.on)(vec2(0.1, 0.0))) else { return };
                let (along, n) = ((b - a).normalized(), 30);
                let way = Rot2::from_angle(along.angle()) * Vec2::angled(-1.0);
                let gap = (self.wide + 0.8) / n as f32;
                let lines: Vec<(Pos2, Vec2)> = (0..n).map(|i| (a + along * ((i as f32 - (n - 1) as f32 / 2.0) * gap) * pen.em, way)).collect();
                let mark = pen.out.mark();
                pen.ghost(word, Vec2::ZERO, holo::a(if self.paper { c(255, 226, 226) } else { WHITE }, e));
                pen.out.cut(mark, &lines, &|code, p| if code.count_ones() % 2 == 0 { p } else { a });
                let x = (half - 0.36 * k).max(0.0);
                let (at, size, turn) = (vec2(x, word.top(x - 0.3 * k, x + 0.3 * k) - 0.06 + landing(s)), 0.85 * k, 0.16);
                pen.picture(CAP, at, size, (1.0, turn), [c(255, 74, 64), c(190, 6, 28)], e);
                pen.picture(CAP_BRIM, at, size, (1.0, turn), [WHITE, c(214, 224, 240)], e);
                pen.shape(&circle((at + Rot2::from_angle(turn) * vec2(0.78, -0.12) * size).to_pos2(), 0.125 * size), WHITE, e);
            }
            (Act::Hulk, true) => {
                for i in 0..9 {
                    // (The ground under it cracks.)
                    let (x, way) = (across(i, 9) * half * 0.95, across(i, 9));
                    let long = (0.35 + 0.4 * rnd(i + j, 203)) * smooth((s - 0.05) / 0.2);
                    let crack: Vec<Vec2> = (0..=5).map(|q| { let u = q as f32 / 5.0; vec2(x + way * 0.5 * u + 0.1 * (rnd(i * 7 + q + j, 204) - 0.5), 0.46 + long * u) }).collect();
                    pen.line(&crack, 0.03, self.other, 0.9 * e);
                }
                for i in 0..14 {
                    let (way, far) = (Vec2::angled(-PI * rnd(i + j, 205)), 1.5 * (1.0 - (-s * 3.5).exp()) * (0.5 + 0.6 * rnd(i, 206)));
                    let at = vec2(way.x * (half * 0.7 + far), way.y * far * 0.8 + 0.9 * s * s);
                    let turn = Rot2::from_angle(i as f32 + s * 5.0 * (rnd(i, 207) - 0.5));
                    pen.shape(&[vec2(-1.0, -0.5), vec2(0.4, -0.8), vec2(1.0, 0.3), vec2(-0.3, 0.8)].map(|v| (at + turn * v * 0.07).to_pos2()), c(128, 60, 190), (1.0 - smooth((s - 0.6) / 0.5)) * e);
                }
            }
            (Act::Hulk, false) => for i in 0..8 {
                let (x, age) = (across(i, 8) * (half + 0.1), (s - 0.03) / 0.5);
                if (0.0..1.0).contains(&age) {
                    pen.haze(vec2(x * (1.0 + 0.25 * age), 0.48 - 0.1 * age).to_pos2(), 0.03, 0.12 + 0.24 * age, self.other, 0.4 * (1.0 - age) * e);
                }
            },
            _ => {}
        }
    }
}
