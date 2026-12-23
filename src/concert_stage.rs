//! A music television set, a brick school, and the light of a nightclub.
use super::*;

pub(super) fn television(cx: &mut Cx, cues: Cues) {
    let (h, t) = (cx.half, cx.t);
    let s = (h.x / 900.).min(h.y / 517.);
    let height = (h.y / s - 87.).min(796.);
    let glass = v(674., height);
    let (black, steel, cyan, pink) = (ink(0x0B0B15), ink(0x685E73), ink(0x1DE6F4), ink(0xFF287E));
    let mut scene = Art { out: &mut cx.out, mid: cx.mid, u: cx.u, t, cues };
    scene.wash(Vec2::ZERO, h * 2., ink(0x060426), ink(0x390A48));
    scene.halo(v(0., -h.y * 0.42), h, a(cyan, 0.27));
    let tv = &mut scene.local(Vec2::ZERO, s);
    for side in [-1., 1.] {
        let start = v(56. * side, -height - 41.);
        let end = v(565. * side, -height - 551.);
        tv.line([start, end], 8., steel);
        tv.line([start - v(3., 0.), end - v(3., 0.)], 2., WHITE);
        tv.dot(end, 11., cyan);
        tv.box_at(v(568. * side, height + 65.), v(157., 47.), 10., black);
    }
    tv.box_at(v(37., 0.), v(1638., height * 2. + 120.), 62., black);
    tv.box_at(v(37., -7.), v(1627., height * 2. + 97.), 55., steel);
    tv.box_at(v(37., -3.), v(1614., height * 2. + 87.), 49., ink(0x24202D));
    for (pad, c) in [(39., ink(0x0B0B11)), (26., steel), (22., ink(0x020108)), (7., ink(0x295176))] {
        tv.box_at(Vec2::ZERO, glass * 2. + v(2.1, 1.7) * pad, 108. + pad, c);
    }
    let curve = |x: f32, y: f32| v(x * (1. - 0.048 * y.powi(6)), y * (1. - 0.098 * x.powi(6))) * glass;
    let (mid, u) = (tv.mid, tv.u);
    tv.out.net(35, 29, &|x, y| {
        let (x, y) = (2. * x - 1., 2. * y - 1.);
        let tint = blend(ink(0x091437), ink(0x541D70), 0.51 + 0.49 * x);
        (mid + curve(x, y) * u, blend(tint, ink(0x01031B), 0.75 * (x.powi(8) + y.powi(8))))
    });
    // The old computer landscape now plays on the glass, under the raster.
    cx.out.clip(Rect::from_center_size(mid, glass * v(1.91, 1.81) * u));
    let mark = cx.out.mark();
    wire::grid(cx, glass, u);
    cx.out.dim(mark, &|_| 0.47);
    cx.out.clip(Rect::EVERYTHING);
    let tv = &mut Art { out: &mut cx.out, mid, u, t, cues };
    let n = (height * 0.31) as usize;
    for k in 0..n {
        let y = 2. * k as f32 / n as f32 - 1.;
        let roll = ((y + 1.) * 0.5 - t * 0.17 + 0.5).rem_euclid(1.) - 0.5;
        let dim = 0.32 - 0.21 * (1. - roll.abs()).powi(19);
        let pts: Vec<_> = (0..=16).map(|i| tv.at(curve(i as f32 / 8. - 1., y))).collect();
        tv.out.stroke(&pts, false, 1.8 * u, a(BLACK, dim));
    }
    for i in 0..7 {
        let c = [WHITE, ink(0xFFDE23), cyan, ink(0x4FFA8A), pink, ink(0xFF472B), ink(0x4639FF)][i];
        let x = -0.84 + i as f32 * 0.054;
        tv.rect(curve(x, -0.79), v(34., 46.), a(c, 0.89));
    }
    tv.label(Face::Sign, "CH 01", curve(0.74, -0.79), 39., cyan);
    tv.line([curve(-0.967, -0.48), curve(-0.946, -0.83), curve(-0.8, -0.93), curve(-0.24, -0.95)], 6., a(WHITE, 0.22));
    tv.halo(curve(-0.7, -0.78), v(219., 105.), a(WHITE, 0.14));
    // Metal tuner, fine tuning, speaker grille and a live power lamp.
    let x = 771.;
    tv.box_at(v(x, 0.), v(114., 2. * height + 26.), 18., black);
    for (n, angle) in [-0.41, 1.04].into_iter().enumerate() {
        let p = v(x, -height + 90. + n as f32 * 143.);
        tv.dot(p, 49., steel);
        tv.dot(p, 43., black);
        for k in 0..24 {
            let d = Vec2::angled(k as f32 / 24. * TAU);
            tv.line([p + d * 36., p + d * 42.], 2., ink(0xDACCC5));
        }
        let d = Vec2::angled(angle);
        tv.line([p - d * 29., p + d * 29.], 14., steel);
        tv.line([p - d * 29., p + d * 29.], 3., WHITE);
    }
    for i in 0..((height * 2. - 430.) / 11.) as usize {
        tv.rect(v(x, -height + 345. + i as f32 * 11.), v(82., 3.), steel);
    }
    let diode = v(x, height - 31.);
    tv.halo(diode, Vec2::splat(35.), a(pink, 0.63));
    tv.dot(diode, 9., pink);
    tv.dot(diode, 4., WHITE);
    tv.line([v(-637., height + 42.), v(657., height + 42.)], 3., a(cyan, 0.46));
}

