//! The light of the world of blocks, as a path-traced shader gives a game of blocks: the sun's
//! shadows (the moon's by night) cast by everything onto everything; the sky's light, dimmer in
//! corners and under leaves; lamps, flames and her wings lighting what stands near them; leaves
//! glowing with the sun behind them; a sky bright about its sun, with clouds of blocks drifting
//! over and their shadows on the ground; beams where the sun finds a gap in the leaves; water
//! that mirrors the world and the sky; light dancing on the floor under water; and how the eye
//! takes it all in, the brightest rolled off softly. Built anew each frame from the world as it
//! stands.

use super::*;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

// -------------------------------------------------------------------------------- quality ----

/// How much of the light a frame can afford (2 all of it, 1 most, 0 the least): lowered while
/// frames cost more than they should and raised when they cost little, so that a small computer
/// keeps its pace and a large one gets everything.
static TIER: AtomicU8 = AtomicU8::new(2);
/// What a frame of the world has cost lately (µs, a running mean).
static COST: AtomicU32 = AtomicU32::new(0);

pub(super) fn tier() -> usize {
    usize::from(TIER.load(Ordering::Relaxed))
}

/// Notes what a frame of the world cost (µs) and settles the tier by it.
pub(super) fn spent(us: u32) {
    let mean = (COST.load(Ordering::Relaxed) as f32 * 0.92 + us as f32 * 0.08) as u32;
    COST.store(mean, Ordering::Relaxed);
    let tier = TIER.load(Ordering::Relaxed);
    let to = match mean {
        m if m > 11_000 && tier > 0 => tier - 1,
        m if m < 4_000 && tier < 2 => tier + 1,
        _ => return,
    };
    TIER.store(to, Ordering::Relaxed);
    COST.store(7_000, Ordering::Relaxed);
}

// ------------------------------------------------------------------------------ the light ----

/// How strongly the sun lights a face turned full to it, the sky one turned up and the ground one
/// turned down, before the colour of each.
const SUN_LIGHT: f32 = 0.74;
const SKY_LIGHT: f32 = 0.42;
const GROUND_LIGHT: f32 = 0.14;
/// What a glow of strength 1 gives as a lamp.
const LAMP_LIGHT: f32 = 2.6;
/// How wide a column of the world is in which the lamps that may reach it are listed (blocks), and
/// how many columns a side the list has about the eye (as far as a lamp may stand and reach).
const LAMP_COLUMN: f32 = 8.0;
const COLUMNS: i32 = 32;
/// Where the moon stands (as `sky` draws it).
pub(super) const MOON: V3 = [0.45, 0.18, 1.0];

/// A light near things: where, how far it reaches, and its colour times its strength.
struct Lamp {
    at: V3,
    reach: f32,
    colour: [f32; 3],
}

/// The light of one moment: the way to the sun (the moon by night) and its colour, the sky's light
/// and the ground's, what the sun's light cannot reach, the lamps, the clouds, the moment and the
/// eye.
pub(super) struct Sun {
    pub to: V3,
    pub colour: [f32; 3],
    sky: [f32; 3],
    ground: [f32; 3],
    pub day: bool,
    shadows: Shadows,
    lamps: Vec<Lamp>,
    /// The lamps whose light may fall in each column of the world about the eye, row by row from
    /// the column `first`.
    reached: Vec<Vec<u8>>,
    first: [i32; 2],
    pub clouds: Clouds,
    pub t: f32,
    pub eye: V3,
    /// Whether the world has water near the eye to mirror it.
    pub mirror: bool,
    /// The height of the water's face over a place under water.
    pub caustics: Option<f32>,
}

