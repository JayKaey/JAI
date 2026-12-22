//! Six jointed parts, with separate texture nets for the base and the clothing.
//! Space is right handed, facing +Z. One pixel is 1/16 block.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Actor {
    Hero,
    Fae,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Pose {
    pub chest: V3,
    pub head: V3,
    pub arms: [V3; 2],
    pub legs: [V3; 2],
    pub lift: f32,
}

impl Pose {
    /// Step length is measured on the ground, so the planted leg goes backwards as
    /// the body travels forwards. Both legs are airborne at a running crossover.
    pub fn stride(distance: f32, run: f32) -> Self {
        let phase = distance * PI / mix(0.82, 1.51, run);
        let swing = phase.sin();
        let stride = mix(0.58, 1.09, run);
        let arm = swing * mix(0.48, 1.24, run);
        let bounce = phase.cos().abs();
        Self {
            chest: [0.07 + run * 0.19, -swing * 0.15, 0.045 * swing],
            head: [-0.04 - run * 0.21, swing * 0.12, -0.024 * swing],
            arms: [[arm - 0.09, 0.07, -0.06 - run * 0.09], [-arm - 0.09, -0.07, 0.06 + run * 0.09]],
            legs: [[-stride * swing, 0., 0.], [stride * swing, 0., 0.]],
            lift: (bounce * bounce - 1.) * 0.12 + run * (0.28 * bounce - 0.06),
        }
    }

    pub fn float(t: f32) -> Self {
        let wave = (t * 2.7).sin();
        Self {
            chest: [-0.11, 0., 0.08 * wave],
            head: [0.18, -0.12, 0.14],
            arms: [[-0.41, 0., -0.84 + 0.12 * wave], [-0.24, 0., 0.63 + 0.21 * wave]],
            legs: [[0.11 + wave * 0.08, 0., -0.04], [0.44, 0., 0.15]],
            lift: 0.1 * wave,
        }
    }

    pub fn leap() -> Self {
        Self {
            head: [-0.19, 0.22, 0.],
            chest: [0.16, 0.19, -0.04],
            arms: [[1.24, 0., -0.51], [-2.06, 0.08, 0.24]],
            legs: [[-1.12, 0., 0.1], [1.24, 0., -0.12]],
            lift: 0.,
        }
    }

    pub fn blend(self, b: Self, k: f32) -> Self {
        Self {
            head: lerp(self.head, b.head, k),
            chest: lerp(self.chest, b.chest, k),
            arms: std::array::from_fn(|j| lerp(self.arms[j], b.arms[j], k)),
            legs: std::array::from_fn(|j| lerp(self.legs[j], b.legs[j], k)),
            lift: mix(self.lift, b.lift, k),
        }
    }
}

#[derive(Clone, Copy)]
enum Part {
    Head,
    Body,
    Arm(usize),
    Leg(usize),
}

fn net(part: Part, slim: bool, overlay: bool, layer: u16) -> ([Option<FaceTex>; 6], V3) {
    let arm = if slim { 3. } else { 4. };
    let (a, b, dimensions) = match part {
        Part::Head => ([0., 0.], [32., 0.], [8., 8., 8.]),
        Part::Body => ([16., 16.], [16., 32.], [8., 12., 4.]),
        Part::Arm(0) => ([40., 16.], [40., 32.], [arm, 12., 4.]),
        Part::Arm(_) => ([32., 48.], [48., 48.], [arm, 12., 4.]),
        Part::Leg(0) => ([0., 16.], [0., 32.], [4., 12., 4.]),
        Part::Leg(_) => ([16., 48.], [0., 48.], [4., 12., 4.]),
    };
    let [u, v] = if overlay { b } else { a };
    let [x, y, z] = dimensions;
    let face = |l: f32, t: f32, w: f32, h: f32| Some(FaceTex { layer, uv: [u + l, v + t, u + l + w, v + t + h].map(|c| c / 64.) });
    ([face(z + x, z, z, y), face(0., z, z, y), face(z, 0., x, z), face(z + x, 0., x, z), face(z, z, x, y), face(2. * z + x, z, x, y)], dimensions)
}

fn skin(mesh: &mut MeshData, part: Part, m: Affine, layer: u16, slim: bool, alpha: f32, magic: f32) {
    let byte = (255. * alpha.clamp(0., 1.)) as u8;
    for outer in [false, true] {
        let (faces, size) = net(part, slim, outer, layer);
        let grow = if !outer {
            0.
        } else if matches!(part, Part::Head) {
            0.5
        } else {
            0.25
        };
        let ext = size.map(|d| d * 0.5 + grow);
        let v = Vertex { flags: flag::BIG, layer, overlay: NONE, tint: [255, 255, 255, byte], light: [255, 251, 62, (65. * magic) as u8], ..Vertex::default() };
        mesh.cuboid(scale(ext, -1.), ext, &faces, v, &m);
    }
}

