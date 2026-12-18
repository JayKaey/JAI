//! The world of blocks (`Kind::World`): Fairy's film (`fairy`) built of cubes, seen by an eye that
//! flies through it, the song's words built into it as they are sung. Lengths here are blocks: x
//! right, y up, z away from the eye.

use super::super::draw::haze_ring;
use super::*;
use eframe::egui::{epaint::WHITE_UV, pos2, ColorImage, Context, Id, TextureFilter, TextureHandle, TextureId, TextureOptions, TextureWrapMode};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

#[path = "gui_party_fairy.rs"]
mod fairy;
#[path = "gui_party_light.rs"]
mod light;

use light::{seen, Sun, Water};

// ---------------------------------------------------------------------------------- space ----

type V3 = [f32; 3];

/// A quick hasher for keys of a few numbers (cells, faces): nothing here needs a defence against
/// keys made to collide, and the world asks it tens of thousands of times a frame.
#[derive(Default)]
struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x0100_0000_01B3);
        }
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}

type Fast = BuildHasherDefault<Quick>;

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn times(a: V3, k: f32) -> V3 {
    a.map(|v| v * k)
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: V3) -> V3 {
    times(a, 1.0 / dot(a, a).sqrt().max(1e-6))
}

fn far(a: V3, b: V3) -> f32 {
    dot(sub(a, b), sub(a, b)).sqrt()
}

fn lerp(a: V3, b: V3, x: f32) -> V3 {
    add(a, times(sub(b, a), x))
}

/// A number of its own for a place in a grid.
fn hash(x: i32, y: i32) -> usize {
    (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) as u32 as usize
}

/// How wide the eye sees from its top to its bottom (radians).
const FOV: f32 = 1.0;

/// The eye: where it is, its three ways, how large a block one block away looks (points), and
/// what of the screen it sees, with room round it for what the beat brings nearer.
struct Eye {
    at: V3,
    right: V3,
    up: V3,
    ahead: V3,
    lens: f32,
    mid: Pos2,
    seen: Rect,
}

impl Eye {
    /// At `at`, looking at `to`, tipped sideways by `roll` (radians).
    fn new(cx: &Cx, at: V3, to: V3, roll: f32) -> Self {
        let ahead = unit(sub(to, at));
        let right = unit(cross([0.0, 1.0, 0.0], ahead));
        let up = cross(ahead, right);
        let (sin, cos) = roll.sin_cos();
        let (right, up) = (add(times(right, cos), times(up, sin)), sub(times(up, cos), times(right, sin)));
        let seen = Rect::from_center_size(cx.mid, cx.half * 2.0 * cx.u).expand(40.0 * cx.u);
        Eye { at, right, up, ahead, lens: cx.half.y / (FOV / 2.0).tan() * cx.u, mid: cx.mid, seen }
    }

    /// Where `p` is seen and how far ahead it is; None behind the eye or right before it.
    fn see(&self, p: V3) -> Option<(Pos2, f32)> {
        let d = sub(p, self.at);
        let z = dot(d, self.ahead);
        (z > 0.3).then(|| (self.mid + vec2(dot(d, self.right), -dot(d, self.up)) * (self.lens / z), z))
    }

    /// Where it sees four corners: None if one is behind it, or all lie off one side of the screen.
    fn corners(&self, points: [V3; 4]) -> Option<[Pos2; 4]> {
        let mut out = [Pos2::ZERO; 4];
        for (k, p) in points.into_iter().enumerate() {
            out[k] = self.see(p)?.0;
        }
        let s = self.seen;
        let off = |side: &dyn Fn(&Pos2) -> bool| out.iter().all(side);
        (!(off(&|p| p.x < s.left()) || off(&|p| p.x > s.right()) || off(&|p| p.y < s.top()) || off(&|p| p.y > s.bottom()))).then_some(out)
    }
}

// --------------------------------------------------------------------------------- blocks ----

/// What a block is made of: the colours of its top, its sides and its bottom, the colour along
/// the top of its sides (grass hanging over), how much its pixels differ and what they make, and
/// whether it gives light of its own (no shade, little haze).
#[derive(Clone, Copy)]
struct Block {
    top: [u8; 3],
    side: [u8; 3],
    low: [u8; 3],
    rim: Option<[u8; 3]>,
    grain: f32,
    pattern: Pattern,
    lit: bool,
}

/// What the pixels of a block's faces make: a fine speckle, stone, planks, a log (rings on its
/// ends), birch bark, leaves, a cut block (a darker edge round it, so that each block of a word
/// shows), water (ripples of light across it, and the world mirrored in it), glass (a pale frame
/// and streaks, the world behind it showing through), metal (brushed, the light glinting off it),
/// crystal (bright facets), paper (fibres, a deckled edge), cut stone (bricks in their mortar),
/// embers (glowing veins in dark crust), rose petals (curling crimson), or the light under water
/// in one of its moments (`grain`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Pattern {
    Fine,
    Stone,
    Planks,
    Log,
    Birch,
    Leaves,
    Cut,
    Water,
    Glass,
    Metal,
    Crystal,
    Paper,
    Bricks,
    Ember,
    Petals,
    Caustic,
}

const fn one(c: [u8; 3], grain: f32) -> Block {
    Block { top: c, side: c, low: c, rim: None, grain, pattern: Pattern::Fine, lit: false }
}

const fn made(c: [u8; 3], grain: f32, pattern: Pattern) -> Block {
    Block { pattern, ..one(c, grain) }
}

const fn light(c: [u8; 3]) -> Block {
    Block { lit: true, ..made(c, 0.06, Pattern::Cut) }
}

impl Block {
    /// Whether its pixels are all but alike: drawn in one colour however near.
    fn plain(&self) -> bool {
        self.pattern == Pattern::Fine && self.rim.is_none() && self.grain < 0.05
    }
}

const GRASS: Block = Block { top: [98, 170, 64], side: [134, 96, 64], low: [134, 96, 64], rim: Some([98, 170, 64]), grain: 0.2, pattern: Pattern::Fine, lit: false };
const MOSSY: Block = Block { top: [104, 176, 70], side: [148, 148, 146], low: [148, 148, 146], rim: Some([104, 176, 70]), grain: 0.2, pattern: Pattern::Stone, lit: false };
const STONE: Block = made([116, 116, 122], 0.18, Pattern::Stone);
const PLANK: Block = made([196, 154, 92], 0.14, Pattern::Planks);
const BARK: Block = Block { top: [160, 126, 82], side: [98, 74, 50], low: [160, 126, 82], rim: None, grain: 0.22, pattern: Pattern::Log, lit: false };
const BIRCH: Block = Block { top: [200, 184, 150], side: [226, 222, 212], low: [200, 184, 150], rim: None, grain: 0.12, pattern: Pattern::Birch, lit: false };
const LEAF: Block = made([58, 132, 48], 0.24, Pattern::Leaves);
const BLOSSOM: Block = made([248, 178, 208], 0.16, Pattern::Leaves);
const LILAC: Block = made([200, 146, 226], 0.2, Pattern::Leaves);
const NIGHT_LEAF: Block = made([28, 66, 42], 0.26, Pattern::Leaves);
const PINE: Block = made([36, 92, 56], 0.24, Pattern::Leaves);
const VINE: Block = made([34, 84, 44], 0.3, Pattern::Leaves);
const DIRT: Block = one([134, 96, 64], 0.2);
const PATH: Block = made([156, 126, 84], 0.2, Pattern::Stone);
const WATER: Block = made([60, 118, 206], 0.08, Pattern::Water);
const SAND: Block = one([224, 208, 152], 0.1);
const PAGE: Block = one([242, 234, 214], 0.03);
const WAX: Block = one([244, 236, 218], 0.04);
const NIGHT_WATER: Block = made([34, 56, 104], 0.06, Pattern::Water);
const OBSIDIAN: Block = made([34, 20, 52], 0.22, Pattern::Stone);
const AMETHYST: Block = one([140, 84, 210], 0.3);
const HEART: Block = one([228, 40, 72], 0.1);
const HEART_DEEP: Block = one([152, 18, 48], 0.12);
const HEART_SHINE: Block = one([255, 150, 184], 0.06);
const HEDGE: Block = made([40, 94, 46], 0.26, Pattern::Leaves);
const CORAL: [Block; 4] = [one([250, 104, 120], 0.2), one([255, 168, 60], 0.2), one([178, 90, 232], 0.22), one([72, 206, 208], 0.2)];
const KELP: Block = made([58, 152, 78], 0.2, Pattern::Leaves);
const SKIN: Block = one([250, 210, 182], 0.04);
const SPINES: [Block; 5] = [one([150, 46, 46], 0.16), one([46, 84, 146], 0.16), one([58, 116, 66], 0.16), one([182, 138, 58], 0.16), one([104, 58, 126], 0.16)];
const PINK: Block = made([246, 166, 200], 0.08, Pattern::Cut);
const LANTERN: Block = light([255, 206, 120]);
const FLAME: Block = light([255, 192, 86]);
const SPELL: Block = light([214, 172, 255]);
const ROSE_LIGHT: Block = light([255, 124, 160]);

/// The way to the sun, where a place sets none of its own (`World::sun`): high, a little to the
/// left, behind the eye.
const SUN: V3 = [-0.35, 0.85, -0.4];

/// How open a corner of a face is to the sky for the blocks beside it before the face: none, one,
/// two (or the one between them), all three.
const OPEN: [f32; 4] = [1.0, 0.8, 0.63, 0.5];

/// The light under water, each of its eight moments a picture of its own (its `grain`).
const CAUSTICS: [Block; 8] = [caustic(0.0), caustic(1.0), caustic(2.0), caustic(3.0), caustic(4.0), caustic(5.0), caustic(6.0), caustic(7.0)];

const fn caustic(moment: f32) -> Block {
    Block { grain: moment, ..made([170, 226, 255], 0.0, Pattern::Caustic) }
}

// ---------------------------------------------------------------------------------- world ----

/// A box: its low corner, its edges along its width, height and depth, its block, how strongly it
/// shows, which of its faces another box of its own covers (bits: left, right, below, above,
/// before, behind), its cell where it stands in the grid, whether it lies under all else (a page,
/// a desk), whether it rises with its place, and the skin it wears (a part of a body).
#[derive(Clone, Copy)]
struct Cube {
    at: V3,
    edges: [V3; 3],
    block: Block,
    alpha: f32,
    covered: u8,
    cell: Option<[i32; 3]>,
    under: bool,
    rises: bool,
    skin: Option<Skinned>,
}

/// A part of a body: whose skin it wears, where each of its faces stands in that skin (pixels:
/// across, down, wide, high; by face as `draw` counts them: left, right, below, above, before,
/// behind), whether it is the outer layer (hair, clothes: partly see-through), and how much light
/// it takes (0: a silhouette).
#[derive(Clone, Copy)]
struct Skinned {
    who: usize,
    faces: [[u8; 4]; 6],
    outer: bool,
    light: f32,
}

/// A picture of pixels: its middle, one pixel across and one up, its rows, the colour of each
/// sign in them (with how strongly it shows), and whether it gives light of its own.
struct Sprite {
    at: V3,
    across: V3,
    up: V3,
    rows: &'static [&'static str],
    colours: &'static [(u8, [u8; 4])],
    lit: bool,
}

/// A speck that always faces the eye (a petal, a spark, a bubble); one of light glows.
struct Speck {
    at: V3,
    size: f32,
    colour: [u8; 3],
    alpha: f32,
    lit: bool,
}

