//! Moving props and the particles they shed. Every trajectory is a function of its
//! emission time so turning the player clock backwards reverses the action.
use super::*;

pub(super) fn heart_point(theta: f32) -> V3 {
    let (a, b) = theta.sin_cos();
    [a * a * a, 0.065 + (13. * b - 5. * (2. * theta).cos() - 2. * (3. * theta).cos() - (4. * theta).cos()) / 16., 0.]
}

pub(super) fn coloured(col: V3, alpha: f32) -> [u8; 4] {
    rgba(col, alpha).map(|v| (v.clamp(0., 1.) * 255.).round() as u8)
}

impl Shot<'_> {
    /// A box in a moving coordinate system. Positive radii in local blocks.
    pub(super) fn block(&mut self, m: Affine, ext: V3, path: &str, glow: f32) {
        if self.warming {
            return;
        }
        let layer = self.film.pack.small(path);
        let faces = [Some(FaceTex { layer, uv: [0., 0., 1., 1.] }); 6];
        let base = Vertex { layer, overlay: NONE, tint: [255; 4], flags: flag::GLOSS, light: [255, 244, 38, (glow * 32.) as u8], ..Vertex::default() };
        self.f.live[0].cuboid(scale(ext, -1.), ext, &faces, base, &m);
    }

    /// The atlas supplies both sides, including the cutout. Used for leaves,
    /// pictures, items and the flat cutouts that rise out of the book.
    pub(super) fn tile(&mut self, m: Affine, path: &str, w: f32, h: f32, light: f32, opacity: f32) {
        if self.warming || opacity < 0.001 || w <= 0. || h <= 0. {
            return;
        }
        let Some((layer, flags)) = self.film.pack.big_names.get(path).map(|l| (*l, flag::BIG)).or_else(|| self.film.pack.names.get(path).map(|l| (*l, 0)))
        else {
            return;
        };
        let base = Vertex {
            layer,
            overlay: NONE,
            tint: coloured(WHITE, opacity),
            flags: flags | if light >= 1. { flag::BRIGHT } else { 0 },
            light: [255, 255, 42, (light * 32.) as u8],
            ..Vertex::default()
        };
        let p = [[-w, h, 0.], [w, h, 0.], [w, -h, 0.], [-w, -h, 0.]].map(|q| m.apply(scale(q, 0.5)));
        self.f.live[1].both(p, [[0., 0.], [1., 0.], [1., 1.], [0., 1.]], base);
    }

    pub(super) fn rod(&mut self, a: V3, b: V3, r: f32, path: &str, glow: f32) {
        let d = sub(b, a);
        let h = len(d) * 0.5;
        if self.warming || h < 0.0001 || r <= 0. {
            return;
        }
        let y = norm(d);
        let x = norm(cross(y, if y[2].abs() > 0.95 { UP } else { FRONT }));
        self.block(Affine { m: [x, y, cross(x, y)], t: lerp(a, b, 0.5) }, [r, h, r], path, glow);
    }

    pub(super) fn petals(&mut self, centre: V3, radius: f32, alpha: f32) {
        if self.warming || alpha < 0.003 {
            return;
        }
        let t = self.f.time;
        for i in 1..=174 {
            let time = (t * (0.085 + rand(i, 285) * 0.07) + rand(i, 571)).fract();
            let phase = i as f32 + t * 1.41;
            let at = add(
                centre,
                [
                    (rand(i, 255) - 0.5) * radius * 2. + phase.sin() * 0.79 + time * 1.2,
                    (0.5 - time) * radius * 1.5 + 0.12 * phase.cos(),
                    (rand(i, 822) - 0.5) * radius * 2. + phase.cos() * 0.52,
                ],
            );
            let texture = ["particle/cherry_0", "particle/cherry_4", "particle/cherry_9", "particle/cherry_2"][i as usize % 4];
            self.sprite(
                texture,
                at,
                0.092 + rand(i, 611) * 0.16,
                phase * 1.97,
                [1.45, 0.86, 0.95],
                alpha * s(len(sub(at, self.f.camera.eye)), 0.9, 3.8) * span(time, 0., 0.14, 0.9, 1.),
                false,
            );
        }
    }

    /// A rising helix of starlight with a finite lifetime per particle.
    pub(super) fn spiral(&mut self, centre: V3, radius: f32, height: f32, col: V3, amount: f32) {
        if self.warming || amount < 0.001 {
            return;
        }
        for i in 1..=222 {
            let up = (rand(i, 363) + self.f.time * (0.28 + 0.053 * rand(i, 898))).fract();
            let angle = up * TAU * 1.7 + (i % 3) as f32 * TAU / 3. + self.f.time * 2.4 + rand(i, 692) * 0.42;
            let r = radius * (0.18 + 0.85 * up) * (0.86 + rand(i, 62) * 0.3);
            let at = add(centre, [r * angle.cos(), height * up, r * angle.sin()]);
            let a = (PI * up).sin() * amount;
            let pattern = if i % 7 == 0 { "particle/glitter_4" } else { "particle/spark_2" };
            self.sprite(pattern, at, (0.034 + rand(i, 313) * 0.096) * height.sqrt(), angle, scale(col, 3.31), a, true);
        }
    }

    /// Impulse, drag and gravity, in blocks and seconds. Water has a shorter flight
    /// and a stronger vertical impulse than the dust left by a departing player.
    pub(super) fn scatter(&mut self, origin: V3, age: f32, force: f32, col: V3, splash: bool) {
        if self.warming || !(0.0..3.4).contains(&age) {
            return;
        }
        for i in 1..=300 {
            let a = rand(i, 53) * TAU;
            let dt = age - rand(i, 61) * if splash { 0.15 } else { 0.48 };
            if dt < 0. {
                continue;
            }
            let life = if splash { 0.43 + rand(i, 327) * 0.59 } else { 0.7 + rand(i, 352) * 2. };
            let k = dt / life;
            if k >= 1. {
                continue;
            }
            let radial = force * (0.23 + rand(i, 161)) * if splash { dt } else { (1. - (-dt * 1.38).exp()) * 0.83 };
            let y = if splash { dt * (1.9 + rand(i, 333) * 6.8 - 7.9 * dt) } else { rand(i, 33) * 1.64 + (rand(i, 444) - 0.24) * force * dt - dt * dt * 0.27 };
            if splash && y < 0. {
                continue;
            }
            let p = add(origin, [radial * a.cos(), y, radial * a.sin()]);
            let tex = if splash {
                ["particle/splash_0", "particle/splash_1", "particle/splash_2", "particle/splash_3"][(k * 4.) as usize]
            } else if i % 4 == 0 {
                "particle/glitter_4"
            } else {
                "particle/spark_2"
            };
            let size = if splash { 0.09 + 0.15 * rand(i, 362) } else { 0.044 + rand(i, 451) * 0.108 };
            self.sprite(tex, p, size * (1. - 0.55 * k), a + dt * 2., scale(col, 3.85), s(k, 1., 0.5), !splash);
        }
    }

    /// The opening into the village is drafted one square at a time, then the
    /// glass outline gains thickness until it is a completely solid jewel.
    pub(super) fn trace(&mut self, m: Affine, extent: f32, draw: f32, alpha: f32) {
        if self.warming || alpha < 0.001 {
            return;
        }
        for j in 0..144 {
            if j as f32 >= draw * 144. {
                break;
            }
            let p = scale(heart_point(TAU * j as f32 / 144.), extent);
            let at = m.apply(p.map(|x| (x * 14.).round() / 14.));
            self.sprite("particle/glitter_2", at, extent * 0.102, 0., scale(WHITE, 4.), alpha, true);
            if j > 0 {
                let previous = scale(heart_point(TAU * (j - 1) as f32 / 144.), extent);
                self.rod(m.apply(previous), at, extent * 0.013 * alpha, "block/sea_lantern", 3.1);
            }
        }
    }

    pub(super) fn heart(&mut self, m: Affine, opacity: f32, rose: bool) {
        if opacity < 0.001 {
            return;
        }
        let id = id_of(&["faceted-heart"]);
        let found = self.film.cache().models.get(&id).cloned();
        let mesh = found.unwrap_or_else(|| {
            let mesh = Arc::new(cut_heart(&self.film.pack, id));
            self.film.cache().models.insert(id, mesh.clone());
            mesh
        });
        self.draw(&mesh, m, opacity);
        if self.warming {
            return;
        }
        let size = len(m.m[0]);
        self.lamp(m.apply([-0.25, 0.42, 0.82]), scale([1.5, 0.14, 0.26], opacity), size * 2.4);
        self.lamp(m.apply([0.38, 0.56, 0.51]), scale([1.2, 0.62, 0.81], opacity), size * 1.3);
        if rose {
            for j in 0..56 {
                let a = TAU * j as f32 / 56.;
                let mut p = scale(heart_point(a), 0.92);
                p[2] = 0.30 + 0.05 * (6. * a).cos();
                self.tile(m.then_inner(&place(p, [0., 0., 0.8 - a], 1.)), "block/flowering_azalea_leaves", 0.238, 0.238, 0., opacity);
                if j % 2 == 0 {
                    self.tile(m.then_inner(&place(add(p, [0., 0.06, 0.085]), [0., 0., a * 1.5], 1.)), "block/rose_bush_top", 0.31, 0.31, 0.76, opacity);
                }
            }
        }
    }

    /// Interlocked links follow the helix, with alternate links turned a quarter turn.
    pub(super) fn bind(&mut self, m: Affine, wrap: f32, spin: f32) {
        if self.warming || wrap < 0.008 {
            return;
        }
        let centre = |u: f32| {
            let a = spin + u * TAU * 2.63;
            let r = 0.68 + 0.45 * (u * PI).sin() + 0.38 * (1. - wrap);
            [r * a.cos(), (u - 0.5) * 1.94, r * 0.57 * a.sin()]
        };
        let scale = len(m.m[0]);
        for j in 0..(wrap * 116.) as usize {
            let u = (j as f32 + 0.5) / 116.;
            let p = centre(u);
            let tangent = norm(sub(centre(u + 0.002), p));
            let outward = norm(cross(tangent, UP));
            let perp = if j % 2 == 0 { outward } else { norm(cross(tangent, outward)) };
            let link = |x: f32, y: f32| m.apply(add(p, add(voxel::scale(tangent, x * 0.082), voxel::scale(perp, y * 0.037))));
            let points = [link(-1., 1.), link(1., 1.), link(1., -1.), link(-1., -1.)];
            for i in 0..4 {
                self.rod(points[i], points[(i + 1) % 4], 0.0097 * scale, "block/gold_block", 4.4);
            }
        }
    }
}

