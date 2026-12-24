//! An empty chair under a high arc, two copper coils and a mechanical iris.
use super::*;

impl Art<'_> {
    /// A discharge wanders between two fixed terminals. The wide branches
    /// bend slowly, the fine corona travels along them a little faster.
    pub(super) fn arc(&mut self, from: Vec2, to: Vec2, seed: usize, colour: Color32, width: f32, power: f32) {
        let d = to - from;
        let side = d.normalized().rot90();
        let k = self.t * 2.2 + seed as f32 * 2.37;
        let amplitude = d.length().min(965.);
        let mut points = storm::jag(from, to, 48, amplitude * 0.034, seed);
        for (i, p) in points.iter_mut().enumerate() {
            let f = i as f32 / 48.;
            let s = 0.077 * (8. * f - k).sin() + 0.044 * (23. * f + 1.53 * k).sin()
                + 0.021 * (i as f32 * 1.24 - 3.1 * k).cos() + 0.013 * (4.8 * k + rnd(i, 2) * TAU).cos();
            *p += side * (amplitude * s * (PI * f).sin());
        }
        for (i, sign) in [(12, 1.), (21, -1.), (31, 1.)] {
            let p = points[i];
            let end = p + d * 0.16 + side * (amplitude * sign * (0.17 + 0.055 * (k + i as f32).sin()));
            self.tube(&storm::jag(p, end, 13, amplitude * 0.024, seed + i), width * 0.43, colour, power * 0.74);
        }
        self.tube(&points, width, colour, power);
    }

    pub(super) fn chair(&mut self, h: Vec2) {
        let t = self.t;
        let (night, blue, ice) = (ink(0x020721), ink(0x2457FF), ink(0x71D8FF));
        let tall = h.y > 0.74 * h.x;
        let s = if tall { (h.y / 955.).min(1.47) } else { (h.x / 896.).min(1.16) };
        let at = v(if tall { 0. } else { 0.738 * h.x }, h.y * 0.84 - 305. * s);
        let cage = at - v(0., 270. * s);
        self.wash(Vec2::ZERO, h * 2., ink(0x02021C), ink(0x091C60));
        self.halo(at, v(616., 650.) * s, a(blue, 0.76));
        for n in 0..15 {
            let x = -h.x + (n as f32 + 0.3) * h.x / 7.;
            self.rect(v(x, -h.y * 0.1), v(16., h.y * 1.8), a(night, 0.63));
            self.rect(v(x + 9., -h.y * 0.1), v(2., h.y * 1.8), a(ice, 0.13));
        }
        for n in 0..12 {
            let p = h * v(2.8 * (rnd(n, 5) + 0.017 * t).fract() - 1.4, -0.75 - 0.22 * rnd(n, 9));
            self.halo(p, v(315., 168.), a(ink(0x5E50D7), 0.26));
        }
        let floor = h.y * 0.69;
        self.wash(v(0., (h.y + floor) * 0.5), v(h.x * 2., h.y - floor), ink(0x122F8D), night);
        for k in -10..=10 {
            self.line([v(53. * k as f32, floor), v(308. * k as f32, h.y)], 1.8, a(ice, 0.19));
        }
        for n in 0..8 {
            let y = floor + (h.y - floor) * (n as f32 / 8.).powi(2);
            self.line([v(-h.x, y), v(h.x, y)], 1.3, a(ice, 0.22));
        }
        let power = 0.72 + 0.15 * self.cues.peak + 0.1 * (t * 3.3).sin();
        for (i, start) in [v(-0.88, -1.), v(0.39, -1.), v(1., -0.46)].into_iter().enumerate() {
            self.arc(start * h, cage, i + 3, ice, if i == 0 { 3.2 } else { 2. }, power);
        }
        self.arc(v(-h.x, -0.3 * h.y), v(-h.x * 0.72, floor), 9, blue, 2.3, 0.67);
        self.oval(at + v(0., 299.) * s, v(223., 35.) * s, a(night, 0.87));
        // A heavy cable disappears into the overhead rail.
        let cable: Vec<_> = (0..=48).map(|i| {
            let f = i as f32 / 48.;
            self.at(cage + v(63. * (PI * f).sin(), -(h.y + cage.y + 6.) * f))
        }).collect();
        self.out.stroke(&cable, false, 14. * self.u * s, night);
        self.out.stroke(&cable, false, 2. * self.u * s, a(ice, 0.4));
        let seat = &mut self.local(at, s);
        seat.halo(v(6., -110.), v(357., 453.), a(ice, 0.43));
        let (wood, light, leather) = (ink(0x372342), ink(0xA58989), ink(0x130D1C));
        // Back posts, the slats between them and the leather chest strap.
        for x in [-93., 90.] {
            seat.rect(v(x + 35., 35.), v(36., 518.), night);
            seat.wash(v(x + 30., 34.), v(26., 510.), light, wood);
            seat.rect(v(x + 18., 19.), v(4., 484.), ice);
        }
        for i in 0..7 {
            let y = -184. + 38. * i as f32;
            seat.shape([v(-60., y), v(116., y - 10.), v(116., y + 22.), v(-60., y + 32.)], wood);
            seat.line([v(-59., y), v(118., y - 10.)], 4., light);
            seat.line([v(-59., y + 30.), v(118., y + 20.)], 3., night);
        }
        for y in [-173., -91.] {
            seat.line([v(-77., y), v(127., y - 10.)], 24., leather);
            seat.line([v(-77., y - 8.), v(127., y - 18.)], 2., light);
            seat.rect(v(62., y - 6.), v(38., 29.), ice);
            seat.rect(v(62., y - 6.), v(28., 19.), leather);
            for k in 0..5 { seat.dot(v(-60. + 21. * k as f32, y - k as f32), 3., light); }
        }
        // Curved head electrode with a ribbed insulator.
        seat.rect(v(0., -218.), v(20., 94.), leather);
        for k in 0..5 { seat.oval(v(0., -263. + k as f32 * 9.), v(20., 6.), light); }
        seat.path("M -63 -170 Q -60 -228 0 -231 Q 60 -228 63 -170", night);
        seat.path("M -57 -178 Q -50 -220 0 -228 Q -16 -217 -20 -183", ice);
        seat.oval(v(0., -174.), v(66., 10.), ink(0x738BBB));
        seat.oval(v(0., -170.), v(56., 7.), night);
        seat.gleam(v(0., -271.), 32., WHITE);
        for x in [-142., 97.] {
            seat.rect(v(x, 179.), v(39., 255.), night);
            seat.wash(v(x - 5., 179.), v(22., 255.), light, wood);
            seat.line([v(x - 17., 77.), v(x - 17., 306.)], 4., ice);
        }
        seat.shape([v(-160., 76.), v(-60., 35.), v(149., 32.), v(114., 89.)], light);
        for i in 1..6 {
            let f = i as f32 / 6.;
            seat.line([v(-60. + 209. * f, 35. - 3. * f), v(-160. + 274. * f, 76. + 13. * f)], 2.4, wood);
        }
        seat.shape([v(-160., 76.), v(114., 89.), v(114., 120.), v(-160., 106.)], wood);
        seat.line([v(-160., 76.), v(114., 89.)], 5., ice);
        for x in [-142., 97.] {
            seat.rect(v(x, 36.), v(22., 87.), wood);
            seat.shape([v(x - 30., -3.), v(x + 47., -47.), v(x + 86., -47.), v(x + 21., 3.)], light);
            seat.line([v(x - 30., 1.), v(x + 21., 6.), v(x + 86., -43.)], 14., wood);
            seat.line([v(x - 30., -5.), v(x + 21., 0.), v(x + 86., -49.)], 3., ice);
            seat.rim(v(x + 3., -15.), v(23., 28.), 11., leather);
            seat.rim(v(x + 3., -15.), v(23., 28.), 2., light);
            seat.dot(v(x, 90.), 5., ice);
            seat.rect(v(x, 231.), v(49., 34.), leather);
            seat.rect(v(x, 230.), v(20., 18.), light);
        }
        seat.arc(v(-142., -43.), v(-298., 218.), 33, ice, 2., 0.71);
        seat.arc(v(117., -198.), v(214., 172.), 30, ice, 2., 0.58);
    }

    pub(super) fn coils(&mut self, h: Vec2) {
        let (t, peak) = (self.t, self.cues.peak);
        let (amber, orange, steel) = (ink(0xFFCD2D), ink(0xFF5204), ink(0x261B19));
        self.wash(Vec2::ZERO, h * 2., ink(0x120605), ink(0x321202));
        self.halo(Vec2::ZERO, v(h.x, h.y * 1.14), a(orange, 0.21));
        let r = h.min_elem() / 500.;
        let top = -h.y * 0.58;
        let x = h.x * 0.84;
        let copper = ink(0xC35E18);
        for side in [-1., 1.] {
            let tip = v(side * x, top);
            let foot = h.y - 76.;
            self.halo(tip, Vec2::splat(269. * r), a(orange, 0.54));
            self.rect(v(tip.x, (foot + top) * 0.5), v(64. * r, foot - top), steel);
            let n = ((foot - top) / (25. * r)) as usize;
            for i in 3..n {
                let p = tip + v(0., i as f32 * 25. * r);
                let shade = (0.5 + 0.5 * (i as f32 * 0.42 + t * 1.86).cos()).powi(3);
                let c = blend(copper, amber, 0.51 * shade);
                self.oval(p, v(59., 16.) * r, ink(0x4A240A));
                self.oval(p - v(0., 6. * r), v(60., 12.) * r, c);
                self.oval(p - v(side * 13., 7.) * r, v(16., 9.) * r, a(WHITE, 0.49));
                self.oval(p - v(0., 13. * r), v(34., 8.) * r, steel);
            }
            let coil = &mut self.local(tip, r);
            for y in [28., 2., -21.] {
                coil.oval(v(0., y), v(99., 34.), ink(0x733111));
                coil.oval(v(0., y - 7.), v(94., 32.), ink(0xF9A432));
                coil.oval(v(0., y - 11.), v(76., 24.), steel);
            }
            coil.oval(v(0., -32.), v(57., 20.), amber);
            coil.oval(v(0., -38.), v(39., 14.), WHITE);
            coil.gleam(v(0., -41.), 42., WHITE);
        }
        let l = v(-x, top - 41. * r);
        let b = v(x, l.y);
        let crest = v(0.19 * r * 500., l.y - 21.);
        let heat = 0.8 + 0.13 * peak + 0.07 * (t * 3.5).sin();
        self.arc(l, crest, 18, amber, 4., heat);
        self.arc(crest, b, 26, amber, 4., heat);
        self.arc(l, b, 45, orange, 2., 0.62);
        self.arc(v(-x, 0.63 * h.y), v(x, 0.63 * h.y), 61, amber, 2.1, 0.67);
        let bolt = &mut self.local(Vec2::ZERO, (h.y / 555.).min(h.x / 520.));
        bolt.halo(Vec2::ZERO, v(352., 490.), a(orange, 0.22));
        let path = [v(57., -367.), v(211., -367.), v(13., -49.), v(162., -49.), v(-161., 372.), v(-60., 54.), v(-193., 54.), v(57., -367.)];
        bolt.path("M 57 -367 L 211 -367 L 13 -49 L 162 -49 L -161 372 L -60 54 L -193 54", a(orange, 0.61));
        bolt.tube(&path, 4.3, amber, 0.75);
        bolt.halo(Vec2::ZERO, v(450., 255.), a(ink(0x1C0902), 0.93));
        bolt.gleam(v(58., -366.), 28., WHITE);
        // Industrial enamel warning stripes at the two edges.
        for side in [-1., 1.] {
            let at = v(0., side * (h.y - 36.));
            self.rect(at, v(h.x * 2., 68.), steel);
            let count = (h.x / 97.).ceil() as i32;
            for k in -count - 1..=count + 1 {
                let p = at + v(97. * k as f32, 0.);
                self.shape([p + v(-31., 22.), p + v(-4., -22.), p + v(45., -22.), p + v(18., 22.)], a(amber, 0.59));
            }
            self.rect(at - v(0., side * 29.), v(h.x * 2., 2.), ink(0xFFA100));
        }
    }

    pub(super) fn eye(&mut self, h: Vec2) {
        let t = self.t;
        let (steel, cyan, dark, red) = (ink(0x485F70), ink(0x43D9F9), ink(0x050910), ink(0xFF2010));
        let tall = h.y >= h.x * 0.79;
        let at = if tall { v(0., -0.61 * h.y) } else { v(-0.724 * h.x, 0.) };
        let scale = (if tall { h.y / 892. } else { h.x / 1120. }).min(1.42);
        self.wash(Vec2::ZERO, h * 2., ink(0x061627), ink(0x020409));
        self.halo(at, Vec2::splat(626. * scale), a(ink(0x2071AF), 0.69));
        // Armoured plates overlap in the direction of the lens.
        for side in [-1., 1.] {
            for i in 0..5 {
                let edge = side * (h.y - 42. * i as f32);
                let x = (0.18 + i as f32 * 0.12) * h.x;
                let p = [v(-h.x, edge), v(x - 141., edge), v(x, edge - side * 93.), v(h.x, edge - side * 93.)];
                self.line(p, 36., blend(steel, dark, 0.43 + 0.096 * i as f32));
                self.line(p.map(|p| p + v(0., side * 18.)), 2., a(cyan, 0.32));
            }
            for i in 0..7 {
                let x = h.x - 39. - i as f32 * 39.;
                let p = v(x, side * (h.y - 54.));
                self.line([p - v(11., 26.), p + v(11., 26.)], 19., dark);
                self.line([p - v(11., 26.), p + v(11., 26.)], 6., if i < 2 { red } else { cyan });
            }
        }
        let look = v((t * 0.92).sin(), (t * 0.69).cos());
        let eye = &mut self.local(at, scale);
        for (r, c) in [(295., dark), (284., steel), (271., dark), (254., ink(0x1C2B3B)), (221., dark), (186., steel), (178., dark)] {
            eye.dot(Vec2::ZERO, r, c);
        }
        for n in 0..60 {
            let dir = Vec2::angled(n as f32 * TAU / 60. - 0.12 * t);
            eye.line([dir * 239., dir * 258.], 9., if n % 5 == 0 { cyan } else { steel });
        }
        // A fixed overhead reflection on the collar. The iris rotates below it.
        let (mid, u) = (eye.mid, eye.u);
        eye.out.net(81, 5, &|x, b| {
            let dir = Vec2::angled(TAU * x);
            let shine = (0.5 + 0.5 * (9. * x * TAU + 0.75).cos()).powi(4);
            let c = blend(steel, WHITE, 0.26 * (1. - dir.y) + 0.48 * shine);
            (mid + dir * (264. + b * 21.) * u, a(c, (PI * b).sin().max(0.)))
        });
        for i in 0..12 {
            let dir = Vec2::angled(i as f32 * TAU / 12.);
            let p = dir * 272.;
            eye.dot(p, 13., dark);
            eye.dot(p, 8., ink(0x93BFD3));
            eye.line([p - dir * 7., p + dir * 7.], 4., dark);
            let dir = Vec2::angled(i as f32 * TAU / 12. + t * 0.11);
            let b = dir.rot90();
            let gap = 83. + 21. * (t * 1.1).cos();
            eye.shape([dir * 210., dir * 184. + b * 97., dir * gap + b * 80., dir * gap + b * 12.], blend(steel, dark, 0.45 * (dir.y + 1.)));
            eye.line([dir * 210., dir * gap + b * 12.], 2., a(cyan, 0.46));
        }
        let lens = look * 16.;
        eye.halo(lens, Vec2::splat(184.), a(red, 0.72));
        eye.dot(lens, 109., ink(0x540611));
        for k in 0..96 {
            let dir = Vec2::angled(k as f32 * TAU / 96. + 0.21 * t);
            eye.line([lens + dir * 58., lens + dir * (79. + rnd(k, 1) * 28.)], 3., blend(red, ink(0xFFAE6C), rnd(k, 8) * 0.72));
        }
        eye.rim(lens, Vec2::splat(115.), 5., red);
        eye.dot(lens, 65., dark);
        eye.halo(lens, Vec2::splat(63.), red);
        eye.dot(lens, 16., WHITE);
        eye.halo(lens, v(224., 7.), a(red, 0.81));
        eye.oval(lens - v(39., 58.), v(23., 11.), a(WHITE, 0.66));
        eye.dot(lens - v(69., 36.), 6., WHITE);
        let target = if tall { v(0.82 * h.x * look.x, h.y) } else { v(h.x, h.y * 0.84 * look.y) };
        let from = at + lens * scale;
        let side = (target - from).normalized().rot90();
        self.shape([from, target + side * 100., target - side * 100.], a(red, 0.095));
        self.tube(&[from, target], 1.62, red, 0.39 + 0.27 * self.cues.free);
    }
}
