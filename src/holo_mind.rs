//! The complex core: J.A.I.'s mind as a globe cut open, shell within shell. At its heart turn
//! the veils of his voice (`holo_voice`); round them stand the circuits of his language, the
//! plates of his tools (one for every file that acts for him) and the fine grain of his
//! memory, each shell opened a little wider than the one under it, so one sees in to the
//! heart. Pulses run along the traces, faster while he thinks; a plate lights up while its file
//! works. What is near is the accent, what is far falls back into the deep tone.
//!
//! `MindView` is the core view: the mind, his files sorted as a human brain (`holo_brain`), the
//! same files as a galaxy, and the simple core's rings, large and with every part named.

use crate::holo::{self, a, lit, mix, px, Face, Light};
use crate::holo_brain::{lobe_of, LOBES};
use crate::holo_core::CoreLook;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Painter, Pos2, Rect, Vec2};
use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

pub(crate) type V3 = [f32; 3];
pub(crate) type M3 = [[f32; 3]; 3];

pub(crate) fn mul(a: &M3, b: &M3) -> M3 {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
        }
    }
    m
}

pub(crate) fn apply(m: &M3, v: V3) -> V3 {
    [m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2], m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2], m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2]]
}

pub(crate) fn rot_x(t: f32) -> M3 {
    let (s, c) = t.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

pub(crate) fn rot_y(t: f32) -> M3 {
    let (s, c) = t.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

pub(crate) fn rot_z(t: f32) -> M3 {
    let (s, c) = t.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

const IDENTITY: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// `m` squared up into a pure turn again (a thousand small turns multiplied drift off one).
fn orthonormal(m: M3) -> M3 {
    let unit = |v: V3| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let x = unit(m[0]);
    let d = x[0] * m[1][0] + x[1] * m[1][1] + x[2] * m[1][2];
    let y = unit([m[1][0] - d * x[0], m[1][1] - d * x[1], m[1][2] - d * x[2]]);
    [x, y, [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]]]
}

/// A point of the unit sphere (latitude, longitude; y is up).
fn unit(lat: f32, lon: f32) -> V3 {
    [lat.cos() * lon.cos(), lat.sin(), lat.cos() * lon.sin()]
}

/// How hard he works and what he is made of, as four layers, inside out: his voice, his
/// language, his tools, his memory (`mind_activity::LAYERS`).
pub const SHELLS: usize = 4;

/// How far out each layer reaches, in the globe's radii: the heart, then three shells of glass.
const REACH: [f32; SHELLS] = [0.38, 0.55, 0.78, 1.0];

/// The opening cut into each shell from pole to pole (the heart has none): how far it reaches to
/// either side (radians), wider from shell to shell, so one looks in over steps.
const CUT: [f32; SHELLS] = [0.0, 0.62, 0.86, 1.10];

/// How fast each layer turns under its opening (radians a second), and the way it leans.
const SPIN: [f32; SHELLS] = [0.0, 0.16, -0.07, 0.035];

/// The board of circuits on the language shell: its grid and how many traces run on it.
const ROWS: usize = 18;
const COLS: usize = 56;
const TRACES: usize = 150;

/// A line on the language shell: its points on the unit sphere, where its pulse starts,
/// whether it ends in a pad, and how heavy it is drawn (1 a trace, more a bar).
struct Wire {
    points: Vec<V3>,
    phase: f32,
    pad: bool,
    weight: f32,
}

/// A row of numbers that looks like chance and is the same every time.
pub(crate) struct Rng(pub u32);

impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }

    fn pick(&mut self, n: usize) -> usize {
        ((self.next() * n as f32) as usize).min(n.saturating_sub(1))
    }

    /// -1 … 1, mostly near 0.
    fn about(&mut self) -> f32 {
        self.next() - self.next()
    }
}

/// The same mind every time: it is him, not noise.
static MIND: LazyLock<Vec<Wire>> = LazyLock::new(|| build(0x4A41_4921));

/// A shell's grid: rows are latitudes (the poles stay bare), columns longitudes. Positions
/// are fractions of a cell, so a bus can run a third of a row beside its neighbour.
struct Grid {
    rows: f32,
    cols: f32,
}

impl Grid {
    fn at(&self, row: f32, col: f32) -> V3 {
        unit((-66.0 + 132.0 * (row / (self.rows - 1.0)).clamp(0.0, 1.0)).to_radians(), TAU * col / self.cols)
    }

    /// Appends the way from `from` to `to` (one of the two must stay the same: a trace runs
    /// along a latitude or up a meridian), in steps small enough to follow the sphere.
    fn run(&self, points: &mut Vec<V3>, from: (f32, f32), to: (f32, f32)) {
        let n = ((to.0 - from.0).abs().max((to.1 - from.1).abs()) * 2.0).ceil().max(1.0) as usize;
        if points.is_empty() {
            points.push(self.at(from.0, from.1));
        }
        for s in 1..=n {
            let k = s as f32 / n as f32;
            points.push(self.at(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k));
        }
    }
}

fn build(seed: u32) -> Vec<Wire> {
    let mut rng = Rng(seed);
    let mut wires = Vec::new();
    let grid = Grid { rows: ROWS as f32, cols: COLS as f32 };
    let (rows, cols) = (grid.rows, grid.cols);
    // The board is populated in districts with bare glass between them.
    let districts: Vec<(f32, f32)> = (0..9).map(|_| (1.0 + rng.next() * (rows - 2.0), rng.next() * cols)).collect();
    let site = |rng: &mut Rng| {
        let (r, c) = districts[rng.pick(districts.len())];
        ((r + rng.about() * rows * 0.22).clamp(0.0, rows - 1.0).round(), (c + rng.about() * cols * 0.13).rem_euclid(cols).round())
    };
    let wire = |points: Vec<V3>, rng: &mut Rng, pad: bool, weight: f32| Wire { points, phase: rng.next(), pad, weight };

    // Traces: along a latitude, a step up a meridian, on again; a pad at the end.
    for _ in 0..TRACES {
        let mut at = site(&mut rng);
        let mut points = Vec::new();
        let mut along = rng.next() < 0.75;
        for _ in 0..2 + rng.pick(3) {
            let to = if along {
                (at.0, at.1 + (1.0 + rng.pick(4) as f32) * if rng.next() < 0.5 { -1.0 } else { 1.0 })
            } else {
                ((at.0 + (1.0 + rng.pick(2) as f32) * if rng.next() < 0.5 { -1.0 } else { 1.0 }).clamp(0.0, rows - 1.0), at.1)
            };
            grid.run(&mut points, at, to);
            at = to;
            along = !along;
        }
        let pad = rng.next() < 0.7;
        wires.push(wire(points, &mut rng, pad, 1.0));
    }
    // Buses: three to five lines side by side, turning one corner together.
    for _ in 0..TRACES / 7 {
        let at = site(&mut rng);
        let (len, rise) = (2.0 + rng.pick(5) as f32, (1.0 + rng.pick(3) as f32) * if rng.next() < 0.5 { -1.0 } else { 1.0 });
        let dir = if rng.next() < 0.5 { -1.0 } else { 1.0 };
        for k in 0..3 + rng.pick(3) {
            let d = k as f32 * 0.32;
            let mut points = Vec::new();
            let corner = (at.0 + d * rise.signum(), at.1 + dir * (len - d));
            grid.run(&mut points, (corner.0, at.1), corner);
            grid.run(&mut points, corner, ((at.0 + rise).clamp(0.0, rows - 1.0), corner.1));
            wires.push(wire(points, &mut rng, k == 0, 1.0));
        }
    }
    // Chips: a small rectangle with legs on its long sides.
    for _ in 0..6 {
        let at = site(&mut rng);
        let (h, w) = (0.8 + rng.next() * 0.8, 1.5 + rng.pick(3) as f32);
        let mut points = Vec::new();
        for (from, to) in [((at.0, at.1), (at.0, at.1 + w)), ((at.0, at.1 + w), (at.0 + h, at.1 + w)), ((at.0 + h, at.1 + w), (at.0 + h, at.1)), ((at.0 + h, at.1), (at.0, at.1))] {
            grid.run(&mut points, from, to);
        }
        wires.push(wire(points, &mut rng, false, 1.0));
        let legs = (w * 2.0) as usize;
        for l in 0..=legs {
            let c = at.1 + w * l as f32 / legs as f32;
            for (from, to) in [(at.0, at.0 - 0.45), (at.0 + h, at.0 + h + 0.45)] {
                let mut points = Vec::new();
                grid.run(&mut points, (from, c), (to.clamp(0.0, rows - 1.0), c));
                wires.push(wire(points, &mut rng, false, 1.0));
            }
        }
    }
    // Fields of data: close parallel lines.
    for _ in 0..6 {
        let at = site(&mut rng);
        let (h, w) = (1.0 + rng.pick(2) as f32, 2.0 + rng.pick(5) as f32);
        let lines = 4 + rng.pick(5);
        for k in 0..=lines {
            let row = (at.0 + h * k as f32 / lines as f32).clamp(0.0, rows - 1.0);
            let mut points = Vec::new();
            grid.run(&mut points, (row, at.1), (row, at.1 + w * (0.4 + 0.6 * rng.next())));
            wires.push(wire(points, &mut rng, false, 1.0));
        }
    }
    // Broken rings: bars along a latitude, drawn heavy.
    for _ in 0..4 {
        let row = (rng.next() * (rows - 1.0)).round();
        let mut col = rng.next() * cols;
        let end = col + cols * (0.2 + 0.5 * rng.next());
        while col < end {
            let run = 0.6 + rng.pick(4) as f32;
            let mut points = Vec::new();
            grid.run(&mut points, (row, col), (row, col + run));
            wires.push(wire(points, &mut rng, false, 1.8));
            col += run + 0.5 + rng.pick(3) as f32;
        }
    }
    wires
}

