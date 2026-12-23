//! Travelling with the engine and the coupé. The road, wheels and connecting
//! rods all use distance travelled. The landscape recedes in slower layers.
use super::*;

impl Art<'_> {
    pub(super) fn train(&mut self, h: Vec2) {
        let t = self.t;
        let (night, red, moon) = (ink(0x0B0711), ink(0xE23718), ink(0xFFAB54));
        self.wash(Vec2::ZERO, h * 2., ink(0x100C26), ink(0xC52D1E));
        self.stars(h, 123, 6.);
        let at = h * v(-0.54 + 0.049 * (t * 0.13).sin(), -0.56);
        let r = h.min_elem() * 0.262;
        self.halo(at, Vec2::splat(2.28 * r), a(red, 0.78));
        self.dot(at, r, moon);
        for i in 0..27 {
            let p = at + Vec2::angled(rnd(i, 2) * TAU) * (r * rnd(i, 8) * 0.85);
            self.dot(p, r * (0.02 + 0.13 * rnd(i, 39)), a(red, 0.16));
        }
        for i in 0..13 {
            let p = v(3. * (rnd(i, 4) - t * 0.018).rem_euclid(1.) - 1.5, -0.25 - rnd(i, 5) * 0.58) * h;
            self.halo(p, v(270., 12. + 33. * rnd(i, 1)), a(ink(0x2B1427), 0.72));
        }
        let rail = 0.836 * h.y;
        let s = (h.y / 566.).min(h.x / 566.);
        let distance = 424. * t;
        self.hills(h, rail, h.y * 0.95, 29. * t, ink(0x50162C));
        self.hills(h, rail, h.y * 0.63, 54. * t, ink(0x261126));
        let trees = 2 * (h.x / (127. * s)).ceil() as usize + 3;
        let span = trees as f32 * 127.;
        for n in 0..trees {
            let x = (n as f32 * 127. - distance * 0.35).rem_euclid(span);
            let p = v((x - span * 0.5) * s, rail);
            let ht = (74. + 190. * rnd(n, 78)) * s;
            for k in 0..4 {
                let top = p - v(0., ht * (1. - 0.18 * k as f32));
                let base = top + v(0., ht * 0.48);
                let wide = v(ht * (0.126 + 0.03 * k as f32), 0.);
                self.shape([top, base - wide, base + wide], a(night, 0.67));
            }
        }
        // Telegraph poles and sagging wire pass behind the smoke.
        let poles = (h.x / 713.).ceil() as i32 + 1;
        for n in -poles..=poles {
            let x = n as f32 * 713. - (t * 124.).rem_euclid(713.);
            let p = v(x, -h.y * 0.61);
            self.line([p, v(x, rail)], 12., a(night, 0.76));
            for y in [22., 66.] {
                self.rect(p + v(0., y), v(136., 10.), night);
                for dx in [-52., 52.] {
                    let end = p + v(dx, y - 10.);
                    self.rect(end, v(9., 18.), night);
                    let sag: Vec<_> = (0..=18).map(|k| {
                        let f = k as f32 / 18.;
                        self.at(end + v(f * 713., 272. * f * (1. - f)))
                    }).collect();
                    self.out.stroke(&sag, false, 1.6 * self.u, a(night, 0.84));
                }
            }
        }
        self.rect(v(0., 0.93 * h.y), v(h.x * 2., 0.18 * h.y), night);
        let ties = (h.x / 63.).ceil() as i32 + 2;
        for n in -ties..=ties {
            let x = n as f32 * 63. - (distance * s).rem_euclid(63.);
            self.line([v(x, rail), v(x - 33., h.y)], 15., ink(0x47202B));
        }
        self.rect(v(0., rail + 8.), v(2. * h.x, 14.), ink(0xB65437));
        self.rect(v(0., rail + 2.), v(2. * h.x, 6.), moon);
        let drift = (0.14 + 0.11 * (t * 0.41).sin()) * h.x;
        let engine = &mut self.local(v(drift, rail), s);
        let (iron, steel) = (ink(0x251D28), ink(0x9E8990));
        for i in 0..((h.x + drift) / (376. * s)).ceil() as usize {
            let x = -554. - 376. * i as f32;
            engine.box_at(v(x, -137.), v(364., 216.), 15., night);
            engine.rect(v(x, -236.), v(375., 15.), steel);
            engine.rect(v(x, -101.), v(358., 10.), red);
            for k in 0..6 {
                let p = v(x - 142. + k as f32 * 56., -176.);
                engine.wash(p, v(38., 66.), red, moon);
                engine.rect(p, v(4., 66.), iron);
                engine.rect(p, v(38., 4.), iron);
            }
            for side in [-1., 1.] { engine.dot(v(x + side * 115., -36.), 35., iron); }
        }
        engine.plume(v(192., -278.), v(-1370., -429.), 162., 5.2, ink(0x9C777E));
        // The cab has a furnace and a brass-edged roof.
        engine.rect(v(-244., -154.), v(176., 223.), night);
        engine.rect(v(-246., -263.), v(218., 14.), red);
        engine.rect(v(-246., -274.), v(218., 5.), moon);
        for x in [-284., -213.] {
            engine.box_at(v(x, -200.), v(54., 82.), 9., moon);
            engine.rect(v(x, -213.), v(54., 4.), iron);
            engine.rect(v(x, -167.), v(54., 16.), red);
        }
        engine.halo(v(-240., -197.), v(112., 83.), a(red, 0.29));
        for x in [-66., 71.] {
            engine.box_at(v(x, -212.), v(66., 74.), 27., iron);
            engine.rect(v(x, -213.), v(76., 7.), red);
        }
        engine.shape([v(164., -181.), v(141., -287.), v(245., -287.), v(220., -181.)], night);
        engine.rect(v(193., -288.), v(116., 17.), iron);
        engine.rect(v(193., -273.), v(108., 6.), moon);
        engine.box_at(v(54., -146.), v(449., 142.), 45., night);
        engine.wash(v(59., -147.), v(418., 121.), ink(0x7C5558), night);
        engine.rect(v(55., -179.), v(419., 6.), steel);
        engine.rect(v(55., -112.), v(419., 10.), red);
        for x in [-128., -32., 66., 166.] {
            engine.rect(v(x, -148.), v(11., 132.), iron);
            engine.rect(v(x - 4., -153.), v(3., 122.), moon);
        }
        engine.rect(v(-16., -80.), v(695., 30.), night);
        engine.rect(v(-16., -90.), v(703., 8.), red);
        engine.oval(v(262., -146.), v(40., 72.), night);
        engine.rim(v(262., -146.), v(36., 65.), 5., steel);
        engine.shape([v(274., -76.), v(314., -76.), v(383., -4.), v(259., -4.)], iron);
        for x in [282., 305., 328., 351.] {
            engine.line([v(272. + (x - 280.) * 0.46, -76.), v(x, -7.)], 5., red);
        }
        let lamp = v(289., -166.);
        engine.shape([lamp, lamp + v(788., -176.), lamp + v(788., 136.)], a(moon, 0.105));
        engine.halo(lamp, v(220., 78.), a(moon, 0.68));
        engine.gleam(lamp, 39., WHITE);
        engine.dot(lamp, 17., WHITE);
        for i in 0..5 {
            let centre = v(-262. + i as f32 * 114., -54.);
            engine.dot(centre, 54., night);
            engine.rim(centre, Vec2::splat(47.), 7., red);
            for k in 0..6 {
                let d = Vec2::angled(distance / 54. + PI * k as f32 / 6.) * 46.;
                engine.line([centre - d, centre + d], 5., steel);
            }
            engine.dot(centre, 12., moon);
        }
        let pin = v(-262., -54.) + Vec2::angled(distance / 54.) * 29.;
        let crank = pin + v(456., 0.);
        let piston = v(crank.x + (79.0_f32.powi(2) - (crank.y + 54.).powi(2)).sqrt(), -54.);
        engine.line([pin, crank, piston], 13., steel);
        engine.box_at(piston, v(33., 21.), 4., moon);
        for i in 0..5 { engine.dot(pin + v(i as f32 * 114., 0.), 6., night); }
    }

    pub(super) fn coupe(&mut self, h: Vec2) {
        let t = self.t;
        let (sun, asphalt, red) = (ink(0xFFB046), ink(0x130920), ink(0xFD1620));
        let road = h.y * 0.76;
        self.wash(Vec2::ZERO, h * 2., ink(0x0A031B), ink(0xD52924));
        let sun_at = v(h.x * 0.62, h.y * 0.235);
        let r = h.min_elem() * 0.51;
        self.halo(sun_at, Vec2::splat(1.83 * r), a(sun, 0.43));
        let mid = self.at(sun_at);
        let u = self.u;
        self.out.net(2, 73, &|x, y| {
            let f = 2. * y - 1.;
            let dx = (1. - f * f).max(0.).sqrt();
            (mid + v((2. * x - 1.) * dx, f) * r * u, blend(ink(0xFFAA4B), red, y))
        });
        // The long light trails of the cover, reflected across the lacquer.
        for i in 0..25 {
            let k = rnd(i, 17);
            let y = h.y * (0.88 * k - 0.77);
            let x = ((rnd(i, 37) - t * (0.09 + 0.026 * k)).rem_euclid(1.) * 4. - 2.) * h.x;
            let p = v(x, y);
            let c = blend(red, sun, rnd(i, 36));
            self.halo(p, v(h.x * 0.93, 3. + 6. * k), a(c, 0.26));
            self.line([p - v(h.x * 0.9, 0.), p], 1.3, a(c, 0.59));
        }
        self.hills(h, road - 74., h.y * 0.61, 43. * t, ink(0x651039));
        self.hills(h, road, h.y * 0.49, 103. * t, ink(0x22082B));
        self.wash(v(0., (h.y + road) * 0.5), v(2. * h.x, h.y - road), ink(0x502643), asphalt);
        let s = (h.x / 561.).min(h.y / 568.);
        let distance = t * 568.;
        let dashes = (h.x / 299.).ceil() as i32 + 2;
        for k in -dashes..=dashes {
            let x = 299. * k as f32 - (distance * s).rem_euclid(299.);
            self.rect(v(x, h.y * 0.957), v(194., 5.), a(sun, 0.77));
        }
        let at = v(0.17 * h.x * (0.42 * t).sin(), 0.884 * h.y);
        let car = &mut self.local(at, s);
        let (crimson, dark, chrome) = (ink(0x8B031C), ink(0x12091A), ink(0xD3DFED));
        car.halo(v(0., -3.), v(562., 82.), a(red, 0.47));
        car.oval(v(-11., -7.), v(458., 26.), a(BLACK, 0.89));
        car.halo(v(22., -14.), v(302., 17.), a(sun, 0.44));
        car.rect(v(-18., -72.), v(798., 59.), dark);
        // Chopped roof, suicide door and the long louvred hood.
        car.path("M -429 -123 Q -423 -196 -277 -216 L -231 -304 Q -219 -322 -137 -323 L -33 -320 Q -15 -319 -8 -306 L 57 -221 L 318 -209 L 381 -182 L 407 -86 L -398 -83", crimson);
        car.path("M -421 -141 Q -393 -197 -273 -208 L -224 -302 Q -196 -318 -47 -311 Q -26 -311 -20 -301 L 42 -213 L 307 -201 L 348 -125 L 160 -78 L -304 -88", red);
        car.path("M -239 -219 L -207 -299 L -150 -299 L -155 -219 M -133 -219 L -130 -299 L -42 -297 L 6 -219 M 19 -221 L -29 -297 L -14 -294 L 48 -219", dark);
        car.path("M -225 -234 L -198 -291 L -168 -292 L -180 -275 M -126 -275 L -124 -291 L -52 -289 L -43 -274 L -99 -281 M -12 -281 L 39 -222 L 27 -223", ink(0x954248));
        car.path("M -106 -291 L -91 -291 L -120 -226 L -130 -225 M -85 -291 L -79 -291 L -108 -226 L -114 -226", a(chrome, 0.29));
        car.line([v(-269., -211.), v(-207., -310.), v(-129., -317.), v(-34., -313.), v(-12., -299.)], 4., ink(0xFF8A65));
        car.line([v(-236., -210.), v(44., -210.), v(307., -196.)], 4., ink(0xFFCE8B));
        car.line([v(-140., -211.), v(-143., -95.), v(25., -93.), v(28., -210.)], 3., crimson);
        car.rect(v(-107., -197.), v(32., 5.), chrome);
        let gleam = (t * 0.35).fract();
        car.gleam(v(-236. + gleam * 543., -210. + 14. * gleam), 15. * (PI * gleam).sin(), WHITE);
        for n in 0..26 {
            let x = 87. + n as f32 * 7.7;
            car.line([v(x, -182.), v(x - 8., -140.)], 4., crimson);
            car.line([v(x + 2., -181.), v(x - 6., -140.)], 1.7, ink(0xFF7B3B));
        }
        // Twin arrow stripes turn back at the front of the door.
        for (dy, c) in [(0., ink(0xFFE444)), (12., ink(0xFF9518))] {
            car.shape([v(-313., -197. + dy), v(65., -176. + dy), v(47., -168. + dy), v(-303., -192. + dy)], c);
            car.shape([v(65., -176. + dy), v(49., -176. + dy), v(-37., -125. + dy), v(-15., -129. + dy)], c);
            car.shape([v(-37., -125. + dy), v(-20., -135. + dy), v(273., -135. + dy), v(277., -132. + dy)], c);
        }
        car.path("M -418 -73 C -424 -260 -193 -271 -148 -138 Q -129 -86 -73 -81 L 102 -81 Q 159 -81 181 -132 C 227 -248 426 -202 428 -62 L 387 -65 C 376 -211 225 -206 191 -76 L 161 -55 L -155 -55 Q -192 -53 -202 -103 C -244 -246 -392 -197 -392 -73", crimson);
        car.path("M -426 -102 C -408 -246 -208 -258 -157 -142 Q -136 -87 -91 -78 L 113 -78 Q 160 -80 182 -135 C 236 -232 396 -212 425 -94 C 367 -199 241 -196 200 -101 Q 179 -61 134 -61 L -129 -61 Q -169 -63 -183 -111 C -227 -232 -386 -205 -426 -102", ink(0xFF3131));
        car.line([v(-184., -79.), v(-139., -59.), v(158., -59.), v(193., -85.)], 6., chrome);
        car.line([v(-167., -82.), v(-135., -67.), v(145., -67.)], 3., WHITE);
        car.rect(v(-424., -121.), v(12., 23.), ink(0xFF8080));
        car.halo(v(-425., -118.), v(168., 23.), a(red, 0.72));
        car.box_at(v(351., -149.), v(66., 112.), 13., chrome);
        car.box_at(v(351., -147.), v(58., 102.), 10., dark);
        for i in 0..9 { car.rect(v(328. + 5.7 * i as f32, -147.), v(1.7, 91.), chrome); }
        car.line([v(370., -78.), v(432., -74.), v(443., -84.)], 10., chrome);
        for (x, r) in [(-297., 99.), (283., 83.)] {
            let wheel = &mut car.local(v(x, -r), r / 100.);
            wheel.dot(Vec2::ZERO, 104., dark);
            wheel.rim(Vec2::ZERO, Vec2::splat(93.), 2.5, ink(0x65566A));
            wheel.dot(Vec2::ZERO, 71., chrome);
            wheel.dot(Vec2::ZERO, 62., ink(0x32304A));
            for i in 0..5 {
                let d = Vec2::angled(distance / r + TAU * i as f32 / 5.);
                let a = d.rot90();
                wheel.shape([d * 14. - a * 16., d * 60. - a * 9., d * 60. + a * 9., d * 14. + a * 16.], chrome);
                wheel.line([d * 22., d * 61.], 5., ink(0x766B83));
            }
            wheel.dot(Vec2::ZERO, 24., WHITE);
            wheel.dot(Vec2::ZERO, 15., crimson);
            wheel.gleam(v(-32., -57.), 15., WHITE);
        }
        let lamp = v(380., -174.);
        car.shape([lamp, lamp + v(867., -64.), lamp + v(867., 190.)], a(sun, 0.18));
        car.halo(lamp, v(276., 48.), a(sun, 0.65));
        car.dot(lamp, 22., ink(0xFFF8DF));
        car.gleam(lamp, 48., WHITE);
    }
}