impl Sun {
    /// The light on `w` this moment, seen from `eye`, in `air`.
    pub(super) fn of(w: &World, eye: V3, air: &Air, t: f32) -> Sun {
        let to = unit(w.sun.unwrap_or(SUN));
        // (A colour as the light it gives: its hue, half toward white, as strong as the sun's.)
        let tint = |c: [u8; 3]| {
            let top = f32::from(c.into_iter().max().unwrap_or(1).max(1));
            std::array::from_fn(|k| mix(1.0, f32::from(c[k]) / top, 0.6) * air.light[k])
        };
        let mut lamps: Vec<Lamp> = w
            .glows
            .iter()
            .filter(|(at, reach, _, strong)| *strong > 0.02 && (0.5..=30.0).contains(reach) && far(*at, eye) < 70.0 + reach)
            .map(|&(at, reach, c, strong)| Lamp { at, reach: reach * 0.9, colour: c.map(|v| f32::from(v) / 255.0 * strong * LAMP_LIGHT) })
            .collect();
        let worth = |l: &Lamp| l.colour.iter().sum::<f32>() * l.reach / (far(l.at, eye) + 10.0);
        lamps.sort_unstable_by(|a, b| worth(b).total_cmp(&worth(a)));
        lamps.truncate([12, 24, 40][tier()]);
        let first = [eye[0], eye[2]].map(|v| (v / LAMP_COLUMN).floor() as i32 - COLUMNS / 2);
        let mut reached = vec![Vec::new(); (COLUMNS * COLUMNS) as usize];
        for (k, lamp) in lamps.iter().enumerate() {
            let [x0, z0] = [0, 2].map(|a| (((lamp.at[a] - lamp.reach) / LAMP_COLUMN).floor() as i32 - first[a / 2]).clamp(0, COLUMNS - 1));
            let [x1, z1] = [0, 2].map(|a| (((lamp.at[a] + lamp.reach) / LAMP_COLUMN).floor() as i32 - first[a / 2]).clamp(0, COLUMNS - 1));
            for (x, z) in (x0..=x1).flat_map(|x| (z0..=z1).map(move |z| (x, z))) {
                reached[(z * COLUMNS + x) as usize].push(k as u8);
            }
        }
        Sun {
            to,
            colour: air.light,
            sky: tint(air.sky[0]),
            ground: std::array::from_fn(|k| tint(air.haze)[k] * [1.0, 0.92, 0.8][k]),
            day: !air.stars,
            shadows: Shadows::of(w, to, eye),
            lamps,
            reached,
            first,
            clouds: Clouds { cover: w.clouds, drift: t * 0.8 },
            t,
            eye,
            mirror: false,
            caustics: w.caustics,
        }
    }

    /// The light on faces turned `n` (`leafy` for leaves): what is the same all over them, so that
    /// each corner of such a face is lit with only what changes from one to the next.
    pub(super) fn facing(&self, n: V3, leafy: bool) -> Lit<'_> {
        let facing = dot(n, self.to);
        let up = 0.5 + 0.5 * n[1];
        Lit {
            sun: self,
            n,
            facing,
            leafy: leafy && self.day,
            bias: self.shadows.bias(facing),
            direct: std::array::from_fn(|k| SUN_LIGHT * self.colour[k] * facing.max(0.0)),
            open: std::array::from_fn(|k| SKY_LIGHT * self.sky[k] * (0.35 + 0.65 * up) + GROUND_LIGHT * self.ground[k] * (1.0 - up)),
        }
    }

    /// The light on a point `p` of a face turned `n` (as `Lit::at` has it).
    pub(super) fn on(&self, p: V3, n: V3, open: f32, leafy: bool) -> [f32; 3] {
        self.facing(n, leafy).at(p, open)
    }

    /// The way to the light that shines in water and glass: the sun by day, the moon by night.
    pub(super) fn shine(&self) -> V3 {
        if self.day {
            self.to
        } else {
            unit(MOON)
        }
    }

    /// How brightly the light from `shine` glints off a face turned `n` at `p` (0-1+): a sharp
    /// spot where the eye sees the light mirrored in it, `sharp` how small.
    pub(super) fn glint(&self, p: V3, n: V3, sharp: i32) -> f32 {
        let v = unit(sub(p, self.eye));
        let r = sub(v, times(n, 2.0 * dot(v, n)));
        dot(r, self.shine()).max(0.0).powi(sharp)
    }
}

/// The light on faces turned one way (`Sun::facing`): the way, how much the sun's light falls on
/// them, how far the shadows forgive them, and the light of the sun and the sky (all of it) there.
pub(super) struct Lit<'a> {
    sun: &'a Sun,
    n: V3,
    facing: f32,
    leafy: bool,
    bias: f32,
    direct: [f32; 3],
    open: [f32; 3],
}

