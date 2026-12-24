//! A quest told once from the first word to the last, whatever its length: dawn at the castle, the
//! ride, the dark forest, the dragon, the sword in the stone and the way home.
use super::*;

/// A hoofed leg: how far its upper part swings and how far the lower one folds back.
fn leg(phase: f32, reach: f32, rest: f32) -> [f32; 2] {
    let upper = rest + reach * phase.sin();
    [upper, upper - 0.12 - 1.5 * reach * phase.cos().max(0.)]
}

impl Art<'_> {
    /// A round limb along a curve: `at` its middle (0-1), `wide` half its width there, lit from above.
    pub(super) fn limb(&mut self, n: usize, at: impl Fn(f32) -> Vec2, wide: impl Fn(f32) -> f32, [light, dark]: [Color32; 2]) {
        let (mid, u) = (self.mid, self.u);
        self.out.net(n, 6, &|x, y| {
            let way = (at((x + 0.02).min(1.)) - at((x - 0.02).max(0.))).normalized();
            let (side, q) = (way.rot90(), 2. * y - 1.);
            // (Up is up, whichever way the limb runs.)
            let lit = 0.5 - 0.5 * q * side.y.signum() * side.y.abs().max(0.3);
            (mid + (at(x) + side * q * wide(x)) * u, blend(dark, light, lit.powf(1.5)))
        });
    }

    /// A ray of light from `from`, as wide at its end as `spread` of its length, fading on the way.
    pub(super) fn ray(&mut self, from: Vec2, way: Vec2, spread: f32, c: Color32) {
        let (mid, u, side) = (self.mid, self.u, way.rot90() * spread);
        self.out.net(5, 5, &|x, y| (mid + (from + way * x + side * (x + 0.02) * (2. * y - 1.)) * u, a(c, (1. - x).powi(2) * (1. - (2. * y - 1.).powi(2)))));
    }

    /// "Emerald Sword".
    pub(super) fn quest(&mut self, h: Vec2) {
        let Cues { free, peak, way, .. } = self.cues;
        // Where each part of the tale begins; it melts into the next.
        const PARTS: [f32; 6] = [0., 0.13, 0.36, 0.56, 0.76, 0.91];
        const MELT: f32 = 0.012;
        let now = PARTS.iter().rposition(|p| way >= *p).unwrap_or(0);
        self.tale(now, h);
        if let Some(next) = PARTS.get(now + 1).filter(|next| way > **next - MELT) {
            let mark = self.out.mark();
            self.tale(now + 1, h);
            let share = smooth(1. - (next - way) / MELT);
            self.out.dim(mark, &|_| share);
        }
        // In every chorus he sees what he rides for.
        let seen = peak * (1. - free) * if now >= 4 { 0. } else { 1. };
        if seen > 0.02 {
            let mark = self.out.mark();
            self.emerald(v(0., -0.1 * h.y), 0.0051 * h.y, 0., 1.);
            self.out.dim(mark, &|_| 0.6 * seen);
        }
        self.halo(v(0., -0.02 * h.y), h * v(0.95, 0.42), a(ink(0x03100C), 0.5 * (1. - free)));
    }

    fn tale(&mut self, part: usize, h: Vec2) {
        let (t, free) = (self.t, self.cues.free);
        let s = (h.y / 500.).min(h.x / 420.);
        let near = mix(0.8, 1.35, free);
        let ground = 0.86 * h.y;
        match part {
            0 => {
                self.sky(h, [0x1A2C5E, 0xF2A06A, 0xFFE3A0], v(-0.42 * h.x, 0.34 * h.y), 0.2);
                self.ridges(h, [0x7A6A94, 0x4E5678, 0x2E4A54], 0.);
                self.castle(v(0.56 * h.x, 0.52 * h.y), 1.05 * s, ink(0x2A3650), ink(0xFFC98A), 0.6);
                self.flock(v(-0.1 * h.x, -0.52 * h.y), s);
                self.meadow(h, ground, 0., 0x2C5A3E);
                self.knight(v(-0.24 * h.x, ground - 58. * s * near), s * near, 0., ink(0xFFD9A0), true);
            }
            1 => {
                self.sky(h, [0x1E5A9A, 0x8AC4DC, 0xFFEBB8], v(0.5 * h.x, -0.42 * h.y), 0.13);
                self.mist(h, [-0.5 * h.y, 0.13 * h.y, 0.02], 9, a(ink(0xFFF6E4), 0.42), 100);
                self.ridges(h, [0x7C9CB8, 0x4E7E7E, 0x2F6648], 30. * t);
                self.meadow(h, ground, 330. * t, 0x2E6A3A);
                let at = v(0.12 * h.x * (0.13 * t).sin(), ground - (62. + 7. * (11. * t).sin()) * s * near);
                self.knight(at, s * near, 1., ink(0xFFF0C8), true);
                for i in 0..10 {
                    let f = (1.7 * t + i as f32 / 10.).fract();
                    let p = v(at.x - (90. + 190. * f) * s * near, ground - 30. * f * s * near);
                    self.halo(p, v(34., 17.) * s * near * (0.5 + f), a(ink(0xE8D8A8), 0.4 * (1. - f)));
                }
            }
            2 => {
                self.wash(Vec2::ZERO, h * 2., ink(0x04080F), ink(0x143A3A));
                self.halo(v(0.3 * h.x, 0.1 * h.y), v(0.8, 0.9) * h.y, a(ink(0x4E9A92), 0.42));
                for (k, c, speed, wide, n) in [(0, 0x12302E_u32, 26., 0.05, 11), (1, 0x0A1E1E, 70., 0.075, 9), (2, 0x050F10, 150., 0.11, 6)] {
                    self.trunks(h, ink(c), speed * t, wide * h.y, n, k);
                    self.mist(h, [0.7 * h.y, 0.13 * h.y, 0.02 + 0.01 * k as f32], 5, a(ink(0x8AD0C0), 0.13), 110 + k);
                }
                for i in 0..9 {
                    // Whoever lives here looks on.
                    let p = v((2. * rnd(i, 121) - 1.) * 0.95 * h.x, mix(0.32, 0.74, rnd(i, 122)) * h.y);
                    let open = smooth((0.5 - ((0.11 + 0.05 * rnd(i, 123)) * t + rnd(i, 124)).fract()).abs() * 9. - 1.2);
                    for side in [-1., 1.] {
                        let eye = p + v(side * 9. * s, 0.);
                        self.halo(eye, v(20., 13.) * s, a(ink(0xFFD84A), 0.5 * open));
                        self.oval(eye, v(5., 3.4 * open) * s, ink(0xFFE98A));
                    }
                }
                self.meadow(h, ground, 150. * t, 0x0C2620);
                let at = v(-0.05 * h.x, ground - (62. + 4. * (8. * t).sin()) * s * near);
                self.halo(at + v(60., -120.) * s * near, Vec2::splat(240. * s * near), a(ink(0xFFB04A), 0.4));
                self.knight(at, s * near, 0.72, ink(0xFFB45A), false);
            }
            3 => {
                self.wash(Vec2::ZERO, h * 2., ink(0x12040A), ink(0x7A1E12));
                self.halo(v(0.35 * h.x, 0.7 * h.y), v(1.2, 0.8) * h.y, a(ink(0xFF6A1E), 0.6));
                self.hills(h, 0.5 * h.y, 0.42 * h.y, 200., ink(0x2A0C10));
                self.hills(h, 0.74 * h.y, 0.3 * h.y, 900., ink(0x16060A));
                self.wash(v(0., 0.93 * h.y), v(2. * h.x, 0.16 * h.y), ink(0x1C0A0A), ink(0x080304));
                let big = s * mix(0.8, 1.12, free);
                self.dragon(v((0.62 * h.x).min(430. * s), 0.92 * h.y), big);
                self.hero(v(-(0.5 * h.x).min(330. * s), 0.93 * h.y), 0.92 * s * near, 0, ink(0xFF9A4A));
                self.embers(v(0., h.y), v(h.x, 1.9 * h.y), 50);
            }
            4 => {
                self.wash(Vec2::ZERO, h * 2., ink(0x010806), ink(0x0A2A20));
                let sword = v(0., mix(0.78, 0.62, free) * h.y);
                self.shape([v(-0.1 * h.x, -h.y), v(0.1 * h.x, -h.y), sword + v(0.3 * h.y, 0.16 * h.y), sword + v(-0.3 * h.y, 0.16 * h.y)], a(ink(0xA8FFD8), 0.13));
                self.shape([v(-0.045 * h.x, -h.y), v(0.045 * h.x, -h.y), sword + v(0.17 * h.y, 0.16 * h.y), sword + v(-0.17 * h.y, 0.16 * h.y)], a(ink(0xD8FFEC), 0.13));
                // Walls of the cave hang in from both sides.
                let (mid, u) = (self.mid, self.u);
                for side in [-1., 1.] {
                    for (k, c) in [(0, ink(0x0C2A21)), (1, ink(0x071812)), (2, ink(0x030A08))] {
                        let deep = |i: usize| 0.5 - 0.15 * k as f32 - 0.24 * (PI * i as f32 / 24.).sin() + 0.1 * (rnd(i, 130 + k) - 0.5) + 0.05 * (0.9 * i as f32 + k as f32).sin();
                        self.out.net(4, 25, &|x, y| {
                            let i = (y * 24.).round() as usize;
                            let edge = 1.05 - deep(i).max(0.02);
                            (mid + v(side * mix(edge, 1.1, x) * h.x, (2.2 * y - 1.1) * h.y) * u, blend(blend(c, ink(0x2FE48A), 0.16 * y * (1. - x)), BLACK, 0.4 * x))
                        });
                    }
                }
                for i in 0..13 {
                    let (x, long) = (mix(0.16, 0.95, rnd(i, 140)) * h.x * if i % 2 == 0 { 1. } else { -1. }, (0.12 + 0.24 * rnd(i, 141)) * h.y);
                    self.shape([v(x - 0.12 * long, -h.y), v(x + 0.14 * long, -h.y), v(x + 0.01 * long, -h.y + long)], ink(0x04100D));
                }
                self.halo(v(0., 0.96 * h.y), v(0.9 * h.x, 0.2 * h.y), a(ink(0x2FE48A), 0.32));
                self.shape([sword + v(-120., 150.) * s, sword + v(-92., 62.) * s, sword + v(-40., 40.) * s, sword + v(34., 36.) * s, sword + v(88., 60.) * s, sword + v(126., 150.) * s], ink(0x2C3A36));
                self.shape([sword + v(-92., 62.) * s, sword + v(-40., 40.) * s, sword + v(34., 36.) * s, sword + v(88., 60.) * s, sword + v(20., 76.) * s, sword + v(-50., 74.) * s], ink(0x5E7A6E));
                // It leaves the stone as the last notes come.
                let drawn = smooth((self.cues.way - 0.86) / 0.045);
                let at = sword + v(0., -26. - 70. * drawn) * s;
                let mark = self.out.mark();
                self.emerald(at, 0.92 * s, PI, 1.);
                let line = self.mid.y + (sword.y + 50. * s) * self.u;
                self.out.keep(mark, &|p| line - p.y);
                self.hero(sword + v(-170., 128.) * s, 0.8 * s * mix(1., 1.2, free), 1, ink(0x7CFFC0));
                for i in 0..40 {
                    let f = (0.12 * t + rnd(i, 150)).fract();
                    let p = sword + v((rnd(i, 151) - 0.5) * 420. + 20. * (t + i as f32).sin(), 110. - 460. * f) * s;
                    self.dot(p, (1. + 2.4 * rnd(i, 152)) * s, a(ink(0xA8FFD0), 0.8 * (PI * f).sin()));
                }
            }
            _ => {
                self.sky(h, [0x2A1A54, 0xE8623A, 0xFFD27A], v(0.36 * h.x, 0.36 * h.y), 0.24);
                self.ridges(h, [0x7A3E62, 0x4E2A52, 0x2A2240], 0.);
                self.castle(v(-0.58 * h.x, 0.55 * h.y), 0.86 * s, ink(0x2A1A3A), ink(0xFFC27A), 1.);
                self.meadow(h, ground, 0., 0x1C2E34);
                let at = v(0.14 * h.x, ground - 74. * s * near);
                let tip = at + v(-4., -196.) * s * near;
                self.ray(tip, v(0.06 * h.x, -1.7 * h.y), 0.1, a(ink(0x5CFFB0), 0.75));
                self.knight(at, s * near, -1., ink(0xFFC88A), true);
                self.emerald(at + v(-9., -116.) * s * near, 0.38 * s * near, 0.05, 1.);
            }
        }
    }

    fn sky(&mut self, h: Vec2, [top, low, glow]: [u32; 3], sun: Vec2, size: f32) {
        self.wash(v(0., -0.25 * h.y), v(2. * h.x, 1.5 * h.y), ink(top), ink(low));
        self.wash(v(0., 0.75 * h.y), v(2. * h.x, 0.5 * h.y), ink(low), ink(low));
        let r = size * h.min_elem();
        self.halo(sun, Vec2::splat(5. * r), a(ink(glow), 0.75));
        self.dot(sun, r, blend(ink(glow), WHITE, 0.5));
    }

    fn ridges(&mut self, h: Vec2, [far, mid, near]: [u32; 3], scroll: f32) {
        // (Mountains with snow on them, then two rows of hills.)
        let wide = 0.44 * h.y;
        let n = (2. * h.x / wide) as usize + 3;
        let span = n as f32 * wide;
        for i in 0..n {
            let x = (i as f32 * wide - 0.3 * scroll).rem_euclid(span) - 0.5 * span;
            let tall = h.y * (0.34 + 0.3 * rnd(i, 160));
            let (foot, top) = (0.62 * h.y, v(x, 0.62 * h.y - tall));
            self.shape([v(x - 0.86 * wide, foot), top, v(x + 0.9 * wide, foot)], ink(far));
            self.shape([top, v(x + 0.9 * wide, foot), v(x + 0.16 * wide, foot)], blend(ink(far), ink(mid), 0.5));
            let snow = |f: f32, side: f32| top + v(side * wide, foot - top.y) * f;
            self.shape([top, snow(0.3, 0.9), snow(0.24, 0.42), snow(0.33, 0.12), snow(0.23, -0.3), snow(0.29, -0.86)], blend(ink(far), WHITE, 0.62));
        }
        self.hills(h, 0.66 * h.y, 0.16 * h.y, scroll, ink(mid));
        self.hills(h, 0.8 * h.y, 0.14 * h.y, 2.2 * scroll + 300., ink(near));
    }

    /// Grass that goes by, flowers in it.
    fn meadow(&mut self, h: Vec2, y: f32, scroll: f32, c: u32) {
        let c = ink(c);
        self.wash(v(0., 0.5 * (y + h.y) + 6.), v(2. * h.x, h.y - y + 14.), c, blend(c, BLACK, 0.7));
        let step = 15. * h.y / 500.;
        let first = ((scroll - h.x) / step).floor();
        for i in 0..(2. * h.x / step) as usize + 3 {
            let k = first + i as f32;
            let id = k.rem_euclid(4096.) as usize;
            let (x, tall) = (k * step - scroll, h.y * (0.016 + 0.035 * rnd(id, 170)));
            let lean = tall * (0.4 * (1.6 * self.t + 0.4 * k).sin() + rnd(id, 171) - 0.5);
            self.shape([v(x - 0.5 * step, y + 3.), v(x + lean, y - tall), v(x + 0.5 * step, y + 3.)], blend(c, WHITE, 0.1 * rnd(id, 172)));
            if id % 7 == 0 {
                self.dot(v(x + lean, y - tall), 0.0062 * h.y, [ink(0xFFE08A), ink(0xF2F6FF), ink(0xE86A8A)][id % 3]);
            }
        }
    }

    fn trunks(&mut self, h: Vec2, c: Color32, scroll: f32, wide: f32, n: usize, seed: u32) {
        let span = 2.5 * h.x;
        for i in 0..n {
            let x = (span * (i as f32 + 0.5 * rnd(i, 180 + seed)) / n as f32 - scroll).rem_euclid(span) - 0.5 * span;
            let w = wide * (0.6 + 0.8 * rnd(i, 184 + seed));
            let bend = 0.7 * w * (rnd(i, 188 + seed) - 0.5);
            self.shape([v(x - 1.3 * w, h.y), v(x - 0.6 * w, 0.7 * h.y), v(x - 0.42 * w + bend, -0.1 * h.y), v(x - 0.5 * w, -h.y), v(x + 0.5 * w, -h.y), v(x + 0.38 * w + bend, -0.1 * h.y), v(x + 0.58 * w, 0.7 * h.y), v(x + 1.4 * w, h.y)], c);
            for k in 0..3 {
                let side = if (i + k) % 2 == 0 { 1. } else { -1. };
                let y = (-0.85 + 0.32 * k as f32 + 0.2 * rnd(i + k, 192)) * h.y;
                let long = w * (2. + 2. * rnd(i + k, 193));
                self.line([v(x, y + 0.6 * w), v(x + side * 0.5 * long, y), v(x + side * long, y - 0.1 * long), v(x + side * 1.3 * long, y - 0.5 * long)], 0.2 * w, c);
                self.line([v(x + side * 0.5 * long, y), v(x + side * 0.8 * long, y + 0.35 * long)], 0.12 * w, c);
            }
        }
    }

    fn flock(&mut self, at: Vec2, s: f32) {
        for i in 0..7 {
            let p = at + v(34. * i as f32 + 5. * self.t, 26. * (i as f32 - 3.).abs() - 12. * i as f32) * s;
            let flap = 7. * (5. * self.t + i as f32).sin();
            self.line([p + v(-13., -flap) * s, p + v(-5., -4.) * s, p, p + v(5., -4.) * s, p + v(13., -flap) * s], 2.6 * s, ink(0x22304A));
        }
    }

    fn castle(&mut self, at: Vec2, s: f32, dark: Color32, light: Color32, lit: f32) {
        let t = self.t;
        let mut art = self.local(at, s);
        art.shape([v(-250., 70.), v(-190., 6.), v(-60., -22.), v(80., -20.), v(200., 10.), v(270., 80.)], blend(dark, BLACK, 0.25));
        let tower = |art: &mut Art, x: f32, w: f32, tall: f32, roof: f32| {
            let top = -tall;
            art.wash(v(x, 0.5 * top), v(w, tall), blend(dark, light, 0.32), dark);
            art.rect(v(x + 0.3 * w, 0.5 * top), v(0.4 * w, tall), a(BLACK, 0.22));
            if roof > 0. {
                art.shape([v(x - 0.66 * w, top), v(x, top - roof), v(x + 0.66 * w, top)], blend(ink(0x8A2A3A), dark, 0.4));
                art.shape([v(x, top - roof), v(x + 0.66 * w, top), v(x + 0.1 * w, top)], blend(ink(0x4A1424), dark, 0.4));
                let mast = v(x, top - roof - 34.);
                art.line([v(x, top - roof), mast], 3., dark);
                let wave = |f: f32| v(38. * f, 5. * (5. * t - 7. * f + x).sin() * f);
                art.shape([mast, mast + wave(0.5), mast + wave(1.) + v(0., 6.), mast + wave(0.5) + v(0., 13.), mast + v(0., 14.)], ink(0x2FBF7A));
            } else {
                for i in 0..5 {
                    art.rect(v(x + w * (0.25 * i as f32 - 0.5), top - 5.), v(0.13 * w, 13.), blend(dark, light, 0.26));
                }
            }
            for i in 0..(tall / 58.) as usize {
                let p = v(x - 0.06 * w, top + 30. + 52. * i as f32);
                art.halo(p, v(18., 22.), a(ink(0xFFC46A), 0.5 * lit));
                art.box_at(p, v(8., 17.), 4., blend(BLACK, ink(0xFFD98A), lit));
            }
        };
        tower(&mut art, 0., 104., 190., 118.);
        tower(&mut art, -62., 190., 88., 0.);
        tower(&mut art, 70., 180., 74., 0.);
        tower(&mut art, -150., 52., 164., 84.);
        tower(&mut art, 158., 56., 148., 88.);
        tower(&mut art, -78., 40., 206., 70.);
        tower(&mut art, 92., 36., 178., 66.);
        art.shape([v(-20., 4.), v(-20., -38.), v(-12., -54.), v(0., -60.), v(12., -54.), v(20., -38.), v(20., 4.)], BLACK);
        for x in [-12., -4., 4., 12.] {
            art.line([v(x, -52.), v(x, 4.)], 2., blend(dark, light, 0.4));
        }
    }

    /// The hero on his horse, facing right. `pace` 0: standing, 1: at a gallop, below 0: rearing.
    fn knight(&mut self, at: Vec2, s: f32, pace: f32, light: Color32, banner: bool) {
        let t = self.t;
        let (rears, pace) = (pace < 0., pace.max(0.));
        let phase = 11. * t * pace.sqrt();
        let pitch = if rears { -0.62 + 0.05 * (1.4 * t).sin() } else { 0.07 * pace * (phase + 0.6).sin() };
        let mut art = self.local(at, s);
        art.halo(v(0., 60.), v(150., 13.), a(BLACK, 0.6));
        let turn = Rot2::from_angle(pitch);
        let on = |x: f32, y: f32| turn * v(x, y);
        let coat = [blend(ink(0xF0E8DC), light, 0.35), ink(0x5A5468)];
        let far = [blend(coat[0], ink(0x3A3850), 0.55), ink(0x2A2838)];
        let limb = |art: &mut Art, root: Vec2, [upper, lower]: [f32; 2], back: bool| {
            let knee = root + Vec2::angled(0.5 * PI - upper) * 35.;
            let foot = knee + Vec2::angled(0.5 * PI - lower) * 37.;
            let [light, dark] = if back { far } else { coat };
            art.line([root, knee], 21., blend(dark, light, 0.5));
            art.line([knee, foot], 11., blend(dark, light, 0.62));
            art.dot(knee, 7.6, blend(dark, light, 0.62));
            art.line([foot - v(4., 2.), foot + v(8., 3.)], 10., ink(0x1C1620));
        };
        let (front, hind) = (on(74., 12.), on(-76., 10.));
        let still = |k: f32| [0.04 * k, -0.03 * k];
        let legs: [[f32; 2]; 4] = if rears {
            [[1.5, 0.1 + 0.3 * (2.4 * t).sin()], [1.1, -0.5 + 0.3 * (2.4 * t + 1.).sin()], [0.5, -0.45], [0.2, -0.6]]
        } else if pace == 0. {
            [still(1.), still(-1.), still(2.), still(-2.)]
        } else {
            let reach = 0.5 + 0.35 * pace;
            [leg(phase, reach, 0.12), leg(phase - 0.7, reach, 0.12), leg(phase + 2.5, reach, -0.05), leg(phase + 1.9, reach, -0.05)]
        };
        limb(&mut art, front, legs[1], true);
        limb(&mut art, hind, legs[3], true);
        // Tail and cape stream in the wind of the ride.
        let wind = 0.35 + pace;
        for k in 0..7 {
            let f = k as f32 / 6.;
            let root = on(-98., -18.);
            let flow = |x: f32| root + v(-(20. + 74. * wind.min(1.)) * x, (52. - 40. * pace) * x * x + 9. * x * (4. * x - 7. * t * wind + 2. * f).sin() - 14. * f * x);
            art.line([flow(0.), flow(0.33), flow(0.66), flow(1.)], 7. - 3. * f, blend(ink(0xF4ECDC), ink(0x8A7A70), f));
        }
        let seat = on(-6., -44.);
        let lean = pitch * 0.5 + 0.3 * pace;
        let ride = Rot2::from_angle(lean);
        let up = |x: f32, y: f32| seat + ride * v(x, y);
        let (mid, u) = (art.mid, art.u);
        let neck = up(-4., -62.);
        art.out.net(9, 5, &|x, y| {
            let long = 60. + 74. * wind.min(1.);
            let drop = 74. * (1. - 0.6 * pace);
            let p = neck + v(-long * x, y * mix(8., 58., x) + drop * x * x + 11. * x * (5. * x - 6.4 * t * wind + 1.4 * y).sin());
            (mid + p * u, blend(ink(0x2FBF7A), ink(0x08382A), 0.2 + 0.5 * y + 0.3 * (5. * x - 6.4 * t * wind).sin()))
        });
        let body = |art: &mut Art, path: &'static str, heights: [f32; 2], colours: [Color32; 2]| art.part(path, Vec2::ZERO, pitch, Vec2::splat(1.), heights, colours);
        body(&mut art, "M -98 -20 C -88 -50 -44 -50 -4 -42 C 24 -38 44 -46 62 -62 C 82 -82 100 -106 124 -124 L 130 -138 L 138 -122 C 154 -112 168 -96 182 -76 C 184 -66 176 -60 168 -64 C 156 -72 146 -76 136 -78 C 124 -62 112 -40 104 -14 C 98 10 84 26 60 32 C 30 40 -6 34 -36 26 C -50 40 -76 44 -94 30 C -108 14 -106 -6 -98 -20", [-124., 36.], coat);
        for k in 0..9 {
            // (The mane.)
            let f = k as f32 / 8.;
            let root = on(mix(64., 128., f), mix(-62., -128., f));
            let tip = root + v(-(16. + 22. * wind), 15. - 14. * pace + 6. * (0.9 * k as f32 - 8. * t * wind).sin());
            art.line([root, (root + tip) * 0.5 - v(0., 4.), tip], 7.5, blend(ink(0xF8F0E0), ink(0x9A8A7A), 0.4 * rnd(k, 200)));
        }
        art.dot(on(146., -104.), 3., BLACK);
        art.line([on(150., -112.), on(160., -80.)], 3., ink(0x7A2A2A));
        art.line([on(160., -80.), on(110., -70.), up(34., -30.)], 2.6, ink(0x7A2A2A));
        body(&mut art, "M -46 -50 L 26 -44 C 32 -20 30 10 22 34 L -34 30 C -46 6 -50 -24 -46 -50", [-50., 34.], [ink(0x1E9A64), ink(0x0A3A2C)]);
        art.line([on(-34., 30.), on(-6., 35.), on(22., 34.)], 4., ink(0xF2C85A));
        limb(&mut art, front, legs[0], false);
        limb(&mut art, hind, legs[2], false);
        // The hero: leg, mail, arm, helm.
        let (steel, dark) = (blend(ink(0xDCE6F0), light, 0.3), ink(0x3A4058));
        art.line([seat + v(2., 0.), on(24., -8.), on(12., 24.)], 17., dark);
        art.line([seat + v(3., -2.), on(25., -10.)], 8., steel);
        art.line([on(6., 28.), on(26., 28.)], 9., ink(0x3A2418));
        art.part("M -18 4 C -24 -26 -22 -56 -10 -70 L 14 -70 C 22 -52 22 -24 18 4", seat, lean, Vec2::splat(1.), [-70., 4.], [steel, dark]);
        art.line([up(-19., -8.), up(18., -8.)], 6., ink(0xF2C85A));
        art.line([up(6., -62.), up(28., -42.), up(38., -28.)], 13., dark);
        art.line([up(6., -64.), up(27., -45.), up(37., -30.)], 6., steel);
        art.part("M -13 -72 C -17 -98 -6 -110 6 -110 C 18 -108 22 -94 19 -78 L 6 -70", seat, lean, Vec2::splat(1.), [-110., -70.], [blend(steel, WHITE, 0.4), dark]);
        art.shape([up(4., -92.), up(20., -91.), up(19., -86.), up(4., -87.)], BLACK);
        for k in 0..4 {
            let f = k as f32 / 3.;
            let root = up(2., -110.);
            art.line([root, root + v(-16., -14. + 6. * f), root + v(-(26. + 16. * wind), -6. + 12. * f + 3. * (6. * t + k as f32).sin())], 7. - 2. * f, blend(ink(0xE8443A), ink(0x7A1420), f));
        }
        if banner && !rears {
            let (foot, top) = (up(34., -24.), up(46., -190.));
            art.line([foot, top], 4.6, ink(0x6A4A2A));
            let (mid, u) = (art.mid, art.u);
            art.out.net(11, 4, &|x, y| {
                let p = top + v(-(56. + 34. * wind.min(1.)) * x, 6. + 44. * y * (1. - 0.45 * x) + 7. * x * (6. * x - 7. * t * wind).sin());
                (mid + p * u, blend(blend(ink(0x3ADC92), ink(0x0E5A40), 0.5 + 0.5 * (6. * x - 7. * t * wind).sin()), ink(0xF2C85A), if (y - 0.5).abs() > 0.4 { 0.8 } else { 0. }))
            });
            art.shape([top + v(-5., 2.), top + v(1., -20.), top + v(6., 2.)], steel);
        }
        if rears {
            art.line([up(4., -62.), up(10., -88.), up(2., -106.)], 13., dark);
            art.line([up(3., -63.), up(8., -88.), up(1., -106.)], 6., steel);
        }
    }

    /// On foot: with shield and sword (0), or with his hand out to the stone (1).
    fn hero(&mut self, at: Vec2, s: f32, pose: usize, light: Color32) {
        let t = self.t;
        let mut art = self.local(at, s);
        let (steel, dark) = (blend(ink(0xDCE6F0), light, 0.4), ink(0x222638));
        let sway = 2.5 * (1.4 * t).sin();
        art.halo(v(0., 0.), v(80., 9.), a(BLACK, 0.7));
        let (mid, u) = (art.mid, art.u);
        art.out.net(7, 6, &|x, y| {
            let p = v(-14. - (20. + 46. * y) * x, -152. + 134. * y + 7. * x * (5. * y - 3. * t).sin());
            (mid + p * u, blend(ink(0x2FBF7A), ink(0x05281E), 0.25 + 0.5 * x + 0.25 * (5. * y - 3. * t).sin()))
        });
        for (a, b, c) in [(v(-9., -76.), v(-26., -40.), v(-36., -2.)), (v(9., -76.), v(24., -44.), v(22., -2.))] {
            art.line([a, b, c], 20., dark);
            art.line([a + v(3., 0.), b + v(4., 0.), c + v(4., -6.)], 8., steel);
            art.line([c - v(5., 0.), c + v(17., 0.)], 10., dark);
        }
        art.part("M -24 -70 C -28 -106 -28 -136 -18 -154 L 20 -154 C 30 -132 28 -104 24 -70", v(0., sway), 0.04, Vec2::splat(1.), [-154., -70.], [steel, dark]);
        art.line([v(-24., -84.), v(25., -83.)], 8., ink(0xF2C85A));
        art.part("M -16 -158 C -22 -188 -8 -204 6 -204 C 20 -202 25 -186 21 -166 L 6 -156", v(1., sway), 0., Vec2::splat(1.), [-204., -156.], [blend(steel, WHITE, 0.4), dark]);
        art.shape([v(4., -184. + sway), v(23., -183. + sway), v(22., -176. + sway), v(4., -177. + sway)], BLACK);
        for k in 0..4 {
            let f = k as f32 / 3.;
            let root = v(1., -203. + sway);
            art.line([root, root + v(-18., -13. + 7. * f), root + v(-42., -2. + 13. * f + 3. * (4. * t + k as f32).sin())], 7. - 2. * f, blend(ink(0xE8443A), ink(0x7A1420), f));
        }
        if pose == 0 {
            // The fire breaks on his shield.
            let shield = v(52., -112. + sway);
            art.line([v(10., -142. + sway), v(32., -124.), shield], 14., dark);
            art.halo(shield, v(120., 110.), a(light, 0.5));
            art.part("M 0 -56 C 16 -50 30 -50 42 -52 C 44 -8 30 34 0 56 W", shield, 0.12, v(0.62, 1.), [-56., 56.], [ink(0x3ADC92), ink(0x0A3A2C)]);
            art.part("M 0 -44 L 8 -36 L 8 34 L 0 42 W", shield, 0.12, v(0.62, 1.), [-44., 42.], [ink(0xFFE9A8), ink(0xB4841E)]);
            art.part("M 0 -22 L 28 -22 L 28 -8 L 0 -8 W", shield, 0.12, v(0.62, 1.), [-22., -8.], [ink(0xFFE9A8), ink(0xB4841E)]);
            art.line([v(-12., -142. + sway), v(-40., -128.), v(-46., -164.)], 14., dark);
            art.line([v(-47., -160.), v(-76., -262.)], 8., steel);
            art.line([v(-47., -160.), v(-76., -262.)], 2.6, WHITE);
            art.line([v(-60., -166.), v(-34., -172.)], 6., ink(0xF2C85A));
        } else {
            let hand = v(92., -164. + sway + 3. * (2. * t).sin());
            art.line([v(12., -142. + sway), v(48., -138.), hand], 14., dark);
            art.line([v(12., -145. + sway), v(48., -142.), hand - v(0., 3.)], 6., steel);
            art.dot(hand, 8., steel);
        }
        art.line([v(28., -196. + sway), v(26., -140. + sway), v(27., -90.)], 3., a(light, 0.9));
    }

    /// The sword itself, a hundred and sixty long from its guard; `turn` 0 points up.
    fn emerald(&mut self, at: Vec2, s: f32, turn: f32, power: f32) {
        let t = self.t;
        let (green, deep, pale, gold) = (ink(0x2FE48A), ink(0x067A4A), ink(0xDAFFE8), ink(0xFFD46A));
        let way = Rot2::from_angle(turn);
        let on = |x: f32, y: f32| at + way * v(x, y) * s;
        let heart = on(0., -46.);
        for i in 0..14 {
            // Light goes out from it in rays that turn.
            let d = Vec2::angled(TAU * i as f32 / 14. + 0.12 * t);
            self.ray(heart, d * (190. + 70. * (1.3 * t + 2.1 * i as f32).sin()) * s, 0.11, a(green, 0.24 * power));
        }
        self.halo(heart, Vec2::splat(210. * s), a(green, 0.4 * power));
        self.halo(heart, v(64., 150.) * s, a(pale, 0.3 * power));
        self.shape([on(0., -160.), on(-11., -138.), on(-9., -2.), on(0., 0.)], blend(green, pale, 0.42));
        self.shape([on(0., -160.), on(11., -138.), on(9., -2.), on(0., 0.)], blend(green, deep, 0.6));
        self.line([on(0., -156.), on(0., -2.)], 2. * s, pale);
        for i in 0..6 {
            let y = -22. - 22. * i as f32;
            self.line([on(-9.6, y), on(0., y - 10.)], 1.1 * s, a(pale, 0.8));
            self.line([on(10., y - 4.), on(0., y - 14.)], 1.1 * s, a(green, 0.9));
        }
        for side in [-1., 1.] {
            self.shape([on(0., -6.), on(side * 26., -15.), on(side * 46., -9.), on(side * 40., 0.), on(side * 22., -1.), on(0., 9.)], if side < 0. { ink(0xFFE9A8) } else { gold });
            self.dot(on(side * 45., -8.), 4.4 * s, ink(0xFFF3C8));
        }
        self.line([on(0., 6.), on(0., 38.)], 8.6 * s, ink(0x3A2414));
        for i in 0..4 {
            self.line([on(-4.6, 12. + 7. * i as f32), on(4.6, 9. + 7. * i as f32)], 1.8 * s, gold);
        }
        self.dot(on(0., 43.), 7.6 * s, gold);
        self.dot(on(0., 43.), 4.4 * s, green);
        self.dot(on(0., 0.), 6.4 * s, green);
        self.dot(on(-1.6, -1.8), 2. * s, WHITE);
        let shine = (0.27 * t).fract();
        self.gleam(on(0., -8. - 146. * shine), 8. * s * (PI * shine).sin().max(0.05), WHITE);
    }

    /// Wings, a neck that sways, and what it breathes.
    fn dragon(&mut self, at: Vec2, s: f32) {
        let t = self.t;
        let mut art = self.local(at, s);
        let (scale, deep, belly, bone) = (ink(0xB4342A), ink(0x1E060A), ink(0xF2A85A), ink(0xF6E4C0));
        let beat = 0.16 * (1.6 * t).sin();
        for (k, side) in [(0, 1.), (1, -1.)] {
            // Two wings: fingers with skin between them.
            let root = v(20. - 50. * k as f32, -220.);
            let elbow = root + Vec2::angled(-0.5 * PI + side * (0.62 + beat)) * 170.;
            let tip = |i: usize| elbow + Vec2::angled(-0.5 * PI + side * (0.5 + 0.44 * i as f32 + beat * 1.4)) * [235., 250., 226., 190.][i];
            let skin = if k == 0 { blend(ink(0x5A1418), deep, 0.4) } else { ink(0x7E1E20) };
            for i in 0..3 {
                let (p, q) = (tip(i), tip(i + 1));
                let dip = (p + q) * 0.5 + (elbow - (p + q) * 0.5) * 0.24;
                art.shape([elbow, p, p + (dip - p) * 0.55 + (elbow - dip) * 0.05, dip, q + (dip - q) * 0.55 + (elbow - dip) * 0.05, q], blend(skin, BLACK, 0.12 * i as f32));
            }
            let last = tip(3);
            art.shape([elbow, last, (last + root) * 0.5 + v(side * 16., 52.), root + v(side * 12., 60.), root], blend(skin, BLACK, 0.4));
            for i in 0..4 {
                art.line([elbow, tip(i)], 6., blend(scale, deep, 0.4));
                art.shape([tip(i) + v(-4., 0.), tip(i) + (tip(i) - elbow).normalized() * 17., tip(i) + v(4., 0.)], bone);
            }
            art.line([root, elbow], 17., blend(scale, deep, 0.3));
        }
        let wag = move |f: f32| v(70. + 250. * f + 40. * (3. * f).sin(), -60. + 74. * f - 120. * f * f * f + 12. * f * (1.8 * t - 4. * f).sin());
        art.limb(17, wag, |f| 44. * (1. - f) + 3., [scale, deep]);
        art.limb(15, |f| v(110. - 190. * f, -70. - 170. * f + 60. * f * f), |f| 74. + 26. * (PI * f).sin() - 34. * f, [scale, deep]);
        for (x, front) in [(76., false), (-70., true)] {
            art.line([v(x, -96.), v(x - 26., -44.), v(x - 8., -6.)], if front { 32. } else { 48. }, blend(scale, deep, 0.55));
            for i in 0..3 {
                art.shape([v(x - 26. + 17. * i as f32, -12.), v(x - 40. + 17. * i as f32, 5.), v(x - 14. + 17. * i as f32, 1.)], bone);
            }
        }
        let sway = 0.5 * (0.9 * t).sin();
        let neck = move |f: f32| v(-70. - 74. * f - 56. * (PI * f).sin() * (0.6 + 0.2 * sway) + 20. * f * f, -170. - 190. * f + 34. * (TAU * f).sin() + 10. * sway * f);
        art.limb(19, neck, |f| 46. - 22. * f, [scale, deep]);
        for i in 0..10 {
            let f = 0.08 + 0.09 * i as f32;
            let way = (neck(f + 0.03) - neck(f - 0.03)).normalized();
            let (p, out) = (neck(f), -way.rot90());
            let out = if out.x > 0. { out } else { -out };
            let r = 44. - 21. * f;
            art.shape([p + out * r - way * 11., p + out * (r + 21. - 8. * f) + way * 5., p + out * r + way * 11.], bone);
            art.line([p - out * 0.36 * r - way * 2., p - out * 0.93 * r + way * 4.], 6., blend(belly, deep, 0.25));
        }
        // The head, and the fire: it comes in long breaths.
        let head = neck(1.);
        let breath = smooth(2.2 * (0.8 * t).sin() + 0.35);
        let tilt = -0.1 + 0.1 * sway;
        let turn = Rot2::from_angle(tilt);
        let mouth = head + turn * v(-108., 16.);
        for i in 0..34 {
            let f = (1.1 * t + i as f32 / 34.).fract();
            let p = mouth + turn * v(-330. * f, 128. * f * f + 26. * f * (6. * f + 3. * t + 2.4 * i as f32).sin());
            let c = if f < 0.35 { blend(ink(0xFFF6C8), ink(0xFFB42E), f / 0.35) } else { blend(ink(0xFFB42E), ink(0xD8260A), (f - 0.35) / 0.65) };
            art.halo(p, v(30. + 92. * f, 20. + 62. * f), a(c, 0.72 * breath * (1. - f * f)));
        }
        let mut put = |path: &'static str, by: f32, heights: [f32; 2], colours: [Color32; 2]| art.part(path, head, tilt + by, v(-1., 1.), heights, colours);
        put("M -20 10 C 20 22 60 24 96 22 L 118 26 L 98 38 C 60 42 10 40 -22 26", 0.1 + 0.34 * breath, [10., 40.], [scale, deep]);
        put("M -26 -26 C -40 -56 -72 -74 -112 -78 C -84 -60 -62 -36 -48 -8", 0., [-78., -8.], [bone, ink(0x7A5A3A)]);
        put("M -8 -34 C -18 -66 -44 -90 -80 -100 C -56 -76 -38 -50 -30 -20", 0., [-100., -20.], [WHITE, ink(0x9A7A52)]);
        put("M -44 -10 C -34 -40 10 -46 40 -30 C 66 -20 98 -16 122 -4 L 116 14 C 90 10 60 12 36 14 L -20 26 C -42 22 -50 8 -44 -10", 0., [-44., 26.], [blend(scale, WHITE, 0.2), deep]);
        for i in 0..6 {
            let x = 46. + 12.5 * i as f32;
            let p = |x: f32, y: f32| head + turn * v(-x, y);
            art.shape([p(x - 4.6, 11.), p(x + 1., 28. - 1.6 * i as f32), p(x + 5., 10.)], bone);
        }
        let eye = head + turn * v(-22., -16.);
        art.halo(eye, v(40., 28.), a(ink(0xFFE24A), 0.8));
        art.shape([eye + v(-13., 2.), eye + v(2., -7.), eye + v(12., 3.), eye + v(0., 5.)], ink(0xFFF08A));
        art.line([eye + v(-1., -4.), eye + v(-1., 4.)], 2.8, BLACK);
        art.dot(head + turn * v(-110., -3.), 3.4, BLACK);
    }
}