/// A place as it is built for one moment.
#[derive(Default)]
struct World {
    cubes: Vec<Cube>,
    solid: HashSet<[i32; 3], Fast>,
    /// Squares of ground: their corner, their side, their block.
    tiles: Vec<(V3, f32, Block)>,
    sprites: Vec<Sprite>,
    specks: Vec<Speck>,
    /// Soft light about a point: where, how far it reaches (blocks), its colour and strength. It
    /// lights what stands near it too, as a lamp.
    glows: Vec<(V3, f32, [u8; 3], f32)>,
    /// The dark beneath things close over the ground (a crown of leaves, a body): their middle
    /// there, and how far they reach. Their shadows from the sun fall of themselves.
    blobs: Vec<(V3, f32)>,
    /// The way to the sun (the moon by night), where the place has one of its own.
    sun: Option<V3>,
    /// How much of the sky clouds of blocks cover (0: none).
    clouds: f32,
    /// The height of the water's face over a place under water: the light dancing on what lies
    /// beneath it.
    caustics: Option<f32>,
}

const UNIT: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

impl World {
    /// A block in the grid: where two touch, the faces between them are not drawn.
    fn put(&mut self, cell: [i32; 3], block: Block) {
        if self.solid.insert(cell) {
            self.cubes.push(Cube { at: cell.map(|c| c as f32), edges: UNIT, block, alpha: 1.0, covered: 0, cell: Some(cell), under: false, rises: true, skin: None });
        }
    }

    /// A box anywhere along the world's ways, in pieces of eight blocks at most, so that each is
    /// drawn before or after what stands near it as it should be.
    fn boxed(&mut self, at: V3, size: V3, block: Block, under: bool) {
        let n = size.map(|s| (s / 8.0).ceil().max(1.0) as usize);
        let piece: V3 = std::array::from_fn(|k| size[k] / n[k] as f32);
        for (i, j, k) in (0..n[0]).flat_map(|i| (0..n[1]).flat_map(move |j| (0..n[2]).map(move |k| (i, j, k)))) {
            let covered = u8::from(i > 0) | u8::from(i + 1 < n[0]) << 1 | u8::from(j > 0) << 2 | u8::from(j + 1 < n[1]) << 3 | u8::from(k > 0) << 4 | u8::from(k + 1 < n[2]) << 5;
            let at = add(at, [i as f32 * piece[0], j as f32 * piece[1], k as f32 * piece[2]]);
            self.cubes.push(Cube { at, edges: [[piece[0], 0.0, 0.0], [0.0, piece[1], 0.0], [0.0, 0.0, piece[2]]], block, alpha: 1.0, covered, cell: None, under, rises: true, skin: None });
        }
    }

    /// A picture of blocks: a box `deep` long at each of `cells` (across, up) from `origin` along
    /// `ways` (one block across, one up, one away), of the block `block` gives it, moved by and as
    /// strong as `lay` says.
    fn cells(&mut self, cells: &[[i32; 2]], origin: V3, ways: [V3; 3], deep: f32, block: &dyn Fn([i32; 2]) -> Block, lay: &dyn Fn([i32; 2]) -> (V3, f32)) {
        let set: HashSet<[i32; 2], Fast> = cells.iter().copied().collect();
        let [across, up, away] = ways;
        for &[x, y] in cells {
            let (by, alpha) = lay([x, y]);
            if alpha < 0.01 {
                continue;
            }
            // (A neighbour covers a face only while it stands where this one does.)
            let beside = |c: [i32; 2]| set.contains(&c) && far(lay(c).0, by) < 0.05;
            let covered = u8::from(beside([x - 1, y])) | u8::from(beside([x + 1, y])) << 1 | u8::from(beside([x, y - 1])) << 2 | u8::from(beside([x, y + 1])) << 3;
            let at = add(add(origin, by), add(times(across, x as f32), times(up, y as f32)));
            self.cubes.push(Cube { at, edges: [across, up, times(away, deep)], block: block([x, y]), alpha, covered, cell: None, under: false, rises: false, skin: None });
        }
    }

    fn speck(&mut self, at: V3, size: f32, colour: [u8; 3], alpha: f32, lit: bool) {
        self.specks.push(Speck { at, size, colour, alpha, lit });
    }

    /// A picture standing on `foot`, facing the eye.
    fn sprite(&mut self, foot: V3, size: f32, rows: &'static [&'static str], colours: &'static [(u8, [u8; 4])]) {
        let at = add(foot, [0.0, rows.len() as f32 * size / 2.0, 0.0]);
        self.sprites.push(Sprite { at, across: [size, 0.0, 0.0], up: [0.0, size, 0.0], rows, colours, lit: false });
    }

    /// The ground at height `y` over `xs` and `zs`, of what `ground` says at each block (None: a
    /// hole), in squares as large as they are far from `eye`.
    fn floor(&mut self, xs: [f32; 2], zs: [f32; 2], y: f32, eye: V3, ground: &dyn Fn(i32, i32) -> Option<Block>) {
        for x in (xs[0] / 4.0).floor() as i32..=(xs[1] / 4.0).floor() as i32 {
            for z in (zs[0] / 4.0).floor() as i32..=(zs[1] / 4.0).floor() as i32 {
                self.square([x * 4, z * 4], 4, y, eye, ground);
            }
        }
    }

    fn square(&mut self, [x, z]: [i32; 2], side: i32, y: f32, eye: V3, ground: &dyn Fn(i32, i32) -> Option<Block>) {
        let middle = [x as f32 + side as f32 / 2.0, y, z as f32 + side as f32 / 2.0];
        if side > 1 && far(middle, eye) < 48.0 * side as f32 {
            let h = side / 2;
            for (dx, dz) in [(0, 0), (h, 0), (0, h), (h, h)] {
                self.square([x + dx, z + dz], h, y, eye, ground);
            }
        } else if let Some(block) = ground(x, z) {
            self.tiles.push(([x as f32, y, z as f32], side as f32, block));
        }
    }

    /// A tree on `foot`: a trunk `high` blocks tall and a round crown about its top.
    fn tree(&mut self, [x, y, z]: [i32; 3], high: i32, bark: Block, leaf: Block, n: usize) {
        self.blobs.push(([x as f32 + 0.5, y as f32 + 0.02, z as f32 + 0.5], 2.4 + (n % 2) as f32));
        for k in 0..high {
            self.put([x, y + k, z], bark);
        }
        let r = 2 + (n % 2) as i32;
        for (dx, dy, dz) in (-r..=r).flat_map(|dx| (-1..=r).flat_map(move |dy| (-r..=r).map(move |dz| (dx, dy, dz)))) {
            let d = (dx * dx + dy * dy * 2 + dz * dz) as f32;
            if d <= (r * r) as f32 + 1.5 - 3.0 * rnd(n ^ hash(dx * 17 + dz, dy), 41) {
                self.put([x + dx, y + high + dy, z + dz], leaf);
            }
        }
    }

    /// A pine on `foot`: a trunk `high` blocks tall in rings of needles that narrow to its top,
    /// each a little narrower than the one under it, every other one narrower still.
    fn pine(&mut self, [x, y, z]: [i32; 3], high: i32, bark: Block, leaf: Block) {
        let top = y + high + 1;
        self.blobs.push(([x as f32 + 0.5, y as f32 + 0.02, z as f32 + 0.5], 2.0));
        for k in 0..high {
            self.put([x, y + k, z], bark);
        }
        for ly in y + 2..=top {
            let r = ((top - ly) as f32 * 0.42).ceil() as i32 - (top - ly) % 2;
            for (dx, dz) in (-r..=r).flat_map(|dx| (-r..=r).map(move |dz| (dx, dz))) {
                if dx * dx + dz * dz <= r * r + 1 {
                    self.put([x + dx, ly, z + dz], leaf);
                }
            }
        }
    }
}

/// One spot in each square of `cell` blocks over `xs` and `zs` (those within them): where it is,
/// and a number of its own; the same wherever the eye goes.
fn scatter(xs: [f32; 2], zs: [f32; 2], cell: f32, salt: u32) -> impl Iterator<Item = (f32, f32, usize)> {
    let (i0, i1, j0, j1) = ((xs[0] / cell).floor() as i32, (xs[1] / cell).floor() as i32, (zs[0] / cell).floor() as i32, (zs[1] / cell).floor() as i32);
    (i0..=i1)
        .flat_map(move |i| {
            (j0..=j1).map(move |j| {
                let n = hash(i, j) ^ salt as usize;
                ((i as f32 + rnd(n, salt)) * cell, (j as f32 + rnd(n, salt + 1)) * cell, n)
            })
        })
        .filter(move |(x, z, _)| (xs[0]..=xs[1]).contains(x) && (zs[0]..=zs[1]).contains(z))
}

// ----------------------------------------------------------------------------------- draw ----

/// How a place is lit: its sky from the top down to the horizon, the haze far things fade into
/// and between which distances, the colour of its light, and whether stars and a full moon stand
/// in its sky.
#[derive(Clone, Copy)]
struct Air {
    sky: [[u8; 3]; 2],
    haze: [u8; 3],
    fades: [f32; 2],
    light: [f32; 3],
    stars: bool,
    moon: bool,
}

/// What is drawn: a face (mirrored or not), a picture, a speck, a glow or the dark under
/// something; the last three also as the water mirrors them.
enum Mark {
    Face(Side),
    Sprite(usize),
    Speck(usize),
    Glow(usize),
    Blob(usize),
    MirroredSprite(usize),
    MirroredSpeck(usize),
    MirroredGlow(usize),
}

/// A place being built rises into it: what is nearest the middle first.
struct Rising {
    middle: V3,
    since: f32,
}

impl Rising {
    /// How far below its place something at `p` still is, and how strongly it shows.
    fn at(&self, p: V3) -> (f32, f32) {
        let x = smooth((self.since - far(p, self.middle) / 90.0) / 0.45);
        ((1.0 - x) * 7.0, x)
    }
}

/// How much of what stands `depth` blocks away the haze leaves.
fn clear(depth: f32, air: &Air) -> f32 {
    1.0 - smooth((depth - air.fades[0]) / (air.fades[1] - air.fades[0]))
}

/// The colour (0-255) of something of `base` in the light `l` (none: it gives its own), `depth`
/// blocks away.
fn seen_as(base: [u8; 3], l: Option<[f32; 3]>, depth: f32, air: &Air) -> [f32; 3] {
    let haze = (1.0 - clear(depth, air)) * if l.is_none() { 0.3 } else { 1.0 };
    std::array::from_fn(|k| mix(f32::from(base[k]) * l.map_or(1.0, |l| seen(l[k])), f32::from(air.haze[k]), haze))
}

/// `p` stirred by the wind at `t`: leaves and grass sway a breath about where they stand.
fn sway(p: V3, t: f32) -> V3 {
    add(p, [0.06 * (t * 1.6 + p[0] * 0.55 + p[2] * 0.35).sin(), 0.0, 0.045 * (t * 1.25 + p[2] * 0.6 - p[0] * 0.25).sin()])
}

/// A colour (0-255) as strong as its fourth (0-1) says.
fn colour([r, g, b, a]: [f32; 4]) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    let c = |v: f32| (v.clamp(0.0, 255.0) * a) as u8;
    Color32::from_rgba_premultiplied(c(r), c(g), c(b), (a * 255.0) as u8)
}

/// A face of a box as it is drawn: its corner and its edges along and up it (blocks), where the
/// eye sees its corners, its block and which face of it this is (its top, a side, its bottom), the
/// way it faces, how strongly it shows, how open each corner is to the sky for the blocks round
/// it, the skin it wears (which face of the part it is, and whether its picture is laid the other
/// way), the height of the water it is seen in (a face of the world as the water mirrors it), and
/// whether the wind stirs it.
struct Side {
    base: V3,
    along: V3,
    up: V3,
    corners: [Pos2; 4],
    block: Block,
    face: usize,
    normal: V3,
    alpha: f32,
    dark: [f32; 4],
    skin: Option<(Skinned, usize, bool)>,
    mirror: Option<f32>,
    sways: bool,
}

