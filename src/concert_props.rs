//! What "Big Balls" is told with, nearest to us: the drive to the palace, those who sing along at the
//! sides, the gift, the papers, the guest list, the champagne, the buffet and the curtain.
use super::ball::{during, Eye, GOLD, LIST, SHINE};
use super::guests::{Ball, Mien, ALL, BUTLER, GUEST, HOST};
use super::*;

/// The colours of confetti and streamers.
const PAPER: [u32; 6] = [0xFFD45A, 0xF0486A, 0x4AB8F0, 0x7ADB7A, 0xC88AF0, 0xFFFFFF];

/// The point `x` (0-1) of the way from `a` to `b`.
fn go(a: Vec2, b: Vec2, x: f32) -> Vec2 {
    a + (b - a) * x
}

impl Art<'_> {
    /// The way there: a carriage goes up the avenue, the gates open, then the doors of the palace.
    pub(super) fn drive(&mut self, h: Vec2) {
        let t = self.t;
        let far = -150. + 139. * (1. - (1. - (t / 15.).clamp(0., 1.)).powf(1.5)) + 7.4 * smooth((t - 14.6) / 2.4);
        let ride = smooth((14.2 - t) / 1.5);
        let eye = Eye { at: [0.4 * (0.4 * t).sin() * ride, 3.2 + 0.05 * (7. * t).sin() * ride, far], near: 1.25 * h.y.min(1.35 * h.x), level: 0.16 * h.y };
        self.wash(Vec2::ZERO, 2.1 * h, ink(0x050A26), ink(0x4A3C86));
        self.stars(h, 110, 0.5);
        let moon = h * v(-0.62, -0.6);
        self.halo(moon, Vec2::splat(0.5 * h.y), a(ink(0x8AA8FF), 0.4));
        self.ball(moon, 0.095 * h.y, Ball::Moon, [0.02 * t, 0.3], 0., 1.);
        self.mist(h, [-0.4 * h.y, 60., 0.006], 6, a(ink(0x7A86D8), 0.2), 5);
        let horizon = eye.on([0., 0., 400.]).0.y;
        self.halo(v(0., horizon), v(1.1 * h.x, 0.5 * h.y), a(ink(0xE88A5A), 0.34));
        self.hills(h, horizon - 24., 40., 0., ink(0x1A1C44));
        self.wash(v(0., horizon + 0.5 * h.y), v(2.1 * h.x, h.y), ink(0x182A34), ink(0x060E14));
        self.fireworks(h);
        self.palace(&eye);
        // The avenue: gravel, clipped trees with lights in them, and lamps.
        let near = eye.at[2] + 1.3;
        if near < -4. {
            self.sheet(&eye, 5, 15, |x, y| ([(2. * x - 1.) * 3.3, 0., mix(-3., near, y.powi(3))], blend(ink(0x8A7468), ink(0x4A3A44), (2. * x - 1.).powi(2))));
            // (Low hedges along both sides, white flowers before them.)
            for side in [-1., 1.] {
                self.sheet(&eye, 2, 15, |y, z| ([side * 3.7, 0.55 * y, mix(-9., near.min(-9.), z.powi(3))], blend(ink(0x0A1E18), ink(0x2A5A3E), y)));
                self.sheet(&eye, 2, 15, |x, z| ([side * (3.7 + 0.8 * x), 0.55, mix(-9., near.min(-9.), z.powi(3))], blend(ink(0x2E6244), ink(0x16382A), x)));
                for i in 0..56 {
                    let z = -9. - 1.3 * i as f32 - 1.3 * ((-eye.at[2] - 70.).max(0.) / 1.3).floor();
                    if z > near {
                        let (p, s) = eye.on([side * (3.55 - 0.1 * rnd(i, 13)), 0.12 + 0.12 * rnd(i, 14), z]);
                        self.dot(p, 0.1 * s, ink([0xFFFFFF, 0xFFD8E4, 0xFFF0B8][i % 3]));
                    }
                }
            }
        }
        if eye.at[2] > -40. {
            let near = near.max(-9.);
            self.sheet(&eye, 3, 2, |x, y| ([(2. * x - 1.) * 1.7, 0.02, mix(-3., near.min(-3.), y)], blend(ink(0xC01E38), ink(0x7A0E22), (2. * x - 1.).powi(2))));
            for x in [-1.62, 1.62] {
                self.rail(&eye, [[x, 0.02, -3.], [x, 0.02, near.min(-3.)]], 0.07, ink(GOLD));
            }
            self.rail(&eye, [[-1.7, 0.02, near.min(-3.)], [1.7, 0.02, near.min(-3.)]], 0.1, ink(GOLD));
        }
        for i in 0..12 {
            let z = -12. - 12.4 * i as f32;
            if (-62. ..-49.).contains(&z) {
                self.gates(&eye);
            }
            if z < eye.at[2] + 1.6 {
                continue;
            }
            for side in [-1., 1.] {
                let (foot, s) = eye.on([8.6 * side, 0., z]);
                self.halo(foot, v(2., 0.4) * s, a(BLACK, 0.5));
                self.line([foot, foot - v(0., 1.6 * s)], 0.22 * s, ink(0x3A2418));
                let crown = foot - v(0., 2.9 * s);
                self.oval(crown, Vec2::splat(1.5 * s), ink(0x0E2A20));
                self.halo(crown + v(-0.45 * side, -0.35) * s, Vec2::splat(1.4 * s), a(ink(0x3E8A54), 0.9));
                for k in 0..14 {
                    let q = Vec2::angled(2.4 * k as f32) * 1.35 * ((k as f32 + 0.5) / 14.).sqrt();
                    self.dot(crown + q * s, 0.05 * s, a(ink(0xFFE9A0), 0.6 + 0.4 * (3. * t + 2. * k as f32 + i as f32).sin()));
                }
                let (foot, s) = eye.on([4.5 * side, 0., z + 3.]);
                let lamp = foot - v(0., 3.5 * s);
                self.halo(foot, v(2.6, 0.7) * s, a(ink(0xFFC86A), 0.3));
                self.line([foot, lamp], 0.11 * s, ink(0x14121E));
                self.oval(foot, v(0.24, 0.09) * s, ink(0x14121E));
                self.halo(lamp, Vec2::splat(1.7 * s), a(ink(0xFFC86A), 0.42));
                self.shape([lamp + v(-0.14, 0.), lamp + v(-0.22, -0.5) * s, lamp + v(0.22, -0.5) * s, lamp + v(0.14, 0.)], ink(0xFFF0B8));
                self.shape([lamp + v(-0.28, -0.5) * s, lamp + v(0., -0.74) * s, lamp + v(0.28, -0.5) * s], ink(0x14121E));
            }
        }
        // The horses and the coachman, seen from the carriage.
        let away = 1. - ride;
        if away < 1. {
            let s = (h.y / 500.).min(h.x / 420.);
            let bob = |f: f32| 7. * (7. * t + f).sin();
            for side in [-1., 1.] {
                self.local(v(side * 128. * s, h.y - 26. * s + (bob(side) + 420. * away) * s), s).horse(side);
            }
            self.local(v(0., h.y + (74. + 0.6 * bob(2.) + 460. * away) * s), s).coachman();
        }
        // Snow of light on the way in.
        let doors = smooth((t - 14.4) / 2.4);
        for i in 0..if doors > 0. { 40 } else { 0 } {
            let f = (rnd(i, 111) + 0.5 * t).fract();
            let way = Vec2::angled(TAU * rnd(i, 112));
            self.dot(way * f * h.length(), 1. + 5. * f, a(ink(SHINE), doors * f * (1. - f) * 3.));
        }
    }

    /// The palace: two storeys of lit windows, columns and a dome over the doors.
    fn palace(&mut self, eye: &Eye) {
        let t = self.t;
        let (gold, lamp, roof) = (ink(GOLD), ink(0xFFDC86), ink(0x1A2244));
        let stone = |y: f32| blend(ink(0xF0C894), ink(0x6A5A86), (y / 19.).clamp(0., 1.));
        let quad = |art: &mut Self, x: [f32; 2], y: [f32; 2], c: Color32| art.shape([[x[0], y[0], 0.], [x[1], y[0], 0.], [x[1], y[1], 0.], [x[0], y[1], 0.]].map(|p| eye.on(p).0), c);
        let (foot, s) = eye.on([0., 0., 0.]);
        self.halo(foot - v(0., 9. * s), v(62., 26.) * s, a(ink(0xFFB868), 0.34));
        for (from, to, high) in [(-36., 36., 15.), (-46., -34., 18.), (34., 46., 18.), (-11.5, 11.5, 19.)] {
            self.sheet(eye, 3, 5, |x, y| ([mix(from, to, x), high * y, 0.], stone(high * y)));
            self.shape([[from - 0.6, high, 0.], [to + 0.6, high, 0.], [to - 2.4, high + 4.4, 0.], [from + 2.4, high + 4.4, 0.]].map(|p| eye.on(p).0), roof);
            self.rail(eye, [[from - 0.5, high, 0.], [to + 0.5, high, 0.]], 0.55, ink(0xF6DCB0));
            self.rail(eye, [[from + 2.4, high + 4.4, 0.], [to - 2.4, high + 4.4, 0.]], 0.24, gold);
        }
        for i in 0..18 {
            let x = -43.6 + 5.13 * i as f32;
            if x.abs() < 11. {
                continue;
            }
            for (low, high) in [(1.6, 6.4), (8.6, 13.)] {
                quad(self, [x - 1.25, x + 1.25], [low - 0.3, high + 0.5], ink(0xF6DCB0));
                quad(self, [x - 0.95, x + 0.95], [low, high], blend(lamp, ink(0xF09A3A), 0.4 * rnd(i, 7)));
                if low < 3. {
                    // (Somebody dances behind each.)
                    let (p, s) = eye.on([x + 0.4 * (1.3 * t + 2. * i as f32).sin(), low, 0.]);
                    self.oval(p - v(0.2, 1.1) * s, v(0.28, 1.2) * s, a(ink(0x5A2A12), 0.75));
                    self.shape([p - v(-0.3, 1.9) * s, p + v(0.9, 0.) * s, p + v(-0.2, 0.) * s], a(ink(0x7A3A1A), 0.75));
                }
                self.rail(eye, [[x, low, 0.], [x, high, 0.]], 0.14, ink(0x8A6A5A));
                self.rail(eye, [[x - 0.95, 0.6 * high + 0.4 * low, 0.], [x + 0.95, 0.6 * high + 0.4 * low, 0.]], 0.14, ink(0x8A6A5A));
            }
        }
        // The dome with its lantern and a flag.
        let dome: Vec<Pos2> = (0..=20).map(|i| { let d = Vec2::angled(PI + PI * i as f32 / 20.); self.at(eye.on([7.6 * d.x, 22.6 - 9. * d.y, 0.]).0) }).collect();
        self.out.fill(&dome, ink(0x2A3870));
        for i in -2..=2 {
            let f = i as f32 / 2.4;
            let rib: Vec<Pos2> = (0..=8).map(|k| { let q = 0.5 * PI * k as f32 / 8.; self.at(eye.on([7.6 * f * q.cos(), 22.6 + 9. * q.sin(), 0.]).0) }).collect();
            self.out.stroke(&rib, false, 0.26 * s * self.u, gold);
        }
        self.halo(eye.on([-2.6, 27., 0.]).0, v(2.6, 3.4) * s, a(ink(0x8AA0FF), 0.6));
        quad(self, [-1.1, 1.1], [31.4, 34.], lamp);
        self.line([eye.on([0., 34., 0.]).0, eye.on([0., 40., 0.]).0], 0.2 * s, gold);
        let wave = |x: f32, y: f32| eye.on([4.6 * x, 39.8 - 2.2 * y + 0.35 * (5. * x - 6. * t).sin() * x, 0.]).0;
        self.shape([wave(0., 0.), wave(0.5, 0.), wave(1., 0.), wave(1., 1.), wave(0.5, 1.), wave(0., 1.)], ink(0xC8203A));
        // The portal: columns, a gable, the doors.
        self.shape([[-12., 14.4, 0.], [0., 20.4, 0.], [12., 14.4, 0.]].map(|p| eye.on(p).0), ink(0xF6DCB0));
        self.shape([[-9.6, 15.1, 0.], [0., 19.5, 0.], [9.6, 15.1, 0.]].map(|p| eye.on(p).0), ink(0xB88A74));
        self.dot(eye.on([0., 16.6, 0.]).0, 1.2 * s, gold);
        // (Stone in courses, once we are near enough to see them.)
        let near = smooth((eye.at[2] + 60.) / 30.);
        for i in 0..if near > 0. { 11 } else { 0 } {
            let y = 1.2 + 1.2 * i as f32;
            let line = a(ink(0x5A3A3A), 0.3 * near);
            self.rail(eye, [[-11.4, y, 0.], [11.4, y, 0.]], 0.05, line);
            for k in 0..9 {
                let x = -10.4 + 2.6 * k as f32 + if i % 2 == 0 { 0. } else { 1.3 };
                self.rail(eye, [[x, y, 0.], [x, y + 1.2, 0.]], 0.05, line);
            }
        }
        // The steps, a red carpet over them.
        for i in 0..6 {
            let (z, y, half) = (-3. + 0.5 * i as f32, 0.2 * (i + 1) as f32, 12.4 - 0.3 * i as f32);
            for (half, c) in [(half, 0xF6DCB0), (1.7, 0xD42540)] {
                self.shape([[-half, y - 0.2, z], [half, y - 0.2, z], [half, y, z], [-half, y, z]].map(|p| eye.on(p).0), blend(ink(c), ink(0x3A1A2A), 0.5));
                self.shape([[-half, y, z], [half, y, z], [half, y, z + 0.52], [-half, y, z + 0.52]].map(|p| eye.on(p).0), blend(ink(c), ink(0x3A1A2A), 0.16 - 0.02 * i as f32));
            }
            self.rail(eye, [[-1.7, y, z], [1.7, y, z]], 0.04, gold);
        }
        self.doors(eye, smooth((t - 14.8) / 1.7));
        // Trees of three balls in pots.
        for side in [-1., 1.] {
            let (foot, s) = eye.on([5.25 * side, 1.2, -1.]);
            self.line([foot, foot - v(0., 4.4 * s)], 0.14 * s, ink(0x3A2418));
            self.shape([foot + v(-0.36, 0.) * s, foot + v(-0.56, -0.95) * s, foot + v(0.56, -0.95) * s, foot + v(0.36, 0.) * s], blend(gold, ink(0x7A3A1A), 0.35));
            self.line([foot + v(-0.6, -0.95) * s, foot + v(0.6, -0.95) * s], 0.16 * s, gold);
            for (up, r) in [(1.75, 0.82), (3.15, 0.64), (4.25, 0.46)] {
                let at = foot - v(0., up * s);
                self.dot(at, r * s, ink(0x0E2A20));
                self.halo(at + v(-0.3 * side, -0.25) * r * s, Vec2::splat(0.95 * r * s), a(ink(0x4A9A60), 0.9));
                for k in 0..9 {
                    let q = Vec2::angled(2.4 * k as f32) * 0.85 * ((k as f32 + 0.5) / 9.).sqrt() * r * s;
                    self.dot(at + q, 0.035 * s, a(ink(0xFFE9A0), 0.65 + 0.35 * (3. * t + 2. * k as f32 + up).sin()));
                }
            }
        }

        for x in [-10., -6.8, -3.7, 3.7, 6.8, 10.] {
            self.sheet(eye, 7, 2, |f, y| {
                let q = 2. * f - 1.;
                ([x + 0.62 * q * (1. - 0.12 * y), mix(1.2, 14., y), -0.6], blend(ink(0x6A4A4A), ink(0xFFE6C0), (1. - 0.75 * (q + 0.3 * x.signum()).powi(2)).clamp(0., 1.)))
            });
            for (y, wide, high) in [(1.35, 0.95, 0.3), (1.65, 0.8, 0.3), (13.7, 0.85, 0.5)] {
                self.sheet(eye, 7, 2, |f, d| {
                    let q = 2. * f - 1.;
                    ([x + wide * q, y + high * (d - 0.5), -0.62], blend(ink(0x7A5A52), ink(0xFFECC8), (1. - 0.7 * (q + 0.3 * x.signum()).powi(2) - 0.25 * (1. - d)).clamp(0., 1.)))
                });
            }
        }
        self.footmen(eye);
    }

    /// The doors of the palace: two leaves with golden panels that swing inwards, the light of the hall behind them.
    fn doors(&mut self, eye: &Eye, open: f32) {
        let gold = ink(GOLD);
        let (x, low, high) = (2.5, 1.2, 9.);
        let frame = |g: f32| [[-x - g, low, 0.], [-x - g, high + g, 0.], [x + g, high + g, 0.], [x + g, low, 0.]].map(|p| eye.on(p).0);
        self.shape(frame(0.5), ink(0xF6DCB0));
        self.shape(frame(0.24), gold);
        self.shape(frame(0.), ink(0xFFE7A6));
        let (mid, s) = eye.on([0., 4., 0.]);
        self.halo(mid, v(2.2, 5.) * s, a(WHITE, 0.8));
        let (c, sn) = (1.42 * open).sin_cos();
        for side in [-1., 1.] {
            let on = |f: f32, y: f32| eye.on([side * (x - x * f * sn), y, x * f * c]).0;
            self.shape([on(0., low), on(1., low), on(1., high), on(0., high)], blend(ink(0x6A1A2A), ink(0x2A0812), 0.4 * open));
            for (from, to) in [(low + 0.4, 3.1), (3.5, 6.3), (6.7, high - 0.4)] {
                self.line([on(0.14, from), on(0.86, from), on(0.86, to), on(0.14, to), on(0.14, from)], 0.09 * s, gold);
                let m = 0.5 * (from + to);
                self.shape([on(0.5, m + 0.5), on(0.68, m), on(0.5, m - 0.5), on(0.32, m)], gold);
            }
            self.line([on(0.93, 4.2), on(0.93, 5.2)], 0.16 * s, ink(SHINE));
        }
        if open > 0. {
            for i in 0..9 {
                let way = Vec2::angled(PI * (0.08 + 0.105 * i as f32) + 0.03 * (self.t + i as f32).sin());
                self.ray(mid, v(way.x, 0.9 * way.y) * 16. * s, 0.11, a(ink(0xFFE09A), 0.6 * open));
            }
            self.halo(mid, v(9., 9.) * s * open, a(ink(0xFFE6B0), 0.75 * open));
        }
    }

    /// Iron gates between two pillars with bowls of fire.
    fn gates(&mut self, eye: &Eye) {
        let t = self.t;
        const Z: f32 = -58.;
        if Z < eye.at[2] + 1.6 {
            return;
        }
        let (gold, iron) = (ink(GOLD), ink(0x0C0A14));
        let (c, sn) = (1.4 * smooth((t - 3.7) / 2.4)).sin_cos();
        for side in [-1., 1.] {
            let on = |f: f32, y: f32| eye.on([side * (4.6 - 4.6 * f * sn), y, Z + 4.6 * f * c]);
            for i in 0..=10 {
                let f = i as f32 / 10.;
                let (high, (foot, s)) = (3.6 + 1.5 * f * f, on(f, 0.1));
                let tip = on(f, high).0;
                self.line([foot, tip], 0.09 * s, iron);
                self.shape([tip + v(-0.09, 0.) * s, tip - v(0., 0.42 * s), tip + v(0.09, 0.) * s], gold);
            }
            for y in [0.5, 2., 3.4] {
                self.line([on(0., y).0, on(1., y).0], 0.1 * on(0.5, y).1, iron);
            }
            let (m, s) = on(0.5, 2.7);
            self.rim(m, v(0.62 * sn.max(0.1), 0.62) * s, 0.08 * s, gold);
            self.sheet(eye, 5, 2, |x, y| ([side * 5.3 + (2. * x - 1.) * 0.62, 4.6 * y, Z], blend(ink(0x4A3A4A), ink(0xD8B48C), (1. - (2. * x - 1. + 0.4 * side).powi(2)).clamp(0., 1.) * (1. - 0.4 * y))));
            let (top, s) = eye.on([side * 5.3, 4.6, Z]);
            self.oval(top, v(0.95, 0.24) * s, ink(0xF6DCB0));
            self.halo(top - v(0., 0.7 * s), Vec2::splat(2.6 * s), a(ink(0xFF9A3A), 0.5));
            self.flame(top, 0.6 * s, 1.7 * s, 3 + side as i32 as usize % 5);
        }
    }

    /// A horse's head and neck from behind, a plume between its ears.
    fn horse(&mut self, side: f32) {
        let t = self.t;
        let (light, dark) = (ink(0x9A5E36), ink(0x24120E));
        self.cast("M 0 -118 C 18 -118 25 -100 23 -78 C 22 -40 44 -4 64 70 L 0 70 W", [-118., 70.], [light, dark]);
        for s in [-1., 1.] {
            let ear = 3. * (2.3 * t + side + s).sin();
            self.shape([v(s * 6., -110.), v(s * 17. + ear, -152.), v(s * 23., -104.)], light);
            self.shape([v(s * 10., -112.), v(s * 17. + ear, -142.), v(s * 20., -108.)], dark);
        }
        for i in 0..15 {
            let f = i as f32 / 14.;
            let y = mix(-116., 60., f);
            self.line([v(0., y), v(6. * (3. * t + 6. * f).sin() + side * 9., y + 16.), v(5. * (3. * t + 6. * f + 1.).sin() + side * 16., y + 40.)], 6.4, blend(ink(0x2A1610), ink(0x5A3420), rnd(i, 3)));
        }
        self.line([v(-25., -84.), v(0., -78.), v(25., -84.)], 5., ink(0x7A1A2A));
        for s in [-1., 1.] {
            self.dot(v(s * 24., -84.), 4.4, ink(GOLD));
        }
        for i in 0..7 {
            let f = i as f32 - 3.;
            let tip = v(7. * f + 7. * (2.6 * t + side).sin(), -214. + 4. * f * f);
            self.line([v(0., -116.), v(3.4 * f, -168.), tip], 7., blend(ink(0xFFF6EA), ink(0xE0405A), 0.16 * f.abs()));
        }
    }

    /// The coachman's back, his cape and his whip.
    fn coachman(&mut self) {
        let t = self.t;
        let (light, dark) = (ink(0x2E2A56), ink(0x0A0818));
        self.cast("M 0 -170 C 40 -172 74 -158 92 -120 C 110 -70 124 -20 132 60 L 0 60 W", [-170., 60.], [light, dark]);
        self.cast("M 0 -172 C 46 -174 86 -150 104 -96 C 70 -78 36 -72 0 -72 W", [-174., -72.], [ink(0x4A4684), dark]);
        self.line([v(-102., -96.), v(-60., -78.), v(0., -72.), v(60., -78.), v(102., -96.)], 3., ink(GOLD));
        self.oval(v(0., -196.), v(27., 34.), ink(0x3A2418));
        self.rect(v(0., -178.), v(46., 16.), ink(0xE8E0E8));
        self.cast("M 0 -214 C 26 -214 46 -218 56 -226 C 54 -210 28 -202 0 -202 W", [-226., -202.], [ink(0x3A3654), dark]);
        self.cast("M 0 -296 L 36 -296 L 31 -212 L 0 -210 W", [-296., -210.], [ink(0x2A2644), dark]);
        self.line([v(-24., -290.), v(-21., -222.)], 5., a(ink(0xA8A0E0), 0.5));
        self.cast("M 0 -230 L 32.4 -230 L 31.4 -216 L 0 -213 W", [-230., -213.], [ink(0xC8203A), ink(0x5A0A18)]);
        let crack = 12. * (1.1 * t).sin();
        self.line([v(96., -90.), v(120., -190.), v(134. + crack, -290.)], 4., ink(0x5A3420));
        let lash: Vec<Pos2> = (0..=16).map(|i| {
            let x = i as f32 / 16.;
            self.at(v(134. + crack + 46. * (PI * x).sin() - 74. * x * x + 7. * (4. * t - 6. * x).sin() * x, -290. - 74. * x + 62. * x * x))
        }).collect();
        self.out.stroke(&lash, false, 1.8 * self.u, ink(0xD8C4A8));
    }

    /// Those who stand right before us, at the sides of the words.
    pub(super) fn guests_of_honour(&mut self, h: Vec2, wide: bool) {
        let t = self.t;
        let size = if wide { (h.y / 500.).min(h.x / 760.) } else { (h.x / 455.).min(h.y / 820.) };
        let (open, look) = (self.cues.sung, self.cues.gaze);
        let edge = if wide { 0.75 } else { 0.5 };
        let stand = |side: f32, come: f32| v(side * h.x * mix(1.6, edge, come), h.y - 34. * size + 50. * (1. - come));
        // (Where something hangs or lies at a side: on a tall screen above or below the words.)
        let hang = |side: f32| if wide { v(side * 0.77 * h.x, -0.12 * h.y) } else { v(side * 0.42 * h.x, -0.7 * h.y) };
        self.confetti(h, during(t, 52.6, 57.6, 0.8) + during(t, 88.8, 92.8, 0.8) + during(t, 146.6, 155.6, 0.8));
        self.gift(h, wide, size);
        // The papers bring it on the front page.
        let (come, gone) = (spring(t - 32.7, 0.9, 0.7), smooth((t - 36.7) / 0.7));
        if come > 0. && gone < 1. {
            let at = hang(1.) + v(1.1 * gone * h.x, 0.);
            let turn = 0.08 + 9. * (1. - come.min(1.)) + 0.03 * (1.1 * t).sin();
            self.newspaper(at, 1.5 * size * (0.25 + 0.75 * come), turn);
        }
        // The first refrain: his ball grows with every line, until it hangs under the ceiling.
        let come = during(t, 36.7, 55.8, 0.9);
        let ceiling = v(0., if wide { -0.83 } else { -0.72 } * h.y);
        let great = if wide { 0.34 } else { 0.25 } * h.y.min(1.5 * h.x);
        if come > 0. {
            let at = stand(-1., come);
            let r = 30. + [40., 42.2, 44.2, 46.7, 49., 51.1].iter().map(|from| 15. * spring(t - from, 0.7, 0.5)).sum::<f32>();
            let up = smooth((t - 39.5) / 0.6);
            let roll = 10. * (1.9 * t).sin() * up;
            let hands = [go(v(-128., -322.), v(-172., -222. - 14. * (1.9 * t).sin()), up), go(v(104., -26.), v(172., -222. + 14. * (1.9 * t).sin()), up)];
            self.local(at, size).gent(&HOST, Mien { hands, open, gaze: v(look, -0.7 * up), brow: 0.6 + 0.4 * up, lean: 0.03 * (1.9 * t).sin() * up });
            let on_hat = v(roll, -419. - r * 0.96);
            let place = go(v(-128., -352. - r), on_hat, up) - v(0., 150. * up * (1. - up));
            let leaves = smooth((t - 51.3) / 1.);
            if leaves < 1. {
                let p = go(at + place * size, ceiling, leaves) - v(0., 0.5 * h.y * leaves * (1. - leaves));
                self.ball(p, mix(r * size, great, leaves), Ball::Gold, [1.4 * t, 0.012 * roll], 0., 1.);
                for i in 0..5 {
                    let (way, at) = (Vec2::angled(TAU * i as f32 / 5. + 0.4 * t), during(t, 44.1, 46.4, 0.4));
                    self.gleam(p + way * r * size, 26. * size * at * (0.5 + 0.5 * (7. * t + 2. * i as f32).sin()), WHITE);
                }
            }
        }
        for (from, to, more) in [(52., 55.6, 1.), (87.2, 92., 1.16), (110., 123., 0.72)] {
            let come = smooth((t - from) / if from > 60. { 1.6 } else { 0.4 }) * smooth((to + 0.9 - t) / 0.9);
            if come > 0. {
                let p = ceiling - v(0., (1. - come) * if from > 60. || t > to { 0.8 } else { 0. } * h.y);
                self.line([v(0., -1.1 * h.y), p], 3., ink(0xA8A8B8));
                self.mirrors(p, great * more, 0.7 * t, come);
            }
        }
        // He's got one, she's got one.
        for (from, side) in [(46.4, 1.), (82.7, -1.)] {
            let come = during(t, from, from + 2.7, 0.6);
            if come > 0. {
                let at = stand(side, come);
                let hand = v(side * 126., -300. + 6. * (3. * t).sin());
                self.local(at, size).gent(&GUEST, Mien { hands: if side < 0. { [hand, v(100., -40.)] } else { [v(-100., -40.), hand] }, open, gaze: v(side * 0.6, -0.8), brow: 1., lean: 0.03 * side });
                self.ball(at + (hand - v(0., 98.)) * size, 66. * size, if side > 0. { Ball::Basket } else { Ball::Bowling }, [5. * t, 0.35], 0., 1.);
            }
            let come = during(t, from + 2.3, from + 4.9, 0.6);
            if come > 0. {
                let at = stand(side, come);
                let lift = 8. * (2.6 * t).sin();
                self.local(at, size).dame([0xE86A92, 0xFFF4E4, 0xC98A34, 0xFAD8B8], Mien { hands: [v(-62., -368. + lift), v(62., -368. + lift)], open, gaze: v(0., -0.8), brow: 1., lean: 0.02 * (1.7 * t).sin() });
                self.ball(at + v(0., -466. + lift) * size, 78. * size, if side > 0. { Ball::Pearl } else { Ball::Beach }, [0.8 * t, 0.2], 0., 1.);
            }
        }
        // The guest list: ticked off, one by one.
        let come = during(t, 64.4, 68., 0.7);
        if come > 0. {
            let at = stand(1., come);
            let line = ((t - 65.2) / 0.32).clamp(0., 8.);
            let quill = v(-96. + 10. * (18. * t).sin(), -214. + 23. * line.floor().min(7.));
            self.local(at, size).gent(&BUTLER, Mien { hands: [quill + v(-26., 20.), v(-34., -270.)], open: 0.5 * open, gaze: v(-0.8, 0.5), brow: 0.8, lean: -0.02 });
            self.local(at, size).scroll(line, quill);
        }
        // The second refrain: he juggles every kind of ball.
        let come = during(t, 73.8, 92.2, 0.9);
        if come > 0. {
            let at = stand(1., come);
            let toss = |x: f32| 16. * (TAU * x).sin();
            let pace = t / 0.36;
            self.local(at, size).gent(&HOST, Mien { hands: [v(-116., -218. + toss(0.5 * pace)), v(116., -218. + toss(0.5 * pace + 0.5))], open, gaze: v(0.7 * (2. * t).sin(), -0.9), brow: 0.9, lean: 0.02 * (2. * t).sin() });
            for i in 0..7 {
                let grown = spring(t - 74. - 0.35 * i as f32, 0.5, 0.6);
                let f = (pace / 7. + i as f32 / 7.).rem_euclid(1.);
                // (Over his head from the one hand to the other, and back below, quickly.)
                let p = if f < 0.8 { let x = f / 0.8; v(mix(116., -116., x), -250. - 4. * 330. * x * (1. - x)) } else { let x = (f - 0.8) / 0.2; v(mix(-116., 116., x), -250. + 60. * x * (1. - x)) };
                self.ball(at + p * size, 33. * size * grown, ALL[(i * 5 + 1) % 12], [4. * t + i as f32, 0.6], -0.05, 1.);
            }
        }
        self.charity(h, wide, size, during(t, 91.7, 95.2, 0.7));
        let come = during(t, 94.3, 97.6, 0.8);
        if come > 0. {
            for side in [-1., 1.] {
                let at = hang(side) + v(side * (1. - come) * 0.7 * h.x, (if wide { 0.1 } else { 0. } + 0.03 * (1.6 * t + side).sin()) * h.y);
                self.local(at, 1.15 * size).mask(side);
            }
        }
        self.champagne(h, wide, size, during(t, 96.9, 101.5, 0.8));
        // A hand on his heart.
        let come = during(t, 104.9, 109.2, 0.8);
        if come > 0. {
            let at = stand(-1., come);
            let beat = (2.4 * t).sin().max(0.).powi(4);
            self.local(at, size).gent(&HOST, Mien { hands: [v(-178., -170. + 8. * (1.4 * t).sin()), v(44., -120.)], open, gaze: v(0.4, -0.7), brow: 1., lean: -0.03 });
            let heart = at + v(0., -556. + 10. * (1.5 * t).sin()) * size;
            self.halo(heart, Vec2::splat(150. * size), a(ink(0xFF5A8A), 0.35 * come));
            self.line([heart + v(0., 60.) * size, at + v(-178., -170.) * size], 2. * size, a(WHITE, 0.6));
            self.local(heart, size * (1. + 0.07 * beat)).part("M 0 -26 C 14 -60 62 -56 60 -16 C 58 18 22 40 0 62 W", Vec2::ZERO, 0.05 * (1.2 * t).sin(), Vec2::splat(1.), [-56., 62.], [ink(0xFF6A8A), ink(0xB00E34)]);
            self.oval(heart + v(-28., -24.) * size, v(9., 13.) * size, a(WHITE, 0.75));
        }
        self.calendar(h, during(t, 107.8, 110.4, 0.4));
        // The last refrain: all together.
        let come = during(t, 109.8, 124., 0.9);
        if come > 0. {
            let sway = (1.7 * t).sin();
            let at = stand(-1., come);
            self.local(at, size).gent(&HOST, Mien { hands: [v(-130. + 14. * sway, -318.), v(110., -60.)], open, gaze: v(look, -0.3), brow: 0.8, lean: 0.045 * sway });
            self.ball(at + v(-130. + 16. * sway, -412.) * size, 62. * size, Ball::Gold, [3. * t, 0.2], 0., 1.);
            let at = stand(1., come);
            self.local(at, size).dame([0x2FA58C, 0xFFE9B0, 0x6A2A16, 0xF6CDA8], Mien { hands: [v(-104., -60.), v(118. + 14. * sway, -316.)], open, gaze: v(look, -0.3), brow: 0.8, lean: 0.045 * sway });
            self.ball(at + v(118. + 16. * sway, -408.) * size, 60. * size, Ball::Pearl, [1.2 * t, 0.2], 0., 1.);
            for (k, from) in [110.13, 112.34, 114.83, 117.09, 119.19, 121.29].into_iter().enumerate() {
                self.cannon(h, t - from, if k % 2 == 0 { -1. } else { 1. }, k);
            }
        }
        self.buffet(h, wide, size, during(t, 131.3, 145.6, 1.));
    }

    /// Paper that whirls down through the hall.
    fn confetti(&mut self, h: Vec2, strong: f32) {
        if strong <= 0. {
            return;
        }
        for i in 0..130 {
            let near = rnd(i, 121);
            let f = (rnd(i, 122) + self.t * (0.13 + 0.16 * near)).fract();
            let p = v((2. * rnd(i, 123) - 1.) * 1.1 * h.x + 26. * (2.2 * self.t + i as f32).sin(), (2.3 * f - 1.15) * h.y);
            let (turn, tip) = (Vec2::angled(3. * self.t * (0.5 + near) + i as f32), (5. * self.t + 3. * i as f32).sin());
            let (r, side) = ((5. + 9. * near * near) * turn, turn.rot90() * (3.6 + 6. * near * near) * tip);
            self.shape([p - r - side, p + r - side, p + r + side, p - r + side], a(blend(ink(PAPER[i % 6]), BLACK, 0.25 * (1. - tip.abs())), strong.min(1.)));
        }
    }

    /// Streamers and paper shot up from a lower corner `since` seconds ago.
    fn cannon(&mut self, h: Vec2, since: f32, side: f32, k: usize) {
        if !(0. ..2.6).contains(&since) {
            return;
        }
        let from = v(side * 1.02 * h.x, 1.02 * h.y);
        let fade = 1. - smooth((since - 1.8) / 0.8);
        let fly = |way: Vec2, x: f32| from + way * (1. - (-1.9 * x).exp()) / 1.9 * 2.4 + v(0., 0.32 * h.y * x * x);
        for i in 0..46 {
            let salt = (130 + k) as u32;
            let way = v(-side * (0.12 + 0.75 * rnd(i, salt)) * h.x.max(0.6 * h.y), -(0.8 + 0.9 * rnd(i + 60, salt)) * h.y);
            let (p, c) = (fly(way, since), a(ink(PAPER[i % 6]), fade));
            if i % 7 == 0 {
                let line: Vec<Pos2> = (0..22).map(|j| { let x = (since - 0.02 * j as f32).max(0.); self.at(fly(way, x) + v(9. * (0.9 * j as f32 + 5. * self.t).sin(), 7. * (0.9 * j as f32 + 5. * self.t).cos())) }).collect();
                self.out.stroke(&line, false, 5. * self.u, c);
            } else {
                let turn = Vec2::angled(9. * since + i as f32) * (5. + 5. * rnd(i, 7));
                let flat = turn.rot90() * 0.7 * (11. * since + i as f32).sin();
                self.shape([p - turn - flat, p + turn - flat, p + turn + flat, p - turn + flat], c);
            }
        }
        if since < 0.25 {
            self.halo(from, Vec2::splat(0.4 * h.y), a(ink(0xFFE6A0), 1. - since / 0.25));
        }
    }

    /// What heaven sent him: a parcel with wings comes down on golden light, and in it lies a ball.
    fn gift(&mut self, h: Vec2, wide: bool, size: f32) {
        let t = self.t;
        let come = during(t, 23.7, 29., 0.8);
        if come <= 0. {
            return;
        }
        let x = if wide { 0.76 } else { 0.42 } * h.x;
        let low = h.y - 118. * size;
        let down = smooth((t - 23.8) / 2.9);
        let at = v(x + 34. * (1.6 * t).sin() * (1. - down), mix(-1.3 * h.y, low, down)) + v(0., 1.4 * h.y) * smooth((t - 28.3) / 0.7);
        for i in 0..7 {
            let f = i as f32 - 3.;
            self.ray(v(x, -1.15 * h.y), v(0.1 * f * h.x + 12. * (0.7 * t + f).sin(), 2.3 * h.y), 0.05, a(ink(0xFFE29A), 0.5 * come));
        }
        self.halo(at, Vec2::splat(210. * size), a(ink(0xFFE2A0), 0.4 * come));
        let lid = spring(t - 26.9, 0.5, 0.6);
        let mut art = self.local(at, size);
        for side in [-1., 1.] {
            let beat = (0.55 * (8.5 * t).sin()) * (1. - 0.8 * smooth((t - 26.2) / 0.6));
            for i in 0..6 {
                let f = i as f32;
                let way = Vec2::angled(-0.95 + 0.26 * f + beat);
                let (root, long) = (v(70., -34. + 5. * f), 128. - 13. * f);
                let tip = root + way * long;
                let side = |p: Vec2| v(side * p.x, p.y);
                art.line([side(root), side(root + way * 0.55 * long - v(0., 9.)), side(tip)], 21., ink(0xB8B4D0));
                art.line([side(root), side(root + way * 0.55 * long - v(0., 12.)), side(tip - v(2., 3.))], 16., ink(0xFFFDF6));
            }
        }
        let up = 4. * 250. * ((t - 27.05) / 1.3).clamp(0., 1.) * (1. - ((t - 27.05) / 1.3).clamp(0., 1.));
        let (red, dark, gold) = (ink(0xE8304E), ink(0x7A0E24), ink(0xFFD86A));
        art.rect(v(0., 0.), v(156., 20.), ink(0x3A0612));
        if t > 27. {
            art.ball(v(0., -30. - up), 44., Ball::Gold, [3. * t, 0.2], 0., 1.);
            for i in 0..9 {
                let way = Vec2::angled(-PI * (i as f32 + 0.5) / 9.);
                art.gleam(way * (60. + 170. * smooth((t - 27.) / 0.9)), 20. * (1. - smooth((t - 27.2) / 1.1)), gold);
            }
        }
        art.cast("M 0 0 L 78 0 L 74 104 L 0 104 W", [0., 104.], [red, dark]);
        art.rect(v(0., 52.), v(26., 104.), gold);
        art.rect(v(-9., 52.), v(4., 104.), ink(0xFFF2C0));
        let (hinge, turn) = (v(-84., -2.), Rot2::from_angle(-1.9 * lid));
        let on = |x: f32, y: f32| hinge + turn * v(x, y);
        art.shape([on(0., 0.), on(168., 0.), on(168., -28.), on(0., -28.)], blend(red, WHITE, 0.12));
        art.shape([on(71., 0.), on(97., 0.), on(97., -28.), on(71., -28.)], gold);
        for side in [-1., 1.] {
            art.line([on(84., -30.), on(84. + side * 34., -66.), on(84. + side * 46., -40.), on(84., -30.)], 11., gold);
        }
        art.dot(on(84., -33.), 10., ink(0xFFF2C0));
    }

    /// The front page: a picture of the hall under a headline.
    fn newspaper(&mut self, at: Vec2, s: f32, turn: f32) {
        let mark = self.out.mark();
        let (black, grey) = (ink(0x2A2420), ink(0x9A9084));
        let mut art = self.local(at, s);
        art.box_at(v(7., 9.), v(220., 290.), 2., a(BLACK, 0.45));
        art.wash(Vec2::ZERO, v(220., 290.), ink(0xFBF4E2), ink(0xE0D2B4));
        art.label(Face::Didone, "The Ballroom Times", v(0., -122.), 20., black);
        for y in [-107., -104.5] {
            art.line([v(-100., y), v(100., y)], 0.9, black);
        }
        art.label(Face::Heavy, "BALL OF", v(0., -83.), 34., black);
        art.label(Face::Heavy, "THE YEAR!", v(0., -50.), 34., black);
        // The picture: the hall, and his ball in the light of the lamps.
        art.rect(v(0., 28.), v(200., 116.), black);
        art.wash(v(0., 28.), v(195., 111.), ink(0x7A2438), ink(0x3A1420));
        for side in [-1., 1.] {
            for (x, high) in [(84., 96.), (58., 78.), (40., 62.)] {
                art.rect(v(side * x, 20.), v(0.13 * high, high), ink(0xE8D2B8));
            }
        }
        art.shape([v(-97., 83.), v(-34., 48.), v(34., 48.), v(97., 83.)], ink(0x9A6A48));
        art.halo(v(0., -4.), v(44., 26.), a(ink(0xFFD88A), 0.8));
        for i in 0..7 {
            art.dot(v(-18. + 6. * i as f32, -8. + 0.6 * (i as f32 - 3.).powi(2)), 2., ink(0xFFF2C0));
        }
        art.ball(v(0., 44.), 25., Ball::Gold, [self_time(art.t), 0.], 0., 1.);
        for k in 0..3 {
            for i in 0..5 {
                let x = -69. + 69. * k as f32;
                art.line([v(x - 30., 96. + 9. * i as f32), v(x + if i == 4 { 8. } else { 30. }, 96. + 9. * i as f32)], 2.6, a(grey, 0.9));
            }
        }
        let (pivot, turn) = (self.at(at), Rot2::from_angle(turn));
        self.out.cut(mark, &[], &|_, p| pivot + turn * (p - pivot));
    }

    /// The butler's list, rolled out down to the floor, its names ticked off up to `line`.
    fn scroll(&mut self, line: f32, quill: Vec2) {
        let (t, black, red) = (self.t, ink(0x3A2A20), ink(0xC01A34));
        let (x, top) = (-150., -290.);
        let edge = |y: f32| 5. * (0.02 * y + 1.6 * t).sin();
        let (mid, u) = (self.mid, self.u);
        self.out.net(5, 13, &|f, y| {
            let down = top + 420. * y;
            (mid + v(x + edge(down) + (2. * f - 1.) * 108., down) * u, blend(ink(0xFFF6DE), ink(0xC8AE80), 0.16 + 0.5 * (2. * f - 1.).powi(4) + 0.12 * (0.03 * down + 1.6 * t).sin()))
        });
        for side in [-1., 1.] {
            self.line([v(x + side * 100., top + 6.), v(x + side * 100., top + 420.)], 1.6, a(red, 0.6));
        }
        self.line([v(x - 118., top), v(x + 118., top)], 17., ink(0x8A5A2A));
        self.line([v(x - 112., top - 3.), v(x + 112., top - 3.)], 5., ink(0xD8A860));
        for side in [-1., 1.] {
            self.dot(v(x + side * 122., top), 11., ink(GOLD));
        }
        self.label(Face::Didone, "Guests", v(x, top + 34.), 27., red);
        for (i, name) in LIST.into_iter().enumerate() {
            let y = top + 68. + 23. * i as f32;
            self.label(Face::Book, name, v(x + 10. + edge(y), y), 15.5, black);
            let tick = (line - i as f32).clamp(0., 1.);
            if tick > 0. {
                let p = v(x - 88. + edge(y), y);
                let far = p + v(5., 6.) + v(12., -15.) * smooth(2. * tick - 1.);
                self.line([p, p + v(5., 6.) * smooth(2. * tick), far], 3., red);
            }
        }
        // The quill.
        let tip = quill + v(-138., 0.);
        for i in 0..9 {
            let f = i as f32 / 8.;
            let p = tip + v(34. + 60. * f, -44. - 70. * f);
            self.line([p, p + v(-13. * (1. - f) - 5., -15.)], 5., blend(ink(0xFFFFFF), ink(0xB0C0E0), f));
            self.line([p, p + v(19. * (1. - f) + 4., 2.)], 5., blend(ink(0xF0F4FF), ink(0x9AAAD0), f));
        }
        self.line([tip, tip + v(94., -114.)], 2.6, ink(0xE8D8B8));
    }

    /// Coins for a good cause, thrown over the words into a hat.
    fn charity(&mut self, h: Vec2, wide: bool, size: f32, come: f32) {
        if come <= 0. {
            return;
        }
        let (t, open) = (self.t, self.cues.sung);
        let (gold, x) = (ink(GOLD), if wide { 0.76 } else { 0.5 });
        let hat = v((x + 0.8 * (1. - come)) * h.x, h.y - 190. * size);
        let from = v(-x * h.x, h.y - 190. * size);
        let at = v((-x - 0.8 * (1. - come)) * h.x, h.y - 34. * size);
        self.local(at, size).gent(&GUEST, Mien { hands: [v(-104., -40.), v(96., -250. + 26. * (9. * t).sin())], open, gaze: v(0.9, -0.3), brow: 0.8, lean: 0.04 });
        self.halo(hat, Vec2::splat(170. * size), a(ink(0xFFD88A), 0.35 * come));
        // (Its inside, the coins, then its outside.)
        self.oval(hat, v(104., 22.) * size, ink(0x1C1828));
        self.oval(hat, v(78., 15.) * size, ink(0x5A0E1E));
        for i in 0..15 {
            let q = v(4.6 * (i as f32 - 7.), -3. * (i % 3) as f32 - 6. * smooth((t - 92.6) / 2.)) * size;
            self.oval(hat + q, v(13., 5.) * size, blend(gold, ink(0x7A4412), 0.3 * rnd(i, 3)));
        }
        for i in 0..20 {
            let since = t - 91.9 - 0.13 * i as f32;
            let f = since / 1.05;
            if (0. ..1.).contains(&f) {
                let p = go(from, hat, f) - v(96. * (1. - f) * -1., 4. * f * (1. - f) * (0.9 + 0.35 * rnd(i, 5)) * h.y);
                let flip = (11. * since + i as f32).sin();
                self.oval(p, v(13., 13. * flip.abs().max(0.14)) * size, blend(ink(SHINE), gold, 0.5 + 0.5 * flip));
                self.oval(p, v(8.4, 8.4 * flip.abs().max(0.1)) * size, blend(gold, ink(0x8A5414), 0.3));
                self.gleam(p, 15. * size * flip.max(0.).powi(6), WHITE);
            }
        }
        let mut art = self.local(hat, size);
        art.cast("M 0 14 C 34 14 62 10 76 2 L 70 128 C 48 138 24 141 0 141 W", [0., 141.], [ink(0x3E3858), ink(0x0E0B18)]);
        art.cast("M 0 22 C 34 22 60 18 75 10 L 73.6 36 C 58 44 34 48 0 48 W", [10., 48.], [ink(0xD0243C), ink(0x6A0A1A)]);
        art.line([v(-48., 40.), v(-45., 130.)], 9., a(ink(0xB8B0E0), 0.4));
        let brim: Vec<Pos2> = (0..=20).map(|i| { let d = Vec2::angled(PI * i as f32 / 20.); art.at(v(104. * d.x, 22. * d.y)) }).collect();
        let u = art.u;
        art.out.stroke(&brim, false, 7. * u, ink(0x4A446A));
        art.box_at(v(0., 90.), v(132., 44.), 6., ink(0x8A5A1E));
        art.box_at(v(0., 90.), v(125., 37.), 5., ink(0xFFF2D2));
        art.label(Face::Didone, "For charity", v(0., 91.), 21., ink(0x8A1A2E));
    }

    /// A mask as they are worn in Venice.
    fn mask(&mut self, side: f32) {
        let t = self.t;
        let (gold, shine, gem) = (ink(GOLD), ink(SHINE), if side < 0. { ink(0xD01A3E) } else { ink(0x1A5AD0) });
        for i in 0..11 {
            let f = i as f32 / 5. - 1.;
            let way = Vec2::angled(-0.5 * PI + 0.95 * f + 0.05 * (1.8 * t + f).sin());
            let (c, long) = (blend(gem, if i % 2 == 0 { WHITE } else { ink(0x10081A) }, 0.3), 176. - 34. * f * f);
            let from = v(56. * f, -46.);
            let tip = from + way * long + v(10. * (1.6 * t + 3. * f).sin(), 0.);
            let mid = from + way * 0.55 * long;
            self.line([from, mid, tip], 25., blend(c, BLACK, 0.4));
            self.line([from, mid, tip], 16., c);
            self.line([from, mid, tip], 2., shine);
            self.oval(tip, v(11., 13.), blend(c, shine, 0.5));
            self.oval(tip, v(5.5, 7.), gem);
        }
        self.cast("M 0 -52 C 22 -66 62 -78 112 -84 C 116 -44 98 22 62 34 C 36 40 16 18 0 26 W", [-84., 40.], [shine, ink(0xA8691A)]);
        for s in [-1., 1.] {
            self.part("M 22 -14 C 34 -36 66 -40 84 -28 C 74 -6 44 6 22 -14", Vec2::ZERO, 0., v(s, 1.), [-40., 6.], [ink(0x0A0610), ink(0x2A1430)]);
            let swirl: Vec<Pos2> = (0..=26).map(|i| { let f = i as f32 / 26.; self.at(v(s * 88., -54.) + Vec2::angled(7. * f + if s > 0. { 0. } else { PI }) * v(1., s) * 16. * (1. - f)) }).collect();
            self.out.stroke(&swirl, false, 2.6 * self.u, ink(0x8A4E14));
            let rim = [(18., -14.), (34., -39.), (68., -44.), (90., -29.), (74., -2.), (44., 10.), (18., -14.)].map(|(x, y)| v(s * x, y));
            self.line(rim, 3., blend(gold, ink(0x7A4412), 0.4));
            for i in 0..6 {
                self.dot(v(s * (104. - 7. * i as f32), -66. + 17. * i as f32), 3.4, WHITE);
            }
        }
        self.shape([v(0., -58.), v(13., -38.), v(0., -18.), v(-13., -38.)], gem);
        self.shape([v(0., -58.), v(13., -38.), v(0., -40.)], blend(gem, WHITE, 0.5));
        let glint = (0.5 + 0.5 * (2.2 * t + side).sin()).powi(8);
        self.gleam(v(-4., -46.), 26. * glint, a(WHITE, glint));
    }

    /// A tower of glasses, filled from the top; bubbles rise everywhere.
    fn champagne(&mut self, h: Vec2, wide: bool, size: f32, come: f32) {
        if come <= 0. {
            return;
        }
        let t = self.t;
        let wine = ink(0xFFD86A);
        for i in 0..60 {
            let near = rnd(i, 141);
            let f = (rnd(i, 142) + t * (0.12 + 0.2 * near)).fract();
            let p = v((2. * rnd(i, 143) - 1.) * 1.05 * h.x + 12. * (2. * t + i as f32).sin(), (1.1 - 2.3 * f) * h.y);
            let r = 3. + 15. * near * near;
            self.oval(p, Vec2::splat(r), a(wine, 0.12 * come));
            self.rim(p, Vec2::splat(r), 1.4, a(ink(0xFFF2C0), 0.6 * come));
            self.dot(p - v(0.35, 0.4) * r, 0.2 * r, a(WHITE, 0.8 * come));
        }
        let foot = v(if wide { 0.75 } else { 0.42 } * h.x + (1. - come) * 0.9 * h.x, h.y - 16. * size);
        let mut art = self.local(foot, size);
        art.halo(v(0., -190.), v(190., 260.), a(ink(0xFFE2A0), 0.3));
        let glass = v(56., 66.);
        for row in 0..5 {
            for i in 0..5 - row {
                let at = v(glass.x * (i as f32 - 0.5 * (4 - row) as f32), -glass.y * row as f32);
                let full = smooth((t - 97.4 - 0.45 * (4 - row) as f32) / 0.8);
                art.line([at, at - v(0., 34.)], 3.4, a(ink(0xE8F2FF), 0.8));
                art.oval(at, v(17., 4.), a(ink(0xE8F2FF), 0.55));
                let bowl = |f: f32| v(27. * (1. - (1. - f).powi(2)).sqrt(), -34. - 25. * f);
                let level = 0.86 * full;
                let line: Vec<Pos2> = (0..=6).map(|j| bowl(level * j as f32 / 6.)).chain((0..=6).rev().map(|j| bowl(level * j as f32 / 6.) * v(-1., 1.))).map(|p| art.at(at + p)).collect();
                art.out.fill(&line, a(wine, 0.92));
                art.oval(at + bowl(level) * v(0., 1.), v(bowl(level).x, 3.4), ink(0xFFF2B8));
                let line: Vec<Pos2> = (0..=8).rev().map(|j| bowl(j as f32 / 8.) * v(-1., 1.)).chain((0..=8).map(|j| bowl(j as f32 / 8.))).map(|p| art.at(at + p)).collect();
                let u = art.u;
                art.out.stroke(&line, false, 2. * u, a(ink(0xF4FAFF), 0.85));
                art.rim(at + v(0., -59.), v(27., 4.4), 1.5, a(WHITE, 0.8));
                art.line([at + v(-16., -52.), at + v(-12., -42.)], 2.6, a(WHITE, 0.7));
                if full > 0.9 && row > 0 {
                    for s in [-1., 1.] {
                        art.line([at + v(s * 26., -59.), at + v(s * 30., -40.), at + v(s * 28., -8.)], 2.6 + (7. * t + i as f32).sin(), a(wine, 0.8));
                    }
                }
            }
        }
        // The bottle, and what comes out of it.
        let pour = smooth((t - 97.2) / 0.4) * smooth((101. - t) / 0.4);
        let mouth = v(16., -404.);
        art.line([mouth, v(5., -380.), v(0., -322.)], 7. * pour, a(ink(0xFFE28A), 0.95));
        let turn = -2.25 + 0.05 * (2. * t).sin();
        art.part("M 0 0 L 9 0 L 9 44 C 11 60 25 66 25 88 L 25 178 C 25 186 20 188 0 188 W", mouth, turn + PI, v(1., 1.), [0., 188.], [ink(0x3A7A4A), ink(0x0A2A18)]);
        art.part("M 0 -2 L 11 -2 L 11 40 L 0 44 W", mouth, turn + PI, v(1., 1.), [0., 44.], [ink(SHINE), ink(0x9A6420)]);
        art.part("M 0 100 L 25.6 100 L 25.6 154 L 0 154 W", mouth, turn + PI, v(1., 1.), [100., 154.], [ink(0xFFF6DE), ink(0xD8C090)]);
        let pop = t - 97.1;
        if (0. ..1.).contains(&pop) {
            let cork = mouth + v(-260. * pop, -300. * pop + 420. * pop * pop);
            art.box_at(cork, v(15., 21.), 4., ink(0xD8AE78));
            art.halo(mouth, Vec2::splat(130. * (1. - pop)), a(WHITE, 0.8 * (1. - pop)));
        }
    }

    /// Days torn off the calendar until the next ball.
    fn calendar(&mut self, h: Vec2, strong: f32) {
        if strong <= 0. {
            return;
        }
        const DAYS: [&str; 7] = ["1", "2", "3", "4", "5", "6", "7"];
        for i in 0..14 {
            let f = (self.t - 107.7 - 0.13 * i as f32) / 1.35;
            if !(0. ..1.).contains(&f) {
                continue;
            }
            let side = if i % 2 == 0 { 1. } else { -1. };
            let at = v(side * (0.6 + 0.34 * rnd(i, 151)) * h.x, mix(1.2, -1.3, f) * h.y) + v(60. * (4. * f + i as f32).sin(), 0.);
            let (turn, s) = (0.5 * (5. * f + 2. * i as f32).sin(), (0.55 + 0.4 * rnd(i, 152)) * h.y / 500.);
            let mark = self.out.mark();
            let mut art = self.local(at, s);
            art.box_at(v(6., 8.), v(120., 134.), 5., a(BLACK, 0.4));
            art.box_at(Vec2::ZERO, v(120., 134.), 5., ink(0xFFFBF0));
            art.rect(v(0., -52.), v(120., 30.), ink(0xC8203A));
            art.label(Face::Bold, DAYS[i % 7], v(0., 16.), 74., ink(0x2A1A20));
            let (pivot, turn) = (self.at(at), Rot2::from_angle(turn));
            self.out.cut(mark, &[], &|_, p| pivot + turn * ((p - pivot) * v(1., 0.55 + 0.45 * (6. * f + i as f32).cos().abs())));
        }
    }

    /// The buffet: he tells of the evening while crabs in top hats march along the table.
    fn buffet(&mut self, h: Vec2, wide: bool, size: f32, come: f32) {
        if come <= 0. {
            return;
        }
        let (t, open) = (self.t, self.cues.sung);
        let top = h.y - 96. * size * come;
        // He raises his glass, and scratches where it itches.
        let at = v(-(if wide { 0.75 } else { 0.5 }) * h.x, h.y - 60. * size + 560. * size * (1. - come));
        let itch = during(t, 131.9, 133.6, 0.3);
        let laugh = during(t, 136.4, 137.6, 0.3) + during(t, 143.2, 145.2, 0.3);
        let tell = go(v(150. + 18. * (2.1 * t).sin(), -190. + 26. * (2.9 * t).sin()), v(-66. + 8. * (26. * t).sin(), -96.), itch);
        let glass = v(-140., -262. - 30. * laugh + 5. * (1.7 * t).sin());
        self.local(at, size).gent(&HOST, Mien { hands: [glass, tell], open: open.max(0.5 * laugh), gaze: v(0.6 + 0.3 * (0.8 * t).sin(), 0.1 - 0.5 * laugh), brow: 0.7 + 0.3 * laugh, lean: 0.03 * (1.6 * t).sin() + 0.05 * itch });
        let mut art = self.local(at + glass * size, size);
        art.line([v(0., 8.), v(0., -44.)], 4., ink(0xE8F2FF));
        art.shape([v(-30., -92.), v(30., -92.), v(14., -52.), v(0., -44.), v(-14., -52.)], a(ink(0xFFD86A), 0.9));
        art.rim(v(0., -92.), v(30., 5.), 2., WHITE);
        // The table.
        let (mid, u) = (self.mid, self.u);
        self.out.net(61, 3, &|x, y| {
            let fold = (40. * x).sin();
            (mid + v((2. * x - 1.) * 1.05 * h.x, top + y * 130. * size) * u, blend(ink(0xFFFBF2), ink(0xA89AA8), if y == 0. { 0.04 } else { 0.35 + 0.3 * fold }))
        });
        for i in 0..11 {
            let x = (i as f32 / 5. - 1.) * h.x;
            let swag: Vec<Pos2> = (0..=10).map(|k| { let f = k as f32 / 10.; self.at(v(x + (f - 0.5) * 0.2 * h.x, top + (18. + 96. * f * (1. - f)) * size)) }).collect();
            self.out.stroke(&swag, false, 7. * size * self.u, ink(0xC8203A));
            self.out.stroke(&swag, false, 2. * size * self.u, ink(GOLD));
            self.dot(v(x + 0.1 * h.x, top + 18. * size), 8. * size, ink(GOLD));
        }
        // The great cocktail comes with its name.
        let grown = spring(t - 137.3, 0.8, 0.6) * come;
        let place = v(if wide { 0.75 } else { 0.5 } * h.x, top + 4. * size);
        if grown > 0. {
            self.local(place, size * grown).cocktail();
        }
        for i in 0..if wide { 6 } else { 4 } {
            // (Sideways, as crabs go, one behind the other over the whole table and round again.)
            let gone = (t - 138.7) * 0.15 - 0.17 * i as f32;
            if gone > 0. {
                let x = 1.2 - 2.4 * (gone % 1.2);
                self.local(v(x * h.x, top + 22. * size), 0.62 * size).crab(i);
            }
        }
        let waltz = during(t, 140.8, 145.8, 0.6);
        if waltz > 0. {
            let at = v(0.26 * h.x * (0.9 * t).sin() + if wide { 0.18 * h.x } else { 0. }, top - 4. * size + 300. * size * (1. - waltz));
            self.local(at, 0.8 * size).crayfish();
        }
        let shell = spring(t - 143.2, 0.7, 0.7);
        if shell > 0. {
            self.local(v(-0.24 * h.x, top + 10. * size), size * shell.min(1.1) * 0.9).clam(smooth((t - 143.5) / 0.7));
        }
    }

    /// Seafood in a glass as high as a chair.
    fn cocktail(&mut self) {
        let t = self.t;
        let glass = a(ink(0xDCEEFF), 0.5);
        self.oval(v(0., 0.), v(66., 12.), glass);
        self.line([v(0., 0.), v(0., -96.)], 11., glass);
        // What looks out over the rim.
        for i in 0..5 {
            let f = i as f32 - 2.;
            self.oval(v(38. * f, -254. + 5. * f * f), v(34., 30.), if i % 2 == 0 { ink(0x5AB04A) } else { ink(0x8AD06A) });
        }
        self.dot(v(66., -276.), 40., ink(0xF2C21E));
        self.dot(v(66., -276.), 33., ink(0xFFF2A0));
        for i in 0..8 {
            self.line([v(66., -276.), v(66., -276.) + Vec2::angled(TAU * i as f32 / 8. + 0.2) * 32.], 2.4, ink(0xF2C21E));
        }
        self.part("M 0 -254 L 104 -254 C 100 -160 62 -100 0 -96 W", Vec2::ZERO, 0., Vec2::splat(1.), [-254., -96.], [ink(0xFF9A8A), ink(0xC8485A)]);
        for i in 0..18 {
            let p = v(150. * rnd(i, 161) - 75., -236. + 100. * rnd(i, 162));
            self.dot(p * v(1. - 0.004 * (p.y + 236.), 1.), 4. + 5. * rnd(i, 163), a([ink(0xFFD0C0), ink(0xF06A5A), ink(0x8AD06A)][i % 3], 0.8));
        }
        let bowl = |x: f32, inner: f32| { let (q, y) = (1. - x.abs(), x.signum()); v(y * inner * (104. * q.powi(3) + 300. * q * q * x.abs() + 186. * q * x * x), -254. * q.powi(3) - 480. * q * q * x.abs() - 300. * q * x * x - 96. * x.abs().powi(3)) };
        let rim: Vec<Pos2> = (0..=30).map(|i| { let f = i as f32 / 15.; self.at(if f < 1. { bowl(-f - 1e-4, 1.) } else { bowl(2. - f + 1e-4, 1.) }) }).collect();
        self.out.stroke(&rim, false, 5. * self.u, glass);
        let light: Vec<Pos2> = (2..=11).map(|i| self.at(bowl(-0.06 * i as f32, 0.8))).collect();
        self.out.stroke(&light, false, 8. * self.u, a(WHITE, 0.45));
        // Prawns hang over the rim, and wave.
        for i in 0..5 {
            let f = i as f32 / 2. - 1.;
            let (root, wave) = (v(88. * f, -252.), 0.12 * (3. * t + 2. * f).sin());
            let turn = Rot2::from_angle(0.5 * f + wave);
            let at = move |x: f32| root + turn * (v(0., -18.) + Vec2::angled(2.4 - 3.9 * x) * v(30., 34.) * (1. - 0.16 * x));
            self.limb(15, at, |x| mix(13.5, 4.5, x), [ink(0xFFC0A0), ink(0xE05A3A)]);
            for k in 1..6 {
                let (x, d) = (k as f32 / 6.5, 0.02);
                let side = (at(x + d) - at(x - d)).normalized().rot90() * mix(12., 5., x);
                self.line([at(x) - side, at(x) + side], 2.4, ink(0xF4785A));
            }
            for s in [-1., 1.] {
                self.shape([at(1.), at(1.) + turn * v(-15., 8. * s - 6.), at(1.) + turn * v(-8., 13. * s)], ink(0xE05A3A));
            }
            self.dot(at(0.04) + v(2., -3.), 2.6, ink(0x1A0A0A));
        }
    }

    /// A crab with a top hat and a bow tie.
    fn crab(&mut self, k: usize) {
        let t = self.t;
        let (red, dark) = (ink(0xF0542E), ink(0x8A1A12));
        let step = 9. * t + 1.7 * k as f32;
        let bob = v(0., 3. * step.sin().abs() - 34.);
        for side in [-1., 1.] {
            for i in 0..4 {
                let f = i as f32;
                let lift = 9. * (step + 1.6 * f + side).sin().max(0.);
                let (hip, foot) = (bob + v(side * (30. + 5. * f), 8.), v(side * (54. + 17. * f) + 8. * (step + 1.6 * f).cos(), -lift));
                self.line([hip, go(hip, foot, 0.5) - v(0., 24.), foot], 7., blend(dark, red, 0.4 + 0.12 * f));
            }
            let claw = bob + v(side * 66., -46. - 8. * (0.5 * step + side).sin());
            self.line([bob + v(side * 38., -6.), bob + v(side * 64., -16.), claw], 9., red);
            let snap = 0.25 + 0.25 * (0.9 * step + side).sin();
            for s in [-1., 1.] {
                let way = Vec2::angled(-0.5 * PI + s * snap);
                self.line([claw, claw + way * 17. + v(s * 7., 0.), claw + way * 32.], 12., blend(red, WHITE, if s < 0. { 0.2 } else { 0. }));
            }
        }
        self.part("M 0 -26 C 32 -28 54 -12 50 6 C 38 26 16 28 0 28 W", bob, 0., Vec2::splat(1.), [-26., 28.], [blend(red, WHITE, 0.26), dark]);
        for i in 0..5 {
            self.dot(bob + v(-24. + 12. * i as f32, -12. + 1.3 * (i as f32 - 2.).powi(2)), 3., blend(red, WHITE, 0.4));
        }
        for side in [-1., 1.] {
            let eye = bob + v(side * 13., -42.);
            self.line([bob + v(side * 11., -20.), eye], 5., red);
            self.dot(eye, 8., WHITE);
            self.dot(eye + v(2.5 * (0.8 * t).sin(), 1.), 3.8, ink(0x14080A));
            self.shape([bob + v(0., 13.), bob + v(side * 14., 5.), bob + v(side * 14., 21.)], ink(0x14101C));
        }
        self.line([bob + v(-10., 0.), bob + v(0., 4.), bob + v(10., 0.)], 2.6, dark);
        let hat = bob + v(0., -47.);
        self.oval(hat, v(25., 5.), ink(0x14101C));
        self.shape([hat + v(-15., 0.), hat + v(-17., -31.), hat + v(17., -31.), hat + v(15., 0.)], ink(0x221E30));
        self.line([hat + v(-15., -5.), hat + v(15., -5.)], 6., [ink(0xC8203A), ink(GOLD), ink(0x3A8AE0)][k % 3]);
    }

    /// Two crayfish waltzing on their tails.
    fn crayfish(&mut self) {
        let t = self.t;
        let turn = (1.5 * t).cos();
        let (red, blue) = ([ink(0xF0483A), ink(0x7A1018)], [ink(0x4A8AE8), ink(0x122A6A)]);
        for (side, c) in if turn > 0. { [(-1., red), (1., blue)] } else { [(1., blue), (-1., red)] } {
            let x = side * 44. * turn.abs().max(0.3) * turn.signum();
            let face = -x.signum();
            let sway = 6. * (3. * t + side).sin();
            let at = move |f: f32| v(x + sway * f - face * 13. * (PI * f).sin(), -168. * f);
            for i in -2..=2 {
                self.shape([v(x, -14.), v(x + 14. * i as f32 - 7., 6.), v(x + 14. * i as f32 + 7., 6.)], blend(c[0], c[1], 0.2 * (i as f32).abs()));
            }
            self.limb(15, at, |f| 11. + 15. * smooth(1.4 * f), c);
            for i in 1..7 {
                let p = at(i as f32 / 11.);
                self.line([p - v(16. + 0.8 * i as f32, -2.), p + v(0., 5.), p + v(16. + 0.8 * i as f32, 2.)], 2.6, c[1]);
            }
            for i in 0..3 {
                let p = at(0.62 - 0.1 * i as f32);
                self.line([p, p + v(face * 24., 4.), p + v(face * 33., 18. + 3. * (6. * t + i as f32).sin())], 4., c[0]);
            }
            let head = at(1.);
            for (off, claw) in [(-20., -26.), (10., 12.)] {
                let hand = v(0.5 * x * 0.2, head.y + 30. + claw);
                self.line([at(0.8), go(at(0.8), hand, 0.6) + v(0., 14.), hand], 7., c[0]);
                for s in [-1., 1.] {
                    self.line([hand, hand + v(face * 9. + s * 5., -13.), hand + v(face * 5. + s * 9., -26.)], 8., blend(c[0], WHITE, 0.12));
                }
                let feel = head + v(face * 8., -20.);
                self.line([feel, feel + v(-face * 20. + off, -50.), feel + v(-face * 66. + 1.4 * off, -66. + 8. * (2. * t + off).sin())], 2.2, c[0]);
            }
            self.oval(head, v(22., 27.), blend(c[0], c[1], 0.12));
            for s in [-1., 1.] {
                let eye = head + v(face * 8. + s * 8., -20.);
                self.dot(eye, 6.6, WHITE);
                self.dot(eye + v(2. * face, 0.6), 3.1, ink(0x10080A));
            }
            self.line([head + v(face * 2., 3.), head + v(face * 10., 8.), head + v(face * 17., 2.)], 2.6, ink(0x3A0A10));
        }
    }

    /// A clam that opens: the pearl in it is the size of a head.
    fn clam(&mut self, open: f32) {
        let (light, dark) = (ink(0xF4C8D8), ink(0x8A4A7A));
        let fan = |art: &mut Self, up: f32| {
            for i in 0..9 {
                let on = |f: f32| { let d = Vec2::angled(-PI * f); v(96. * d.x, up * d.y) - v(0., 24.) };
                let (from, to) = (i as f32 / 9., (i + 1) as f32 / 9.);
                art.shape([v(0., -14.), on(from), on(0.5 * (from + to)) * v(1.05, 1.05), on(to)], blend(light, dark, if i % 2 == 0 { 0.1 } else { 0.42 }));
            }
        };
        fan(self, mix(26., 128., open));
        self.halo(v(0., -48.), v(100., 70.), a(WHITE, 0.6 * open));
        if open > 0.1 {
            self.ball(v(0., -52.), 38. * open, Ball::Pearl, [self.t, 0.2], 0., 1.);
            self.gleam(v(12., -74.), 34. * open * (0.6 + 0.4 * (5. * self.t).sin()), WHITE);
        }
        fan(self, -34.);
    }

    /// The curtain falls; he looks out once more, and a last ball hops across the stage.
    pub(super) fn last_curtain(&mut self, h: Vec2) {
        let t = self.t;
        let shut = smooth((t - 153.9) / 1.9);
        if shut <= 0. {
            return;
        }
        let (mid, u) = (self.mid, self.u);
        let peek = smooth((t - 155.9) / 0.7) * 0.32;
        for side in [-1., 1.] {
            self.out.net(73, 7, &|x, y| {
                let (gap, sway) = (mix(1.12, if side < 0. { 0. } else { -0.02 }, shut), 0.012 * (2. * t + 6. * y + 9. * x).sin());
                // (He pushes the left one aside where he looks out.)
                let push = if side < 0. { peek * (-((x - 0.42) / 0.09).powi(2)).exp() * smooth((y - 0.3) / 0.3) } else { 0. };
                let at = side * (gap + (1.12 - gap) * x + sway * (1. - shut * 0.6));
                let fold = 0.5 + 0.5 * (58. * x).sin();
                (mid + v(at * h.x, (2.1 * y - 1.05) * h.y) * u, blend(ink(0x3A0410), ink(0xD0203C), (0.12 + 0.66 * fold * (1. - 0.35 * y) + 0.4 * push).clamp(0., 1.)))
            });
        }
        let hem: Vec<Pos2> = (0..=48).map(|i| { let x = i as f32 / 24. - 1.; self.at(v(x * 1.05 * h.x, 0.93 * h.y + 5. * (9. * x + 2. * t).sin())) }).collect();
        let fade = smooth(2. * shut - 1.);
        self.out.stroke(&hem, false, 26. * u, a(blend(ink(GOLD), BLACK, 0.35), fade));
        self.out.stroke(&hem, false, 9. * u, a(ink(SHINE), fade));
        for i in 0..70 {
            let x = (i as f32 / 34.5 - 1.) * 1.02 * h.x;
            self.line([v(x, 0.94 * h.y), v(x + 2. * (2. * t + i as f32).sin(), 1.01 * h.y)], 5., a(ink(GOLD), fade));
        }
        // The light of a spot, him in it, and the last ball.
        self.halo(v(0., 0.05 * h.y), v(0.95 * h.x, 0.9 * h.y), a(ink(0xFFE2B0), 0.2 * fade));
        let come = smooth((t - 155.8) / 0.8);
        if come > 0. {
            let wide = h.y < 0.8 * h.x;
            let size = if wide { (h.y / 500.).min(h.x / 760.) } else { (h.x / 455.).min(h.y / 820.) };
            let (open, bow) = (self.cues.sung, 0.16 * during(t, 156.9, 158.4, 0.5));
            let at = v(-(if wide { 0.75 } else { 0.5 }) * h.x, h.y - 20. * size + 470. * size * (1. - come));
            self.local(at, size).gent(&HOST, Mien { hands: [v(-110., -44.), v(150., -236. + 20. * (8. * t).sin())], open, gaze: v(0.8, 0.), brow: 1., lean: bow });
        }
        let gone = (t - 155.4) / 2.6;
        if gone > 0. {
            let hop = (gone * 3.1).fract();
            self.ball(v(mix(-1.1, 1.15, gone) * h.x, 0.84 * h.y - 4. * 0.34 * h.y * hop * (1. - hop)), 0.07 * h.y, Ball::Beach, [5. * gone, 6. * gone], 0.2 * (-(hop.min(1. - hop) / 0.08).powi(2)).exp(), 1.);
        }
    }
}

/// How the ball in the picture turns.
fn self_time(t: f32) -> f32 {
    0.9 * t
}