pub(crate) struct View {
    pub centre: Pos2,
    pub radius: f32,
    pub focal: f32,
}

impl View {
    /// A point in space (in radii) on the screen, and how far it stands to the front (-1 … 1).
    pub fn project(&self, v: V3) -> (Pos2, f32) {
        let s = self.focal / (self.focal - v[2]);
        (pos2(self.centre.x + v[0] * s * self.radius, self.centre.y - v[1] * s * self.radius), v[2])
    }
}

/// 0 at the back of the sphere … 1 at the front.
pub(crate) fn nearness(z: f32) -> f32 {
    let t = (z * 0.5 + 0.5).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Whether the point of a shell in the direction `q` (its own space, the opening towards +z)
/// lies in the opening cut into it.
fn cut_open(layer: usize, q: V3) -> bool {
    q[0].atan2(q[2]).abs() < CUT[layer]
}

/// The plates of the tools shell: one for every file that acts for him, (the file, its corners
/// as latitude and longitude from and to).
static PLATES: LazyLock<Vec<(usize, [f32; 4])>> = LazyLock::new(|| {
    let tools: Vec<usize> = (0..files().len()).filter(|i| crate::mind_activity::layer(files()[*i].0) == 2).collect();
    const TOP: f32 = 1.30;
    let rows = ((tools.len() as f32 / 2.5).sqrt().round() as usize).max(3);
    let lat = |r: f32| -TOP + 2.0 * TOP * r / rows as f32;
    let round = |r: usize| lat(r as f32 + 0.5).cos();
    let all: f32 = (0..rows).map(round).sum();
    let (mut plates, mut owed) = (Vec::with_capacity(tools.len()), 0.0);
    for r in 0..rows {
        owed += tools.len() as f32 * round(r) / all;
        let n = if r + 1 == rows { tools.len() - plates.len() } else { (owed.round() as usize).saturating_sub(plates.len()) };
        for k in 0..n {
            let step = TAU / n as f32;
            let from = step * k as f32 + r as f32 * 1.3;
            plates.push((tools[plates.len()], [lat(r as f32 + 0.07), from + 0.06 * step, lat(r as f32 + 0.93), from + 0.94 * step]));
        }
    }
    plates
});

pub fn paint(p: &Painter, id: egui::Id, c: Pos2, r: f32, look: &CoreLook) {
    // Speaking, the globe falls in to a point and his voice rises from there (`holo_voice`).
    let gone = crate::holo_voice::risen(look);
    if gone < 0.995 {
        paint_mind(p, id, c, r * (1.0 - 0.72 * gone), &CoreLook { alpha: look.alpha * (1.0 - gone), ..*look }, &mul(&stance(look.clock), &rot_y(0.30 * (look.clock * 0.17).sin())), &[]);
    }
    if gone > 0.002 {
        let full = r / 0.74;
        let mut light = crate::holo_core::glow(p, id.with("voice"), c, full * 1.70, look.crisp);
        light.spill = crate::holo_voice::spill(look);
        crate::holo_voice::draw(&mut light, c, full, px(p), look);
        light.paint(p);
    }
}

/// How the globe faces Sir: its opening a little to the right, seen from a little above.
fn stance(clock: f32) -> M3 {
    mul(&rot_x(0.26 + 0.03 * (clock * 0.21).sin()), &rot_y(0.34))
}

/// His mind: a globe cut open. At its heart the veils of his voice; round them, shell in shell,
/// the circuits of his language, the plates of his tools (one for every file that acts for him,
/// lit while it works) and the fine grain of his memory. What lies behind a shell only glimmers
/// through its glass; through the openings one sees down to the heart. The ring outside is the
/// day: 24 hours, the light on it stands at the time. `turn` is how it is turned, `active` the
/// parts at work.
fn paint_mind(p: &Painter, id: egui::Id, c: Pos2, r: f32, look: &CoreLook, turn: &M3, active: &[(&str, usize, f32)]) {
    let t = holo::theme();
    let alpha = look.alpha * (0.25 + 0.75 * look.wake);
    if alpha <= 0.003 || r < 4.0 {
        return;
    }
    let accent = mix(t.accent(), t.alert(), look.fault);
    let hot = mix(t.hot(), t.alert(), look.fault * 0.5);
    let tones = holo::Tones::new(&t.faulted(look.fault));
    let w = px(p);
    let clock = look.clock;
    let view = View { centre: c, radius: r, focal: 3.8 };
    // Small, he is drawn with less: a corner orb is no place for a thousand grains.
    let detail = (r / 150.0).clamp(0.2, 1.0);
    let line = w.max(r / 330.0);
    let energy = ((0.80 + 0.20 * look.busy) * alpha).min(1.0);
    let mut light: Light = crate::holo_core::glow(p, id, c, r * 1.5, look.crisp);
    light.spill = (0.34 + 0.10 * look.voice + 0.08 * look.busy) * alpha;

    // How much of a point of `layer` is seen (its place in the view, in radii): all of it through
    // the openings in front of it, a glimmer through glass.
    let seen = |layer: usize, v: V3| -> f32 {
        let mut clear = 1.0;
        for (shell, reach) in REACH.iter().enumerate().skip(layer.max(1)) {
            let deep = reach * reach - v[0] * v[0] - v[1] * v[1];
            // (Its own glass stands before what lies at the back of it.)
            if deep <= 0.0 || (shell == layer && v[2] >= 0.0) {
                continue;
            }
            let front = [v[0], v[1], deep.sqrt()];
            let own: V3 = std::array::from_fn(|k| turn[0][k] * front[0] + turn[1][k] * front[1] + turn[2][k] * front[2]);
            if !cut_open(shell, own) {
                clear *= 0.20;
            }
        }
        clear
    };
    let under = |layer: usize| rot_y(clock * SPIN[layer] + look.whirl * SPIN[layer] * 4.0);

    // The glass: bright where it turns away at the edge, and cut away where it is open.
    let (rows, cols) = ((30.0 * detail.max(0.5)) as usize, (64.0 * detail.max(0.5)) as usize);
    for layer in 1..SHELLS {
        let mut above: (Vec<Pos2>, Vec<Color32>) = Default::default();
        for i in 0..=rows {
            let mut row: (Vec<Pos2>, Vec<Color32>) = (Vec::with_capacity(cols + 1), Vec::with_capacity(cols + 1));
            for j in 0..=cols {
                let q = unit(PI * (i as f32 / rows as f32 - 0.5), TAU * j as f32 / cols as f32);
                let n = apply(turn, q);
                let v = n.map(|x| x * REACH[layer]);
                let edge = 1.0 - n[2].abs();
                let lamp = (0.55 * n[1] - 0.45 * n[0] + 0.70 * n[2]).max(0.0);
                let strength = if cut_open(layer, q) { 0.0 } else { (0.012 + 0.40 * edge.powi(5) + if n[2] > 0.0 { 0.05 * lamp.powi(4) } else { 0.0 }) * (0.7 + 0.5 * look.layers[layer]) };
                row.0.push(view.project(v).0);
                row.1.push(tones.at(strength * seen(layer, v) * energy));
            }
            if i > 0 {
                light.sheet(&above.0, &row.0, &above.1, &row.1);
            }
            above = row;
        }
        // The cut's two edges: both faces of the glass, joined by ribs, as a workshop drawing
        // shows a wall.
        let n = (64.0 * detail.max(0.4)) as usize;
        for side in [-CUT[layer], CUT[layer]] {
            let wall = |thick: f32| -> (Vec<Pos2>, Vec<Color32>) {
                (0..=n)
                    .map(|i| {
                        let v = apply(turn, unit_at(PI * (i as f32 / n as f32 - 0.5), side)).map(|x| x * REACH[layer] * thick);
                        let (q, z) = view.project(v);
                        (q, tones.at((0.22 + 0.62 * nearness(z / REACH[layer])) * (0.70 + 0.5 * look.layers[layer]) * seen(layer, [v[0], v[1], v[2].max(0.0)]) * energy))
                    })
                    .unzip()
            };
            let (outer, inner) = (wall(1.0), wall(0.94));
            light.sheet(&outer.0, &inner.0, &outer.1.iter().map(|c| a(*c, 0.30)).collect::<Vec<_>>(), &[Color32::TRANSPARENT]);
            for k in (2..n).step_by(2) {
                light.ribbon(&[outer.0[k], inner.0[k]], &[a(outer.1[k], 0.40), a(inner.1[k], 0.25)], false, line);
            }
            light.ribbon(&outer.0, &outer.1, false, line * 1.5);
            light.ribbon(&inner.0, &inner.1, false, line * 0.8);
        }
    }

    // His voice: the veils, folded while he is silent.
    crate::holo_voice::veils(&mut light, c, r * REACH[0], w, look, 1.0, 2.6 * alpha);
    light.haze(c, 9.0 * alpha * (r / 150.0).max(0.4));

    // His language: circuits, signals running along them, faster while he thinks.
    let frame = mul(turn, &under(1));
    let drive = look.layers[1];
    for (k, wire) in MIND.iter().enumerate() {
        if (k as f32 * 0.618_034).fract() > detail {
            continue;
        }
        let mut front = 0.0f32;
        let (pts, cols): (Vec<Pos2>, Vec<Color32>) = wire
            .points
            .iter()
            .map(|q| {
                let v = apply(&frame, *q).map(|x| x * REACH[1]);
                let own: V3 = std::array::from_fn(|k| turn[0][k] * v[0] + turn[1][k] * v[1] + turn[2][k] * v[2]);
                let (at, z) = view.project(v);
                let shown = if cut_open(1, own) { 0.0 } else { seen(1, v) * (0.25 + 0.75 * nearness(z / REACH[1])) };
                front = front.max(shown);
                (at, tones.at(shown * (0.27 + 0.22 * drive) * energy))
            })
            .unzip();
        light.ribbon(&pts, &cols, false, line * wire.weight);
        let run = 0.20 * clock + 0.55 * look.whirl + 0.9 * look.runs[1];
        let at = (run * (0.6 + wire.phase * 0.8) + wire.phase * 7.0).fract();
        let last = pts.len() - 1;
        if at < 0.5 && wire.weight < 1.5 {
            let head = (at * 2.0 * last as f32) as usize;
            light.ribbon(&pts[head..=(head + 1).min(last)], &[tones.at(front * energy)], false, line * 1.6);
        }
        if wire.pad && detail > 0.4 {
            light.spark(pts[last], 2.4 * (r / 260.0).max(0.6), tones.at(front * 0.8 * energy));
        }
    }

    // His tools: a plate for every file that acts for him, lit while it works.
    let frame = mul(turn, &under(2));
    for (k, (file, [south, west, north, east])) in PLATES.iter().enumerate() {
        if (k as f32 * 0.618_034).fract() > detail {
            continue;
        }
        let fresh = active.iter().find(|(name, ..)| *name == files()[*file].0).map_or(0.0, |(.., fresh)| *fresh);
        let middle = apply(&frame, unit((south + north) / 2.0, (west + east) / 2.0)).map(|x| x * REACH[2]);
        let own: V3 = std::array::from_fn(|k| turn[0][k] * middle[0] + turn[1][k] * middle[1] + turn[2][k] * middle[2]);
        if cut_open(2, own) {
            continue;
        }
        let near = nearness(middle[2] / REACH[2]);
        let shown = seen(2, middle) * (0.18 + 0.82 * near);
        let on = |lat: f32, lon: f32| view.project(apply(&frame, unit(lat, lon)).map(|x| x * REACH[2])).0;
        let mid = (west + east) / 2.0;
        let (foot, head) = ([on(*south, *west), on(*south, mid), on(*south, *east)], [on(*north, *west), on(*north, mid), on(*north, *east)]);
        // (Some burn a little brighter than others, each at its own slow pace.)
        let idle = 0.5 + 0.5 * (clock * 0.5 + k as f32 * 2.399).sin();
        light.sheet(&foot, &head, &[tones.at((0.05 * idle + 0.10 * look.layers[2] + 0.60 * fresh) * shown * energy)], &[tones.at((0.02 + 0.45 * fresh) * shown * energy)]);
        let hem = [foot[0], foot[1], foot[2], head[2], head[1], head[0]];
        light.ribbon(&hem, &[tones.at((0.26 + 0.16 * look.layers[2] + 0.6 * fresh) * shown * energy)], true, line);
    }

    // His memory: a fine grain, all of it alike; a band of light passes over it as he recalls.
    let frame = mul(turn, &under(3));
    let grains = (2200.0 * detail) as usize;
    for i in 0..grains {
        let y = 1.0 - 2.0 * (i as f32 + 0.5) / grains as f32;
        let (ring, lon) = ((1.0 - y * y).sqrt(), i as f32 * 2.399_963);
        let v = apply(&frame, [ring * lon.cos(), y, ring * lon.sin()]);
        let own: V3 = std::array::from_fn(|k| turn[0][k] * v[0] + turn[1][k] * v[1] + turn[2][k] * v[2]);
        if cut_open(3, own) {
            continue;
        }
        let near = nearness(v[2]);
        let recall = (0.5 + 0.5 * (y * 5.0 + lon.sin() * 0.6 - look.runs[3] * 2.6 - clock * 0.35).sin()).powi(8);
        light.grain(view.project(v).0, w * (0.70 + 0.70 * near), tones.at((0.16 + 0.44 * near + (0.15 + 0.6 * look.layers[3]) * recall) * seen(3, v) * energy));
    }

    // The day: a ring of 24 hours about the globe, noon in front, the light on it at the time.
    let day = mul(turn, &mul(&rot_z(-0.30), &rot_x(PI / 2.0)));
    let on_day = |out: f32, share: f32| view.project(apply(&day, [out * (TAU * share).sin(), -out * (TAU * share).cos(), 0.0]));
    let hidden = |q: Pos2, z: f32| if z < 0.0 && q.distance(c) < r { 0.14 } else { 1.0 };
    let n = (200.0 * detail) as usize;
    let (pts, cols): (Vec<Pos2>, Vec<Color32>) = (0..n)
        .map(|i| {
            let (q, z) = on_day(1.28, i as f32 / n as f32);
            (q, a(t.ink(), (0.10 + 0.30 * nearness(z / 1.28)) * hidden(q, z) * energy))
        })
        .unzip();
    light.ribbon(&pts, &cols, true, w);
    let now = look.day_secs.rem_euclid(86_400.0) / 86_400.0;
    for i in 0..24 * if detail > 0.6 { 4 } else { 1 } {
        let share = i as f32 / (24.0 * if detail > 0.6 { 4.0 } else { 1.0 });
        let hour = detail <= 0.6 || i % 4 == 0;
        let ((from, z), (to, _)) = (on_day(1.28, share), on_day(if hour { 1.335 } else { 1.30 }, share));
        light.seg(from, to, w, a(t.ink(), (0.12 + 0.55 * nearness(z / 1.28)) * if hour { 1.0 } else { 0.5 } * hidden(from, z) * energy));
    }
    // (What has passed of the day: a line of light up to now, brightest at its head.)
    let (pts, cols): (Vec<Pos2>, Vec<Color32>) = (0..=60)
        .map(|i| {
            let along = i as f32 / 60.0;
            let (q, z) = on_day(1.28, now - 0.16 * (1.0 - along));
            (q, tones.at(along * along * (0.4 + 0.6 * nearness(z / 1.28)) * hidden(q, z) * energy))
        })
        .unzip();
    light.ribbon(&pts, &cols, false, line * 2.0);
    let (q, z) = on_day(1.28, now);
    light.spark(q, r * 0.030, lit(hot, (0.5 + 0.5 * nearness(z / 1.28)) * hidden(q, z) * energy));
    // A signal goes round the globe's waist while he works.
    if look.busy > 0.02 {
        for k in 0..3 {
            let (pts, cols): (Vec<Pos2>, Vec<Color32>) = (0..=24)
                .map(|i| {
                    let along = i as f32 / 24.0;
                    let angle = look.whirl * 2.6 + TAU * k as f32 / 3.0 - 0.9 * (1.0 - along);
                    let (q, z) = view.project(apply(turn, [1.08 * angle.cos(), 0.0, 1.08 * angle.sin()]));
                    (q, lit(mix(accent, hot, along), along * along * (0.3 + 0.7 * nearness(z / 1.08)) * hidden(q, z) * look.busy * energy))
                })
                .unzip();
            light.ribbon(&pts, &cols, false, line * 1.6);
        }
    }
    light.paint(p);

    if r >= 120.0 && !look.word.is_empty() {
        holo::text(p, pos2(c.x, c.y + r * 1.56), Align2::CENTER_CENTER, Face::Label, &format!("J.A.I. // {}", look.word), (r * 0.048).clamp(8.0, 13.0), a(t.ink(), 0.85 * look.alpha));
    }
}

/// A point of the unit sphere by latitude and the angle to the side of +z (the opening's middle).
fn unit_at(lat: f32, side: f32) -> V3 {
    [lat.cos() * side.sin(), lat.sin(), lat.cos() * side.cos()]
}

/// How many traces and plates the mind is made of (the core view's readout).
pub fn census() -> (usize, usize) {
    (MIND.len(), PLATES.len())
}

// ------------------------------------------------------------------------ his files ----

/// His source files and what uses what, read from `src/` when he was built (`build.rs`).
mod graph {
    include!(concat!(env!("OUT_DIR"), "/core_graph.rs"));
}

/// The links between his files, main.rs's bare `mod` lines left out (a star from the middle to
/// every file would hide everything else).
fn links() -> impl Iterator<Item = (usize, usize, u16)> {
    let main = graph::CORE_FILES.iter().position(|(name, _)| *name == "main.rs");
    graph::CORE_EDGES.iter().filter(move |(a, _, n)| !(Some(*a as usize) == main && *n <= 1)).map(|&(a, b, n)| (a as usize, b as usize, n))
}

/// His source files, each with its lines.
pub(crate) fn files() -> &'static [(&'static str, u32)] {
    graph::CORE_FILES
}