/// The world as `eye` sees it in `air`, while it rises into its place: the sky and its clouds,
/// what the water mirrors, the ground, then all else, the farthest first, each lit as `light` has
/// it; then the beams through the leaves and the sun in the eye.
fn draw(cx: &mut Cx, w: &World, eye: &Eye, air: &Air, rising: &Rising) {
    let began = Instant::now();
    let mut sun = Sun::of(w, eye.at, air, cx.t);
    let water = Water::of(w, eye.at);
    sun.mirror = water.is_some();
    light::sky(cx, eye, air, &sun, sun.mirror);
    light::clouds(cx, eye, air, &sun);
    let (fade, t) = (cx.fade, cx.t);
    let reflect = [0.0, 40.0, 70.0][light::tier()];
    // (What lies under all else first, layer by layer from the lowest, each the farthest first;
    // then the rest, the farthest first. What the water mirrors comes before all of it: it is
    // seen through the water.)
    let (mut under, mut marks, mut mirrored): (Vec<(f32, f32, Mark)>, Vec<(f32, Mark)>, Vec<(f32, Mark)>) = Default::default();
    for &(at, side, block) in &w.tiles {
        let (low, rise) = rising.at(at);
        let base = add(at, [0.0, -low, 0.0]);
        let (along, up) = ([side, 0.0, 0.0], [0.0, 0.0, side]);
        let Some(corners) = eye.corners([base, add(base, along), add(add(base, along), up), add(base, up)]) else { continue };
        let depth = far(add(base, [side / 2.0, 0.0, side / 2.0]), eye.at);
        // (The ground is darker at a corner where blocks stand about it.)
        let (x, y, z) = (at[0].floor() as i32, at[1].round() as i32, at[2].floor() as i32);
        let dark = if side > 1.0 || depth > 40.0 {
            [1.0; 4]
        } else {
            // (The blocks about it, looked up once each; each corner has four of them.)
            let around: [[bool; 3]; 3] = std::array::from_fn(|b| std::array::from_fn(|a| w.solid.contains(&[x - 1 + a as i32, y, z - 1 + b as i32])));
            let open = |i: usize, k: usize| OPEN[[around[k][i], around[k][i + 1], around[k + 1][i], around[k + 1][i + 1]].iter().filter(|s| **s).count().min(3)];
            [open(0, 0), open(1, 0), open(1, 1), open(0, 1)]
        };
        under.push((at[1], depth, Mark::Face(Side { base, along, up, corners, block, face: 0, normal: [0.0, 1.0, 0.0], alpha: rise * fade, dark, skin: None, mirror: None, sways: false })));
    }
    under.extend(w.blobs.iter().enumerate().map(|(i, (at, _))| (at[1], far(*at, eye.at), Mark::Blob(i))));
    for cube in &w.cubes {
        let (low, rise) = if cube.rises { rising.at(cube.at) } else { (0.0, 1.0) };
        let at = add(cube.at, [0.0, -low, 0.0]);
        let sways = cube.block.pattern == Pattern::Leaves && cube.skin.is_none() && far(at, eye.at) < 50.0;
        let mirrors = water.as_ref().filter(|water| cube.alpha > 0.05 && !cube.under && (cube.skin.is_some() || far(at, eye.at) < reflect) && at[1] + cube.edges[1][1] > water.level);
        for face in 0..6 {
            let (axis, high) = (face / 2, face % 2 == 1);
            // (Whether a block of the grid stands before the face, moved along it and up it.)
            let before = |da: i32, db: i32| {
                cube.cell.is_some_and(|mut c| {
                    let (a, b) = [(2, 1), (0, 2), (0, 1)][axis];
                    c[axis] += if high { 1 } else { -1 };
                    c[a] += da;
                    c[b] += db;
                    w.solid.contains(&c)
                })
            };
            if before(0, 0) || cube.cell.is_none() && cube.covered & (1 << face) != 0 {
                continue;
            }
            let normal = unit(times(cube.edges[axis], if high { 1.0 } else { -1.0 }));
            let base = if high { add(at, cube.edges[axis]) } else { at };
            // (Along the face, and up it: on a side, the box's own up, so its rim is at the top.)
            let (along, up) = match axis {
                0 => (cube.edges[2], cube.edges[1]),
                1 => (cube.edges[0], cube.edges[2]),
                _ => (cube.edges[0], cube.edges[1]),
            };
            let middle = add(base, times(add(along, up), 0.5));
            let kind = match (axis, high) {
                (1, true) => 0,
                (1, false) => 2,
                _ => 1,
            };
            // (The face as the water mirrors it, where the water shows it.)
            if let Some(water) = mirrors {
                let flip = |v: V3| [v[0], -v[1], v[2]];
                let (mb, ma, mu, mn, mm) = (water.mirror(base), flip(along), flip(up), flip(normal), water.mirror(middle));
                if let Some(corners) = eye.corners([mb, add(mb, ma), add(add(mb, ma), mu), add(mb, mu)]).filter(|_| dot(mn, sub(eye.at, mm)) > 0.0 && water.shows(eye.at, mm)) {
                    let skin = cube.skin.map(|k| (k, face, dot(cross(ma, mu), mn) > 0.0));
                    mirrored.push((far(mm, eye.at), Mark::Face(Side { base: mb, along: ma, up: mu, corners, block: cube.block, face: kind, normal: mn, alpha: 0.75 * cube.alpha * rise * fade, dark: [1.0; 4], skin, mirror: Some(water.level), sways: false })));
                }
            }
            if dot(normal, sub(eye.at, middle)) <= 0.0 {
                continue;
            }
            let points = [base, add(base, along), add(add(base, along), up), add(base, up)];
            let Some(corners) = eye.corners(if sways { points.map(|p| sway(p, t)) } else { points }) else { continue };
            // (A corner is darker for each block beside it before the face; two make it darkest.)
            let dark = [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(da, db)| {
                let (a, b) = (before(da, 0), before(0, db));
                OPEN[if a && b { 3 } else { usize::from(a) + usize::from(b) + usize::from(before(da, db)) }]
            });
            // (A face whose way along it runs the other way as the eye sees it from outside shows
            // its picture turned over.)
            let skin = cube.skin.map(|k| (k, face, dot(cross(along, up), normal) > 0.0));
            let mark = Mark::Face(Side { base, along, up, corners, block: cube.block, face: kind, normal, alpha: cube.alpha * rise * fade, dark, skin, mirror: None, sways });
            if cube.under {
                under.push((middle[1] + low, far(middle, eye.at), mark));
            } else {
                marks.push((far(middle, eye.at), mark));
            }
        }
    }
    marks.extend(w.sprites.iter().enumerate().map(|(i, s)| (far(s.at, eye.at), Mark::Sprite(i))));
    marks.extend(w.specks.iter().enumerate().map(|(i, s)| (far(s.at, eye.at), Mark::Speck(i))));
    marks.extend(w.glows.iter().enumerate().map(|(i, g)| (far(g.0, eye.at) + g.1 * 0.5, Mark::Glow(i))));
    if let Some(water) = &water {
        let shown = |p: V3| p[1] > water.level && far(p, eye.at) < reflect.max(30.0) && water.shows(eye.at, water.mirror(p));
        let apart = |p: V3| far(water.mirror(p), eye.at);
        mirrored.extend(w.sprites.iter().enumerate().filter(|(_, s)| shown(s.at)).map(|(i, s)| (apart(s.at), Mark::MirroredSprite(i))));
        mirrored.extend(w.specks.iter().enumerate().filter(|(_, s)| shown(s.at)).map(|(i, s)| (apart(s.at), Mark::MirroredSpeck(i))));
        mirrored.extend(w.glows.iter().enumerate().filter(|(_, g)| shown(g.0)).map(|(i, g)| (apart(g.0) + g.1 * 0.5, Mark::MirroredGlow(i))));
    }
    under.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
    marks.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    mirrored.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let atlas = Atlas::of(&cx.out.ctx);
    let mut atlas = atlas.lock().unwrap_or_else(PoisonError::into_inner);
    cx.out.texture(atlas.handle.id());
    let all = mirrored.iter().map(|(d, m)| (d, m)).chain(under.iter().map(|(_, d, m)| (d, m))).chain(marks.iter().map(|(d, m)| (d, m)));
    for (depth, mark) in all {
        // (The water it is seen in, if it is the water's picture of it.)
        let mirror = water.as_ref().filter(|_| matches!(mark, Mark::MirroredSprite(_) | Mark::MirroredSpeck(_) | Mark::MirroredGlow(_)));
        let seen_at = |p: V3| mirror.map_or(p, |water| water.mirror(p));
        let dim = if mirror.is_some() { 0.6 } else { 1.0 };
        match mark {
            Mark::Face(side) => face(cx, &mut atlas, eye, air, &sun, *depth, side),
            Mark::Sprite(i) | Mark::MirroredSprite(i) => picture(cx, &w.sprites[*i], eye, air, &sun, *depth, rising, mirror),
            Mark::Speck(i) | Mark::MirroredSpeck(i) => {
                let s = &w.specks[*i];
                let (low, rise) = rising.at(s.at);
                let p = add(s.at, [0.0, -low, 0.0]);
                let Some((at, z)) = eye.see(seen_at(p)).filter(|(at, _)| eye.seen.contains(*at)) else { continue };
                let r = (s.size * eye.lens / z / 2.0).max(0.7);
                let c = seen_as(s.colour, (!s.lit).then(|| sun.on(p, unit(sub(eye.at, p)), 1.0, false)), *depth, air);
                // (One that drifts up to the eye would be a great square: it goes before it gets there.)
                let alpha = s.alpha * rise * fade * dim * (1.0 - smooth((r - 12.0) / 12.0));
                if s.lit {
                    cx.out.haze(colour([c[0], c[1], c[2], 0.3 * alpha]), &|x| haze_ring(at, r * (1.5 + 4.0 * x)));
                }
                cx.out.quad([at + vec2(-r, -r), at + vec2(r, -r), at + vec2(r, r), at + vec2(-r, r)], colour([c[0], c[1], c[2], alpha]));
            }
            Mark::Blob(i) => {
                let (at, reach) = w.blobs[*i];
                let (low, rise) = rising.at(at);
                let ring = |x: f32| (0..16).map(|k| eye.see(add(at, [(k as f32 / 16.0 * TAU).cos() * reach * (0.3 + 0.7 * x), -low, (k as f32 / 16.0 * TAU).sin() * reach * (0.3 + 0.7 * x)])).map(|p| p.0)).collect::<Option<Vec<Pos2>>>();
                if let Some(edge) = ring(1.0).filter(|edge| edge.iter().any(|p| eye.seen.contains(*p))) {
                    cx.out.haze(Color32::from_rgba_premultiplied(0, 0, 0, (55.0 * rise * fade * clear(*depth, air)) as u8), &|x| ring(x).unwrap_or_else(|| edge.clone()));
                }
            }
            Mark::Glow(i) | Mark::MirroredGlow(i) => {
                // (A glow comes with what gives it, and fades into the haze as a light does.)
                let (at, reach, c, strong) = w.glows[*i];
                let (low, rise) = rising.at(at);
                if let Some((p, z)) = eye.see(seen_at(add(at, [0.0, -low, 0.0]))) {
                    let r = reach * eye.lens / z;
                    let strong = strong * fade * rise * dim * (1.0 - 0.7 * (1.0 - clear(*depth, air)));
                    cx.out.haze(colour([f32::from(c[0]), f32::from(c[1]), f32::from(c[2]), strong]), &|x| haze_ring(p, r * (0.2 + 0.8 * x)));
                }
            }
        }
    }
    cx.out.texture(TextureId::default());
    light::beams(cx, w, eye, &sun);
    light::glare(cx, eye, &sun);
    if atlas.changed {
        atlas.changed = false;
        let image = atlas.image.clone();
        atlas.handle.set(image, ATLAS);
    }
    light::spent(began.elapsed().as_micros().min(u128::from(u32::MAX)) as u32);
}

