//! Hinged wings, the articulated horn and the eye in its throat.
use super::*;

impl Paper<'_> {
    /// Coordinates are relative to the bird's feet. The outer fold of each
    /// wing trails the shoulder. The feet tuck up under the breast in flight.
    pub(super) fn bird(&mut self, feet: Vec2, size: f32, facing: f32, flight: f32, lean: f32) -> Vec2 {
        let t = self.t;
        let wing = t * 15.0;
        let lift = flight * (5.0 + 5.0 * wing.cos());
        let pitch = Rot2::from_angle(lean + 0.035 * (t * 3.2).sin() - 0.09 * flight);
        let p = |x, y| feet + size * (vec2(0., -69. - lift) + pitch * vec2(facing * x, y));
        let paper = blend(GOLD, ink(0xFFA537), 0.36 * (t * 1.8).cos() + 0.38);
        let shade = ink(0xAD401C);
        for side in [-1.0, 1.0] {
            let ankle = p(side * 18. - 19. * flight, 69. - flight * 37.);
            self.line([p(side * 18., 23.), ankle, ankle + vec2(facing * 19., 0.) * size], 5. * size, shade);
            self.line([ankle, ankle + vec2(facing * 16., -2.) * size], 2. * size, GOLD);
        }
        let fan = |s: f32| {
            let phase = wing + s * 0.27;
            let fold = mix(0.13 + 0.07 * (t * 2.0).sin(), phase.sin(), flight);
            let elbow = vec2(-52.0 + 12.0 * s, -13. - 62. * fold - flight * 7.);
            let tip = elbow + vec2(-39. - 27. * phase.cos().abs() * flight, -10. - flight * (68. * (phase - 0.51).sin() + 20.));
            [p(20., -17.), p(elbow.x, elbow.y), p(tip.x, tip.y), p(-42., 28. + flight * 33. * -fold)]
        };
        let [a, b, c, d] = fan(-1.);
        self.shape([a, b, c], shade);
        self.shape([a, c, d], ink(0xDD6A28));
        let tail = p(-153., -24. + 19. * (t * 3.1).sin());
        self.shape([tail, p(-34., 1.), p(-58., 27.)], CREAM);
        self.shape([tail, p(-58., 27.), tail + vec2(15. * facing, 31.) * size], ink(0xEF8426));
        let (rump, belly, crop, neck) = (p(-85., 2.), p(-15., 49.), p(53., 22.), p(52., -52.));
        self.shape([rump, belly, crop], shade);
        self.shape([rump, neck, crop], paper);
        self.shape([p(-28., 9.), belly, crop], ink(0xF57C19));
        self.shape([p(-2., 4.), crop, neck], ink(0xFFDE70));
        let [a, b, c, d] = fan(1.);
        self.shape([a, b, c], CREAM);
        self.shape([a, c, d], ink(0xF59320));
        self.shape([a, b, d], paper);
        self.line([c, b, a], 2.4 * size, CREAM);
        let head = Rot2::from_angle(0.14 * (t * 2.5).sin() - 0.16 * self.cues.chirp + 0.31 * pulse(t, 34.8, 0.52));
        let q = |x, y| p(48. + (head * vec2(x, y)).x, -44. + (head * vec2(x, y)).y);
        let (nape, top, chin, bill) = (q(-39., -3.), q(2., -48.), q(5., 35.), q(51., -10.));
        self.shape([nape, top, chin], paper);
        self.shape([top, chin, bill], ink(0xFFE783));
        self.shape([nape, top, bill], holo::a(CREAM, 0.43));
        let chirp = self.cues.chirp * (0.76 + 0.24 * (t * 19.).sin());
        self.shape([bill, q(78., 1.), q(37., 4.)], RED);
        self.shape([q(37., 3.), q(73. - 6. * chirp, 3. + chirp * 23.), q(29., 11.)], RUST);
        let blink = 1.0 - 0.95 * pulse((t + 0.5).rem_euclid(3.42), 1.0, 0.11);
        let eye = q(16., -11.);
        self.oval(eye, vec2(7.5, 9.0 * blink) * size, INK);
        self.dot(q(18., -14.), 2.7 * blink * size, CREAM);
        eye
    }

    /// The bird on stage and the bird in the cage share the same two strings.
    pub(super) fn strings(&mut self, feet: Vec2, size: f32, facing: f32, top: f32, tied: f32) {
        for x in [-69., 48.] {
            let pin = feet + vec2(facing * x, -82.) * size;
            let knot = vec2(pin.x - facing * x * size * 0.36, top);
            self.line([knot, knot + (pin - knot) * tied], 4., a(GOLD, 0.69 * tied));
        }
    }

    /// Flexible metal conduit. Rib spacing follows the length of the curve.
    pub(super) fn cable(&mut self, [p, q, r, s]: [Vec2; 4], width: f32, colour: Color32) {
        let path: [Vec2; 33] = std::array::from_fn(|i| {
            let v = i as f32 / 32.0;
            let u = 1.0 - v;
            p * u.powi(3) + q * (3.0 * u * u * v) + r * (3.0 * v * v * u) + s * v.powi(3)
        });
        self.line(path.map(|p| p + vec2(3., 9.)), width + 5., a(INK, 0.55));
        self.line(path, width, INK);
        self.line(path, width * 0.77, blend(INK, colour, 0.29));
        self.line(path.map(|p| p - vec2(0., width * 0.2)), width * 0.16, a(colour, 0.63));
        let mut length = 0.;
        for pair in path.windows(2) {
            length += (pair[0] - pair[1]).length();
            if length > width * 0.59 {
                let normal = (pair[1] - pair[0]).normalized().rot90() * width * 0.47;
                self.line([pair[0] - normal, pair[0] + normal], 2.7, blend(colour, INK, 0.57));
                length = 0.;
            }
        }
    }

    /// An eye follows a moving target behind a curved, blinking aperture.
    pub(super) fn eye(&mut self, centre: Vec2, r: f32, target: Vec2, danger: f32, open: f32) {
        let glow = blend(ICE, RED, danger);
        let iris = centre + (target - centre).normalized() * (0.32 * r);
        self.dot(centre, r * 1.09, INK);
        self.rim(centre, Vec2::splat(r), 0.04 * r, blend(GOLD, RED, danger));
        let open = open.clamp(0.0, 1.0);
        if open < 0.015 {
            return;
        }
        let aperture = |x: f32| (1.0 - x * x).max(0.0) * r * (0.77 - 0.17 * danger) * open;
        let (mid, u) = (self.at(centre), self.u);
        self.out.net(35, 7, &|x, y| {
            let x = 1.94 * (x - 0.5);
            let k = 0.9 - 0.4 * x * x - 0.54 * (2.0 * y - 1.0).abs().powi(3);
            (mid + vec2(x * r, (2.0 * y - 1.0) * aperture(x)) * u, blend(INK, blend(CREAM, glow, 0.45), k))
        });
        let mark = self.out.mark();
        self.dot(iris, r * 0.53, INK);
        self.dot(iris, r * 0.47, blend(TEAL, RUST, danger));
        self.rim(iris, Vec2::splat(r * 0.38), r * 0.095, glow);
        self.oval(iris, vec2(mix(0.27, 0.105, danger), 0.34) * r, INK);
        self.dot(iris - vec2(0.14, 0.16) * r, r * 0.108, Color32::WHITE);
        self.dot(iris + vec2(0.18, 0.11) * r, r * 0.048, CREAM);
        self.out.keep(mark, &|p| aperture((p.x - mid.x) / (r * u)) - ((p.y - mid.y) / u).abs());
    }

    /// Scalloped brass flower at the end of the radio's neck. The petals
    /// unfold from a bud, then curl backwards into a serrated cone.
    pub(super) fn horn(&mut self, centre: Vec2, r: f32, target: Vec2, danger: f32) {
        let t = self.t;
        let bloom = spring(t - 0.45, 2.6, 0.55);
        let glance = (target - centre).angle().sin() * 0.25;
        let turn = glance + 0.11 * (1.6 * t).sin() + danger * 0.38;
        let shine = blend(GOLD, RED, danger);
        self.halo(centre, Vec2::splat(1.69 * r), a(shine, 0.22 + 0.15 * self.cues.dial));
        for k in 0..14 {
            let angle = k as f32 * TAU / 14. + turn;
            let d = Vec2::angled(angle);
            let reach = 0.47 + 0.52 * bloom + 0.04 * (3. * t + angle * 3.).sin();
            let p = |x, y| centre + (d * (x * reach) + d.rot90() * y * (0.37 + 0.63 * bloom)) * r;
            let tip = p(1. + 0.12 * danger, 0.);
            let left = p(0.94 - 0.16 * danger, -0.216);
            let right = p(0.94 - 0.16 * danger, 0.216);
            let colour = blend(shine, CREAM, 0.15 - 0.24 * d.y + 0.27 * self.cues.dial);
            self.shape([p(0.32, 0.), left, tip], blend(RUST, colour, 0.75));
            self.shape([p(0.32, 0.), right, tip], blend(RUST, colour, 0.31));
            self.line([left, tip, right], 0.021 * r, colour);
            self.line([p(0.54, 0.), tip], 0.009 * r, colour);
        }
        self.dot(centre, r * 0.66, ink(0x632C27));
        self.rim(centre, Vec2::splat(r * 0.61), r * 0.065, shine);
        let blink = pulse(t.rem_euclid(4.54), 3.72, 0.16);
        let awake = rise(t, 1.1, 2.28) * (1.0 - rise(t, 118.35, 119.20)) + rise(t, 120.68, 121.26);
        self.eye(centre, r * 0.53, target, danger, awake * (1.0 - blink));
    }

    /// Enamel case, woven speaker grille and a tuning needle that winds
    /// across the dial as the mechanism comes to life.
    pub(super) fn radio(&mut self, base: Vec2, scale: f32, target: Vec2, danger: f32) {
        let t = self.t;
        let s = &mut self.local(base, scale);
        let power = rise(t, 0., 0.86) * (1. - rise(t, 118., 119.)) * (0.53 + 0.47 * s.cues.dial);
        let brass = blend(GOLD, RUST, danger * 0.5);
        let case = blend(TEAL, ink(0x352941), 0.83 * danger);
        let head = vec2(30. + 26. * (t * 1.31).sin(), -330. - 19. * (t * 1.51).cos() - 23. * danger);
        s.halo(vec2(8., 2.), vec2(295., 38.), a(INK, 0.93));
        s.cable([vec2(0., -145.), vec2(-195., -300.), vec2(6., -225.), head], 44., brass);
        s.box_at(vec2(0., -95.), vec2(314., 190.), 32., INK);
        s.box_at(vec2(-6., -106.), vec2(311., 192.), 30., ink(0x85482D));
        s.box_at(vec2(-9., -111.), vec2(304., 183.), 27., brass);
        s.box_at(vec2(-9., -111.), vec2(296., 176.), 25., case);
        s.box_at(vec2(-12., -113.), vec2(275., 156.), 21., blend(case, INK, 0.29));
        s.line([vec2(-132., -190.), vec2(106., -190.)], 4., a(CREAM, 0.54));
        s.box_at(vec2(-65., -114.), vec2(145., 126.), 12., INK);
        for i in 0..9 {
            let x = -127. + i as f32 * 15.5;
            s.line([vec2(x, -168.), vec2(x, -61.)], 7., blend(RUST, brass, 0.62));
            s.line([vec2(x - 2., -167.), vec2(x - 2., -62.)], 1.8, brass);
        }
        for i in 0..12 {
            let y = -163. + i as f32 * 9.;
            s.line([vec2(-132., y), vec2(1., y)], 2., a(INK, 0.5));
        }
        let dial = vec2(68., -139.);
        s.box_at(dial, vec2(102., 70.), 9., INK);
        s.box_at(dial, vec2(91., 59.), 6., blend(ink(0x4F2A2F), CREAM, power));
        s.halo(dial, vec2(103., 66.), a(brass, 0.4 * power));
        for i in 0..13 {
            let p = dial + vec2(6. * i as f32 - 36., -21.);
            s.line([p, p + vec2(0., if i % 3 == 0 { 14. } else { 7. })], 2., INK);
        }
        let knob = 0.49 * (t * 0.72).sin() + 0.19 * (t * 2.2).cos() + 0.33 * s.cues.dial;
        s.line([dial + vec2(0., 24.), dial + vec2(34. * knob, -9.)], 4., RUST);
        for i in [-1., 1.] {
            let p = vec2(68. + i * 28., -73.);
            s.dot(p + vec2(2., 5.), 22., INK);
            s.dot(p, 20., brass);
            s.dot(p, 16., ink(0x372334));
            s.line([p, p + Vec2::angled(i * knob - FRAC_PI_2) * 15.], 3.5, CREAM);
        }
        s.horn(head, 144., (target - base) / scale, danger);
    }
}
