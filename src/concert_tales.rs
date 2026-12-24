//! A samurai among the stars, a fortune teller's tent and a ring of old stones.
use super::*;

/// Stone keeps the same grain wherever it stands.
pub(super) fn grain(p: Vec2) -> f32 {
    let wave = |a: f32, b: f32| (a * p.x + b * p.y).sin();
    (0.5 + 0.2 * wave(0.061, 0.023) + 0.16 * wave(-0.047, 0.108) + 0.12 * wave(0.19, 0.07) + 0.09 * wave(0.11, -0.31)).clamp(0., 1.)
}

impl Art<'_> {
    /// "Samouraï de l'univers": he stands on a rock before a red sun and draws at every line.
    pub(super) fn star_samurai(&mut self, h: Vec2) {
        let (t, Cues { free, peak, line, .. }) = (self.t, self.cues);
        let (void, violet, red, wine) = (ink(0x04020C), ink(0x2E1452), ink(0xFF3B2E), ink(0x7A0E2C));
        self.wash(Vec2::ZERO, h * 2., void, violet);
        for (x, y, r, c) in [(-0.7, -0.3, 0.8, 0x4A1E9C_u32), (0.75, -0.55, 0.7, 0x1E4AA8), (0.1, -0.7, 0.9, 0x8A1E6A)] {
            self.halo(v(x, y) * h + v(18. * (0.1 * t + x * 9.).sin(), 0.), v(0.8, 0.6) * h.y * r, a(ink(c), 0.42));
        }
        self.stars(h, 190, 6.);
        // A ringed world, far off.
        let (far, r) = (v(-0.66 * h.x, -0.52 * h.y), 0.13 * h.min_elem());
        for (k, wide) in [1.95, 1.7, 1.5].into_iter().enumerate() {
            self.ringed(far, r * wide, k, false);
        }
        self.halo(far, Vec2::splat(1.9 * r), a(ink(0x6AA0FF), 0.3));
        let (mid, u) = (self.mid, self.u);
        self.out.net(41, 9, &|x, y| {
            let d = Vec2::angled(TAU * x) * y;
            let light = (0.55 - 0.62 * d.x - 0.5 * d.y).clamp(0.05, 1.);
            let band = 0.12 * (9. * (d.y + 0.3 * d.x) + 0.6).sin();
            (mid + (far + d * r) * u, blend(ink(0x0C1030), ink(0xA9B8FF), (light + band).clamp(0., 1.)))
        });
        for (k, wide) in [1.95, 1.7, 1.5].into_iter().enumerate() {
            self.ringed(far, r * wide, k, true);
        }
        // The sun, cut by bands of cloud as on a woodblock.
        let (sun, r) = (v(0., 0.46 * h.y), 0.56 * h.y.min(1.35 * h.x));
        self.halo(sun, Vec2::splat(1.9 * r), a(red, 0.5 + 0.12 * peak));
        self.out.net(65, 9, &|x, y| {
            let d = Vec2::angled(TAU * x) * y;
            (mid + (sun + d * r) * u, blend(red, wine, (0.42 + 0.62 * d.y).clamp(0., 1.)))
        });
        for i in 0..5 {
            let y = 0.12 + 0.17 * i as f32;
            let half = (1. - y * y).max(0.).sqrt() * r;
            let thin = r * (0.012 + 0.011 * i as f32);
            let drift = 0.12 * r * (0.21 * t + 1.7 * i as f32).sin();
            self.box_at(sun + v(drift, y * r), v(half * (2.2 - 0.5 * rnd(i, 3)), 2. * thin), thin, blend(violet, wine, 0.35));
        }
        // (A cut of light crosses the sky as each line begins.)
        let cut = (line / 0.5).clamp(0., 1.);
        if cut < 1. {
            let (from, to) = (v(-1.1 * h.x, -0.36 * h.y), v(1.1 * h.x, 0.5 * h.y));
            let on = |f: f32| from + (to - from) * f.clamp(0., 1.);
            let (tail, tip) = (on(smooth(1.5 * cut - 0.5)), on(smooth(1.6 * cut)));
            self.line([tail, tip], 26., a(red, 0.3 * (1. - cut)));
            self.line([tail, tip], 5., a(WHITE, 1. - cut));
        }
        let s = (h.y / 500.).min(h.x / 400.) * mix(0.56, 1.04, free);
        let at = v(0.02 * h.x * (0.3 * t).sin(), mix(0.95, 0.98, free) * h.y);
        self.halo(at - v(0., 220. * s), v(330., 330.) * s, a(ink(0xFFB48A), 0.3));
        // The rock he stands on turns slowly under him.
        self.local(at, s).rock();
        self.local(at, s).samurai(peak);
        for i in 0..44 {
            let f = (rnd(i, 71) + t * (0.03 + 0.05 * rnd(i, 72))).fract();
            let p = v((rnd(i, 73) * 2.6 - 1.1 - 0.7 * f) * h.x, (2.3 * f - 1.15) * h.y) + v(24. * (1.3 * t + i as f32).sin(), 0.);
            let size = (4. + 6. * rnd(i, 74)) * h.y / 500.;
            let turn = 1.7 * t * (rnd(i, 75) - 0.3) + i as f32;
            self.part("M -100 0 C -60 -58 40 -60 100 0 C 40 40 -50 48 -100 0", p, turn, v(0.01, 0.01 * (0.35 + 0.65 * (0.9 * t + i as f32).cos().abs())) * size, [-60., 48.], [ink(0xFFD9E0), ink(0xF07A98)]);
        }
        self.halo(v(0., -0.02 * h.y), h * v(0.95, 0.36), a(ink(0x05020C), 0.42 * (1. - free)));
    }

    /// Half of a ring about a world: the near half or the far one.
    fn ringed(&mut self, at: Vec2, r: f32, k: usize, near: bool) {
        let turn = Rot2::from_angle(-0.32);
        let from = if near { 0. } else { PI };
        let line: [Vec2; 33] = std::array::from_fn(|i| {
            let d = Vec2::angled(from + PI * i as f32 / 32.);
            at + turn * (d * v(r, 0.26 * r))
        });
        self.line(line, 0.13 * r * (1. - 0.2 * k as f32), a([ink(0xFFC48A), ink(0xE87A9C), ink(0xA88AFF)][k], if near { 0.85 } else { 0.5 }));
    }

    fn rock(&mut self) {
        let (top, low) = (ink(0x4A2238), ink(0x0A0512));
        self.shape([v(-250., 24.), v(-196., 4.), v(-120., -5.), v(-30., 2.), v(66., -6.), v(150., 0.), v(214., 14.), v(262., 40.), v(190., 92.), v(-180., 92.)], top);
        self.shape([v(-250., 24.), v(-150., 30.), v(-60., 20.), v(40., 32.), v(160., 22.), v(262., 40.), v(190., 92.), v(-180., 92.)], low);
        self.line([v(-196., 4.), v(-120., -5.), v(-30., 2.), v(66., -6.), v(150., 0.), v(214., 14.)], 3.6, ink(0xFF8A6A));
    }

    /// In full armour, the long sword raised in both hands.
    fn samurai(&mut self, peak: f32) {
        let t = self.t;
        let (black, plate, lace, gold) = (ink(0x07060E), ink(0x2B2A44), ink(0xD8322C), ink(0xF2C25C));
        let (rim, steel) = (ink(0xFF9A72), ink(0xEAF2FF));
        let breathe = 2.2 * (1.2 * t).sin();
        // The sash and what hangs from his back fly in a wind of their own.
        for (k, c) in [(0, lace), (1, ink(0x8A1420))] {
            let line: [Vec2; 15] = std::array::from_fn(|i| {
                let f = i as f32 / 14.;
                v(-34. - 250. * f, -286. + 40. * k as f32 - 40. * f + 30. * f * (5. * f - 2.6 * t + k as f32).sin())
            });
            for i in 0..14 {
                let (p, q, w) = (line[i], line[i + 1], |i: usize| v(0., 15. * (1. - i as f32 / 16.)));
                self.shape([p - w(i), q - w(i + 1), q + w(i + 1), p + w(i)], blend(c, black, 0.3 + 0.3 * (0.9 * i as f32 - 2.6 * t).sin()));
            }
        }
        // Legs, shins, wide trousers.
        for side in [-1., 1.] {
            self.part("M 8 -196 L 74 -192 C 92 -140 98 -106 92 -76 L 44 -70 C 36 -110 22 -140 6 -160", Vec2::ZERO, 0., v(side, 1.), [-196., -70.], [ink(0x3A2C54), black]);
            self.part("M 48 -80 L 92 -84 L 88 -20 L 104 0 L 46 0 L 52 -24", Vec2::ZERO, 0., v(side, 1.), [-84., 0.], [plate, black]);
            for i in 0..4 {
                self.line([v(side * 53., -70. + 14. * i as f32), v(side * 88., -73. + 14. * i as f32)], 3., if i % 2 == 0 { gold } else { lace });
            }
            self.line([v(side * 75., -190.), v(side * 94., -120.), v(side * 92., -80.), v(side * 88., -22.)], 3.4, rim);
        }
        self.part("M -26 -204 L 26 -204 L 34 -104 L -34 -104", Vec2::ZERO, 0., Vec2::splat(1.), [-204., -104.], [ink(0x4A1A2E), black]);
        // The skirt of plates.
        for side in [-1., 1.] {
            for k in 0..3 {
                let x = 4. + 28. * k as f32;
                for i in 0..3 {
                    let (y, w) = (-214. + 17. * i as f32, 27. + 2.4 * i as f32);
                    let lean = 5. * (i * k) as f32;
                    self.shape([v(side * (x + lean), y), v(side * (x + w + lean), y - 1.), v(side * (x + w + lean + 3.), y + 15.), v(side * (x + lean), y + 16.)], blend(plate, black, 0.2 * k as f32));
                    self.line([v(side * (x + lean), y + 15.), v(side * (x + w + lean + 3.), y + 14.)], 3., lace);
                }
            }
        }
        let up = v(0., breathe);
        let mut top = self.local(up, 1.);
        top.pair("M 0 -334 C 38 -334 62 -326 74 -306 C 80 -270 72 -238 64 -212 L 0 -208", [-334., -208.], [ink(0x3E3C62), black]);
        for i in 0..5 {
            let y = -300. + 19. * i as f32;
            top.line([v(-68. + 2. * i as f32, y), v(0., y + 6.), v(68. - 2. * i as f32, y)], 3.4, if i % 2 == 0 { lace } else { gold });
        }
        top.line([v(-64., -216.), v(0., -211.), v(64., -216.)], 11., ink(0x8A1420));
        top.bar([v(-24., -222.), v(-84., -190.), v(-150., -150.)], 9., [black, ink(0x8A6A3A)]);
        // Arms to the grip, and the blade.
        let swing = -0.92 + 0.1 * (0.7 * t).sin() + 0.24 * peak * (1.9 * t).sin();
        let (hand, way) = (v(96., -286.), Vec2::angled(swing));
        let side = way.rot90();
        for (from, elbow, grip) in [(v(-60., -304.), v(-14., -246.), hand - way * 26.), (v(66., -304.), v(116., -252.), hand)] {
            top.line([from, elbow, grip], 34., black);
            top.line([from, elbow, grip], 24., plate);
            for f in [0.3, 0.55, 0.8] {
                let p = elbow + (grip - elbow) * f;
                let d = (grip - elbow).normalized().rot90() * 13.;
                top.line([p - d, p + d], 3., gold);
            }
        }
        let on = |x: f32, y: f32| hand + way * x + side * y;
        top.halo(on(180., -8.), v(190., 190.), a(steel, 0.2));
        top.line([on(-52., 0.), on(24., 0.)], 13., ink(0x1A1420));
        for i in 0..6 {
            top.line([on(-46. + 12. * i as f32, -6.), on(-38. + 12. * i as f32, 6.)], 2.6, gold);
        }
        top.line([on(26., -17.), on(26., 17.)], 8., gold);
        let bow = |x: f32| -0.00042 * (x - 30.) * (x - 30.);
        let blade: Vec<Vec2> = (0..=10).map(|i| 30. + 29. * i as f32).map(|x| on(x, bow(x) - 6.)).chain([on(337., bow(337.) + 2.)]).chain((0..=10).rev().map(|i| 30. + 29. * i as f32).map(|x| on(x, bow(x) + 6.))).collect();
        let blade: [Vec2; 23] = blade.try_into().expect("23 points");
        top.shape(blade, ink(0x8FA6CC));
        let edge: [Vec2; 11] = std::array::from_fn(|i| { let x = 30. + 29.6 * i as f32; on(x, bow(x) - 4.2) });
        top.line(edge, 3.4, WHITE);
        let shine = 30. + 300. * (0.32 * t).fract();
        top.gleam(on(shine, bow(shine)), 9., WHITE);
        // Shoulder plates over the arms.
        for side in [-1., 1.] {
            for i in 0..5 {
                let (y, w) = (-328. + 15. * i as f32, 50. + 3. * i as f32);
                let x = 52. + 3. * i as f32;
                top.shape([v(side * x, y), v(side * (x + w), y + 7.), v(side * (x + w + 2.), y + 20.), v(side * x, y + 14.)], blend(ink(0x4A4872), black, 0.13 * i as f32));
                top.line([v(side * x, y + 13.), v(side * (x + w + 2.), y + 19.)], 3.2, if i % 2 == 0 { lace } else { gold });
            }
            top.line([v(side * 102., -321.), v(side * 118., -250.)], 3., rim);
        }
        // The helmet with its crescent, the mask under it.
        top.pair("M 0 -424 C 40 -424 58 -400 62 -376 C 84 -362 98 -340 104 -316 L 74 -322 L 46 -346 L 0 -350", [-424., -316.], [ink(0x4C4A78), black]);
        for i in 0..3 {
            let y = -362. + 13. * i as f32;
            for side in [-1., 1.] {
                top.line([v(side * 46., y), v(side * (74. + 12. * i as f32), y + 10. + 4. * i as f32)], 3., if i == 1 { gold } else { lace });
            }
        }
        top.cast("M 0 -396 C 26 -396 40 -384 42 -366 C 40 -344 24 -324 0 -320 W", [-396., -320.], [ink(0x8A1420), ink(0x1C0610)]);
        top.shape([v(-40., -384.), v(40., -384.), v(36., -368.), v(0., -372.), v(-36., -368.)], black);
        for side in [-1., 1.] {
            top.halo(v(side * 16., -377.), v(26., 13.), a(ink(0xFFE08A), 0.9));
            top.shape([v(side * 7., -375.), v(side * 25., -381.), v(side * 22., -374.)], ink(0xFFF4C8));
            top.line([v(side * 6., -350.), v(side * 24., -343.)], 3., gold);
        }
        top.shape([v(-14., -341.), v(0., -345.), v(14., -341.), v(8., -335.), v(-8., -335.)], black);
        top.cast("M 0 -456 C 34 -456 54 -430 56 -398 L 64 -388 C 40 -398 18 -402 0 -402 W", [-456., -388.], [ink(0x5C5A8C), black]);
        for k in [-0.7, -0.35, 0., 0.35, 0.7] {
            top.line([v(4. * k, -454.), v(40. * k, -430.), v(62. * k, -402.)], 2.2, a(gold, 0.8));
        }
        top.pair("M 0 -424 C 34 -430 70 -470 78 -536 C 96 -486 78 -428 26 -404 L 0 -400", [-536., -400.], [ink(0xFFE9A8), ink(0xB4741E)]);
        top.dot(v(0., -414.), 12., gold);
        top.dot(v(0., -414.), 7., lace);
        top.line([v(-52., -424.), v(-34., -446.), v(0., -456.), v(34., -446.), v(52., -424.)], 3., rim);
    }

    /// "Tarot Woman": what the cards say, by candlelight.
    pub(super) fn fortune(&mut self, h: Vec2) {
        let (t, Cues { free, peak, gaze, .. }) = (self.t, self.cues);
        let (night, gold) = (ink(0x0A0414), ink(0xF0BC4A));
        self.wash(Vec2::ZERO, h * 2., night, ink(0x240A38));
        self.halo(v(0., 0.5 * h.y), v(1.05 * h.x, 1. * h.y), a(ink(0x8A3A6A), 0.5));
        // The wheel of the year turns behind everything.
        let (hub, r) = (v(0., -0.02 * h.y), 0.86 * h.min_elem());
        for (k, f) in [1., 0.94, 0.7, 0.66, 0.36].into_iter().enumerate() {
            self.rim(hub, Vec2::splat(r * f), if k % 2 == 0 { 2.4 } else { 1.4 }, a(gold, 0.34));
        }
        let turn = 0.035 * t;
        for i in 0..12 {
            let d = Vec2::angled(turn + TAU * i as f32 / 12.);
            self.line([hub + d * 0.36 * r, hub + d * 0.66 * r], 1.6, a(gold, 0.26));
            self.line([hub + d * 0.7 * r, hub + d * 0.94 * r], 1.6, a(gold, 0.3));
            let e = Vec2::angled(turn + TAU * (i as f32 + 0.5) / 12.);
            self.omen(hub + e * 0.82 * r, 0.075 * r, i, a(gold, 0.62));
            let star: [Vec2; 4] = [hub + e * 0.62 * r, hub + Vec2::angled(turn + TAU * (i as f32 + 0.36) / 12.) * 0.44 * r, hub + e * 0.38 * r, hub + Vec2::angled(turn + TAU * (i as f32 + 0.64) / 12.) * 0.44 * r];
            self.shape(star, a(gold, 0.13));
        }
        for i in 0..36 {
            let p = v(2. * rnd(i, 91) - 1., 2. * rnd(i, 92) - 1.) * h;
            self.gleam(p, 2. + 4. * rnd(i, 93), a(gold, 0.25 + 0.25 * (1.1 * t + 3. * i as f32).sin()));
        }
        // Velvet to either side.
        let (mid, u) = (self.mid, self.u);
        for side in [-1., 1.] {
            self.out.net(33, 15, &|x, y| {
                let tied = 0.5 + 0.5 * (1. - (-(((y - 0.62) / 0.2).powi(2))).exp());
                let wide = 0.3 * h.x * (tied * (1. - 0.2 * y) + 0.06 * (1.3 * y + 0.4 * t).sin());
                let p = v(side * (1.02 * h.x - wide * x), (2.04 * y - 1.02) * h.y);
                let fold = 0.5 + 0.5 * (x * 27. + 2.4 * (y * 2.).sin() + 0.25 * (0.6 * t + 3. * y).sin()).sin();
                let c = blend(ink(0x18041E), ink(0x8A1E4E), fold.powf(1.4) * (0.35 + 0.65 * smooth(1.4 * y)));
                (mid + p * u, blend(c, BLACK, 0.35 * x.powi(6)))
            });
            let tie = v(side * (1.02 - 0.075) * h.x, 0.262 * h.y);
            self.line([tie + v(-0.076 * h.x, -13.), tie + v(-0.03 * h.x, -1.), tie + v(0.03 * h.x, -1.), tie + v(0.076 * h.x, -13.)], 10., gold);
            for i in 0..7 {
                let x = 4.4 * (i as f32 - 3.);
                self.line([tie + v(0.3 * x, 0.), tie + v(x, 62. + 3. * (1.4 * t + i as f32).sin())], 3.6, blend(gold, ink(0x7A4A12), 0.12 * i as f32));
            }
            self.dot(tie, 9., gold);
        }
        let s = (h.y / 500.).min(h.x / 460.) * mix(0.7, 1.12, free);
        self.local(v(0., mix(1.0, 1.04, free) * h.y), s).teller(peak, gaze, h.x / s);
        self.halo(v(0., -0.02 * h.y), h * v(0.95, 0.4), a(ink(0x08030F), 0.5 * (1. - free)));
    }

    /// A small sign as they stand on the cards: sun, moon, star, eye, wheel, sword.
    pub(super) fn omen(&mut self, at: Vec2, r: f32, which: usize, c: Color32) {
        match which % 6 {
            0 => {
                self.dot(at, 0.42 * r, c);
                for i in 0..8 {
                    let d = Vec2::angled(TAU * i as f32 / 8.);
                    self.line([at + d * 0.58 * r, at + d * r], 0.12 * r, c);
                }
            }
            1 => self.part("M 30 -80 C -40 -80 -70 -40 -70 0 C -70 40 -40 80 30 80 C -10 56 -22 30 -22 0 C -22 -30 -10 -56 30 -80", at, 0.2, Vec2::splat(0.011 * r), [-80., 80.], [c, c]),
            2 => self.out.fill(&super::super::super::draw::sparkle(self.mid + at * self.u, r * self.u), c),
            3 => {
                self.part("M -100 0 C -50 -64 50 -64 100 0 C 50 64 -50 64 -100 0 M -78 0 C -40 46 40 46 78 0 C 40 -46 -40 -46 -78 0", at, 0., Vec2::splat(0.01 * r), [-64., 64.], [c, c]);
                self.dot(at, 0.26 * r, c);
            }
            4 => {
                self.rim(at, Vec2::splat(0.8 * r), 0.11 * r, c);
                for i in 0..4 {
                    let d = Vec2::angled(PI * i as f32 / 4.) * 0.8 * r;
                    self.line([at - d, at + d], 0.09 * r, c);
                }
            }
            _ => {
                self.line([at - v(0., r), at + v(0., 0.7 * r)], 0.16 * r, c);
                self.line([at + v(-0.42 * r, 0.3 * r), at + v(0.42 * r, 0.3 * r)], 0.14 * r, c);
                self.dot(at + v(0., 0.8 * r), 0.16 * r, c);
            }
        }
    }

    /// She sits behind the ball. Below her the table, candles and the cards.
    fn teller(&mut self, peak: f32, gaze: f32, half: f32) {
        let t = self.t;
        let (black, gold, dim) = (ink(0x0A0510), ink(0xF4C65A), ink(0x9A6420));
        let (skin, shade) = (ink(0xDDA27A), ink(0x5E2E3A));
        let (robe, fold) = (ink(0x6A2A8E), ink(0x1C0A2E));
        self.halo(v(0., -250.), v(250., 260.), a(ink(0xB46AD8), 0.35));
        // Hair, robe, shoulders.
        self.pair("M 0 -402 C 44 -402 62 -372 62 -334 C 64 -290 84 -262 92 -220 L 40 -200 L 0 -210", [-402., -200.], [ink(0x2A1624), black]);
        self.pair("M 0 -262 C 40 -262 84 -244 112 -214 C 140 -170 152 -120 158 -70 L 0 -60", [-262., -60.], [robe, fold]);
        self.cast("M 0 -272 L 18 -272 C 22 -252 40 -246 54 -242 C 34 -214 14 -202 0 -200 W", [-272., -200.], [skin, shade]);
        for (k, r) in [(0, 30.), (1, 44.)] {
            for i in 0..11 {
                let f = i as f32 / 10. * 2. - 1.;
                self.dot(v(f * r, -244. + (18. + 14. * k as f32) * (1. - f * f)), 4. - 0.4 * k as f32, gold);
            }
        }
        // Her face looks down into the ball, up on the high notes.
        let nod = v(3.5 * gaze, 3. * (0.8 * t).sin());
        let mut face = self.local(v(0., -326.) + nod, 1.);
        face.cast("M 0 -56 C 32 -56 40 -28 37 -4 C 34 28 16 52 0 56 W", [-56., 56.], [skin, ink(0x8E4E48)]);
        face.cast("M 0 -72 C 42 -72 58 -44 54 -14 C 48 -34 34 -44 0 -46 W", [-72., -14.], [ink(0xD8344E), ink(0x5A0E2E)]);
        face.shape([v(46., -28.), v(74., -8.), v(84., 34.), v(66., 26.), v(58., 60.), v(44., 10.)], ink(0x8E1A3A));
        for i in 0..9 {
            let f = i as f32 / 8. * 2. - 1.;
            face.dot(v(47. * f, -36. - 10. * (1. - f * f) + 1.4 * (2. * t + i as f32).sin()), 5., if i % 2 == 0 { gold } else { ink(0xFFE9A8) });
        }
        let open = 0.35 + 0.65 * peak;
        for side in [-1., 1.] {
            let eye = v(side * 16., -8.);
            face.oval(eye, v(12.5, 9.), a(ink(0x4A1440), 0.75));
            face.oval(eye, v(9.4, 5.6 * open), ink(0xFFF6E4));
            face.dot(eye + v(2.6 * gaze, 1.), 4. * open.sqrt(), ink(0x3A8A5A));
            face.dot(eye + v(2.6 * gaze, 1.), 1.8, black);
            face.line([eye + v(-11., 1.), eye + v(0., -6.4 * open - 1.), eye + v(side * 14., -4.)], 2.8, black);
            face.line([eye + v(-9., -15.), eye + v(2., -19.), eye + v(12., -15.)], 2.6, ink(0x2A1420));
            face.rim(v(side * 41., 22.), Vec2::splat(11.), 3.4, gold);
            face.dot(v(side * 41., 36.), 3.4, ink(0xFFE9A8));
        }
        face.line([v(-1., -2.), v(-4., 14.), v(3., 16.)], 2., a(ink(0x6A2E34), 0.8));
        face.part("M -13 0 C -6 -6 -2 -5 0 -3 C 2 -5 6 -6 13 0 C 6 8 -6 8 -13 0", v(0., 30.), 0., v(1., 1. + 0.4 * peak), [-6., 8.], [ink(0xE2324E), ink(0x7A1030)]);
        face.dot(v(15., 18.), 1.7, black);
        // The table, the ball on its stand.
        let (mid, u) = (self.mid, self.u);
        self.out.net(41, 6, &|x, y| {
            let px = (2. * x - 1.) * half;
            let drop = 9. * (0.05 * px + 0.6).sin().abs() * smooth(3. * y - 0.4);
            let c = blend(ink(0x7A1A46), ink(0x16040F), (0.24 + 0.9 * y - 0.32 * (-(px / 210.).powi(2)).exp()).clamp(0., 1.));
            (mid + v(px, mix(-96., 40., y) + drop) * u, c)
        });
        self.line([v(-half, -96.), v(half, -96.)], 4., gold);
        for i in 0..(half / 17.) as usize {
            for side in [-1., 1.] {
                let x = side * (8. + 17. * i as f32);
                self.line([v(x, -95.), v(x, -82. + 3. * (0.05 * x + 1.4 * t).sin())], 3., blend(gold, dim, 0.4));
            }
        }
        for i in 0..7 {
            // Seven cards in a fan before the ball.
            let f = i as f32 - 3.;
            let at = v(f * 84., -34. + 2.2 * f * f);
            self.tarot(at, 0.075 * f, 0.62, i, i == ((0.45 * t) as usize * 3) % 7);
        }
        let ball = v(0., -142.);
        self.cast("M 0 -100 L 44 -100 C 40 -88 58 -84 64 -72 L 0 -70 W", [-100., -70.], [gold, ink(0x5A3210)]);
        self.halo(ball, Vec2::splat(190.), a(ink(0xB48AFF), 0.4 + 0.3 * peak));
        self.dot(ball, 59., ink(0x1C0E3A));
        for i in 0..16 {
            // (What moves in it takes the colours of a rainbow when the song rises.)
            let f = 0.5 * t * (0.4 + 0.5 * rnd(i, 3)) + TAU * rnd(i, 4);
            let p = v(f.cos(), 0.8 * (1.3 * f + i as f32).sin()) * 30.;
            let c = blend(ink(0xA98AFF), space::spectrum((rnd(i, 5) + 0.05 * t).fract()), 0.35 + 0.65 * peak);
            self.halo(ball + p, v(27., 22.), a(c, 0.5));
        }
        self.omen(ball, 24., (0.4 * t) as usize, a(WHITE, 0.75 * (PI * (0.4 * t).fract()).sin()));
        self.rim(ball, Vec2::splat(58.), 3., a(ink(0xE8D8FF), 0.8));
        self.part("M -44 -14 C -40 -36 -22 -48 -4 -50 C -20 -40 -32 -28 -36 -10", ball, 0., Vec2::splat(1.), [-50., -10.], [a(WHITE, 0.85), a(WHITE, 0.25)]);
        // Hands over it, with rings.
        for side in [-1., 1.] {
            let wave = 5. * (1.1 * t + side).sin();
            let wrist = v(side * 122., -168. + wave);
            self.line([v(side * 146., -96.), v(side * 150., -130.), wrist], 40., fold);
            self.line([v(side * 146., -96.), v(side * 150., -130.), wrist], 30., robe);
            self.line([wrist + v(side * 6., 0.), wrist + v(-side * 18., -8.)], 22., skin);
            for i in 0..4 {
                let f = i as f32;
                let root = wrist + v(-side * 24., -14. + 7. * f);
                let bend = 4. * (1.7 * t + 0.8 * f + side).sin();
                self.line([root, root + v(-side * 24., -5. + 4. * f + 0.4 * bend), root + v(-side * (43. - 4. * f), 6. + 6. * f + bend)], 7.6, blend(skin, shade, 0.14 * f));
                if i % 2 == 0 {
                    self.line([root + v(-side * 9., -5.), root + v(-side * 9., 4.)], 4., gold);
                }
            }
            for i in 0..3 {
                self.line([wrist + v(side * (2. + 6. * i as f32), -13.), wrist + v(side * (2. + 6. * i as f32), 13.)], 2.6, gold);
            }
            // Candles.
            for (k, x, tall) in [(0, 236., 78.), (1, 292., 112.), (2, 344., 62.)] {
                let foot = v(side * x, -88.);
                self.rect(foot - v(0., 0.5 * tall), v(21., tall), ink(0xE8D2A4));
                self.rect(foot - v(5., 0.5 * tall), v(5., tall), WHITE);
                self.halo(foot - v(0., tall + 18.), v(96., 96.), a(ink(0xFFB24A), 0.6));
                self.line([foot - v(0., tall), foot - v(0., tall + 9.)], 2.4, black);
                self.flame(foot - v(0., tall + 4.), 8., 38., k + if side > 0. { 5 } else { 0 });
                self.oval(foot, v(24., 6.), dim);
            }
        }
    }

    /// One card: its back with the wheel of stars, or its picture.
    fn tarot(&mut self, at: Vec2, turn: f32, size: f32, which: usize, open: bool) {
        let gold = ink(0xF0BC4A);
        let turn = Rot2::from_angle(turn);
        let q = |x: f32, y: f32| at + turn * (v(x, y) * size);
        let quad = |x: f32, y: f32| [q(-x, -y), q(x, -y), q(x, y), q(-x, y)];
        self.shape(quad(47., 72.), ink(0x120622));
        self.shape(quad(44., 69.), gold);
        self.shape(quad(40., 65.), if open { ink(0xF4E4BE) } else { ink(0x24104A) });
        let c = if open { ink(0x5A1E5E) } else { a(gold, 0.85) };
        self.omen(at, if open { 26. } else { 21. } * size, if open { which } else { 2 }, c);
        for [x, y] in [[-28., -52.], [28., -52.], [28., 52.], [-28., 52.]] {
            self.dot(q(x, y), 3.4 * size, c);
        }
    }

    /// "Stonehenge", in full size. The one that came from the workshop is let down in the solo.
    pub(super) fn megalith(&mut self, h: Vec2) {
        let (t, Cues { free, peak, .. }) = (self.t, self.cues);
        let (night, teal, dusk, fire) = (ink(0x070B16), ink(0x24485A), ink(0xE8824A), ink(0xFF9A3C));
        let far = 0.42 * h.y;
        self.wash(v(0., -0.42 * h.y), v(2. * h.x, 1.16 * h.y), night, teal);
        self.wash(v(0., 0.5 * (0.16 * h.y + far)), v(2. * h.x, far - 0.16 * h.y), teal, dusk);
        self.stars(v(h.x, 0.98 * h.y), 130, 0.);
        // The moon stands in the ring; long clouds go by.
        let moon = v(-0.56 * h.x, -0.6 * h.y);
        self.halo(moon, Vec2::splat(0.42 * h.y), a(ink(0xA8C4D8), 0.45));
        self.dot(moon, 0.1 * h.min_elem(), ink(0xF2F0E2));
        self.mist(h, [-0.38 * h.y, 0.2 * h.y, 0.008], 8, a(ink(0x182C3C), 0.7), 70);
        self.halo(v(0., far), v(0.9 * h.x, 0.3 * h.y), a(ink(0xFFB46A), 0.55));
        self.hills(h, far + 16., 0.05 * h.y, 500., ink(0x1C2E30));
        self.wash(v(0., 0.5 * (far + 14. + h.y)), v(2. * h.x, h.y - far - 14.), ink(0x25342C), ink(0x070B0A));
        let wide = (0.94 * h.x).min(1.5 * h.y);
        // (A tall screen is narrow: nobody is larger than there is room for.)
        let s = (h.y / 500.).min(h.x / 420.);
        let glow = 0.7 + 0.3 * peak;
        // The ring, from the far side to the near one.
        let mut ring: Vec<(f32, f32, usize)> = (0..9).map(|i| {
            let d = Vec2::angled(TAU * (i as f32 + 0.5) / 9. - 0.5 * PI);
            (d.x, d.y, i)
        }).collect();
        ring.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (x, z, i) in ring {
            let near = 0.62 + 0.38 * z;
            let foot = v(0.86 * wide * x * (0.72 + 0.28 * near), far + 0.05 * h.y + 0.34 * h.y * near * near);
            let size = s * (85. + 115. * near);
            // (The two nearest stand to the sides, not before the words.)
            if z > 0.8 {
                continue;
            }
            self.trilith(foot, size, i, near, glow);
            if i % 2 == 0 {
                let torch = foot + v(size * 0.66, 0.06 * size);
                self.line([torch, torch - v(0., 0.42 * size)], 0.035 * size, ink(0x140D08));
                self.halo(torch - v(0., 0.5 * size), v(0.5, 0.5) * size, a(fire, 0.55));
                self.flame(torch - v(0., 0.4 * size), 0.05 * size, 0.24 * size, i);
            }
        }
        // Hooded figures walk round the middle.
        for i in 0..7 {
            let d = Vec2::angled(0.16 * t + TAU * i as f32 / 7.);
            let near = 0.62 + 0.38 * d.y;
            let foot = v(0.44 * wide * d.x, far + 0.13 * h.y + 0.3 * h.y * near * near);
            self.local(foot, s * (0.3 + 0.52 * near) * mix(1., 0.8, free)).druid(i, d.x.signum() * -1.);
        }
        self.mist(h, [far + 0.1 * h.y, 0.07 * h.y, 0.02], 8, a(ink(0xB8CCC8), 0.17), 80);
        // And here it comes: eighteen inches high.
        if free > 0.02 {
            let down = smooth(1.3 * free);
            let foot = v(0., mix(-1.2, 0.62, down) * h.y + 4. * (1.6 * t).sin());
            let small = 105. * s;
            let turn = 0.05 * (0.9 * t).sin();
            self.halo(v(0., 0.64 * h.y), v(0.32, 0.1) * h.y, a(ink(0xFFF2C8), 0.75 * down));
            self.shape([v(-0.05 * h.x, -h.y), v(0.05 * h.x, -h.y), v(0.3 * h.y, 0.68 * h.y), v(-0.3 * h.y, 0.68 * h.y)], a(ink(0xFFF2C8), 0.09 * down));
            for x in [-0.5, 0.5] {
                self.line([v(x * small, -h.y), foot + v(x * small + turn * 90., -1.02 * small)], 2.4, ink(0xC8BFA8));
            }
            self.trilith(foot, small, 40, 1., 1.6);
            for (k, side) in [(0, -1.), (1, 1.)] {
                let hop = 13. * (4.2 * t + 1.6 * k as f32).sin().abs();
                self.local(v(side * 180. * s * down.max(0.2), 0.7 * h.y - hop * s), 0.62 * s * down).dancer(k);
            }
        }
        self.mist(h, [0.94 * h.y, 0.1 * h.y, 0.035], 9, a(ink(0xC8D8D4), 0.2), 90);
        self.halo(v(0., -0.02 * h.y), h * v(0.95, 0.4), a(ink(0x060A10), 0.42 * (1. - free)));
    }

    /// Two uprights and the stone across them, `size` high.
    fn trilith(&mut self, foot: Vec2, size: f32, seed: usize, near: f32, glow: f32) {
        self.halo(foot, v(0.7, 0.09) * size, a(BLACK, 0.7));
        for (k, side) in [(0, -1.), (1, 1.)] {
            self.stone(foot + v(side * 0.36 * size, -0.41 * size), v(0.13, 0.42) * size, seed * 3 + k, near, glow);
        }
        self.stone(foot + v(0.01 * size, -0.92 * size), v(0.56, 0.1) * size, seed * 3 + 2, near, glow);
    }

    fn stone(&mut self, at: Vec2, r: Vec2, seed: usize, near: f32, glow: f32) {
        let (mid, u) = (self.mid, self.u);
        let (dark, light, warm) = (ink(0x141A1E), ink(0xA9AFA6), ink(0xFFA45A));
        let s = seed as u32;
        let rough = |i: usize, k: u32| 0.16 * (rnd(i, s + k) - 0.5);
        let even = Vec2::splat(r.min_elem()) / r;
        self.out.net(9, 11, &|x, y| {
            let (i, k) = ((x * 8.).round() as usize, (y * 10.).round() as usize);
            // (Worn at the corners, uneven along every edge.)
            let (p, q) = (2. * x - 1., 2. * y - 1.);
            let worn = 1. - 0.1 * (p * q).powi(4);
            let d = v(p * worn + rough(k + 13 * i, 4) * even.x, q * worn + rough(i + 11 * k, 7) * even.y);
            let grit = grain(d * r * 1.6 / u.max(0.2).min(1.) + v(37. * seed as f32, 0.));
            let lit = (0.26 + 0.34 * grit - 0.24 * p - 0.16 * q) * (0.5 + 0.5 * near);
            let c = blend(dark, light, lit.clamp(0.03, 1.));
            (mid + (at + d * r) * u, blend(c, warm, (0.3 * glow * (0.5 + 0.5 * p).powi(3) * (0.4 + 0.6 * q.max(0.))).min(0.6)))
        });
        for i in 0..2 {
            let p = at + v(rnd(i, s + 21) - 0.5, rnd(i, s + 22) - 0.5) * r;
            self.line([p, p + v(0.2, 0.24) * r, p + v(0.12, 0.5) * r], 0.02 * r.min_elem() + 0.8, a(dark, 0.7));
        }
    }

    fn druid(&mut self, i: usize, way: f32) {
        let t = self.t;
        let step = 3. * (3. * t + 2. * i as f32).sin();
        let (cloth, dark, warm) = (ink(0xC8C2B0), ink(0x2A2A2C), ink(0xFFB46A));
        self.halo(v(0., 0.), v(46., 9.), a(BLACK, 0.6));
        self.part("M -4 -176 C 22 -178 30 -150 28 -130 C 44 -96 46 -40 52 0 C 20 6 -20 6 -50 0 C -44 -46 -42 -96 -28 -130 C -30 -156 -22 -174 -4 -176", v(0., step.abs() * -1.), 0.02 * step * way, v(way, 1.), [-176., 0.], [cloth, dark]);
        self.part("M 4 -164 C 20 -162 24 -146 20 -134 C 10 -128 2 -134 0 -146 C 0 -154 0 -160 4 -164", v(0., step.abs() * -1.), 0.02 * step * way, v(way, 1.), [-164., -130.], [BLACK, ink(0x14100E)]);
        self.line([v(way * 24., -108.), v(way * 40., -86.)], 11., cloth);
        self.rect(v(way * 44., -98.), v(8., 22.), ink(0xF0E4C8));
        self.halo(v(way * 44., -114.), v(34., 34.), a(warm, 0.8));
        self.oval(v(way * 44., -114.), v(3.4, 7.), ink(0xFFF0C0));
        self.line([v(-way * 12., -120.), v(-way * 16., -60.), v(-way * 14., -6.)], 2.6, a(dark, 0.6));
    }

    /// Two little people in green dance about the little stones.
    fn dancer(&mut self, k: usize) {
        let t = self.t;
        let kick = (4.2 * t + 1.6 * k as f32).sin();
        let (coat, dark, skin) = (if k == 0 { ink(0x3E9A4A) } else { ink(0xC8542A) }, ink(0x14100C), ink(0xF0C49A));
        for side in [-1., 1.] {
            let foot = v(side * (16. + 14. * kick * side), -4. - 18. * (kick * side).max(0.));
            self.line([v(side * 9., -46.), v(side * 15., -24.), foot], 11., dark);
            self.line([foot, foot + v(side * 15., -3.)], 9., ink(0x6A3A1C));
            let hand = v(side * 46., -104. - 16. * kick * side);
            self.line([v(side * 14., -86.), v(side * 34., -84.), hand], 10., coat);
            self.dot(hand, 7., skin);
        }
        self.cast("M 0 -100 C 18 -100 26 -86 28 -66 L 32 -36 L 0 -32 W", [-100., -32.], [coat, blend(coat, BLACK, 0.55)]);
        self.rect(v(0., -56.), v(56., 7.), dark);
        self.rect(v(0., -56.), v(11., 9.), ink(0xF0C04A));
        self.dot(v(0., -118.), 20., skin);
        self.cast("M 0 -112 C 16 -112 22 -106 20 -90 C 12 -74 4 -70 0 -70 W", [-112., -70.], [ink(0xE8E0D0), ink(0x9A8A78)]);
        for side in [-1., 1.] {
            self.dot(v(side * 7., -121.), 2.6, dark);
        }
        self.cast("M 0 -186 C 10 -166 22 -144 25 -128 L 0 -124 W", [-186., -124.], [ink(0xE23A2E), ink(0x7A1414)]);
    }
}