impl Shot<'_> {
    /// Returns the grip point of the right hand in world space.
    pub(super) fn player(&mut self, who: Actor, root: Affine, pose: Pose, alpha: f32) -> V3 {
        let fairy = who == Actor::Fae;
        let layer = self.film.pack.big(if fairy { "skin:fairy" } else { "skin:hero" });
        let slim = self.film.slim[fairy as usize];
        let magic = if fairy { 0.38 } else { 0. };
        let draw = !self.warming && alpha > 0.001;
        let base = offset(root, [0., pose.lift, 0.]).then_inner(&Affine::scale(1. / 16.));
        let turn = |m: Affine, p: V3, r: V3| offset(m, p).then_inner(&Affine::euler(r));
        let chest = turn(base, [0., 12., 0.], pose.chest);
        let mesh = &mut self.f.live[1];
        if draw {
            skin(mesh, Part::Body, offset(chest, [0., 6., 0.]), layer, slim, alpha, magic);
            let neck = turn(chest, [0., 12., 0.], pose.head);
            skin(mesh, Part::Head, offset(neck, [0., 4., 0.]), layer, slim, alpha, magic);
        }
        let mut hand = [0.; 3];
        for (i, d) in [-1., 1.].into_iter().enumerate() {
            let arm = turn(chest, [d * if slim { 5.5 } else { 6. }, 10., 0.], pose.arms[i]);
            if i == 0 {
                hand = arm.apply([0., -9., 1.]);
            }
            if draw {
                skin(mesh, Part::Arm(i), offset(arm, [0., -4., 0.]), layer, slim, alpha, magic);
                let leg = turn(base, [d * 2., 12., 0.], pose.legs[i]);
                skin(mesh, Part::Leg(i), offset(leg, [0., -6., 0.]), layer, slim, alpha, magic);
            }
        }
        if fairy && alpha > 0. {
            self.lamp(chest.apply([0., 8., 4.]), scale([1.2, 0.61, 0.85], alpha), 3.7 * len(root.m[0]));
        }
        hand
    }

    /// The very same part as in a full player, rotated from the shoulder towards the pond.
    pub(super) fn reach(&mut self, amount: f32, left: f32) {
        if self.warming || amount <= 0. {
            return;
        }
        let cam = self.facing(self.f.camera.eye);
        let arm = offset(cam, [0.46 + 0.14 * (1. - amount), -0.381 - 0.48 * (1. - amount), -0.21]).then_inner(&place(
            [0.; 3],
            [1.09 + amount * 0.8, 0.39 + left, 0.07],
            1. / 13.9,
        ));
        let hero = self.film.pack.big("skin:hero");
        skin(&mut self.f.live[1], Part::Arm(0), offset(arm, [0., -4., 0.]), hero, self.film.slim[0], 1., 0.);
    }

    /// Wings hinge independently. Each contains upper and lower lobes with their own
    /// stained glass, ribbing and eyespot. The word opens with the two upper lobes.
    pub(super) fn wings(&mut self, root: Affine, spread: f32, alpha: f32, title: Option<usize>) {
        if spread < 0.001 || alpha < 0.001 {
            return;
        }
        let time = self.f.time;
        for side in [-1., 1.] {
            let id = id_of(&["wings", if side < 0. { "left" } else { "right" }]);
            let found = self.film.cache().models.get(&id).cloned();
            let mesh = found.unwrap_or_else(|| {
                let mesh = Arc::new(wing(&self.film.pack, id, side));
                self.film.cache().models.insert(id, mesh.clone());
                mesh
            });
            let sweep = 0.06 + 0.09 * (time * 4.7).sin() + 0.69 * (1. - spread);
            let m = root.then_inner(&place([0., 1.35, -0.19], [0., side * sweep, side * (time * 3.1).cos() * 0.039], spread));
            self.draw(&mesh, m, alpha);
            if let Some(i) = title {
                let word = self.film.song.word(i, 3);
                let split = word.char_indices().nth(word.chars().count().div_ceil(2)).map_or(word.len(), |p| p.0);
                let half = if side < 0. { &word[..split] } else { &word[split..] };
                let plate = m.then_inner(&place([side * 1.58, 2.29, 0.2], [0., 0., 0.07 * side], 1.));
                let width = if side < 0. { 2.29 } else { 1.68 };
                let a = alpha * s(spread, 0.65, 0.99) * s(self.t, 54.78, 54.16);
                self.print(half, Type::Mine, offset(plate, [0., 0., 0.01]), width, Ink::lit([1., 0.64, 0.38], a));
            }
        }
    }
}