impl Lit<'_> {
    /// The light on a point `p` of such a face (0-1 a channel, more where the sun and the lamps
    /// add up): the sun's where it reaches, the sky's from above and the ground's from below (both
    /// less in a corner: `open`), the lamps' about it; leaves glow with the sun behind them.
    pub(super) fn at(&self, p: V3, open: f32) -> [f32; 3] {
        let sun = self.sun;
        // (One look at the shadows serves both the sun on a face and through a leaf.)
        let shade = match (self.facing > 0.0, self.leafy) {
            (true, _) => sun.shadows.past(p, self.n, self.bias),
            (false, true) => sun.shadows.past(p, sun.to, sun.shadows.bias(1.0)),
            _ => 0.0,
        };
        let direct = if self.facing > 0.0 { shade * sun.clouds.over(p, sun.to) } else { 0.0 };
        let mut l: [f32; 3] = std::array::from_fn(|k| self.direct[k] * direct + open * self.open[k]);
        if self.leafy {
            let behind = dot(unit(sub(p, sun.eye)), sun.to).max(0.0);
            let glow = 0.6 * behind * behind * behind * open * shade;
            for (k, warm) in [1.0, 0.96, 0.55].into_iter().enumerate() {
                l[k] += glow * sun.colour[k] * warm;
            }
        }
        let [x, z] = [p[0], p[2]].map(|v| (v / LAMP_COLUMN).floor() as i32);
        let (x, z) = (x - sun.first[0], z - sun.first[1]);
        let near = ((0..COLUMNS).contains(&x) && (0..COLUMNS).contains(&z)).then(|| &sun.reached[(z * COLUMNS + x) as usize]);
        for lamp in near.into_iter().flatten().map(|&k| &sun.lamps[usize::from(k)]) {
            let d = sub(lamp.at, p);
            let r2 = dot(d, d);
            if r2 < lamp.reach * lamp.reach {
                let r = r2.sqrt().max(0.01);
                let f = (1.0 - r2 / (lamp.reach * lamp.reach)).powi(2) * (0.3 + 0.7 * (dot(self.n, d) / r).max(0.0));
                for (k, c) in lamp.colour.iter().enumerate() {
                    l[k] += c * f;
                }
            }
        }
        l
    }
}

/// The eye's take on light (0-1 and more a channel): as it is up to three quarters, the brightest
/// rolled off softly toward full.
pub(super) fn seen(l: f32) -> f32 {
    if l < 0.75 {
        l.max(0.0)
    } else {
        1.0 - 0.25 / (1.0 + 4.0 * (l - 0.75))
    }
}

// ---------------------------------------------------------------------------- the shadows ----

/// What the sun sees: the world laid flat across the sun's way in squares (`step` blocks a side),
/// each holding how far toward the sun the first thing in its line stands.
struct Shadows {
    to: V3,
    u: V3,
    v: V3,
    step: f32,
    low: [f32; 2],
    wide: usize,
    high: usize,
    near: Vec<f32>,
}

