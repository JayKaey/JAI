//! The launch, the fall and the two expanding wings. The rain rising past the
//! ledge is the first hint of the inversion when the melody comes back.
use super::*;

impl Shot<'_> {
    pub(super) fn flight(&mut self) {
        let t = self.t;
        let mut lens = curve(
            t,
            &[
                (41.11, [4., 2.5, 8., 0., 1.8, 0., 50., 0.]),
                (42.54, [4.8, 6.1, 9.5, -0.5, 6.8, -0.4, 54., -5.]),
                (43.74, [-1., 24.6, 10.6, -2.8, 24.5, -0.7, 57., 3.]),
                (44.95, [4.8, 38.84, 10.9, -1.4, 34.18, -1.7, 58., -4.]),
                (45.82, [3.65, 36.43, 10.91, 0., 32.12, -1., 56., 1.]),
                (46.66, [1., 29.9, 11.54, 0.14, 26.18, -1.8, 57., 5.]),
                (47.25, [-1.7, 21.5, 11.4, 0.8, 17.1, -1.6, 62., -7.]),
                (47.98, [-3., 7.7, 10., 0., 4.8, 0., 59., -12.]),
                (48.42, [0., 2.9, 8., 0., 1.66, 0.4, 53., -1.]),
                (48.95, [0.65, 1.47, 6.2, 0., 1.45, -0.4, 55., 0.]),
                (50.14, [-0.66, 1.31, 6.28, 0., 1.9, -0.7, 53., 2.]),
                (51.46, [-0.64, 1.75, 6.86, 0., 2.3, -0.4, 48., 0.]),
                (52.19, [0.39, 2.26, 9.31, 0., 3.36, -0.25, 54., 0.]),
                (53.5, [0.68, 3.86, 10.71, -0.28, 3.96, -0.25, 52., -6.]),
                (54.52, [0.83, 3.45, 9.33, -0.25, 3.6, -0.46, 57., -3.]),
                (55.65, [0., 2.9, 8.8, 0., 2.75, 0., 49., 0.]),
            ],
        );
        if self.again {
            let orbit = span(t, 41.11, 43.2, 46.6, 48.95);
            lens[0] -= orbit * 6.2;
            lens[7] += orbit * 12.;
        }
        self.lens(lens);
        self.sun(0.94);
        let cave = s(t, 41.88, 43.59);
        let ruin = s(t, 52.25, 54.09);
        self.f.sky.fog = lerp(self.f.sky.fog, [0.068, 0.082, 0.12], cave);
        self.f.sky.fog_density = mix(0.009, 0.012, cave);
        self.f.sky.beams = 0.82 + 0.86 * cave;
        self.f.sky.sun_light = lerp(self.f.sky.sun_light, [4.8, 3.86, 2.95], cave);
        self.f.sky.least = lerp(self.f.sky.least, [0.236, 0.242, 0.297], cave * (1. - ruin));
        self.night(if self.again { mix(0.73, 1., ruin) } else { ruin });
        self.f.sky.top = scale(self.f.sky.top, 1. - ruin);
        self.f.sky.horizon = scale(self.f.sky.horizon, 1. - ruin);
        self.f.sky.fog = scale(self.f.sky.fog, 1. - ruin);
        self.f.sky.fog_density *= 1. - ruin;
        self.f.shadow.1 = 22.;
        self.f.post.bloom = 0.77;
        self.f.post.aperture = 0.16 + span(t, 48.01, 48.36, 49.34, 50.4) * 0.12;
        self.f.sky.horizon = lerp(self.f.sky.horizon, [0.105, 0.14, 0.22], cave * (1. - ruin));
        self.set(if self.again { Set::Forge } else { Set::Isles }, Affine::ID, s(t, 43.68, 42.71));
        let cave_y = -19. * (1. - cave);
        self.set(if self.again { Set::Geode } else { Set::Cave }, Affine::at([0., cave_y, 0.]), s(t, 41.91, 42.73) * (1. - ruin));
        if let Some(draw) = self.f.draws.last_mut() {
            draw.saturation = 1. - s(t, 51.58, 52.36);
        }
        if t < 48.48 {
            self.drop();
        }
        if t >= 48.16 {
            self.wake();
        }
        if t >= 52.1 {
            self.constellation();
        }
        self.f.post.flash = rgba([1., 0.81, 0.94], span(t, 51.4, 51.73, 51.77, 52.18) * 0.82);
        if t >= 55.17 {
            self.dawn();
        }
    }

    /// The village opens in the same space behind the heart. Share the sky,
    /// mist and exposure envelopes across the change in scale.
    pub(super) fn dawn(&mut self) {
        let t = self.t;
        let daylight = s(t, 55.17, 56.12);
        self.sun(0.74);
        self.night(mix(1., if self.again { 0.72 } else { 0. }, daylight));
        self.f.sky.sun = lerp([-0.48, 0.94, -0.46], [0.81, 0.75, -0.5], daylight);
        self.f.sky.top = scale(self.f.sky.top, daylight);
        self.f.sky.horizon = scale(self.f.sky.horizon, daylight);
        self.f.sky.fog_density *= daylight;
        self.f.post.bloom = 0.76;
        self.f.post.aperture = mix(0.16, 0.21, daylight);
        self.f.post.flash = rgba([1., 0.81, 0.94], 0.44 * span(t, 55.17, 55.48, 55.57, 56.04));
        self.set(if self.again { Set::Ruins } else { Set::Village }, Affine::ID, s(t, 55.29, 55.81));
    }

    fn drop(&mut self) {
        let t = self.t;
        let line = if self.again { 21 } else { 6 };
        let at = curve(
            t,
            &[
                (41.11, [-0.82, 0.30, 0.]),
                (42.54, [-1.1, 5.5, -0.2]),
                (43.74, [-3.4, 23.2, -1.]),
                (44.74, [-3.1, 34., -1.]),
                (45.03, [-2.2, 34., -0.8]),
                (45.38, [-0.61, 34.84, -0.5]),
                (46.18, [0.95, 30.9, -0.3]),
                (47.07, [1.35, 20.4, 0.5]),
                (47.89, [0.29, 6.8, 0.88]),
                (48.34, [0., 0.28, 1.05]),
                (48.48, [0., 0.24, 1.05]),
            ],
        );
        let load = span(t, 44.54, 44.77, 44.89, 45.22);
        let tumble = s(t, 45.42, 47.43);
        let land = s(t, 47.56, 48.34);
        let mut pose = Pose::float(t).blend(Pose::default(), s(t, 44.02, 44.69));
        pose.chest[0] += 0.6 * load;
        pose.head[0] += 0.4 * load;
        pose = pose.blend(Pose::leap(), s(t, 44.88, 45.29));
        let sprawl = Pose { arms: [[-0.18, 0., -1.07], [-0.37, 0., 1.24]], legs: [[0., 0., 0.16], [0.12, 0., -0.18]], ..Pose::default() };
        pose = pose.blend(sprawl, tumble);
        let mut root = place(at, [-HALF * tumble, 1.34 * (1. - land) + TAU * tumble, -0.57 * (PI * tumble).sin()], 1.);
        // At the landing the torso lies back along -Z. Pivot about his hips, not his toes.
        root.t[2] += land * 0.65;
        self.player(Actor::Hero, root, pose, s(t, 48.46, 48.25));
        let fae = add(at, [1.65, 0.33 + 1.4 * s(t, 42., 44.), 0.]);
        let guide = place(fae, [0., -0.92, 0.08], 0.92);
        let depart = s(t, 44.72, 43.16);
        self.player(Actor::Fae, guide, Pose::float(t), depart);
        self.wings(guide, 0.54 * depart, depart, None);
        self.spiral(at, 1.24, 3.8, if self.again { GOLD } else { LILAC }, s(t, 44.86, 43.22));
        self.sign(line, 0..2, self.facing(add(at, [0.8, 2.97, 0.])), 4.22, Type::Didone, GOLD, s(t, 43.2, 42.28));
        self.sign(line, 2..4, self.facing(add(at, [1., 2.9, 0.])), 3.43, Type::Serif, WHITE, s(t, 43.96, 43.34));
        self.sign(line, 4..5, self.facing(add(at, [1., 3., -0.15])), 5.25, Type::Script, ICE, s(t, 44.84, 44.34));
        let i = line + 1;
        let words = [
            ([-3.29, 37.09, 0.70], "block/dripstone_block", 3.77, 1.66, 45.89),
            ([2.56, 35.42, -1.1], "block/amethyst_block", 1.33, 4.7, 46.51),
            ([-1.81, 31.61, 1.19], "block/oak_leaves", 4.16, 5.79, 46.9),
            ([0.18, 26.69, -0.74], "block/oak_planks", 10.79, 1.46, 47.78),
            ([0.19, 4.26, -6.76], "block/mossy_stone_bricks", 11.92, 1.54, 49.05),
        ];
        for (j, (p, mat, w, glow, end)) in words.into_iter().enumerate() {
            let start = beat(7, j);
            let show = span(t, start - 1.29, start - 0.83, end - 0.34, end);
            let m = place(add(p, [0., -0.44 * (1. - show), 0.]), [0., [0.49, 0.22, 0.39, 0.08, -0.08][j], 0.], 1.);
            let word = self.film.song.word(i, j);
            self.relief(word, Type::Mine, mat, m, w, glow, show);
            let hue = match j {
                1 => LILAC,
                2 => [0.99, 1., 0.43],
                3 => [1., 0.86, 0.43],
                _ => WHITE,
            };
            for d in [-0.23, 0.23] {
                self.lamp(add(p, [w * d, 0.77, 2.17]), scale(hue, show * 5.2), 5.45);
            }
        }
        self.petals([0., 2.4, 0.4], 8., s(t, 47.6, 48.13));
        if self.again {
            for j in 0..24 {
                let a = j as f32 * TAU / 24. + t;
                let p = [a.cos() * 3.8, at[1] + (j % 7) as f32 - 3., a.sin() * 3.8 - 1.4];
                self.tile(place(p, [0., t * 0.5, a], 1.), "item/amethyst_shard", 0.51, 0.51, 2.1, span(t, 43.6, 44., 47.95, 48.35));
            }
        }
    }

    fn wake(&mut self) {
        let t = self.t;
        let line = if self.again { 23 } else { 8 };
        let rise = s(t, 49.52, 51.76);
        let drift = s(t, 51.78, 54.5);
        let impact = span(t, 48.15, 48.35, 48.41, 48.97);
        self.scatter([0., 0.11, 0.75], t - 48.28, 4.7, ROSE, false);
        self.lamp([0., 0.6, 0.4], scale(ROSE, impact * 14.), 5.);
        self.petals([0., 2.7, 0.5], 8., span(t, 48.16, 48.48, 51.49, 52.3));
        for (i, p) in [[-3.66, 4.68, -7.42], [0.77, 4.68, -7.42], [4.04, 4.68, -7.42]].into_iter().enumerate() {
            let k = span(t, beat(8, i) - 0.25, beat(8, i) + 0.1, 51.92, 53.35);
            let m = place(add(p, [0., (k - 1.) * 1.6, 0.]), [0., -0.04, 0.], 1.);
            self.relief(&self.film.song.word(line, i).to_uppercase(), Type::Mine, "block/deepslate_bricks", m, if i == 2 { 1.34 } else { 4.09 }, 2.16, k);
            self.lamp(add(p, [0., 1.8, 2.]), scale(WHITE, k * 14.1), 4.6);
        }
        let reach = span(t, 49.48, 50.2, 53.79, 55.51);
        let hero = curve(
            t,
            &[(48.16, [0., 0.24, 1.70]), (49.52, [0., 0.22, 1.57]), (51.5, [-0.79, 0.68, 0.49]), (53.5, [-1.14, 1.57, 0.37]), (55.65, [-0.86, 1.08, 0.])],
        );
        let mut pose = Pose::float(t);
        pose.head[0] = -0.54 * reach;
        pose.arms[1] = [-1.82 * reach, 0., 0.83];
        let prone = Pose { arms: [[0., 0., -1.07], [-0.17, 0., 1.12]], legs: [[0., 0., 0.14], [0., 0., -0.19]], ..Pose::default() };
        let r = [mix(-HALF, 0.42, rise) - 0.43 * drift, mix(0., 2.22, rise) - 1.16 * s(t, 53.14, 55.65), -0.51 * reach * rise];
        self.player(Actor::Hero, place(hero, r, 1.), prone.blend(pose, rise), s(t, 48.25, 48.46));
        let at = curve(
            t,
            &[(48.16, [0., 2.1, -10.]), (49.84, [0.28, 0.62, -2.27]), (51.7, [0.1, 1.55, -0.33]), (53.32, [1.17, 1.86, -0.16]), (55.65, [0.86, 1.08, 0.])],
        );
        let m = place(at, [0., -0.29 * rise - 0.77 * s(t, 54.48, 55.65), 0.], 1.);
        let a = s(t, 48.24, 49.13);
        let open = s(t, 51.5, 52.01);
        self.player(Actor::Fae, m, Pose::float(t), a);
        self.wings(m, open * (1. - 0.68 * s(t, 54.95, 55.65)), a, Some(line));
        let centre = m.apply([0., 1.1, 0.]);
        let glow = span(t, 48.26, 49.47, 51.78, 52.62);
        self.lamp(centre, scale([1., 0.62, 0.86], glow * 5.1), 4.3);
        for i in 0..24 {
            let a = TAU * i as f32 / 24. + t * 0.86;
            let p = add(centre, [a.cos() * 0.49, a.sin() * 0.88, -0.24]);
            self.sprite("particle/glitter_4", p, 0.49 + rand(i, 119) * 0.43, a, [1.6, 0.64, 1.2], 0.42 * glow, true);
        }
        self.spiral(add(hero, [0., 0.16, -0.5]), 1.37, 3.16, [1., 0.42, 0.82], span(t, 49., 50., 51.92, 53.4));
        for i in 0..240 {
            let h = (rand(i, 119) + self.f.time * 0.19).fract();
            let at = [(rand(i, 15) - 0.5) * 17., h * 9., rand(i, 316) * 15. - 10.];
            self.sprite(
                "particle/cherry_2",
                at,
                0.085 + rand(i, 922) * 0.08,
                i as f32 + 2. * t,
                scale(WHITE, 1.6),
                span(t, 51.5, 52.54, 53.59, 54.83) * (1. - h),
                true,
            );
        }
    }

    fn constellation(&mut self) {
        let t = self.t;
        let line = if self.again { 23 } else { 8 };
        let appear = span(t, 53.08, 53.52, 54.59, 54.92);
        for (i, pos, w, font) in
            [(4, [-3.85, 5.74, 0.94], 1.27, Type::Heavy), (5, [-3.42, 4.75, 1.06], 2.29, Type::Didone), (6, [-2.85, 3.82, 1.1], 1.21, Type::Serif)]
        {
            let lit = appear * s(t, beat(8, i) - 0.4, beat(8, i));
            let mut m = self.facing(pos);
            if i == 5 {
                m.m[1] = add(m.m[1], scale(m.m[0], 0.21));
            }
            let word = self.film.song.word(line, i);
            let word = if i == 5 { word.to_lowercase() } else { word.to_uppercase() };
            self.print(&word, font, m, w, Ink::lit(WHITE, lit));
        }
        self.rod([-3.13, 5.77, 0.97], [-1.4, 5.77, 0.97], 0.011 * appear, "block/sea_lantern", 4.);
        let heart = place([0., 3., -1.8], [0., 0., 0.], 1.);
        self.trace(heart, 3.72, s(t, 53.27, 54.95), span(t, 53.2, 53.57, 55.16, 55.65));
        let show = s(t, 55.05, 55.65);
        if show > 0.001 {
            self.heart(heart.then_inner(&Affine::scale(3.75 * show)), 1., self.again);
        }
        self.title_script(line, span(t, 54.54, 54.94, 56.84, 57.4), s(t, 54.48, 55.62));
        self.scatter([0., 2.8, 0.3], t - 55.29, 8.1, [0.95, 0.82, 1.], false);
    }

    pub(super) fn title_script(&mut self, line: usize, a: f32, k: f32) {
        let word = self.film.song.word(line, 7);
        let t = self.t;
        let m = place([0., 3.14, 1.02], [0., 0., 0.068 * (1. - k)], 1.);
        let width = 5.69 + 0.56 * k;
        self.print(
            word,
            Type::Script,
            m,
            width,
            Ink::lit(lerp(WHITE, if self.again { ICE } else { ROSE }, s(t, 55.1, 55.85)), a).pen(k).rainbow(s(t, 55.13, 55.68)),
        );
    }
}