/// How many other files each file uses or is used by.
static USED: LazyLock<Vec<u32>> = LazyLock::new(|| {
    let mut used = vec![0; files().len()];
    for (a, b, _) in links() {
        used[a] += 1;
        used[b] += 1;
    }
    used
});

/// How tightly the galaxy's arms are wound: the turn for each e-fold further out.
const WIND: f32 = 1.15;

/// His files as a galaxy: each part of his brain (`holo_brain::LOBES`) an arm of it, and the
/// more of him uses a file, the nearer it stands to the middle.
static GALAXY: LazyLock<Vec<V3>> = LazyLock::new(|| {
    let mut rng = Rng(0x51A7_0B13);
    let mut at = vec![[0.0; 3]; files().len()];
    for arm in 0..LOBES.len() {
        let mut here: Vec<usize> = (0..files().len()).filter(|i| lobe_of(files()[*i].0) == arm).collect();
        here.sort_by_key(|i| std::cmp::Reverse(USED[*i]));
        for (k, i) in here.iter().enumerate() {
            let out = 0.10 + 1.15 * ((k as f32 + 0.5) / here.len() as f32).powf(0.85);
            let angle = TAU * arm as f32 / LOBES.len() as f32 + WIND * (out / 0.10).ln() + 0.12 * rng.about() / out.max(0.2);
            at[*i] = [out * angle.cos(), 0.11 * rng.about() * (1.2 - out), out * angle.sin()];
        }
    }
    at
});

