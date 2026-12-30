//! The house where "Big Balls" is given: the mirrors and the ancestors on its walls, the musicians,
//! the footmen at its door, the fireworks over its roof, and its cat.
use super::ball::{arch, during, Eye, GOLD, SHINE};
use super::guests::Ball;
use super::*;

/// What the ancestors wear.
const COATS: [u32; 6] = [0x7A2032, 0x23305E, 0x3E6A4E, 0x5A3A78, 0x8A5A28, 0x2E6A78];

impl Art<'_> {
    /// A mirror under an arch on the wall at `x`: the lamps, the columns and the dancers of the other side, in panes.
    pub(super) fn mirror(&mut self, eye: &Eye, x: f32, z: f32) {
        let (t, gold) = (self.t, ink(GOLD));
        let (foot, half, spring, rise) = (0.9, 1.15, 4.3, 1.1);
        let wide = |y: f32| half * (1. - ((y - spring) / rise).clamp(0., 1.).powi(2)).sqrt();
        self.sheet(eye, 7, 14, |f, y| {
            let y = mix(foot, spring + rise, y);
            let c = if y < 1.9 { blend(ink(0x2C1610), ink(0x9A6440), y - foot) } else { blend(ink(0xA8705C), ink(0x2A1230), smooth((y - 1.9) / 3.2)) };
            ([x, y, z + (2. * f - 1.) * wide(y)], c)
        });
        // (What is seen in it goes the other way as the eye moves.)
        let shift = 0.2 * eye.at[0] + 0.12 * (0.13 * t).sin();
        let on = |q: f32, y: f32| eye.on([x, y, z + q]);
        for q in [-0.64, 0.58] {
            self.rail(eye, [[x, 1.8, z + q + 0.6 * shift], [x, spring + 0.5, z + q + 0.6 * shift]], 0.2, a(ink(0xF1E4D0), 0.34));
        }
        for k in 0..2 {
            let turn = 0.5 * t + 2.6 * k as f32 + z;
            let (q, gown) = (0.78 * turn.sin(), [0xC86A8A, 0x6A9AC8, 0xC8A85A, 0x7AB08A][(z as usize + k) % 4]);
            let c = a(ink(gown), 0.42 * (0.4 + 0.6 * turn.cos().abs()));
            self.shape([on(q - 0.24, 1.35).0, on(q - 0.05, 2.1).0, on(q + 0.05, 2.1).0, on(q + 0.24, 1.35).0], c);
            let (head, s) = on(q, 2.25);
            self.oval(head, v(0.06, 0.1) * s, a(ink(0xE8B890), 0.5));
        }
        let (lamp, s) = on(shift, 4.25);
        self.halo(lamp, Vec2::splat(1.05 * s), a(ink(0xFFD890), 0.75));
        for k in 0..9 {
            let d = Vec2::angled(TAU * k as f32 / 9. + 0.2 * t) * v(0.34, 0.09);
            self.dot(on(shift + d.x, 4.3 - d.y).0, 0.035 * s, ink(0xFFF6DC));
        }
        self.shape([on(-1., 1.2).0, on(-0.72, 1.).0, on(0.95, 3.7).0, on(0.95, 4.2).0], a(WHITE, 0.1));
        self.shape([on(-0.4, 1.).0, on(-0.28, 1.).0, on(0.95, 2.9).0, on(0.95, 3.1).0], a(WHITE, 0.1));
        let bar = blend(gold, BLACK, 0.3);
        for q in [-half / 3., half / 3.] {
            self.rail(eye, [[x, foot, z + q], [x, spring + 0.94 * rise, z + q]], 0.045, bar);
        }
        for y in [1.75, 2.6, 3.45, 4.3] {
            self.rail(eye, [[x, y, z - half], [x, y, z + half]], 0.045, bar);
        }
        let line: Vec<Pos2> = arch(0., foot, half, spring, rise).iter().map(|p| self.at(on(p.x, p.y).0)).collect();
        for (thick, c) in [(0.17, blend(gold, BLACK, 0.45)), (0.09, gold), (0.03, ink(SHINE))] {
            self.out.stroke(&line, false, thick * s * self.u, c);
        }
        let (top, s) = on(0., spring + rise + 0.12);
        self.dot(top, 0.16 * s, gold);
        self.dot(top - v(0.04, 0.05) * s, 0.07 * s, ink(SHINE));
    }

    /// An ancestor in a golden oval on the wall, whose eyes go with the dancers.
    pub(super) fn ancestor(&mut self, eye: &Eye, x: f32, z: f32, k: usize) {
        let t = self.t;
        let on = |p: Vec2| eye.on([x, 6.45 - p.y, z + p.x]).0;
        let disc = |art: &mut Self, at: Vec2, r: Vec2, c: Color32| {
            let line: Vec<Pos2> = (0..22).map(|i| art.at(on(at + Vec2::angled(TAU * i as f32 / 22.) * r))).collect();
            art.out.fill(&line, c);
        };
        let part = |art: &mut Self, points: &[(f32, f32)], c: Color32| {
            let line: Vec<Pos2> = points.iter().map(|p| art.at(on(v(p.0, p.1)))).collect();
            art.out.fill(&line, c);
        };
        let (gold, white, skin) = (ink(GOLD), ink(0xF4EEE2), ink([0xE8B48E, 0xF0C8A4, 0x9A6444][k % 3]));
        for (r, c) in [(v(0.48, 0.68), blend(gold, BLACK, 0.5)), (v(0.45, 0.65), gold), (v(0.38, 0.57), blend(gold, BLACK, 0.55)), (v(0.36, 0.55), ink(0x2E2A20))] {
            disc(self, Vec2::ZERO, r, c);
        }
        disc(self, v(0.02, -0.12), v(0.26, 0.35), ink(0x6A5638));
        let coat = ink(COATS[k % 6]);
        let low = (2..=10).map(|i| { let d = Vec2::angled(PI * i as f32 / 12.) * v(0.36, 0.55); (d.x, d.y) });
        let body: Vec<_> = [(0.12, 0.1), (0.27, 0.17)].into_iter().chain(low).chain([(-0.27, 0.17), (-0.12, 0.1)]).collect();
        part(self, &body, coat);
        part(self, &[(-0.09, 0.08), (0.09, 0.08), (0.05, 0.3), (0., 0.36), (-0.05, 0.3)], white);
        disc(self, v(0.17, 0.3), Vec2::splat(0.035), gold);
        // Their heads: a wig, a top hat, a tiara, a general's hat, a beard, a hat with a feather.
        let hair = ink([0xF4EEE2, 0x2A1A14, 0x8A4A24, 0x4A4440, 0xC8C4BE, 0x2A1810][k % 6]);
        let lady = matches!(k % 6, 2 | 5);
        if matches!(k % 6, 0 | 2 | 5) {
            disc(self, v(0., -0.13), v(0.2, 0.2), hair);
        }
        disc(self, v(0., -0.1), v(0.125, 0.17), skin);
        match k % 6 {
            0 => for s in [-1., 1.] { disc(self, v(0.14 * s, -0.02), v(0.06, 0.1), hair); },
            1 => {
                part(self, &[(-0.13, -0.21), (-0.14, -0.45), (0.14, -0.45), (0.13, -0.21)], ink(0x14121C));
                part(self, &[(-0.22, -0.2), (-0.2, -0.24), (0.2, -0.24), (0.22, -0.2)], ink(0x14121C));
            }
            2 => {
                disc(self, v(0., -0.36), v(0.09, 0.09), hair);
                part(self, &[(-0.11, -0.24), (-0.1, -0.31), (-0.05, -0.27), (0., -0.35), (0.05, -0.27), (0.1, -0.31), (0.11, -0.24)], ink(SHINE));
            }
            3 => {
                part(self, &[(-0.29, -0.17), (-0.14, -0.31), (0., -0.4), (0.14, -0.31), (0.29, -0.17), (0., -0.24)], ink(0x1A2244));
                part(self, &[(-0.29, -0.17), (0., -0.24), (0.29, -0.17), (0., -0.21)], gold);
            }
            4 => disc(self, v(0., 0.03), v(0.13, 0.13), hair),
            _ => {
                disc(self, v(0., -0.24), v(0.27, 0.07), ink(0x5A1A32));
                part(self, &[(0.08, -0.26), (0.18, -0.44), (0.3, -0.4), (0.2, -0.27)], white);
            }
        }
        let look = 0.026 * (0.55 * t + 0.4 * x + k as f32).sin();
        for s in [-1., 1.] {
            disc(self, v(0.052 * s, -0.115), v(0.032, 0.022), white);
            disc(self, v(0.052 * s + look, -0.115), v(0.015, 0.019), ink(0x1A1216));
        }
        if lady {
            disc(self, v(0., 0.), v(0.035, 0.016), ink(0xC0203A));
        } else {
            part(self, &[(-0.08, 0.01), (0., -0.03), (0.08, 0.01), (0., 0.)], blend(hair, ink(0x2A1A14), 0.4));
        }
    }

    /// Two musicians at each wall, on small platforms, and the notes that rise from them.
    pub(super) fn musicians(&mut self, eye: &Eye) {
        for (k, x, z) in [(0, -7.1, 7.6), (1, 7.1, 7.6), (2, -6.9, 4.5), (3, 6.9, 4.5)] {
            let (at, s) = eye.on([x, 0., z]);
            self.local(at, 0.0108 * s).musician(k);
        }
    }

    /// One of them, in centimetres above his feet: a violin, a trumpet, a harp, a double bass.
    fn musician(&mut self, k: usize) {
        let (t, way) = (self.t, if k % 2 == 0 { 1. } else { -1. });
        let (gold, wood, sleeve) = (ink(GOLD), ink(0x8A431C), ink(0x2A2C4E));
        self.oval(v(0., 10.), v(66., 17.), ink(0x2A0A14));
        self.oval(v(0., 4.), v(66., 17.), blend(gold, BLACK, 0.3));
        self.oval(v(0., 3.), v(62., 15.), ink(0x8A1C34));
        let beat = (2. * t + 0.7 * k as f32).sin();
        let arm = |art: &mut Self, points: [Vec2; 3], c: Color32| {
            art.line(points, 9., c);
            art.dot(points[2], 5.2, ink(0xFFF8EC));
        };
        let wear = |c: u32, hair: u32| [c, GOLD, hair, 0xF0C49C];
        match k {
            0 => {
                self.gentleman(Vec2::ZERO, wear(0x2A2C4E, 0x6A3A20), 0.6 * way, 0.2 * beat, false, 0.);
                let (at, turn) = (v(way * 25., -147.), Rot2::from_angle(-0.3 * way));
                let on = |x: f32, y: f32| at + turn * v(way * x, y);
                self.line([on(0., 0.), on(34., 0.)], 4., ink(0x2A140C));
                self.oval(on(-5., 0.), v(10., 8.4), wood);
                self.oval(on(7., 0.), v(8., 6.6), wood);
                self.oval(on(-6., -1.), v(6., 4.), blend(wood, ink(0xF0A050), 0.5));
                self.dot(on(36., 0.), 3., wood);
                let push = 15. * (5.4 * t).sin();
                let (low, high) = (on(4., 0.) + v(way * -7., 34. + push), on(4., 0.) + v(way * 7., -34. + push));
                self.line([low, high], 1.8, ink(0xF4E8D0));
                arm(self, [v(way * 18., -144.), v(way * 36., -120.), on(30., 3.)], sleeve);
                arm(self, [v(-way * 18., -144.), v(-way * 14., -116.), low], sleeve);
            }
            1 => {
                self.gentleman(Vec2::ZERO, wear(0x2A2C4E, 0x2A1A14), 0.6 * way, 0.2 * beat, false, 0.);
                let turn = Rot2::from_angle(-0.14 * way * (1. + beat));
                let on = |x: f32, y: f32| v(way * 12., -163.) + turn * v(way * x, y);
                self.line([on(0., 0.), on(54., 0.)], 3.4, gold);
                self.line([on(14., 0.), on(16., 9.), on(38., 9.)], 3., gold);
                self.shape([on(48., -1.8), on(58., -4.), on(66., -13.), on(66., 13.), on(58., 4.), on(48., 1.8)], gold);
                self.oval(on(66., 0.), v(4., 13.), ink(0x7A4412));
                arm(self, [v(-way * 14., -144.), v(way * 12., -124.), on(20., 7.)], sleeve);
                arm(self, [v(way * 18., -144.), v(way * 42., -128.), on(34., 7.)], sleeve);
            }
            2 => {
                self.lady(Vec2::ZERO, wear(0x6A4AA0, 0xE0B45A), 0.5 * way, 0.3 * beat, 0.);
                let on = |x: f32, y: f32| v(way * x, y);
                for i in 0..13 {
                    let f = i as f32 / 12.;
                    let hum = 0.7 * (31. * t + 3. * i as f32).sin();
                    self.line([on(mix(22., 60., f) + hum, mix(-132., -166., (PI * 0.5 * f).sin())), on(mix(24., 60., f), mix(-116., -6., f))], 1.1, a(ink(SHINE), 0.8));
                }
                self.line([on(18., -122.), on(40., -62.), on(64., 0.)], 9., blend(gold, BLACK, 0.3));
                self.line([on(64., 0.), on(64., -90.), on(63., -170.)], 7., gold);
                self.line([on(18., -122.), on(22., -142.), on(36., -146.), on(48., -162.), on(63., -170.)], 8., gold);
                self.dot(on(63., -176.), 6., ink(SHINE));
                for (s, phase) in [(-1., 0.), (1., 1.7)] {
                    let hand = on(mix(36., 48., 0.5 + 0.5 * (2.7 * t + phase).sin()), -104. - 8. * s);
                    arm(self, [v(s * 13., -128.), v(way * 20. + 4. * s, -104.), hand], ink(0xFFF8EC));
                }
            }
            _ => {
                self.gentleman(Vec2::ZERO, wear(0x2A2C4E, 0xC8C4BE), 0.5 * way, 0.2 * beat, false, 0.);
                let on = |x: f32, y: f32| v(way * (30. + x) - 0.08 * way * y, y);
                self.line([on(0., -100.), on(0., -178.)], 7., ink(0x2A140C));
                self.dot(on(0., -181.), 6., wood);
                for (y, r) in [(-38., v(31., 32.)), (-86., v(24., 24.))] {
                    self.oval(on(0., y), r + Vec2::splat(2.4), ink(0x32140A));
                    self.oval(on(0., y), r, wood);
                    self.halo(on(-6., y - 6.), 0.9 * r, a(ink(0xF0A050), 0.7));
                }
                for x in [-3., 0., 3.] {
                    self.line([on(x, -28.), on(0.6 * x, -176.)], 0.9, ink(0xF0E4CC));
                }
                let pull = 24. * (2.2 * t).sin();
                self.line([on(pull - 34., -54.), on(pull + 34., -58.)], 2., ink(0xF4E8D0));
                arm(self, [v(way * 18., -144.), v(way * 40., -146.), on(2., -152. + 10. * beat)], sleeve);
                arm(self, [v(-way * 18., -144.), v(-way * 20., -100.), on(pull - 32., -54.)], sleeve);
            }
        }
        for n in 0..2 {
            let f = (0.31 * t + 0.5 * n as f32 + 0.23 * k as f32).fract();
            let (at, c) = (v(way * 34. + 15. * (5. * f + k as f32).sin(), -186. - 84. * f), a(ink(SHINE), (PI * f).sin()));
            self.oval(at, v(6., 4.6), c);
            self.line([at + v(5., 0.), at + v(5., -22.), at + v(14., -15.)], 2.4, c);
        }
    }

    /// The footmen at the open doors, who bow as they swing.
    pub(super) fn footmen(&mut self, eye: &Eye) {
        let bow = smooth((self.t - 14.5) / 0.9);
        for side in [-1., 1.] {
            let (at, s) = eye.on([3.15 * side, 1.2, -1.2]);
            let mark = self.out.mark();
            self.local(at, 0.0108 * s).gentleman(Vec2::ZERO, [0xB01B34, GOLD, 0xF4EEE2, 0xF0C49C], -0.45 * side, 0., false, 0.);
            self.bow(mark, at - v(0., 1.05 * s), 0.5 * bow, -side);
        }
    }

    /// Bends who was drawn since `mark` at the hips.
    pub(super) fn bow(&mut self, mark: (usize, usize), hips: Vec2, by: f32, side: f32) {
        let hips = self.at(hips);
        self.out.cut(mark, &[], &|_, q| if q.y < hips.y { hips + (q - hips) * v(1., 1. - 0.42 * by) + v(0.12 * by * side, 0.) * (hips.y - q.y) } else { q });
    }

    /// Fireworks over the roofs: each of them a ball too.
    pub(super) fn fireworks(&mut self, h: Vec2) {
        const SHOW: [(f32, f32, f32, u32); 9] = [
            (2.2, 0.5, -0.62, 0xFFD45A), (3.9, -0.32, -0.8, 0xF0486A), (5.2, 0.76, -0.4, 0x4AB8F0), (6.7, -0.82, -0.3, 0x7ADB7A), (7.9, 0.42, -0.78, 0xC88AF0),
            (9.2, -0.4, -0.55, 0xFFD45A), (10.2, 0.7, -0.66, 0xF0486A), (11.4, -0.74, -0.72, 0x4AB8F0), (12.4, 0.5, -0.5, 0xFFFFFF),
        ];
        for (i, (from, x, y, c)) in SHOW.into_iter().enumerate() {
            let (since, at, c) = (self.t - from, v(x, y) * h, ink(c));
            if (-0.9..0.).contains(&since) {
                let low = v(0.7 * at.x, 0.06 * h.y);
                let on = |s: f32| { let q = 1. - (-(s.min(0.)) / 0.9).clamp(0., 1.).powi(2); low + (at - low) * q };
                self.line([on(since - 0.14), on(since - 0.07), on(since)], 2.6, a(ink(0xFFE8B0), 0.8));
            } else if (0. ..2.).contains(&since) {
                let q = since / 2.;
                let (r, fall) = (0.3 * h.y.min(1.2 * h.x) * (1. - (1. - q).powi(4)), v(0., 0.12 * h.y * q * q));
                self.halo(at, Vec2::splat(0.5 * h.y), a(c, 0.7 * (1. - 2.4 * q).max(0.)));
                for k in 0..64 {
                    let up = 1. - 2. * (k as f32 + 0.5) / 64.;
                    let d = v((2.4 * k as f32).cos() * (1. - up * up).sqrt(), up);
                    let glow = (1. - q).powf(1.2) * if q > 0.5 { 0.55 + 0.45 * (40. * since + 5. * (k + i) as f32).sin() } else { 1. };
                    let tip = at + d * r + fall;
                    self.line([at + d * r * mix(0.3, 0.84, smooth(2.2 * q)) + fall * 0.7, tip], 0.8 + 2. * (1. - q), a(blend(c, WHITE, (0.6 - 2. * q).max(0.)), 0.8 * glow));
                    self.dot(tip, 1.4 + 2.2 * (1. - q), a(blend(c, WHITE, 0.6), glow));
                }
            }
        }
    }

    /// The cat of the house looks out of all the balls, one of wool on its head. `r`: how large they are.
    pub(super) fn cat(&mut self, h: Vec2, r: f32) {
        let t = self.t;
        let up = during(t, 60.6, 64.3, 0.8);
        if up <= 0. {
            return;
        }
        let nod = 0.06 * (2.3 * t).sin();
        let mut cat = self.local(v(-0.36 * h.x, h.y - (3.5 * up - 0.7) * r), 0.024 * r);
        let turn = Rot2::from_angle(nod);
        let on = |x: f32, y: f32| turn * v(x, y);
        let (fur, soft, pink) = (ink(0x1C1822), ink(0x3A3446), ink(0xE88A9A));
        for s in [-1., 1.] {
            let twitch = if s > 0. { 7. * (0.9 * t).sin().powi(12) } else { 0. };
            cat.shape([on(s * 50., -8.), on(s * (46. + twitch), -74.), on(s * 9., -42.)], fur);
            cat.shape([on(s * 43., -18.), on(s * (42. + twitch), -60.), on(s * 19., -40.)], pink);
        }
        cat.oval(on(0., 60.), v(60., 60.), fur);
        cat.oval(on(0., 0.), v(58., 47.), fur);
        cat.halo(on(0., -16.), v(46., 26.), a(soft, 0.8));
        // (Its eyes are on the ball that hops over the words.)
        let (look, blink) = (v((1.7 * t).sin(), -0.7), smooth((((0.31 * t).fract() - 0.5).abs()) * 50.));
        for s in [-1., 1.] {
            let eye = on(s * 24., -6.);
            cat.oval(eye, v(16., 14.5 * blink + 0.8), ink(0xD6EE4A));
            if blink > 0.4 {
                cat.oval(eye + look * v(5., 4.), v(5.6, 11.), ink(0x0A080E));
                cat.dot(eye + look * v(5., 4.) + v(-3., -5.), 3., WHITE);
            }
            cat.oval(on(s * 9., 21.), v(12., 9.5), soft);
            for k in 0..3 {
                let y = 17. + 6. * k as f32;
                cat.line([on(s * 15., y), on(s * 44., y - 5. + 5. * k as f32), on(s * 72., y - 8. + 9. * k as f32 + 2. * (3. * t).sin())], 1.6, a(ink(0xF4EEE2), 0.85));
            }
        }
        cat.shape([on(-7., 9.), on(7., 9.), on(0., 17.)], pink);
        cat.ball(on(3. * (2.3 * t + 0.6).sin(), -84.), 42., Ball::Wool, [0.4 * nod, 0.3], 0., 1.);
        for s in [-1., 1.] {
            cat.oval(on(s * 46., 62.), v(19., 15.), soft);
        }
    }
}
