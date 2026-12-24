//! Four rooms and roads one would rather not be in: a padded cell, a moor with a black dog, a
//! castle laboratory and a farm at dusk. Nobody is hurt in any of them.
use super::*;

impl Art<'_> {
    /// One padded wall: its corners (above and below at the far end, then at the near one), how
    /// many pads stand on it, and how much nearer its near end is (1: a wall seen straight on).
    fn padding(&mut self, [a, b, c, d]: [Vec2; 4], [across, down]: [usize; 2], near: f32, lamp: Vec2, base: Color32) {
        const FINE: usize = 10;
        // (The light on two pads, once: all of them are the same.)
        let high = |x: f32, y: f32| ((PI * (x + y)).sin() * (PI * (x - y)).sin()).abs().sqrt();
        let pad: [f32; FINE * FINE] = std::array::from_fn(|i| {
            let (x, y) = ((i % FINE) as f32 / FINE as f32, (i / FINE) as f32 / FINE as f32);
            0.4 + 0.46 * high(x, y) + 0.75 * (high(x, y + 0.05) - high(x, y - 0.05)) + 0.28 * (high(x + 0.05, y) - high(x - 0.05, y))
        });
        let (mid, u, reach) = (self.mid, self.u, 1. / (0.9 * (d - a).length().max(700.)));
        let (nx, ny) = (across * FINE + 1, down * FINE + 1);
        self.out.net(nx, ny, &|x, y| {
            let s = x * near / (1. - (1. - near) * x);
            let p = (a + (d - a) * s) * (1. - y) + (b + (c - b) * s) * y;
            let (i, k) = ((x * (nx - 1) as f32).round() as usize % FINE, (y * (ny - 1) as f32).round() as usize % FINE);
            let light = 0.16 + 1.05 * (-(p - lamp).length_sq() * reach * reach * 2.2).exp();
            (mid + p * u, blend(BLACK, base, (pad[k * FINE + i] * light).clamp(0., 1.)))
        });
    }

    pub(super) fn padded_cell(&mut self, h: Vec2) {
        let (t, Cues { free, peak, gaze, .. }) = (self.t, self.cues);
        let cloth = ink(0xF3E7B4);
        let swing = 0.2 * (0.9 * t).sin();
        let hook = v(0., -1.05 * h.y);
        let lamp = hook + Vec2::angled(0.5 * PI + swing) * 0.3 * h.y;
        // The back wall and the four about it.
        let (wall, mid) = (v(0.74 * h.x, 0.62 * h.y), v(0., -0.05 * h.y));
        let q = |x: f32, y: f32| mid + v(x, y) * wall;
        let e = |x: f32, y: f32| v(x * 1.03 * h.x, y * 1.03 * h.y);
        let (n, m) = ((wall.x / 62.).round().max(3.) as usize, (wall.y / 62.).round().max(3.) as usize);
        self.padding([q(-1., -1.), q(-1., 1.), q(1., 1.), q(1., -1.)], [n, m], 1., lamp + v(0., 0.2 * h.y), cloth);
        for side in [-1., 1.] {
            self.padding([q(side, -1.), q(side, 1.), e(side, 1.), e(side, -1.)], [3, m], 0.66, lamp, blend(cloth, BLACK, 0.12));
            self.padding([q(-1., side), q(1., side), e(1., side), e(-1., side)], [3, n], 0.6, lamp, blend(cloth, BLACK, if side > 0. { 0.2 } else { 0.4 }));
        }
        let tuft = |i: usize, k: usize| q(i as f32 / n as f32 - 1., k as f32 / m as f32 - 1.);
        for k in 0..2 * m {
            for i in 0..=2 * n {
                if (i + k) % 2 == 0 {
                    for to in [i.wrapping_sub(1), i + 1].into_iter().filter(|to| *to <= 2 * n) {
                        self.line([tuft(i, k), tuft(to, k + 1)], 4.5, a(ink(0x1E1A0E), 0.6));
                    }
                }
            }
        }
        for i in 0..=2 * n {
            for k in 0..=2 * m {
                if (i + k) % 2 == 0 {
                    let p = tuft(i, k);
                    self.dot(p, 4.2, ink(0x2A2414));
                    self.dot(p - v(0.9, 1.2), 1.9, ink(0xE8DCA8));
                }
            }
        }
        // The door in the left wall, and who looks in.
        let on = |x: f32, y: f32| {
            let s = x * 0.66 / (1. - 0.34 * x);
            let (a, b) = (q(-1., -1.) + (e(-1., -1.) - q(-1., -1.)) * s, q(-1., 1.) + (e(-1., 1.) - q(-1., 1.)) * s);
            a + (b - a) * y
        };
        self.shape([on(0.25, 0.27), on(0.78, 0.27), on(0.78, 1.), on(0.25, 1.)], ink(0x14120C));
        self.shape([on(0.29, 0.3), on(0.74, 0.3), on(0.74, 1.), on(0.29, 1.)], ink(0x4C4A40));
        self.shape([on(0.37, 0.4), on(0.66, 0.4), on(0.66, 0.47), on(0.37, 0.47)], ink(0x080705));
        let blink = smooth(((0.23 * t).fract() - 0.5).abs() * 60.);
        for x in [0.46, 0.57] {
            let p = on(x, 0.435);
            self.halo(p, v(14., 9.), a(ink(0xFFE36A), 0.4 * blink));
            self.oval(p, v(5.4, 4.2 * blink + 0.3), ink(0xFFEFA0));
            self.dot(p + v(1.8 * gaze + 1.4, 0.), 2. * blink, BLACK);
        }
        for i in 0..5 {
            let x = 0.4 + 0.06 * i as f32;
            self.line([on(x, 0.4), on(x, 0.47)], 2.4, ink(0x6E6B5C));
        }
        self.dot(on(0.69, 0.66), 5., ink(0xA8A48C));
        // Days counted on the wall across from it.
        for i in 0..18 {
            let (group, k) = (i / 5, i % 5);
            let right = |x: f32, y: f32| { let p = on(x, y); v(-p.x, p.y) };
            let (x, y) = (0.3 + 0.13 * (group % 3) as f32, 0.42 + 0.14 * (group / 3) as f32);
            let c = a(ink(0x2C1C10), 0.85);
            if k < 4 {
                let x = x + 0.022 * k as f32;
                self.line([right(x, y), right(x + 0.004, y + 0.085)], 3., c);
            } else {
                self.line([right(x - 0.014, y + 0.07), right(x + 0.082, y + 0.016)], 3., c);
            }
        }
        let s = (h.y / 500.).min(h.x / 420.) * mix(0.68, 1.3, free);
        let at = v(0., h.y * mix(1., 1.04, free));
        self.halo(at, v(260., 40.) * s, a(BLACK, 0.75));
        self.local(at, s).patient(peak, gaze);
        // The bare bulb.
        self.line([hook, lamp], 3., ink(0x0C0A06));
        self.halo(lamp, Vec2::splat(0.62 * h.y), a(ink(0xFFE8A0), 0.3 + 0.03 * (9. * t).sin() * (2.3 * t).sin()));
        self.rect(lamp - v(0., 15.), v(15., 22.), ink(0x17140D));
        self.dot(lamp + v(0., 8.), 17., ink(0xFFF4C8));
        self.dot(lamp + v(0., 9.), 10., WHITE);
        self.halo(Vec2::ZERO, h * v(1.0, 0.56), a(ink(0x0B0905), 0.55 * (1. - free)));
    }

    /// He sits in his jacket and rocks. His eyes follow the words.
    fn patient(&mut self, peak: f32, gaze: f32) {
        let t = self.t;
        let (cloth, fold, dark) = (ink(0xF2EACF), ink(0x8C8262), ink(0x2A2418));
        let (skin, pale) = (ink(0xE8CBA4), ink(0x9A7656));
        let rock = 0.05 * (1.5 * t).sin();
        let turn = Rot2::from_angle(rock);
        let on = |x: f32, y: f32| turn * v(x, y);
        let put = |art: &mut Self, path: &'static str, side: f32, heights: [f32; 2], colours: [Color32; 2]| {
            art.part(path, Vec2::ZERO, rock, v(side, 1.), heights, colours);
        };
        self.cast("M 0 -60 C 44 -70 118 -62 150 -30 C 162 -8 140 8 104 8 C 60 10 30 4 0 2 W", [-66., 8.], [ink(0xD8CDA8), dark]);
        self.line([v(-120., -26.), v(-60., -34.), v(4., -12.)], 3., a(dark, 0.6));
        self.line([v(120., -26.), v(60., -34.), v(-4., -12.)], 3., a(dark, 0.6));
        put(self, "M 0 -212 C 30 -212 46 -200 70 -190 C 102 -174 112 -132 110 -92 C 108 -58 96 -34 80 -26 L 0 -22 W", 1., [-212., -22.], [cloth, fold]);
        // Sleeves crossed and buckled behind him.
        for side in [-1., 1.] {
            put(self, "M 64 -190 C 108 -176 124 -132 112 -96 C 100 -66 24 -56 -84 -66 L -90 -98 C -24 -92 44 -100 62 -122 C 70 -140 66 -160 56 -176", side, [-190., -58.], [cloth, blend(cloth, fold, 0.75)]);
            let edge = [on(side * 112., -96.), on(side * 86., -74.), on(side * 20., -62.), on(side * -84., -66.)];
            self.line(edge, 3., a(dark, 0.75));
            self.line([on(side * 60., -124.), on(side * 20., -104.), on(side * -90., -98.)], 2.4, a(dark, 0.6));
        }
        for y in [-152., -40.] {
            self.line([on(-84., y), on(0., y + 6.), on(84., y)], 9., ink(0x6E5432));
            self.rect(on(0., y + 6.), v(24., 18.), ink(0xC9C4B4));
            self.rect(on(0., y + 6.), v(13., 8.), ink(0x4A3820));
        }
        put(self, "M 0 -224 C 24 -224 34 -214 36 -200 C 24 -186 10 -182 0 -182 W", 1., [-224., -182.], [cloth, fold]);
        // His head sways a little more than the rest of him.
        let (neck, tilt) = (on(0., -206.), rock * 1.6 + 0.09 * (0.7 * t).sin());
        let turn = Rot2::from_angle(tilt);
        let up = |x: f32, y: f32| neck + turn * v(x, y);
        let head = |art: &mut Self, path: &'static str, heights: [f32; 2], colours: [Color32; 2]| art.part(path, neck, tilt, Vec2::splat(1.), heights, colours);
        for i in 0..17 {
            let f = i as f32 / 16.;
            let d = turn * Vec2::angled(-PI * (1.06 - 1.12 * f));
            let long = 60. + 22. * rnd(i, 8) + 3. * (2. * t + i as f32).sin();
            let root = up(0., -54.);
            let side = d.rot90() * 11.;
            self.shape([root + d * 34. - side, root + d * long + side * (rnd(i, 9) - 0.5), root + d * 34. + side], blend(ink(0x2A1C12), ink(0x6A4A2C), rnd(i, 4)));
        }
        head(self, "M 0 -104 C 38 -104 50 -76 47 -48 C 45 -18 24 4 0 5 W", [-104., 5.], [skin, pale]);
        for side in [-1., 1.] {
            head(self, "M 44 -58 C 56 -64 58 -40 44 -34", [-60., -34.], [skin, pale]);
            self.oval(up(side * 48., -48.), v(7., 11.), pale);
            let wide = if side < 0. { 15. } else { 11.5 } * (1. + 0.12 * peak);
            let eye = up(side * 19., -52.);
            self.oval(eye, v(wide + 4., wide + 5.), a(ink(0x6A3A34), 0.75));
            self.oval(eye, v(wide, wide + 1.), ink(0xFFFDF0));
            let look = eye + v(7. * gaze, 3. + 2. * (0.6 * t).sin());
            self.dot(look, 4.6, ink(0x23180C));
            self.dot(look - v(1.4, 1.6), 1.5, WHITE);
            self.line([up(side * 6., -72. - 3. * side), up(side * 22., -80. + 4. * side), up(side * 36., -73.)], 4., ink(0x3A2716));
        }
        self.line([up(-3., -46.), up(-7., -30.), up(3., -28.)], 3., a(ink(0x6A4630), 0.9));
        let grin = 6. + 9. * peak;
        self.shape([up(-25., -22.), up(-12., -17.), up(0., -16.), up(12., -17.), up(26., -24.), up(16., -10. + 0.7 * grin), up(0., -7. + grin), up(-16., -9. + 0.7 * grin)], ink(0x2C0E0C));
        self.shape([up(-21., -20.), up(-10., -16.), up(0., -15.), up(10., -16.), up(22., -21.), up(14., -10.), up(0., -8.), up(-14., -10.)], ink(0xF4EBCB));
        for x in [-13., -6., 1., 8., 15.] {
            self.line([up(x, -18.), up(x, -9.)], 1.6, ink(0x5A4630));
        }
    }

    /// "Black Dog": a hound as black as the night before a moor in the moonlight.
    pub(super) fn hound(&mut self, h: Vec2) {
        let (t, Cues { free, peak, gaze, .. }) = (self.t, self.cues);
        let (night, slate, mist) = (ink(0x04070D), ink(0x24384E), ink(0x9DB4C8));
        self.wash(Vec2::ZERO, h * 2., night, slate);
        self.stars(v(h.x, 0.8 * h.y), 70, 0.);
        let (moon, r) = (v(0.52 * h.x, -0.58 * h.y), 0.17 * h.min_elem());
        self.halo(moon, Vec2::splat(4.2 * r), a(ink(0x86A8C8), 0.5));
        self.dot(moon, r, ink(0xEAF0F2));
        for i in 0..11 {
            self.dot(moon + Vec2::angled(TAU * rnd(i, 12)) * (0.76 * r * rnd(i, 18).sqrt()), r * (0.06 + 0.14 * rnd(i, 9)), a(ink(0xA8B8C4), 0.5));
        }
        self.mist(h, [-0.55 * h.y, 0.1 * h.y, 0.012], 7, a(ink(0x1A2838), 0.75), 20);
        self.hills(h, 0.36 * h.y, 0.11 * h.y, 700., ink(0x15222F));
        self.mist(h, [0.36 * h.y, 0.08 * h.y, 0.02], 6, a(mist, 0.16), 30);
        for (x, size, seed) in [(-0.8, 1., 3), (0.86, 0.84, 9), (-0.5, 0.42, 14), (0.55, 0.36, 21)] {
            self.bare_tree(v(x * h.x, 0.66 * h.y), 0.36 * h.y * size, seed, blend(ink(0x05080C), slate, 0.5 - 0.42 * size));
        }
        self.hills(h, 0.72 * h.y, 0.1 * h.y, 100., ink(0x070C12));
        self.mist(h, [0.62 * h.y, 0.12 * h.y, 0.03], 8, a(mist, 0.17), 40);
        let s = (h.y / 500.).min(h.x / 330.) * mix(0.62, 1.24, free);
        let at = v(0.02 * h.x * (0.4 * t).sin(), h.y * mix(0.68, 0.24, free) + 5. * s * (1.6 * t).sin());
        self.halo(at - v(0., 40. * s), v(390., 380.) * s, a(ink(0x7E9CB8), 0.34));
        self.local(at, s).dog(peak, gaze);
        self.mist(h, [0.95 * h.y, 0.13 * h.y, 0.05], 9, a(mist, 0.2), 50);
        self.halo(v(0., -0.02 * h.y), h * v(0.95, 0.42), a(ink(0x03060A), 0.42 * (1. - free)));
    }

    /// A tree without leaves, every bough forking in two.
    fn bare_tree(&mut self, foot: Vec2, tall: f32, seed: usize, c: Color32) {
        let sway = 0.012 * (0.7 * self.t + seed as f32).sin();
        let mut boughs = vec![(foot, -0.5 * PI + 0.1 * (rnd(seed, 1) - 0.5), 0.3 * tall, 0.06 * tall)];
        let mut i = 0;
        while i < boughs.len().min(63) {
            let (from, way, long, wide) = boughs[i];
            let bend = (rnd(i, seed as u32 + 2) - 0.5) * 0.5;
            let knee = from + Vec2::angled(way) * long * 0.55;
            let tip = knee + Vec2::angled(way + bend) * long * 0.5;
            self.line([from, knee, tip], wide, c);
            for side in [-1., 1.] {
                boughs.push((tip, way + bend + sway + side * (0.26 + 0.4 * rnd(2 * i + (side > 0.) as usize, seed as u32 + 5)), long * (0.68 + 0.2 * rnd(i, seed as u32 + 7)), 0.62 * wide));
            }
            i += 1;
        }
    }

    fn dog(&mut self, peak: f32, gaze: f32) {
        let t = self.t;
        let (black, fur, rim) = (ink(0x030508), ink(0x1C2735), ink(0xA9C4DC));
        let amber = ink(0xFFA21E);
        // Fur stands off the outline of head and neck, lit from behind.
        let edge = [v(54., -178.), v(84., -248.), v(118., -306.), v(154., -338.), v(172., -270.), v(180., -196.), v(178., -128.), v(200., -84.), v(210., -34.), v(204., 14.), v(212., 66.), v(236., 130.), v(262., 210.), v(290., 330.)];
        self.pair("M 0 -40 C 60 -60 160 -60 196 0 C 204 60 230 120 262 210 L 300 360 L 0 360", [-60., 330.], [fur, black]);
        for side in [-1., 1.] {
            for (k, pair) in edge.windows(2).enumerate() {
                let along = pair[1] - pair[0];
                let out = -along.normalized().rot90();
                let n = (along.length() / 9.) as usize;
                for i in 0..n {
                    let f = (i as f32 + rnd(i, k as u32)) / n as f32;
                    let (long, p) = (if k < 4 { 9. } else { 20. } * (0.5 + 0.9 * rnd(i, k as u32 + 30)), pair[0] + along * f);
                    let tip = p - out * long + v(0., 0.7 * long + 1.6 * (1.7 * t + p.y * 0.03).sin());
                    let q = |p: Vec2| v(side * p.x, p.y);
                    self.shape([q(p - along.normalized() * 6.), q(tip), q(p + along.normalized() * 6.)], blend(black, rim, 0.12 + 0.3 * rnd(i, k as u32 + 60)));
                }
            }
        }
        self.pair("M 0 -158 C 22 -160 42 -168 60 -182 C 84 -240 116 -300 156 -338 C 172 -270 184 -196 178 -128 C 200 -90 214 -40 206 8 C 214 30 204 44 196 52 C 198 80 182 100 168 112 C 160 150 132 180 112 204 C 92 244 46 266 0 268", [-338., 268.], [fur, black]);
        self.pair("M 92 -196 C 108 -236 128 -272 148 -300 C 156 -250 158 -200 154 -160 C 138 -150 112 -160 92 -196", [-300., -150.], [ink(0x0B0F16), ink(0x2E2A34)]);
        // Planes of brow, cheek and muzzle catch what light there is.
        self.pair("M 6 -146 C 40 -152 64 -160 84 -140 C 112 -116 140 -92 150 -64 C 118 -86 78 -86 44 -58 C 26 -44 12 -70 6 -146", [-160., -44.], [ink(0x3A4C62), ink(0x111924)]);
        self.pair("M 60 26 C 104 40 152 30 186 6 C 186 58 160 96 116 122 C 96 96 78 60 60 26", [6., 122.], [ink(0x2A394C), black]);
        self.cast("M 0 -112 C 16 -100 22 -60 30 -22 C 36 20 62 58 74 98 C 80 132 56 160 0 164 W", [-112., 164.], [ink(0x31414F), ink(0x0A0F15)]);
        self.cast("M 0 -100 C 6 -60 10 0 12 60 L 0 84 W", [-100., 84.], [a(rim, 0.2), a(rim, 0.03)]);
        for side in [-1., 1.] {
            self.line([v(side * 58., -184.), v(side * 86., -248.), v(side * 118., -304.), v(side * 156., -338.)], 3.6, a(rim, 0.95));
            self.line([v(side * 156., -338.), v(side * 172., -268.), v(side * 180., -196.), v(side * 178., -128.), v(side * 202., -80.)], 2.6, a(rim, 0.7));
        }
        // Teeth: he shows more of them as the song climbs.
        let snarl = 0.35 + 0.65 * peak;
        self.pair("M 0 168 C 34 172 70 164 98 140 C 100 178 72 214 40 226 C 20 232 8 232 0 232", [140., 232.], [ink(0x2C070A), black]);
        self.pair("M 0 196 C 20 196 38 192 46 184 C 40 206 22 222 0 224", [184., 224.], [ink(0xB03A44), ink(0x4A1018)]);
        for side in [-1., 1.] {
            for i in 0..6 {
                let (x, long) = (side * (13. + 14.5 * i as f32), if i == 2 { 44. } else { 17. - 1.4 * i as f32 });
                let y = 166. - 0.004 * x * x;
                self.shape([v(x - 6.4, y), v(x + side * -1.5, y + long * snarl), v(x + 6.4, y)], blend(ink(0xF2EEDC), rim, 0.2));
                if i < 5 {
                    let (x, long) = (x + side * 7., if i == 2 { 26. } else { 12. });
                    self.shape([v(x - 5., 224. - 0.004 * x * x), v(x, 224. - long * snarl), v(x + 5., 224. - 0.004 * x * x)], ink(0xB9BDB4));
                }
            }
            self.line([v(0., 160.), v(side * 40., 168.), v(side * 76., 158.), v(side * 104., 132.)], 5., black);
            for i in 0..6 {
                self.dot(v(side * (30. + 9. * (i % 3) as f32), 118. + 13. * (i / 3) as f32), 1.8, black);
            }
        }
        self.cast("M 0 84 C 28 84 50 92 50 108 C 48 128 24 142 0 146 W", [84., 146.], [ink(0x2A323E), black]);
        self.line([v(-30., 92.), v(0., 88.), v(30., 92.)], 4., a(rim, 0.7));
        self.pair("M 12 112 C 22 104 38 106 40 114 C 34 122 22 124 12 112", [104., 124.], [BLACK, BLACK]);
        // The eyes, the only warm light far and wide.
        let blink = smooth(((0.17 * t + 0.31).fract() - 0.5).abs() * 70.);
        for side in [-1., 1.] {
            let eye = v(side * 82., -22.);
            self.halo(eye, v(190., 150.), a(amber, (0.2 + 0.2 * peak) * blink));
            self.halo(eye, v(74., 46.), a(amber, 0.4 * blink));
            self.part("M -40 8 C -26 -20 10 -30 38 -14 C 30 12 -8 24 -40 8", eye, 0., v(side, 1.), [-30., 24.], [BLACK, black]);
            self.part("M -32 6 C -20 -14 8 -22 31 -11 C 24 9 -6 18 -32 6", eye, 0., v(side, blink.max(0.04)), [-22., 18.], [ink(0xFFE27A), ink(0xE2620A)]);
            let look = eye + v(9. * gaze, 0.);
            self.oval(look, v(7.6, 13. * blink), BLACK);
            self.dot(look + v(-4., -5.), 3. * blink, ink(0xFFF8DC));
        }
        for i in 0..8 {
            let f = (0.24 * t + i as f32 / 8.).fract();
            let side = if i % 2 == 0 { -1. } else { 1. };
            self.halo(v(side * (26. + 90. * f), 122. + 60. * f), v(30. + 80. * f, 16. + 36. * f), a(ink(0xC4D6E4), 0.26 * (PI * f).sin()));
        }
    }
}