/// The last file of each of the galaxy's arms.
static ENDS: LazyLock<Vec<usize>> = LazyLock::new(|| {
    let out = |i: &usize| GALAXY[*i][0].hypot(GALAXY[*i][2]);
    (0..LOBES.len()).map(|arm| (0..files().len()).filter(|i| lobe_of(files()[*i].0) == arm).max_by(|a, b| out(a).total_cmp(&out(b))).unwrap_or(0)).collect()
});

/// His files in his brain.
static SEATS: LazyLock<Vec<V3>> = LazyLock::new(|| crate::holo_brain::seats(files()));

/// The lines of him one grain of light stands for.
const GRAIN: u32 = 100;

/// One grain for every `GRAIN` lines he is written in, drifting about its file.
static GRAINS: LazyLock<Vec<(usize, V3)>> = LazyLock::new(|| {
    let mut rng = Rng(0x6EA1_4D2F);
    files().iter().enumerate().flat_map(|(i, (_, lines))| std::iter::repeat_n(i, (lines / GRAIN).max(1) as usize)).map(|i| (i, [rng.about(), rng.about(), rng.about()])).collect()
});

/// The strongest of his links: the pairs of files that use each other most.
static STRONG: LazyLock<Vec<(usize, usize)>> = LazyLock::new(|| {
    let mut all: Vec<(usize, usize, u16)> = links().collect();
    all.sort_by_key(|(_, _, n)| std::cmp::Reverse(*n));
    all.iter().take(260).map(|(a, b, _)| (*a, *b)).collect()
});

