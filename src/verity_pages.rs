//! The leaves of Verity's book. The same desk, house and round window
//! return by night. Only the bird can cross from one illustration to the next.
use super::*;

impl Paper<'_> {
    pub(super) fn page(&mut self, n: usize, half: Vec2) {
        let t = self.t;
        // Leave overscan for the travelling camera, including on a phone.
        let drift = half * vec2(0.019 * (t * 0.39).sin(), 0.012 * (t * 0.53).cos());
        let shot = &mut self.local(drift, 1.029 + 0.012 * (t * 0.51).sin());
        match n {
            0 | 4 | 10 => shot.desk(half, n),
            1 => shot.paris(half),
            2 => shot.pasture(half),
            3 | 7 => shot.house(half, n == 7),
            5 => shot.lock(half),
            6 => shot.bedroom(half),
            8 => shot.passage(half),
            _ => shot.lure(half),
        }
    }

    fn wallpaper(&mut self, half: Vec2, dark: f32) {
        let (w, h) = (half.x, half.y);
        self.wash(Vec2::ZERO, half * 2.2, blend(ink(0x134D56), ink(0x170F28), dark), ink(0x091125));
        self.halo(vec2(-0.74 * w, -0.08 * h), vec2(0.82 * w, 1.4 * h), a(blend(TEAL, RUST, dark), 0.52));
        let dx = (w / 8.0).max(85.);
        let dy = (h / 4.0).max(134.);
        let columns = (w / dx).ceil() as i32;
        let rows = (h / dy).ceil() as i32;
        for i in -columns..=columns {
            let x = i as f32 * dx;
            let tone = a(blend(ICE, GOLD, dark), 0.04 + 0.10 * (x / w).powi(2));
            let d = if i % 2 == 0 { 0.5 } else { -0.5 };
            let v = |j| vec2(x, (j + d * 0.5) * dy);
            self.line([v(-5.), v(5.)], 1.7, tone);
            for j in -rows..=rows {
                let p = v(j as f32);
                let delta = vec2(0.5 * dx, 0.25 * dy);
                self.line([p - delta, p + delta], 1.3, tone);
                self.line([p - vec2(delta.x, -delta.y), p + vec2(delta.x, -delta.y)], 1.3, tone);
                self.shape([p - vec2(12., 0.), p - vec2(0., 25.), p + vec2(12., 0.), p + vec2(0., 25.)], tone);
                self.dot(p, 4., tone);
            }
        }
    }

    fn window(&mut self, p: Vec2, r: f32, night: f32) {
        let sky = blend(ink(0xFFBD6D), ink(0x377F9E), night);
        let moon = blend(CREAM, ICE, night);
        self.halo(p, Vec2::splat(r * 2.6), a(sky, 0.39));
        self.dot(p, r * 1.14, INK);
        self.dot(p, r, sky);
        self.dot(p + vec2(-0.36, -0.41) * r, 0.26 * r, moon);
        let mark = self.out.mark();
        for i in 0..15 {
            let x = i as f32 * 0.134 - 0.94;
            let foot = p + r * vec2(x, (1. - x * x).sqrt());
            let h = r * (0.32 + 0.91 * rnd(i, 35)) * (1. - 0.66 * x.abs());
            let colour = blend(sky, INK, 0.42 + 0.31 * rnd(i, 94));
            self.shape([foot - vec2(0., h), foot + vec2(0.18, 0.09) * r, foot - vec2(0.18, -0.09) * r], colour);
        }
        let at = self.at(p);
        let radius = r * self.u;
        self.out.keep(mark, &|v| radius - v.distance(at));
        for axis in [Vec2::X, Vec2::Y] {
            self.line([p - r * axis, p + r * axis], r * 0.076, INK);
        }
        self.rim(p, Vec2::splat(r), r * 0.046, INK);
        self.rim(p, Vec2::splat(1.055 * r), 2.5, blend(GOLD, TEAL, night));
        let light = a(sky, 0.12);
        self.shape([p - vec2(r, 0.), p + vec2(0., r), p + vec2(-1.6, 3.8) * r, p + vec2(-3.8, 2.6) * r], light);
    }

    fn lamp(&mut self, at: Vec2, top: f32, power: f32) {
        let light = blend(RUST, GOLD, power);
        self.line([vec2(at.x, top), at], 7., INK);
        self.halo(at, vec2(265., 320.), a(GOLD, 0.43 * power));
        let r = vec2(93., 0.);
        let b = vec2(37., 0.);
        let c = at - vec2(0., 94.);
        self.dot(at, 28., light);
        self.shape([at - r, c - b, c + b, at + r], INK);
        self.shape([at - r, c - b, c - b * 0.36, at - r * 0.39], blend(INK, RUST, 0.44));
        self.oval(at, vec2(96., 13.), light);
        self.oval(at, vec2(78., 8.), blend(INK, CREAM, power));
        self.line([c - b, c + b], 7., a(GOLD, 0.66));
        let at = self.at(at);
        let u = self.u;
        self.out.net(11, 3, &|x, y| {
            let v = (2. * x - 1.).abs();
            (at + u * vec2((2. * x - 1.) * (91. + 251. * y), 715. * y), a(GOLD, power * 0.37 * (1. - y) * (1. - v.powi(3))))
        });
    }

    fn desk(&mut self, half: Vec2, n: usize) {
        let (t, w, h) = (self.t, half.x, half.y);
        let end = n == 10;
        let danger = rise(t, 32., 65.);
        let top = h * 0.655;
        let size = (w / 808.).min(1.0).max(if h > w { 0.88 } else { 0.7 });
        let power = if end { 0.34 } else { 1.0 - rise(t, 45., 54.) };
        let left = vec2(-w * 0.714, top);
        let right = vec2(w * 0.684, top);
        self.wallpaper(half, danger);
        self.window(vec2(w * 0.70, -0.48 * h), 158. * size, danger);
        self.lamp(vec2(left.x - 24. + 36. * (t * 1.25).sin(), -0.56 * h), -1.08 * h, power);
        self.wash(vec2(0., top - 8.), vec2(w * 2.2, 122.), ink(0x2C1722), blend(ink(0xBF6940), ink(0x60303F), danger));
        self.wash(vec2(0., top + 44. + 0.22 * h), vec2(2.2 * w, 0.44 * h), ink(0x552737), INK);
        self.line([vec2(-1.1 * w, top + 49.), vec2(1.1 * w, top + 49.)], 5., a(GOLD, 0.57));
        for i in 0..16 {
            let p = vec2((rnd(i, 4) * 2. - 1.) * w, top - 62. + 96. * rnd(i, 14));
            self.line([p, p + vec2(192. * rnd(i, 11), 0.)], 2., a(GOLD, 0.29));
        }
        if n == 4 || end {
            for k in 0..3 {
                let reach = rise(t, 42.6 + k as f32 * 3.2, 49. + k as f32 * 3.4);
                if reach == 0. {
                    continue;
                }
                let tip =
                    vec2(mix(left.x, w * (0.32 + k as f32 * 0.24), reach), top - reach * (112. + k as f32 * 42. + 56. * (2. * t + k as f32).sin()));
                self.cable([left, left + vec2(0.4 * w, 196.) * reach, tip - vec2(180., 120.) * reach, tip], 21., RUST);
                self.eye(tip, 24. * reach, right, danger, reach);
            }
        }
        let floor = if end { top - 20. } else { top - 105. * size };
        if !end {
            for (i, c) in [RUST, ink(0x215F70), ink(0xA65834)].into_iter().enumerate() {
                let p = right + vec2((i as f32 - 1.) * 19., -17.5 - i as f32 * 35.) * size;
                let w = 263. - i as f32 * 13.;
                self.box_at(p, vec2(w, 35.) * size, 6. * size, c);
                self.box_at(p - vec2(8., 1.) * size, vec2(w - 18., 23.) * size, 3., blend(CREAM, INK, 0.22 + danger * 0.36));
                self.line([p - vec2(w * 0.49, 0.) * size, p + vec2(0.33 * w, 0.) * size], 1.8, a(INK, 0.34));
            }
        }
        let land = rise(t, 0.05, 2.62);
        let takeoff = if end { 0. } else { rise(t, 53.8, 57.96) };
        let pivot = if end { 0. } else { pulse(t, 53.73, 0.38) };
        let hop = pulse(t, 7.42, 0.4) + pulse(t, 13.6, 0.44) + pulse(t, 49.21, 0.39) + pivot;
        let flutter = if end { pulse(t, 106.3, 1.6) * 0.75 + pulse(t, 110.6, 0.88) * 0.46 } else { 1. - land + takeoff };
        let tied = rise(t, 111.36, 113.54);
        let lifted = rise(t, 114., 116.48);
        let bird = vec2(
            right.x + w * (0.59 * (1. - land) + 0.53 * takeoff) - 36. * hop,
            floor - (1. - land) * 365. - takeoff * 413. - hop * 56. - if end { 105. * flutter + 63. * size * lifted } else { 0. },
        );
        self.radio(left, size, bird - vec2(0., 96.), danger);
        self.halo(vec2(right.x, floor), vec2(132., 22.) * size, a(INK, 0.85 - 0.63 * flutter));
        let turn = if end { -1. } else { 2. * rise(t, 53.58, 53.88) - 1. };
        if end {
            self.strings(bird, size, -1., top - 345. * size, tied);
        }
        let pupil = self.bird(bird, size * 1.05, turn, flutter, 0.06 + 0.15 * hop);
        if end {
            if lifted > 0. {
                self.eye(pupil, 21. * size * lifted, left, 1., lifted);
            }
            let drop = 1. - ((t - 105.5) / 3.3).clamp(0., 1.).powi(2);
            let bounce = 24. * pulse(t, 109.01, 0.21) + 7. * pulse(t, 109.35, 0.13);
            let cage = right - vec2(0., drop * (h * 2.15 + 170.) + bounce);
            self.cage(cage, 160. * size);
            let off = rise(t, 117.1, 119.25);
            self.wash(Vec2::ZERO, half * 2.2, a(INK, off * 0.99), a(INK, off * 0.95));
            let blink = rise(t, 119.56, 120.5) * rise(t, 121.93, 121.52);
            if blink > 0.0 {
                let eye = vec2(0., -0.63 * h);
                let mark = self.out.mark();
                self.halo(eye, vec2(360., 204.), a(RED, 0.41 * blink));
                self.eye(eye, 132., eye, 1., blink);
                self.out.dim(mark, &|_| smooth(blink * 3.));
            }
        }
    }

    /// Two answers spring out of the book before night falls.
    fn daylight(&mut self, half: Vec2, sunset: bool) {
        let (w, h) = (half.x, half.y);
        let (sky, horizon) = if sunset { (ink(0x514888), ink(0xFF9563)) } else { (ink(0x086F8C), ink(0xFFD787)) };
        self.wash(Vec2::ZERO, half * 2.2, sky, horizon);
        let sun = half * vec2(-0.63, -0.46);
        self.halo(sun, Vec2::splat(429.), a(GOLD, 0.6));
        self.dot(sun, 110., CREAM);
        for i in 0..8 {
            let x = 2.8 * (rnd(i, 86) + 0.008 * self.t).fract() - 1.4;
            let centre = vec2(x * w, -(0.41 + 0.53 * rnd(i, 23)) * h);
            let r = 78. + 68. * rnd(i, 71);
            for j in -2..=2 {
                self.oval(
                    centre + vec2(0.52 * j as f32, 0.14 * (j as f32).abs()) * r,
                    vec2(0.64, 0.37 - (j as f32).abs() * 0.087) * r,
                    a(CREAM, 0.15),
                );
            }
        }
        self.halo(Vec2::ZERO, half * vec2(0.81, 0.92), a(ink(0x392340), 0.47));
    }

    fn paris(&mut self, half: Vec2) {
        self.daylight(half, true);
        let (t, w, h) = (self.t, half.x, half.y);
        let water = 0.67 * h;
        // Distant chimneys drift past each other as the camera travels.
        for row in 0..2 {
            let step = (w / 9.).max(92.);
            let c = [ink(0x865070), ink(0x352D50)][row];
            for i in 0..22 {
                let phase = (i as f32 + 22. - (t - 17.) * (0.13 + row as f32 * 0.18)).rem_euclid(22.);
                let x = (phase - 11.) * step;
                let y = water - h * (0.17 + 0.25 * rnd(i, row as u32 + 83) - 0.1 * row as f32);
                let p = |dx, dy| vec2(x + dx * step, y + dy);
                self.wash(vec2(x, (water + y) / 2.), vec2(step + 1., water - y), c, blend(c, INK, 0.48));
                self.shape([p(-0.52, 1.), p(-0.32, -40.), p(0.35, -40.), p(0.52, 1.)], c);
                self.line([p(0.23, -35.), p(0.23, -58.)], 10., c);
                if row == 1 {
                    for j in -1..=1 {
                        let at = p(0.28 * j as f32, 12.);
                        self.line([at, at + vec2(0., 18.)], 9., a(GOLD, 0.42 + 0.5 * rnd(i, 192)));
                    }
                }
            }
        }
        // Tower opens on the answer, hinged at the river bank.
        let foot = vec2(0.687 * w, water);
        let full = h * 1.39;
        let height = full * (0.17 + 0.83 * spring(t - 19.15, 2.45, 0.66));
        let span = (w * 0.242).min(236.);
        let tower = ink(0x201D3A);
        let girder = |side: f32, y: f32, x: f32| foot + vec2(side * span * ((1. - y).powi(3) * 0.8 + (1. - y) * 0.12 + 0.045) * x, -y * height);
        for side in [-1., 1.] {
            for i in 0..16 {
                let f = i as f32 / 16.;
                let g = f + 0.0625;
                let q = [girder(side, f, 1.), girder(side, g, 1.), girder(side, g, 0.48), girder(side, f, 0.48)];
                self.shape(q, tower);
                self.line([q[0], q[2], q[3], q[1]], 2.6, a(GOLD, 0.74));
                self.line([q[0], q[1]], 3.2, CREAM);
            }
        }
        for level in [0.19, 0.39, 0.93] {
            let beam = [girder(-1., level, 1.2), girder(1., level, 1.2)];
            self.line(beam, 17., tower);
            self.line(beam, 3.3, GOLD);
        }
        let peak = foot - vec2(0., height + 43.);
        self.line([peak, peak + vec2(0., 66.)], 8., tower);
        self.halo(peak, Vec2::splat(75.), a(GOLD, rise(t, 19.9, 20.48)));
        self.dot(peak, 6., CREAM);
        self.wash(vec2(0., water + h * 0.25), vec2(2.2 * w, h * 0.5), ink(0x553751), INK);
        for i in 0..62 {
            let centre = vec2(w * (2. * rnd(i, 47) - 1.) + 15. * (t + i as f32).sin(), water + 0.35 * h * rnd(i, 27));
            self.line([centre, centre + vec2(44. * rnd(i, 71), 0.)], 3.5, a(GOLD, 0.18 + 0.60 * pulse(centre.x, foot.x, span)));
        }
        let f = rise(t, 16.4, 25.95);
        let y = 0.55 - 0.27 * (TAU * f).cos() - 0.51 * rise(f, 0.72, 1.);
        self.bird(vec2(w * (-1.03 + 2.19 * f), h * y), 0.83, 1., 1., 0.16 * (f * TAU).cos());
    }

    fn pasture(&mut self, half: Vec2) {
        self.daylight(half, false);
        let (t, w, h) = (self.t, half.x, half.y);
        for row in 0..4 {
            let top = [ink(0x639990), ink(0x5D905A), ink(0x296C59), ink(0x163C40)][row];
            let (mid, u) = (self.mid, self.u);
            self.out.net(43, 3, &|x, y| {
                let f = row as f32;
                let rim = 0.12 + 0.19 * f + 0.11 * (x * 9. + f * 2.4 + t * (0.16 + f * 0.07)).sin();
                (mid + u * half * vec2(x * 2.2 - 1.1, mix(rim, 1.1, y)), blend(top, INK, y * 0.88))
            });
        }
        let mill = half * vec2(0.74, -0.37);
        self.shape([mill + vec2(-27., 0.), mill + vec2(27., 0.), mill + vec2(73., 0.52 * h), mill + vec2(-70., 0.52 * h)], CREAM);
        self.shape([mill, mill + vec2(29., 0.), mill + vec2(74., 0.52 * h), mill + vec2(15., 0.52 * h)], ink(0xD6A579));
        self.shape([mill - vec2(52., 0.), mill - vec2(0., 104.), mill + vec2(52., 0.)], RUST);
        for i in 0..4 {
            let d = Vec2::angled(t * 0.76 + i as f32 * FRAC_PI_2);
            let p = |x, y| mill + (d * x + d.rot90() * y) * (w * 0.205).min(181.);
            self.line([mill, p(1., 0.)], 7., INK);
            self.shape([p(0.22, 0.), p(0.33, 0.13), p(1., 0.21), p(1., 0.)], ink(0xDA4833));
            self.line([p(0.92, 0.), p(0.92, 0.20)], 7., CREAM);
        }
        self.dot(mill, 21., INK);
        self.dot(mill, 14., GOLD);
        for i in 0..9 {
            let x = w * (-1. + 0.25 * i as f32);
            self.line([vec2(x, 0.26 * h), vec2(x, 0.54 * h)], 22., ink(0x623936));
        }
        for y in [0.32, 0.44] {
            self.line([vec2(-1.1 * w, y * h), vec2(1.1 * w, y * h)], 14., ink(0xAE764A));
        }
        let size = (w / 800.).min(1.0);
        let mut cow = self.local(vec2(-0.62 * w, 0.59 * h), size);
        let milk = ink(0xFFF0CA);
        let patch = ink(0x2F283A);
        cow.halo(vec2(0., 105.), vec2(288., 31.), a(INK, 0.75));
        for x in [-117., -71., 60., 108.] {
            cow.line([vec2(x, -22.), vec2(x, 93.)], 29., milk);
            cow.line([vec2(x, 84.), vec2(x, 102.)], 32., patch);
        }
        let tail = vec2(-199. - 38. * (3. * t).sin(), 9. + 37. * (3. * t).cos());
        cow.line([vec2(-126., -120.), vec2(-189., -97.), tail], 9., patch);
        cow.oval(tail, vec2(15., 24.), patch);
        cow.box_at(vec2(0., -48.), vec2(330., 202.), 84., milk);
        cow.oval(vec2(-88., -80.), vec2(73., 61.), patch);
        cow.oval(vec2(4., -12.), vec2(51., 62.), patch);
        let call = pulse(t, 28.19, 0.12) + pulse(t, 28.66, 0.34) + pulse(t, 29.48, 0.22);
        let head = vec2(144., -118. - 25. * call);
        for side in [-1., 1.] {
            let p = head + vec2(41. * side, -41.);
            cow.shape([p, p + vec2(24. * side, -49.), p + vec2(24. * side, 12.)], GOLD);
            cow.oval(p + vec2(34. * side, 4.), vec2(41., 20.), patch);
        }
        cow.oval(head, vec2(77., 82.), milk);
        cow.dot(head + vec2(-32., -17.), 31., patch);
        for side in [-1., 1.] {
            let p = head + vec2(side * 32., -16.);
            cow.dot(p, 14., INK);
            cow.dot(p + vec2(3., -4.), 5., CREAM);
        }
        let snout = head + vec2(3., 40.);
        cow.oval(snout + vec2(0., 24. + 26. * call), vec2(37., 14. + call * 10.), INK);
        cow.oval(snout, vec2(76., 36.), ink(0xF79082));
        for side in [-1., 1.] {
            cow.oval(snout + vec2(side * 29., -4.), vec2(8., 13.), RUST);
        }
        let roost = vec2(w * 0.75, h * 0.26);
        let land = rise(t, 25.25, 27.1);
        let leave = rise(t, 31., 32.9);
        self.bird(roost + vec2(w * 0.52, -320.) * (1. - land) + vec2(-w * 0.64, -h * 1.62) * leave, 0.84 * size, -1., 1. - land + leave, 0.19 * call);
        self.wash(Vec2::ZERO, half * 2.2, a(INK, 0.75 * rise(t, 30.7, 32.8)), Color32::TRANSPARENT);
    }

    /// Three occupied windows on the first count. On the second count
    /// the lights come back on, one by one, as the eyes of the house.
    fn house(&mut self, half: Vec2, again: bool) {
        let (t, w, h) = (self.t, half.x, half.y);
        let time = t - if again { 74.29 } else { 34.26 };
        let fog = if again { ink(0xB03648) } else { ink(0x296F88) };
        self.wash(Vec2::ZERO, half * 2.2, INK, fog);
        let moon = vec2(w * 0.62, h * (-0.55 + 0.13 * rise(time, 0., 8.)));
        let light = if again { RED } else { ICE };
        self.halo(moon, Vec2::splat(390.), a(light, 0.36));
        self.dot(moon, 129., light);
        for i in 0..55 {
            let p = vec2(w * (2. * rnd(i, 39) - 1.), h * (rnd(i, 15) - 1.));
            self.dot(p, 1. + 2. * rnd(i, 69), a(CREAM, 0.51));
        }
        for side in [-1., 1.] {
            for i in 0..8 {
                let foot = vec2(side * w * (0.32 + i as f32 * 0.105), h * 0.87);
                let height = (0.52 + rnd(i, 49) * 0.72) * h;
                let sway = 0.026 * height * (2.3 * t + i as f32).sin();
                for j in 0..4 {
                    let r = 0.15 * height * (1. - 0.19 * j as f32);
                    let p = foot - vec2(0., 0.23 * j as f32 * height);
                    self.shape([p - vec2(r, 0.), p + vec2(sway, -height * 0.48), p + vec2(r, 0.)], blend(INK, fog, 0.20 - 0.04 * j as f32));
                }
            }
        }
        self.oval(vec2(0., 1.08 * h), vec2(1.38 * w, 0.44 * h), INK);
        let shrink = 1.04 - 0.17 * rise(time, -1.5, 6.7);
        let counts = self.cues.count;
        let centre = vec2(0., 0.832 * h);
        let scale = shrink * (w / 648.).min(1.0);
        let mut house = self.local(centre, scale);
        house.box_at(vec2(0., -213.), vec2(765., 426.), 4., ink(0x181729));
        for i in 0..16 {
            let y = -24. - 24. * i as f32;
            house.line([vec2(-381., y), vec2(381., y)], 2.1, a(fog, 0.36));
        }
        house.box_at(vec2(240., -567.), vec2(75., 230.), 3., INK);
        house.shape([vec2(-467., -395.), vec2(-325., -566.), vec2(325., -566.), vec2(467., -395.)], INK);
        house.line([vec2(-467., -395.), vec2(-325., -566.), vec2(325., -566.), vec2(467., -395.)], 5., a(light, 0.6));
        house.shape([vec2(-272., -368.), vec2(0., -755.), vec2(272., -368.)], ink(0x201D32));
        house.line([vec2(-277., -378.), vec2(0., -763.), vec2(277., -378.)], 28., INK);
        house.line([vec2(0., -777.), vec2(280., -390.)], 6., light);
        let bird = vec2(mix(-0.84, 0.84, rise(time, -1.75, 6.95)) * w, h * (0.77 - 0.067 * (1.85 * time).sin()));
        for (i, x) in [-244., 0., 244.].into_iter().enumerate() {
            let p = vec2(x, -168.);
            let count = counts[i];
            let lit = if again { count } else { 1. - count };
            house.halo(p, vec2(195., 209.), a(if again { RED } else { GOLD }, 0.38 * lit));
            house.box_at(p, vec2(152., 212.), 4., INK);
            house.box_at(p, vec2(129., 190.), 3., blend(ink(0x15192B), if again { RUST } else { GOLD }, lit));
            if again {
                if count > 0. {
                    house.eye(p, 57. * count, (bird - centre) / scale, 1., count);
                }
            } else {
                house.oval(p + vec2(0., 66.), vec2(48., 34.), INK);
                house.dot(p + vec2(9. * (time * 1.3).sin(), 24.), 25., INK);
                house.line([p - vec2(0., 94.), p + vec2(0., 94.)], 8., INK);
                house.line([p - vec2(68., 0.), p + vec2(68., 0.)], 9., INK);
            }
            house.line([p + vec2(-85., 105.), p + vec2(85., 105.)], 9., a(light, 0.42));
        }
        self.bird(bird, 0.64, 1., 1., 0.08 * time.sin());
    }

    fn lock(&mut self, half: Vec2) {
        let (t, w, h) = (self.t, half.x, half.y);
        self.wallpaper(half, 0.88);
        self.wash(vec2(0., 0.93 * h), vec2(w * 2.2, 0.41 * h), ink(0x421A2E), INK);
        // The door is seen edge-on as the bird approaches it. Project its
        // panels onto the same hinge so the vanishing edge stays attached.
        let left = -0.939 * w;
        let width = w * 0.44;
        let y = 0.73 * h;
        let shut = rise(t, 57.43, 58.86);
        let frame = vec2(left + width * 0.5, -0.02 * h);
        self.halo(frame, vec2(w * 0.64, h * 1.42), a(ICE, 0.47 * (1. - shut)));
        self.box_at(frame, vec2(width + 49., 1.5 * h + 55.), 4., INK);
        self.wash(frame, vec2(width, 1.5 * h), TEAL, CREAM);
        let angle = (1. - shut) * 1.37;
        let panel = |x: f32, v: f32| {
            let perspective = 1. / (1. + x * 0.33 * angle.sin());
            vec2(left + width * x * angle.cos() * perspective, (-0.02 + (v - 0.5) * 1.5 * perspective) * h)
        };
        for (x, y, dx, dy, colour) in [
            (0., 0., 1., 1., 0x531F34),
            (0.06, 0.04, 0.88, 0.92, 0x984038),
            (0.082, 0.053, 0.836, 0.894, 0x582131),
            (0.15, 0.09, 0.7, 0.39, 0x301731),
            (0.15, 0.58, 0.7, 0.32, 0x301731),
        ] {
            self.shape([panel(x, y), panel(x + dx, y), panel(x + dx, y + dy), panel(x, y + dy)], ink(colour));
        }
        let knob = panel(0.82, 0.526);
        self.dot(knob, 27., INK);
        self.dot(knob - vec2(2., 5.), 22., GOLD);
        let turn = pulse(t, 61.5, 0.61) + pulse(t, 62.9, 0.54);
        self.line([knob, knob + Vec2::angled(PI - 0.47 * turn) * width * 0.26], 13., GOLD);
        for (i, v) in [0.19, 0.34, 0.78].into_iter().enumerate() {
            let engaged = spring(t - 58.91 - 0.42 * i as f32, 0.53, 0.56);
            let end = panel(0.90, v);
            let bolt = end - vec2(width * (0.27 - 0.25 * engaged), 0.);
            self.box_at(end, vec2(width * 0.38, 63.), 6., INK);
            self.box_at(bolt, vec2(width * 0.46, 31.), 5., blend(GOLD, RED, 0.47 * engaged));
            self.line([bolt - vec2(width * 0.22, 8.), bolt + vec2(width * 0.22, -8.)], 3.6, CREAM);
            self.box_at(end, vec2(25., 58.), 5., RUST);
            self.dot(end - vec2(0., 14.), 5., GOLD);
        }
        let retreat = rise(t, 58.76, 62.3);
        let bird = vec2(w * (0.67 - 1.19 * rise(t, 57., 58.8) + 1.08 * retreat), y - 104. * pulse(t, 58.77, 0.37));
        self.halo(vec2(bird.x, y), vec2(138., 22.), a(INK, 0.95));
        self.bird(bird, 0.8 + 0.24 * retreat, -1., 1. - retreat, 0.25 * turn);
        let spot = vec2(0.75 * w, -0.22 * h);
        self.cable([vec2(w * 1.2, -h), vec2(w * 0.53, -h), spot + vec2(136., -120.), spot], 33., RUST);
        self.horn(spot, (0.176 * w).min(186.), bird, 0.92);
    }

    fn bedroom(&mut self, half: Vec2) {
        let (t, w, h) = (self.t, half.x, half.y);
        self.wallpaper(half, 0.98);
        self.window(vec2(-0.63 * w, -0.45 * h), 0.196 * w.min(940.), 1.);
        let bed = half * vec2(0.44, 0.65);
        let size = (w / 874.).min(1.12);
        let dark = rise(t, 67., 72.6);
        let bird = bed + vec2(0.21 * w, -94. * size);
        self.lamp(half * vec2(0.68, -0.57), -1.1 * h, 0.9 * (1. - dark));
        let bedstead = &mut self.local(bed, size);
        bedstead.halo(vec2(0., 121.), vec2(564., 56.), a(INK, 0.9));
        for side in [-1., 1.] {
            let post = vec2(381. * side, if side < 0. { -130. } else { -320. });
            bedstead.line([post, vec2(post.x, 121.)], 29., ink(0x713C31));
            bedstead.dot(post, 23., GOLD);
        }
        bedstead.box_at(vec2(0., -21.), vec2(751., 137.), 43., ink(0x86AEB8));
        bedstead.oval(vec2(204., -108.), vec2(155., 61.), CREAM);
        bedstead.line([vec2(-398., 43.), vec2(398., 43.)], 41., ink(0x6E3939));
        self.bird(bird, 0.93 * size, -1., 0., -0.21 + 0.44 * rise(t, 68., 69.));
        let (mid, u) = (self.at(bed), self.u * size);
        self.out.net(35, 7, &|x, y| {
            let pleat = (x * 47. + y).cos();
            let lit = (0.57 + pleat * 0.13) * (1. - y * 0.76);
            (mid + vec2(-361. + 591. * x, mix(-125. - 19. * (x * 13. + 2.1 * t).sin(), 57., y)) * u, blend(INK, TEAL, lit))
        });
        for i in 0..9 {
            let at = bed + vec2(-338. + i as f32 * 64., -61.) * size;
            self.shape([at + vec2(-12., 0.), at + vec2(0., -19.), at + vec2(12., 0.), at + vec2(0., 19.)], a(ICE, 0.53));
        }
        let reach = rise(t, 66.8, 71.8);
        let horn = vec2(w * (-1.46 + 0.75 * reach), h * (0.49 - 0.46 * reach) + 27. * t.sin());
        self.cable([vec2(-0.23 * w, 1.2 * h), vec2(-1.28 * w, 0.83 * h), vec2(-0.21 * w, 0.3 * h), horn], 68., RUST);
        self.horn(horn, (0.21 + 0.09 * rise(t, 71.1, 72.4)) * w.min(1000.), bird, 1.);
        self.wash(Vec2::ZERO, 2.2 * half, a(INK, 0.52 * dark), a(INK, 0.06 * dark));
    }

    /// Travel between successive door frames. The flight accelerates down
    /// the hall. A frame only wraps once it is entirely behind the camera.
    fn passage(&mut self, half: Vec2) {
        let (t, w, h) = (self.t, half.x, half.y);
        let elapsed = t - 81.5;
        let z = elapsed * (0.25 + elapsed * 0.012);
        let vanish = half * vec2(0.09 * (0.77 * elapsed).sin(), -0.07 + 0.05 * (1.1 * elapsed).cos());
        let p = |x, y, d| vanish + (half * vec2(x, y) - vanish) * d;
        let bird = half * vec2(0.64 * (elapsed * 0.94).sin(), 0.779 + 0.062 * (elapsed * 2.44).sin());
        self.wash(Vec2::ZERO, half * 2.2, ink(0x060B1B), ink(0x8F2738));
        self.halo(vanish, half, a(RED, 0.54));
        for side in [-1., 1.] {
            self.shape([vanish, p(side, -1., 1.3), p(side, 1., 1.3)], ink(0x171427));
            for i in 0..7 {
                self.line([vanish, p(side * i as f32 / 6., 1., 1.35)], 2.3, a(RED, 0.49));
            }
        }
        for j in (0..12).rev() {
            let depth = j as f32 - z.rem_euclid(1.);
            let d = 2.08 / (depth + 1.68);
            let fade = rise(d, 0.15, 0.31) * rise(d, 1.65, 1.19);
            let edge = blend(ink(0x4C253A), RED, 0.49 * fade);
            if d > 1.94 {
                continue;
            }
            self.line([p(-1., 1., d), p(1., 1., d)], 16. * d, a(INK, fade));
            let portal = [p(-1., 1., d), p(-1., -0.68, d), p(-0.74, -1., d), p(0.74, -1., d), p(1., -0.68, d), p(1., 1., d)];
            self.line(portal, 104. * d, a(INK, fade));
            self.line(portal, 12. * d, a(edge, fade));
            for side in [-1., 1.] {
                let at = p(side * 0.83, -0.18, d);
                let r = w.min(961.) * 0.121 * d;
                let open = rise(d, 0.49, 0.72) * rise(d, 1.37, 1.06);
                if open > 0. {
                    self.halo(at, Vec2::splat(1.95 * r), a(RED, open * 0.41));
                    self.eye(at, r * open, bird, 1., open);
                }
            }
            let light = p(0., -0.84, d);
            self.halo(light, vec2(221., 103.) * d, a(RED, 0.5 * fade));
            self.oval(light, vec2(94., 13.) * d, a(CREAM, 0.81 * fade));
        }
        self.halo(vec2(bird.x, 0.86 * h), vec2(217., 49.), a(INK, 0.75));
        self.bird(bird, 0.84 + 0.18 * rise(t, 82., 96.), -1., 1., 0.22 * (elapsed * 1.78).sin());
    }

    fn lure(&mut self, half: Vec2) {
        let (t, w, h) = (self.t, half.x, half.y);
        let curtain = rise(t, 97.1, 100.2);
        let lift = rise(t, 102.2, 104.6);
        self.wash(Vec2::ZERO, half * 2.2, INK, ink(0x51132A));
        for side in [-1., 1.] {
            let (mid, u) = (self.mid, self.u);
            self.out.net(65, 12, &|x, y| {
                let fold = (x * 34. + 2. * y).sin();
                let reach = mix(0.22 + 0.18 * y, 0.74 + 0.14 * y, curtain) + 0.075 * (y * PI).sin();
                let point = vec2(side * mix(reach, 1.14, x), 2.2 * y - 1.1);
                (mid + half * point * u, blend(ink(0x260D23), ink(0xBA3034), (0.54 + 0.43 * fold) * (1. - 0.73 * y)))
            });
        }
        self.oval(vec2(0., 0.95 * h), vec2(1.1 * w, 0.33 * h), INK);
        self.lamp(half * vec2(-0.51, -0.66), -1.08 * h, 0.85);
        let friend = vec2(-0.59 * w, h * (0.69 - 0.17 * lift) + 13. * (t * 4.).cos());
        let size = (w / 755.).min(1.04);
        self.strings(friend, size, 1., -h * 1.15, 1.);
        let head = self.bird(friend, size, 1., 0.21 * lift, 0.12 * (4. * t).cos());
        let change = rise(t, 101., 102.5);
        if change > 0. {
            self.eye(head, 21. * size * change, vec2(w, head.y), 1., change);
        }
        let step = rise(t, 97.2, 103.4);
        let hop = (step * PI * 4.).sin().abs();
        let visitor = vec2(w * mix(0.85, 0.10, step), 0.76 * h - hop * 39.);
        self.halo(vec2(visitor.x, 0.77 * h), vec2(160., 28.), a(GOLD, 0.31));
        self.bird(visitor, 1.06 * size, -1., 0.23 * hop, -0.14);
    }

    fn cage(&mut self, base: Vec2, r: f32) {
        let centre = base - vec2(0., r * 1.63);
        self.line([centre - vec2(0., r), centre - vec2(0., 1900.)], 7., INK);
        self.rim(centre - vec2(0., 1.11 * r), Vec2::splat(0.14 * r), 6., GOLD);
        self.oval(base, vec2(r * 1.05, 24.), RUST);
        for i in -4..=4 {
            let x = i as f32 / 4.0;
            let path: [Vec2; 14] = std::array::from_fn(|j| {
                let angle = j.min(12) as f32 * FRAC_PI_2 / 12.;
                if j == 13 {
                    base + vec2(x * r, 16. * (1.0 - x * x))
                } else {
                    centre + vec2(x * angle.sin(), -angle.cos()) * r
                }
            });
            self.line(path, 9.0, INK);
            self.line(path.map(|p| p - vec2(2., 0.)), 3.2, GOLD);
        }
        for y in [0., 1.63] {
            self.rim(base - vec2(0., y * r), vec2(r, 16.), 6., GOLD);
        }
    }
}
