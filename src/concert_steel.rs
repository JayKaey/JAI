//! Machines. The winged rider on saw blades is drawn for J.A.I. after the idea of the song.
//! Blades, wheels and the road read the distance travelled, so a seek needs no earlier frame.
use super::*;

/// A blade of a wing, a hundred long from its root.
const FEATHER: &str = "M 0 -4 C 22 -12 70 -11 100 2 C 74 8 30 9 0 5";

impl Art<'_> {
    /// Ruins along the lower edge going by, a few of their windows still burning.
    fn ruins(&mut self, h: Vec2, [base, high, wide, pace]: [f32; 4], c: Color32, fire: Color32, seed: u32) {
        let n = (2. * h.x / wide).ceil() as usize + 3;
        let span = n as f32 * wide;
        for i in 0..n {
            let x = (i as f32 * wide - self.t * pace).rem_euclid(span) - 0.5 * span;
            let (w, tall) = (wide * (0.55 + 0.5 * rnd(i, seed)), high * (0.35 + 0.65 * rnd(i, seed + 1)));
            let (l, r, top) = (x - 0.5 * w, x + 0.5 * w, base - tall);
            let bite = 0.12 + 0.3 * rnd(i, seed + 2);
            self.shape([v(l, h.y), v(l, top + tall * bite), v(l + 0.22 * w, top + 0.4 * tall * bite), v(l + 0.4 * w, top + 0.9 * tall * bite), v(l + 0.62 * w, top), v(r, top + 0.55 * tall * bite), v(r, h.y)], c);
            for k in 0..5 {
                if rnd(i * 7 + k, seed + 3) < 0.34 {
                    let p = v(l + w * (0.2 + 0.62 * rnd(i + k, seed + 4)), base - tall * 0.62 * rnd(k + 3 * i, seed + 5));
                    self.rect(p, v(0.055, 0.1) * wide, a(fire, 0.35 + 0.4 * rnd(k, i as u32)));
                }
            }
        }
    }

    /// A circular saw, `turn` its angle: brushed steel whose shine stays where the light is.
    fn blade(&mut self, at: Vec2, r: f32, turn: f32) {
        const TEETH: usize = 26;
        let (dark, light, hot) = (ink(0x1C2338), ink(0xDCEBFF), ink(0xFF8A2C));
        self.halo(at + v(0., 0.35 * r), v(1.7, 1.2) * r, a(hot, 0.36));
        let rim: [Vec2; TEETH * 3] = std::array::from_fn(|i| {
            let (tooth, part) = ((i / 3) as f32, i % 3);
            at + Vec2::angled(turn + TAU * (tooth + [0., 0.18, 0.62][part]) / TEETH as f32) * r * [0.9, 1.07, 0.93][part]
        });
        self.shape(rim, blend(dark, light, 0.42));
        let (mid, u) = (self.at(at), self.u);
        self.out.net(65, 4, &|x, y| {
            let d = Vec2::angled(TAU * x);
            let shine = (0.5 + 0.5 * (2. * (TAU * x + 0.62)).cos()).powi(5) + 0.22 * (0.5 + 0.5 * (2. * (TAU * x - 0.8)).cos()).powi(9);
            (mid + d * r * u * mix(0.2, 0.87, y), blend(dark, light, 0.13 + 0.8 * shine * (0.55 + 0.45 * y)))
        });
        for i in 0..5 {
            let from = turn + TAU * i as f32 / 5.;
            let slot: [Vec2; 9] = std::array::from_fn(|k| at + Vec2::angled(from + 0.07 * k as f32) * r * (0.42 + 0.05 * k as f32));
            self.line(slot, 0.05 * r, ink(0x070A14));
        }
        self.dot(at, 0.25 * r, ink(0x10141F));
        self.rim(at, Vec2::splat(0.25 * r), 0.03 * r, light);
        self.dot(at, 0.1 * r, blend(dark, light, 0.7));
    }

    /// Sparks thrown back from a point, falling as they cool.
    pub(super) fn sparks(&mut self, from: Vec2, way: Vec2, n: usize, seed: u32) {
        for i in 0..n {
            let f = (self.t * (1.5 + rnd(i, seed)) + rnd(i, seed + 1)).fract();
            let speed = way * (0.45 + 0.75 * rnd(i, seed + 2)) + v(0., -0.45 * way.x.abs() * (rnd(i, seed + 3) - 0.35));
            let at = |f: f32| from + speed * f + v(0., 0.5 * way.x.abs() * f * f);
            let c = blend(ink(0xFFF2C8), ink(0xFF4A10), f);
            self.line([at(f), at(f + 0.07)], 3.4 * (1. - f) + 0.8, a(c, 1. - f * f));
        }
    }

    pub(super) fn saw_rider(&mut self, h: Vec2) {
        let (t, Cues { free, peak, .. }) = (self.t, self.cues);
        let (night, blood, fire, gold) = (ink(0x090818), ink(0x64102C), ink(0xF4561A), ink(0xFFC46A));
        let ground = 0.7 * h.y;
        self.wash(v(0., -0.4 * h.y), v(2. * h.x, 1.2 * h.y), night, blood);
        self.wash(v(0., 0.6 * h.y), v(2. * h.x, 0.8 * h.y), blood, fire);
        self.halo(v(0., ground), v(1.3 * h.x, 0.62 * h.y), a(gold, 0.34 + 0.16 * peak));
        // (Clouds rush by, lit from the fires below them.)
        for i in 0..26 {
            let (k, y) = (rnd(i, 3), rnd(i, 5));
            let x = (rnd(i, 7) - t * (0.03 + 0.05 * k)).rem_euclid(1.) * 3. - 1.5;
            let p = v(x * h.x, (-0.95 + 1.35 * y) * h.y);
            let r = v(230. + 260. * k, 16. + 36. * rnd(i, 9));
            self.halo(p, r, a(ink(0x140A1E), 0.62));
            self.halo(p + v(0., 0.5 * r.y), r * v(0.8, 0.5), a(blend(blood, fire, y), 0.2 + 0.3 * y));
        }
        self.ruins(h, [ground + 40., 0.44 * h.y, 118., 26.], blend(blood, night, 0.45), fire, 31);
        self.halo(v(0., h.y), v(1.4 * h.x, 0.34 * h.y), a(fire, 0.5));
        self.ruins(h, [ground + 0.2 * h.y, 0.42 * h.y, 172., 71.], blend(night, blood, 0.12), gold, 41);
        let s = (h.y / 566.).min(h.x / 566.) * mix(0.66, 1.18, free);
        let at = v(h.x * 0.1 * (0.23 * t).sin(), h.y * mix(0.78, 0.44, free) + 9. * (0.9 * t).sin());
        self.halo(at - v(0., 150. * s), v(620., 420.) * s, a(fire, 0.4));
        self.local(at, s).rider(peak);
    }

    fn rider(&mut self, peak: f32) {
        let t = self.t;
        let (black, dark, steel, light) = (ink(0x090B14), ink(0x232C46), ink(0x7F9AC6), ink(0xE6F1FF));
        let (hot, gold) = (ink(0xFF7A22), ink(0xFFC46A));
        let turn = 3.1 * t;
        // The flame behind him.
        for i in 0..14 {
            let f = (1.3 * t + i as f32 / 14.).fract();
            let p = v(-236. - 300. * f, 6. - 26. * f + 13. * (9. * f + 5. * t).sin());
            self.halo(p, v(66., 25.) * (1.2 - 0.6 * f), a(blend(gold, ink(0xE2300E), f), 0.6 * (1. - f)));
        }
        self.halo(v(20., 90.), v(430., 120.), a(hot, 0.3));
        self.wing(v(58., -262.), 0.16 + 0.05 * (0.8 * t).sin(), 330., [blend(black, dark, 0.55), blend(dark, steel, 0.4)]);
        // The blade behind, the tail and the pipes.
        self.blade(v(-200., 8.), 102., turn);
        self.cast("M -236 -92 C -300 -112 -352 -156 -374 -226 C -382 -250 -398 -262 -424 -264 C -400 -240 -398 -212 -382 -182 C -352 -124 -300 -80 -232 -54", [-260., -60.], [steel, dark]);
        self.cast("M -418 -258 L -462 -304 L -440 -262 L -476 -236 L -428 -244", [-304., -236.], [light, steel]);
        for i in 0..7 {
            let f = i as f32 / 6.;
            let p = v(mix(-258., -376., f), mix(-110., -212., f.powf(1.3)));
            self.shape([p + v(12., 4.), p + v(-16., -26. + 8. * f), p + v(-10., 8.)], steel);
        }
        self.bar([v(-104., -34.), v(-160., -12.), v(-202., 8.)], 22., [dark, light]);
        for (y, w) in [(0., 17.), (21., 15.)] {
            self.bar([v(76., -46. + y), v(28., -12. + y), v(-96., -4. + y), v(-236., 10. + y)], w, [black, gold]);
        }
        // The dragon it is built as.
        self.cast("M -262 -78 C -236 -140 -150 -140 -96 -112 C -40 -88 40 -84 96 -116 C 138 -140 160 -180 214 -200 C 246 -212 284 -206 306 -184 L 296 -144 C 262 -158 236 -150 214 -120 C 190 -84 168 -40 118 -22 C 40 2 -80 -2 -140 -16 C -200 -28 -250 -40 -262 -78", [-200., -10.], [steel, black]);
        self.cast("M -232 -86 C -200 -124 -140 -120 -96 -98 C -40 -72 44 -68 104 -102 C 146 -126 170 -164 218 -182 C 180 -150 164 -108 118 -84 C 60 -56 -30 -54 -92 -72 C -150 -90 -200 -88 -232 -86", [-180., -60.], [light, steel]);
        for (x, y, r) in [(-52., -34., 30.), (18., -36., 27.), (80., -44., 24.)] {
            self.dot(v(x, y), r, black);
            self.rim(v(x, y), Vec2::splat(r - 4.), 4., steel);
            self.rim(v(x, y), Vec2::splat(r - 13.), 2.5, a(hot, 0.9));
            self.gleam(v(x - 0.4 * r, y - 0.5 * r), 5., light);
        }
        for i in 0..8 {
            let f = i as f32 / 7.;
            let p = v(mix(96., 252., f), -112. - 94. * smooth(f) - 6. * (PI * f).sin());
            self.shape([p + v(-12., 8.), p + v(-14., -26.), p + v(12., 2.)], blend(steel, light, f));
        }
        // Its fork and the blade before it.
        self.blade(v(220., 18.), 88., turn * 1.15);
        self.bar([v(196., -128.), v(210., -50.), v(220., 18.)], 17., [dark, light]);
        // Its head, breathing fire when the song is at its height.
        let gape = 0.1 + 0.16 * peak * (0.6 + 0.4 * (2.1 * t).sin());
        for i in 0..12 {
            let f = (0.9 * t + i as f32 / 12.).fract();
            let p = v(440. + 210. * f, -158. + 34. * f + 9. * (7. * f + 4. * t).sin());
            self.halo(p, v(58., 26.) * (0.35 + f), a(blend(gold, ink(0xE2300E), f), 0.75 * peak * (1. - f)));
        }
        self.part("M 0 0 C 34 10 74 10 108 22 L 134 30 L 114 42 C 74 42 30 36 0 24", v(286., -174.), gape, Vec2::splat(1.), [0., 40.], [steel, black]);
        for i in 0..5 {
            let p = v(286., -174.) + Rot2::from_angle(gape) * v(60. + 13. * i as f32, 11. + 2.4 * i as f32);
            self.shape([p + v(-5., 3.), p + v(1., -13.), p + v(6., 4.)], light);
        }
        self.cast("M 300 -236 C 276 -270 236 -290 184 -286 C 226 -270 252 -248 268 -212", [-290., -212.], [light, dark]);
        self.cast("M 320 -244 C 308 -280 280 -306 236 -314 C 266 -290 284 -264 290 -230", [-314., -230.], [light, steel]);
        self.cast("M 264 -204 C 284 -246 336 -256 374 -234 C 398 -220 434 -214 456 -198 L 448 -180 C 420 -186 392 -180 364 -178 L 300 -164 C 276 -166 258 -182 264 -204", [-250., -164.], [light, dark]);
        self.cast("M 296 -224 C 326 -242 356 -238 380 -224 L 368 -214 C 342 -222 320 -220 296 -224", [-240., -214.], [WHITE, steel]);
        for i in 0..6 {
            let x = 376. + 12.6 * i as f32;
            self.shape([v(x - 5., -183. - 1.6 * i as f32), v(x + 1., -165. - i as f32), v(x + 6., -184. - 1.6 * i as f32)], light);
        }
        self.halo(v(346., -209.), v(40., 24.), a(hot, 0.85));
        self.shape([v(332., -217.), v(364., -209.), v(342., -202.)], ink(0xFFF0B8));
        self.dot(v(434., -200.), 3.4, black);
        // He leans into the wind: leg, boot, trunk and arm.
        self.cast("M -90 -132 C -50 -152 14 -138 56 -100 L 62 -70 C 26 -80 -34 -84 -82 -92", [-150., -76.], [light, dark]);
        self.cast("M 36 -104 L 68 -88 C 64 -50 46 -14 18 14 L -16 6 C 8 -24 28 -58 36 -104", [-104., 14.], [steel, black]);
        self.cast("M 34 -108 C 52 -116 72 -104 72 -84 C 62 -76 44 -82 34 -92", [-116., -78.], [light, steel]);
        self.cast("M -20 2 L 22 8 L 58 16 L 58 28 L -24 26", [0., 28.], [steel, black]);
        self.cast("M -96 -112 C -106 -168 -74 -236 -12 -272 C 18 -288 62 -290 88 -270 C 100 -248 88 -222 64 -204 C 28 -176 -10 -148 -36 -106", [-286., -110.], [steel, black]);
        self.cast("M -66 -140 C -66 -186 -36 -230 14 -256 C 40 -266 62 -264 74 -252 C 40 -238 0 -206 -26 -160", [-262., -150.], [light, dark]);
        for i in 0..4 {
            let f = i as f32 / 3.;
            self.line([v(mix(-78., -8., f), mix(-150., -224., f)), v(mix(-44., 34., f), mix(-138., -204., f))], 3., a(black, 0.7));
        }
        self.wing(v(34., -262.), 0.06 * (0.8 * t).sin(), 392., [dark, light]);
        self.cast("M 40 -250 C 70 -262 98 -248 108 -230 L 142 -208 L 128 -190 C 96 -200 62 -214 44 -228", [-262., -190.], [light, dark]);
        self.cast("M 122 -210 C 140 -222 176 -238 206 -240 L 212 -222 C 184 -212 156 -198 136 -190", [-240., -190.], [light, steel]);
        self.dot(v(210., -232.), 15., steel);
        self.line([v(196., -262.), v(214., -230.), v(226., -196.)], 9., dark);
        self.cast("M 8 -250 C 10 -290 48 -304 78 -286 C 96 -272 92 -246 74 -232 C 48 -226 22 -232 8 -250", [-300., -230.], [light, dark]);
        for (x, y, turn) in [(24., -284., -0.5), (50., -296., 0.), (76., -286., 0.6)] {
            let d = Vec2::angled(turn - 0.5 * PI);
            self.shape([v(x, y) - d.rot90() * 8., v(x, y) + d * 30., v(x, y) + d.rot90() * 8.], light);
        }
        // The helmet, its crest and the light behind its visor.
        for i in 0..5 {
            let f = i as f32 / 4.;
            self.part(FEATHER, v(92. - 8. * f, -348. + 13. * f), PI + 0.36 - 0.3 * f, v(1.05 - 0.14 * f, 0.9), [-10., 8.], [light, dark]);
        }
        self.cast("M 66 -294 C 56 -338 82 -368 120 -366 C 152 -364 166 -338 160 -314 L 146 -292 L 112 -280 C 92 -280 74 -282 66 -294", [-366., -284.], [light, dark]);
        self.cast("M 86 -352 C 104 -364 134 -360 148 -342 C 128 -350 106 -348 90 -332", [-362., -332.], [WHITE, light]);
        self.halo(v(144., -322.), v(44., 20.), a(hot, 0.8));
        self.shape([v(118., -334.), v(162., -324.), v(156., -313.), v(122., -318.)], ink(0xFFEBB0));
        for i in 0..3 {
            let x = 124. + 11. * i as f32;
            self.line([v(x, -304.), v(x + 3., -290.)], 3., black);
        }
        // (The fires below light every lower edge.)
        for edge in [[v(-240., -44.), v(-140., -13.), v(-40., -2.), v(118., -20.)], [v(-22., 27.), v(10., 28.), v(40., 29.), v(58., 28.)], [v(-90., -108.), v(-62., -108.), v(-36., -104.), v(-12., -134.)]] {
            self.line(edge, 2.6, a(hot, 0.85));
        }
        self.sparks(v(-160., 106.), v(-360., 10.), 16, 71);
        self.sparks(v(250., 100.), v(-300., 24.), 12, 81);
    }

    /// "Nightrider": right behind a motorcycle on a winding road at night. It leans into every
    /// bend, a city far ahead.
    pub(super) fn night_ride(&mut self, h: Vec2) {
        let (t, free) = (self.t, self.cues.free);
        let (night, blue, violet, moon) = (ink(0x02040C), ink(0x14245C), ink(0x6A2466), ink(0xDCE8FF));
        let far = 0.2 * h.y;
        // (How sharp the bend ahead is, and which way he has come round.)
        let bend = 0.75 * (0.21 * t).sin() + 0.35 * (0.47 * t + 1.).sin();
        let heading = 0.75 / 0.21 * (0.21 * t).cos() + 0.35 / 0.47 * (0.47 * t + 1.).cos();
        self.wash(v(0., 0.5 * (far - h.y) - 0.18 * h.y), v(2. * h.x, h.y + far - 0.36 * h.y), night, blue);
        self.wash(v(0., far - 0.18 * h.y), v(2. * h.x, 0.36 * h.y), blue, violet);
        self.stars(v(h.x, 0.98 * h.y), 150, 0.);
        let disc = v(0.42 * h.x + 26. * heading, -0.62 * h.y);
        let r = 0.2 * h.min_elem();
        self.halo(disc, Vec2::splat(3.1 * r), a(ink(0x7FA6FF), 0.4));
        self.dot(disc, r, moon);
        for i in 0..14 {
            let p = disc + Vec2::angled(TAU * rnd(i, 2)) * (r * 0.8 * rnd(i, 8).sqrt());
            self.dot(p, r * (0.05 + 0.13 * rnd(i, 39)), a(ink(0x9DB4E0), 0.4));
        }
        self.halo(v(0., far), v(1.2 * h.x, 0.2 * h.y), a(ink(0xFF4F8E), 0.5));
        // The city: towers full of small lights.
        let n = (2. * h.x / 46.).ceil() as usize + 6;
        let span = n as f32 * 46.;
        for i in 0..n {
            let x = (i as f32 * 46. + 24. * heading).rem_euclid(span) - 0.5 * span;
            let middle = 1. - 0.6 * (x / h.x).abs().min(1.);
            let tall = (24. + 118. * rnd(i, 5).powi(2)) * middle * h.y / 500.;
            let w = 30. + 24. * rnd(i, 6);
            self.rect(v(x, far - 0.5 * tall), v(w, tall), blend(night, violet, 0.16));
            for k in 0..(tall / 9.) as usize * 3 {
                if rnd(i * 31 + k, 9) < 0.42 {
                    let p = v(x + w * (0.24 * (k % 3) as f32 - 0.24), far - 6. - 9. * (k / 3) as f32);
                    self.rect(p, v(4., 3.4), a(if rnd(i + k, 4) < 0.7 { ink(0xFFD48A) } else { ink(0x9AD8FF) }, 0.85));
                }
            }
        }
        // The road runs from the horizon to his wheel.
        let wide = (0.86 * h.x).min(1.05 * h.y);
        let road = |p: f32| (0.6 * h.x * bend * (1. - p).powf(2.3), mix(5., wide, p.powf(1.3)), mix(far, h.y, p));
        let (mid, u) = (self.mid, self.u);
        self.wash(v(0., 0.5 * (far + h.y)), v(2. * h.x, h.y - far), ink(0x0A0D20), night);
        self.out.net(17, 26, &|x, y| {
            let (c, w, down) = road(y);
            let side = 2. * x - 1.;
            let lit = (-(side / 0.42).powi(2)).exp() * smooth(y / 0.12) * (1. - smooth((y - 0.1) / 0.62));
            (mid + v(c + side * w, down) * u, blend(blend(ink(0x141830), ink(0x080A14), y), ink(0xE8F0FF), 0.62 * lit))
        });
        let run = 0.62 * t;
        for side in [-0.94, 0.94] {
            let line: [Pos2; 40] = std::array::from_fn(|i| { let (c, w, y) = road((i as f32 / 39.).powf(1.5)); mid + v(c + side * w, y) * u });
            self.out.stroke(&line, false, 5. * u, a(moon, 0.62));
        }
        for i in 0..11 {
            let f = (i as f32 / 11. + run / 11. * 4.).fract();
            let ends = [f, f + 0.035].map(|f| road(f.powf(2.5).min(1.)));
            let [near, on] = ends.map(|(c, w, y)| (v(c - 0.011 * w, y), v(c + 0.011 * w, y)));
            self.shape([near.0, near.1, on.1, on.0], a(ink(0xFFF3C4), 0.9 * smooth(f * 5.)));
        }
        for i in 0..18 {
            let f = ((i / 2) as f32 / 9. + run / 11. * 4.).fract();
            let (c, w, y) = road(f.powf(2.5));
            let side = if i % 2 == 0 { -1.12 } else { 1.12 };
            let (foot, tall) = (v(c + side * w, y), 0.19 * w);
            self.line([foot, foot - v(0., tall)], 0.012 * w + 0.8, a(ink(0x8A94B8), 0.9));
            let eye = foot - v(0., 0.84 * tall);
            self.halo(eye, Vec2::splat(0.1 * w), a(ink(0xFFA63C), 0.7 * smooth(f * 4.)));
            self.oval(eye, v(0.012, 0.026) * w, ink(0xFFD08A));
        }
        let s = (h.y / 500.).min(h.x / 420.) * mix(0.68, 0.98, free);
        let lean = 0.3 * bend;
        let at = v(-0.05 * h.x * bend, 0.95 * h.y);
        self.halo(at, v(190., 26.) * s, a(BLACK, 0.8));
        self.halo(at + v(0., 26. * s), v(70., 150.) * s, a(ink(0xFF1E3C), 0.5));
        self.local(at, s).back(lean);
    }

    /// A motorcycle and its rider from behind, leaning about where the wheel stands.
    fn back(&mut self, lean: f32) {
        let t = self.t;
        let (black, dark, steel, light) = (ink(0x05060C), ink(0x1C2236), ink(0x6E7FA8), ink(0xDDE9FF));
        let red = ink(0xFF2440);
        let one = Vec2::splat(1.);
        let put = |art: &mut Self, path: &'static str, heights: [f32; 2], colours: [Color32; 2], both: bool| {
            art.part(path, Vec2::ZERO, lean, one, heights, colours);
            if both {
                art.part(path, Vec2::ZERO, lean, v(-1., 1.), heights, colours);
            }
        };
        let turn = Rot2::from_angle(lean);
        let on = |x: f32, y: f32| turn * v(x, y);
        // (What the lamp ahead throws back outlines him.)
        self.halo(on(0., -250.), v(250., 330.), a(ink(0xBFD8FF), 0.34));
        put(self, "M 0 -124 C 24 -124 33 -108 33 -86 L 33 -18 C 33 4 20 11 0 11 W", [-124., 11.], [dark, black], false);
        for i in 0..7 {
            let y = -112. + (i as f32 * 17. + 60. * t).rem_euclid(119.);
            self.line([on(-26., y - 7.), on(0., y), on(26., y - 7.)], 3.4, a(black, 0.95));
        }
        put(self, "M 58 -214 C 100 -200 122 -156 116 -104 L 134 -52 L 104 -38 L 86 -96 C 82 -134 64 -160 44 -168", [-214., -40.], [dark, black], true);
        put(self, "M 26 -186 L 88 -170 L 98 -104 L 66 -70 L 30 -78", [-186., -70.], [steel, black], true);
        for side in [-1., 1.] {
            for (x, y, r) in [(66., -72., 17.), (92., -88., 14.)] {
                let p = on(side * x, y);
                let glow = 0.55 + 0.25 * (17. * t + x).sin() * (7. * t).cos();
                self.halo(p, Vec2::splat(2.6 * r), a(ink(0x4F8CFF), 0.5 * glow));
                self.dot(p, r, steel);
                self.dot(p, 0.74 * r, black);
                self.dot(p, 0.5 * r, a(ink(0xFF9A4A), glow));
            }
        }
        put(self, "M 0 -196 C 34 -196 52 -176 54 -146 L 48 -104 L 32 -92 L 0 -90 W", [-196., -90.], [steel, dark], false);
        put(self, "M 0 -114 L 27 -114 L 27 -86 L 0 -86 W", [-114., -86.], [light, steel], false);
        self.halo(on(0., -148.), v(190., 84.), a(red, 0.8));
        put(self, "M 0 -166 C 28 -166 42 -158 42 -147 C 42 -136 28 -129 0 -129 W", [-166., -129.], [ink(0xFF8A8A), red], false);
        put(self, "M 0 -156 C 14 -156 22 -152 22 -147 C 22 -142 14 -139 0 -139 W", [-156., -139.], [WHITE, ink(0xFFD0C8)], false);
        // Bars, mirrors, arms, back and helmet.
        for side in [-1., 1.] {
            self.line([on(side * 40., -296.), on(side * 128., -304.), on(side * 184., -284.)], 9., steel);
            self.line([on(side * 150., -300.), on(side * 172., -356.)], 5., steel);
            self.oval(on(side * 178., -368.), v(27., 16.), light);
            self.oval(on(side * 178., -368.), v(22., 12.), ink(0x26376E));
        }
        put(self, "M 78 -424 C 118 -412 152 -360 170 -312 L 190 -290 L 166 -268 C 134 -294 100 -330 76 -372", [-424., -270.], [dark, black], true);
        put(self, "M 0 -270 C 44 -270 70 -236 76 -200 C 78 -178 54 -166 0 -164 W", [-270., -164.], [ink(0x232C4C), black], false);
        put(self, "M 0 -446 C 44 -446 88 -434 100 -404 C 108 -362 88 -302 70 -252 C 50 -238 22 -234 0 -234 W", [-446., -234.], [ink(0x28304C), black], false);
        for side in [-1., 1.] {
            self.line([on(side * 40., -444.), on(side * 92., -424.), on(side * 104., -396.), on(side * 96., -340.), on(side * 74., -262.)], 3.4, a(light, 0.85));
            self.line([on(side * 116., -404.), on(side * 152., -352.), on(side * 176., -304.)], 3., a(light, 0.8));
        }
        // (The patch on his back: a wheel with wings, under a moon.)
        self.rim(on(0., -348.), Vec2::splat(25.), 4., light);
        self.rim(on(0., -348.), Vec2::splat(9.), 3., light);
        for i in 0..8 {
            let d = Vec2::angled(TAU * i as f32 / 8. + lean);
            self.line([on(0., -348.) + d * 9., on(0., -348.) + d * 24.], 2., steel);
        }
        put(self, "M 30 -352 C 46 -372 62 -376 80 -374 C 74 -366 70 -362 62 -360 C 66 -354 62 -350 54 -350 C 56 -344 48 -340 34 -342", [-376., -340.], [light, steel], true);
        put(self, "M 0 -428 C 14 -424 20 -408 14 -396 C 10 -390 4 -388 0 -388 C 10 -398 10 -416 0 -428", [-428., -388.], [WHITE, steel], false);
        put(self, "M 0 -532 C 44 -532 62 -498 58 -462 C 54 -434 36 -424 0 -424 W", [-532., -424.], [ink(0x4A5A8C), black], false);
        put(self, "M 0 -532 C 10 -532 13 -500 13 -462 L 12 -426 L 0 -424 W", [-532., -424.], [ink(0xFF5A6E), ink(0x5A0A1C)], false);
        self.line([on(24., -522.), on(44., -500.), on(50., -472.)], 5., a(WHITE, 0.75));
        self.line([on(-30., -520.), on(-50., -496.), on(-54., -462.), on(-44., -436.)], 3., a(light, 0.8));
    }

    /// "Hell Bent for Leather": three of them come down a road between two walls of fire.
    pub(super) fn fire_road(&mut self, h: Vec2) {
        let (t, free) = (self.t, self.cues.free);
        let far = 0.1 * h.y;
        let (night, red, orange) = (ink(0x070309), ink(0x5A0F12), ink(0xF2641C));
        self.wash(v(0., 0.5 * (far - h.y) - 0.2 * h.y), v(2. * h.x, h.y + far - 0.4 * h.y), night, ink(0x26070D));
        self.wash(v(0., far - 0.2 * h.y), v(2. * h.x, 0.4 * h.y), ink(0x26070D), red);
        self.stars(v(h.x, 0.6 * h.y), 60, 0.);
        self.halo(v(0., far), v(0.95 * h.x, 0.34 * h.y), a(orange, 0.75));
        self.hills(h, far + 22., 0.06 * h.y, 0., ink(0x12060A));
        self.wash(v(0., 0.5 * (far + h.y) + 6.), v(2. * h.x, h.y - far), ink(0x1C0A0C), ink(0x050306));
        // The road, wet with the light of the fires.
        let wide = (0.62 * h.x).max(0.44 * h.y);
        let road = |p: f32| (mix(6., wide, p.powf(1.35)), mix(far + 12., h.y, p));
        let (mid, u) = (self.mid, self.u);
        self.out.net(17, 18, &|x, y| {
            let ((w, down), side) = (road(y), 2. * x - 1.);
            let shine = 0.5 * side.abs().powi(3) * (1. - 0.6 * y) + 0.5 * (-(side / 0.3).powi(2)).exp() * (1. - y).powi(2);
            (mid + v(side * w, down) * u, blend(blend(ink(0x1A1216), ink(0x0A080C), y), orange, 0.8 * shine))
        });
        // (They ride towards us, so the road runs away from us under their wheels.)
        for i in 0..10 {
            let f = (i as f32 / 10. - 0.24 * t).rem_euclid(1.);
            let ends = [f, (f + 0.04).min(1.)].map(|f| road(f.powf(2.4)));
            let [near, on] = ends.map(|(w, y)| (v(-0.014 * w, y), v(0.014 * w, y)));
            self.shape([near.0, near.1, on.1, on.0], a(ink(0xFFE2B0), 0.75 * smooth(f * 5.)));
        }
        let gone = (0.96 * t).ceil();
        for i in 0..16 {
            // (From far to near: the last are drawn over the others, and come in from beside the screen.)
            let f = 0.15 * ((i / 2) as f32 + gone - 0.96 * t);
            let (w, y) = road(f.powf(2.1));
            let foot = v(w * if i % 2 == 0 { -1.12 } else { 1.12 }, y);
            let tall = (0.42 * w + 12.) * smooth(6. * f);
            self.halo(foot - v(0., 0.3 * tall), v(0.8, 0.7) * tall, a(orange, 0.35));
            self.flame(foot, 0.17 * tall, tall, (i + 2 * gone.max(0.) as usize) % 64);
        }
        let s = (h.y / 500.).min(h.x / 520.);
        let near = mix(0.56, 0.96, free);
        for (k, x) in [(1, -1.), (2, 1.), (0, 0.)] {
            let lean = 0.05 * (0.9 * t + 2.1 * k as f32).sin();
            let (size, y) = if k == 0 { (near, 0.97) } else { (0.62 * near, mix(0.76, 0.62, free)) };
            let at = v((x * 0.36 + 0.02 * (0.7 * t + k as f32).sin()) * h.x.min(1.15 * h.y), y * h.y);
            self.local(at, s * size).front(lean, k);
        }
        self.embers(v(0., h.y), v(h.x, 1.7 * h.y), 46);
        self.belt(h, -1.);
        self.belt(h, 1.);
    }

    /// Black leather with two rows of steel studs along the edge of the screen. A light runs over it.
    fn belt(&mut self, h: Vec2, side: f32) {
        let high = 0.11 * h.y;
        let y = side * (h.y - 0.5 * high);
        self.wash(v(0., y), v(2. * h.x, high), ink(0x2C2329), ink(0x0B080B));
        self.rect(v(0., y - side * 0.5 * high), v(2. * h.x, 2.5), ink(0x030203));
        let n = (2. * h.x / (0.62 * high)).round() as usize;
        let step = 2. * h.x / n as f32;
        for i in 0..n {
            let x = (i as f32 + 0.5) * step - h.x;
            let glint = (-((x / h.x - 1.5 + 3. * (0.11 * self.t + 0.25 * side).rem_euclid(1.)) / 0.16).powi(2)).exp();
            let (r, c) = (0.3 * high, v(x, y));
            for (k, tone) in [0.95, 0.42, 0.2, 0.6].into_iter().enumerate() {
                let q = |k: usize| c + Vec2::angled(0.25 * TAU * k as f32 - 0.75 * PI) * r;
                self.shape([q(k), q(k + 1), c], blend(ink(0x241E26), ink(0xF2F4FF), (tone * (0.62 + 0.5 * glint)).min(1.)));
            }
        }
    }

    /// A motorcycle and its rider from the front.
    fn front(&mut self, lean: f32, who: usize) {
        let t = self.t;
        let (black, dark, steel, light) = (ink(0x070508), ink(0x2A2229), ink(0x8B8C9C), ink(0xF4F2F4));
        let (skin, amber) = (ink(0xD9A078), ink(0xFFB25A));
        let turn = Rot2::from_angle(lean);
        let on = |x: f32, y: f32| turn * v(x, y);
        let put = |art: &mut Self, path: &'static str, heights: [f32; 2], colours: [Color32; 2], both: bool| {
            art.part(path, Vec2::ZERO, lean, Vec2::splat(1.), heights, colours);
            if both {
                art.part(path, Vec2::ZERO, lean, v(-1., 1.), heights, colours);
            }
        };
        self.halo(v(0., 2.), v(210., 26.), a(BLACK, 0.85));
        self.halo(on(0., -300.), v(230., 330.), a(ink(0xFF6A1A), 0.4));
        // Legs, engine and pipes.
        put(self, "M 38 -330 C 84 -340 128 -300 140 -252 C 146 -222 140 -190 132 -160 L 98 -164 C 104 -200 98 -226 82 -244 C 66 -262 44 -274 30 -280", [-335., -160.], [dark, black], true);
        put(self, "M 96 -168 L 136 -166 L 140 -86 L 146 -66 L 96 -62 L 94 -100", [-168., -62.], [ink(0x3A3036), black], true);
        put(self, "M 26 -214 L 74 -206 L 88 -150 L 82 -76 L 40 -54 L 22 -60", [-214., -54.], [steel, black], true);
        for side in [-1., 1.] {
            for i in 0..5 {
                let y = -190. + 17. * i as f32;
                self.line([on(side * 30., y), on(side * (76. + 1.4 * i as f32), y + 4.)], 4.6, if i % 2 == 0 { light } else { dark });
            }
            self.bar([on(side * 46., -66.), on(side * 88., -54.), on(side * 112., -40.)], 17., [dark, light]);
            self.dot(on(side * 112., -40.), 9., black);
        }
        // Torso, arms and head.
        put(self, "M 0 -520 C 34 -522 70 -514 100 -496 C 122 -478 112 -420 92 -372 L 72 -318 L 0 -312 W", [-522., -312.], [ink(0x40343C), black], false);
        put(self, "M 0 -506 L 26 -508 L 14 -330 L 0 -326 W", [-508., -326.], [ink(0xB9B2B8), ink(0x4A4248)], false);
        put(self, "M 24 -512 L 62 -506 L 74 -454 L 46 -440 L 56 -424 L 16 -336 L 12 -420", [-512., -336.], [ink(0x584850), dark], true);
        put(self, "M 92 -502 C 122 -494 148 -452 170 -404 C 184 -376 186 -352 182 -330 L 150 -330 C 148 -360 128 -394 104 -420", [-502., -330.], [ink(0x4A3C44), black], true);
        for side in [-1., 1.] {
            for i in 0..6 {
                self.dot(on(side * (70. + 5.6 * i as f32), -500. + 3.4 * i as f32), 3.6, light);
                self.dot(on(side * (30. + 5. * i as f32), -452. - 9. * i as f32), 2.7, steel);
            }
            self.line([on(side * 104., -480.), on(side * 140., -430.), on(side * 168., -374.)], 3., a(amber, 0.85));
            self.line([on(side * 146., -346.), on(side * 188., -346.)], 13., black);
            for i in 0..3 {
                self.dot(on(side * (154. + 13. * i as f32), -346.), 3.6, light);
            }
        }
        self.rect(on(0., -324.), v(132., 17.), black);
        self.rect(on(0., -324.), v(26., 20.), light);
        self.rect(on(0., -324.), v(15., 10.), dark);
        put(self, "M 0 -606 C 26 -606 36 -588 35 -566 C 34 -540 18 -520 0 -520 W", [-606., -520.], [skin, ink(0x7A4630)], false);
        match who {
            0 => {
                // (A peaked cap with a chain over the peak.)
                put(self, "M 0 -650 C 40 -654 66 -640 66 -622 C 62 -606 46 -600 40 -594 L 0 -594 W", [-650., -594.], [ink(0x54454D), black], false);
                put(self, "M 0 -600 L 40 -598 C 44 -588 34 -578 20 -580 L 0 -582 W", [-600., -578.], [ink(0x1A1418), black], false);
                self.line([on(-39., -598.), on(-18., -592.), on(18., -592.), on(39., -598.)], 4., light);
                self.dot(on(0., -622.), 9., steel);
                self.gleam(on(-2., -625.), 5., WHITE);
            }
            _ => {
                put(self, "M 0 -626 C 34 -626 46 -604 44 -574 C 46 -556 54 -538 58 -520 L 38 -522 C 34 -560 34 -584 24 -592 L 0 -594 W", [-626., -520.], [if who == 1 { ink(0x5A3A20) } else { ink(0x3A2A24) }, black], false);
                self.line([on(-36., -596.), on(0., -604.), on(36., -596.)], 9., if who == 1 { ink(0xC8261C) } else { ink(0x1C1A22) });
            }
        }
        put(self, "M 0 -580 L 32 -580 C 34 -566 26 -560 16 -560 C 6 -560 4 -568 0 -572 W", [-580., -560.], [ink(0x14101A), black], false);
        self.line([on(8., -576.), on(20., -565.)], 3., a(amber, 0.9));
        self.line([on(-24., -576.), on(-12., -565.)], 3., a(amber, 0.9));
        self.line([on(-9., -538.), on(9., -538.)], 2.6, ink(0x5A2A20));
        // Bars, mirrors, tank.
        self.line([on(-188., -330.), on(-120., -322.), on(-50., -290.), on(50., -290.), on(120., -322.), on(188., -330.)], 10., steel);
        self.line([on(-188., -333.), on(-120., -325.), on(-50., -293.), on(50., -293.), on(120., -325.), on(188., -333.)], 3., light);
        for side in [-1., 1.] {
            self.line([on(side * 146., -330.), on(side * 196., -331.)], 17., black);
            self.line([on(side * 132., -326.), on(side * 158., -384.)], 4., steel);
            self.oval(on(side * 162., -394.), v(24., 14.), steel);
            self.oval(on(side * 162., -394.), v(19., 10.), ink(0xD05A26));
        }
        put(self, "M 0 -330 C 30 -330 52 -312 52 -290 L 40 -262 L 0 -256 W", [-330., -256.], [ink(0xD8281C), ink(0x3A0808)], false);
        // Wheel, fender and fork.
        put(self, "M 0 -164 C 24 -164 33 -146 33 -118 L 33 -34 C 33 -10 20 3 0 3 W", [-164., 3.], [ink(0x2A2428), black], false);
        for i in 0..7 {
            let y = -150. + (i as f32 * 21. + 90. * t).rem_euclid(147.);
            self.line([on(-27., y - 8.), on(0., y), on(27., y - 8.)], 4., black);
        }
        for side in [-1., 1.] {
            self.bar([on(side * 43., -286.), on(side * 43., -180.), on(side * 43., -76.)], 14., [dark, light]);
            self.line([on(side * 39., -282.), on(side * 39., -80.)], 3., light);
        }
        put(self, "M 0 -196 C 30 -194 42 -168 42 -132 L 34 -120 C 30 -146 20 -156 0 -156 W", [-196., -120.], [ink(0xE8443A), ink(0x4A0A0A)], false);
        // Its lamps.
        for (x, y, r) in [(-76., -246., 20.), (76., -246., 20.), (0., -252., 41.)] {
            let p = on(x, y);
            self.halo(p, Vec2::splat(6.6 * r), a(ink(0xFFD9A0), 0.5));
            self.dot(p, 1.16 * r, steel);
            self.rim(p, Vec2::splat(1.1 * r), 0.09 * r, light);
            self.dot(p, 0.96 * r, ink(0xFFE9C4));
            self.dot(p, 0.6 * r, WHITE);
        }
        self.halo(on(0., -252.), v(330., 15.), a(ink(0xFFE9C4), 0.55));
    }

    /// A steel wing from its shoulder: nine blades fanned out behind him.
    fn wing(&mut self, at: Vec2, beat: f32, size: f32, [dark, light]: [Color32; 2]) {
        for i in 0..9 {
            let f = i as f32 / 8.;
            let angle = PI + 0.02 + 0.98 * f + beat * (0.3 + 0.7 * f);
            let long = size * (0.7 + 0.42 * (PI * (0.2 + 0.62 * f)).sin()) / 100.;
            self.part(FEATHER, at + v(-6. * f, 10. - 20. * f), angle, v(long, 2.5 - 0.9 * f), [9., -11.], [light, dark]);
            let tip = Vec2::angled(angle);
            self.line([at + tip * 60., at + tip * 95. * long], 1.6, a(light, 0.8));
        }
    }
}