/// His files as points of light, in his brain (`brain`) or as a galaxy, turned by `turn`: a
/// point is as large as its file, with a grain round it for every `GRAIN` lines, and fine arcs
/// join the files that use each other most. What works now (`active`) burns in the accent, and
/// its signals run out along its links. Returns the file nearest `pointer`, within reach.
#[allow(clippy::too_many_arguments)]
fn paint_files(p: &Painter, id: egui::Id, c: Pos2, r: f32, look: &CoreLook, turn: &M3, brain: bool, active: &[(&str, usize, f32)], pointer: Option<Pos2>) -> Option<usize> {
    let t = holo::theme();
    let tones = holo::Tones::new(&t);
    let alpha = look.alpha * (0.25 + 0.75 * look.wake);
    let seats = if brain { &*SEATS } else { &*GALAXY };
    let view = View { centre: c, radius: r, focal: 3.8 };
    let at: Vec<(Pos2, f32)> = seats.iter().map(|q| view.project(apply(turn, *q))).collect();
    let fresh: Vec<f32> = files().iter().map(|(name, _)| active.iter().find(|(n, ..)| n == name).map_or(0.0, |(.., fresh)| *fresh)).collect();
    let w = px(p);
    let line = w.max(r / 420.0);
    let mut light: Light = crate::holo_core::glow(p, id, c, r * 1.5, look.crisp);
    light.spill = 0.30 * alpha;
    if brain {
        let mut works = [0.0f32; LOBES.len()];
        for (i, hot) in fresh.iter().enumerate().filter(|(_, hot)| **hot > 0.0) {
            let lobe = &mut works[lobe_of(files()[i].0)];
            *lobe = lobe.max(*hot);
        }
        crate::holo_brain::paint_cortex(&mut light, &view, turn, &works, alpha);
    } else {
        light.haze(c, 5.0 * alpha);
    }
    // The grains: the mass of him, close about its file in the brain, drawn out along the arm
    // in the galaxy (a spiral's own line: so much further out for so much further round).
    for (i, off) in GRAINS.iter() {
        let q = seats[*i];
        let grain = if brain {
            [q[0] + off[0] * 0.075, q[1] + off[1] * 0.06, q[2] + off[2] * 0.075]
        } else {
            let (s, c) = (0.55 * off[0]).sin_cos();
            let out = (0.55 * off[0] / WIND).exp() * (1.0 + 0.13 * off[2]);
            [(q[0] * c - q[2] * s) * out, q[1] + 0.05 * off[1], (q[0] * s + q[2] * c) * out]
        };
        let (dot, z) = view.project(apply(turn, grain));
        light.grain(dot, w * if brain { 0.8 } else { 1.0 }, tones.at((0.14 + if brain { 0.26 } else { 0.40 } * nearness(z) + 0.3 * fresh[*i]) * alpha));
    }
    // An arc from file to file: through the middle of the brain, or high over the galaxy.
    let arc = |a: usize, b: usize, steps: usize| -> Vec<(Pos2, f32)> {
        let (qa, qb) = (seats[a], seats[b]);
        let far = ((qa[0] - qb[0]).powi(2) + (qa[1] - qb[1]).powi(2) + (qa[2] - qb[2]).powi(2)).sqrt();
        let mid: V3 = if brain { std::array::from_fn(|k| (qa[k] + qb[k]) * 0.36) } else { [(qa[0] + qb[0]) * 0.5, 0.42 * far, (qa[2] + qb[2]) * 0.5] };
        (0..=steps)
            .map(|s| {
                let s = s as f32 / steps as f32;
                view.project(apply(turn, std::array::from_fn(|k| (1.0 - s) * (1.0 - s) * qa[k] + 2.0 * s * (1.0 - s) * mid[k] + s * s * qb[k])))
            })
            .collect()
    };
    let mut draw_arc = |a: usize, b: usize, strength: f32| {
        let way = arc(a, b, 10);
        let shines: Vec<Color32> = way.iter().map(|(_, z)| tones.at(strength * (0.25 + 0.75 * nearness(*z)) * alpha)).collect();
        light.ribbon(&way.iter().map(|(q, _)| *q).collect::<Vec<_>>(), &shines, false, line);
    };
    for &(a, b) in STRONG.iter() {
        draw_arc(a, b, 0.07);
    }
    let mut signals = Vec::new();
    for (i, hot) in fresh.iter().enumerate().filter(|(_, hot)| **hot > 0.0) {
        for (k, (a, b, _)) in links().filter(|(a, b, _)| *a == i || *b == i).enumerate().take(18) {
            draw_arc(a, b, 0.16 * hot);
            signals.push((i, if a == i { b } else { a }, k, *hot));
        }
    }
    for (from, to, k, hot) in signals {
        let s = (look.clock * 0.9 + k as f32 * 0.618).fract();
        let (q, z) = arc(from, to, 24)[(s * 24.0) as usize];
        light.spark(q, (1.6 + 1.2 * nearness(z)) * (r / 260.0).clamp(0.8, 1.6), tones.at((1.0 - s) * hot * alpha));
    }
    // The files.
    let mut hovered = None;
    let mut best = 14.0f32;
    for (i, &(q, z)) in at.iter().enumerate() {
        let near = nearness(z);
        let size = (1.0 + (files()[i].1 as f32).sqrt() * 0.05) * (0.6 + 0.6 * near) * (r / 230.0).clamp(0.7, 1.7);
        light.spark(q, size + 4.0 * fresh[i], tones.at((0.34 + 0.50 * near + fresh[i]) * alpha));
        if let Some(d) = pointer.map(|m| m.distance(q)).filter(|d| *d < best) {
            (best, hovered) = (d, Some(i));
        }
    }
    light.paint(p);
    hovered
}

/// Where a file's point stands on screen in the view turned by `turn` (the leaders start there).
fn file_on_screen(i: usize, turn: &M3, c: Pos2, r: f32, brain: bool) -> Pos2 {
    View { centre: c, radius: r, focal: 3.8 }.project(apply(turn, if brain { SEATS[i] } else { GALAXY[i] })).0
}

/// The floor the hologram stands over, seen from a little above: light from below, range
/// circles, and a scale of bearings that turns with it (`yaw`), so one sees which way it faces.
fn paint_floor(p: &Painter, c: Pos2, r: f32, yaw: f32, alpha: f32) {
    let t = holo::theme();
    let view = View { centre: c, radius: r, focal: 3.8 };
    let at = |out: f32, angle: f32| view.project(apply(&rot_x(0.17), [out * angle.sin(), -1.13, out * angle.cos()]));
    let round = |out: f32| (0..=72).map(|i| at(out, TAU * i as f32 / 72.0).0).collect::<Vec<_>>();
    let mut light = Light::new(p);
    let middle = vec![at(0.0, 0.0).0; 73];
    light.sheet(&middle, &round(0.80), &[lit(mix(t.deep(), t.accent(), 0.5), 0.20 * alpha)], &[Color32::TRANSPARENT]);
    for (out, strength) in [(0.28, 0.26), (0.54, 0.16), (0.80, 0.36)] {
        light.ribbon(&round(out), &[a(t.ink(), strength * alpha)], false, px(p));
    }
    for i in 0..72 {
        let angle = yaw + TAU * i as f32 / 72.0;
        let long = i % 18 == 0;
        let ((from, z), (to, _)) = (at(0.80, angle), at(if long { 0.88 } else if i % 2 == 0 { 0.84 } else { 0.82 }, angle));
        light.seg(from, to, px(p), a(t.ink(), (if long { 0.8 } else { 0.4 }) * (0.4 + 0.6 * nearness(z)) * alpha));
    }
    light.paint(p);
    for (q, word) in ["000", "090", "180", "270"].iter().enumerate() {
        let (q, z) = at(0.95, yaw + q as f32 * PI / 2.0);
        holo::text(p, q, Align2::CENTER_CENTER, Face::Mono, word, 9.5, a(t.muted(), (0.3 + 0.7 * nearness(z)) * alpha));
    }
}

/// The core view's versions: the mind (the globe cut open), his brain (his files in the
/// lobes that do their work), his files (a galaxy of them) and the rings (the simple core, large).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum CoreKind {
    #[default]
    Mind,
    Brain,
    Files,
    Rings,
}

impl CoreKind {
    pub const ALL: [CoreKind; 4] = [CoreKind::Mind, CoreKind::Brain, CoreKind::Files, CoreKind::Rings];