/// A face as the eye sees it, lit corner by corner as `sun` has it: block by block in its own
/// pixels where a block of it is large enough on the screen to show them, else in the colour it
/// has on the whole; it fades into the haze as far as it is (one that gives light, less). A part
/// of a body shows its skin, whole. Water and glass let what lies behind them show through.
fn face(cx: &mut Cx, atlas: &mut Atlas, eye: &Eye, air: &Air, sun: &Sun, depth: f32, s: &Side) {
    let (uv, whole) = match s.skin {
        Some((k, side, _)) => (atlas.skin(k.who, k.faces[side]), [0.0; 3]),
        None => atlas.tile(&s.block, s.face),
    };
    let (lit, pattern) = (s.block.lit, s.block.pattern);
    let haze = (1.0 - clear(depth, air)) * if lit { 0.3 } else { 1.0 };
    let own = s.skin.map_or(1.0, |k| k.0.light);
    // (A face in the water is lit as the one it mirrors.)
    let real = |p: V3| s.mirror.map_or(p, |y| [p[0], 2.0 * y - p[1], p[2]]);
    let normal = if s.mirror.is_some() { [s.normal[0], -s.normal[1], s.normal[2]] } else { s.normal };
    let facing = (!lit).then(|| sun.facing(normal, pattern == Pattern::Leaves));
    let light = |p: V3, open: f32| facing.as_ref().map_or([1.0; 3], |f| f.at(real(p), open).map(|v| seen(v * own)));
    let glints = matches!(pattern, Pattern::Water | Pattern::Glass | Pattern::Metal | Pattern::Crystal) || sun.caustics.is_some();
    // (How much of what lies behind them water and glass hide: water less the flatter the eye
    // looks across it, where it mirrors the world.)
    let hides = |p: V3| match pattern {
        Pattern::Water if sun.mirror && s.mirror.is_none() => 0.9 - 0.55 * (1.0 - dot(unit(sub(eye.at, p)), normal).abs()).powi(3),
        Pattern::Glass => 0.5,
        _ => 1.0,
    };
    let (a, c) = (s.alpha.clamp(0.0, 1.0), s.corners);
    let points = [s.base, add(s.base, s.along), add(add(s.base, s.along), s.up), add(s.base, s.up)];
    let (na, nu) = (dot(s.along, s.along).sqrt().round().max(1.0) as usize, dot(s.up, s.up).sqrt().round().max(1.0) as usize);
    let span = (c[2] - c[0]).length().max((c[3] - c[1]).length());
    // (A face a few pixels across is lit once, at its middle: its corners would not differ to the
    // eye. A smaller computer takes the light of larger faces so too.)
    let once = (span < [24.0, 12.0, 6.0][light::tier()]).then(|| light(times(add(points[0], points[2]), 0.5), s.dark.iter().sum::<f32>() / 4.0));
    let light = |p: V3, open: f32| once.unwrap_or_else(|| light(p, open));
    if s.skin.is_none() && (s.block.plain() || span < 10.0 * na.max(nu) as f32) {
        let colours = std::array::from_fn(|k| {
            let l = light(points[k], s.dark[k]);
            colour(std::array::from_fn(|i| if i < 3 { mix(whole[i] * l[i], f32::from(air.haze[i]), haze) } else { a * hides(points[k]) }))
        });
        cx.out.tile(c, [WHITE_UV; 4], colours);
        if glints {
            gleam(cx, atlas, sun, s, points, c, a * (1.0 - haze), false);
        }
        return;
    }
    let tint = |l: [f32; 3], p: V3| colour(std::array::from_fn(|i| if i < 3 { 255.0 * l[i] * (1.0 - haze) } else { a * hides(p) }));
    let pixels = match s.skin {
        Some((_, _, true)) => [uv.right_bottom(), uv.left_bottom(), uv.left_top(), uv.right_top()],
        _ => [uv.left_bottom(), uv.right_bottom(), uv.right_top(), uv.left_top()],
    };
    if na * nu == 1 || s.skin.is_some() {
        cx.out.tile(c, pixels, std::array::from_fn(|k| tint(light(points[k], s.dark[k]), points[k])));
        if glints {
            gleam(cx, atlas, sun, s, points, c, a * (1.0 - haze), na * nu == 1);
        }
    } else {
        // (Block by block, each corner seen where it is, so that a long face keeps its perspective,
        // and lit where it is, so that shadows fall across it: on a large face every `k`th corner
        // each way, those between taking the light of the four about them, a shadow's edge soft
        // across `k` blocks.)
        let at = |i: usize, j: usize| add(s.base, add(times(s.along, i as f32 / na as f32), times(s.up, j as f32 / nu as f32)));
        let open = |i: usize, j: usize| {
            let (x, y) = (i as f32 / na as f32, j as f32 / nu as f32);
            mix(mix(s.dark[0], s.dark[1], x), mix(s.dark[3], s.dark[2], x), y)
        };
        let corners: Vec<(usize, usize)> = (0..=nu).flat_map(|j| (0..=na).map(move |i| (i, j))).collect();
        let grid: Vec<Option<Pos2>> = corners.iter().map(|&(i, j)| eye.see(if s.sways { sway(at(i, j), sun.t) } else { at(i, j) }).map(|p| p.0)).collect();
        let k = if na * nu < 16 { 1 } else { [4, 2, 2][light::tier()] };
        let (la, lu) = (na.div_ceil(k), nu.div_ceil(k));
        let lit: Vec<[f32; 3]> = (0..=lu).flat_map(|j| (0..=la).map(move |i| ((i * k).min(na), (j * k).min(nu)))).map(|(i, j)| light(at(i, j), open(i, j))).collect();
        // (Where a corner stands between the lit ones about it, and how far along.)
        let between = |i: usize, n: usize, ln: usize| {
            let l = (i / k).min(ln - 1);
            let (a, b) = ((l * k).min(n), ((l + 1) * k).min(n));
            (l, (i - a) as f32 / (b - a) as f32)
        };
        let paints: Vec<Color32> = corners
            .iter()
            .map(|&(i, j)| {
                let ((x, fx), (y, fy)) = (between(i, na, la), between(j, nu, lu));
                let l = |di: usize, dj: usize| lit[(y + dj) * (la + 1) + x + di];
                tint(std::array::from_fn(|c| mix(mix(l(0, 0)[c], l(1, 0)[c], fx), mix(l(0, 1)[c], l(1, 1)[c], fx), fy)), at(i, j))
            })
            .collect();
        for j in 0..nu {
            for i in 0..na {
                let k = |di: usize, dj: usize| (j + dj) * (na + 1) + i + di;
                if let (Some(p0), Some(p1), Some(p2), Some(p3)) = (grid[k(0, 0)], grid[k(1, 0)], grid[k(1, 1)], grid[k(0, 1)]) {
                    cx.out.tile([p0, p1, p2, p3], pixels, [paints[k(0, 0)], paints[k(1, 0)], paints[k(1, 1)], paints[k(0, 1)]]);
                    if glints {
                        gleam(cx, atlas, sun, s, [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)], [p0, p1, p2, p3], a * (1.0 - haze), true);
                    }
                }
            }
        }
    }
    if haze * a > 0.004 && !s.skin.is_some_and(|k| k.0.outer) {
        // (The haze laid over it, added: it was drawn with as much less of its own light; toward
        // the sun the haze takes its light. Not over clothes, which are mostly holes.)
        let toward = if sun.day { 0.45 * dot(unit(sub(points[0], eye.at)), sun.to).max(0.0).powi(8) } else { 0.0 };
        let fog: [u8; 3] = std::array::from_fn(|k| (mix(f32::from(air.haze[k]), 255.0 * sun.colour[k], toward) * haze * a * hides(points[0])) as u8);
        cx.out.quad(c, Color32::from_rgba_premultiplied(fog[0], fog[1], fog[2], 0));
    }
}

/// The light off a piece of a face (its corners `p` in the world and `c` on the screen), added
/// over it as strongly as `strong`: the sun (the moon by night) glinting off water, glass, metal
/// and crystal, and under water, on a block's top (`one` for a piece one block wide), the light
/// dancing on it.
fn gleam(cx: &mut Cx, atlas: &mut Atlas, sun: &Sun, s: &Side, p: [V3; 4], c: [Pos2; 4], strong: f32, one: bool) {
    if s.mirror.is_some() || strong < 0.01 {
        return;
    }
    let (sharp, shine) = match s.block.pattern {
        Pattern::Water => (90, 1.5),
        Pattern::Glass => (40, 1.1),
        Pattern::Metal => (16, 0.75),
        Pattern::Crystal => (24, 0.5),
        _ => (0, 0.0),
    };
    if shine > 0.0 {
        let light = if sun.day { sun.colour.map(|v| v * 255.0) } else { [196.0, 214.0, 255.0] };
        // (Water ripples: the way it faces stirs from block to block and moment to moment.)
        let n = |q: V3| if s.block.pattern == Pattern::Water { unit([0.09 * (sun.t * 1.7 + q[0] * 1.3 + q[2] * 0.7).sin(), 1.0, 0.09 * (sun.t * 1.3 + q[2] * 1.5 - q[0] * 0.6).cos()]) } else { s.normal };
        let g = p.map(|q| shine * strong * sun.glint(q, n(q), sharp));
        if g.iter().any(|v| *v > 0.01) {
            cx.out.tile(c, [WHITE_UV; 4], g.map(|g| Color32::from_rgba_premultiplied((light[0] * g).min(255.0) as u8, (light[1] * g).min(255.0) as u8, (light[2] * g).min(255.0) as u8, 0)));
        }
    }
    if let Some(level) = sun.caustics.filter(|level| one && s.normal[1] > 0.9 && p.iter().all(|q| q[1] < *level)) {
        let (uv, _) = atlas.tile(&CAUSTICS[(sun.t * 8.0).rem_euclid(8.0) as usize % 8], 0);
        let k = strong * 0.5 * (1.0 - smooth((level - p[0][1]) / 30.0));
        let glow = Color32::from_rgba_premultiplied((170.0 * k) as u8, (226.0 * k) as u8, (255.0 * k) as u8, 0);
        cx.out.tile(c, [uv.left_bottom(), uv.right_bottom(), uv.right_top(), uv.left_top()], [glow; 4]);
    }
}

/// The pictures of the blocks' faces, sixteen pixels a side, made as each is first drawn. Each
/// stands in a cell with its edge pixels once more round it, so that smoothing a small face never
/// takes its neighbour's; the first cell is white, where egui's own white pixel is, so that all
/// else is drawn with the atlas as before. The skins of the film's bodies stand along its foot,
/// below the last row of cells there ever is.
struct Atlas {
    image: ColorImage,
    tiles: HashMap<u64, (Rect, [f32; 3]), Fast>,
    handle: TextureHandle,
    changed: bool,
}

const TILE: usize = 16;
const CELL: usize = TILE + 2;
const CELLS: usize = 24;
const ATLAS: TextureOptions = TextureOptions { magnification: TextureFilter::Nearest, minification: TextureFilter::Linear, wrap_mode: TextureWrapMode::ClampToEdge, mipmap_mode: None };
/// The rows of cells blocks may take; the skins stand below them.
const ROWS_OF_CELLS: usize = 20;
/// Where the first skin's top left pixel stands, and how far apart the skins are (pixels).
const SKINS: [usize; 3] = [1, CELL * CELLS - 65, 66];

impl Atlas {
    /// The atlas `ctx` draws with.
    fn of(ctx: &Context) -> Arc<Mutex<Atlas>> {
        let id = Id::new("party world blocks");
        if let Some(atlas) = ctx.data(|d| d.get_temp::<Arc<Mutex<Atlas>>>(id)) {
            return atlas;
        }
        let side = CELL * CELLS;
        let mut image = ColorImage::new([side; 2], Color32::TRANSPARENT);
        for y in 0..CELL {
            image.pixels[y * side..y * side + CELL].fill(Color32::WHITE);
        }
        for (k, skin) in fairy::skins().iter().enumerate() {
            for (y, row) in skin.chunks(64).enumerate() {
                let at = (SKINS[1] + y) * side + SKINS[0] + k * SKINS[2];
                image.pixels[at..at + 64].copy_from_slice(row);
            }
        }
        let handle = ctx.load_texture("party world blocks", image.clone(), ATLAS);
        let atlas = Arc::new(Mutex::new(Atlas { image, tiles: HashMap::default(), handle, changed: false }));
        ctx.data_mut(|d| d.insert_temp(id, atlas.clone()));
        atlas
    }

