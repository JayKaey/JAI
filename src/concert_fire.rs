//! Ember light on stone, lake water and candle wax.
use super::*;

impl Art<'_> {
    /// A fallback when a player has no cover. The rows and the shadows share
    /// one vanishing point. Each of the four near crosses has its own string.
    pub(super) fn cemetery(&mut self, h: Vec2) {
        let t = self.t;
        let y = h.y * 0.293;
        let sky = ink(0xE84516);
        let shade = ink(0x220610);
        self.wash(v(0., (y - h.y) / 2.), v(2. * h.x, y + h.y), ink(0x300510), sky);
        self.halo(v(0., y), v(h.x * 1.24, 0.56 * h.y), ink(0xFFC864));
        for n in 0..27 {
            let at = h * v(2.58 * (rnd(n, 6) + 0.005 * t).fract() - 1.29, -0.91 * rnd(n, 18));
            self.halo(at, v(108. + 270. * rnd(n, 2), 14. + 72. * rnd(n, 41)), a(shade, 0.37));
        }
        self.hills(h, y + 34., 68., 0., ink(0x872218));
        self.wash(v(0., (y + h.y) / 2.), v(2. * h.x, h.y - y), ink(0xC03E19), ink(0x17070B));
        let scale = (h.x / 900.).min(1.48);
        let hand = |sign: f32| v(sign * 0.54 * h.x, -h.y + scale * (19. + 9. * (t * 0.7 + sign).cos()));
        for sign in [-1., 1.] {
            // The hand is in silhouette against the light at the top.
            let palm = &mut self.local(hand(sign), scale);
            palm.facing("M -298 -120 L 130 -95 L 225 45 Q 240 74 220 119 L 205 152 Q 181 163 186 126 L 187 90 L 168 65 L 144 99 L 136 164 Q 111 195 104 154 L 102 98 L 87 85 L 49 145 L 16 215 Q -17 231 -11 191 L 8 126 L 32 72 L -12 87 L -58 136 L -95 195 Q -128 205 -118 167 L -96 104 L -59 63 L -138 74 Q -175 119 -227 124 Q -256 117 -236 97 L -195 59 L -158 21 L -198 -24", ink(0x400917), sign);
            palm.facing("M -285 -116 L 127 -100 L 215 45 L 211 93 L 180 53 L 137 77 L 111 139 L 110 72 L 77 63 L 14 153 L 34 85 L 57 42 L -14 62 L -91 144 L -77 99 L -36 38 L -138 59 L -194 89 L -164 48 L -141 8", shade, sign);
        }
        for row in (0..10).rev() {
            let depth = 1. / (1. + 0.77 * row as f32);
            let z = h.y * 0.685 * depth;
            let unit = (h.y * 0.00187).min(1.53) * depth;
            for k in -7..=7 {
                let x = (k as f32 + 0.5) * 0.54 * h.x * depth;
                if x.abs() > h.x + 98. * unit { continue; }
                let base = v(x, y + z);
                let top = base - v(0., 244. * unit);
                if row == 0 {
                    let finger = hand(x.signum()) + if x.abs() < h.x * 0.5 { v(-107., 179.) } else { v(124., 159.) } * v(x.signum(), 1.) * scale;
                    let by = v(11. * (t * 1.24 + k as f32).sin(), 0.);
                    self.line([finger, (finger + top) * 0.5 + by, top], 1.7, a(ink(0xFFE6BD), 0.72));
                }
                let stone = &mut self.local(base, unit);
                let c = blend(ink(0xFFBD78), ink(0xFFF2D3), depth);
                let side = blend(ink(0x7B281D), ink(0x714237), depth);
                stone.shape([v(-17., 0.), v(19., -2.), v(40. + 0.28 * x, 128.), v(-3. + 0.28 * x, 128.)], a(shade, 0.55));
                for (p, r) in [(v(0., -122.), v(36., 244.)), (v(0., -174.), v(139., 38.))] {
                    stone.rect(p + v(8., 4.), r, side);
                }
                stone.wash(v(0., -122.), v(36., 244.), c, blend(c, shade, 0.37));
                stone.rect(v(0., -174.), v(139., 38.), c);
                stone.line([v(-69., -192.), v(69., -192.)], 2., WHITE);
                stone.rect(v(1., -2.), v(52., 9.), a(shade, 0.7));
            }
        }
        self.halo(Vec2::ZERO, h * v(1.1, 0.81), a(shade, 0.74));
    }

    /// The flame grows narrower towards the tip, with the hottest core
    /// staying at its source. Neighbouring filaments drift at different rates.
    pub(super) fn flame(&mut self, foot: Vec2, w: f32, height: f32, seed: usize) {
        let (origin, u, t) = (self.at(foot), self.u, self.t * 3.2 + seed as f32 * 7.7);
        let ht = height * (1. + 0.12 * (1.81 * t).sin() + 0.08 * (t * 2.3).cos());
        self.out.net(7, 11, &|x, y| {
            let q = x * 2. - 1.;
            let wind = 0.29 * (5.4 * y - t).sin() + 0.24 * (9. * y - 1.77 * t).cos() - 0.31;
            let spread = w * ((1. - y) * (1. + 0.22 * (9. * y - t).sin()) * q + y * wind);
            let heat = 0.76 * y + 0.54 * q.abs();
            let c = if heat < 0.4 { blend(ink(0xFFFAC9), ink(0xFFBA23), heat * 2.5) }
                else { blend(ink(0xFFBA23), ink(0xFF1E02), ((heat - 0.4) * 1.6).min(1.)) };
            (origin + v(spread, -y * ht) * u, a(c, (1. - q.abs().powi(3)) * (1. - y.powi(4))))
        });
    }

    pub(super) fn embers(&mut self, at: Vec2, r: Vec2, n: usize) {
        for k in 0..n {
            let f = (rnd(k, 21) + self.t * (0.13 + 0.27 * rnd(k, 43))).fract();
            let pos = at + v(2. * rnd(k, 7) - 1. - f * 0.52, -f) * r + v(14. * (k as f32 + f * 8.).cos(), 0.);
            let c = blend(ink(0xFFCE49), ink(0xFF280C), f);
            self.line([pos, pos + v(-2., -2. - 6. * rnd(k, 5))], 1. + rnd(k, 57), a(c, (f * PI).sin()));
        }
    }

    pub(super) fn lake(&mut self, h: Vec2) {
        let t = self.t;
        let shore = h.y * 0.61;
        let wide = h.y < 0.95 * h.x;
        let s = (h.x / if wide { 880. } else { 715. }).min(1.08);
        let at = v(h.x * if wide { 0.665 } else { 0.47 }, shore);
        let (orange, night) = (ink(0xFF531A), ink(0x0C091B));
        self.wash(Vec2::ZERO, h * 2., ink(0x090A24), ink(0xCC657C));
        self.stars(h, 85, 0.8);
        let moon = h * v(-0.61, -0.59);
        self.halo(moon, Vec2::splat(206.), a(ink(0xD4BAFF), 0.33));
        self.dot(moon, 54., ink(0xF5E0F7));
        for i in 0..10 {
            let p = v((rnd(i, 7) - t * 0.008).rem_euclid(1.) * 3. - 1.5, -0.32 - 0.39 * rnd(i, 5)) * h;
            self.halo(p, v(208., 13. + 15. * rnd(i, 38)), a(ink(0x8A73AD), 0.56));
        }
        self.hills(h, shore, 308., 13., ink(0x463059));
        self.hills(h, shore + 15., 206., 490., ink(0x211B3E));
        self.halo(at - v(0., 87.), v(625., 424.) * s, a(orange, 0.94));
        for k in 0..118 {
            let pos = v(h.x * (k as f32 / 58. - 1.), shore);
            let r = 17. + 47. * rnd(k, 44);
            self.shape([pos - v(0., r), pos + v(0.52 * r, 1.), pos + v(-0.52 * r, 1.)], night);
        }
        self.wash(v(0., (h.y + shore) / 2.), v(2. * h.x, h.y - shore), ink(0x4C3268), ink(0x050C21));
        // Ripples stretch as they approach the viewer. The warm reflection
        // follows the gable, the cool one stays beneath the moon.
        for (x, c, w) in [(at.x, orange, 365. * s), (moon.x, ink(0x8E9EDD), 124.)] {
            self.halo(v(x, shore + 0.12 * h.y), v(w, h.y * 0.25), a(c, 0.61));
        }
        for k in 0..325 {
            let f = rnd(k, 13);
            let wave = t * (1.04 + 1.5 * rnd(k, 9)) + k as f32;
            let x = if k < 128 { at.x + 442. * (rnd(k, 22) - 0.5) * s } else { h.x * (rnd(k, 21) * 2. - 1.) };
            let p = v(x + 10. * wave.sin(), mix(shore, h.y, f));
            let (dx, dm) = ((x - at.x).abs() / (234. * s), (x - moon.x).abs() / 106.);
            let c = if dx < 1. { blend(ink(0xFFDE71), orange, dx) }
                else if dm < 1. { ink(0xDDDDFD) } else { ink(0x816397) };
            self.rect(p, v(4. + rnd(k, 4) * (21. + 59. * f), 1. + 3. * f), a(c, (0.49 + 0.4 * wave.cos()) * (1. - f * 0.63)));
        }
        let house = &mut self.local(at, s);
        let lift = (h.y / s * 1.37).min(1520.);
        house.plume(v(-45., -191.), v(-925., -lift), 217., 10.4, ink(0xEB683C));
        house.plume(v(88., -186.), v(-620., -lift * 0.9), 117., 8.2, ink(0xFF8626));
        house.rect(v(-112., -171.), v(31., 140.), night);
        house.rect(v(-112., -241.), v(39., 12.), night);
        house.halo(v(-2., -150.), v(284., 176.), ink(0xFF9A1E));
        for i in 0..26 {
            let x = -152. + 305. * rnd(i, 1);
            let height = 88. + 118. * rnd(i, 6) + 36. * house.cues.peak;
            house.flame(v(x, -118.), 35. + 24. * rnd(i, 19), height, i);
        }
        house.rect(v(-46., -58.), v(213., 116.), ink(0x391627));
        house.shape([v(-191., -110.), v(-130., -195.), v(93., -195.), v(43., -110.)], ink(0x1B0E1E));
        house.shape([v(10., -116.), v(91., -202.), v(177., -116.), v(177., 0.), v(10., 0.)], ink(0x501C1B));
        for i in 0..11 {
            let y = -8. - 9.5 * i as f32;
            house.line([v(-154., y), v(175., y)], 2., ink(0x210F19));
        }
        house.line([v(-4., -103.), v(91., -208.), v(194., -104.)], 16., night);
        house.line([v(-4., -111.), v(91., -213.), v(194., -112.)], 3.5, ink(0xFFC957));
        for (i, x) in [-125., -72., -20., 43., 143., 91.].into_iter().enumerate() {
            let p = v(x, if i == 5 { -137. } else { -63. });
            house.halo(p, v(55., 73.), a(orange, 0.83));
            house.rect(p, v(34., 53.), night);
            house.wash(p, v(27., 46.), ink(0xFF7020), ink(0xFFF099));
            house.flame(p + v(0., 17.), 15., 51., i);
            house.rect(p, v(3., 48.), night);
            house.rect(p, v(31., 4.), night);
        }
        house.rect(v(90., -40.), v(45., 80.), night);
        house.rect(v(0., 0.), v(446., 12.), night);
        for x in [-203., -151., -85., 26., 133., 204.] {
            house.rect(v(x, 2.), v(11., 42.), night);
        }
        house.halo(v(-61., -151.), v(137., 69.), a(orange, 0.79));
        for i in 0..14 {
            let q = rnd(i, 87);
            let foot = v(-148. + 180. * rnd(i, 2), -111. - q * 59.);
            house.flame(foot, 13. + 21. * rnd(i, 12), 42. + 88. * q, 91 + i);
        }
        house.embers(v(0., -171.), v(220., 395.), 73);
    }

    pub(super) fn pentagram(&mut self, h: Vec2) {
        let t = self.t;
        let (red, soot) = (ink(0xFF100D), ink(0x130105));
        let r = 0.84 * h.min_elem();
        self.wash(Vec2::ZERO, h * 2., ink(0x060105), ink(0x2F0309));
        self.halo(Vec2::ZERO, Vec2::splat(r * 1.65), a(red, 0.28));
        for i in 0..26 {
            let angle = i as f32 * 2.4 + t * 0.047;
            let p = Vec2::angled(angle) * r * (0.92 + 0.18 * (angle * 5. + t * 0.44).sin());
            self.halo(p, v(0.48, 0.36) * r, a(red, 0.11 + 0.07 * (t + i as f32).cos()));
        }
        self.dot(Vec2::ZERO, r * 1.065, a(soot, 0.87));
        for (scale, width, alpha) in [(1.112, 1.6, 0.49), (1.073, 4.1, 0.9), (1.024, 1.4, 0.95)] {
            let ring: Vec<_> = (0..=128).map(|k| Vec2::angled(k as f32 * TAU / 128.) * (r * scale)).collect();
            self.tube(&ring, width, red, alpha);
        }
        let points: [_; 6] = std::array::from_fn(|i| Vec2::angled(PI * (0.5 + i as f32 * 0.8)) * r);
        self.tube(&points, 8., red, 0.81);
        // One incandescent section follows the entire continuous line.
        let track = (t / 2.).rem_euclid(5.);
        for i in 0..5 {
            let x = (track - i as f32).rem_euclid(5.);
            if x < 1.45 {
                let p = |k: f32| points[i] + (points[i + 1] - points[i]) * k.clamp(0., 1.);
                self.tube(&[p(x - 0.44), p(x)], 5., ink(0xFF6936), 0.92);
                if x < 1. { self.gleam(p(x), 17., ink(0xFFF2C8)); }
            }
        }
        self.halo(Vec2::ZERO, v(h.x, r * 0.81), a(soot, 0.74 - 0.24 * self.cues.free));
        for side in [-1., 1.] {
            for i in 0..5 {
                let x = side * (0.91 * h.x - 55. * i as f32);
                let height = (0.13 + 0.39 * rnd(i, if side > 0. { 78 } else { 63 })) * h.y;
                let top = v(x, h.y - height);
                let (p, u) = (self.at(top), self.u);
                self.out.net(11, 6, &|x, y| {
                    let light = (1. - y).powi(2) * (0.59 + 0.41 * (x * PI).sin());
                    (p + v(39. * (x - 0.5), y * height) * u, blend(soot, ink(0xF9B47A), light))
                });
                for k in 0..3 {
                    let from = top + v(12. * (k as f32 - 1.), 2.);
                    let to = from + v(0., 4. + rnd(3 * i + k, 38) * 0.23 * height);
                    let wax = ink(0xEEAF80);
                    self.line([from, to], 5., wax);
                    self.dot(to, 2.7, wax);
                }
                self.oval(top, v(20., 6.), ink(0xFFE0A4));
                self.line([top, top - v(2., 11.)], 2.5, soot);
                self.halo(top - v(0., 22.), v(63., 112.), a(ink(0xFF640A), 0.48));
                self.flame(top - v(0., 4.), 12., 56., i + if side > 0. { 6 } else { 0 });
            }
        }
        self.embers(v(0., h.y), v(h.x * 1.24, 1.95 * h.y), 78);
    }
}