    pub fn name(self) -> &'static str {
        match self {
            CoreKind::Mind => "mind",
            CoreKind::Brain => "brain",
            CoreKind::Files => "files",
            CoreKind::Rings => "rings",
        }
    }

    /// "files", "network", "dots", "the simple one", "the real one", "Ringe".
    pub fn of_word(word: &str) -> Option<Self> {
        match word.trim().to_lowercase().as_str() {
            "mind" | "real" | "full" | "complex" | "circuit" | "circuitry" | "sphere" | "normal" | "echt" | "echten" | "komplex" => Some(CoreKind::Mind),
            "brain" | "brains" | "brian" | "bran" | "head" | "neurons" | "gehirn" | "hirn" | "kopf" | "neuronen" => Some(CoreKind::Brain),
            "files" | "file" | "galaxy" | "galaxie" | "network" | "net" | "graph" | "dots" | "nodes" | "simple" | "simpler" | "dateien" | "netz" | "netzwerk" | "punkte" | "einfach" | "einfache" | "einfacher" | "einfachen" => Some(CoreKind::Files),
            "rings" | "ring" | "instrument" | "ringe" => Some(CoreKind::Rings),
            _ => None,
        }
    }

    /// How it stands before it turns: the brain shows its left side, its forehead a little
    /// towards Sir; the galaxy is seen from well above.
    fn stance(self, clock: f32) -> M3 {
        match self {
            CoreKind::Brain => mul(&rot_x(0.16), &rot_y(-1.28)),
            CoreKind::Files => mul(&rot_z(-0.10), &rot_x(0.62)),
            _ => stance(clock),
        }
    }
}

// ----------------------------------------------------------------------------- the view ----

pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 3.0;

/// What Sir may tell the core view, by voice or key.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CoreCommand {
    Open(bool),
    /// Absolute zoom (1 = 100 %).
    Zoom(f32),
    /// Relative zoom (× factor).
    ZoomBy(f32),
    /// How fast it turns by itself, × factor (0 holds it still).
    Spin(f32),
    /// Which version of him it shows.
    Kind(CoreKind),
}

/// The core, large: turned by hand from every side, zoomed, with what each layer does written
/// beside it; as his mind, his files or his rings (`CoreKind`).
pub struct MindView {
    /// How far it has turned by itself, about its own axis.
    yaw: f32,
    /// How the hand has turned it, in the view's own axes: a trackball, so it goes all the way
    /// round any way (Sir, 2026-11-26: "from every angle without getting stopped").
    hand: M3,
    /// What the hand has asked of it and it has not turned yet (radians, across and down): it
    /// follows softly, and goes on a little once it is let go.
    owed: Vec2,
    /// How fast it turns by itself now: it slows down and sets off again softly.
    pace: f32,
    zoom: f32,
    zoom_target: f32,
    spin: f32,
    pub kind: CoreKind,
}

impl Default for MindView {
    fn default() -> Self {
        Self { yaw: 0.0, hand: IDENTITY, owed: Vec2::ZERO, pace: 1.0, zoom: 1.0, zoom_target: 1.0, spin: 1.0, kind: CoreKind::default() }
    }
}

impl MindView {
    pub fn set_zoom(&mut self, zoom: f32) {
        self.zoom_target = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
    }

    /// (yaw, pitch) it is turned by: about the upright, and how far its front leans up or down.
    pub fn orientation(&self) -> (f32, f32) {
        (self.yaw + self.hand[0][2].atan2(self.hand[2][2]), (-self.hand[1][2]).clamp(-1.0, 1.0).asin())
    }

    pub fn apply(&mut self, cmd: CoreCommand) {
        match cmd {
            CoreCommand::Open(_) => {}
            CoreCommand::Zoom(z) => self.set_zoom(z),
            CoreCommand::ZoomBy(f) => self.set_zoom(self.zoom_target * f),
            CoreCommand::Spin(f) => self.spin = (if self.spin <= 0.0 { 1.0 } else { self.spin } * f).clamp(0.0, 6.0),
            CoreCommand::Kind(kind) => self.choose(kind),
        }
    }

    /// Shows another version of him, facing Sir as it is meant to be seen first.
    fn choose(&mut self, kind: CoreKind) {
        if kind != self.kind {
            *self = Self { kind, spin: self.spin, zoom: self.zoom, zoom_target: self.zoom_target, ..Self::default() };
        }
    }

    /// The hand turned it by `turn` radians (across, down) in the view's own axes.
    fn turn_by(&mut self, turn: Vec2) {
        self.hand = orthonormal(mul(&mul(&rot_y(turn.x), &rot_x(turn.y)), &self.hand));
    }

    /// The hand moved by `d` points over the core of `radius`: it goes as far as if it were held.
    /// (Sir, 2026-12-14, of how it moved: free to every side, but softer and calmer.)
    pub fn drag(&mut self, d: Vec2, radius: f32) {
        self.owed += d / radius.max(60.0);
    }

    /// How it is turned now: by hand, then a little from above, then about its own axis.
    fn turn(&self, clock: f32) -> M3 {
        // (The globe is open to one side: it looks left and right instead of turning its back.)
        let yaw = if self.kind == CoreKind::Mind { 0.55 * (self.yaw * 1.7).sin() } else { self.yaw };
        mul(&self.hand, &mul(&self.kind.stance(clock), &rot_y(yaw)))
    }

    /// Where a point of the sphere (in radii; +z towards the viewer) lands for a view at
    /// `centre` of `radius`, turned as it is now.
    pub fn project(&self, p: [f32; 3], centre: Pos2, radius: f32) -> (Pos2, f32) {
        View { centre, radius, focal: 3.4 }.project(apply(&self.turn(0.0), p))
    }

    /// One frame. `held`: the pointer is over it, and it stands still to be read.
    pub fn step(&mut self, dt: f32, held: bool) {
        self.zoom = crate::holo_core::follow(self.zoom, self.zoom_target, 9.0, dt);
        self.pace = crate::holo_core::follow(self.pace, if held { 0.0 } else { self.spin }, 3.0, dt);
        self.yaw += 0.10 * self.pace * dt;
        let turn = self.owed * (1.0 - (-5.0 * dt).exp());
        if turn.length() > 1e-6 {
            self.owed -= turn;
            self.turn_by(turn);
        }
    }

    /// Whether it is still settling (the HUD keeps drawing meanwhile; while it spins it always is).
    pub fn moving(&self) -> bool {
        self.spin > 0.0 || self.owed.length() > 1e-3 || (self.zoom - self.zoom_target).abs() > 0.002
    }

    /// What of a view of `rect` is to be seen when Sir asks for it: the core and the names beside
    /// it (`holo_brain::paint_tags`), from top to bottom.
    pub fn room(rect: Rect) -> Rect {
        let half = 1.6 * 0.34 * rect.width().min(rect.height()) + 130.0;
        Rect::from_center_size(rect.center(), vec2((2.0 * half).min(rect.width()), rect.height()))
    }

    /// The radius of the core in a view of `rect`.
    fn reach(&self, rect: Rect) -> f32 {
        rect.width().min(rect.height()) * if self.kind == CoreKind::Files { 0.41 } else { 0.34 } * self.zoom
    }