    /// Where the picture of the top (`face` 0), a side (1) or the bottom (2) of `block` stands in
    /// the atlas, and its colour on the whole (0-255).
    fn tile(&mut self, block: &Block, face: usize) -> (Rect, [f32; 3]) {
        let mut h = Quick::default();
        (block.top, block.side, block.low, block.rim, block.grain.to_bits(), block.pattern, face).hash(&mut h);
        let key = h.finish();
        if let Some(tile) = self.tiles.get(&key) {
            return *tile;
        }
        // (The blocks there are fill a fourth of it; were its rows ever full, it would begin again.)
        if self.tiles.len() + 1 >= CELLS * ROWS_OF_CELLS {
            self.tiles.clear();
        }
        let (k, side) = (self.tiles.len() + 1, CELL * CELLS);
        let (x0, y0) = (k % CELLS * CELL, k / CELLS * CELL);
        let mut sum = [0.0; 3];
        for y in 0..CELL {
            for x in 0..CELL {
                let c = texel(block, face, x.clamp(1, TILE) - 1, y.clamp(1, TILE) - 1).map(|v| v.clamp(0.0, 255.0));
                if (1..=TILE).contains(&x) && (1..=TILE).contains(&y) {
                    sum = std::array::from_fn(|i| sum[i] + c[i]);
                }
                self.image.pixels[(y0 + y) * side + x0 + x] = Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8);
            }
        }
        let uv = Rect::from_min_size(pos2((x0 + 1) as f32 / side as f32, (y0 + 1) as f32 / side as f32), Vec2::splat(TILE as f32 / side as f32));
        let tile = (uv, sum.map(|v| v / (TILE * TILE) as f32));
        self.tiles.insert(key, tile);
        self.changed = true;
        tile
    }

    /// Where the part `[x, y, wide, high]` (pixels) of skin `who` stands in the atlas, a breath
    /// within its edges so that no neighbour's pixel shows along them.
    fn skin(&self, who: usize, [x, y, wide, high]: [u8; 4]) -> Rect {
        let side = (CELL * CELLS) as f32;
        let (x0, y0) = ((SKINS[0] + who * SKINS[2]) as f32 + f32::from(x), SKINS[1] as f32 + f32::from(y));
        Rect::from_min_max(pos2((x0 + 0.02) / side, (y0 + 0.02) / side), pos2((x0 + f32::from(wide) - 0.02) / side, (y0 + f32::from(high) - 0.02) / side))
    }
}

/// The colour (0-255) of the pixel `x`, `y` (from the top left) of the top (`face` 0), a side (1)
/// or the bottom (2) of a block: a speckle of single pixels and of pairs, and what its pattern
/// makes of it.
fn texel(b: &Block, face: usize, x: usize, y: usize) -> [f32; 3] {
    let (xi, yi) = (x as i32, y as i32 + 16 * face as i32);
    let one = rnd(hash(xi, yi), 91) - 0.5;
    let lump = rnd(hash(xi / 2 + 40, yi / 2), 92) - 0.5;
    let mut c = [b.top, b.side, b.low][face];
    let mut v = 1.0 + b.grain * (1.3 * one + 0.7 * lump);
    match b.pattern {
        Pattern::Fine => {}
        Pattern::Stone => {
            if lump < -0.36 || rnd(hash(xi, yi), 93) < 0.08 {
                v *= 0.8;
            } else if lump > 0.42 {
                v *= 1.08;
            }
        }
        Pattern::Planks => {
            let board = yi / 4;
            v = 1.0 + b.grain * (1.4 * (rnd(hash(xi / 4 + 7 * board, yi), 94) - 0.5) + 0.4 * one);
            if y % 4 == 3 || xi == (board * 7 + 3) % 16 {
                v *= 0.72;
            }
        }
        // (The ends of a log: its bark round rings of wood.)
        Pattern::Log | Pattern::Birch if face != 1 => {
            let ring = (x as f32 - 7.5).abs().max((y as f32 - 7.5).abs());
            if ring > 6.0 {
                c = b.side;
            } else if ring as usize % 3 == 1 {
                v *= 0.86;
            }
        }
        Pattern::Log => v = 1.0 + b.grain * (1.5 * (rnd(hash(xi, 5), 95) - 0.5) + 0.5 * one),
        Pattern::Birch => {
            if rnd(hash(xi / 3, yi), 96) < 0.13 {
                v *= 0.28;
            }
        }
        Pattern::Leaves => {
            if rnd(hash(xi, yi), 97) < 0.17 {
                v *= 0.6;
            } else if rnd(hash(xi, yi), 98) > 0.88 {
                v *= 1.16;
            }
        }
        Pattern::Water => {
            if (y + x / 4 * 2) % 6 == 0 {
                v *= 1.2;
            }
        }
        Pattern::Cut => {
            if x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1 {
                v *= 0.78;
            }
        }
        // (A pale frame, and streaks of light across the pane.)
        Pattern::Glass => {
            let streak = matches!(x + y, 9 | 10 | 14) && (3..13).contains(&x);
            v = if x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1 { 1.2 } else if streak { 1.14 } else { 0.94 + 0.04 * one };
        }
        // (Brushed along, its bevel bright at the upper left and dark at the lower right.)
        Pattern::Metal => {
            v = 1.0 + b.grain * 1.6 * (rnd(hash(yi, 7), 94) - 0.5) + 0.03 * one;
            if x == 0 || y == 0 {
                v *= 1.16;
            } else if x == TILE - 1 || y == TILE - 1 {
                v *= 0.72;
            }
        }
        // (Facets slanting each way, a bright edge on each.)
        Pattern::Crystal => {
            let (p, q) = ((x + y) % 8, (x + TILE - y) % 8);
            v = if p == 0 || q == 0 { 1.22 } else { 0.84 + 0.05 * p.min(q) as f32 + 0.04 * one };
        }
        // (Fibres, faint ruled lines, and a deckled edge a shade darker.)
        Pattern::Paper => {
            v = 1.0 + 0.03 * one + 0.02 * lump;
            if y % 4 == 2 && (2..14).contains(&x) {
                v *= 0.93;
            }
            if x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1 || (x == 1 || x == TILE - 2) && rnd(hash(xi, yi), 95) < 0.4 {
                v *= 0.84;
            }
        }
        // (Bricks half a block long and a quarter high, every other row moved along, in darker
        // mortar, a few of them cracked.)
        Pattern::Bricks => {
            let (row, along) = (y / 4, x + 4 * (y / 4 % 2));
            if y % 4 == 3 || along % 8 == 7 {
                v = 0.64;
            } else {
                v = 1.0 + b.grain * (0.9 * (rnd(hash(along as i32 / 8 + 11 * row as i32, yi / 4), 96) - 0.5) + 0.6 * one);
                if rnd(hash(xi, yi), 97) < 0.03 {
                    v *= 0.72;
                }
            }
        }
        // (A dark crust broken by glowing veins.)
        Pattern::Ember => v = if lump.abs() < 0.07 || one.abs() < 0.05 && lump < 0.15 { 1.3 } else { 0.5 + 0.35 * (0.5 + lump) },
        // (Petals curling over one another, a darker crimson between them.)
        Pattern::Petals => {
            let (dx, dy) = (x as f32 - 7.5, y as f32 - 7.5);
            let ring = ((dx * dx + dy * dy).sqrt() + 1.6 * (dy.atan2(dx) * 2.0).sin()).max(0.0) as usize % 4;
            v = if ring == 0 { 0.7 } else { 1.0 + 0.08 * one };
        }
        Pattern::Caustic => return c.map(|k| f32::from(k) * light::caustic(b.grain as usize, x, y)),
    }
    // (Grass hangs over the top of the sides, raggedly.)
    if let (Some(rim), 1) = (b.rim, face) {
        if y < 2 + usize::from(rnd(x, 99) < 0.6) + usize::from(rnd(x, 100) < 0.25) {
            c = rim;
        }
    }
    c.map(|k| f32::from(k) * v)
}

/// A picture of pixels as `eye` sees it, lit where it stands, its top stirred by the wind more than
/// its foot; or as the `water` mirrors it.
#[allow(clippy::too_many_arguments)]
fn picture(cx: &mut Cx, s: &Sprite, eye: &Eye, air: &Air, sun: &Sun, depth: f32, rising: &Rising, water: Option<&Water>) {
    let (low, rise) = rising.at(s.at);
    let (h, w) = (s.rows.len(), s.rows.iter().map(|r| r.len()).max().unwrap_or(0));
    let at = add(s.at, [0.0, -low, 0.0]);
    let seen_at = |p: V3| water.map_or(p, |water| water.mirror(p));
    // (Too small to be seen, or off the screen: nothing.)
    let Some((middle, z)) = eye.see(seen_at(at)) else { return };
    let r = h.max(w) as f32 * dot(s.across, s.across).sqrt() * eye.lens / z;
    if r < 3.0 || !eye.seen.expand(r).contains(middle) {
        return;
    }
    let corner = add(add(at, times(s.across, -(w as f32) / 2.0)), times(s.up, h as f32 / 2.0));
    let wind = times(sub(sway(at, sun.t), at), 2.5);
    let points: Vec<Option<Pos2>> = (0..=h)
        .flat_map(|j| (0..=w).map(move |i| (i, j)))
        .map(|(i, j)| {
            let p = add(add(corner, times(s.across, i as f32)), times(s.up, -(j as f32)));
            eye.see(seen_at(add(p, times(wind, 1.0 - j as f32 / h as f32)))).map(|p| p.0)
        })
        .collect();
    let point = |i: usize, j: usize| points[j * (w + 1) + i];
    let l = (!s.lit).then(|| sun.on(at, unit(add([0.0, 1.0, 0.0], times(unit(sub(eye.at, at)), 0.6))), 1.0, false));
    let fade = cx.fade * rise * if water.is_some() { 0.6 } else { 1.0 };
    // (Each of its colours as it is seen there, once.)
    let paints: Vec<(u8, Color32)> = s
        .colours
        .iter()
        .map(|&(sign, [r, g, b, a])| {
            let c = seen_as([r, g, b], l, depth, air);
            (sign, colour([c[0], c[1], c[2], f32::from(a) / 255.0 * fade]))
        })
        .collect();
    for (j, row) in s.rows.iter().enumerate() {
        for (i, sign) in row.bytes().enumerate() {
            let (Some(&(_, paint)), Some(p0), Some(p1), Some(p2), Some(p3)) = (paints.iter().find(|(k, _)| *k == sign), point(i, j), point(i + 1, j), point(i + 1, j + 1), point(i, j + 1)) else { continue };
            cx.out.quad([p0, p1, p2, p3], paint);
        }
    }
}

// ---------------------------------------------------------------------------------- words ----

/// How many blocks high a capital letter stands.
const ROWS: f32 = 7.0;

/// A word cut into blocks: where each stands (across from its middle, up from its foot line), how
/// many blocks wide it is, and what it is built of where it means a stuff of its own.
struct Cut {
    cells: Vec<[i32; 2]>,
    wide: f32,
    stuff: Option<Block>,
}

