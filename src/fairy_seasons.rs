//! The journey on either side of the refrains. The book, a single loose leaf,
//! a glass rose and a stopped clock each pass the camera to the next chapter.
use super::*;

impl Shot<'_> {
    pub(super) fn opening(&mut self) {
        let t = self.f.time;
        self.lens(curve(
            t,
            &[
                (0., [0.4, 0.39, 3.8, 0., 0.35, -1., 42., -2.]),
                (1.72, [1.78, 1.26, 3.44, 0., 0.82, -1.23, 46., 0.]),
                (3.68, [5.74, 2.52, 0.43, 0., 1.43, -4.24, 51., -1.]),
                (7.47, [4.12, 2.14, 6.53, 0., 1.24, 0., 49., 3.]),
                (10.56, [-1.46, 1.33, 7.53, 0.83, 1.26, 1.91, 46., -1.]),
                (13.34, [-2.11, 2.18, 7.71, 2.46, 0.78, 0.66, 54., 1.]),
                (16.15, [1.14, 1.96, 7.36, 2.13, 1.43, -0.41, 47., 0.]),
                (18.94, [3.78, 2.1, 7.06, 1.96, 2.12, -0.49, 47., -3.]),
                (21.33, [1.67, 2.9, 8.5, 0., 2.74, 0., 52., 0.]),
                (25.46, [0., 4.56, 11.31, 0., 4.01, -0.24, 49., 5.]),
                (27.64, [-1.77, 9.84, 8.54, 0., 9.26, -0.61, 52., -8.]),
                (29.71, [-5.74, 5.25, 10., 0., 3.34, -0.84, 53., 1.]),
                (32.96, [0.44, 1.47, 6.64, 0., 2.32, 0., 47., 0.]),
                (35.23, [3.96, 2.86, 5.1, 0., 1.62, 0., 51., 3.]),
                (37.22, [0., 3.19, 7.96, 0., 1.85, 0., 54., -2.]),
                (40.04, [-1.22, 2.2, 6.85, 0., 1.87, 0., 45., 1.]),
                (41.11, [4., 2.5, 8., 0., 1.8, 0., 50., 0.]),
            ],
        ));
        self.sun(mix(0.27, 0.94, s(t, 0., 19.)));
        self.f.post.fade = s(t, 0.93, 0.);
        self.f.post.aperture = 0.22 + 0.35 * s(t, 5., 1.);
        self.f.post.bloom = 0.73;
        let gate = s(t, 26.64, 29.24);
        self.set(Set::Pier, Affine::at([0., -13. * gate, 0.]), s(gate, 0.78, 0.29));
        self.set(Set::Isles, Affine::at([0., -16. * (1. - gate), 0.]), s(gate, 0.02, 0.49));
        if gate < 1. {
            self.f.water = Some(-0.125 - 13. * gate);
        }
        let drift = curve(
            t,
            &[
                (0., [0., -1.18, -10.9]),
                (3.68, [0., 0., -5.62]),
                (7.47, [0., 0., 0.]),
                (10.21, [0., 0., 2.41]),
                (13.71, [1.34, 0., 2.16]),
                (17.79, [0.87, 0., 1.16]),
                (22.81, [-1.32, 0., 0.4]),
                (25.73, [-1.41, 1.43, 0.71]),
                (27.69, [-1.09, 8.27, -0.24]),
                (30.42, [-1.04, 1.46, 0.5]),
                (32.75, [-0.82, 0., 0.]),
                (41.11, [-0.82, 0.3, 0.]),
            ],
        );
        let walk = span(t, 0.5, 1.4, 9.1, 10.48);
        let rise = span(t, 21.13, 24.51, 30.01, 32.73);
        let reach = span(t, 33.52, 35.04, 39.89, 41.11);
        let mut pose = Pose::default().blend(Pose::stride(drift[2] + 10.9, 0.), walk);
        pose.head[1] = span(t, 7.71, 9.9, 15.95, 19.) * 0.68;
        pose.head[0] = -0.37 * span(t, 9.56, 11.44, 23., 26.);
        pose.arms[0][0] -= 1.33 * reach;
        pose = pose.blend(Pose::float(t), rise + s(t, 40., 41.11));
        let turn = 1.25 * s(t, 8.39, 11.84);
        self.player(Actor::Hero, place(drift, [0., turn, -rise * 0.19], 1.), pose, 1.);
        let fae = curve(
            t,
            &[
                (0., [3.22, -2.36, 0.]),
                (11.45, [3.22, -1.95, 0.]),
                (15.54, [3.22, 0.81, -0.12]),
                (19.05, [2., 1.08, -0.46]),
                (22.37, [0.62, 1.74, -0.95]),
                (25.73, [0.91, 2.12, -0.04]),
                (27.69, [0.96, 8.83, -0.37]),
                (30.42, [1.21, 2.21, -0.4]),
                (33., [0.99, 0.77, -0.04]),
                (41.11, [0.83, 0.63, 0.]),
            ],
        );
        let a = s(t, 11.53, 15.57);
        let m = place(fae, [0., -0.92 + 0.82 * span(t, 17.92, 21.83, 26.91, 30.), 0.08], 0.92);
        self.player(Actor::Fae, m, Pose::float(t), a);
        self.wings(m, 0.54 * s(t, 14.73, 19.), a, None);
        self.petals([0., 3.2, 0.], 10., 1.);
        if t < 19.94 {
            self.first_glint(drift);
        }
        if t >= 17.96 && t < 33.53 {
            let at = [0., 3.03 + drift[1], -1.77];
            let awake = span(t, 18., 21.44, 26.67, 28.96);
            self.window(at, 3.9, awake, 0.24 * t);
            self.sign(2, 0..2, self.facing(add(at, [0., 1.02, 3.8])), 5.79, Type::Didone, WHITE, s(t, 21.34, 20.98));
            self.sign(2, 2..3, self.facing(add(at, [0., 1.03, 4.03])), 4.44, Type::Script, LILAC, s(t, 23.31, 22.84));
            self.sign(2, 3..6, self.facing(add(at, [0., 1.31, 3.9])), 4.67, Type::Book, WHITE, s(t, 24.61, 24.19));
            self.sign(2, 6..8, self.facing(add(at, [0., 1.23, 3.89])), 5.53, Type::Script, GOLD, s(t, 26.96, 26.03));
            self.spiral(drift, 1.2, 3.6, ICE, 0.47 * rise);
            self.spiral(fae, 1.38, 3.51, ROSE, 0.47 * rise);
            self.sign(3, 0..3, self.facing(add(drift, [0.87, 3.17, 1.44])), 5.1, Type::Serif, WHITE, s(t, 29.13, 28.44));
            self.sign(3, 3..7, self.facing(add(drift, [1.1, 3.21, 1.65])), 4.92, Type::Mine, GOLD, s(t, 31.09, 30.39));
            let dream = span(t, 30.03, 30.53, 32.23, 33.46);
            self.relief(self.film.song.word(3, 7), Type::Script, "block/pearlescent_froglight_side", self.facing([0., 3.68, 1.91]), 3.88, 1.08, dream);
            self.sign(3, 8..9, self.facing([1.62, 1.02, 0.91]), 1.26, Type::Book, ROSE, s(t, 33.53, 32.82));
        }
        if t >= 32.84 {
            let hold = span(t, 32.84, 33.66, 36.03, 37.68);
            let centre = [0., 1.62, 0.12];
            let orbit = (t - 33.46) * 1.21;
            self.heart(place(centre, [0., orbit, 0.04], 0.28 + reach * 0.18), hold, false);
            self.bind(place(centre, [0., orbit, 0.], 1.53), hold, orbit);
            self.sign(4, 0..3, self.facing([0., 3.14, 1.17]), 4.24, Type::Script, ROSE, s(t, 35.86, 35.1));
            self.sign(4, 3..7, self.facing([0., 3.24, 1.38]), 5.16, Type::Serif, GOLD, s(t, 37.72, 37.03));
            let wild = span(t, 36.77, 38.69, 39.86, 41.11);
            self.spiral([0., 0., 0.], 2.42, 4.78, LILAC, wild * 0.64);
            self.scatter(centre, t - 37.15, 3.64, ROSE, false);
            self.sign(5, 0..3, self.facing([0., 3.13, 1.36]), 5.48, Type::Script, LILAC, s(t, 39.32, 38.6));
            self.sign(5, 3..5, place([0., 3.19, 1.47], [0., 0., 0.13], 1.), 4.19, Type::Didone, GOLD, s(t, 41.11, 40.44));
        }
    }

    fn first_glint(&mut self, hero: V3) {
        let t = self.f.time;
        let glint = curve(
            t,
            &[
                (0., [0., 0.39, -1.]),
                (2.42, [0.81, 1.36, -1.48]),
                (5.41, [0.47, 1.67, -0.92]),
                (8.58, [0.26, 1.36, 2.64]),
                (10.31, [0.56, 1.61, 2.69]),
                (13.19, [3.15, 0.48, -0.28]),
                (15.69, [3.32, 2.11, 0.]),
            ],
        );
        let weight = s(t, 16., 12.98);
        self.tile(place(glint, [0., 1.06 * t, 0.64 * t], 1.), "item/feather", 0.45, 0.45, 2.6, weight);
        self.sprite("particle/glitter_4", glint, 0.62, 0.32 * t, [2.3, 1.2, 0.25], weight, true);
        self.lamp(glint, scale(GOLD, weight * 3.4), 2.29);
        self.spiral([3.2, 0., 0.], 1.3, 3.25, GOLD, span(t, 10., 12.63, 14.44, 16.3));
        self.scatter([3.21, -0.125, 0.], t - 13.68, 1.61, WHITE, true);
        let sign = |p| add(hero, p);
        self.sign(0, 0..4, self.facing(sign([0., 2.87, 0.])), 4.36, Type::Book, [1., 0.79, 0.44], s(t, 6.09, 5.49));
        self.sign(0, 4..8, self.facing(sign([0., 2.76, -0.3])), 5.1, Type::Mine, WHITE, s(t, 8.47, 7.74));
        self.sign(0, 8..10, self.facing(sign([0.24, 3.12, -0.61])), 4.2, Type::Serif, GOLD, s(t, 9.62, 9.11));
        self.sign(0, 10..13, self.facing(sign([0.61, 2.26, -0.13])), 3.95, Type::Script, ROSE, s(t, 11.67, 11.01));
        self.sign(1, 0..4, self.facing([1.46, 2.72, 1.78]), 5.05, Type::Didone, WHITE, s(t, 13.83, 13.08));
        self.sign(1, 4..7, place([2.31, 0.38, 3.23], [-0.82, 0., 0.03], 1.), 3.54, Type::Serif, ICE, s(t, 16.93, 16.23));
        self.sign(1, 7..9, self.facing([2.4, 3.24, -0.31]), 3.23, Type::Script, ROSE, s(t, 19.65, 18.55));
    }

    /// A rose window behind the pair. The branches of twelve cut-glass petals
    /// part around an empty opening. Later the clock fits the same aperture.
    fn window(&mut self, at: V3, r: f32, amount: f32, turn: f32) {
        if self.warming || amount < 0.003 {
            return;
        }
        let radius = r * amount;
        let n = 12;
        for i in 0..n {
            let a = i as f32 * TAU / n as f32 + turn;
            let m = place(at, [0., 0., a], radius);
            let mat = if i % 2 == 0 { "block/pink_stained_glass" } else { "block/light_blue_stained_glass" };
            let tex = self.film.pack.small(mat);
            let v = Vertex {
                layer: tex,
                overlay: NONE,
                flags: flag::BRIGHT | flag::NO_SHADOW,
                tint: props::coloured(WHITE, 0.67 * amount),
                light: [255, 255, 0, 51],
                ..Vertex::default()
            };
            for side in [-1., 1.] {
                let arc = |j: i32| {
                    let u = j as f32 / 16.;
                    m.apply([0.153 * (u * PI).sin().powi(2) * side, 0.53 + u * 0.56, 0.04 * (PI * u).sin()])
                };
                for j in 0..16 {
                    let p = arc(j);
                    let q = arc(j + 1);
                    self.rod(p, q, 0.0092 * radius, "block/gold_block", 1.56);
                    let centre = |j: i32| m.apply([0., 0.53 + j as f32 * 0.035, 0.]);
                    self.f.live[2].both([p, q, centre(j + 1), centre(j)], [[0., 0.], [1., 0.], [1., 1.], [0., 1.]], v);
                }
            }
            self.tile(offset(m, [0., 0.89, 0.08]), "item/amethyst_shard", 0.079, 0.13, 2.1, amount);
            self.rod(m.apply([0., 0.53, 0.]), m.apply([0.265, 0.459, 0.]), 0.009 * radius, "block/copper_block", 1.45);
        }
    }

    fn hum(&mut self, i: usize, base: V3, width: f32, col: V3) {
        for j in 0..4 {
            let age = self.f.time - beat(i, j);
            let a = span(age, -0.25, 0.03, 0.75, 1.66);
            let at = add(base, [width * (j as f32 - 1.5) * 0.84, 0.27 * age.sin() + 0.18 * (j % 2) as f32, 0.]);
            self.print(&self.film.song.word(i, j).to_lowercase(), Type::Script, self.facing(at), width, Ink::lit(col, a));
            self.sprite("particle/glitter_4", add(at, [0., -0.4, 0.]), 0.35, age * 2., scale(col, 3.4), a, true);
        }
    }

    pub(super) fn seasons(&mut self) {
        let t = self.f.time;
        if t < 86.23 {
            self.lake();
            self.hum(14, [0., 0.61, -1.34], 0.49, GOLD);
            self.tile(place([0., 0.078, 0.], [-1.46, 0., -0.19 * t], 1.), "item/feather", 0.74, 0.74, 1.6, s(t, 83.8, 84.82));
            return;
        }
        self.lens(curve(
            t,
            &[
                (86.23, [0., 1.8, 4.4, 0., 0.22, 0., 54., 0.]),
                (88.25, [2.41, 3.12, 5.78, 0., 1.75, 0., 48., 3.]),
                (90.2, [0., 3.6, 8.39, 0., 2.94, -0.6, 52., 0.]),
                (93.7, [-2.19, 2.82, 8.66, 0., 2.54, -0.35, 54., -3.]),
                (96.58, [-0.37, 1.55, 5.25, 0., 1.66, 0., 48., 0.]),
                (98.39, [2.37, 2.33, 7.44, 0., 1.45, -0.7, 52., 1.]),
                (102.28, [-2.12, 2.74, 4.78, 0., 1.71, -2.24, 56., -4.]),
                (104.69, [0., 1.42, 5.54, 0., 1.79, -0.66, 51., 0.]),
                (107.11, [4.87, 2.51, 3.89, 0., 1.44, 0., 48., 2.]),
                (109.38, [-0.25, 1.75, 3.21, 0., 1.31, 0., 49., 0.]),
                (110.68, [-1.16, 2.36, 5.03, 0., 1.99, 0., 46., -2.]),
                (112.39, [4., 2.5, 8., 0., 1.8, 0., 50., 0.]),
            ],
        ));
        self.sun(0.61);
        let winter = s(t, 89.41, 93.72);
        let heat = s(t, 103.21, 105.87);
        self.night(mix(0.14, 0.73, winter));
        self.f.post.exposure = mix(0.54, 1., s(t, 86.23, 88.74));
        self.f.post.saturation = mix(0.66, 1.09, s(t, 86.23, 88.74));
        self.f.sky.beams = 0.72;
        self.set(Set::Reef, Affine::at([0., -13. * winter, 0.]), s(winter, 0.55, 0.22));
        if winter < 1. {
            self.f.water = Some(-0.125 - 13. * winter);
        }
        let dist = curve(t, &[(97.32, [0.]), (103.3, [14.15]), (104.72, [16.])])[0];
        self.set(Set::Snow, Affine::at([0., -5. * (1. - winter) - 9. * heat, dist]), s(winter, 0.06, 0.47) * s(heat, 0.84, 0.55));
        self.set(Set::Forge, Affine::at([0., -10. * (1. - heat), 0.]), s(heat, 0.13, 0.64));
        self.hum(15, [0., 2.13, -0.19], 1.18, ICE);
        let timepiece = span(t, 86.95, 89.65, 92.88, 94.82);
        let clock = [0., 3.55, -1.92];
        self.window(clock, 3.45, timepiece, (t - 90.) * 0.38);
        self.tile(place(clock, [0., 0., (t - 89.) * 1.56], timepiece), "item/clock_00", 4.04, 4.04, 0.97, timepiece);
        for j in 0..14 {
            let a = TAU * (j as f32 / 14.) + t * 0.73;
            self.tile(place([a.cos() * 3.26, 3. + a.sin() * 3.26, -0.42], [0., a, a - 1.2], 1.), "item/paper", 0.72, 0.84, 0.93, timepiece);
        }
        self.sign(16, 0..3, self.facing([0., 1.81, 1.32]), 5.67, Type::Didone, GOLD, s(t, 91.75, 91.29));
        self.sign(16, 3..6, self.facing([0., 1.88, 1.31]), 5.57, Type::Mine, ICE, s(t, 94.03, 93.43));
        let fire = span(t, 104.25, 106.34, 110.53, 112.39);
        let hero = curve(
            t,
            &[
                (86.23, [-3., 0., 1.]),
                (89.44, [-1.44, 0., 0.64]),
                (94.19, [-1.36, 0., 0.]),
                (98.07, [0., 0., 0.]),
                (103.35, [0., 0., 0.]),
                (105.87, [-0.94, 0., 0.]),
                (109.34, [-0.67, 0., 0.]),
                (112.39, [-0.82, 0.3, 0.]),
            ],
        );
        let road = span(t, 96.78, 98.31, 103.24, 105.06);
        let mut pose = Pose::stride(dist, 0.25).blend(Pose::default(), 1. - road);
        pose.head = [0.35 * span(t, 94., 96., 102., 105.), -0.14, 0.];
        pose.arms[0][0] -= 1.58 * fire;
        let hand = self.player(Actor::Hero, place(hero, [0., 1.17 + 1.86 * road, 0.], 1.), pose, s(t, 87.23, 89.65));
        let vanishing = span(t, 92.54, 94.18, 95.26, 96.51);
        let glow = vanishing + s(t, 105.69, 107.32);
        let fae = place([0.84, 0.63, -0.05], [0., -0.92, 0.08], 0.92);
        self.player(Actor::Fae, fae, Pose::float(t), glow);
        self.wings(fae, 0.54, glow, None);
        self.scatter(fae.t, t - 95.43, 2.9, ICE, false);
        self.sign(17, 0..2, self.facing([0., 3.29, 1.31]), 4.68, Type::Book, WHITE, s(t, 95.81, 95.17));
        self.sign(17, 2..4, self.facing([0., 2.42, 0.32]), 4.31, Type::Script, ICE, s(t, 97.72, 96.82));
        for j in 0..9 {
            let age = t - beat(18, j);
            let f = span(age, -0.48, -0.02, 0.39, 0.77);
            let word = self.film.song.word(18, j);
            let d = if j % 2 == 0 { 1. } else { -1. };
            let p = [d * 1.28, 2.28 + (j % 3) as f32 * 0.38, age * 1.35 - 0.48];
            self.print(word, Type::Serif, self.facing(p), 0.396 * word.chars().count() as f32, Ink::lit(ICE, f));
        }
        if !self.warming {
            for j in 0..228 {
                let fall = (rand(j, 317) + t * 0.23).fract();
                let p = [rand(j, 789) * 16. - 8., (1. - fall) * 10., (dist + rand(j, 489) * 18.).rem_euclid(18.) - 12.];
                self.sprite("particle/spark_2", p, 0.085, j as f32 + fall, WHITE, winter * (1. - heat) * (PI * fall).sin(), false);
            }
        }
        self.sign(19, 0..4, self.facing([0., 3.18, 0.64]), 4.39, Type::Serif, GOLD, s(t, 106.21, 105.89));
        self.sign(19, 4..6, self.facing([0., 2.42, 0.71]), 3.51, Type::Book, WHITE, s(t, 106.96, 106.55));
        let heat_word = span(t, 106.61, 106.98, 107.87, 108.52);
        self.relief(&self.film.song.word(19, 6).to_uppercase(), Type::Heavy, "block/magma", self.facing([0., 2.89, 0.01]), 4.38, 3.84, heat_word);
        self.tile(place(add(hand, [0., 0.15, 0.]), [0., 0.52, 0.], 0.68), "item/flint_and_steel", 0.61, 0.61, 0.81, fire);
        let flame = add(hand, [0., 0.36, 0.08]);
        self.tile(self.facing(flame), "block/fire_1", 0.35, 0.44, 2.7, fire);
        self.lamp(flame, scale([3.3, 1.08, 0.14], fire), 3.12);
        self.sign(20, 0..3, self.facing([0., 0.71, 0.81]), 1.95, Type::Script, WHITE, s(t, 110.11, 109.64));
        self.sign(20, 3..6, self.facing([0., 2.37, 0.53]), 3.85, Type::Didone, GOLD, s(t, 112.39, 111.61));
        self.spiral([0., 0., 0.], 1.2, 3.65, GOLD, s(t, 109.72, 112.38));
    }

    pub(super) fn finale(&mut self) {
        let t = self.f.time;
        if t < 156.91 {
            self.t = mix(82.792, 86.23, linear(t, 153.36, 156.91));
            self.lake();
            self.hum(29, [0., 0.78, -0.47], 0.71, ROSE);
            self.trace(place([0., 0.12, 0.], [-HALF, 0., 0.], 1.), 1.56, s(t, 153.8, 156.8), s(t, 153.82, 155.));
            return;
        }
        self.lens(curve(
            t,
            &[
                (156.91, [0., 1.8, 4.4, 0., 0.22, 0., 54., 0.]),
                (159.12, [1.44, 6.85, 4.64, 0., 1.05, 0., 51., 5.]),
                (160.64, [0., 13., 1., 0., 1.46, 0., 56., -3.]),
                (163.21, [-4.53, 7.23, 7.84, 0., 2.83, 0., 57., 2.]),
                (166.52, [0., 3.41, 8.52, 0., 2.04, -0.16, 52., 0.]),
                (168.23, [0., 2.1, 6.43, 0., 2., -0.31, 50., 0.]),
                (170.58, [2.41, 3.54, 8.63, 0., 2.06, 0., 49., 3.]),
                (172.7, [1.33, 2.4, 6.14, 0., 2.13, 0., 52., 0.]),
                (174.57, [0., 3.79, 8.79, 0., 2.26, 0., 52., 0.]),
                (176.9, [0., 7.14, 9.94, 0., 1.28, 0., 48., -2.]),
                (179.54, [0., 14.32, 11.21, 0., 0.42, 0., 51., 0.]),
                (181.71, [-3.13, 10.22, 6.23, -2.62, 0.43, 0., 53., 0.]),
                (END, [-3.16, 9.12, 4.94, -2.66, 0.62, 0., 48., 0.]),
            ],
        ));
        let bridge = s(t, 157.84, 160.41);
        let dusk = s(t, 159.62, 165.44);
        let morning = s(t, 172.5, 175.71);
        let desk = s(t, 176.27, 179.);
        self.sun(0.52 + morning * 0.19);
        self.night(mix(0.72, 1., dusk) * (1. - morning));
        self.f.sky.beams = mix(0.65, 1.34, morning);
        self.f.post.exposure = mix(0.54, 1., bridge);
        self.f.post.bloom = 0.79;
        self.f.post.fade = s(t, 181.5, END);
        self.set(Set::Reef, Affine::at([0., -8. * bridge, 0.]), s(bridge, 0.83, 0.42));
        if bridge < 1. {
            self.f.water = Some(-0.125);
        }
        self.trace(place([0., 0.12, 0.], [-HALF, 0., 0.], 1.), 1.56 + 2.35 * bridge, 1., 1. - dusk);
        self.hum(30, [0., 1.35, 0.], 1.2, ICE);
        self.hum(31, [0., 3.67, -0.22], 1.54, GOLD);
        let field = place([0., desk * 0.68 - 4.1 * (1. - bridge), 0.], [0., 0., 0.], 1. - 0.948 * desk);
        self.set(Set::Pier, field, s(bridge, 0.16, 0.52) * s(t, 179.91, 178.32));
        self.set(Set::Desk, Affine::at([0., -18. * (1. - desk).powi(2), 0.]), s(desk, 0., 0.36));
        if bridge >= 1. && desk == 0. {
            self.f.water = Some(-0.125);
        }
        self.window([0., 2.85, -1.36], 3.7, span(t, 160.54, 162.91, 164.99, 166.58), -t * 0.7);
        let hover = span(t, 160.33, 162.55, 164.24, 166.57);
        let away = s(t, 174.59, 176.48);
        let run = curve(t, &[(158., [6.4]), (165.72, [0.34]), (168.26, [0.]), (173., [-0.2])])[0];
        let hero = field.then_inner(&place([-0.86, hover, run], [0., mix(PI, 1.13, s(t, 164.28, 166.63)), 0.], 1.));
        let fae = field.then_inner(&place([0.89, 0.39 + hover * 1.35, -run], [0., -0.54, 0.11 * hover], 1.));
        let mut pose = Pose::stride(6.4 - run, 0.).blend(Pose::default(), dusk);
        pose.arms[0][0] = -1.55 * span(t, 165.57, 167.12, 172.01, 174.63);
        self.player(Actor::Hero, hero, pose, bridge * s(t, 179.43, 178.55));
        self.player(Actor::Fae, fae, Pose::float(t), bridge * (1. - away));
        self.wings(fae, 0.55 + 0.32 * hover, bridge * (1. - away), None);
        self.scatter(fae.t, t - 174.76, 3.46, GOLD, false);
        self.scatter(add(fae.t, [0., 1., 0.]), t - 175.52, 1.45, GOLD, false);
        self.petals([0., 2.6, -0.14], 9., bridge * (1. - desk));
        let a = span(t, 166.12, 167.91, 173.7, 175.22);
        let pulse = curve(t, &[(166.11, [0.21]), (168.43, [0.44]), (170.21, [1.65]), (171.69, [1.07]), (173.35, [0.49])])[0];
        let m = place([0., 1.54 + 0.41 * a, 0.71], [0., s(t, 168.39, 170.38) * TAU, 0.], pulse);
        self.heart(m, a, true);
        self.bind(m, span(t, 168.41, 169.67, 170.55, 172.36), -0.7 * t);
        self.spiral([0., 0., 0.], 1.94, 5.6, GOLD, span(t, 170.46, 172.19, 173.7, 175.52));
        self.sign(32, 0..3, self.facing([0., 3.14, -0.16]), 4.67, Type::Didone, WHITE, s(t, 167.87, 167.15));
        self.sign(32, 3..7, self.facing([0., 3.07, 1.02]), 4.29, Type::Mine, ROSE, s(t, 169.34, 168.47));
        self.sign(32, 7..10, self.facing([0., 3.86, 1.2]), 3.68, Type::Book, WHITE, s(t, 170.54, 169.98));
        self.print(
            self.film.song.word(32, 10),
            Type::Script,
            offset(m, [0., 0.05, 0.44]),
            1.47,
            Ink::dye([0.13, 0.024, 0.11], span(t, 169.67, 170.08, 170.87, 171.68)),
        );
        self.sign(33, 0..3, self.facing([0., 3.29, 1.1]), 4.09, Type::Serif, ICE, s(t, 173.07, 172.48));
        self.relief(
            self.film.song.word(33, 3),
            Type::Script,
            "block/gold_block",
            self.facing([0., 3.23, 0.18]),
            4.56,
            2.14,
            span(t, 172.34, 172.8, 174.1, 174.97),
        );
        for j in 4..8 {
            let from = beat(33, j);
            let at = [0., 3.83 - (j - 4) as f32 * 0.79, 0.93];
            self.print(
                &self.film.song.word(33, j).to_lowercase(),
                Type::Mine,
                self.facing(at),
                if j == 6 { 2.86 } else { 1.77 },
                Ink::lit(WHITE, span(t, from - 0.17, from + 0.04, 178.28, 179.11)),
            );
        }
        let close = s(t, 179.33, 181.62);
        self.book(1. - close, 0., s(desk, 0.48, 0.64));
        self.leaf(s(t, 178.79, 179.58));
        let p = curve(t, &[(175.03, [0.92, 2.26, 0.]), (178.68, [-0.5, 2.12, 0.1]), (181.76, [-3.31, 1.36, -0.02]), (END, [-3.4, 1.29, -0.08])]);
        self.tile(place(p, [-1.29, 0.19, (t - 175.) * 0.55], 1.), "item/feather", 1.33, 1.33, 2.68, s(t, 175.1, 176.86));
        self.lamp(p, scale(GOLD, s(t, 175.22, 178.5) * 1.46), 3.29);
    }
}