    /// Draws the view in `rect`. `active`: the parts working now, freshest first, as (name,
    /// layer, 1 just now … 0 fading); `layer_names`: the four layers, inside out.
    pub fn show(&mut self, ui: &mut egui::Ui, rect: Rect, look: &CoreLook, layer_names: &[&str; SHELLS], active: &[(&str, usize, f32)]) {
        let t = holo::theme();
        let dt = crate::holo_motion::dt(ui.ctx());
        let response = ui.interact(rect, ui.id().with("holo_mind_view"), egui::Sense::click_and_drag());
        if response.dragged() {
            self.drag(response.drag_delta(), self.reach(rect));
        }
        if response.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            if wheel != 0.0 {
                self.set_zoom(self.zoom_target * (wheel * 0.0015).exp());
            }
        }
        if response.double_clicked() {
            *self = Self { spin: self.spin, kind: self.kind, ..Self::default() };
        }
        self.step(dt, response.hovered() || response.dragged());
        let p = ui.painter_at(rect);
        // (Over its floor, whose front edge lies 1.6 radii below it, a hologram stands a little higher.)
        let higher = if matches!(self.kind, CoreKind::Mind | CoreKind::Brain) { 0.05 * rect.height() } else { 0.0 };
        let centre = rect.center() - vec2(0.0, higher);
        let radius = self.reach(rect);
        let id = ui.id().with("holo_mind_view");
        let quiet = CoreLook { word: "", ..*look };
        let turn = self.turn(look.clock);
        let mut hovered = None;
        match self.kind {
            CoreKind::Mind => {
                paint_floor(&p, centre, radius, self.orientation().0, look.alpha);
                paint_mind(&p, id, centre, radius, &quiet, &turn, active);
            }
            CoreKind::Brain | CoreKind::Files => {
                let brain = self.kind == CoreKind::Brain;
                if brain {
                    paint_floor(&p, centre, radius, self.orientation().0, look.alpha);
                }
                hovered = paint_files(&p, id, centre, radius, &quiet, &turn, brain, active, response.hover_pos());
                if brain {
                    crate::holo_brain::paint_tags(&p, &View { centre, radius, focal: 3.8 }, &turn, active, look.alpha);
                } else {
                    // (What each arm of the galaxy does, past its last file.)
                    for (arm, lobe) in LOBES.iter().enumerate() {
                        let (at, z) = View { centre, radius, focal: 3.8 }.project(apply(&turn, GALAXY[ENDS[arm]].map(|x| x * 1.16)));
                        let at = pos2(at.x.clamp(rect.left() + 90.0, (rect.right() - 90.0).max(rect.left() + 90.0)), at.y);
                        holo::text(&p, at, Align2::CENTER_CENTER, Face::Label, lobe.does, 8.0, a(t.ink(), (0.35 + 0.55 * nearness(z)) * look.alpha));
                    }
                }
            }
            CoreKind::Rings => {
                crate::holo_core::paint(&p, id, crate::holo_core::CoreStyle::Simple, centre, radius, &quiet);
                // (The hands of his clock are named round the dial, where they stand; where both
                // point the same way, one name under the other.)
                let mut named: Option<(f32, f32)> = None;
                for (name, from, angle) in crate::holo_core::hands(look) {
                    let side = angle.cos().signum();
                    let mut to = holo::polar(centre, 1.24 * radius, angle) + vec2(10.0 * side, 0.0);
                    if let Some((_, y)) = named.filter(|(other, y)| *other == side && (to.y - y).abs() < 14.0) {
                        to.y = y + if to.y < y { -14.0 } else { 14.0 };
                    }
                    named = Some((side, to.y));
                    let shown = 0.6 * (1.0 - crate::holo_voice::risen(look)) * look.alpha;
                    holo::leader(&p, holo::polar(centre, from * radius, angle), to, a(t.ink(), 0.6 * shown));
                    holo::text(&p, to + vec2(6.0 * side, 0.0), if side > 0.0 { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER }, Face::Label, name, 8.0, a(t.ink(), shown));
                }
            }
        }

        // What it is, top left, and its versions as keys.
        let at = rect.left_top() + vec2(4.0, 6.0);
        let readout = match self.kind {
            CoreKind::Mind => {
                let (wires, plates) = census();
                format!("{SHELLS} LAYERS // {wires} TRACES // {plates} PLATES, ONE FOR EVERY PART THAT ACTS")
            }
            CoreKind::Brain | CoreKind::Files => format!("{} FILES // {} LINKS // {} LINES // 1 GRAIN = {GRAIN} LINES", files().len(), links().count(), files().iter().map(|(_, n)| *n as u64).sum::<u64>()),
            CoreKind::Rings => "HIS VOICE // YOUR VOICE // THE CLOCK".to_string(),
        };
        // (The rings are flat: they zoom, but there is nothing to turn.)
        let hint = if self.kind == CoreKind::Rings { "WHEEL TO ZOOM // DOUBLE CLICK TO RESET" } else { "DRAG TO TURN // WHEEL TO ZOOM // DOUBLE CLICK TO RESET" };
        holo::text(&p, at, Align2::LEFT_TOP, Face::Label, &format!("Core // {}", self.kind.name()), 12.0, a(t.ink(), look.alpha));
        holo::text(&p, at + vec2(0.0, 20.0), Align2::LEFT_TOP, Face::Mono, &readout, 10.5, a(t.muted(), look.alpha));
        holo::text(&p, at + vec2(0.0, 36.0), Align2::LEFT_TOP, Face::Mono, hint, 10.5, a(t.faint(), look.alpha));
        let mut x = at.x;
        for kind in CoreKind::ALL {
            let label = kind.name().to_uppercase();
            let key = Rect::from_min_size(pos2(x, at.y + 56.0), vec2(crate::holo_kit::key_width(&p, &label), 22.0));
            let clicked = ui.interact(key, id.with(kind.name()), egui::Sense::click());
            crate::holo_kit::key(&p, key, &label, if clicked.hovered() { 1.0 } else { 0.0 }, clicked.is_pointer_button_down_on(), self.kind == kind, look.alpha);
            if clicked.clicked() {
                self.choose(kind);
            }
            x = key.right() + 6.0;
        }
        // The file under the pointer, named.
        if let Some(i) = hovered {
            let (name, lines) = graph::CORE_FILES[i];
            let joined = links().filter(|(a, b, _)| *a == i || *b == i).count();
            let from = file_on_screen(i, &turn, centre, radius, self.kind == CoreKind::Brain);
            crate::holo_kit::callout(&p, from, from + vec2(40.0, -36.0), &format!("{} // {lines} LINES // {joined} LINKS", name.trim_end_matches(".rs").replace('_', " ")), look.alpha);
        }

        // The layers, inside out, each with how hard it works: bottom left.
        let mut y = rect.bottom() - 6.0 - SHELLS as f32 * 22.0;
        for (i, name) in layer_names.iter().enumerate() {
            let row = Rect::from_min_size(pos2(rect.left() + 4.0, y), vec2(260.0, 18.0));
            holo::text(&p, row.left_center(), Align2::LEFT_CENTER, Face::Mono, &format!("L{}", i + 1), 10.5, a(t.accent(), look.alpha));
            holo::text(&p, row.left_center() + vec2(26.0, 0.0), Align2::LEFT_CENTER, Face::Label, name, 8.0, a(t.ink(), 0.9 * look.alpha));
            crate::holo_kit::cells(&p, Rect::from_min_size(pos2(row.left() + 116.0, row.center().y - 4.0), vec2(140.0, 8.0)), look.layers[i], 20, t.accent(), look.alpha);
            if self.kind == CoreKind::Mind {
                // (From the edge of its shell's opening; his voice's from the heart.)
                let edge = if i == 0 { [0.0; 3] } else { unit_at(-0.95 + 0.12 * i as f32, -CUT[i]).map(|x| x * REACH[i]) };
                let (from, _) = View { centre, radius, focal: 3.8 }.project(apply(&turn, edge));
                holo::leader(&p, from, row.right_center() + vec2(8.0, 0.0), a(t.ink(), (0.16 + 0.30 * look.layers[i]) * look.alpha));
            }
            y += 22.0;
        }

        // The parts at work, each on a leader from its layer (from its own point among his
        // files): right, in the order their lines leave in, so none crosses another. In his
        // brain the lobes' tags name them, and of the rings each says what it shows.
        let mut rows: Vec<(&str, f32, Pos2)> = match self.kind {
            CoreKind::Brain => Vec::new(),
            CoreKind::Rings => [("his voice", 0.35, -0.9), ("his thoughts", 0.60, -0.5), ("your voice", 1.06, -0.2)]
                .map(|(name, out, angle)| (name, 0.6 * (1.0 - crate::holo_voice::risen(look)), holo::polar(centre, out * radius, angle)))
                .into(),
            kind => active
                .iter()
                .take(9)
                .enumerate()
                .map(|(k, (name, layer, fresh))| {
                    let shell = REACH[(*layer).min(SHELLS - 1)] * radius;
                    let angle = -0.9 + k as f32 * 0.23;
                    let file = files().iter().position(|(file, _)| file == name).filter(|_| kind == CoreKind::Files);
                    (*name, *fresh, file.map_or(pos2(centre.x + shell * angle.cos(), centre.y + shell * angle.sin()), |i| file_on_screen(i, &turn, centre, radius, false)))
                })
                .collect(),
        };
        rows.sort_by_key(|(name, _, from)| (((from.x + from.y) / 16.0) as i32, *name));
        for (k, (name, fresh, from)) in rows.into_iter().enumerate() {
            let to = pos2((centre.x + radius * 1.45).min(rect.right() - 150.0), centre.y - radius * 0.95 + k as f32 * 24.0);
            crate::holo_kit::callout(&p, from, to, &name.trim_end_matches(".rs").replace('_', " "), (0.25 + 0.75 * fresh) * look.alpha);
        }