impl Shadows {
    /// What the sun sees of `w` within reach of `eye`.
    fn of(w: &World, to: V3, eye: V3) -> Shadows {
        let u = unit(cross(to, if to[1].abs() > 0.95 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
        let v = cross(to, u);
        let reach = [70.0, 95.0, 120.0][tier()];
        let way = to.map(|c| if c > 0.0 { 1 } else { -1 });
        let solid = |c: [i32; 3]| w.solid.contains(&c);
        // (A block buried on the sun's side casts nothing of its own, nor does one inside a floor.)
        let hidden = |c: [i32; 3]| {
            let [x, y, z] = c;
            (solid([x + way[0], y, z]) && solid([x, y + way[1], z]) && solid([x, y, z + way[2]])) || (!solid([x, y + 1, z]) && solid([x - 1, y, z]) && solid([x + 1, y, z]) && solid([x, y, z - 1]) && solid([x, y, z + 1]))
        };
        let casters: Vec<&Cube> = w.cubes.iter().filter(|c| c.alpha > 0.4 && far(add(c.at, times(add(add(c.edges[0], c.edges[1]), c.edges[2]), 0.5)), eye) < reach && !c.cell.is_some_and(hidden)).collect();
        let corners = |c: &Cube| -> [V3; 8] { std::array::from_fn(|k| add(add(add(c.at, times(c.edges[0], (k & 1) as f32)), times(c.edges[1], (k >> 1 & 1) as f32)), times(c.edges[2], (k >> 2) as f32))) };
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for p in casters.iter().flat_map(|c| corners(c)) {
            let q = [dot(p, u), dot(p, v)];
            lo = [lo[0].min(q[0]), lo[1].min(q[1])];
            hi = [hi[0].max(q[0]), hi[1].max(q[1])];
        }
        if casters.is_empty() {
            return Shadows { to, u, v, step: 1.0, low: [0.0; 2], wide: 0, high: 0, near: Vec::new() };
        }
        // (Squares as large as the tier has them, doubled while there would be too many, on a grid
        // of their own size: so the shadows hold still while the eye moves.)
        let mut step = [1.0, 0.75, 0.5][tier()];
        while (hi[0] - lo[0]).max(hi[1] - lo[1]) / step > 800.0 {
            step *= 2.0;
        }
        let lo = lo.map(|v| (v / step).floor() * step);
        let (wide, high) = (((hi[0] - lo[0]) / step) as usize + 2, ((hi[1] - lo[1]) / step) as usize + 2);
        let mut near = vec![f32::NEG_INFINITY; wide * high];
        for c in casters {
            // (Each of the box's three ways as a measure: 0 on one of its faces, 1 on the other; how
            // it changes toward the sun, and from one square to the next across and up.)
            let d = dot(cross(c.edges[1], c.edges[2]), c.edges[0]);
            if d.abs() < 1e-6 {
                continue;
            }
            let m: [V3; 3] = std::array::from_fn(|k| times(cross(c.edges[(k + 1) % 3], c.edges[(k + 2) % 3]), 1.0 / d));
            let rate = m.map(|m| dot(m, to));
            let per = rate.map(|r| if r.abs() < 1e-6 { 0.0 } else { 1.0 / r });
            let (across, up) = (m.map(|m| dot(m, u) * step), m.map(|m| dot(m, v) * step));
            let (mut a, mut b) = ([f32::MAX; 2], [f32::MIN; 2]);
            for p in corners(c) {
                let q = [dot(p, u), dot(p, v)];
                a = [a[0].min(q[0]), a[1].min(q[1])];
                b = [b[0].max(q[0]), b[1].max(q[1])];
            }
            let (i0, j0) = (((a[0] - lo[0]) / step) as usize, ((a[1] - lo[1]) / step) as usize);
            let first = add(times(u, lo[0] + (i0 as f32 + 0.5) * step), times(v, lo[1] + (j0 as f32 + 0.5) * step));
            let s0 = m.map(|m| dot(m, sub(first, c.at)));
            for j in j0..=(((b[1] - lo[1]) / step) as usize).min(high - 1) {
                for i in i0..=(((b[0] - lo[0]) / step) as usize).min(wide - 1) {
                    let (mut t0, mut t1) = (f32::MIN, f32::MAX);
                    for k in 0..3 {
                        let s = s0[k] + (i - i0) as f32 * across[k] + (j - j0) as f32 * up[k];
                        if per[k] == 0.0 {
                            if !(0.0..=1.0).contains(&s) {
                                t0 = f32::MAX;
                            }
                            continue;
                        }
                        let (e0, e1) = (-s * per[k], (1.0 - s) * per[k]);
                        t0 = t0.max(e0.min(e1));
                        t1 = t1.min(e0.max(e1));
                    }
                    if t0 <= t1 {
                        let cell = &mut near[j * wide + i];
                        *cell = cell.max(t1);
                    }
                }
            }
        }
        Shadows { to, u, v, step, low: lo, wide, high, near }
    }

    fn at(&self, pu: f32, pv: f32) -> f32 {
        let (i, j) = (((pu - self.low[0]) / self.step).floor(), ((pv - self.low[1]) / self.step).floor());
        if i < 0.0 || j < 0.0 || i >= self.wide as f32 || j >= self.high as f32 {
            return f32::NEG_INFINITY;
        }
        self.near[j as usize * self.wide + i as usize]
    }

    /// How far the shadows forgive a face whose cosine to the sun is `facing`: the more it leans
    /// away from the sun, the more.
    fn bias(&self, facing: f32) -> f32 {
        let lean = (1.0 - facing * facing).max(0.0).sqrt() / facing.max(0.05);
        0.08 + self.step * (0.6 + 0.9 * lean.min(4.0))
    }

    /// Whether the sun reaches a point `p` of a face turned `n` (0 or 1), forgiven `bias` blocks.
    /// (The light between two corners of a face blends, so that a shadow's edge is soft across a
    /// block.)
    fn past(&self, p: V3, n: V3, bias: f32) -> f32 {
        if self.wide == 0 {
            return 1.0;
        }
        let q = add(p, times(n, 0.05));
        f32::from(u8::from(self.at(dot(q, self.u), dot(q, self.v)) <= dot(q, self.to) + bias))
    }

    /// Whether the sun reaches a point `p` of a face turned `n` (0 or 1).
    fn lit(&self, p: V3, n: V3) -> f32 {
        let facing = dot(n, self.to);
        if facing <= 0.0 {
            return 0.0;
        }
        self.past(p, n, self.bias(facing))
    }
}

// ----------------------------------------------------------------------------- the clouds ----

/// How high the clouds stand, how wide a cloud block is, and how deep.
const CLOUD_Y: f32 = 72.0;
const CLOUD_CELL: f32 = 12.0;
const CLOUD_DEEP: f32 = 4.0;

/// Clouds of blocks drifting high over the world: how much of the sky they cover, and how far the
/// wind has carried them.
pub(super) struct Clouds {
    pub cover: f32,
    drift: f32,
}

/// A smooth noise over the plane: 0-1, changing over about one unit.
fn noise(x: f32, y: f32, salt: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - i), smooth(y - j));
    let at = |a: i32, b: i32| rnd(hash(i as i32 + a, j as i32 + b), salt);
    mix(mix(at(0, 0), at(1, 0), fx), mix(at(0, 1), at(1, 1), fx), fy)
}