/// Pixelated lead came and luminous glass. Build the topology once from two curved
/// contours. Their cells sample the game's textures across the entire wing.
fn wing(pack: &Pack, id: u64, side: f32) -> Mesh {
    let mut chunk = Built { lo: [-5., -3., -1.], hi: [5., 6., 1.], ..Built::default() };
    let light = pack.small("block/pearlescent_froglight_side");
    for upper in [true, false] {
        let (w, h) = if upper { (3.41, 4.13) } else { (3.03, 2.51) };
        let n = if upper { 66 } else { 50 };
        let section = |u: f32| {
            let k = (u * PI).sin().max(0.).powf(0.55);
            let centre = if upper { 0.13 + 0.84 * (1. - (1. - u).powf(1.46)) - 0.46 * u * u * u } else { 0.07 + u * 0.77 - 0.27 * u * u };
            let radius = k * (if upper { 0.519 } else { 0.414 }) * (0.57 + u * 0.76);
            (centre - radius, centre + radius)
        };
        let dir = if upper { 1. } else { -1. };
        for r in 0..n {
            let u = (r as f32 + 0.5) / n as f32;
            let (lo, hi) = section(u);
            let first = (lo * n as f32).round() as i32;
            let last = (hi * n as f32).round() as i32;
            for k in first..=last {
                let v = (k as f32 + 0.5) / n as f32;
                let f = (v - lo) / (hi - lo).max(0.01);
                let a = (u - 0.62) * 4.65;
                let b = (f - 0.61) * 3.95;
                let rad = (a * a + b * b).sqrt();
                let rim = k - first <= 0 || last - k <= 0 || r == n - 1;
                let vein = ((f * 5.2 + u * 0.67).fract() - 0.5).abs() < 0.062 || (u - 0.42 - 0.1 * f).abs() < 0.012;
                let line = rim || (rad - 0.43).abs() < 0.075 || vein && rad > 0.46;
                let mat = if line {
                    light
                } else if rad < 0.41 {
                    pack.small("block/light_blue_stained_glass")
                } else if !upper || u < 0.3 {
                    pack.small("block/pink_stained_glass")
                } else if u < 0.71 {
                    pack.small("block/magenta_stained_glass")
                } else {
                    pack.small("block/light_blue_stained_glass")
                };
                let p = |x: i32, y: i32| [side * x as f32 * w / n as f32, dir * y as f32 * h / n as f32, -0.085 * u * u];
                let points = [p(r, k + 1), p(r + 1, k + 1), p(r + 1, k), p(r, k)];
                let uv = points.map(|[x, y, _]| [x * 0.41, y * 0.41]);
                let base = Vertex {
                    layer: mat,
                    overlay: NONE,
                    flags: flag::BRIGHT | flag::NO_SHADOW,
                    tint: [255; 4],
                    light: [255, 255, 0, if line { 87 } else { 93 }],
                    ..Vertex::default()
                };
                if line {
                    chunk.cutout.both(points, uv, base);
                } else {
                    chunk.translucent.both(points, uv, base);
                }
            }
        }
    }
    Mesh { id, chunks: vec![chunk] }
}

#[test]
fn fairy_skin_uses_both_layers_of_every_limb_and_the_right_sleeve() {
    for slim in [false, true] {
        let w = if slim { 3. } else { 4. };
        for (part, inner, outer, width) in [
            (Part::Head, [8., 8.], [40., 8.], 8.),
            (Part::Body, [20., 20.], [20., 36.], 8.),
            (Part::Arm(0), [44., 20.], [44., 36.], w),
            (Part::Arm(1), [36., 52.], [52., 52.], w),
            (Part::Leg(0), [4., 20.], [4., 36.], 4.),
            (Part::Leg(1), [20., 52.], [4., 52.], 4.),
        ] {
            let mut mesh = MeshData::default();
            skin(&mut mesh, part, Affine::ID, 7, slim, 1., 0.);
            assert_eq!(mesh.verts.len(), 48);
            assert_eq!(mesh.idx.len(), 72);
            for (layer, origin) in mesh.verts.chunks_exact(24).zip([inner, outer]) {
                let face = &layer[16..20];
                assert_eq!(face[0].uv.map(|v| v * 64.), origin);
                assert_eq!(face[1].uv[0] * 64. - origin[0], width);
                assert!(layer.iter().all(|v| v.layer == 7 && v.flags & flag::BIG != 0 && v.uv.iter().all(|q| (0.0..=1.0).contains(q))));
            }
            let extension = if matches!(part, Part::Head) { 0.5 } else { 0.25 };
            for (v, w) in mesh.verts[..24].iter().zip(&mesh.verts[24..]) {
                for axis in 0..3 {
                    assert_eq!(w.pos[axis].abs() - v.pos[axis].abs(), extension);
                }
            }
        }
    }
}
