//! The camera runs parallel to the white beam, circles behind the runner as he
//! lands and climbs above the garden while his hand is still holding the heart.
use super::*;

impl Shot<'_> {
    pub(super) fn beam_title(&mut self, line: usize) {
        let t = self.t;
        let phrase = self.film.song.phrase(line, 0, 3).to_uppercase();
        self.print(&phrase, Type::Serif, Affine::at([0., 2.52, -1.92]), 5.27, Ink::lit([1., 0.86, 0.71], span(t, 65.61, 65.98, 66.73, 67.17)));
        self.lamp([0., 3.3, 1.6], scale([1., 0.68, 0.5], span(t, 65.31, 65.84, 66.32, 67.2) * 4.), 6.3);
    }

    pub(super) fn race(&mut self) {
        let t = self.t;
        let line = if self.again { 26 } else { 11 };
        let lift = s(t, 70.91, 71.88);
        let overhead = s(t, 71.58, 73.64);
        let night = s(t, 74.55, 75.58);
        let mut lens = curve(
            t,
            &[
                (65.85, [0., 1.85, 7., 0., 1.26, 0., 48., 0.]),
                (66.58, [0.95, 1.39, 5.74, 0., 1.27, 0., 50., -4.]),
                (67.18, [0., 3.49, 5.52, 0., 3.52, 0., 53., 1.]),
                (67.88, [-0.09, 4.76, 6.35, 0., 4.67, 0., 49., 0.]),
                (68.5, [-1.85, 1.65, 5.27, 0., 1.89, -0.43, 54., 4.]),
                (69.12, [0.62, 1.84, 4.67, 0., 1.5, -1.7, 66., -3.]),
                (70.43, [-0.31, 2.52, 5.6, 0., 1.6, -2.14, 61., -4.]),
                (71.12, [-0.17, 3.83, 6.42, 0., 2.19, -1.8, 56., 0.]),
                (71.75, [0., 6.4, 8.1, 0., 1.93, -1.34, 60., 3.]),
                (72.51, [0., 18.54, 8.76, 0., 1., 0.74, 53., 0.]),
                (73.55, [0., 36.27, 2.88, 0., 0., -0.24, 53., 0.]),
                (74.49, [0., 62., 1.51, 0., 0., 0., 53., 0.]),
                (75.58, [0., 27., 0.8, 0., 0., 0., 50., 0.]),
            ],
        );
        if self.again {
            let spiral = span(t, 68.59, 70.19, 71.84, 73.84);
            lens[0] += 2.4 * spiral * (3.48 * t).cos();
            lens[7] += spiral * 11. * (t * 3.).sin();
        }
        self.lens(lens);
        self.sun(0.82);
        self.night(1. - overhead * (1. - night) * if self.again { 0.49 } else { 0.9 });
        self.f.sky.clouds = 0.;
        self.f.sky.fog_density = mix(0.003, 0.0009, overhead);
        self.f.sky.horizon = lerp(self.f.sky.horizon, [0.024, 0.059, 0.096], overhead);
        let garden = overhead * (1. - night);
        self.f.sky.beams *= 1. - garden * 0.86;
        self.f.sky.fog = lerp(self.f.sky.fog, [0.024, 0.052, 0.11], garden);
        self.f.sky.sun_light = lerp(self.f.sky.sun_light, [1.28, 1.62, 1.58], garden);
        self.f.post.saturation = 1.08 + garden * 0.061;
        self.f.post.exposure = 1. - 0.18 * garden;
        self.lamp([0., 2.2, 2.4], scale([0.78, 0.62, 1.], 4.64 * span(t, 68.12, 68.75, 71.19, 72.88)), 5.4);
        self.f.post.aperture = 0.16;
        self.f.post.bloom = 0.78;
        self.f.shadow.1 = mix(13., 38., overhead);
        let travel = curve(
            t,
            &[(65.85, [14., 0.]), (66.86, [8.6, 0.]), (68.51, [0., 0.5]), (69.25, [0., 7.1]), (71.52, [0., 29.9]), (72.68, [0., 39.4]), (73.77, [0., 41.8])],
        );
        let stage = Affine::at([travel[0], 0., travel[1]]);
        self.set(Set::Beam, stage, s(t, 68.44, 67.74));
        let land = s(t, 67.44, 68.42);
        self.set(Set::Track, offset(stage, [0., -9. * (1. - land), 0.]), land * (1. - night));
        self.set(Set::Garden, offset(stage, [0., -13. * s(t, 71.54, 70.54), 0.]), s(t, 70.31, 71.02) * (1. - night));
        let height = linear(t, 66.88, 68.54);
        let jump = 4. * height * (1. - height);
        let angle = HALF + HALF * s(t, 68.07, 68.98);
        let distance = 14. - travel[0] + travel[1];
        let mut pose = Pose::stride(distance, 1.).blend(Pose::leap(), s(jump, 0., 0.47));
        pose = Pose::default().blend(pose, s(t, 65.85, 66.22));
        let carry = span(t, 70.16, 70.96, 71.54, 72.19);
        pose.arms[0] = lerp(pose.arms[0], [-2.91, 0., -0.18], carry);
        pose.head[0] -= carry * 0.52;
        pose = pose.blend(Pose::default(), s(t, 72.4, 73.46));
        let hero = place([0., 3.75 * jump, 0.], [0., angle, 0.03 * jump], 1.);
        let hand = self.player(Actor::Hero, hero, pose, 1. - night);
        self.beam_title(line);
        let moon = span(t, 66.68, 67.23, 68.11, 69.44);
        if moon > 0. {
            let drift = s(t, 67.93, 69.31);
            let at = [-drift * 16., 4.64 - drift * 1.95 - 1.11 * s(t, 67.6, 67.1), -7.3];
            self.moon(at, moon);
            if self.again {
                self.heart(place(add(at, [0., 0.15, 0.48]), [0., 0.16, 0.], 3.24), 0.84 * moon, false);
            }
            let word = self.film.song.word(line, 3).to_uppercase();
            let ink = if self.again { WHITE } else { [0.018, 0.006, 0.024] };
            self.print(
                &word,
                Type::Serif,
                Affine::at(add(at, [0., 0., if self.again { 2.3 } else { 0.06 }])),
                6.29,
                Ink::dye(ink, moon).pen(s(t, 66.76, 67.28)),
            );
        }
        if t >= 68.14 && t < 73. {
            self.runway(line, travel[1]);
            let p = lerp(add(hand, [0., 0.42, 0.]), [0., 3.87, -0.68], lift);
            self.heart(place(p, [0., 0.35 * (t * 2.).sin(), 0.], 0.57 + 0.34 * lift), span(t, 70.22, 70.78, 71.94, 72.41), false);
            self.lamp(p, scale(ROSE, carry * 4.8), 4.7);
        }
        if t >= 71.49 {
            let other = [0., 0.96 + 0.12 * (t * 5.).sin(), travel[1] - 45.6];
            let angle = -1.02 * overhead;
            let model = place(other, [angle, 0., 0.], 1.07);
            let a = span(t, 71.49, 72.02, 74.43, 75.23);
            self.player(Actor::Fae, model, Pose::float(t), a);
            self.wings(model, 0.58 + overhead * 0.37, a, None);
            self.petals([0., 4., 0.], 16., a);
            self.garden_titles(line + 1);
        }
    }

    // The full-moon phase occupies the centre quarter of its vanilla sprite.
    // The silhouette is a stepped disc. Every row samples the original phase.
    fn moon(&mut self, at: V3, size: f32) {
        if self.warming || size < 0.001 {
            return;
        }
        let layer = self.film.pack.big("environment/moon_0");
        let v = Vertex {
            layer,
            overlay: NONE,
            flags: flag::BIG | flag::BRIGHT | flag::NO_SHADOW,
            tint: [255; 4],
            light: [255, 255, 0, if self.again { 100 } else { 226 }],
            ..Vertex::default()
        };
        for j in -20..20 {
            let y = j as f32;
            let x = (400. - (y + 0.5).powi(2)).sqrt().round();
            let rim = [[-x, y + 1.], [x, y + 1.], [x, y], [-x, y]];
            let p = rim.map(|[x, y]| add(at, scale([x, y, 0.], 0.266 * size)));
            let uv = rim.map(|[x, y]| [0.5 + x / 160., 0.5 - y / 160.]);
            self.f.live[1].face(p, uv, v);
        }
    }

    fn runway(&mut self, line: usize, dist: f32) {
        let t = self.t;
        for (j, p, width, col) in [
            (4, [0.63, 3.32, -5.34], 5.48, [1., 0.033, 0.026]),
            (5, [-2.61, 3.31, -13.45], 5.92, ROSE),
            (6, [3.27, 3.14, -21.24], 4.24, LILAC),
            (7, [-2.31, 3.79, -25.63], 5.49, if self.again { GOLD } else { ICE }),
            (8, [2.24, 2.62, -31.44], 3.26, WHITE),
        ] {
            let start = beat(11, j);
            let a = span(t, start - 0.54, start - 0.11, start + 0.21, start + 0.49);
            let m = place(add(p, [0., 0., dist]), [0., -0.085 * p[0], 0.062 * p[0]], 1.);
            let text = self.film.song.word(line, j).to_uppercase();
            self.relief(&text, Type::Mine, "block/black_concrete", m, width, 0.12, a);
            self.print(&text, Type::Mine, offset(m, [0., 0., 0.26]), width, Ink::lit(scale(col, 2.3), a));
        }
        let carry = span(t, 70.62, 71.31, 72.02, 72.81);
        let m = place([0., 0.55 + carry * 1.64 * s(t, 71.14, 70.55), dist - 29.38], [-s(t, 70.53, 71.26) * HALF, 0., 0.], 1.);
        let word = self.film.song.word(line, 9).to_uppercase();
        self.relief(&word, Type::Mine, "block/magma", offset(m, [0., -0.1, -0.44]), 8.91, 1.58, carry);
        self.relief(&word, Type::Mine, "block/gold_block", m, 8.48, 0.99, carry);
        for j in -8..=8 {
            let p = offset(m, [j as f32 * 0.51, 0.98, -0.17]);
            self.tile(p, if j % 2 == 0 { "block/fire_0" } else { "block/fire_1" }, 0.64, 0.88, 2.75, carry);
        }
        if self.warming {
            return;
        }
        let a = span(t, 68.32, 68.87, 71.95, 72.55);
        for i in 0..136 {
            let d = if i % 2 == 0 { 1. } else { -1. };
            let z = dist - rand(i, 372) * 48.;
            if !(-25.0..5.).contains(&z) {
                continue;
            }
            let x = (3.42 + rand(i, 936) * 4.) * d;
            let y = 0.6 + rand(i, 99) * 6.1;
            let p = [x, y, z];
            let mat = ["item/emerald", "item/diamond", "item/amethyst_shard", "item/golden_apple", "particle/heart"][i as usize % 5];
            self.tile(place(p, [0., t * 3.2 + i as f32, 0.24 * t], 1.), mat, 0.59, 0.59, 2.43, a);
            self.rod([x, -1., z], [x, y + carry * 8., z], 0.011 * a * carry, "block/sea_lantern", 4.);
        }
        for i in 0..16 {
            let z = dist - i as f32 * 3.1;
            if !(-22.0..5.).contains(&z) {
                continue;
            }
            let dark = i % 2 == 0;
            let tex = if dark { "block/polished_blackstone" } else { "block/quartz_block_side" };
            let x = if dark { -4.44 } else { 4.44 };
            for (j, w) in [0.59, 0.46, 0.25, 0.24, 0.38, 0.31, 0.44].into_iter().enumerate() {
                self.block(place([x, j as f32 * 0.23, z], [0., PI * 0.25, 0.], 1.), [w, 0.12, w], tex, 0.1);
            }
            if i % 3 == 0 {
                self.block(Affine::at([x, 1.88, z]), [0.09, 0.43, 0.09], tex, 0.26);
                self.block(Affine::at([x, 1.97, z]), [0.29, 0.08, 0.08], tex, 0.26);
            }
        }
    }

    fn garden_titles(&mut self, line: usize) {
        let t = self.t;
        let rise = s(t, 72.58, 73.93);
        for k in 0..6 {
            let a = span(t, beat(12, k) - 0.31, beat(12, k) - 0.02, 74.42, 74.81);
            let pos = [0., 4.12, 4.01 + rise * 4.18 - k as f32 * 3.13];
            let v = self.film.song.word(line, k);
            let width = (v.chars().count() as f32 * 1.47 + 1.41).min(9.61);
            let m = place(pos, [-HALF + 0.38 * (1. - rise), 0., 0.], 1.);
            self.print(v, Type::Mine, offset(m, [0.084, -0.102, -0.062]), width, Ink::dye([0.44, 0.033, 0.051], a));
            self.print(v, Type::Mine, m, width, Ink::lit(lerp([1.46, 1.02, 0.96], ROSE, s(t, beat(12, k), beat(12, k) + 0.49) * 0.37), a));
        }
        let appear = s(t, 74.52, 74.91);
        let zoom = s(t, 74.66, 75.58);
        let m = place([0., 4., 0.], [-HALF, 0.27 * (1. - appear), 0.], mix(15.91, 5.89, zoom) * mix(0.01, 1., appear));
        self.trace(Affine::at([0., 4.57, 0.]).then_inner(&Affine::turn(0, -HALF)), 18.92, s(t, 73.94, 74.62), span(t, 74., 74.41, 74.75, 75.02));
        self.heart(m, s(t, 74.52, 74.64), false);
        self.print(
            &self.film.song.word(line, 6).to_uppercase(),
            Type::Didone,
            offset(m, [0., 0.08, 0.47]),
            1.29,
            Ink::lit([0.24, 0.67, 0.92], span(t, 74.5, 74.69, 75.2, 75.58)),
        );
        self.bind(m, s(t, 74.65, 75.62), 0.48 * (t - 75.58));
    }
}