/// Words built of what they mean (English and German): fire of embers, glass and windows of glass,
/// ice and snow of pale glass, water of clear blue glass, stone of cut stone with moss on it,
/// silver and steel of brushed metal, gold of gold, paper and books of paper, roses of petals,
/// love of rose crystal, magic and dreams of crystal, the moon and the stars of starlight, woods
/// of planks and leaves of leaves.
const STUFFS: &[(&[&str], Block)] = &[
    (&["fire", "fires", "flame", "flames", "burn", "burning", "burned", "burnt", "blaze", "ember", "embers", "spark", "sparks", "lighter", "feuer", "flamme", "flammen", "glut", "funken", "brennen"], EMBERS),
    (&["glass", "glasses", "window", "windows", "mirror", "mirrors", "glas", "fenster", "spiegel"], GLASS),
    (&["ice", "icy", "frozen", "snow", "frost", "winter", "eis", "schnee"], ICE),
    (&["water", "river", "rivers", "sea", "ocean", "rain", "lake", "wave", "waves", "tears", "stream", "wasser", "fluss", "meer", "regen", "welle", "tränen"], CLEAR_WATER),
    (&["stone", "stones", "rock", "rocks", "wall", "walls", "castle", "tower", "stairs", "mountain", "stein", "steine", "fels", "mauer", "burg", "turm", "treppe", "berg"], CUT_STONE),
    (&["silver", "steel", "iron", "metal", "chrome", "chain", "chains", "sword", "silber", "stahl", "eisen", "kette"], SILVER),
    (&["gold", "golden", "crown", "treasure", "coin", "krone", "schatz"], GILDED),
    (&["paper", "page", "pages", "book", "books", "letter", "letters", "story", "note", "notes", "scroll", "papier", "seite", "seiten", "buch", "brief", "geschichte"], PAPER),
    (&["rose", "roses", "flower", "flowers", "bloom", "blossom", "petal", "petals", "rosen", "blume", "blumen", "blüte"], ROSES),
    (&["love", "loved", "heart", "hearts", "kiss", "darling", "liebe", "herz", "kuss"], LOVE),
    (&["fairy", "fairies", "magic", "magical", "spell", "dream", "dreams", "wonder", "extraordinary", "enchanted", "wish", "fee", "zauber", "magie", "traum", "wunder"], MAGIC),
    (&["moon", "star", "stars", "starlight", "night", "mond", "stern", "sterne", "nacht"], STARLIGHT),
    (&["wood", "tree", "trees", "forest", "oak", "branch", "holz", "baum", "wald"], PLANK),
    (&["leaf", "leaves", "grass", "green", "vine", "blatt", "blätter", "gras"], LEAF),
];
const EMBERS: Block = Block { top: [255, 176, 64], side: [240, 112, 34], low: [190, 60, 24], rim: None, grain: 0.2, pattern: Pattern::Ember, lit: true };
const GLASS: Block = Block { top: [214, 240, 250], side: [190, 228, 244], low: [170, 210, 232], rim: None, grain: 0.04, pattern: Pattern::Glass, lit: false };
const ICE: Block = Block { top: [240, 250, 255], side: [200, 228, 250], low: [172, 206, 240], rim: None, grain: 0.04, pattern: Pattern::Glass, lit: false };
const CLEAR_WATER: Block = Block { top: [150, 210, 250], side: [96, 170, 236], low: [70, 132, 210], rim: None, grain: 0.05, pattern: Pattern::Glass, lit: false };
const CUT_STONE: Block = Block { top: [128, 150, 104], side: [136, 136, 140], low: [104, 104, 108], rim: Some([96, 146, 72]), grain: 0.16, pattern: Pattern::Bricks, lit: false };
const SILVER: Block = Block { top: [236, 238, 244], side: [196, 200, 212], low: [150, 154, 168], rim: None, grain: 0.1, pattern: Pattern::Metal, lit: false };
const GILDED: Block = Block { top: [255, 222, 110], side: [232, 172, 56], low: [176, 120, 40], rim: None, grain: 0.1, pattern: Pattern::Metal, lit: false };
const PAPER: Block = Block { top: [248, 240, 220], side: [236, 224, 196], low: [206, 192, 164], rim: None, grain: 0.04, pattern: Pattern::Paper, lit: false };
const ROSES: Block = Block { top: [226, 40, 70], side: [196, 26, 56], low: [140, 16, 40], rim: None, grain: 0.1, pattern: Pattern::Petals, lit: false };
const LOVE: Block = Block { top: [255, 170, 204], side: [250, 122, 170], low: [214, 84, 140], rim: None, grain: 0.06, pattern: Pattern::Crystal, lit: true };
const MAGIC: Block = Block { top: [240, 214, 255], side: [206, 164, 252], low: [160, 120, 236], rim: None, grain: 0.06, pattern: Pattern::Crystal, lit: true };
const STARLIGHT: Block = Block { top: [248, 250, 255], side: [214, 226, 255], low: [180, 196, 240], rim: None, grain: 0.04, pattern: Pattern::Crystal, lit: true };

/// What `word` is built of by what it means, if it means a stuff of its own.
fn stuff(word: &str) -> Option<Block> {
    let word: String = word.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect();
    STUFFS.iter().find(|(words, _)| words.contains(&word.as_str())).map(|(_, block)| *block)
}

thread_local! {
    static CUTS: RefCell<HashMap<String, Rc<Cut>>> = RefCell::default();
}

/// `word` cut into blocks: in letters of blocks where it has them all, else from the party's
/// heaviest letters.
fn cut(word: &str) -> Rc<Cut> {
    CUTS.with_borrow_mut(|cuts| {
        if let Some(cut) = cuts.get(word) {
            return cut.clone();
        }
        let (cells, wide) = blocky(word).unwrap_or_else(|| traced(word));
        let cut = Rc::new(Cut { cells: cells.into_iter().map(|[x, y]| [x - wide / 2, y]).collect(), wide: wide as f32, stuff: stuff(word) });
        if cuts.len() > 500 {
            cuts.clear();
        }
        cuts.insert(word.to_string(), cut.clone());
        cut
    })
}

/// `word` in letters of blocks (across from its left, up from its foot line), and how wide it is: a
/// small letter as it is where the blocks have one, else in capitals; None if a letter has neither.
fn blocky(word: &str) -> Option<(Vec<[i32; 2]>, i32)> {
    let glyph = |c: char| GLYPHS.iter().find(|(k, _, _)| *k == c);
    let (mut cells, mut x) = (Vec::new(), 0);
    for c in word.chars() {
        let letters: Vec<_> = match glyph(c) {
            Some(letter) => vec![letter],
            None => c.to_uppercase().map(glyph).collect::<Option<_>>()?,
        };
        for (_, top, lines) in letters {
            for (j, line) in lines.iter().enumerate() {
                cells.extend(line.bytes().enumerate().filter(|(_, b)| *b == b'#').map(|(i, _)| [x + i as i32, top - j as i32]));
            }
            x += lines.iter().map(|l| l.len()).max().unwrap_or(0) as i32 + 1;
        }
    }
    Some((cells, (x - 1).max(1)))
}

/// `word` traced from the party's heaviest letters, as `blocky` gives it.
fn traced(word: &str) -> (Vec<[i32; 2]>, i32) {
    let set = text(Face::Heavy, word);
    let [above, below] = text(Face::Heavy, "H").reach();
    let cap = above + below;
    let step = cap / ROWS;
    let [over, under] = set.reach();
    let (top, bottom) = (((over + cap / 2.0) / step).ceil() as i32, ((under - cap / 2.0) / step).ceil().max(0.0) as i32);
    let columns = (set.width / step).ceil() as i32 + 1;
    let mut cells = Vec::new();
    for i in 0..columns {
        for row in -bottom..top {
            let p = vec2((i as f32 + 0.5 - columns as f32 / 2.0) * step, cap / 2.0 - (row as f32 + 0.5) * step);
            if set.letters.iter().any(|(shape, at)| shape.holds(p - *at)) {
                cells.push([i, row]);
            }
        }
    }
    (cells, columns)
}