impl Art<'_> {
    pub(super) fn school(&mut self, h: Vec2) {
        let (t, peak) = (self.t, self.cues.peak);
        let (chalk, slate, brick) = (ink(0xFFF9E5), ink(0x102126), ink(0xAB4635));
        self.wash(Vec2::ZERO, h * 2., ink(0x082120), ink(0x386661));
        self.halo(v(0., h.y * 0.88), v(1.43 * h.x, h.y * 0.66), a(ink(0xFFBA60), 0.66));
        // A looping dotted chalk line and the paper aeroplane that made it.
        let flight = |q: f32| {
            let roll = q * TAU;
            h * v(q * 2.8 - 1.4 + 0.26 * (3. * roll).sin(), -0.69 + 0.15 * (3. * roll).cos() + 0.07 * roll.sin())
        };
        let q = (t / 17. + 0.27).fract();
        for k in 0..82 {
            let f = k as f32 / 82.;
            self.line([flight(f), flight(f + 0.005)], 2.5, a(chalk, 0.58 * (1. - (q - f).rem_euclid(1.))));
        }
        let plane = flight(q);
        let d = (flight(q + 0.001) - plane).normalized();
        let b = d.rot90();
        self.shape([plane + d * 48., plane - d * 51. + b * 36., plane - d * 24., plane - d * 51. - b * 29.], chalk);
        self.shape([plane + d * 47., plane - d * 24., plane - d * 19. - b * 22.], ink(0x8FAFC1));
        for sign in [-1., 1.] {
            let at = h * v(0.84 * sign, -0.25);
            let mark = &mut self.local(at, 1.);
            let pencil = a(chalk, 0.78);
            if sign < 0. {
                mark.line([v(-35., -61.), v(19., 4.), v(-9., 7.), v(32., 67.), v(14., 11.), v(44., 9.), v(-35., -61.)], 4., pencil);
            } else {
                for p in [v(-34., 34.), v(23., 13.)] {
                    mark.oval(p, v(19., 12.), pencil);
                    mark.line([p + v(16., 1.), p + v(16., -73.)], 5., pencil);
                }
                mark.line([v(-18., -36.), v(39., -57.)], 12., pencil);
            }
            for i in 0..3 {
                let p = h * v(sign * 0.64, -0.36) + v(sign * 28., 9.) * i as f32;
                self.line([p, p + v(sign * 24., -64.)], 5., a(chalk, 0.52));
            }
        }
        let s = (h.y / 507.).min(h.x / 543.);
        let school = &mut self.local(v(0., h.y - 27. * s), s);
        let w = h.x / s;
        school.rect(v(0., -90.), v(2. * w, 180.), ink(0x803934));
        for i in 0..14 {
            let y = -171. + 13. * i as f32;
            school.rect(v(0., y), v(2. * w, 1.5), ink(0xAC523F));
        }
        for y in [-190., -98., -12.] {
            school.rect(v(0., y), v(w * 2., 13.), slate);
            school.rect(v(0., y - 6.), v(w * 2., 4.), chalk);
        }
        for sign in [-1., 1.] {
            for i in 0..((w - 147.) / 72.).ceil() as usize {
                for floor in 0..2 {
                    let p = v((206. + i as f32 * 72.) * sign, -143. + floor as f32 * 87.);
                    school.rect(p, v(47., 65.), slate);
                    let light = smooth(0.52 + 0.62 * (t * 1.12 - 1.23 * i as f32 - sign + floor as f32).sin());
                    school.wash(p, v(39., 54.), ink(0x578084), blend(ink(0xABD3D3), ink(0xFFE170), light + peak * 0.25));
                    school.rect(p, v(4., 54.), slate);
                    school.rect(p, v(39., 4.), slate);
                    school.rect(p + v(0., 31.), v(54., 5.), chalk);
                }
            }
        }
        school.rect(v(0., -113.), v(324., 226.), brick);
        school.shape([v(-189., -195.), v(0., -304.), v(189., -195.)], slate);
        school.line([v(-185., -198.), v(0., -301.), v(185., -198.)], 9., chalk);
        school.dot(v(0., -236.), 35., brick);
        school.dot(v(0., -236.), 29., chalk);
        for (rate, r) in [(0.23, 24.), (0.23 / 12., 16.)] {
            school.line([v(0., -236.), v(0., -236.) + Vec2::angled(t * rate - PI * 0.5) * r], 4., slate);
        }
        school.rect(v(0., -168.), v(342., 53.), chalk);
        school.label(Face::Narrow, "HIGH SCHOOL", v(0., -168.), 41., slate);
        for x in [-139., -87., 87., 139.] {
            school.rect(v(x, -74.), v(22., 138.), chalk);
            school.rect(v(x + 9., -74.), v(6., 138.), ink(0xBD8F75));
        }
        school.rect(v(0., -63.), v(128., 112.), slate);
        for x in [-28., 28.] {
            school.wash(v(x, -71.), v(45., 69.), ink(0xFFD576), ink(0xFF7746));
            school.line([v(x * 0.33, -50.), v(x * 0.33, -32.)], 5., chalk);
        }
        for n in 0..3 { school.rect(v(0., -20. + 12. * n as f32), v(309. + n as f32 * 38., 8.), ink(0xCDB098)); }
        school.rect(v(0., 21.), v(w * 2., 14.), slate);
        let bus = &mut school.local(v(-0.60 * w, -39.), 0.92);
        bus.box_at(v(-28., -12.), v(273., 102.), 15., ink(0xFFB817));
        bus.box_at(v(96., 15.), v(111., 54.), 12., ink(0xFFB817));
        for x in [-139., -99., -59., -19., 21., 75.] { bus.rect(v(x, -27.), v(29., 39.), slate); }
        bus.rect(v(-14., 7.), v(297., 7.), slate);
        for x in [-112., 91.] {
            bus.dot(v(x, 39.), 25., slate);
            bus.dot(v(x, 39.), 11., chalk);
        }
        bus.gleam(v(141., 13.), 14., WHITE);
    }

    pub(super) fn club(&mut self, h: Vec2) {
        let (t, peak) = (self.t, self.cues.peak);
        let (pink, violet, velvet) = (ink(0xFF107F), ink(0x8E3BFF), ink(0x17041E));
        self.wash(Vec2::ZERO, h * 2., ink(0x090419), ink(0x600941));
        // Curtains and a pair of motorised spots behind a circular stage.
        for side in [-1., 1.] {
            let y = h.y * 0.64;
            let x = h.x * 0.705 * side;
            for k in 0..10 {
                let l = h.x * (1. - 0.027 * k as f32) * side;
                let p = [v(l, -h.y), v(l * 1.18, h.y * 0.02), v(l, h.y)];
                self.line(p, h.x * 0.068, ink(0x470522));
                self.line(p, h.x * 0.02, ink(0x78082F));
            }
            let start = v(x * 0.52, -h.y);
            let tip = v(x * (0.91 + 0.26 * (t * 0.79 + side).sin()), y);
            let (origin, u) = (self.mid, self.u);
            let c = if side < 0. { violet } else { pink };
            self.out.net(9, 3, &|a0, f| {
                let dx = a0 * 2. - 1.;
                let p = start + (tip - start) * f + v(dx * (15. + f * 230.), 0.);
                (origin + p * u, a(c, (0.31 + peak * 0.16) * (1. - dx.abs()) * (1. - 0.52 * f)))
            });
            self.halo(start, Vec2::splat(131.), a(c, 0.53));
            self.halo(tip, v(245., 61.), a(c, 0.54));
        }
        let stage = v(0., h.y * 0.66);
        let r = v(0.96 * h.x, 0.19 * h.y);
        for i in (0..3).rev() {
            let p = stage + v(0., i as f32 * 22.);
            self.oval(p, r, velvet);
            self.rim(p, r, 4., if i % 2 == 0 { pink } else { violet });
        }
        self.halo(stage, r, a(violet, 0.48));
        for side in [-1., 1.] {
            let x = side * h.x * 0.79;
            self.rect(v(x, -h.y * 0.18), v(13., h.y * 1.64), ink(0x55144D));
            self.rect(v(x - 3., -h.y * 0.18), v(3., h.y * 1.64), ink(0xFFCCFA));
            self.rect(v(x + 2., -h.y * 0.18), v(4., h.y * 1.64), pink);
            self.oval(v(x, stage.y), v(28., 8.), ink(0xDB8DB6));
            let flare = 0.44 + 0.15 * (t * 1.1 + side).cos();
            self.halo(v(x, stage.y), v(196., 43.), a(pink, flare));
            let s = (h.y / 520.).min(h.x / 805.);
            let dancer = &mut self.local(v(x, stage.y), s);
            // Neon outline of an adult cabaret dancer in a top hat and heels.
            let pose = "M 6 -407 Q 35 -382 47 -343 L 61 -318 L 75 -325 Q 64 -367 87 -384 Q 122 -399 135 -360 L 129 -318 L 153 -272 L 176 -302 L 153 -371 Q 182 -344 199 -301 Q 196 -276 151 -228 L 138 -188 Q 145 -169 171 -152 L 202 -97 L 235 -60 L 225 -51 L 195 -69 L 140 -118 L 118 -127 L 121 -83 L 132 -21 L 174 -6 L 171 0 L 119 0 L 115 -18 L 108 0 L 102 0 L 104 -32 L 87 -99 L 70 -146 Q 57 -182 85 -215 L 78 -246 L 54 -265 L 31 -327 L 1 -390";
            dancer.halo(v(91. * -side, -210.), v(173., 335.), a(pink, flare));
            let (origin, u) = (dancer.mid, dancer.u * 100.);
            let outline = super::super::super::type_::drawn(pose);
            dancer.out.outline(&outline, u, a(pink, 0.88), u * 0.055, 1., &|p| Some(origin + v(-side * p.x, p.y) * u));
            dancer.facing(pose, velvet, -side);
            dancer.facing("M 44 -370 L 69 -377 L 62 -417 L 117 -425 L 127 -385 L 155 -387 L 157 -376 L 45 -359", pink, -side);
            dancer.line([v(-side * 72., -397.), v(-side * 120., -404.)], 5., WHITE);
            dancer.gleam(v(0., -360.), 17., WHITE);
        }
        let sign = &mut self.local(v(0., -0.69 * h.y), (h.x / 845.).min(1.32));
        sign.halo(Vec2::ZERO, v(351., 146.), a(pink, 0.39));
        sign.label(Face::Tubes, "LIVE", Vec2::ZERO, 122., ink(0xFFA8DC));
        for side in [-1., 1.] {
            sign.tube(&[v(side * 288., -37.), v(side * 259., 0.), v(side * 288., 37.)], 4., pink, 1.);
        }
        // Drinks left on the two tables in front of the stage.
        for side in [-1., 1.] {
            let p = h * v(side * 0.72, 0.965);
            self.oval(p, v(0.43 * h.x, 0.066 * h.y), BLACK);
            let glass = &mut self.local(p - v(0., 21.), 1.);
            glass.line([v(-45., -94.), v(0., -44.), v(45., -94.), v(-45., -94.)], 3., ink(0xFBD3F5));
            glass.shape([v(-35., -86.), v(0., -45.), v(35., -86.)], pink);
            glass.line([v(0., -44.), v(0., 0.)], 4., WHITE);
            glass.line([v(-17., 0.), v(17., 0.)], 3., WHITE);
            glass.line([v(-16., -64.), v(33., -113.)], 3., WHITE);
            glass.dot(v(10., -90.), 9., ink(0xFF4566));
        }
    }
}
