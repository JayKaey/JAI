//! "Drink": a tavern in the belly of a ship. The whole room rolls with the sea.
use super::*;

impl Art<'_> {
    pub(super) fn tavern(&mut self, h: Vec2) {
        let (t, Cues { free, peak, gaze, .. }) = (self.t, self.cues);
        let (wood, dark, amber) = (ink(0x8A5228), ink(0x140A05), ink(0xFFB84A));
        let roll = 0.026 * (0.62 * t).sin();
        let (mid, u) = (self.mid, self.u);
        let lamps: [Vec2; 2] = [-1., 1.].map(|side| v(side * 0.5 * h.x, -1.06 * h.y) + Vec2::angled(0.5 * PI - 3.4 * roll + 0.03 * (1.9 * t + side).sin()) * 0.5 * h.y);
        let flicker = 0.93 + 0.07 * (7. * t).sin() * (2.9 * t).cos();
        let light = move |p: Vec2| lamps.iter().map(|l| (-(p - *l).length_sq() / (0.62 * h.y * h.y)).exp()).sum::<f32>() * 0.85 * flicker + 0.09;
        // Planks along the wall.
        let rows = 11;
        for k in 0..rows {
            let (y0, y1) = ((-1.1 + 2.2 * k as f32 / rows as f32) * h.y, (-1.1 + 2.2 * (k + 1) as f32 / rows as f32) * h.y);
            let tone = 0.62 + 0.38 * rnd(k, 3);
            self.out.net(31, 4, &|x, y| {
                let p = v((2.2 * x - 1.1) * h.x, mix(y0, y1, y));
                let vein = 0.1 * (0.017 * p.x + 5. * rnd(k, 4) + 2. * (3. * y + 0.006 * p.x).sin()).sin();
                let edge = if y == 0. || y == 1. { 0.45 } else { 1. };
                (mid + p * u, blend(dark, wood, ((tone + vein) * edge * light(p)).clamp(0., 1.)))
            });
            for i in 0..5 {
                let x = (-1. + 0.5 * i as f32 + 0.4 * rnd(i + 7 * k, 5)) * h.x;
                self.line([v(x, y0), v(x, y1)], 2.4, a(dark, 0.7));
                for side in [-9., 9.] {
                    self.dot(v(x + side, 0.5 * (y0 + y1)), 2.6, ink(0x1C120C));
                }
            }
        }
        let s = (h.y / 500.).min(h.x / 420.);
        // Portholes: the sea stays level, the ship does not. A small yellow friend swims past.
        for (k, side) in [(0, -1.), (1, 1.)] {
            let (at, r) = (v(side * 0.8 * h.x, -0.3 * h.y), 0.21 * h.y.min(1.1 * h.x));
            self.porthole(at, r, roll, k);
        }
        // The beam overhead, what hangs from it, and bottles on a shelf.
        self.wash(v(0., -0.95 * h.y), v(2.2 * h.x, 0.16 * h.y), ink(0x4A2A14), ink(0x1A0E07));
        self.line([v(-1.1 * h.x, -0.87 * h.y), v(1.1 * h.x, -0.87 * h.y)], 2.6, a(amber, 0.35));
        let shelf = -0.52 * h.y;
        self.wash(v(0., shelf + 7. * s), v(0.62 * h.x, 14. * s), ink(0x6A3E1E), dark);
        for i in 0..9 {
            let x = (i as f32 - 4.) * 0.066 * h.x;
            let c = [ink(0x3E8A4E), ink(0x8A3A1E), ink(0xC88A2A), ink(0x2E6A8A), ink(0x6A2A5A)][i % 5];
            let tall = 58. + 26. * rnd(i, 8);
            let foot = v(x, shelf);
            self.box_at(foot - v(0., 0.33 * tall) * s, v(25., 0.66 * tall) * s, 5. * s, blend(c, BLACK, 0.35));
            self.box_at(foot - v(0., 0.8 * tall) * s, v(8.4, 0.44 * tall) * s, 2. * s, blend(c, BLACK, 0.35));
            self.rect(foot - v(0., 1.03 * tall) * s, v(9., 7.) * s, ink(0xC89A5A));
            self.line([foot - v(8., 0.12 * tall) * s, foot - v(8., 0.55 * tall) * s], 3. * s, a(WHITE, 0.5));
            self.rect(foot - v(-1., 0.3 * tall) * s, v(17., 15.) * s, a(ink(0xE8D2A0), 0.85));
        }
        // Barrels in both corners.
        for side in [-1., 1.] {
            for (x, y, r) in [(0.9, 0.62, 1.), (0.66, 0.68, 0.86), (0.82, 0.24, 0.8)] {
                let at = v(side * x * h.x, y * h.y);
                self.barrel(at, 118. * r * s, light(at - v(0., 0.3 * h.y)));
            }
        }
        for (k, lamp) in lamps.into_iter().enumerate() {
            let hook = v([-0.5, 0.5][k] * h.x, -0.9 * h.y);
            self.line([hook, lamp - v(0., 40. * s)], 3. * s, ink(0x1A100A));
            self.halo(lamp, Vec2::splat(0.6 * h.y), a(ink(0xFF9A2E), 0.34 * flicker));
            self.halo(lamp, Vec2::splat(120. * s), a(ink(0xFFE0A0), 0.55 * flicker));
            self.shape([lamp + v(-17., -28.) * s, lamp + v(17., -28.) * s, lamp + v(23., 28.) * s, lamp + v(-23., 28.) * s], a(ink(0xFFD88A), 0.75));
            self.flame(lamp + v(0., 23.) * s, 8. * s, 36. * s, k);
            for x in [-1., 0., 1.] {
                self.line([lamp + v(x * 17., -28.) * s, lamp + v(x * 23., 28.) * s], 3. * s, ink(0x2A1A10));
            }
            self.shape([lamp + v(-24., -28.) * s, lamp + v(0., -46.) * s, lamp + v(24., -28.) * s], ink(0x2A1A10));
            self.box_at(lamp + v(0., 32.) * s, v(56., 9.) * s, 3. * s, ink(0x2A1A10));
        }
        // The captain, the table, and everybody's tankard.
        let big = s * mix(0.62, 1.02, free);
        let table = mix(0.84, 0.88, free) * h.y;
        self.halo(v(0., table - 150. * big), v(380., 300.) * big, a(ink(0xFF9A2E), 0.3));
        self.local(v(0., table), big).captain(peak, gaze);
        self.out.net(33, 4, &|x, y| {
            let p = v((2.2 * x - 1.1) * h.x, mix(table, 1.12 * h.y, y));
            let vein = 0.12 * (0.021 * p.x + 3. * (2. * y).sin()).sin();
            (mid + p * u, blend(dark, ink(0xA8642E), ((0.72 - 0.5 * y + vein) * (0.45 + 0.9 * light(p - v(0., 0.7 * h.y)))).clamp(0., 1.)))
        });
        self.line([v(-1.1 * h.x, table), v(1.1 * h.x, table)], 4. * s, ink(0xE8A45A));
        // They meet over the table on every second bar of the chorus.
        let cheer = peak * smooth(1.6 * (2.1 * t).sin() + 0.2);
        for side in [-1., 1.] {
            let rest = v(side * (300. * big).min(0.56 * h.x), table + 16. * s);
            let up = v(side * 66. * big, table - 30. * big);
            let hand = rest + (up - rest) * cheer - v(0., 70. * big * (PI * cheer).sin());
            let wrist = hand + v(side * 98., -56.) * big;
            let (far, bend) = (wrist + v(side * 300. * big, 1.16 * h.y - wrist.y), wrist + v(side * 190., 70.) * big);
            let arm = |f: f32| far * (1. - f).powi(2) + bend * (2. * f * (1. - f)) + wrist * f * f;
            self.limb(15, arm, |f| mix(60., 27., f) * big, if side < 0. { [ink(0x4A8AA0), ink(0x0E222C)] } else { [ink(0xB05A2E), ink(0x2E120A)] });
            self.limb(4, |f| arm(0.84 + 0.12 * f), |_| 34. * big, [ink(0xF6ECD4), ink(0x7A6A50)]);
            self.local(hand, big).tankard(-side * 0.24 * cheer, side);
        }
        let clink = v(0., table - 165. * big);
        for i in 0..22 {
            let f = ((2.1 * t / TAU).fract() * 3.4 - 0.72 + 0.1 * rnd(i, 14)).clamp(0., 1.);
            let d = Vec2::angled(-0.5 * PI + 1.7 * (rnd(i, 15) - 0.5)) * (120. + 130. * rnd(i, 16));
            let p = clink + (d * f + v(0., 250. * f * f)) * big;
            self.dot(p, (3. + 5. * rnd(i, 17)) * big * (1. - 0.5 * f), a(if i % 3 == 0 { ink(0xFFF6DC) } else { ink(0xF2A83A) }, peak * (PI * f).sin()));
        }
        // (Everything so far rolls, a breath larger than the screen.)
        let turn = Rot2::from_angle(roll);
        self.out.sway(&move |p| mid + turn * (p - mid) * 1.06);
        self.halo(v(0., -0.02 * h.y), h * v(0.95, 0.42), a(ink(0x0C0502), 0.6 * (1. - free)));
    }

    fn porthole(&mut self, at: Vec2, r: f32, roll: f32, k: usize) {
        let t = self.t;
        let brass = [ink(0x4A2E10), ink(0xF2C46A)];
        self.dot(at, 1.26 * r, brass[0]);
        let (mid, u) = (self.mid, self.u);
        self.out.net(49, 3, &|x, y| {
            let d = Vec2::angled(TAU * x);
            let shine = (0.5 - 0.5 * (d.y + 0.4 * d.x)).clamp(0., 1.);
            (mid + (at + d * r * mix(1.03, 1.22, y)) * u, blend(brass[0], brass[1], shine * (0.45 + 0.55 * (PI * y).sin())))
        });
        for i in 0..8 {
            let p = at + Vec2::angled(TAU * (i as f32 + 0.5) / 8.) * 1.125 * r;
            self.dot(p, 0.055 * r, brass[0]);
            self.dot(p - v(0.012, 0.015) * r, 0.03 * r, brass[1]);
        }
        let mark = self.out.mark();
        self.out.net(9, 9, &|x, y| (mid + (at + v(2. * x - 1., 2. * y - 1.) * r) * u, blend(ink(0x0A1A30), ink(0x4A86A8), smooth(1.7 * y))));
        self.dot(at + v(-0.3, -0.45) * r, 0.17 * r, ink(0xF4F2DC));
        self.halo(at + v(-0.3, -0.45) * r, Vec2::splat(0.7 * r), a(ink(0xA8C8E0), 0.5));
        let level = Rot2::from_angle(-2.6 * roll);
        for (i, c) in [ink(0x2A6A80), ink(0x174A60), ink(0x0C2E42)].into_iter().enumerate() {
            let i = i as f32;
            if i == 1. {
                // The duck rides between two waves.
                let x = ((0.055 * t + 0.4 * k as f32).fract() * 4. - 2.) * r;
                let y = (0.2 + 0.05 * (x / r * 5. + 1.3 * t).sin()) * r;
                self.duck(at + level * v(x, y - 0.05 * r), 0.34 * r / 100., 0.12 * (1.3 * t + x / r * 5.).cos());
            }
            self.out.net(25, 2, &|x, y| {
                let px = 2.4 * x - 1.2;
                let wave = 0.05 * (px * (5. + 2. * i) + (1.3 + 0.4 * i) * t).sin() + 0.022 * (px * 13. - 2.1 * t + i).sin();
                let p = v(px, mix(0.1 + 0.2 * i + wave, 1.4, y));
                (mid + (at + level * p * r) * u, blend(c, WHITE, if y == 0. { 0.32 } else { 0. }))
            });
        }
        let centre = self.at(at);
        self.out.keep(mark, &|p| r * u - (p - centre).length());
        self.part("M -60 -34 C -50 -66 -20 -82 10 -80 C -20 -66 -38 -46 -46 -22", at, 0., Vec2::splat(0.0105 * r), [-82., -22.], [a(WHITE, 0.42), a(WHITE, 0.08)]);
    }

    fn duck(&mut self, at: Vec2, s: f32, turn: f32) {
        let one = Vec2::splat(s);
        self.part("M -92 -34 C -70 -20 -52 -22 -34 -26 C -8 -30 10 -30 26 -26 C 60 -20 66 6 48 26 C 30 40 -40 42 -64 24 C -84 8 -92 -12 -92 -34", at, turn, one, [-34., 38.], [ink(0xFFE24A), ink(0xD88A10)]);
        self.part("M 4 -30 C -6 -70 20 -92 46 -88 C 76 -84 82 -46 58 -28 C 40 -16 14 -18 4 -30", at, turn, one, [-88., -22.], [ink(0xFFEE7A), ink(0xEAA41A)]);
        self.part("M 72 -62 C 88 -64 100 -58 104 -52 C 96 -44 82 -44 72 -46", at, turn, one, [-64., -44.], [ink(0xFF9A3A), ink(0xD8541A)]);
        self.dot(at + Rot2::from_angle(turn) * v(54., -64.) * s, 6.4 * s, BLACK);
    }

    /// Lying on its side: staves, hoops and the tap in its lid.
    fn barrel(&mut self, at: Vec2, r: f32, light: f32) {
        let (dark, wood, iron) = (ink(0x120904), ink(0xA8683A), ink(0x5A5450));
        let light = (1.5 * light).clamp(0.34, 1.);
        self.halo(at + v(0., 1. * r), v(1.2, 0.2) * r, a(BLACK, 0.6));
        self.dot(at, r, blend(dark, iron, 0.8 * light));
        self.dot(at, 0.93 * r, blend(dark, wood, 0.62 * light));
        self.dot(at, 0.83 * r, blend(dark, wood, 0.42 * light));
        for i in 0..9 {
            let x = -0.72 * r + 0.18 * r * i as f32;
            let y = (0.66 * r * r - x * x).max(0.).sqrt();
            self.line([at + v(x, -y), at + v(x, y)], 0.022 * r, a(dark, 0.7));
            self.line([at + v(x + 0.03 * r, -y), at + v(x + 0.03 * r, y)], 0.014 * r, a(wood, 0.35 * light));
        }
        self.box_at(at + v(0., 0.02 * r), v(1.58, 0.2) * r, 0.03 * r, blend(dark, wood, 0.55 * light));
        self.dot(at + v(0., 0.42 * r), 0.1 * r, iron);
        self.line([at + v(0., 0.42 * r), at + v(0., 0.6 * r)], 0.09 * r, iron);
        self.line([at + v(-0.12 * r, 0.36 * r), at + v(0.12 * r, 0.36 * r)], 0.06 * r, blend(iron, WHITE, 0.4));
        self.part("M -80 -20 C -70 -62 -34 -84 0 -84 C -30 -74 -58 -52 -66 -16", at, 0., Vec2::splat(0.01 * r), [-84., -16.], [a(ink(0xFFC47A), 0.55 * light), a(ink(0xFFC47A), 0.05)]);
    }

    /// Full to the brim, and over it. `side` says where its handle is and whose hand holds it.
    fn tankard(&mut self, tilt: f32, side: f32) {
        let t = self.t;
        let (dark, wood, iron) = (ink(0x1C0E06), ink(0xC47C3E), ink(0x9A948E));
        let turn = Rot2::from_angle(tilt);
        let on = |x: f32, y: f32| turn * v(x, y);
        self.line([on(side * 48., -96.), on(side * 86., -92.), on(side * 86., -40.), on(side * 46., -28.)], 13., iron);
        self.part("M -50 0 L -44 -122 L 44 -122 L 50 0 C 30 8 -30 8 -50 0", Vec2::ZERO, tilt, Vec2::splat(1.), [-122., 6.], [wood, ink(0x4A2410)]);
        for i in 0..6 {
            let x = -33. + 13.2 * i as f32;
            self.line([on(x * 0.92, -120.), on(x * 1.04, 3.)], 2.4, a(dark, 0.6));
        }
        self.line([on(-34., -112.), on(-37., -8.)], 6., a(ink(0xFFD49A), 0.4));
        for y in [-100., -20.] {
            self.line([on(-47., y), on(0., y + 5.), on(47., y)], 12., ink(0x4A4642));
            self.line([on(-47., y - 2.), on(0., y + 3.), on(47., y - 2.)], 4., iron);
        }
        for i in 0..15 {
            // The foam breathes.
            let f = i as f32 / 14.;
            let r = 13. + 7. * rnd(i, 20) + 1.6 * (2. * t + i as f32).sin();
            self.dot(on(mix(-46., 46., f), -125. - 9. * (PI * f).sin() - 9. * rnd(i, 21)), r, blend(ink(0xF6E4BC), WHITE, rnd(i, 22)));
        }
        let drip = (0.23 * t + 0.4 * side).fract();
        self.line([on(-34., -122.), on(-36., -122. + 62. * smooth(drip))], 11., ink(0xFFF2D4));
        self.dot(on(-36., -122. + 62. * smooth(drip)), 7., WHITE);
        // The hand round the handle.
        for i in 0..4 {
            self.line([on(side * 72., -90. + 16. * i as f32), on(side * 100., -88. + 16. * i as f32)], 15., blend(ink(0xE0A274), ink(0x6A3A20), 0.12 * i as f32));
        }
    }

    fn captain(&mut self, peak: f32, gaze: f32) {
        let t = self.t;
        let (black, gold, coat) = (ink(0x0C0608), ink(0xF2C25A), ink(0xB4241E));
        let (skin, shade) = (ink(0xE8A878), ink(0x7A3E22));
        let sway = 0.05 * (1.25 * t).sin();
        let turn = Rot2::from_angle(sway);
        let on = |x: f32, y: f32| turn * v(x, y);
        let put = |art: &mut Self, path: &'static str, side: f32, heights: [f32; 2], colours: [Color32; 2]| art.part(path, Vec2::ZERO, sway, v(side, 1.), heights, colours);
        for side in [-1., 1.] {
            put(self, "M 0 -196 C 46 -196 96 -184 126 -154 C 150 -110 158 -40 162 30 L 0 30", side, [-196., 30.], [coat, ink(0x3A0808)]);
            put(self, "M 92 -180 C 118 -186 146 -168 152 -146 C 136 -136 108 -140 90 -152", side, [-184., -138.], [ink(0xFFE9A0), ink(0xA86A1E)]);
            for i in 0..6 {
                self.line([on(side * (98. + 9. * i as f32), -148.), on(side * (99. + 10. * i as f32), -130.)], 5., gold);
            }
            put(self, "M 18 -190 L 58 -182 L 46 -60 L 26 30 L 12 30", side, [-190., 30.], [ink(0x4A2A3A), black]);
            for i in 0..5 {
                self.dot(on(side * 44., -150. + 34. * i as f32), 6.4, gold);
            }
        }
        put(self, "M -20 -196 L 20 -196 L 22 30 L -22 30", 1., [-196., 30.], [ink(0xF2EBDC), ink(0x8A8070)]);
        // His head bobs with the song.
        let nod = v(3. * gaze, 4. * (2.5 * t).sin() * (0.3 + 0.7 * peak));
        let tilt = sway + 0.05 * (1.25 * t + 0.8).sin();
        let mut face = self.local(on(0., -262.) + nod, 1.);
        let head = Rot2::from_angle(tilt);
        let q = |x: f32, y: f32| head * v(x, y);
        let one = Vec2::splat(1.);
        for side in [-1., 1.] {
            // Hair and the two long braids of his beard.
            face.part("M 34 -46 C 66 -40 74 0 68 44 C 58 60 44 50 38 30", Vec2::ZERO, tilt, v(side, 1.), [-46., 56.], [ink(0x4A2A18), black]);
            for i in 0..5 {
                let f = i as f32;
                face.dot(q(side * (26. + 2.4 * f), 78. + 15. * f + 2. * (2. * t + f).sin()), 11.5 - 1.2 * f, if i == 3 { gold } else { blend(ink(0x6A3C1E), black, 0.1 * f) });
            }
            face.rim(q(side * 48., 14.), Vec2::splat(9.), 3.4, gold);
        }
        face.part("M 0 -56 C 40 -56 50 -24 46 6 C 42 36 22 54 0 56 W", Vec2::ZERO, tilt, one, [-56., 56.], [skin, shade]);
        face.part("M 0 8 C 14 2 34 2 50 -8 C 60 30 48 74 26 88 C 14 98 6 98 0 96 W", Vec2::ZERO, tilt, one, [-8., 98.], [ink(0x7A4622), ink(0x24120A)]);
        let laugh = 5. + 15. * peak * (0.55 + 0.45 * (5. * t).sin().abs());
        face.part("M 0 22 C 12 20 22 22 28 26 C 24 62 10 74 0 74 W", Vec2::ZERO, tilt, v(1., 0.3 + 0.045 * laugh), [22., 74.], [ink(0x3A0C0C), ink(0xA83A3A)]);
        face.shape([q(-22., 9. + 0.4 * laugh), q(0., 7. + 0.4 * laugh), q(22., 9. + 0.4 * laugh), q(18., 14. + 0.5 * laugh), q(0., 13. + 0.5 * laugh), q(-18., 14. + 0.5 * laugh)], ink(0xF6EED2));
        face.rect(q(-9., 11. + 0.5 * laugh), v(7., 8.), gold);
        face.part("M 0 6 C 14 -2 32 0 46 16 C 32 18 14 20 0 12 W", Vec2::ZERO, tilt, one, [-2., 20.], [ink(0x8A5228), ink(0x3A1E10)]);
        face.part("M 0 -20 C 10 -18 17 -4 15 4 C 11 11 5 10 0 10 W", Vec2::ZERO, tilt, one, [-20., 10.], [ink(0xF0926A), ink(0xA8442A)]);
        // One eye, one patch.
        face.line([q(-50., -34.), q(-6., -20.), q(48., -46.)], 5., black);
        face.part("M -34 -28 L -4 -24 C -6 -6 -18 0 -26 -4 C -34 -10 -36 -20 -34 -28", Vec2::ZERO, tilt, one, [-28., 0.], [ink(0x2A2024), black]);
        let blink = smooth(((0.21 * t).fract() - 0.5).abs() * 60.);
        face.oval(q(20., -16.), v(11., 9. * blink + 0.6), ink(0xFFFBEC));
        face.dot(q(20. + 4. * gaze, -15.), 4.6 * blink.max(0.2), ink(0x1E3A4A));
        face.line([q(6., -30.), q(20., -36.), q(36., -29.)], 7., ink(0x4A2A18));
        // The hat, with the bones of somebody who drank too little.
        face.part("M 0 -66 C 40 -66 56 -54 58 -38 L 0 -44 W", Vec2::ZERO, tilt, one, [-66., -38.], [ink(0xE23A2E), ink(0x7A1414)]);
        face.part("M 0 -122 C 40 -118 60 -90 118 -84 C 104 -54 60 -44 0 -56 W", Vec2::ZERO, tilt, one, [-122., -48.], [ink(0x3A2C36), black]);
        for side in [-1., 1.] {
            face.line([q(0., -122.), q(side * 34., -114.), q(side * 70., -92.), q(side * 117., -84.), q(side * 88., -60.), q(side * 50., -51.), q(0., -56.)], 4.4, gold);
        }
        face.oval(q(0., -92.), v(15., 13.), ink(0xF6F0DC));
        face.rect(q(0., -78.), v(14., 9.), ink(0xF6F0DC));
        for side in [-1., 1.] {
            face.dot(q(side * 5.6, -92.), 4., black);
            face.line([q(side * -26., -76.), q(side * 26., -66.)], 5., ink(0xF6F0DC));
            face.line([q(side * 3., -80.), q(side * 3., -74.)], 1.6, black);
        }
    }
}
