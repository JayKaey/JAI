//! The lovers' village stands on the paper. It recedes into a tiny pop-up as the
//! lens pulls away, then the paper tears and the same lens drops through the binding.
use super::*;

impl Shot<'_> {
    pub(super) fn story(&mut self) {
        let t = self.t;
        let line = if self.again { 24 } else { 9 };
        let library = s(t, 57.68, 59.27);
        let tunnel = s(t, 62.06, 63.84);
        self.lens(curve(
            t,
            &[
                (55.65, [0., 2.9, 8.8, 0., 2.75, 0., 49., 0.]),
                (56.68, [-0.45, 3.8, 12.6, 0., 2.9, 0., 51., -2.]),
                (57.78, [0.37, 4.7, 22., 0., 3.2, 0., 54., 2.]),
                (58.35, [0.1, 7.3, 25.9, 0., 2.6, 0., 52., 0.]),
                (59.6, [0., 12.5, 12., 0., 0.5, 0., 49., 0.]),
                (60.79, [0.25, 13.2, 8., 0., 0.92, 0., 52., -1.6]),
                (61.76, [-0.7, 13.6, 6.8, 0., 0.75, 0., 51., 3.]),
                (62.64, [0., 9.2, 2.4, 0., -0.8, 0., 53., 0.]),
                (63.41, [0., 2.4, 0.64, 0., -5., 0., 62., -15.]),
                (64.25, [0., -9.2, 0.6, 0., -17.4, 0., 64., -78.]),
                (64.87, [0., -15.15, 0.65, 0., -24., 0., 57., -96.]),
                (65.26, [0., -16.5, 0.57, 0., -24., 0., 50., -35.]),
                (65.85, [0., -17., 0.6, 0., -24., 0., 48., 0.]),
            ],
        ));
        self.sun(0.74);
        self.night(if self.again { 0.72 + 0.28 * tunnel } else { tunnel });
        self.f.sky.ambient = lerp(self.f.sky.ambient, [0.88, 0.75, 0.61], library * (1. - tunnel));
        self.f.sky.sun = lerp([0.81, 0.75, -0.5], [1., 0.43, 0.12], library);
        self.f.sky.fog_density *= 1. - library * 0.68;
        self.f.post.bloom = 0.76;
        self.f.post.aperture = 0.21 + 0.24 * span(t, 57.88, 58.55, 59.09, 59.65);
        if t < 60.22 {
            let retract = s(t, 57.69, 59.73);
            let v = place([0., 0.57 * retract, 0.], [0., 0.043 * (t - 55.65) * retract, 0.], 1. - 0.965 * retract);
            let vanish = s(t, 59.84, 59.22);
            if t < 56.12 {
                self.dawn();
            } else {
                self.set(if self.again { Set::Ruins } else { Set::Village }, v, vanish);
            }
            self.heart(v.then_inner(&place([0., 3., -1.8], [0., 0., 0.], 3.75)), vanish, self.again);
            let hover = 0.17 * (2.5 * (t - 55.65)).sin();
            for (who, d) in [(Actor::Hero, -1.), (Actor::Fae, 1.)] {
                let center = [0.86 * d, 1.08 + hover, 0.];
                let m = v.then_inner(&place(center, [0., -1.06 * d, -0.05 * d], 1.));
                let mut pose = Pose::float(t);
                pose.arms[0] = [-1.28, 0., -0.11];
                pose.arms[1] = [-1.49, 0., 0.23];
                self.player(who, m, pose, vanish);
                if who == Actor::Fae {
                    self.wings(m, 0.32 + 0.21 * s(t, 55.65, 56.65), vanish, None);
                }
            }
            self.title_script(line - 1, span(t, 54.54, 54.94, 56.84, 57.4), 1.);
            self.scatter([0., 2.8, 0.3], t - 55.29, 8.1, [0.95, 0.82, 1.], false);
            self.petals([0., 3., 3.], 8., span(t, 55.66, 56.02, 57.82, 58.49));
            for i in 0..73 {
                let a = (rand(i, 356) + t * 0.28).fract();
                let p = v.apply([(rand(i, 833) - 0.5) * 7., a * 6., rand(i, 189) * 3. - 1.4]);
                self.sprite(
                    "particle/heart",
                    p,
                    0.16 + rand(i, 417) * 0.23,
                    0.2 * i as f32,
                    [2., 1.3, 1.6],
                    (PI * a).sin() * span(t, 55.65, 56., 57.82, 58.58),
                    false,
                );
            }
            for (j, p, w, face) in [
                (0, [0., 1.69, 5.48], 5.12, Type::Heavy),
                (1, [0., 1.66, 9.3], 5.61, Type::Script),
                (2, [0., 2.42, 3.54], 3.72, Type::Serif),
                (3, [0., 1.28, 4.78], 2.17, Type::Serif),
            ] {
                let start = beat(9, j);
                let a = if j < 2 { span(t, start - 0.68, start - 0.11, start + 0.23, start + 0.65) } else { span(t, start - 0.55, start - 0.17, 59.41, 59.66) };
                let text = self.film.song.word(line, j);
                let text = if j != 1 { text.to_uppercase() } else { text.to_lowercase() };
                let pt = add(p, [0., (1. - a) * -0.44, 0.]);
                let m = self.facing(pt);
                self.print(&text, face, m, w, Ink::lit([1., 0.84, 0.62], a).pen(s(t, start - 0.58, start)));
            }
        }
        let desk = library * s(t, 64.12, 63.05);
        let height = -22. * (1. - library).powi(2);
        self.set(Set::Desk, Affine::at([0., height, 0.]), if desk > 0. { 1. } else { 0. });
        if desk > 0. {
            for x in [-6., 6.] {
                self.lamp([x, 2.3, -4.], scale([2.6, 1.69, 0.68], desk), 9.);
            }
            self.book(1., s(t, 61.68, 62.89), 1.);
            let cover = span(t, 59.42, 59.72, 59.98, 60.24);
            let title = self.film.song.phrase(line, 4, 6);
            let m = place([0., 1.07, 2.93], [-1.06, 0., 0.], 1.);
            self.print(&title, Type::Didone, m, 5.11, Ink::lit([1., 0.58, 0.17], cover).pen(s(t, 59.3, 59.73)));
            self.popup(line + 1);
        }
        if t > 61.51 {
            self.well(line + 1);
        }
    }

    /// Tear the paper in intact strips. The boards and map move at the same torn edge.
    pub(super) fn book(&mut self, open: f32, hole: f32, alpha: f32) {
        if alpha < 0.005 {
            return;
        }
        let layer = self.film.pack.big("entity/enchantment/enchanting_table_book");
        let paper = self.film.pack.big("map/map_background");
        let lift = if self.f.time >= 175. { -18. * s(self.f.time, 179., 176.27).powi(2) } else { -22. * s(self.t, 59.27, 57.68).powi(2) };
        for d in [-1., 1.] {
            let turn = if d > 0. { (1. - open) * PI } else { 0. };
            let m = place([0., lift + 0.26 + if d > 0. { 0.78 * (1. - open) } else { 0. }, 0.], [0., 0., d * 0.055 + turn], 1.);
            let center = offset(m, [d * 3.23, 0., 0.]);
            let top = offset(center, [0., 0.22, 0.]).then_inner(&Affine::turn(0, -HALF));
            if !self.warming {
                let base =
                    Vertex { overlay: NONE, flags: flag::BIG, layer, tint: props::coloured(WHITE, alpha), light: [255, 254, 108, 0], ..Vertex::default() };
                let cover = [Some(FaceTex { layer, uv: [1. / 64., 1. / 32., 6. / 64., 9. / 32.] }); 6];
                let pages = [Some(FaceTex { layer, uv: [2. / 64., 12. / 32., 6. / 64., 17. / 32.] }); 6];
                // Each strip retains its own paper coordinates as the binding rips.
                // The tunnel can be seen through the pages, the boards and the table.
                let strips = if hole > 0. { 42 } else { 1 };
                let mesh = &mut self.f.live[1];
                for j in 0..strips {
                    let v = j as f32 / strips as f32;
                    let step = 1. / strips as f32;
                    let z = 2. * v + step - 1.;
                    let edge = hole * (3.92 * (1. - z.abs().powi(4)).max(0.).powf(0.25) + 0.29 * rand(j, 88));
                    let (lo, hi) = if d < 0. { (-3.23, 3.23 - edge) } else { (-3.23 + edge, 3.23) };
                    mesh.cuboid([lo, -0.24, 4.38 * (z - step)], [hi, -0.06, 4.38 * (z + step)], &cover, base, &center);
                    let (l, r) = (lo + 0.09, hi - 0.09);
                    mesh.cuboid([l, -0.06, 4.23 * (z - step)], [r, 0.21, 4.23 * (z + step)], &pages, base, &center);
                    let uv = [[l, v], [r, v], [r, v + step], [l, v + step]].map(|[x, y]| [x / 6.28 + 0.5, y]);
                    let p = uv.map(|[x, y]| top.apply([(x - 0.5) * 6.28, (0.5 - y) * 8.46, 0.]));
                    mesh.both(p, uv, Vertex { layer: paper, ..base });
                }
                for z in [-4.26, 4.26] {
                    self.block(offset(center, [d * 2.85, -0.108, z]), [0.39, 0.104, 0.16], "block/gold_block", 0.76);
                }
            }
            if turn < HALF && hole < 0.95 {
                for j in 0..17 {
                    if (6..11).contains(&j) {
                        continue;
                    }
                    let line = (j + if d > 0. { 6 } else { 0 }) % 9;
                    let prose = self.film.song.phrase(line, 0, score::count(line));
                    let text = offset(top, [0., 3.41 - j as f32 * 0.425, 0.017]);
                    self.print(&prose, Type::Book, text, 4.93, Ink::dye([0.11, 0.048, 0.023], 0.64 * alpha * s(hole, 0.81, 0.19)));
                }
            }
        }
        if hole < 0.95 {
            self.block(place([0., 0.16 + lift, 0.], [0.; 3], 1.), [0.123 * (1. - hole), 0.17, 4.42 * (1. - hole)], "block/gold_block", 0.85);
            self.block(place([0.39, 0.55 + lift, 3.87 + 0.65 * hole], [0.; 3], 1.), [0.14, 0.024, 0.96 * (1. - hole)], "block/red_wool", 0.08);
        }
    }

    /// A page bends progressively from its spine. Integrating a tangent of fixed
    /// length across the paper keeps its outer edge from stretching as it turns.
    pub(super) fn leaf(&mut self, amount: f32) {
        if self.warming || !(0.001..0.999).contains(&amount) {
            return;
        }
        let layer = self.film.pack.big("map/map_background");
        let base = Vertex { layer, overlay: NONE, flags: flag::BIG, tint: [255; 4], light: [255, 255, 125, 0], ..Vertex::default() };
        let mut a = [0., 0.56, 0.];
        for i in 0..40 {
            let u = i as f32 / 40.;
            let theta = mix(0.066, PI - 0.066, amount) + (0.58 - u) * (PI * amount).sin() * 0.97;
            let b = add(a, [theta.cos() * 0.157, theta.sin() * 0.157, 0.]);
            let p = [add(a, [0., 0., -4.1]), add(b, [0., 0., -4.1]), add(b, [0., 0., 4.1]), add(a, [0., 0., 4.1])];
            self.f.live[1].both(p, [[u, 0.], [u + 0.025, 0.], [u + 0.025, 1.], [u, 1.]], base);
            a = b;
        }
    }

    fn popup(&mut self, line: usize) {
        let t = self.t;
        let turn = s(t, 60.48, 60.87);
        let flip = s(t, 61.6, 62.01);
        self.leaf(turn);
        self.leaf(flip);
        let rise = span(t, 59.81, 60.42, 61.29, 61.79);
        let base = place([0., 0.64, -1.34], [mix(-HALF, 0., rise), 0., 0.], rise);
        if rise > 0.01 {
            for (i, d) in [(Actor::Hero, -1.), (Actor::Fae, 1.)] {
                let m = base.then_inner(&place([d * 0.52, 0., 0.82], [0., -d * 0.55, 0.], 1.29));
                self.player(i, m, Pose::float(t), rise);
                if i == Actor::Fae {
                    self.wings(m, 0.38, rise, None);
                }
                self.tile(offset(base, [d * 1.32, 0.53, 0.85]), if d > 0. { "block/red_mushroom" } else { "block/cherry_sapling" }, 1.26, 1.26, 0., rise);
            }
            self.set(Set::Popup, offset(base, [0., 0.06, -0.64]).then_inner(&Affine::scale(0.154)), rise);
            self.tile(place([3.95, 0.99, 2.28], [-1.49, 0.1, 0.2], 1.), "item/clock_00", 2.14, 2.14, 0.7, rise);
            self.tile(place([3.79, 1.03, -2.14], [-1.41, 0., 0.25], 1.), "item/filled_map", 1.24, 1.24, 0.45, rise);
        }
        for (j, x, z, width) in [(0, -3.54, 0.03, 2.6), (1, 3.62, 0.15, 2.17), (2, -3.46, 0.06, 2.23), (3, 3.62, 0.24, 4.14)] {
            let a = span(t, beat(10, j) - 0.22, beat(10, j) + 0.01, if j < 2 { 60.59 } else { 61.52 }, if j < 2 { 60.81 } else { 61.75 });
            let m = place([x, 0.92, z], [-1.42, 0., if j % 2 == 0 { -0.057 } else { 0.06 }], 1.);
            self.print(
                &self.film.song.word(line, j).to_lowercase(),
                Type::Script,
                m,
                width,
                Ink::dye([0.036, 0.01, 0.005], a).pen(s(t, beat(10, j) - 0.2, beat(10, j) + 0.17)),
            );
        }
    }

    fn well(&mut self, line: usize) {
        let t = self.t;
        let arch = s(t, 64.64, 65.85);
        let lens = self.f.camera;
        let pivot = lerp([0., -24., 0.], [0., 1.26, 0.], arch);
        let tube = place(pivot, [HALF * arch, 0., 0.], 1.).then_inner(&Affine::at([0., 24., 0.]));
        // The last quarter turn carries the lens, actor and ring together.
        // Seen through the open end, the same horizon becomes the beam.
        self.f.camera.eye = add(tube.apply(lens.eye), [0., 1.19 * arch, 0.]);
        self.f.camera.at = tube.apply(lens.at);
        let view = norm(sub(self.f.camera.at, self.f.camera.eye));
        self.f.camera.up = norm(cross(cross(view, tube.dir(lens.up)), view));
        let appear = span(t, 61.53, 61.89, 64.39, 65.38);
        self.set(Set::Well, tube, appear);
        let mut m = self.facing([0., 2.29, -1.43]);
        self.print(self.film.song.word(line, 4), Type::Script, m, 4.8, Ink::lit(GOLD, span(t, 61.53, 61.95, 62.27, 62.8)));
        m.t = [0., -1.49, -1.49];
        self.print(self.film.song.word(line, 5), Type::Serif, m, 3.41, Ink::lit([1., 0.52, 0.97], span(t, 62.04, 62.39, 63.13, 63.55)));
        let core = tube.apply([0., -24., 0.]);
        let ring = span(t, 62.14, 63., 64.75, 65.68);
        self.lamp(core, scale([1.54, 0.42, 3.8], ring), 12.);
        for n in 0..8 {
            let a = n as f32 * TAU / 8. + (t - 62.) * 1.9;
            let p = tube.apply([a.sin() * 2.65, -23.25, a.cos() * 2.65]);
            let m = self.facing(p).then_inner(&Affine::turn(2, a + PI));
            self.print(self.film.song.word(line, 6), Type::Serif, m, 1.55, Ink::lit([1., 0.74, 0.91], ring));
        }
        let items = ["item/book", "painting/kebab", "item/spyglass", "item/filled_map", "item/cookie", "item/apple", "item/enchanted_book", "item/clock_00"];
        for i in 0..40 {
            let a = t * 2.42 + i as f32 * 2.382;
            let radius = 2.7 + 1.54 * rand(22, i);
            let p = tube.apply([a.cos() * radius, -3.6 - i as f32 * 0.52, radius * a.sin()]);
            let m = self.facing(p).then_inner(&Affine::euler([0.32 * (a * 0.7).sin(), a * 1.3, a]));
            self.tile(m, items[(i as usize + usize::from(self.again)) % items.len()], 1., 1., 0.68, ring);
        }
        if !self.warming {
            for i in 0..520 {
                let u = (rand(i, 114) + t * 0.31).fract();
                let a = u * TAU * 1.8 + i as f32 * 1.318 + 2. * t;
                let r = (0.47 + u * 4.68) * (0.86 + rand(61, i) * 0.25);
                let p = tube.apply([r * a.cos(), -26. + 5.7 * u, r * a.sin()]);
                self.sprite("particle/glitter_4", p, 0.052 + rand(i, 614) * 0.076, a, scale(lerp(LILAC, WHITE, rand(i, 464)), 3.9), ring, true);
            }
        }
        let hero = tube.apply([0., -24., 1.26]);
        let m = place(hero, [-HALF * (1. - arch), HALF * arch, 0.], 1.);
        self.player(Actor::Hero, m, Pose::float(t).blend(Pose::default(), arch), s(t, 62.18, 63.36));
        let road = s(t, 64.69, 65.76);
        self.set(Set::Beam, Affine::at([14., -10. * (1. - road), 0.]), road);
        self.f.post.aperture = mix(0.38, 0.16, road);
        self.f.sky.fog_density = mix(self.f.sky.fog_density, 0.003, road);
        self.f.post.flash = rgba(LILAC, 0.14 * span(t, 64.7, 65.16, 65.27, 65.84));
        self.f.shadow.1 = mix(22. + len(sub(lens.eye, lens.at)), 13., road);
        let fade = s(t, 65.48, 65.85);
        self.f.sky.sun = lerp(self.f.sky.sun, [-0.48, 0.82, -0.46], fade);
        self.f.post.bloom = mix(self.f.post.bloom, 0.78, fade);
        self.beam_title(line + 1);
    }
}
