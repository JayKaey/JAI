//! The golden spiral unwinds into a line. The water surface is a two-sided
//! refractive plane shared by the cavern and the coral garden below it.
use super::*;

impl Shot<'_> {
    pub(super) fn lake(&mut self) {
        let t = self.t;
        let line = if self.again { 27 } else { 12 };
        let blue = s(t, 76.16, 76.94);
        let rise = s(t, 77.78, 79.48);
        let breach = 78.692;
        let last = s(t, 80.34, 82.48);
        self.lens(curve(
            t,
            &[
                (75.58, [0., 27., 0.8, 0., 0., 0., 50., 0.]),
                (76.03, [2.32, 4.35, 12.76, 0., 0.2, 0., 51., 5.]),
                (76.54, [0.81, -3.52, 8.84, 0., -2.69, 0., 49., 3.]),
                (77.37, [-0.53, -5.96, 9.28, 0., -4.34, 0., 51., -4.]),
                (77.98, [0., -5.24, 7.37, 0., -3.85, 0., 52., 0.]),
                (78.42, [-0.24, -2.66, 5.69, 0., -1.28, 0., 56., 3.]),
                (breach, [-0.3, -0.125, 5.38, 0., 0.73, 0., 55., 1.]),
                (79.08, [-0.1, 0.65, 5.84, 0.08, 1.36, 0., 51., 0.]),
                (79.74, [0., 1.02, 6.9, 0., 1.94, -0.93, 52., -2.]),
                (80.53, [0., 1.13, 5.41, 0., 2.15, -1.62, 48., 0.]),
                (81.46, [0., 1.48, 3.54, 0., 2.26, -1.7, 46., 0.]),
                (82.52, [0., 1.53, 2.77, 0., 2.19, -1.7, 47., 0.]),
                (83.85, [0., 1.27, 2.51, 0., 1.67, -1.64, 49., 0.]),
                (85.62, [0., 1.02, 3.83, 0., 0.21, 0., 55., 0.]),
                (86.23, [0., 1.8, 4.4, 0., 0.22, 0., 54., 0.]),
            ],
        ));
        self.sun(0.81);
        self.night(1. - blue + blue * rise * if self.again { 0.72 } else { 0.14 });
        let water = blue * (1. - s(t, 78.5, 78.94));
        self.f.sky.ambient = lerp(self.f.sky.ambient, [0.87, 1.39, 1.52], water);
        self.f.sky.fog = lerp(self.f.sky.fog, [0.035, 0.247, 0.54], water);
        self.f.sky.fog_density = mix(0.003, 0.006, blue) + water * 0.042;
        self.f.sky.beams = blue * (0.69 + 0.97 * water);
        self.f.sky.sun = lerp(self.f.sky.sun, [-0.36, 0.84, -0.79], water);
        self.f.sky.sun_light = lerp(self.f.sky.sun_light, [5.3, 6.1, 6.5], water);
        self.f.post.bloom = 0.78;
        self.f.post.vignette = mix(0.4, 0.72, last);
        self.f.post.aperture = (0.16 + rise * 0.09) * (1. - s(t, 80.42, 81.29));
        self.f.post.exposure = 1. + water * 0.33 - last * 0.39;
        self.f.post.saturation = 1.09 - last * 0.43;
        self.set(Set::Reef, Affine::ID, blue);
        if blue > 0. {
            self.f.water = Some(-0.125);
            if self.f.camera.eye[1] < -0.125 {
                self.f.sky.under = Some(-0.125);
            }
        }
        let pos = curve(
            t,
            &[
                (75.58, [0., 4., 0.]),
                (76.03, [0., 0.2, 0.]),
                (76.54, [0., -2.51, 0.]),
                (77.37, [0., -4.52, 0.]),
                (77.98, [0., -3.79, 0.]),
                (78.53, [-0.43, -0.63, 0.]),
                (78.94, [-1.28, 1.17, -0.12]),
                (79.23, [-1.52, 1.77, -0.36]),
                (79.63, [-2.69, 3.25, -0.84]),
                (80.03, [-4.87, 4.87, -1.66]),
            ],
        );
        let angle = TAU * s(t, 76.23, 76.91);
        let size = curve(t, &[(75.58, [5.89]), (76.24, [2.52]), (77.41, [1.64]), (78.67, [0.96]), (79.96, [0.54])])[0];
        let m = place(pos, [-HALF * s(t, 76.29, 75.58), angle, -0.18 * rise], size);
        let a = s(t, 79.92, 79.31);
        self.heart(m, a, t >= 76.91);
        self.bind(m, s(t, 77.27, 76.47), 0.48 * (t - 75.58));
        for (j, y) in [(7, 0.45), (8, 0.09), (9, -0.28)] {
            let at = offset(m, [0., y, 0.67]);
            self.print(
                &self.film.song.word(line, j).to_lowercase(),
                Type::Book,
                at,
                0.85,
                Ink::dye([0.052, 0.21, 0.95], span(t, beat(12, j) - 0.25, beat(12, j), 76.16, 76.44)),
            );
        }
        for (i, j, start, end) in [(line, 10, 76.67, 77.46), (line + 1, 0, 77.28, 79.51)] {
            let at = offset(m, [0., 0.04, 0.42]);
            self.print(
                &self.film.song.word(i, j).to_lowercase(),
                Type::Script,
                at,
                1.36,
                Ink::dye([0.075, 0.015, 0.186], span(t, start, start + 0.18, end - 0.19, end)),
            );
        }
        self.sign(line + 1, 1..3, self.facing(add(pos, [0., -1.49, 0.])), 1.71, Type::Didone, WHITE, span(t, 77.84, 78.16, 78.43, 78.86));
        let fae = curve(
            t,
            &[(76.88, [2.3, 1.17, -1.]), (78.84, [1.22, 0.45, -0.46]), (79.38, [1.16, 0.71, -0.58]), (80.47, [0., 1.32, -1.83]), (81.79, [0., 1.18, -1.86])],
        );
        let vanish = span(t, 77.71, 78.43, 81.03, 81.96);
        let mut pose = Pose::float(t);
        let pull = span(t, 77.49, 78.75, 79.12, 80.);
        pose.arms[0] = [-1.48 - pull * 0.77, -0.28, -0.66];
        let reel = place(fae, [0., -0.41 * pull, 0.], 1.14);
        let hand = self.player(Actor::Fae, reel, pose, vanish);
        if self.again {
            self.wings(reel, 0.41 + 0.18 * last, vanish, None);
        }
        if t >= 76.55 && t < 80.19 {
            let cast = span(t, 76.55, 77.06, 79.68, 80.19);
            let rod = place(add(hand, [-0.57, 0.5, 0.]), [0., PI, 0.17], 1.);
            self.tile(rod, "item/fishing_rod_cast", 1.82, 1.82, 0.15, cast);
            let tip = rod.apply([0.73, 0.56, 0.]);
            let hook = m.apply([0., 0.52, 0.]);
            let bow = 0.37 * (1. - pull);
            let line_at = |u: f32| add(lerp(tip, hook, u), [0., -bow * (PI * u).sin(), 0.]);
            for i in 0..15 {
                self.rod(line_at(i as f32 / 15.), line_at((i + 1) as f32 / 15.), 0.015 * cast, "block/gold_block", 4.6);
            }
            self.tile(self.facing(hook), "entity/fishing/fishing_hook", 0.31, 0.31, 0.38, cast);
        }
        if water > 0.001 && !self.warming {
            self.school(water);
            for j in 0..143 {
                let v = (rand(j, 119) + t * 0.21).fract();
                let p = [rand(j, 1194) * 18. - 9., v * 9.6 - 10., rand(j, 234) * 10. - 4.25];
                self.sprite("particle/bubble", p, 0.032 + rand(j, 236) * 0.11, 0., ICE, water * 0.86, true);
            }
        }
        self.scatter([-0.54, -0.12, 0.05], t - 78.51, 4.74, WHITE, true);
        self.scatter([-1.41, -0.12, -0.1], t - 78.68, 2.56, ICE, true);
        self.f.post.flash = rgba([0.5, 0.91, 1.], 0.25 * span(t, 78.5, breach, 78.72, 78.99));
        self.relief(
            &self.film.song.word(line + 1, 3).to_lowercase(),
            Type::Mine,
            "block/mossy_stone_bricks",
            place([0., 1.27, -5.42], [0., 0., 0.014], 1.),
            8.6,
            1.12,
            span(t, 78.51, 79.13, 82.74, 84.43),
        );
        self.lamp([0., 1.1, -3.47], scale([1., 0.89, 0.52], span(t, 78.62, 79.13, 81.31, 83.5) * 10.4), 4.7);
        self.absence(line + 1, fae);
    }

    fn absence(&mut self, line: usize, fae: V3) {
        let t = self.t;
        if t < 80.39 {
            return;
        }
        let a = span(t, 80.66, 81.54, 82.69, 84.14);
        self.reach(a, 0.07 * (t * 2.9).sin());
        self.scatter(fae, t - 80.83, 2.53, [1., 0.66, 0.21], false);
        self.scatter(add(fae, [0., 0.64, 0.]), t - 81.18, 1.65, [1., 0.86, 0.56], false);
        self.lamp(add(fae, [0., 1.33, 0.21]), scale(GOLD, 7.44 * span(t, 80.76, 81.15, 81.25, 81.85)), 3.1);
        for (k, y, w) in [(4, 3.12, 0.77), (5, 2.56, 0.76), (6, 2.04, 1.65), (7, 1.49, 1.04)] {
            let at = self.facing([0., y, -1.59]);
            let start = beat(13, k);
            let opacity = span(t, start - 0.18, start + 0.08, 82.88 + (k - 4) as f32 * 0.15, 83.43 + (k - 4) as f32 * 0.15);
            self.print(&self.film.song.word(line, k).to_lowercase(), Type::Mine, at, w, Ink::lit(scale(WHITE, 2.08), opacity));
        }
    }

    /// The small tropical fish's body and tail use the client's two superposed
    /// 32-pixel sheets. The tail has its own joint and beats across the body axis.
    fn school(&mut self, alpha: f32) {
        let time = self.f.time;
        for i in 0..18 {
            let rate = 0.69 + rand(i, 18);
            let x = (time * rate + rand(i, 102) * 18.).rem_euclid(18.) - 9.;
            let dir = if i % 2 == 0 { 1. } else { -1. };
            let at = [x * dir, -4.1 - rand(i, 79) * 5.1 + 0.3 * (time + i as f32).sin(), -4.58 + rand(i, 341) * 5.03];
            let m = place(at, [0., -dir * HALF, 0.1 * (time * 3. + i as f32).cos()], 0.07 + rand(i, 211) * 0.071);
            for (file, col) in [("entity/fish/tropical_a", [1., 0.54, 0.11]), ("entity/fish/tropical_a_pattern_2", if i % 2 == 0 { WHITE } else { ICE })] {
                let layer = self.film.pack.big(file);
                let base = Vertex { layer, overlay: NONE, tint: props::coloured(col, alpha), flags: flag::BIG, light: [255, 255, 36, 0], ..Vertex::default() };
                let uv = |x: f32, y: f32, w: f32, h: f32| Some(FaceTex { layer, uv: [x, y, x + w, y + h].map(|u| u / 32.) });
                let faces = [uv(0., 6., 6., 3.), uv(8., 6., 6., 3.), uv(6., 0., 2., 6.), uv(8., 0., 2., 6.), uv(14., 6., 2., 3.), uv(6., 6., 2., 3.)];
                let r = if file.ends_with("_2") { 1.023 } else { 1. };
                self.f.live[1].cuboid([-r, -1.5 * r, -3. * r], [r, 1.5 * r, 3. * r], &faces, base, &m);
                let tail = offset(m, [0., 0., 3.]).then_inner(&Affine::turn(1, 0.56 * (time * 10. + i as f32).sin()));
                let q = [[0., 1.5, 0.], [0., 1.5, 4.], [0., -1.5, 4.], [0., -1.5, 0.]].map(|p| tail.apply(p));
                self.f.live[1].both(q, [[0.125, 0.125], [0.25, 0.125], [0.25, 0.219], [0.125, 0.219]], base);
            }
        }
    }
}