/// A rounded voxel volume carved from ruby, coral and rose glass colours. The cut is
/// continuous through the sides. Only exposed faces go into the retained mesh.
fn cut_heart(pack: &Pack, id: u64) -> Mesh {
    let mut chunk = Built { lo: [-1.1, -1.1, -0.5], hi: [1.1, 1.1, 0.5], ..Built::default() };
    let cell = 1. / 22.;
    let point = |x: i32, y: i32, z: i32| [x as f32 * cell, y as f32 * cell, z as f32 * cell];
    let inside = |x: i32, y: i32, z: i32| {
        let [x, y, z] = point(x, y, z);
        let v = (y - 0.015) * 1.14;
        let h = x * x * 1.28 + v * v + z * z * 6.8 - 1.;
        h * h * h - (1.22 * x * x + 0.12 * z * z) * v * v * v < 0.
    };
    for x in -24..=24 {
        for y in -24..=26 {
            for z in -11..=11 {
                if !inside(x, y, z) {
                    continue;
                }
                let p = point(x, y, z);
                let path = if y > 13 && (x + 10).abs() + ((y - 16) * 2).abs() < 7 && z > 4 {
                    "block/white_concrete"
                } else if z.abs() >= 8 && y > -5 || y >= 21 {
                    "block/pink_concrete"
                } else if z.abs() < 2 || y < -17 {
                    "block/red_nether_bricks"
                } else {
                    "block/red_concrete"
                };
                let layer = pack.small(path);
                let faces = voxel::DIRS.map(|[a, b, c]| (!inside(x + a, y + b, z + c)).then_some(FaceTex { layer, uv: [0., 0., 1., 1.] }));
                if faces.iter().all(Option::is_none) {
                    continue;
                }
                let tint = if path == "block/pink_concrete" { [255, 182, 193, 255] } else { [255; 4] };
                let base = Vertex { layer, overlay: NONE, tint, flags: flag::GLOSS, light: [255, 244, 50, 32], ..Vertex::default() };
                chunk.solid.cuboid(sub(p, [cell * 0.5; 3]), add(p, [cell * 0.5; 3]), &faces, base, &Affine::ID);
            }
        }
    }
    Mesh { id, chunks: vec![chunk] }
}
