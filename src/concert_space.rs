//! An orbital sunrise and seven bands of light over a dark valley.
use super::*;

pub(super) fn spectrum(x: f32) -> Color32 {
    const COLOURS: [u32; 7] = [0xFF344C, 0xFF881C, 0xFFF023, 0x3AF48A, 0x2BCFFE, 0x6066FF, 0xDB45FF];
    let x = 6. * x.clamp(0., 1.);
    let i = (x as usize).min(5);
    blend(ink(COLOURS[i]), ink(COLOURS[i + 1]), x - i as f32)
}

impl Art<'_> {
    pub(super) fn orbit(&mut self, h: Vec2) {
        let t = self.t;
        let (blue, dawn, space) = (ink(0x1699FE), ink(0xFFB974), ink(0x020617));
        let tall = h.y >= 0.79 * h.x;
        self.wash(Vec2::ZERO, h * 2., ink(0x02020C), ink(0x121F40));
        for n in 0..28 {
            let f = n as f32 / 27.;
            let p = h * v(2. * f - 1., 0.56 - 1.5 * f + 0.21 * rnd(n, 6));
            self.halo(p, v(166., 217.), a(ink(0x54418B), 0.06 + rnd(n, 5) * 0.11));
        }
        self.stars(h, 280, 4.);
        // The terminator rises over the blue limb. Move the clouds along
        // the sphere, compressing their spacing as they approach the rim.
        let horizon = |x: f32| 0.57 + 0.29 * (x + 0.26).powi(2) + 0.04 * (t * 0.13).sin();
        let sun = h * v(-0.49, horizon(-0.49));
        self.halo(sun, v(473., 362.), a(dawn, 0.52));
        self.halo(sun, v(225., 154.), a(ink(0xFFEAC1), 0.82));
        self.dot(sun, 62., WHITE);
        let (mid, u) = (self.mid, self.u);
        self.out.net(99, 7, &|x, b| {
            let x = 2. * x - 1.;
            let p = v(x, horizon(x) - 0.24 * b);
            let c = blend(blue, dawn, (1. - (x + 0.49).abs() * 1.82).max(0.).powi(2));
            (mid + p * h * u, a(c, (1. - b).powi(4)))
        });
        self.out.net(144, 30, &|x, y| {
            let x = 2. * x - 1.;
            let z = y * y;
            let p = v(x, horizon(x) + z * 0.6);
            let longitude = x * 0.68 + t * 0.004;
            let latitude = y * 0.55 + 0.08 * (longitude * 13. + y * 2.4).sin();
            let detail = crate::procedural_textures::fbm(longitude, latitude, 17, 3, 73);
            let cloud = smooth((detail - 0.39) / 0.35);
            let surface = blend(ink(0x065394), ink(0xA5E8FF), cloud * 0.76);
            let day = (1. - ((x + 0.46) * 0.81 + z * 0.74).abs()).max(0.);
            let c = blend(space, surface, day * day);
            let c = blend(c, blue, (1. - y).powi(5));
            let sky = blend(WHITE, dawn, day.powi(3));
            (mid + p * h * u, blend(c, sky, (1. - y).powi(17)))
        });
        self.halo(sun, v(h.x * 0.74, 9.), a(ink(0xFFDE9A), 0.57));
        let scale = (h.x / 896.).min(1.47);
        let pod = h * if tall { v(-0.29, -0.64) } else { v(-0.717, -0.43) };
        let pod = pod + v(29. * (t * 0.29).sin(), 21. * (t * 0.37).cos());
        let human = h * if tall { v(0.39, 0.54) } else { v(0.735, -0.233) };
        let human = human + v(26. * (t * 0.39).cos(), 44. * (t * 0.31).sin());
        let suit = (0.92 + self.cues.free * 0.08) * if tall { (h.y / 844.).min(1.37) } else { scale };
        let craft = if tall { (h.y / 845.).min(1.35) } else { scale * 0.93 };
        let start = pod + v(89., 16.) * craft;
        let end = human + v(-70., 8.) * suit;
        let a1 = start + h * if tall { v(1.19, -0.28) } else { v(0.44, -0.55) };
        let a2 = end + h * if tall { v(0.86, -0.42) } else { v(-0.43, -0.80 + 0.12 * (t * 0.47).cos()) };
        let cord: Vec<_> = (0..=96).map(|k| {
            let f = k as f32 / 96.;
            let g = 1. - f;
            self.at(start * g.powi(3) + a1 * (3. * g * g * f) + a2 * (3. * f * f * g) + end * f.powi(3))
        }).collect();
        self.out.stroke(&cord, false, 5.3 * u, ink(0x45495C));
        self.out.stroke(&cord, false, 1.8 * u, ink(0xF5CD9D));
        let ship = &mut self.local(pod, craft);
        let silver = ink(0xACBFD7);
        let shade = ink(0x354A67);
        for side in [-1., 1.] {
            let arm = v(74., 127.) * side;
            ship.line([Vec2::ZERO, arm], 11., silver);
            for k in -2..=2 {
                let p = arm + v(51., -29.) * k as f32;
                let b = v(24., -13.);
                let d = v(17., 30.);
                ship.shape([p - b - d, p + b - d, p + b + d, p - b + d], ink(0x17418F));
                ship.line([p - b - d, p + b - d, p + b + d, p - b + d, p - b - d], 2., silver);
                for i in -1..=1 {
                    let p = p + d * 0.47 * i as f32;
                    ship.line([p - b, p + b], 1.6, ink(0x418BE1));
                }
            }
        }
        ship.path("M -179 26 L -105 12 L -77 59 L -143 100", shade);
        ship.line([v(-176., 29.), v(-142., 97.)], 7., silver);
        ship.line([v(-173., 39.), v(-148., 89.)], 3., blue);
        ship.halo(v(-163., 64.), v(44., 51.), a(blue, 0.54));
        ship.path("M -164 1 L -64 -54 L 13 63 L -97 123", silver);
        ship.path("M -160 5 L -84 -38 L -19 61 L -95 111", ink(0xB27B37));
        for k in 0..7 {
            let p = v(-148., 6.) + v(10., -6.) * k as f32;
            ship.line([p, p + v(60., 98.)], 4., dawn);
        }
        ship.path("M -83 -54 L 44 -92 L 75 -38 L 10 69", ink(0xE2DFD7));
        ship.path("M -36 2 L 59 -65 L 75 -38 L 10 69", shade);
        ship.line([v(-82., -50.), v(8., 69.)], 12., ink(0x71819C));
        ship.line([v(41., -91.), v(78., -38.)], 9., silver);
        ship.line([v(59., -62.), v(123., -98.)], 4., WHITE);
        ship.line([v(34., 6.), v(89., 16.)], 7., silver);
        ship.dot(v(89., 16.), 6., dawn);
        ship.dot(v(5., -40.), 14., space);
        ship.rim(v(5., -40.), Vec2::splat(14.), 3., silver);
        ship.gleam(v(123., -98.), 12., WHITE);
        self.local(human, suit).astronaut();
    }

    fn astronaut(&mut self) {
        let t = self.t;
        let (suit, shade, blue, visor) = (ink(0xFFF4DC), ink(0x728CA8), ink(0x293F65), ink(0x111323));
        let orange = ink(0xFF732A);
        let axis = Rot2::from_angle(-0.28 + 0.094 * (t * 0.53).sin());
        // Each joint moves in the frame of the previous limb. The cuff and
        // glove follow the forearm, boots follow the knees.
        for side in [-1., 1.] {
            for leg in [true, false] {
                let root = axis * v(side * if leg { 36. } else { 51. }, if leg { 67. } else { -42. });
                let swing = (t * 0.75 + side * 0.78).sin() * 0.19;
                let upper = if leg { v(side * 0.67, 1.) } else { v(side, if side < 0. { -0.29 } else { 0.55 }) };
                let lower = if leg { v(side * 0.21, 1.) } else { v(side, if side < 0. { -0.94 } else { -0.45 }) };
                let d = axis * (Rot2::from_angle(swing) * upper.normalized());
                let b = axis * (Rot2::from_angle(1.38 * swing) * lower.normalized());
                let r = if leg { 26. } else { 19. };
                let joint = root + d * if leg { 78. } else { 68. };
                let end = joint + b * if leg { 64. } else { 62. };
                for (p, q, dir) in [(root, joint, d), (joint, end, b)] {
                    self.dot(p, r + 2., blue);
                    self.line([p, q], r * 2. + 4., blue);
                    self.line([p, q], r * 2., shade);
                    self.line([p - dir.rot90() * r * 0.21, q - dir.rot90() * r * 0.21], r * 1.48, suit);
                    self.dot(p, r * 0.91, suit);
                    for i in 0..5 {
                        let j = p + (q - p) * (0.72 + 0.06 * i as f32);
                        self.line([j - dir.rot90() * r * 0.91, j + dir.rot90() * r * 0.91], 2., shade);
                    }
                }
                self.line([root + d * 26., root + d * 34.], 2.1 * r, orange);
                self.line([end - b * 14., end], r * 2., blue);
                if leg {
                    let out = b.rot90() * side;
                    let heel = end + b * 38. - out * 21.;
                    let toe = heel + out * 64.;
                    self.shape([end - out * 21., end + out * 19., toe - b * 16., toe, heel], suit);
                    self.line([heel, toe], 8., blue);
                    self.line([heel - b * 6., toe - b * 6.], 3., shade);
                } else {
                    let glove = end + b * r;
                    self.line([end, glove], 1.6 * r, suit);
                    self.dot(glove, r * 0.84, suit);
                    self.dot(glove + b.rot90() * 15. - b * 8., 7., suit);
                }
            }
        }
        self.path("M -78 -40 L 46 -88 L 88 34 L 78 79 L -28 86", shade);
        self.path("M -78 -42 L -38 -58 L -15 61 L -33 81", blue);
        self.path("M -62 -38 L 37 -66 L 77 54 L 58 76 L -27 92", suit);
        self.line([v(-29., 69.), v(70., 43.)], 17., blue);
        self.line([v(-29., 69.), v(70., 43.)], 6., shade);
        self.shape([v(-39., -13.), v(25., -31.), v(39., 18.), v(-25., 35.)], blue);
        for i in 0..3 {
            self.dot(v(-16., 16.) + v(17., -5.) * i as f32, 5., [orange, WHITE, ink(0x6EFFFF)][i]);
        }
        self.line([v(-26., -3.), v(17., -14.)], 7., shade);
        let helmet = axis * v(0., -108.);
        self.dot(helmet, 69., shade);
        self.dot(helmet - v(6., 6.), 64., suit);
        self.oval(helmet - v(16., 3.), v(54., 49.), visor);
        self.rim(helmet - v(16., 3.), v(54., 49.), 4., ink(0xF99E38));
        self.oval(helmet - v(19., 6.), v(48., 41.), ink(0x4B2D20));
        self.oval(helmet - v(19., 10.), v(46., 38.), visor);
        let p = helmet - v(24., -17.);
        self.line([p - v(38., 12.), p - v(12., 1.), p + v(16., 0.), p + v(43., -8.)], 3.5, ink(0xF6AF64));
        self.gleam(p - v(28., 7.), 9., WHITE);
        self.oval(helmet - v(38., 32.), v(13., 6.), a(suit, 0.58));
        self.dot(helmet + v(54., -3.), 14., blue);
        self.dot(helmet + v(54., -3.), 8., suit);
    }

    pub(super) fn rainbow(&mut self, h: Vec2) {
        let t = self.t;
        let night = ink(0x08051A);
        self.wash(Vec2::ZERO, h * 2., ink(0x02010B), ink(0x251351));
        self.stars(h, 202, 2.3);
        let (mid, u) = (self.mid, self.u);
        // Concentric arcs share the same arch. Only the light travels
        // through it, keeping the red band outside and violet inside.
        let at = |f: f32, band: f32| {
            let theta = PI * (1. + f);
            let spread = 1. - band * 0.32;
            v(0., 0.72 * h.y) + Vec2::angled(theta) * h * v(1.04, 1.59) * spread
        };
        self.out.net(97, 17, &|x, y| {
            let band = 2.2 * y - 0.6;
            (mid + at(x, band) * u, a(spectrum(band), 0.46 * (PI * y).sin().max(0.).powi(2)))
        });
        self.out.net(121, 43, &|x, y| {
            let c = spectrum(y);
            let arc = 0.51 + 0.49 * (PI * (x * 3. - t * 0.35 + y * 0.07)).cos();
            let light = 0.87 + arc.powi(5) * 0.13;
            let edge = smooth((0.5 - (y - 0.5).abs()) * 20.);
            let rim = (0.5 + 0.5 * (y * 7. * TAU).cos()).powi(6);
            (mid + at(x, y) * u, a(blend(c, WHITE, 0.3 * rim), edge * light))
        });
        for i in 0..42 {
            let b = rnd(i, 2);
            let f = (rnd(i, 6) + t * 0.064).fract();
            let p = at(f, b);
            if i % 6 == 0 { self.gleam(p, 14., a(WHITE, 0.87)); }
            self.line([p, at(f + 0.024, b), at(f + 0.045, b)], 1.9, a(WHITE, 0.4));
        }
        self.halo(Vec2::ZERO, h * v(1.21, 0.74), a(night, 0.79));
        self.hills(h, h.y * 0.76, h.y * 0.54, 25., ink(0x281052));
        self.hills(h, h.y * 0.78, h.y * 0.39, 195., night);
        for i in 0..26 {
            let f = (i as f32 / 26. + t * 0.009).fract();
            let p = h * v(2.5 * f - 1.25, 0.64 + 0.073 * rnd(i, 61));
            self.halo(p, v(221., 46.), a(spectrum(f), 0.105));
        }
        self.out.net(43, 7, &|x, y| {
            let tint = spectrum(x);
            let ripple = 0.19 + 0.089 * (x * 74. - t * 0.42 + y * 2.).cos();
            let c = blend(ink(0x040411), tint, ripple * (1. - y));
            (mid + h * v(2. * x - 1., 0.74 + 0.26 * y) * u, c)
        });
        for i in 0..135 {
            let x = rnd(i, 8);
            let y = rnd(i, 76);
            let c = spectrum(x);
            let shine = 0.5 + 0.37 * (t * 1.87 + i as f32).cos();
            self.oval(h * v(2. * x - 1., 0.74 + 0.26 * y), v(5. + 64. * y, 0.7 + 2.5 * y), a(c, shine * (1. - 0.69 * y)));
        }
    }
}
