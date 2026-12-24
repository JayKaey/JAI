//! The castle laboratory and the farm at dusk.
use super::*;

impl Art<'_> {
    /// "Dr. Stein": the night his patient opens its eyes.
    pub(super) fn laboratory(&mut self, h: Vec2) {
        let (t, Cues { free, peak, gaze, .. }) = (self.t, self.cues);
        let (stone, dark, slime, violet) = (ink(0x2C4440), ink(0x050A0B), ink(0x6CFF5A), ink(0xA04BFF));
        let floor = 0.66 * h.y;
        // A wall of old stone, lit from the coils and the glass.
        let (mid, u) = (self.mid, self.u);
        self.out.net(25, 15, &|x, y| {
            let p = v(2. * x - 1., 2. * y - 1.) * h;
            let near = |at: Vec2, r: f32| (-(p - at).length_sq() / (r * r)).exp();
            let c = blend(dark, stone, 0.32 + 0.5 * near(v(0., 0.4 * h.y), 0.8 * h.y));
            let c = blend(c, slime, 0.22 * near(v(-0.75 * h.x, 0.5 * h.y), 0.5 * h.y));
            (mid + p * u, blend(c, violet, 0.3 * near(v(0.78 * h.x, 0.1 * h.y), 0.7 * h.y)))
        });
        let row = 0.105 * h.y;
        for k in 0..((h.y + floor) / row) as usize + 1 {
            let y = -h.y + row * k as f32;
            self.line([v(-h.x, y), v(h.x, y)], 2., a(dark, 0.6));
            let wide = 2.1 * row;
            for i in 0..(2. * h.x / wide) as usize + 2 {
                let x = -h.x + wide * (i as f32 + 0.5 * (k % 2) as f32) - 0.3 * wide * rnd(i + 31 * k, 3);
                self.line([v(x, y), v(x, y + row)], 2., a(dark, 0.6));
                if rnd(i + 17 * k, 5) < 0.2 {
                    self.rect(v(x + 0.5 * wide, y + 0.5 * row), v(0.9 * wide, 0.86 * row), a(blend(stone, dark, rnd(i, k as u32)), 0.35));
                }
            }
        }
        // The storm in the window.
        let bolt = (1. - ((0.29 * t).fract() / 0.09)).clamp(0., 1.).powi(2);
        for side in [-1., 1.] {
            let (at, r) = (v(side * 0.56 * h.x, -0.46 * h.y), v(0.13 * h.x.min(1.5 * h.y), 0.36 * h.y));
            let arch = |grow: f32| -> [Vec2; 21] {
                std::array::from_fn(|i| match i {
                    0 => at + v(-(r.x + grow), r.y + grow),
                    20 => at + v(r.x + grow, r.y + grow),
                    _ => at + v(0., r.x - r.y) + Vec2::angled(PI + PI * (i - 1) as f32 / 18.) * (r.x + grow),
                })
            };
            self.shape(arch(17.), blend(stone, dark, 0.7));
            self.shape(arch(6.), dark);
            self.shape(arch(0.), blend(ink(0x182A44), ink(0xC9D8FF), 0.75 * bolt));
            for i in 0..5 {
                let f = (rnd(i, 7) + 0.02 * t).fract();
                self.halo(at + v((2. * f - 1.) * 0.6, rnd(i, 9) - 0.9) * r, v(0.6, 0.12) * r, a(blend(ink(0x070C16), ink(0x8A9CD0), bolt), 0.7));
            }
            if bolt > 0.02 && (side < 0.) == ((0.29 * t) as usize % 2 == 0) {
                let points = storm::jag(at + v(-0.3, -0.85) * r, at + v(0.35, 0.8) * r, 17, 22., (0.29 * t) as usize);
                self.tube(&points, 2.6, ink(0xE8EEFF), bolt);
            }
            for x in [-0.33, 0.33] {
                self.line([at + v(x * r.x, -r.y), at + v(x * r.x, r.y)], 5., dark);
            }
            for y in [-0.25, 0.35] {
                self.line([at + v(-r.x, y * r.y), at + v(r.x, y * r.y)], 5., dark);
            }
        }
        self.wash(v(0., 0.5 * (floor + h.y)), v(2. * h.x, h.y - floor), ink(0x14201F), dark);
        self.line([v(-h.x, floor), v(h.x, floor)], 4., dark);
        let s = (h.y / 500.).min(h.x / 520.);
        // Two coils, and what jumps from them to him.
        let grow = mix(0.62, 1.05, free);
        let at = v(0., h.y * mix(0.98, 0.92, free));
        let side_x = (0.6 * h.x).max(260. * s * grow);
        for side in [-1., 1.] {
            let foot = v(side * side_x, floor + 0.2 * h.y);
            let ball = foot - v(0., 0.52 * h.y);
            self.shape([foot + v(-46., 0.) * s, foot + v(46., 0.) * s, foot + v(34., -30.) * s, foot + v(-34., -30.) * s], ink(0x141B1C));
            self.rect(foot - v(0., 0.27 * h.y), v(30. * s, 0.46 * h.y), ink(0x1C1410));
            for i in 0..19 {
                let y = foot.y - 34. * s - 0.4 * h.y * i as f32 / 18.;
                self.oval(v(foot.x, y), v(24. * s, 6. * s), blend(ink(0x3A1A0C), ink(0xE0803A), 0.5 + 0.4 * (i as f32 * 0.9 - 3. * t).sin()));
            }
            let live = 0.45 + 0.55 * peak;
            self.halo(ball, Vec2::splat(150. * s), a(violet, 0.6 * live));
            self.oval(ball, v(46., 17.) * s, ink(0x9FB0B4));
            self.oval(ball - v(6., 5.) * s, v(30., 6.) * s, ink(0xF0F8F6));
            let bolt = at + v(side * 76., -116.) * s * grow;
            self.arc(ball, bolt, if side < 0. { 3 } else { 11 }, blend(violet, ink(0xB8C8FF), 0.4), 3. * s, 0.35 + 0.65 * peak);
        }
        self.local(v(-0.8 * h.x, floor + 0.26 * h.y), 1.15 * s).glassware();
        let doc = v((0.79 * h.x).min(0.6 * h.x + 220. * s), h.y);
        self.local(doc, 0.98 * s * mix(0.9, 1.1, free)).doctor(peak);
        self.halo(at - v(0., 190. * s * grow), v(330., 330.) * s * grow, a(slime, 0.26 + 0.2 * peak));
        self.local(at, s * grow).creature(peak, gaze);
        self.mist(h, [0.96 * h.y, 0.09 * h.y, 0.03], 8, a(ink(0x9FE8B0), 0.14), 60);
        self.halo(v(0., -0.02 * h.y), h * v(0.95, 0.42), a(ink(0x030807), 0.5 * (1. - free)));
    }

    /// Flasks that bubble on a bench, and a pumpkin that lights it.
    fn glassware(&mut self) {
        let t = self.t;
        let (glass, slime, violet, orange) = (ink(0xBFE8E0), ink(0x6CFF5A), ink(0xB45CFF), ink(0xFF8A1E));
        self.rect(v(0., 24.), v(330., 24.), ink(0x2A1A10));
        self.rect(v(0., 13.), v(330., 4.), ink(0x6A4426));
        for x in [-140., 140.] {
            self.rect(v(x, 80.), v(20., 100.), ink(0x1A0F09));
        }
        for (x, colour, shape, level) in [(-92., slime, 0, -58.), (4., violet, 1, -52.)] {
            let at = v(x, 11.);
            let (path, fill): (&'static str, &'static str) = if shape == 0 {
                ("M -11 -120 L 11 -120 L 11 -74 L 46 -8 C 48 0 44 0 40 0 L -40 0 C -44 0 -48 0 -46 -8 L -11 -74", "M -24 -52 L 24 -52 L 44 -8 C 46 -2 42 -2 38 -2 L -38 -2 C -42 -2 -46 -2 -44 -8")
            } else {
                ("M -9 -122 L 9 -122 L 9 -82 C 34 -76 44 -56 44 -40 C 44 -14 24 0 0 0 C -24 0 -44 -14 -44 -40 C -44 -56 -34 -76 -9 -82", "M -42 -46 L 42 -46 C 44 -18 24 -2 0 -2 C -24 -2 -44 -18 -42 -46")
            };
            self.halo(at + v(0., -36.), v(130., 110.), a(colour, 0.42));
            self.part(path, at, 0., Vec2::splat(1.), [-120., 0.], [a(glass, 0.34), a(glass, 0.2)]);
            self.part(fill, at, 0., Vec2::splat(1.), [-54., 0.], [blend(colour, WHITE, 0.45), blend(colour, BLACK, 0.35)]);
            for i in 0..9 {
                let f = (t * (0.4 + 0.5 * rnd(i, 3)) + rnd(i, 5)).fract();
                let p = at + v((rnd(i, 7) - 0.5) * 52. * (1. - 0.4 * f), mix(-6., level, f));
                self.rim(p, Vec2::splat(2. + 3.4 * rnd(i, 9)), 1.4, a(WHITE, 0.8 * (1. - f)));
            }
            self.line([at + v(-9., -112.), at + v(-9., -80.)], 2.6, a(WHITE, 0.6));
            for i in 0..5 {
                let f = (0.22 * t + i as f32 / 5.).fract();
                self.halo(at + v(16. * (5. * f + i as f32).sin(), -124. - 90. * f), v(14. + 26. * f, 12. + 20. * f), a(blend(colour, WHITE, 0.4), 0.42 * (PI * f).sin()));
            }
        }
        self.bar([v(-81., -92.), v(-60., -140.), v(-14., -140.), v(4., -112.)], 7., [a(glass, 0.35), a(WHITE, 0.6)]);
        // The pumpkin.
        let glow = 0.82 + 0.18 * (7. * t).sin() * (3.1 * t).cos();
        self.local(v(108., 11.), 0.92).pumpkin(orange, glow);
    }

    fn pumpkin(&mut self, orange: Color32, glow: f32) {
        self.halo(v(0., -36.), v(120., 90.), a(orange, 0.5 * glow));
        for (x, r, k) in [(-34., 21., 0.42), (34., 21., 0.42), (-18., 26., 0.2), (18., 26., 0.2), (0., 25., 0.)] {
            self.part("M 0 -38 C 60 -38 100 -20 100 0 C 100 24 60 38 0 38 W", v(x, -36.), 0., v(0.01 * r, 1.), [-38., 38.], [blend(ink(0xFFA63C), BLACK, k), blend(ink(0x9A3A08), BLACK, k)]);
        }
        self.line([v(0., -72.), v(3., -86.), v(12., -92.)], 8., ink(0x3E5A22));
        let light = blend(orange, ink(0xFFF3A8), 0.5 + 0.5 * glow);
        for side in [-1., 1.] {
            self.shape([v(side * 8., -40.), v(side * 32., -56.), v(side * 28., -36.)], light);
        }
        self.shape([v(-38., -30.), v(-26., -25.), v(-20., -18.), v(-13., -23.), v(-5., -15.), v(4., -22.), v(12., -15.), v(19., -23.), v(27., -25.), v(38., -30.), v(26., -8.), v(12., -3.), v(5., -9.), v(-4., -2.), v(-14., -8.), v(-26., -9.)], light);
    }

    /// Dr. Stein himself, beside himself.
    fn doctor(&mut self, peak: f32) {
        let t = self.t;
        let (coat, fold, dark) = (ink(0xE6F0E4), ink(0x4E6A66), ink(0x101A1A));
        let (skin, lens) = (ink(0xE4BE96), ink(0x7CFF6A));
        let laugh = 5. * (5.2 * t).sin().abs() * (0.4 + 0.6 * peak);
        let lift = 0.16 * (1.3 * t).sin() + 0.2 * peak;
        self.halo(v(0., -200.), v(190., 260.), a(lens, 0.22));
        for side in [-1., 1.] {
            // Both arms are up; the gloves are black.
            let elbow = v(side * 118., -196. - 26. * lift);
            let hand = elbow + Vec2::angled(-0.5 * PI + side * (0.22 - 0.5 * lift)) * 92.;
            self.bar([v(side * 60., -168.), elbow, hand], 38., [fold, coat]);
            self.line([v(side * 60., -168.), elbow, hand], 5., a(dark, 0.25));
            self.dot(hand, 19., dark);
            for i in 0..4 {
                let d = Vec2::angled(-0.5 * PI + side * 0.15 + 0.42 * (i as f32 - 1.5));
                self.line([hand, hand + d * 35.], 9., dark);
                self.dot(hand + d * 33., 5., dark);
            }
        }
        self.pair("M 0 -196 C 34 -196 66 -186 78 -160 C 90 -120 92 -40 104 30 L 0 30", [-196., 30.], [coat, fold]);
        self.cast("M 0 -190 L 26 -190 L 0 -110 W", [-190., -110.], [ink(0x2E4A5A), dark]);
        self.pair("M 24 -194 L 48 -186 L 40 -140 L 6 -96 L 2 -110", [-194., -96.], [WHITE, ink(0x8FA8A2)]);
        self.line([v(0., -100.), v(0., 30.)], 3., a(dark, 0.6));
        for i in 0..4 {
            self.dot(v(8., -80. + 26. * i as f32), 4., dark);
        }
        let head = v(3. * (1.1 * t).sin(), -238. - laugh);
        for side in [-1., 1.] {
            for i in 0..9 {
                let f = i as f32 / 8.;
                let d = Vec2::angled(-0.5 * PI + side * mix(0.65, 2.25, f) + 0.05 * (2.3 * t + i as f32).sin());
                let root = head + v(side * 24., -14.) + d * 10.;
                let long = 48. + 24. * rnd(i, 5);
                self.shape([root - d.rot90() * 9., root + d * long + v(0., 8. * f), root + d.rot90() * 9.], blend(ink(0xF4FFF4), ink(0x8FB4A8), 0.6 * rnd(i, 8)));
            }
        }
        let mut face = self.local(head, 1.);
        face.cast("M 0 -52 C 30 -52 38 -28 36 -4 C 34 22 18 42 0 42 W", [-52., 42.], [skin, ink(0x8A5C40)]);
        face.shape([v(-17., 10.), v(0., 6.), v(17., 10.), v(12., 24. + laugh), v(0., 29. + laugh), v(-12., 24. + laugh)], ink(0x3A0E10));
        face.shape([v(-15., 10.), v(0., 7.), v(15., 10.), v(13., 15.), v(0., 13.), v(-13., 15.)], ink(0xF6F0DC));
        face.shape([v(0., 2.), v(16., 5.), v(30., 14.), v(14., 10.), v(0., 8.), v(-14., 10.), v(-30., 14.), v(-16., 5.)], ink(0xE8F4EC));
        face.line([v(-36., -14.), v(36., -14.)], 7., dark);
        for side in [-1., 1.] {
            face.dot(v(side * 15., -13.), 14.5, ink(0x5A4A32));
            face.dot(v(side * 15., -13.), 11., lens);
            face.halo(v(side * 15., -13.), Vec2::splat(34.), a(lens, 0.6));
            face.line([v(side * 15. - 5., -19.), v(side * 15. + 1., -9.)], 3., WHITE);
        }
        face.shape([v(-4., -4.), v(4., -4.), v(6., 4.), v(-6., 4.)], blend(skin, BLACK, 0.2));
    }

    /// What he has made: a head as flat as the table it was made on, and two bolts.
    fn creature(&mut self, peak: f32, gaze: f32) {
        let t = self.t;
        let (skin, deep, black) = (ink(0xA9D07E), ink(0x2C4A34), ink(0x060A09));
        let (steel, spark) = (ink(0xC8D2D0), ink(0xC9B8FF));
        self.pair("M 0 -112 C 40 -112 60 -104 100 -96 C 158 -84 196 -56 206 -4 L 222 110 L 0 110", [-112., 110.], [ink(0x38483F), black]);
        self.cast("M 0 -106 C 20 -106 36 -100 46 -94 L 26 110 L 0 110 W", [-106., 110.], [ink(0x8A8670), ink(0x2A281E)]);
        self.pair("M 44 -104 L 74 -98 L 82 -30 L 58 -14 L 66 0 L 30 100 L 26 20", [-104., 100.], [ink(0x4C6055), ink(0x121A16)]);
        for side in [-1., 1.] {
            self.line([v(side * 104., -92.), v(side * 160., -72.), v(side * 196., -34.)], 3., a(ink(0x9AD8A0), 0.8));
            self.seam(v(side * 118., -84.), v(side * 134., 10.), 6, 7., 2.6, ink(0xB8B49A));
        }
        self.cast("M 0 -152 L 46 -152 L 56 -96 C 34 -84 14 -80 0 -80 W", [-152., -80.], [deep, blend(deep, BLACK, 0.4)]);
        self.seam(v(-44., -108.), v(40., -100.), 8, 6., 2.6, black);
        for side in [-1., 1.] {
            self.bar([v(side * 46., -122.), v(side * 76., -122.)], 15., [ink(0x3E4A4A), steel]);
            self.rect(v(side * 80., -122.), v(11., 27.), steel);
            self.rect(v(side * 82., -122.), v(4., 23.), WHITE);
            self.halo(v(side * 80., -122.), Vec2::splat(54.), a(spark, 0.35 + 0.65 * peak));
        }
        self.pair("M 0 -306 L 62 -304 C 76 -302 84 -294 84 -280 L 86 -214 C 86 -186 76 -150 60 -134 C 42 -120 18 -116 0 -116", [-306., -116.], [skin, ink(0x4C7448)]);
        self.pair("M 84 -232 C 98 -238 100 -204 86 -196", [-236., -196.], [skin, deep]);
        // (Cheeks sunk, one side in the shade.)
        self.pair("M 82 -206 C 66 -196 54 -176 56 -146 C 72 -160 82 -184 82 -206", [-206., -146.], [a(deep, 0.8), a(deep, 0.3)]);
        self.cast("M 0 -322 L 70 -318 C 88 -314 94 -296 92 -262 L 82 -246 L 76 -284 L 60 -266 L 46 -284 L 30 -266 L 14 -284 L 0 -270 W", [-322., -250.], [ink(0x2C3A38), black]);
        self.cast("M 0 -248 C 26 -258 62 -256 78 -240 L 74 -222 C 46 -232 20 -228 0 -224 W", [-256., -222.], [blend(skin, WHITE, 0.14), deep]);
        let open = 0.42 + 0.58 * peak;
        for side in [-1., 1.] {
            let eye = v(side * 36., -212.);
            self.oval(eye, v(21., 14.), blend(deep, BLACK, 0.6));
            self.oval(eye, v(16.5, 11.), ink(0xF8F4BE));
            self.dot(eye + v(6.5 * gaze, 1.), 5.6, ink(0x141008));
            self.dot(eye + v(6.5 * gaze - 2., -1.), 1.8, WHITE);
            let lid = eye.y - 13. + 11. * (1. - open);
            self.shape([v(eye.x - 19., eye.y - 15.), v(eye.x + 19., eye.y - 15.), v(eye.x + 18., lid + 2.), v(eye.x, lid + 4.), v(eye.x - 18., lid + 2.)], blend(skin, deep, 0.55));
            self.line([v(eye.x - 18., lid + 2.), v(eye.x, lid + 4.), v(eye.x + 18., lid + 2.)], 3., black);
        }
        self.cast("M 0 -224 L 11 -190 C 18 -178 12 -168 0 -168 W", [-224., -168.], [blend(skin, WHITE, 0.1), deep]);
        for side in [-1., 1.] {
            self.dot(v(side * 6., -173.), 3., black);
        }
        let jaw = 6. * peak * (0.5 + 0.5 * (2.6 * t).sin());
        self.shape([v(-34., -148.), v(0., -153.), v(34., -148.), v(20., -142. + jaw), v(0., -141. + jaw), v(-20., -142. + jaw)], black);
        self.line([v(-36., -149.), v(0., -155.), v(36., -149.)], 3., deep);
        self.seam(v(24., -300.), v(54., -240.), 5, 8., 3., ink(0x2A1A16));
        self.seam(v(-70., -196.), v(-34., -164.), 5, 7., 3., ink(0x2A1A16));
        // A steel band across the brow, with clamps for the current.
        for side in [-1., 1.] {
            self.rect(v(side * 88., -286.), v(13., 24.), steel);
            self.rect(v(side * 90., -286.), v(4., 20.), WHITE);
        }
    }

    /// "Dead Skin Mask": the low sun behind a farm, and somebody dancing with his saw.
    pub(super) fn dead_dusk(&mut self, h: Vec2) {
        let (t, Cues { free, peak, .. }) = (self.t, self.cues);
        let (plum, blood, ember, gold) = (ink(0x14060C), ink(0x6E1A16), ink(0xE8601E), ink(0xFFD488));
        let far = 0.7 * h.y;
        self.wash(v(0., -0.42 * h.y), v(2. * h.x, 1.16 * h.y), plum, blood);
        self.wash(v(0., 0.43 * h.y), v(2. * h.x, 0.54 * h.y), blood, ember);
        for i in 0..12 {
            let y = -0.7 + 1.2 * rnd(i, 31);
            let x = ((rnd(i, 32) + 0.006 * t).fract() * 2.6 - 1.3) * h.x;
            self.halo(v(x, y * h.y), v(0.3 + 0.4 * rnd(i, 33), 0.018 + 0.03 * rnd(i, 34)) * h, a(blend(ink(0x32090F), ember, smooth(y + 0.3)), 0.6));
        }
        let (sun, r) = (v(0., 0.6 * h.y), 0.4 * h.y.min(1.2 * h.x));
        self.halo(sun, Vec2::splat(2.5 * r), a(ember, 0.75));
        let (mid, u) = (self.mid, self.u);
        self.out.net(49, 9, &|x, y| {
            // (Heat makes its edge swim.)
            let d = Vec2::angled(TAU * x);
            let p = sun + d * r * y;
            let swim = 5. * (0.06 * p.y + 2.4 * t).sin() * smooth((p.y - sun.y + 0.4 * r) / r);
            (mid + (p + v(swim, 0.)) * u, blend(gold, ember, ((p.y - sun.y) / r * 0.5 + 0.42).clamp(0., 1.)))
        });
        let black = ink(0x0A0406);
        self.hills(h, far + 14., 0.045 * h.y, 300., ink(0x2C0C0C));
        // The farm, and the wind pump that never stops.
        let s = h.y / 500.;
        let mut house = self.local(v(-0.68 * h.x, far + 12.), 0.95 * s);
        house.shape([v(-130., 0.), v(-130., -84.), v(-146., -84.), v(-92., -150.), v(36., -150.), v(66., -84.), v(54., -84.), v(54., 0.)], black);
        house.shape([v(-60., -120.), v(-60., -196.), v(-24., -232.), v(12., -196.), v(12., -120.)], black);
        house.rect(v(40., -160.), v(18., 46.), black);
        for (x, y, on) in [(-24., -176., 1.), (-98., -46., 0.), (18., -46., 0.7)] {
            house.halo(v(x, y), v(44., 40.), a(gold, 0.4 * on));
            house.rect(v(x, y), v(20., 28.), blend(ink(0x3A1410), gold, on));
            house.line([v(x, y - 14.), v(x, y + 14.)], 2.6, black);
            house.line([v(x - 10., y), v(x + 10., y)], 2.6, black);
        }
        house.shape([v(54., -8.), v(54., -58.), v(122., -44.), v(122., -38.)], black);
        house.line([v(118., -40.), v(118., 0.)], 5., black);
        let mut pump = self.local(v(0.7 * h.x, far + 12.), 0.95 * s);
        for side in [-1., 1.] {
            pump.line([v(side * 34., 0.), v(side * 5., -240.)], 5., black);
            for i in 0..5 {
                let (y, on) = (-44. * i as f32, -44. * (i + 1) as f32);
                let x = |y: f32| 34. + 29. * y / 240.;
                pump.line([v(side * x(y), y), v(-side * x(on), on)], 2.4, black);
            }
        }
        pump.shape([v(6., -246.), v(66., -262.), v(74., -226.), v(8., -238.)], black);
        for i in 0..14 {
            let d = Vec2::angled(TAU * i as f32 / 14. + 0.9 * t);
            let hub = v(0., -244.);
            pump.shape([hub + d * 14. - d.rot90() * 2., hub + d * 58. - d.rot90() * 9., hub + d * 58. + d.rot90() * 7., hub + d * 14. + d.rot90() * 2.], black);
        }
        pump.rim(v(0., -244.), Vec2::splat(38.), 2., black);
        self.wash(v(0., 0.5 * (far + 20. + h.y)), v(2. * h.x, h.y - far - 20.), ink(0x3A120C), black);
        for i in 0..9 {
            // A fence leads out of the picture.
            let x = -h.x + 2. * h.x * (i as f32 + 0.5) / 9.;
            let y = 0.8 * h.y + 6. * rnd(i, 4);
            self.line([v(x, y + 40.), v(x + 6. * (rnd(i, 5) - 0.5), y - 52.)], 7., black);
        }
        for k in 0..2 {
            let points: [Vec2; 19] = std::array::from_fn(|i| {
                let f = i as f32 / 2.;
                v(-h.x + 2. * h.x * f / 9., 0.8 * h.y - 34. + 32. * k as f32 + 7. * (PI * f + 0.5 * PI).sin().abs())
            });
            self.line(points, 2., black);
        }
        let near = mix(0.5, 1.02, free);
        let man = s.min(h.x / 420.) * near;
        let at = v(0.03 * h.x * (0.5 * t).sin(), 0.985 * h.y);
        self.halo(at - v(0., 240. * man), v(260., 330.) * man, a(gold, 0.3));
        self.local(at, man).butcher(peak);
        for i in 0..150 {
            let x = (2. * rnd(i, 61) - 1.) * h.x;
            let (y, tall) = (h.y * (1.02 + 0.03 * rnd(i, 62)), h.y * (0.07 + 0.13 * rnd(i, 63).powi(2)));
            let lean = tall * (0.2 * (1.3 * t + 0.008 * x).sin() + 0.5 * (rnd(i, 64) - 0.5));
            self.shape([v(x - 3.4, y), v(x + 0.5 * lean, y - 0.6 * tall), v(x + lean, y - tall), v(x + 3.4, y)], if i % 5 == 0 { ink(0x5A2412) } else { black });
        }
        self.embers(v(0., 0.9 * h.y), v(h.x, 1.2 * h.y), 16);
        self.halo(v(0., -0.04 * h.y), h * v(0.95, 0.4), a(ink(0x100406), 0.4 * (1. - free)));
    }

    /// He turns with the saw above his head. All one sees is the edge the sun gives him, and the mask.
    fn butcher(&mut self, peak: f32) {
        let t = self.t;
        let (black, cloth, rim) = (ink(0x0B0506), ink(0x3A1A14), ink(0xFFB45C));
        let (hide, thread) = (ink(0xD9A878), ink(0x2A120C));
        let sway = 0.06 * (1.7 * t).sin();
        let whirl = -0.35 + 0.62 * (1.7 * t + 0.6).sin();
        let hip = v(10. * (1.7 * t).sin(), -262.);
        // Legs, wide apart.
        for side in [-1., 1.] {
            self.shape([hip + v(side * -6., -14.), hip + v(side * 62., -8.), v(side * 88., -96.), v(side * 98., -14.), v(side * 52., -14.), v(side * 38., -104.), hip + v(0., 46.)], black);
            self.shape([v(side * 48., -30.), v(side * 100., -30.), v(side * 124., -6.), v(side * 124., 2.), v(side * 46., 2.)], black);
            self.line([hip + v(side * 62., -8.), v(side * 88., -96.), v(side * 98., -30.)], 3., a(rim, 0.8));
        }
        let turn = Rot2::from_angle(sway);
        let on = |x: f32, y: f32| hip + turn * v(x, y);
        // The hands hold the saw; the arms follow.
        let saw = on(0., -330.) + v(56. * (1.7 * t + 0.6).sin(), 12. * (3.4 * t).cos());
        let way = Rot2::from_angle(whirl);
        let grips = [saw + way * v(-50., 4.), saw + way * v(18., -34.)];
        for (side, grip) in [(-1., grips[0]), (1., grips[1])] {
            let shoulder = on(side * 70., -196.);
            let elbow = (shoulder + grip) * 0.5 + v(side * 56., 14.);
            self.line([shoulder, elbow], 42., black);
            self.line([elbow, grip], 31., black);
            self.line([shoulder + v(side * 20., -4.), elbow + v(side * 17., 0.), grip + v(side * 13., 6.)], 3.4, a(rim, 0.9));
        }
        self.part("M 0 -232 C 44 -232 84 -218 96 -190 C 100 -150 84 -90 78 -20 L 72 12 L 0 14 W", hip, sway, Vec2::splat(1.), [-232., 14.], [cloth, black]);
        self.part("M 0 -176 L 44 -176 L 52 -96 L 72 -80 L 84 92 C 50 108 20 110 0 110 W", hip, sway, Vec2::splat(1.), [-176., 110.], [ink(0xA8763E), ink(0x3A1C10)]);
        for (x, y, r) in [(-24., -40., 25.), (30., 26., 19.), (6., -112., 13.), (-40., 62., 15.)] {
            self.oval(on(x, y), v(r, 0.72 * r), a(ink(0x2C100A), 0.62));
        }
        for side in [-1., 1.] {
            self.line([on(side * 42., -174.), on(side * 26., -226.)], 7., ink(0x6A4424));
            self.line([on(side * 94., -190.), on(side * 88., -110.), on(side * 78., -20.)], 3.4, a(rim, 0.85));
        }
        self.line([on(-82., -84.), on(0., -76.), on(82., -84.)], 6., ink(0x6A4424));
        // The mask, sewn from many pieces.
        let head = on(0., -274.) + v(6. * (1.7 * t).sin(), 0.);
        let mut face = self.local(head, 1.);
        for i in 0..15 {
            let d = Vec2::angled(-PI * (1.12 - 1.24 * i as f32 / 14.) + 0.04 * (2.6 * t + i as f32).sin());
            let long = 66. + 18. * rnd(i, 6);
            face.shape([d * 30. - d.rot90() * 13., d * long + v(0., 10.), d * 30. + d.rot90() * 13.], blend(black, rim, 0.12 * rnd(i, 7)));
        }
        face.cast("M 0 -56 C 34 -56 46 -30 44 -2 C 42 30 26 56 0 58 W", [-56., 58.], [hide, ink(0x6A3C22)]);
        for side in [-1., 1.] {
            face.cast(if side < 0. { "M -32 -14 C -26 -24 -12 -22 -8 -12 C -12 -4 -26 -2 -32 -14" } else { "M 32 -14 C 26 -24 12 -22 8 -12 C 12 -4 26 -2 32 -14" }, [-24., -2.], [black, black]);
            face.dot(v(side * 19., -12.), 4.2, ink(0xFFF2D8));
            face.dot(v(side * 19. + 1.6 * (0.9 * t).sin(), -12.), 2., black);
        }
        face.cast("M 0 -6 L 7 10 L 0 14 W", [-6., 14.], [ink(0x8A5432), thread]);
        let grin = 3. + 6. * peak;
        face.shape([v(-20., 28.), v(0., 25.), v(20., 28.), v(12., 33. + grin), v(0., 34. + grin), v(-12., 33. + grin)], black);
        for (a, b, n) in [(v(-3., -54.), v(-3., -10.), 6), (v(-42., 6.), v(-10., 20.), 5), (v(42., 6.), v(10., 20.), 5), (v(-18., 26.), v(20., 27.), 6), (v(-34., -34.), v(-10., -30.), 4)] {
            face.seam(a, b, n, 4.6, 1.9, thread);
        }
        face.line([v(-42., -24.), v(-45., 0.), v(-36., 32.), v(-16., 54.)], 3., a(rim, 0.95));
        face.line([v(42., -24.), v(45., 0.), v(36., 32.), v(16., 54.)], 3., a(rim, 0.95));
        // The saw.
        for i in 0..9 {
            let f = (0.7 * t + i as f32 / 9.).fract();
            let p = saw + way * v(-60., -6.) + v(-70. * f, -96. * f + 12. * (4. * f + i as f32).sin());
            self.halo(p, v(18., 15.) * (1. + 2.6 * f), a(ink(0x54383A), 0.5 * (1. - f)));
        }
        let put = |art: &mut Self, path: &'static str, heights: [f32; 2], colours: [Color32; 2]| art.part(path, saw, whirl, Vec2::splat(1.), heights, colours);
        put(self, "M 44 -14 L 238 -11 C 256 -9 256 15 238 17 L 44 20", [-14., 20.], [ink(0xF4E8D8), ink(0x7A6A62)]);
        put(self, "M 58 -3 L 226 -1 L 226 7 L 58 9", [-3., 9.], [ink(0x9A8A80), ink(0x5A4A44)]);
        for i in 0..24 {
            // (The chain runs out along the top and home along the foot.)
            let f = (i as f32 / 24. + 1.9 * t).fract();
            let (x, y, side) = if f < 0.5 { (mix(48., 246., 2. * f), -13., -1.) } else { (mix(246., 48., 2. * f - 1.), 18., 1.) };
            let p = |x: f32, y: f32| saw + way * v(x, y);
            self.shape([p(x - 5., y), p(x + 4. * -side, y + 8. * side), p(x + 5., y)], ink(0x2A2020));
        }
        put(self, "M -50 -28 L 34 -32 C 50 -30 58 -14 56 4 L 50 26 L -42 30 C -62 14 -62 -12 -50 -28", [-32., 30.], [ink(0xF2A02A), ink(0x7A2A0E)]);
        put(self, "M -36 -14 L 20 -17 L 22 2 L -36 6", [-17., 6.], [ink(0x4A1A0E), ink(0x2A0E08)]);
        for i in 0..4 {
            self.line([saw + way * v(-30. + 12. * i as f32, -12.), saw + way * v(-30. + 12. * i as f32, 2.)], 2.6, ink(0xF2A02A));
        }
        self.line([saw + way * v(-14., -30.), saw + way * v(-6., -48.), saw + way * v(36., -46.), saw + way * v(46., -22.)], 9., black);
        self.line([saw + way * v(-52., -14.), saw + way * v(-88., -14.), saw + way * v(-88., 18.), saw + way * v(-48., 20.)], 9., black);
        for grip in grips {
            self.dot(grip, 18., ink(0x8A5638));
            for i in 0..4 {
                self.line([grip + way * v(-12. + 8. * i as f32, -9.), grip + way * v(-12. + 8. * i as f32, 10.)], 7., blend(ink(0x8A5638), black, 0.25));
            }
        }
        self.line([saw + way * v(46., -14.), saw + way * v(236., -11.)], 2.6, a(rim, 0.95));
        self.gleam(saw + way * v(236., -10.), 7. + 3. * (3. * t).sin(), ink(0xFFF2D0));
    }
}