impl Clouds {
    /// Whether a cloud fills the cell `(i, j)` of the drifting grid: lumps a few cells across,
    /// ragged at their edges.
    fn cell(&self, i: i32, j: i32) -> bool {
        self.cover > 0.0 && 0.7 * noise(i as f32 / 3.2, j as f32 / 3.2, 301) + 0.3 * rnd(hash(i, j), 302) > 1.0 - 0.8 * self.cover
    }

    /// The cell over `(x, z)`.
    fn index(&self, x: f32, z: f32) -> (i32, i32) {
        (((x - self.drift) / CLOUD_CELL).floor() as i32, (z / CLOUD_CELL).floor() as i32)
    }

    /// How much of the sun reaches `p` past the clouds.
    fn over(&self, p: V3, to: V3) -> f32 {
        if self.cover <= 0.0 || to[1] <= 0.05 || p[1] >= CLOUD_Y {
            return 1.0;
        }
        let k = (CLOUD_Y - p[1]) / to[1];
        let (i, j) = self.index(p[0] + to[0] * k, p[2] + to[2] * k);
        if self.cell(i, j) {
            0.42
        } else {
            1.0
        }
    }
}

/// The clouds over the eye, far ones first: white blocks lit on top by the sun and grey below,
/// fading into the haze far off.
pub(super) fn clouds(cx: &mut Cx, eye: &Eye, air: &Air, sun: &Sun) {
    let c = &sun.clouds;
    if c.cover <= 0.0 {
        return;
    }
    let reach = [140.0, 200.0, 260.0][tier()];
    let (i0, j0) = c.index(eye.at[0] - reach, eye.at[2] - reach);
    let n = (2.0 * reach / CLOUD_CELL) as i32 + 2;
    let mut boxes: Vec<(f32, i32, i32)> = (i0..i0 + n)
        .flat_map(|i| (j0..j0 + n).map(move |j| (i, j)))
        .filter(|&(i, j)| c.cell(i, j))
        .map(|(i, j)| (far([i as f32 * CLOUD_CELL + c.drift + 6.0, CLOUD_Y + 2.0, j as f32 * CLOUD_CELL + 6.0], eye.at), i, j))
        .filter(|(d, _, _)| *d < reach)
        .collect();
    boxes.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let fade = cx.fade;
    for (depth, i, j) in boxes {
        let low = [i as f32 * CLOUD_CELL + c.drift, CLOUD_Y, j as f32 * CLOUD_CELL];
        let size = [CLOUD_CELL, CLOUD_DEEP, CLOUD_CELL];
        let haze = 1.0 - clear(depth * 0.5, air);
        // (Each face: its normal, and its corners from the box's low corner, in blocks.)
        for (normal, beside, corners) in [
            ([0.0, 1.0, 0.0], None, [[0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]),
            ([0.0, -1.0, 0.0], None, [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [0.0, 0.0, 1.0]]),
            ([-1.0, 0.0, 0.0], Some((i - 1, j)), [[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 1.0, 0.0]]),
            ([1.0, 0.0, 0.0], Some((i + 1, j)), [[1.0, 0.0, 0.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [1.0, 1.0, 0.0]]),
            ([0.0, 0.0, -1.0], Some((i, j - 1)), [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]),
            ([0.0, 0.0, 1.0], Some((i, j + 1)), [[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [1.0, 1.0, 1.0], [0.0, 1.0, 1.0]]),
        ] {
            let points = corners.map(|k: V3| add(low, std::array::from_fn(|a| k[a] * size[a])));
            let middle = times(add(points[0], points[2]), 0.5);
            if beside.is_some_and(|(a, b)| c.cell(a, b)) || dot(normal, sub(eye.at, middle)) <= 0.0 {
                continue;
            }
            let Some(at) = eye.corners(points) else { continue };
            let l = sun.on(middle, normal, 1.0, false);
            let paint = colour(std::array::from_fn(|k| if k < 3 { mix(246.0 * seen(l[k] * 1.15), f32::from(air.haze[k]), haze) } else { 0.94 * fade * (1.0 - 0.6 * haze) }));
            cx.out.quad(at, paint);
        }
    }
}

// -------------------------------------------------------------------------------- the sky ----

/// The sky over the whole screen as the eye sees it: from the top colour high up to the low one at
/// the horizon, bright about the sun, with the stars and the moon where there are any, the sun
/// itself where the eye sees it, mirrored below the horizon where the world has water to mirror it.
pub(super) fn sky(cx: &mut Cx, eye: &Eye, air: &Air, sun: &Sun, mirror: bool) {
    let (mid, half, u, fade) = (cx.mid, cx.half * 1.1, cx.u, cx.fade);
    let [top, low] = air.sky.map(|c| c.map(f32::from));
    let glow = sun.colour.map(|v| v * 255.0);
    let up = sun.day && sun.to[1] > -0.08;
    cx.out.net(18, 14, &|x, y| {
        let p = vec2((x * 2.0 - 1.0) * half.x, (y * 2.0 - 1.0) * half.y) * u;
        let d = unit(add(add(times(eye.ahead, eye.lens), times(eye.right, p.x)), times(eye.up, -p.y)));
        let d = if mirror { [d[0], d[1].abs(), d[2]] } else { d };
        let k = 1.0 - smooth(d[1].max(0.0).asin() / 0.75);
        let h = if up { dot(d, sun.to).max(0.0) } else { 0.0 };
        let halo = 0.55 * h.powi(48) + 0.2 * h.powi(6) + 0.1 * h * h * k;
        (mid + p, colour(std::array::from_fn(|i| if i < 3 { mix(top[i], low[i], k) * (1.0 - 0.25 * halo) + glow[i] * halo } else { fade })))
    });
    if air.stars {
        for k in 0..360 {
            let (a, b) = (rnd(k, 61) * TAU, 0.04 + 0.9 * rnd(k, 62));
            let dir = [a.cos() * (1.0 - b * b).sqrt(), b, a.sin() * (1.0 - b * b).sqrt()];
            if let Some((at, _)) = eye.see(add(eye.at, times(dir, 500.0))).filter(|(at, _)| eye.seen.contains(*at)) {
                let r = (0.6 + 1.5 * rnd(k, 63) * rnd(k, 64)) * u;
                let twinkle = 0.75 + 0.25 * (cx.t * (1.0 + 2.0 * rnd(k, 66)) + k as f32).sin();
                cx.out.quad([at + vec2(-r, -r), at + vec2(r, -r), at + vec2(r, r), at + vec2(-r, r)], colour([235.0, 238.0, 255.0, (0.35 + 0.65 * rnd(k, 65)) * twinkle * fade]));
            }
        }
    }
    // (The moon: a disc of square pixels with its seas, far off where it stands whatever the eye
    // does, its light about it.)
    if let Some((at, _)) = eye.see(add(eye.at, times(unit(MOON), 500.0))).filter(|_| air.moon) {
        let s = 0.013 * eye.lens;
        cx.out.haze(colour([190.0, 210.0, 255.0, 0.2 * fade]), &|x| haze_ring(at, s * (6.0 + 22.0 * x)));
        for (i, j) in (-5..=5).flat_map(|i| (-5..=5).map(move |j| (i, j))).filter(|(i, j)| i * i + j * j <= 29) {
            let sea = (i - 2) * (i - 2) + (j + 1) * (j + 1) < 5 || (i + 2) * (i + 2) + (j - 2) * (j - 2) < 3 || hash(i, j) % 7 == 0;
            let c = at + vec2(i as f32, j as f32) * s;
            let r = s / 2.0 + 0.3;
            cx.out.quad([c + vec2(-r, -r), c + vec2(r, -r), c + vec2(r, r), c + vec2(-r, r)], colour(if sea { [196.0, 204.0, 226.0, fade] } else { [238.0, 242.0, 252.0, fade] }));
        }
    }
    // (The sun: a square of white light in its glow.)
    if let Some((at, _)) = eye.see(add(eye.at, times(sun.to, 500.0))).filter(|(at, _)| up && eye.seen.expand(200.0).contains(*at)) {
        let s = 0.028 * eye.lens;
        cx.out.haze(colour([glow[0], glow[1], glow[2], 0.3 * fade]), &|x| haze_ring(at, s * (0.8 + 5.0 * x)));
        cx.out.quad([at + vec2(-s, -s), at + vec2(s, -s), at + vec2(s, s), at + vec2(-s, s)], colour([255.0, 250.0, 236.0, fade]));
    }
}

/// The sun's own light in the eye where it looks into it: rays fanning out from it and a soft
/// flare, laid over all else.
pub(super) fn glare(cx: &mut Cx, eye: &Eye, sun: &Sun) {
    if !sun.day || sun.to[1] < -0.05 {
        return;
    }
    let Some((at, _)) = eye.see(add(eye.at, times(sun.to, 500.0))) else { return };
    let toward = dot(eye.ahead, sun.to);
    let strong = smooth((toward - 0.55) / 0.35) * cx.fade;
    if strong <= 0.01 {
        return;
    }
    let (glow, reach, t) = (sun.colour.map(|v| v * 255.0), eye.lens * 1.4, sun.t);
    let add_light = |a: f32| Color32::from_rgba_premultiplied((glow[0] * a) as u8, (glow[1] * a) as u8, (glow[2] * a) as u8, 0);
    for k in 0..16 {
        let a = (k as f32 + 0.5) / 16.0 * TAU + 0.15 * (t * 0.05 + k as f32).sin();
        let wide = 0.05 + 0.05 * rnd(k, 321);
        let long = reach * (0.5 + 0.5 * rnd(k, 322)) * (0.85 + 0.15 * (t * 0.4 + k as f32 * 1.7).sin());
        let strong = strong * (0.05 + 0.05 * rnd(k, 323));
        cx.out.net(3, 2, &|x, y| {
            let way = a + (x - 0.5) * wide * (1.0 - 0.5 * y);
            (at + vec2(way.cos(), way.sin()) * long * y, add_light(strong * (1.0 - (x * 2.0 - 1.0).abs()) * (1.0 - y)))
        });
    }
    cx.out.haze(add_light(0.22 * strong), &|x| haze_ring(at, eye.lens * (0.04 + 0.3 * x)));
}

// ------------------------------------------------------------------------------ the beams ----

/// Beams of the sun where it falls through a gap in the leaves near the eye: from each lit spot
/// under them up toward the sun as far as the leaves, faint and soft at their edges, laid over
/// what is drawn.
pub(super) fn beams(cx: &mut Cx, w: &World, eye: &Eye, sun: &Sun) {
    if !sun.day || tier() == 0 || sun.to[1] < 0.15 {
        return;
    }
    let glow = sun.colour.map(|v| v * 255.0);
    let mut n = 0;
    for &(at, side, _) in &w.tiles {
        let p = add(at, [side / 2.0, 0.0, side / 2.0]);
        if side > 1.0 || (at[0] as i32 * 3 + at[2] as i32 * 5).rem_euclid(4) != 0 || far(p, eye.at) > 34.0 || sun.shadows.lit(p, [0.0, 1.0, 0.0]) < 0.75 {
            continue;
        }
        // (The first leaves beside its way to the sun, if any are near enough.)
        let Some(long) = (3..18).find_map(|s| {
            let c = add(p, times(sun.to, s as f32)).map(|v| v.floor() as i32);
            let near = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0]].iter().filter(|d| w.solid.contains(&[c[0] + d[0], c[1] + d[1], c[2] + d[2]])).count();
            (near >= 2).then_some(s as f32)
        }) else {
            continue;
        };
        let top = add(p, times(sun.to, long));
        let (Some((a, za)), Some((b, zb))) = (eye.see(p), eye.see(top)) else { continue };
        let across = (b - a).rot90().normalized();
        let (wa, wb) = (0.9 * eye.lens / za, 1.4 * eye.lens / zb);
        let strong = 0.07 * cx.fade * (1.0 - smooth((far(p, eye.at) - 20.0) / 14.0));
        cx.out.net(3, 4, &|x, y| {
            let edge = 1.0 - (x * 2.0 - 1.0).abs();
            let k = strong * edge * smooth(y / 0.3) * (1.0 - y);
            (a + (b - a) * y + across * (x - 0.5) * mix(wa, wb, y), Color32::from_rgba_premultiplied((glow[0] * k) as u8, (glow[1] * k) as u8, (glow[2] * k) as u8, 0))
        });
        n += 1;
        if n >= 36 {
            break;
        }
    }
}

// ------------------------------------------------------------------------------ the water ----

/// The water nearest the eye as a mirror: its face's height, and the cells it covers there.
pub(super) struct Water {
    pub level: f32,
    cells: HashSet<[i32; 2], Fast>,
}

impl Water {
    /// The water of `w` nearest `eye`, if any is near enough to mirror anything.
    pub(super) fn of(w: &World, eye: V3) -> Option<Water> {
        let faces = w
            .tiles
            .iter()
            .filter(|(_, _, b)| b.pattern == Pattern::Water)
            .map(|&(at, side, _)| (at, side, side))
            .chain(w.cubes.iter().filter(|c| c.block.pattern == Pattern::Water && c.edges[1][1] > 0.0).map(|c| (add(c.at, c.edges[1]), c.edges[0][0], c.edges[2][2])));
        let level = faces.clone().filter(|(at, _, _)| at[1] < eye[1] && far(*at, eye) < 90.0).min_by(|a, b| far(a.0, eye).total_cmp(&far(b.0, eye)))?.0[1];
        let mut cells = HashSet::default();
        for (at, wide, deep) in faces.filter(|(at, _, _)| (at[1] - level).abs() < 0.05 && far(*at, eye) < 120.0) {
            for i in 0..wide.round().max(1.0) as i32 {
                for k in 0..deep.round().max(1.0) as i32 {
                    cells.insert([at[0].floor() as i32 + i, at[2].floor() as i32 + k]);
                }
            }
        }
        Some(Water { level, cells })
    }

    /// `p` mirrored in the water's face.
    pub(super) fn mirror(&self, p: V3) -> V3 {
        [p[0], 2.0 * self.level - p[1], p[2]]
    }

    /// Whether `p`, a point of the mirrored world, is seen in the water: where the line from `eye`
    /// to it meets the water's face lies over water.
    pub(super) fn shows(&self, eye: V3, p: V3) -> bool {
        let k = (eye[1] - self.level) / (eye[1] - p[1]);
        let h = lerp(eye, p, k);
        (0.0..=1.0).contains(&k) && self.cells.contains(&[h[0].floor() as i32, h[2].floor() as i32])
    }
}

/// The light on the floor under water at the pixel `x`, `y` of a block in moment `frame` of eight:
/// bright threads where the ripples above gather the light, the same at each block's edges as at
/// its neighbour's.
pub(super) fn caustic(frame: usize, x: usize, y: usize) -> f32 {
    let a = frame as f32 / 8.0 * TAU;
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let (mut d1, mut d2) = (f32::MAX, f32::MAX);
    for (i, j) in (0..4).flat_map(|i| (0..4).map(move |j| (i, j))) {
        let n = hash(i, j);
        let (cx, cy) = ((i as f32 + 0.5 + 0.3 * (a + rnd(n, 311) * TAU).sin()) * 4.0, (j as f32 + 0.5 + 0.3 * (a + rnd(n, 312) * TAU).cos()) * 4.0);
        let (dx, dy) = ((px - cx + 8.0).rem_euclid(16.0) - 8.0, (py - cy + 8.0).rem_euclid(16.0) - 8.0);
        let d = (dx * dx + dy * dy).sqrt();
        if d < d1 {
            (d1, d2) = (d, d1);
        } else if d < d2 {
            d2 = d;
        }
    }
    (1.0 - smooth((d2 - d1) / 1.5)).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block in the sun's way shades the ground behind it and not the ground beside it, nor its
    /// own top.
    #[test]
    fn a_block_shades_what_lies_behind_it_from_the_sun() {
        let mut w = World::default();
        w.put([0, 0, 0], STONE);
        let to = unit(SUN);
        let s = Shadows::of(&w, to, [0.0, 2.0, -10.0]);
        assert!(s.lit([1.2, 0.0, 1.2], [0.0, 1.0, 0.0]) < 0.5, "the ground in the block's shadow is lit");
        assert!(s.lit([0.5 + 4.0 * to[0].signum(), 0.0, 0.5], [0.0, 1.0, 0.0]) > 0.9, "the ground on the sun's side is shaded");
        assert!(s.lit([0.5, 1.0, 0.5], [0.0, 1.0, 0.0]) > 0.9, "the block's own top is shaded");
    }

    /// The same moment seen from two places some blocks apart: every butterfly away from both eyes
    /// is where it was, none carried along with the eye (they once hovered before the camera as it
    /// flew over the meadow).
    #[test]
    fn butterflies_stay_where_they_live_as_the_eye_flies_past() {
        let (one, two) = ([0.0, 2.0, 0.0], [7.0, 2.5, 4.0]);
        let seen_from = |eye: V3| {
            let mut w = World::default();
            butterflies(&mut w, eye, 3.0, &|_, _| Some(0.0));
            w.sprites.iter().map(|s| s.at).collect::<Vec<V3>>()
        };
        let (a, b) = (seen_from(one), seen_from(two));
        let shared: Vec<V3> = a.into_iter().filter(|p| (6.0..30.0).contains(&far(*p, one)) && (6.0..30.0).contains(&far(*p, two))).collect();
        assert!(shared.len() > 3, "too few butterflies to tell: {}", shared.len());
        for p in shared {
            assert!(b.iter().any(|q| far(p, *q) < 1e-4), "the butterfly at {p:?} moved with the eye");
        }
    }

    /// The light under water goes on across a block's edge into its neighbour's, so blocks meet
    /// without a seam, and it has its bright threads in every moment.
    #[test]
    fn the_light_under_water_meets_itself_at_a_blocks_edges() {
        for frame in [0, 3, 7] {
            for k in 0..16 {
                assert!((caustic(frame, 16, k) - caustic(frame, 0, k)).abs() < 1e-3);
                assert!((caustic(frame, k, 16) - caustic(frame, k, 0)).abs() < 1e-3);
            }
            assert!((0..16).flat_map(|x| (0..16).map(move |y| (x, y))).any(|(x, y)| caustic(frame, x, y) > 0.5), "no bright thread in moment {frame}");
        }
    }
}