/// Letters of blocks, five by seven (a few narrower), of my own drawing: each letter, the row of its
/// first line (its foot line's is 0; small letters stand five high, their tails two below it), and
/// its lines from the top.
const GLYPHS: &[(char, i32, &[&str])] = &[
    ('a', 4, &[".###.", "....#", ".####", "#...#", ".####"]),
    ('b', 6, &["#....", "#....", "####.", "#...#", "#...#", "#...#", "####."]),
    ('c', 4, &[".###.", "#...#", "#....", "#...#", ".###."]),
    ('d', 6, &["....#", "....#", ".####", "#...#", "#...#", "#...#", ".####"]),
    ('e', 4, &[".###.", "#...#", "#####", "#....", ".####"]),
    ('f', 6, &["..##", ".#..", "####", ".#..", ".#..", ".#..", ".#.."]),
    ('g', 4, &[".####", "#...#", "#...#", "#...#", ".####", "....#", "####."]),
    ('h', 6, &["#....", "#....", "####.", "#...#", "#...#", "#...#", "#...#"]),
    ('i', 6, &["#", ".", "#", "#", "#", "#", "#"]),
    ('j', 6, &["...#", "....", "...#", "...#", "...#", "...#", "...#", "#..#", ".##."]),
    ('k', 6, &["#...", "#...", "#..#", "#.#.", "##..", "#.#.", "#..#"]),
    ('l', 6, &["#.", "#.", "#.", "#.", "#.", "#.", ".#"]),
    ('m', 4, &["##.#.", "#.#.#", "#.#.#", "#...#", "#...#"]),
    ('n', 4, &["####.", "#...#", "#...#", "#...#", "#...#"]),
    ('o', 4, &[".###.", "#...#", "#...#", "#...#", ".###."]),
    ('p', 4, &["####.", "#...#", "#...#", "#...#", "####.", "#....", "#...."]),
    ('q', 4, &[".####", "#...#", "#...#", "#...#", ".####", "....#", "....#"]),
    ('r', 4, &["#.##.", "##..#", "#....", "#....", "#...."]),
    ('s', 4, &[".####", "#....", ".###.", "....#", "####."]),
    ('t', 5, &[".#..", "####", ".#..", ".#..", ".#..", "..##"]),
    ('u', 4, &["#...#", "#...#", "#...#", "#...#", ".####"]),
    ('v', 4, &["#...#", "#...#", "#...#", ".#.#.", "..#.."]),
    ('w', 4, &["#...#", "#...#", "#.#.#", "#.#.#", ".#.#."]),
    ('x', 4, &["#...#", ".#.#.", "..#..", ".#.#.", "#...#"]),
    ('y', 4, &["#...#", "#...#", "#...#", "#...#", ".####", "....#", "####."]),
    ('z', 4, &["#####", "...#.", "..#..", ".#...", "#####"]),
    ('ä', 6, &[".#.#.", ".....", ".###.", "....#", ".####", "#...#", ".####"]),
    ('ö', 6, &[".#.#.", ".....", ".###.", "#...#", "#...#", "#...#", ".###."]),
    ('ü', 6, &[".#.#.", ".....", "#...#", "#...#", "#...#", "#...#", ".####"]),
    ('é', 6, &["...#.", "..#..", ".###.", "#...#", "#####", "#....", ".####"]),
    ('ß', 6, &[".##..", "#..#.", "#..#.", "#.##.", "#...#", "#...#", "#.##."]),
    ('A', 6, &[".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"]),
    ('B', 6, &["####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."]),
    ('C', 6, &[".###.", "#...#", "#....", "#....", "#....", "#...#", ".###."]),
    ('D', 6, &["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."]),
    ('E', 6, &["#####", "#....", "#....", "####.", "#....", "#....", "#####"]),
    ('F', 6, &["#####", "#....", "#....", "####.", "#....", "#....", "#...."]),
    ('G', 6, &[".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".####"]),
    ('H', 6, &["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"]),
    ('I', 6, &["###", ".#.", ".#.", ".#.", ".#.", ".#.", "###"]),
    ('J', 6, &["..###", "...#.", "...#.", "...#.", "...#.", "#..#.", ".##.."]),
    ('K', 6, &["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"]),
    ('L', 6, &["#....", "#....", "#....", "#....", "#....", "#....", "#####"]),
    ('M', 6, &["#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#"]),
    ('N', 6, &["#...#", "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#"]),
    ('O', 6, &[".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."]),
    ('P', 6, &["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."]),
    ('Q', 6, &[".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"]),
    ('R', 6, &["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"]),
    ('S', 6, &[".####", "#....", "#....", ".###.", "....#", "....#", "####."]),
    ('T', 6, &["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."]),
    ('U', 6, &["#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."]),
    ('V', 6, &["#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."]),
    ('W', 6, &["#...#", "#...#", "#...#", "#.#.#", "#.#.#", "#.#.#", ".#.#."]),
    ('X', 6, &["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"]),
    ('Y', 6, &["#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."]),
    ('Z', 6, &["#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"]),
    ('Ä', 8, &[".#.#.", ".....", ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"]),
    ('Ö', 8, &[".#.#.", ".....", ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."]),
    ('Ü', 8, &[".#.#.", ".....", "#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."]),
    ('É', 8, &["...#.", "..#..", "#####", "#....", "#....", "####.", "#....", "#....", "#####"]),
    ('0', 6, &[".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###."]),
    ('1', 6, &[".#.", "##.", ".#.", ".#.", ".#.", ".#.", "###"]),
    ('2', 6, &[".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####"]),
    ('3', 6, &["####.", "....#", "....#", ".###.", "....#", "....#", "####."]),
    ('4', 6, &["...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#."]),
    ('5', 6, &["#####", "#....", "####.", "....#", "....#", "#...#", ".###."]),
    ('6', 6, &[".###.", "#....", "#....", "####.", "#...#", "#...#", ".###."]),
    ('7', 6, &["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."]),
    ('8', 6, &[".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."]),
    ('9', 6, &[".###.", "#...#", "#...#", ".####", "....#", "....#", ".###."]),
    ('\'', 6, &["#", "#"]),
    ('\u{2019}', 6, &["#", "#"]),
    ('"', 6, &["#.#", "#.#"]),
    ('.', 0, &["#"]),
    (',', 0, &[".#", "#."]),
    ('!', 6, &["#", "#", "#", "#", "#", ".", "#"]),
    ('?', 6, &[".###.", "#...#", "....#", "...#.", "..#..", ".....", "..#.."]),
    ('-', 3, &["###"]),
    (':', 4, &["#", ".", ".", "#"]),
    ('(', 6, &[".#", "#.", "#.", "#.", "#.", "#.", ".#"]),
    (')', 6, &["#.", ".#", ".#", ".#", ".#", ".#", "#."]),
    ('&', 6, &[".##..", "#..#.", ".##..", ".#...", "#.#.#", "#..#.", ".##.#"]),
];

/// A word of a place: its blocks, when it is sung, where it stands (the middle of its foot line),
/// and what it is built of.
struct Said {
    cut: Rc<Cut>,
    from: f32,
    foot: V3,
    block: Block,
}

impl Said {
    fn middle(&self) -> V3 {
        add(self.foot, [0.0, ROWS / 2.0, 0.0])
    }
}

/// Builds the words into the world as they are sung, each of what it means where it means a stuff
/// (`Cut::stuff`), else of its block: the columns of a word drop into place one after another, the
/// whole of it standing a fifth of a second after it began, a puff of dust where they land; in a
/// book (`pop`) a word rises from its page instead, leaning back a little, and lies down on it
/// again as the next is sung. A word of embers sends up sparks, one of roses sheds petals, one of
/// crystal twinkles.
fn build_words(w: &mut World, said: &[Said], t: f32, pop: bool) {
    for (k, word) in said.iter().enumerate() {
        let since = t - word.from;
        if since < 0.0 {
            continue;
        }
        let (block, wide) = (word.cut.stuff.unwrap_or(word.block), word.cut.wide);
        let (low, high) = (add(word.foot, [-wide / 2.0, 0.0, 0.0]), add(word.foot, [wide / 2.0, ROWS, 1.0]));
        let within = |n: usize, salt: u32| [mix(low[0], high[0], rnd(n, salt)), mix(low[1], high[1], rnd(n, salt + 1)), mix(low[2], high[2], rnd(n, salt + 2))];
        for j in 0..(wide as usize).min(24) {
            let n = k * 64 + j;
            let age = (since * 0.6 + rnd(n, 160)).fract();
            match block.pattern {
                Pattern::Ember => w.speck(add(within(n, 161), [0.3 * (t * 3.0 + n as f32).sin(), 4.0 * age, 0.0]), 0.22, [255, (150.0 + 90.0 * (1.0 - age)) as u8, 60], (1.0 - age) * smooth(since / 0.3), true),
                Pattern::Petals => w.speck(add(within(n, 164), [0.8 * (t * 1.7 + n as f32).sin() * age, -5.0 * age, 0.6 * age]), 0.3, [210, 30, 60], (1.0 - age) * smooth(since / 0.3), false),
                Pattern::Crystal => w.speck(within(n, 167), 0.25, [255, 255, 255], (t * (2.0 + 2.0 * rnd(n, 170)) + TAU * rnd(n, 171)).sin().max(0.0) * smooth(since / 0.4), true),
                _ => {}
            }
        }
        if pop {
            let (sin, cos) = (1.22 * (spring(since, 0.55, 0.55) - smooth((since - 1.4) / 0.7))).sin_cos();
            w.cells(&word.cut.cells, add(word.foot, [0.0, cos, 0.0]), [[1.0, 0.0, 0.0], [0.0, sin, cos], [0.0, -cos, sin]], 1.0, &|_| block, &|_| ([0.0; 3], 1.0));
        } else {
            let drop = |x: i32| since - 0.16 * (x as f32 / wide + 0.5);
            let lay = |[x, _]: [i32; 2]| ([0.0, 5.0 * (1.0 - spring(drop(x), 0.3, 0.7)), 0.0], smooth(drop(x) / 0.06));
            w.cells(&word.cut.cells, word.foot, UNIT, 1.0, &|_| block, &lay);
            let puff = since - 0.14;
            if (0.0..0.7).contains(&puff) {
                for j in 0..16 {
                    let i = k * 16 + j;
                    let out = [(rnd(i, 141) - 0.5) * 2.4, 0.5 + rnd(i, 142), (rnd(i, 143) - 0.5) * 2.4];
                    let at = add(add(word.foot, [(rnd(i, 144) - 0.5) * wide, 0.2, 0.5]), times(out, 6.0 * puff));
                    w.speck(add(at, [0.0, -10.0 * puff * puff, 0.0]), 0.3, block.side, 1.0 - puff / 0.7, block.lit);
                }
            }
        }
        if block.lit {
            w.glows.push((add(word.middle(), [0.0, 0.0, -1.0]), wide * 0.55 + 4.0, block.top, 0.12 * smooth(since / 0.4)));
        }
    }
}

// ----------------------------------------------------------------------------------- film ----

/// The line `phrase` stands in: Fairy's film where the song is.
pub(super) fn line(cx: &mut Cx, phrase: usize) {
    fairy::frame(cx, phrase);
}

/// While nothing is sung: before the first line, the film's opening with the song's title; in a
/// pause, the last line's act going on; after the last line, that act held and going down to
/// black, as the video ends.
pub(super) fn between(cx: &mut Cx, s: &Scene) {
    let score = cx.score;
    let done = score.phrases.iter().take_while(|p| p.until <= cx.t).count();
    if done == 0 {
        return fairy::opening(cx, s.title);
    }
    let dark = if score.next(cx.t).is_none() { smooth((cx.t - score.phrases[done - 1].until - 1.0) / 5.0) } else { 0.0 };
    if dark < 1.0 {
        line(cx, done - 1);
    }
    if dark > 0.0 {
        fairy::wash(cx, holo::a(Color32::BLACK, dark * cx.fade));
    }
}

/// A great tree of the wood on `foot`: a trunk two blocks thick, roots about it, and a broad crown
/// of leaves, flatter than round and ragged at its edges, vines hanging from it.
fn oak(w: &mut World, [x, y, z]: [i32; 3], n: usize) {
    let high = 9 + (rnd(n, 132) * 8.0) as i32;
    // (Into the crown's lowest layer, so the crown has no hole where it stands.)
    for (k, (dx, dz)) in (0..=high).flat_map(|k| [(0, 0), (1, 0), (0, 1), (1, 1)].map(|d| (k, d))) {
        w.put([x + dx, y + k, z + dz], BARK);
    }
    for (k, (dx, dz)) in [(-1, 0), (2, 1), (1, -1), (0, 2)].into_iter().enumerate() {
        if rnd(n + k, 133) < 0.75 {
            for h in 0..=(2.0 * rnd(n + k, 134)) as i32 {
                w.put([x + dx, y + h, z + dz], BARK);
            }
        }
    }
    let (r, base) = (4 + (n % 2) as i32, y + high);
    for (dx, dy, dz) in (-r..=r + 1).flat_map(|dx| (0..4).flat_map(move |dy| (-r..=r + 1).map(move |dz| (dx, dy, dz)))) {
        let (ex, ey, ez) = (dx as f32 - 0.5, (dy as f32 - 1.2) / 2.6, dz as f32 - 0.5);
        if (ex * ex + ez * ez) / (r * r) as f32 + ey * ey <= 1.0 - 0.3 * rnd(n ^ hash(dx * 31 + dz, dy), 42) {
            w.put([x + dx, base + dy, z + dz], NIGHT_LEAF);
        }
    }
    for k in 0..5 {
        let a = rnd(n + k, 146) * TAU;
        let long = 2.0 + 4.0 * rnd(n + k, 147);
        w.boxed([x as f32 + 1.0 + (r as f32 - 0.6) * a.cos(), base as f32 - long, z as f32 + 1.0 + (r as f32 - 0.6) * a.sin()], [0.2, long, 0.2], VINE, false);
    }
    w.blobs.push(([x as f32 + 1.0, y as f32 + 0.02, z as f32 + 1.0], r as f32 + 1.0));
}

/// Flowers in the grass about `focus`, of the `kinds` given, where `eye` is near enough to see them.
fn flowers(w: &mut World, focus: V3, eye: V3, kinds: [&'static [&'static str]; 3]) {
    for (x, z, n) in scatter([focus[0] - 60.0, focus[0] + 60.0], [focus[2] - 16.0, focus[2] + 60.0], 6.0, 94) {
        if far([x, 0.0, z], eye) < 80.0 {
            w.sprite([x, 0.0, z], 0.2, kinds[n % 3], &BLOOMS);
        }
    }
}

/// A great heart of blocks about `at`, `size` blocks to a block of it, `deep` of them deep: two
/// round lobes over a point, a darker rim, a glint on the left lobe, and a glow behind it.
fn heart(w: &mut World, at: V3, size: f32, deep: f32) {
    const ROWS: [&str; 13] = [
        "...###...###...",
        "..#####.#####..",
        ".#############.",
        "###############",
        "###############",
        "###############",
        ".#############.",
        "..###########..",
        "...#########...",
        "....#######....",
        ".....#####.....",
        "......###......",
        ".......#.......",
    ];
    let cells: Vec<[i32; 2]> = ROWS.iter().enumerate().flat_map(|(j, row)| row.bytes().enumerate().filter(|(_, b)| *b == b'#').map(move |(i, _)| [i as i32 - 7, 6 - j as i32])).collect();
    let set: HashSet<[i32; 2], Fast> = cells.iter().copied().collect();
    let block = |[x, y]: [i32; 2]| {
        if [[x - 1, y], [x + 1, y], [x, y - 1], [x, y + 1]].iter().any(|c| !set.contains(c)) {
            HEART_DEEP
        } else if matches!([x, y], [-5 | -4, 4] | [-5, 3]) {
            HEART_SHINE
        } else {
            HEART
        }
    };
    w.cells(&cells, add(at, [-0.5 * size, -0.5 * size, 0.0]), [[size, 0.0, 0.0], [0.0, size, 0.0], [0.0, 0.0, size]], deep, &block, &|_| ([0.0; 3], 1.0));
    w.glows.push((add(at, [0.0, 0.0, size * deep + 1.0]), 11.0 * size, [255, 110, 140], 0.2));
}

/// Butterflies over the flowers near `eye`: one at home in some of the world's squares of 9 blocks
/// (where `meadow` gives the ground's height; None where none flies), fluttering from bloom to bloom
/// about its home and now and then resting on one, wings slow. Each keeps to where it lives while
/// the eye flies past it, and darts aside when the eye comes close.
fn butterflies(w: &mut World, eye: V3, t: f32, meadow: &dyn Fn(f32, f32) -> Option<f32>) {
    const REACH: f32 = 46.0;
    for (x, z, n) in scatter([eye[0] - REACH, eye[0] + REACH], [eye[2] - REACH, eye[2] + REACH], 9.0, 185) {
        let Some(y) = meadow(x, z).filter(|_| rnd(n, 188) < 0.45) else { continue };
        let s = t * (0.45 + 0.3 * rnd(n, 186)) + TAU * rnd(n, 187);
        let cycle = (t / 9.0 + rnd(n, 189)).fract();
        let rest = smooth((cycle - 0.7) / 0.06) * (1.0 - smooth((cycle - 0.92) / 0.06));
        let fly = [x + 2.6 * s.sin() + (s * 2.3).sin(), y + 1.1 + 0.8 * rnd(n, 190) + 0.35 * (s * 1.9).sin(), z + 2.2 * (s * 0.8).cos()];
        let mut at = lerp(fly, [x + rnd(n, 191) - 0.5, y + 0.55, z + rnd(n, 192) - 0.5], rest);
        let away = sub(at, eye);
        let near = dot(away, away).sqrt();
        if near < 4.0 {
            at = add(at, times(away, (4.0 - near) * 0.6 / near.max(0.1)));
        }
        if far(at, eye) < REACH {
            let beat = t * mix(11.0, 2.5, rest) + (n % 7) as f32;
            w.sprite(at, 0.1, if beat.sin() > 0.0 { &BUTTERFLY_OPEN } else { &BUTTERFLY_SHUT }, if n % 2 == 0 { &BUTTERFLY_ORANGE } else { &BUTTERFLY_BLUE });
        }
    }
}

/// `n` sparkles twinkling about `at`, `reach` blocks round it. Each keeps its own place in the world
/// (a cell of the world's grid), so that when `at` moves they stay behind, fading as it leaves
/// them, and new ones twinkle where it comes: a trail of light behind her, and still air while
/// the eye flies through it.
fn sparks(w: &mut World, at: V3, t: f32, n: usize, reach: f32) {
    let cell = (8.0 * reach * reach * reach / n.max(1) as f32).cbrt().max(0.4);
    let r = (reach / cell).ceil() as i32;
    let c = at.map(|v| (v / cell).floor() as i32);
    for (i, j, k) in (-r..=r).flat_map(|i| (-r..=r).flat_map(move |j| (-r..=r).map(move |k| (i, j, k)))) {
        let (i, j, k) = (c[0] + i, c[1] + j, c[2] + k);
        let m = hash(i, hash(j, k) as i32);
        let p = [(i as f32 + rnd(m, 132)) * cell + 0.3 * cell * (t * 0.7 + TAU * rnd(m, 136)).sin(), (j as f32 + rnd(m, 133)) * cell + 0.3 * cell * (t * 0.5 + TAU * rnd(m, 137)).cos(), (k as f32 + rnd(m, 134)) * cell];
        let d = far(p, at) / reach;
        if d < 1.0 {
            let on = (t * (1.5 + 2.0 * rnd(m, 135)) + TAU * rnd(m, 138)).sin().max(0.0) * (1.0 - smooth((d - 0.6) / 0.4));
            w.speck(p, 0.3, if m % 3 == 0 { [255, 200, 240] } else { [255, 250, 230] }, on, true);
        }
    }
}

/// Petals blown on the wind through the air near `at`: two in each of the world's squares of 10
/// blocks, each crossing from where it came into the air and fading in and out as it goes, so that
/// they stay where they are while the eye moves through them.
fn petals(w: &mut World, at: V3, t: f32, colour: [u8; 3]) {
    for (x, z, n) in scatter([at[0] - 45.0, at[0] + 45.0], [at[2] - 14.0, at[2] + 30.0], 7.0, 136) {
        let life = 5.0 + 3.0 * rnd(n, 137);
        let age = (t / life + rnd(n, 138)).fract();
        let s = age * life;
        let p = [x - 7.0 + 2.6 * s + 0.6 * (s * 2.1 + n as f32).sin(), at[1] + 12.0 + 8.0 * rnd(n, 139) - 1.9 * s, z + 0.8 * s + 0.5 * (s * 1.4).cos()];
        let edge = 1.0 - smooth((far([p[0], 0.0, p[2]], [at[0], 0.0, at[2]]) - 30.0) / 15.0);
        w.speck(p, 0.35, colour, 0.9 * (age * std::f32::consts::PI).sin().min(1.0) * edge, false);
    }
}

/// Fireflies over the ground near `eye`: one at home in some of the world's squares of 5 blocks
/// (where `ground` gives the height; None where there are none), wandering slowly about it and
/// blinking, each lighting the grass under it.
fn fireflies(w: &mut World, eye: V3, t: f32, colour: [u8; 3], ground: &dyn Fn(f32, f32) -> Option<f32>) {
    const REACH: f32 = 36.0;
    for (x, z, n) in scatter([eye[0] - REACH, eye[0] + REACH], [eye[2] - REACH, eye[2] + REACH], 5.0, 193) {
        let Some(y) = ground(x, z).filter(|_| rnd(n, 194) < 0.5) else { continue };
        let s = t * (0.25 + 0.2 * rnd(n, 195)) + TAU * rnd(n, 196);
        let at = [x + 1.4 * s.sin(), y + 0.6 + 1.6 * rnd(n, 197) + 0.4 * (s * 1.7).sin(), z + 1.4 * (s * 0.8).cos()];
        let on = (0.5 + 0.5 * (t * (1.2 + rnd(n, 198)) + TAU * rnd(n, 199)).sin()).powi(2) * (1.0 - smooth((far(at, eye) - 26.0) / 10.0));
        if on > 0.02 {
            w.speck(at, 0.18, colour, on, true);
            w.glows.push((at, 2.2, colour, 0.12 * on));
        }
    }
}

/// Motes falling from something that flies along `path` (where it is at each moment): each left
/// where it was a while ago, drifting down and fading, so that the trail stays in the world
/// behind it.
fn trail(w: &mut World, path: &dyn Fn(f32) -> V3, t: f32, colour: [u8; 3], size: f32) {
    const RATE: f32 = 24.0;
    const LIFE: f32 = 1.8;
    let last = (t * RATE).floor() as i64;
    for m in last - (RATE * LIFE) as i64..=last {
        let born = m as f32 / RATE;
        let age = t - born;
        let n = m.rem_euclid(1 << 20) as usize;
        if (0.0..LIFE).contains(&age) {
            let at = add(path(born), [(rnd(n, 711) - 0.5) * 0.6 + 0.3 * age * (rnd(n, 712) - 0.5), -0.3 * age * age - 0.25 * age, (rnd(n, 713) - 0.5) * 0.6]);
            w.speck(at, size * (1.0 - 0.5 * age / LIFE), colour, (1.0 - age / LIFE) * (0.6 + 0.4 * rnd(n, 714)), true);
        }
    }
}

/// Light falling through the water from above, slanting and slowly moving.
fn rays(cx: &mut Cx, t: f32, colour: Color32) {
    let (mid, half, u, fade) = (cx.mid, cx.half, cx.u, cx.fade);
    for k in 0..6 {
        let x = (rnd(k, 139) - 0.5) * 1.6 * half.x + 90.0 * (t * 0.15 + k as f32).sin();
        let wide = 30.0 + 60.0 * rnd(k, 140);
        let strong = (0.06 + 0.04 * (t * 0.6 + k as f32 * 2.0).sin()) * fade;
        cx.out.net(3, 2, &|a, b| {
            let at = vec2(x - 240.0 * b + (a - 0.5) * wide * (1.0 + 1.5 * b), (b * 2.0 - 1.0) * half.y * 1.05);
            (mid + at * u, holo::a(colour, strong * (1.0 - (a * 2.0 - 1.0).abs()) * (1.0 - b)))
        });
    }
}

// ------------------------------------------------------------------------------- pictures ----

const BLOOMS: [(u8, [u8; 4]); 9] = [
    (b'p', [255, 170, 210, 255]),
    (b'c', [255, 226, 90, 255]),
    (b's', [70, 150, 60, 255]),
    (b'l', [96, 180, 70, 255]),
    (b'r', [226, 40, 60, 255]),
    (b'w', [250, 246, 236, 255]),
    (b'h', [240, 50, 90, 255]),
    (b'o', [255, 150, 50, 255]),
    (b'e', [20, 20, 30, 255]),
];

const FLOWER: [&str; 7] = [".p.p.", "ppcpp", ".ppp.", "..s..", ".ls..", "..sl.", "..s.."];
const TULIP: [&str; 6] = ["r.r.r", "rrrrr", ".rrr.", "..s..", ".ls..", "..s.."];
const TUFT: [&str; 3] = ["s.l.s", ".sls.", "sslss"];
const GLOW_SHROOM: [&str; 5] = [".bbb.", "bbwbb", "bbbbb", "..s..", "..s.."];
const QUILL_FEATHER: [&str; 14] = ["......ww", ".....www", "....wwws", "....wwsw", "...wwsww", "...wsww.", "..wwsw..", "..wsww..", ".wwsw...", ".wsw....", ".ws.....", "ws......", "s.......", "s......."];
const FERN: [&str; 6] = ["l..l.l..l", ".l.lsl.l.", "..lslsl..", "l.lsssl.l", ".llsssll.", "...sss..."];
const LITTLE_HEART: [&str; 6] = [".hh.hh.", "hwhhhhh", "hhhhhhh", ".hhhhh.", "..hhh..", "...h..."];
const FISH: [&str; 5] = ["...oooo....", ".oowoowo.oo", "oeowoowoooo", ".oowoowo.oo", "...oooo...."];

/// A quill's feather and its shaft.
const QUILL: [(u8, [u8; 4]); 2] = [(b'w', [246, 242, 232, 255]), (b's', [150, 136, 120, 255])];
/// Mushrooms that glow.
const GLOW_SHROOMS: [(u8, [u8; 4]); 3] = [(b'b', [110, 214, 255, 255]), (b'w', [224, 250, 255, 255]), (b's', [200, 230, 240, 255])];

/// A butterfly, its wings open and shut, in orange and in blue.
const BUTTERFLY_OPEN: [&str; 4] = ["oo.b.oo", "oyoboyo", ".ooboo.", ".o.b.o."];
const BUTTERFLY_SHUT: [&str; 4] = ["...b...", "..oyo..", "..obo..", "...b..."];
const BUTTERFLY_ORANGE: [(u8, [u8; 4]); 3] = [(b'o', [255, 150, 50, 255]), (b'y', [255, 228, 120, 255]), (b'b', [52, 36, 36, 255])];
const BUTTERFLY_BLUE: [(u8, [u8; 4]); 3] = [(b'o', [96, 160, 255, 255]), (b'y', [226, 238, 255, 255]), (b'b', [40, 36, 52, 255])];

/// The fairy's wings: white rims, pink and violet above, blue below, an eye on each.
const WING: [(u8, [u8; 4]); 6] = [
    (b'o', [255, 255, 255, 235]),
    (b'a', [255, 176, 224, 150]),
    (b'b', [206, 164, 255, 140]),
    (b'c', [150, 206, 255, 140]),
    (b'd', [124, 72, 204, 210]),
    (b'e', [255, 255, 255, 230]),
];
const WING_HIGH: [&str; 11] = [
    "......oooo....",
    "....ooaaaaoo..",
    "...oaaaaaaaao.",
    "..oaaaaddaaaao",
    "..oaaadeedaaao",
    ".oabaadeedabao",
    ".obbbaaddabbbo",
    "obbbbbbbbbbbo.",
    "obbbbbbbbbbo..",
    "obbbbbbbbbo...",
    ".ooooooooo....",
];
const WING_LOW: [&str; 7] = [
    ".occcccccco...",
    ".occcdcccco...",
    "..occdedcco...",
    "..occcdccco...",
    "...occcccco...",
    "....occcco....",
    ".....oooo.....",
];
