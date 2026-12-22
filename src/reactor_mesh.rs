//! Cross sections in the workshop's coordinate system. One unit is the
//! radius of the front bezel. The camera looks along -Z. All metal, down
//! to the wire on the inductors, has a surface and a thickness.
use crate::mc_world::{add, cross, dot, lerp, norm, scale, sub, V3};
use std::f32::consts::{PI, TAU};

const BLACK: f32 = 0.;
const STEEL: f32 = 1.;
const CHROME: f32 = 2.;
const COPPER: f32 = 3.;
const BRASS: f32 = 4.;
const RED: f32 = 5.;
const CERAMIC: f32 = 6.;
const GLASS: f32 = 7.;
const LIGHT: f32 = 8.;
const CORE: f32 = 9.;
const AMBER: f32 = 10.;
const GRILLE: f32 = 11.;

#[derive(Default)]
pub(super) struct Mesh {
    // Position, normal, material, moving assembly.
    pub vertices: Vec<[f32; 8]>,
    pub indices: Vec<u32>,
    assembly: f32,
}

fn radial(a: f32, radius: f32, z: f32) -> V3 {
    [a.cos() * radius, a.sin() * radius, z]
}

impl Mesh {
    fn vertex(&mut self, p: V3, n: V3, material: f32) {
        self.vertices.push([p[0], p[1], p[2], n[0], n[1], n[2], material, self.assembly]);
    }

    fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.extend_from_slice(&[a, b, c, a, c, d]);
    }

    /// Turn a profile on a lathe. Only the metal flows around the axis,
    /// leaving a sharp edge between each machined face and its chamfer.
    fn turn(&mut self, mat: f32, origin: V3, arc: [f32; 2], steps: usize, profile: &[[f32; 2]]) {
        for edge in profile.windows(2) {
            let [[r0, z0], [r1, z1]] = [edge[0], edge[1]];
            let [nr, _, nz] = norm([z0 - z1, 0., r1 - r0]);
            for i in 0..=steps {
                let t = arc[0] + (arc[1] - arc[0]) * i as f32 / steps as f32;
                let n = radial(t, nr, nz);
                let k = self.vertices.len() as u32;
                self.vertex(add(origin, radial(t, r0, z0)), n, mat);
                self.vertex(add(origin, radial(t, r1, z1)), n, mat);
                if i > 0 {
                    self.quad(k - 2, k - 1, k + 1, k);
                }
            }
        }
        // The milled ends of an interrupted ring.
        if arc[1] - arc[0] < TAU - 0.0001 {
            for (a, dir) in [(arc[0], -1.), (arc[1], 1.)] {
                let n = radial(a + PI * 0.5, dir, 0.);
                let first = self.vertices.len() as u32;
                for (i, &[r, z]) in profile.iter().enumerate() {
                    self.vertex(add(origin, radial(a, r, z)), n, mat);
                    if i >= 2 {
                        self.indices.extend_from_slice(&[first, first + i as u32 - 1, first + i as u32]);
                    }
                }
            }
        }
    }

    fn ring(&mut self, mat: f32, profile: &[[f32; 2]]) {
        self.turn(mat, [0.; 3], [0., TAU], if profile[0][0] > 0.70 { 256 } else { 160 }, profile);
    }

    fn band(&mut self, mat: f32, r0: f32, r1: f32, z: f32, b: f32) {
        self.ring(mat, &[[r0, z - 0.085], [r0, z - b], [r0 + b, z], [r1 - b, z], [r1, z - b], [r1, z - 0.085]]);
    }

    fn sector(&mut self, mat: f32, a: f32, half: f32, r: [f32; 2], z: f32, b: f32) {
        self.turn(
            mat,
            [0.; 3],
            [a - half, a + half],
            (half * 68.).ceil() as usize,
            &[[r[0], z - 0.054], [r[0], z - b], [r[0] + b, z], [r[1] - b, z], [r[1], z - b], [r[1], z - 0.054]],
        );
    }

    fn screw(&mut self, a: f32, r: f32, z: f32, radius: f32, mat: f32) {
        let q = radial(a, r, z + 0.001);
        let side = |m: &mut Mesh, kind, n, profile: &[[f32; 2]]| {
            let profile: Vec<_> = profile.iter().map(|[r, z]| [r * radius, z * radius]).collect();
            m.turn(kind, q, [a, a + TAU], n, &profile);
        };
        side(self, BLACK, 16, &[[0., 0.], [1.16, 0.]]);
        side(self, mat, 20, &[[0.39, 0.22], [0.48, 0.30], [0.85, 0.30], [1., 0.14], [1., 0.]]);
        side(self, BLACK, 6, &[[0., 0.14], [0.43, 0.14], [0.43, 0.26]]);
    }

    /// A continuous wire wound on a rounded rectangular former. The tangent
    /// advances around the torus a full pitch on every revolution.
    fn coil(&mut self, a: f32) {
        const TURNS: usize = 9;
        const STEPS: usize = TURNS * 24;
        const SIDES: u32 = 10;
        let point = |t: f32| {
            let (s, c) = (t * TAU * TURNS as f32).sin_cos();
            let round = |v: f32| v * (1.42 - 0.42 * v * v);
            radial(a + (t - 0.5) * 0.226, 0.660 + 0.128 * round(c), 0.025 + 0.117 * round(s))
        };
        for i in 0..=STEPS {
            let t = i as f32 / STEPS as f32;
            let p = point(t);
            let d = norm(sub(point(t + 0.0002), point(t - 0.0002)));
            let n = norm(cross(d, radial(a + (t - 0.5) * 0.226 + PI * 0.5, 1., 0.)));
            let b = cross(d, n);
            let first = self.vertices.len() as u32;
            for k in 0..SIDES {
                let (s, c) = (TAU * k as f32 / SIDES as f32).sin_cos();
                let normal = add(scale(n, c), scale(b, s));
                self.vertex(add(p, scale(normal, 0.0076)), normal, COPPER);
                if i != 0 {
                    let x = first + k;
                    let y = first + (k + 1) % SIDES;
                    self.quad(x - SIDES, y - SIDES, y, x);
                }
            }
        }
    }

    fn optic(&mut self) {
        self.assembly = 1.;
        self.ring(BLACK, &[[0., -0.15], [0.51, -0.15], [0.53, 0.046]]);
        self.ring(CORE, &[[0., 0.006], [0.075, 0.002], [0.16, -0.011], [0.205, -0.026], [0.228, -0.038]]);
        self.ring(CHROME, &[[0.202, -0.044], [0.215, 0.024], [0.224, 0.032], [0.242, 0.032], [0.253, 0.02], [0.253, -0.02]]);
        self.band(BLACK, 0.248, 0.282, 0.033, 0.006);
        self.band(LIGHT, 0.26, 0.268, 0.034, 0.002);
        self.band(STEEL, 0.277, 0.31, 0.072, 0.007);
        self.band(BRASS, 0.307, 0.319, 0.057, 0.004);
        self.ring(GLASS, &[[0.315, -0.06], [0.33, -0.033], [0.412, -0.033], [0.45, -0.087]]);
        self.band(STEEL, 0.429, 0.511, 0.042, 0.016);
        self.band(CHROME, 0.417, 0.43, 0.016, 0.005);
        self.band(BLACK, 0.448, 0.488, 0.044, 0.006);
        for i in 0..12 {
            let a = TAU * i as f32 / 12.;
            self.sector(STEEL, a, 0.087, [0.28, 0.455], 0.071, 0.012);
            self.sector(BLACK, a, 0.041, [0.336, 0.405], 0.073, 0.005);
            self.screw(a, 0.30, 0.074, 0.012, CHROME);
            self.sector(CHROME, a + PI / 12., 0.157, [0.329, 0.348], 0.017, 0.006);
            self.sector(BRASS, a + PI / 12., 0.182, [0.448, 0.489], 0.055, 0.007);
            self.screw(a + PI / 12., 0.468, 0.056, 0.014, BLACK);
        }
        // Twelve leaves on separate pivots, between the emitter and its bezel.
        for i in 0..12 {
            self.assembly = (20 + i) as f32;
            let a = i as f32 * TAU / 12.;
            self.sector(if i % 2 == 0 { STEEL } else { BLACK }, a, 0.263, [0.024, 0.208], 0.017, 0.005);
            self.sector(BRASS, a, 0.26, [0.022, 0.038], 0.020, 0.003);
        }
    }

    fn induction(&mut self) {
        self.assembly = 0.;
        self.ring(BLACK, &[[0.45, -0.17], [0.89, -0.17], [0.92, 0.025]]);
        self.band(STEEL, 0.50, 0.53, 0.085, 0.007);
        self.band(LIGHT, 0.529, 0.535, 0.048, 0.002);
        // Domed quartz. Its walls refract the emitter into a bright rim.
        self.ring(
            GLASS,
            &[
                [0.549, -0.07],
                [0.549, 0.048],
                [0.557, 0.084],
                [0.577, 0.102],
                [0.606, 0.111],
                [0.664, 0.114],
                [0.715, 0.111],
                [0.742, 0.104],
                [0.761, 0.082],
                [0.769, 0.041],
                [0.769, -0.07],
            ],
        );
        self.band(CERAMIC, 0.798, 0.838, 0.07, 0.008);
        for i in 0..12 {
            let a = TAU * i as f32 / 12.;
            self.coil(a);
            for s in [-1., 1.] {
                self.sector(BLACK, a + s * 0.143, 0.022, [0.501, 0.83], 0.149, 0.012);
                self.sector(CHROME, a + s * 0.14, 0.012, [0.5, 0.834], 0.157, 0.008);
            }
            self.sector(STEEL, a, 0.126, [0.474, 0.552], 0.159, 0.016);
            self.sector(STEEL, a, 0.128, [0.761, 0.849], 0.157, 0.016);
            self.screw(a, 0.51, 0.16, 0.021, BLACK);
            self.screw(a, 0.805, 0.158, 0.021, CHROME);
            self.sector(CERAMIC, a + PI / 12., 0.069, [0.775, 0.847], 0.122, 0.012);
            self.sector(BLACK, a + PI / 12., 0.037, [0.788, 0.832], 0.123, 0.008);
        }
    }

    fn case(&mut self) {
        self.assembly = 2.;
        self.ring(
            STEEL,
            &[
                [0.815, -0.12],
                [0.838, 0.124],
                [0.848, 0.155],
                [0.862, 0.161],
                [0.869, 0.158],
                [0.873, 0.14],
                [0.879, 0.136],
                [0.894, 0.134],
                [0.896, 0.115],
                [0.974, 0.115],
                [0.977, 0.149],
                [0.99, 0.149],
                [1.01, 0.127],
                [1.018, -0.10],
            ],
        );
        self.band(BLACK, 0.895, 0.975, 0.126, 0.008);
        self.band(BRASS, 0.878, 0.887, 0.141, 0.003);
        self.band(CHROME, 0.98, 0.989, 0.152, 0.003);
        self.band(BLACK, 1.008, 1.08, 0.027, 0.012);
        self.band(AMBER, 1.024, 1.032, 0.046, 0.002);
        for i in 0..12 {
            let a = (i as f32 + 0.5) * TAU / 12.;
            self.sector(STEEL, a, 0.158, [0.90, 0.974], 0.146, 0.009);
            self.sector(BLACK, a, 0.128, [0.926, 0.948], 0.147, 0.005);
            self.sector(LIGHT, a, 0.122, [0.931, 0.941], 0.148, 0.002);
            self.screw(a + PI / 12., 0.94, 0.127, 0.029, STEEL);
            for d in [-0.194, 0.194] {
                self.sector(CHROME, a + d, 0.005, [0.922, 0.953], 0.133, 0.004);
            }
        }
        self.assembly = 3.;
        self.band(STEEL, 1.045, 1.14, 0., 0.02);
        self.band(GRILLE, 1.108, 1.40, -0.05, 0.022);
        self.band(BLACK, 1.365, 1.46, -0.06, 0.028);
        for i in 0..8 {
            let a = (i as f32 + 0.5) * PI / 4.;
            self.sector(RED, a, 0.376, [1.088, 1.336], 0.041, 0.036);
            self.sector(RED, a, 0.232, [1.032, 1.192], 0.089, 0.023);
            self.sector(BLACK, a, 0.178, [1.067, 1.114], 0.091, 0.009);
            for j in -5..=5 {
                self.sector(if i % 2 == 0 { BRASS } else { STEEL }, a + j as f32 * 0.029, 0.006, [1.068, 1.113], 0.103, 0.004);
            }
            for sign in [-1., 1.] {
                let base = a + 0.29 * sign;
                self.screw(base, 1.214, 0.043, 0.024, STEEL);
                self.sector(BLACK, base, 0.022, [1.247, 1.285], 0.044, 0.006);
            }
            self.sector(BLACK, a, 0.217, [1.234, 1.287], 0.042, 0.005);
            self.sector(RED, a, 0.211, [1.241, 1.277], 0.05, 0.007);
            self.sector(STEEL, a, 0.204, [1.303, 1.326], 0.043, 0.007);
        }
    }

    /// A folded shield panel. Adjacent plates have different rake angles so
    /// that a reflection travels over the crease as the work lights move.
    fn plate(&mut self, mat: f32, outline: &[V3], b: f32) {
        let c = scale(outline.iter().copied().fold([0.; 3], add), 1. / outline.len() as f32);
        let top = [0., 0., 1.];
        let corner = |i: usize| {
            let p = outline[i % outline.len()];
            let q = sub(p, c);
            let d = [q[0], q[1], 0.];
            add(p, scale(norm(d), -b.min(dot(d, d).sqrt() * 0.22)))
        };
        let outward = |n: V3, dir: V3| if dot(n, dir) < 0. { scale(n, -1.) } else { n };
        let face = |i| outward(norm(cross(sub(corner(i), c), sub(corner(i + 1), c))), top);
        let normal = norm((0..outline.len()).map(face).fold([0.; 3], add));
        let vertex = |i| norm(lerp(normal, norm(add(face(i + outline.len() - 1), face(i))), 0.5));
        for i in 0..outline.len() {
            let (a, d) = (outline[i], outline[(i + 1) % outline.len()]);
            let (p, q) = (corner(i), corner(i + 1));
            let (n, m) = (vertex(i), vertex(i + 1));
            let k = self.vertices.len() as u32;
            for (x, v) in [(c, normal), (p, n), (q, m)] {
                self.vertex(x, v, mat);
            }
            self.indices.extend_from_slice(&[k, k + 1, k + 2]);
            let lower = |v| sub(v, scale(top, b * 0.68));
            let wall = outward(norm(cross(sub(d, a), top)), sub(a, c));
            let mid = norm(lerp(n, wall, 0.5));
            let start = k + 3;
            for (pos, normal) in [(p, n), (q, m), (lower(a), mid), (lower(d), mid), (sub(a, scale(top, 0.082)), wall), (sub(d, scale(top, 0.082)), wall)] {
                self.vertex(pos, normal, mat);
            }
            self.quad(start, start + 1, start + 3, start + 2);
            self.quad(start + 2, start + 3, start + 5, start + 4);
        }
    }

    // The lens seats in a split saddle. Its two arms carry power to
    // the projection decks and fold against the bottom rail during lyrics.
    fn saddle(&mut self) {
        self.assembly = 4.;
        self.band(BLACK, 1.215, 1.49, -0.175, 0.043);
        self.assembly = 5.;
        for side in [-1., 1.] {
            let mut plate = |material, b, points: &[V3]| {
                self.plate(material, &points.iter().map(|&[x, y, z]| [side * x, y, z]).collect::<Vec<_>>(), b);
            };
            plate(
                BLACK,
                0.047,
                &[[0.0, -0.62, -0.76], [1.14, -0.48, -0.59], [2.12, -0.94, -0.25], [3.62, -1.025, -0.39], [3.72, -1.67, -0.40], [0., -2.8, -0.45]],
            );
            plate(STEEL, 0.019, &[[0.925, -1.16, -0.13], [1.325, -0.54, -0.21], [1.938, -0.947, -0.11], [1.797, -1.18, -0.12], [1.219, -1.34, -0.2]]);
            plate(BRASS, 0.014, &[[1.31, -0.521, -0.166], [1.378, -0.487, -0.19], [1.972, -0.891, -0.147], [1.92, -0.981, -0.102]]);
            plate(GRILLE, 0.018, &[[1.225, -1.133, -0.092], [1.362, -0.719, -0.11], [1.83, -1.052, -0.066], [1.566, -1.145, -0.092]]);
            plate(GRILLE, 0.021, &[[0., -1.11, -0.37], [1.25, -1.15, -0.36], [2.83, -1.34, -0.368], [1.02, -2.36, -0.276], [0., -2.63, -0.283]]);
            plate(BLACK, 0.03, &[[0., -1.036, -0.252], [1.14, -1.156, -0.222], [1.03, -1.548, -0.211], [0.65, -1.792, -0.105], [0., -1.946, -0.058]]);
            plate(STEEL, 0.022, &[[0.01, -1.589, -0.099], [0.52, -1.527, -0.059], [0.970, -1.384, -0.116], [0.629, -1.644, -0.022], [0.01, -1.763, -0.036]]);
            plate(
                RED,
                0.04,
                &[
                    [0.41, -1.49, -0.279],
                    [1.40, -1.174, -0.059],
                    [2.428, -1.072, -0.198],
                    [3.20, -1.248, -0.301],
                    [2.50, -1.53, -0.188],
                    [0.92, -1.754, -0.182],
                ],
            );
            plate(BRASS, 0.019, &[[1.457, -1.25, -0.061], [2.414, -1.129, -0.125], [2.919, -1.241, -0.183], [2.388, -1.218, -0.081]]);
            plate(BLACK, 0.026, &[[1.802, -1.079, -0.096], [1.936, -0.938, -0.051], [2.702, -0.966, -0.117], [2.83, -1.102, -0.18], [2.485, -1.11, -0.08]]);
            plate(LIGHT, 0.008, &[[1.932, -0.99, -0.038], [1.991, -0.958, -0.031], [2.577, -0.974, -0.047], [2.64, -1.008, -0.082]]);
        }
        self.assembly = 6.;
        for sign in [-1., 1.] {
            let mut plate = |material, b, points: &[V3]| {
                self.plate(material, &points.iter().map(|&[x, y, z]| [x, y * sign, z]).collect::<Vec<_>>(), b);
            };
            plate(
                BLACK,
                0.038,
                &[[-3.72, -0.01, -0.54], [-3.35, 1.43, -0.42], [-2.08, 1.22, -0.47], [-1.11, 1.33, -0.38], [-0.42, 0.92, -0.39], [-0.12, -0.04, -0.38]],
            );
            plate(
                RED,
                0.061,
                &[[-3.45, 0.538, -0.19], [-3.46, 1.42, -0.42], [-1.9, 1.17, -0.27], [-0.73, 1.13, -0.4], [-1.35, 0.612, -0.22], [-2.23, 0.742, -0.21]],
            );
            plate(BRASS, 0.013, &[[-3.29, 0.512, -0.192], [-2.13, 0.76, -0.155], [-1.31, 0.63, -0.137], [-1.48, 0.562, -0.117], [-2.13, 0.652, -0.013]]);
            plate(GRILLE, 0.013, &[[-3.61, 0., -0.09], [-3.54, 0.439, -0.12], [-2.08, 0.62, -0.069], [-1.31, 0.46, -0.101], [-0.89, 0., -0.104]]);
            plate(STEEL, 0.018, &[[-3.49, 0.02, -0.091], [-2.16, 0.181, -0.061], [-1.28, 0.118, -0.037], [-1.18, 0.014, -0.054]]);
            plate(LIGHT, 0.007, &[[-3.24, 0.312, -0.086], [-2.04, 0.484, -0.025], [-1.418, 0.374, -0.048], [-2.118, 0.42, -0.052]]);
        }
    }

    fn shielding(&mut self) {
        for s in [-1., 1.] {
            let mut plate = |part, mat, b, points: &[V3]| {
                self.assembly = part;
                let mirrored: Vec<_> = points.iter().map(|&[x, y, z]| [x * s, y, z]).collect();
                self.plate(mat, &mirrored, b);
            };
            // Upper fairing, gold leading edge and recessed running light.
            plate(8., BLACK, 0.022, &[[0.19, 1.22, 0.03], [1.94, 1.16, 0.22], [1.79, 0.51, 0.18], [1.37, 0.55, 0.03], [0.69, 0.78, -0.23]]);
            plate(8., RED, 0.026, &[[0.18, 1.12, -0.14], [1.37, 1.21, 0.30], [1.76, 1.08, 0.36], [1.34, 0.82, 0.13], [0.51, 0.94, -0.07]]);
            plate(
                8.,
                RED,
                0.022,
                &[[0.51, 0.925, -0.09], [1.34, 0.814, 0.12], [1.88, 1.15, 0.38], [1.65, 0.81, 0.26], [1.32, 0.664, 0.07], [0.74, 0.82, -0.13]],
            );
            plate(
                8.,
                BRASS,
                0.014,
                &[[0.75, 0.806, -0.11], [1.327, 0.648, 0.07], [1.66, 0.794, 0.26], [1.47, 0.625, 0.15], [1.325, 0.593, 0.036], [0.87, 0.729, -0.11]],
            );
            plate(8., CHROME, 0.01, &[[0.88, 0.709, -0.10], [1.33, 0.571, 0.033], [1.47, 0.605, 0.13], [1.36, 0.527, 0.045], [0.98, 0.635, -0.082]]);
            plate(8., LIGHT, 0.006, &[[0.91, 0.696, -0.079], [1.32, 0.567, 0.053], [1.44, 0.59, 0.13], [1.35, 0.548, 0.07], [1.01, 0.646, -0.046]]);
            // Sliding side shell, exposed black lattice and stacked louvers.
            plate(9., GRILLE, 0.016, &[[1.31, 0.55, -0.12], [1.96, 1.03, 0.16], [2.12, -1.03, 0.19], [1.35, -0.54, -0.05], [1.46, 0., 0.]]);
            plate(9., RED, 0.037, &[[1.52, 0.69, 0.08], [1.91, 1.18, 0.33], [2.12, -0.03, 0.47], [1.73, -0.34, 0.29], [1.59, 0.1, 0.18]]);
            plate(9., BRASS, 0.018, &[[1.48, 0.635, 0.02], [1.581, 0.095, 0.164], [1.734, -0.362, 0.293], [1.59, -0.245, 0.146], [1.446, 0.28, 0.034]]);
            for i in 0..7 {
                let d = i as f32 * 0.089;
                let x = 1.4 + (d * 3.).sin() * 0.075;
                let y = 0.41 - d;
                plate(9., STEEL, 0.006, &[[x, y, -0.007], [x + 0.20, y + 0.056, 0.027], [x + 0.20, y + 0.01, 0.027], [x + 0.024, y - 0.032, 0.]]);
            }
            // Lower shield, clear-coated facets and recessed copper seam.
            plate(10., BLACK, 0.026, &[[0.09, -1.2, -0.08], [1.44, -0.37, -0.13], [2., -0.36, 0.24], [2.1, -1.34, 0.14]]);
            plate(10., RED, 0.032, &[[1.39, -0.412, 0.075], [1.67, -0.197, 0.228], [2., -0.30, 0.32], [2.03, -1.02, 0.154], [1.54, -0.76, 0.11]]);
            plate(10., BRASS, 0.018, &[[0.36, -1.055, -0.037], [0.99, -0.78, 0.07], [1.39, -0.515, 0.074], [1.29, -0.743, 0.135], [0.96, -0.897, 0.13]]);
            plate(10., RED, 0.027, &[[0.25, -1.165, -0.07], [0.97, -0.914, 0.133], [1.29, -0.748, 0.15], [1.68, -1.21, 0.32]]);
            plate(10., RED, 0.037, &[[1.28, -0.737, 0.136], [1.388, -0.527, 0.064], [1.53, -0.782, 0.115], [2.01, -1.04, 0.156], [1.63, -1.27, 0.305]]);
            plate(10., STEEL, 0.011, &[[0.57, -0.916, -0.078], [1.26, -0.553, -0.06], [0.968, -0.755, 0.06]]);
            plate(10., AMBER, 0.005, &[[1.097, -0.694, 0.07], [1.394, -0.476, 0.087], [1.35, -0.523, 0.082], [1.107, -0.702, 0.077]]);
        }
    }

    /// Extrude the same letter outlines the lyrics use. Keep the bevel
    /// on the outside of each stroke so even small counters stay open.
    fn title(&mut self) {
        use super::super::{text, Face};
        for (i, (line, y, width, mat)) in [("AC/DC", 0.293, 0.33, 13.), ("BACK IN", 0.105, 0.945, 13.), ("BLACK", -0.134, 0.945, 12.)].into_iter().enumerate() {
            self.assembly = (12 + i) as f32;
            let txt = text(Face::HeavySlanted, line);
            let size = width / txt.width;
            let bevel = size * 0.013;
            for (shape, offset) in &txt.letters {
                let cut = shape.cut(0.002);
                let pos = |n: usize| {
                    let p = (*offset + cut.points[n]) * size;
                    [p.x, y - p.y, 0.]
                };
                let base = self.vertices.len() as u32;
                for j in 0..cut.points.len() {
                    self.vertex(pos(j), [0., 0., 1.], mat);
                }
                self.indices.extend(cut.fill.iter().map(|j| base + j));
                let mut first = 0;
                for &end in &cut.ends {
                    let rim = self.vertices.len() as u32;
                    for j in first..end {
                        let point = pos(j);
                        let normal = |a, b| {
                            let [x, y, _] = sub(pos(b), pos(a));
                            norm([-y, x, 0.])
                        };
                        let before = normal(if j == first { end - 1 } else { j - 1 }, j);
                        let after = normal(j, if j + 1 == end { first } else { j + 1 });
                        let n = norm(add(before, after));
                        let outer = add(point, scale(n, bevel / dot(n, after).max(0.52)));
                        self.vertex(point, norm(add(scale(n, 0.38), [0., 0., 1.])), CHROME);
                        self.vertex(sub(outer, [0., 0., bevel]), norm(add(n, [0., 0., 0.39])), CHROME);
                        self.vertex(sub(outer, [0., 0., bevel]), n, BRASS);
                        self.vertex(sub(outer, [0., 0., size * 0.093]), n, STEEL);
                    }
                    for j in first..end {
                        let k = rim + 4 * (j - first) as u32;
                        let l = if j + 1 == end { rim } else { k + 4 };
                        self.quad(k, l, l + 1, k + 1);
                        self.quad(k + 2, l + 2, l + 3, k + 3);
                    }
                    first = end;
                }
            }
        }
    }

    pub fn build() -> Self {
        let mut m = Mesh::default();
        m.optic();
        m.induction();
        m.case();
        m.saddle();
        m.shielding();
        m.title();
        m
    }
}