        // The zoom, bottom right: a ruler from 50 to 300 %.
        let ruler = Rect::from_min_size(pos2(rect.right() - 164.0, rect.bottom() - 20.0), vec2(160.0, 14.0));
        crate::holo_kit::slider(&p, ruler, (self.zoom - MIN_ZOOM) / (MAX_ZOOM - MIN_ZOOM), 0.0, look.alpha);
        holo::text(&p, ruler.left_top() + vec2(0.0, -6.0), Align2::LEFT_BOTTOM, Face::Mono, &format!("ZOOM {:.0} %", self.zoom_target * 100.0), 10.5, a(t.muted(), look.alpha));
        if self.moving() {
            ui.ctx().request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sir, 2026-11-26: "look at the core from every angle without getting stopped": dragged up
    /// it goes on over the top to its back, and upside down a drag right still turns what faces
    /// him to the right.
    #[test]
    fn the_core_turns_all_the_way_round_by_hand() {
        let mut view = MindView::default();
        let pull = |view: &mut MindView, d: Vec2| {
            view.drag(d, 250.0);
            (0..90).for_each(|_| view.step(1.0 / 60.0, true));
        };
        for _ in 0..4 {
            pull(&mut view, vec2(0.0, -200.0));
        }
        let front = apply(&view.hand, [0.0, 0.0, 1.0]);
        assert!(front[2] < -0.9, "over the top to its back: {front:?}");
        let facing = view.hand[2];
        pull(&mut view, vec2(20.0, 0.0));
        assert!(apply(&view.hand, facing)[0] > 0.05, "a drag right moves it right, upside down too");
        // It follows softly: a tenth of the way in the first frame at most, all of it in the end.
        let before = view.hand;
        view.drag(vec2(250.0, 0.0), 250.0);
        view.step(1.0 / 60.0, true);
        let turned = |was: &M3, is: &M3| ((0..3).map(|i| (0..3).map(|j| was[i][j] * is[i][j]).sum::<f32>()).sum::<f32>() / 2.0 - 0.5).clamp(-1.0, 1.0).acos();
        assert!(turned(&before, &view.hand) < 0.1 && view.moving(), "{}", turned(&before, &view.hand));
        pull(&mut view, Vec2::ZERO);
        assert!((turned(&before, &view.hand) - 1.0).abs() < 0.02, "{}", turned(&before, &view.hand));
        for k in 0..1000 {
            view.drag(vec2((k % 7) as f32 * 3.0, (k % 5) as f32 * 3.0 - 6.0), 250.0);
            view.step(1.0 / 60.0, true);
        }
        for row in view.hand {
            let length = (row[0] * row[0] + row[1] * row[1] + row[2] * row[2]).sqrt();
            assert!((length - 1.0).abs() < 1e-3, "still a pure turn after a thousand: {:?}", view.hand);
        }
    }

    /// His files as a galaxy: every file a point of its own, on the arm of its lobe, and what he
    /// uses most nearest the middle.
    #[test]
    fn his_files_stand_apart_along_their_arms() {
        let n = files().len();
        assert!(n > 100 && links().count() > 500, "{n} files, {} links", links().count());
        let out = |i: usize| GALAXY[i][0].hypot(GALAXY[i][2]);
        assert!((0..n).all(|i| (0.05..1.3).contains(&out(i))));
        let near = |a: V3, b: V3| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs() < 0.01;
        let on_top = (0..n).map(|i| (i + 1..n).filter(|j| near(GALAXY[i], GALAXY[*j])).count()).sum::<usize>();
        assert!(on_top < n / 20, "{on_top} pairs of files on one spot");
        for (arm, lobe) in LOBES.iter().enumerate() {
            let here: Vec<usize> = (0..n).filter(|i| lobe_of(files()[*i].0) == arm).collect();
            // (Of files used as much, the first one stands innermost.)
            let most = *here.iter().min_by_key(|i| std::cmp::Reverse(USED[**i])).expect("an arm has files");
            assert!(here.iter().all(|i| out(most) <= out(*i)), "{}: {} is used most", lobe.name, files()[most].0);
        }
        assert_eq!(CoreKind::of_word("simpler"), Some(CoreKind::Files));
        assert_eq!(CoreKind::of_word("Ringe"), Some(CoreKind::Rings));
        assert_eq!(CoreKind::of_word("Gehirn"), Some(CoreKind::Brain));
    }

    #[test]
    fn the_mind_is_the_same_every_time_and_every_wire_lies_on_its_shell() {
        let (first, again) = (build(0x4A41_4921), build(0x4A41_4921));
        assert_eq!(first.len(), again.len());
        assert!(first.len() > 300, "dense enough to read as circuitry: {}", first.len());
        for (x, y) in first.iter().zip(&again) {
            assert_eq!(x.points, y.points);
            assert!(x.points.len() >= 2);
            for q in &x.points {
                let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
                assert!((len - 1.0).abs() < 1e-4, "{len}");
            }
        }
    }

    /// Every file that acts for him has its plate on the tools shell, none lies on another, and
    /// each shell's opening is wider than the one under it, so one sees in to the heart.
    #[test]
    fn every_tool_has_its_plate_and_the_shells_open_in_steps() {
        let tools = files().iter().filter(|(name, _)| crate::mind_activity::layer(name) == 2).count();
        assert_eq!(PLATES.len(), tools);
        assert!(tools > 100, "{tools}");
        for (file, [south, west, north, east]) in PLATES.iter() {
            assert!(south < north && west < east && north.abs() < PI / 2.0 && south.abs() < PI / 2.0, "{}", files()[*file].0);
        }
        for pair in PLATES.windows(2) {
            let (a, b) = (pair[0].1, pair[1].1);
            assert!(a[0] != b[0] || a[3] < b[1], "side by side in one row: {a:?} {b:?}");
        }
        assert!(CUT.windows(2).all(|w| w[0] < w[1]) && REACH.windows(2).all(|w| w[0] < w[1]));
        assert!(cut_open(1, [0.0, 0.3, 1.0]) && !cut_open(1, [0.0, 0.3, -1.0]) && !cut_open(1, [1.0, 0.0, 0.5]));
    }

    /// A wire runs along a latitude or up a meridian, never across: that is what makes it
    /// circuitry.
    #[test]
    fn wires_step_along_the_grid() {
        let mind = build(7);
        let mut stepped = 0;
        for wire in &mind {
            for pair in wire.points.windows(2) {
                let same_lat = (pair[0][1] - pair[1][1]).abs() < 1e-4;
                let lon = |q: V3| q[2].atan2(q[0]);
                let turn = (lon(pair[0]) - lon(pair[1])).abs();
                let same_lon = turn < 1e-3 || (turn - TAU).abs() < 1e-3;
                assert!(same_lat || same_lon, "a diagonal step: {pair:?}");
                stepped += 1;
            }
        }
        assert!(stepped > 1000);
    }

    #[test]
    fn the_front_is_bright_and_the_back_falls_away() {
        assert!(nearness(1.0) > 0.99 && nearness(-1.0) < 0.01);
        assert!(nearness(0.3) > nearness(-0.3));
        let view = View { centre: pos2(400.0, 300.0), radius: 100.0, focal: 3.4 };
        let (front, _) = view.project([1.0, 0.0, 1.0]);
        let (back, _) = view.project([1.0, 0.0, -1.0]);
        assert!(front.x > back.x, "what is nearer is drawn larger");
    }
}
