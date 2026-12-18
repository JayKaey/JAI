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

#[path = "gui_party_fairy.rs"]
mod fairy;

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
/// shows), or water (ripples of light across it).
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

/// The way to the sun: high, a little to the left, behind the eye.
const SUN: V3 = [-0.35, 0.85, -0.4];
/// How far a shadow falls beyond what casts it, across and away, for each block of its height.
const SLANT: [f32; 2] = [-SUN[0] / SUN[1], -SUN[2] / SUN[1]];

/// The light a face gets by the way it faces the sun.
fn shade(normal: V3) -> f32 {
    0.5 + 0.25 * (dot(normal, unit(SUN)) + 1.0)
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
    /// Soft light about a point: where, how far it reaches (blocks), its colour and strength.
    glows: Vec<(V3, f32, [u8; 3], f32)>,
    /// Shadows of words on the ground: their corners there, and how strongly they show.
    shadows: Vec<([V3; 4], f32)>,
    /// Soft shadows on the ground (of trees): their middle there, and how far they reach.
    blobs: Vec<(V3, f32)>,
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
        let top = (high + 1) as f32;
        self.blobs.push(([x as f32 + 0.5 + SLANT[0] * top, y as f32 + 0.02, z as f32 + 0.5 + SLANT[1] * top], 3.0 + (n % 2) as f32));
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
        self.blobs.push(([x as f32 + 0.5 + SLANT[0] * high as f32, y as f32 + 0.02, z as f32 + 0.5 + SLANT[1] * high as f32], 2.6));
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

/// What is drawn.
enum Mark {
    Face(Side),
    Sprite(usize),
    Speck(usize),
    Glow(usize),
    Shadow(usize),
    Blob(usize),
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

/// The colour (0-255) of something of `base` lit by `light` (or by itself), `depth` blocks away.
fn seen_as(base: [u8; 3], light: f32, lit: bool, depth: f32, air: &Air) -> [f32; 3] {
    let haze = (1.0 - clear(depth, air)) * if lit { 0.3 } else { 1.0 };
    std::array::from_fn(|k| mix(f32::from(base[k]) * if lit { 1.0 } else { light * air.light[k] }, f32::from(air.haze[k]), haze))
}

/// A colour (0-255) as strong as its fourth (0-1) says.
fn colour([r, g, b, a]: [f32; 4]) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    let c = |v: f32| (v.clamp(0.0, 255.0) * a) as u8;
    Color32::from_rgba_premultiplied(c(r), c(g), c(b), (a * 255.0) as u8)
}

/// The sky over the whole screen, from its top down to the horizon where the eye sees it, with
/// the stars in it where there are any.
fn sky(cx: &mut Cx, eye: &Eye, air: &Air) {
    let (mid, half, u, fade) = (cx.mid, cx.half * 1.1, cx.u, cx.fade);
    let horizon = eye.ahead[1] / (1.0 - eye.ahead[1] * eye.ahead[1]).sqrt().max(0.1) * eye.lens / u;
    let [top, low] = air.sky;
    cx.out.net(2, 16, &|x, y| {
        let y = (y * 2.0 - 1.0) * half.y;
        let k = smooth((y - horizon + 900.0) / 900.0);
        (mid + vec2((x * 2.0 - 1.0) * half.x, y) * u, colour(std::array::from_fn(|i| if i < 3 { mix(f32::from(top[i]), f32::from(low[i]), k) } else { fade })))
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
    if let Some((at, _)) = eye.see(add(eye.at, times(unit([0.45, 0.18, 1.0]), 500.0))).filter(|_| air.moon) {
        let s = 0.013 * eye.lens;
        cx.out.haze(colour([190.0, 210.0, 255.0, 0.2 * fade]), &|x| haze_ring(at, s * (6.0 + 22.0 * x)));
        for (i, j) in (-5..=5).flat_map(|i| (-5..=5).map(move |j| (i, j))).filter(|(i, j)| i * i + j * j <= 29) {
            let sea = (i - 2) * (i - 2) + (j + 1) * (j + 1) < 5 || (i + 2) * (i + 2) + (j - 2) * (j - 2) < 3 || hash(i, j) % 7 == 0;
            let c = at + vec2(i as f32, j as f32) * s;
            let r = s / 2.0 + 0.3;
            cx.out.quad([c + vec2(-r, -r), c + vec2(r, -r), c + vec2(r, r), c + vec2(-r, r)], colour(if sea { [196.0, 204.0, 226.0, fade] } else { [238.0, 242.0, 252.0, fade] }));
        }
    }
}

/// A face of a box as it is drawn: its corner and its edges along and up it (blocks), where the
/// eye sees its corners, its block and which face of it this is (its top, a side, its bottom), the
/// light on it, how strongly it shows, how dark each corner is for the blocks round it, and the
/// skin it wears: which face of the part it is, and whether its picture is laid the other way.
struct Side {
    base: V3,
    along: V3,
    up: V3,
    corners: [Pos2; 4],
    block: Block,
    face: usize,
    light: f32,
    alpha: f32,
    dark: [f32; 4],
    skin: Option<(Skinned, usize, bool)>,
}

/// The world as `eye` sees it in `air`, while it rises into its place.
fn draw(cx: &mut Cx, w: &World, eye: &Eye, air: &Air, rising: &Rising) {
    sky(cx, eye, air);
    let fade = cx.fade;
    // (What lies under all else first, layer by layer from the lowest, each the farthest first;
    // then the rest, the farthest first.)
    let (mut under, mut marks): (Vec<(f32, f32, Mark)>, Vec<(f32, Mark)>) = Default::default();
    for &(at, side, block) in &w.tiles {
        let (low, rise) = rising.at(at);
        let base = add(at, [0.0, -low, 0.0]);
        let (along, up) = ([side, 0.0, 0.0], [0.0, 0.0, side]);
        let Some(corners) = eye.corners([base, add(base, along), add(add(base, along), up), add(base, up)]) else { continue };
        let depth = far(add(base, [side / 2.0, 0.0, side / 2.0]), eye.at);
        under.push((at[1], depth, Mark::Face(Side { base, along, up, corners, block, face: 0, light: shade([0.0, 1.0, 0.0]), alpha: rise * fade, dark: [1.0; 4], skin: None })));
    }
    under.extend(w.shadows.iter().enumerate().map(|(i, (c, _))| (c[0][1], far(lerp(c[0], c[2], 0.5), eye.at), Mark::Shadow(i))));
    under.extend(w.blobs.iter().enumerate().map(|(i, (at, _))| (at[1], far(*at, eye.at), Mark::Blob(i))));
    for cube in &w.cubes {
        let (low, rise) = if cube.rises { rising.at(cube.at) } else { (0.0, 1.0) };
        let at = add(cube.at, [0.0, -low, 0.0]);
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
            if dot(normal, sub(eye.at, middle)) <= 0.0 {
                continue;
            }
            let Some(corners) = eye.corners([base, add(base, along), add(add(base, along), up), add(base, up)]) else { continue };
            // (A corner is darker for each block beside it before the face; two make it darkest.)
            let dark = [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(da, db)| {
                let (a, b) = (before(da, 0), before(0, db));
                1.0 - 0.15 * if a && b { 3.0 } else { f32::from(u8::from(a) + u8::from(b) + u8::from(before(da, db))) }
            });
            // (A face whose way along it runs the other way as the eye sees it from outside shows
            // its picture turned over.)
            let skin = cube.skin.map(|k| (k, face, dot(cross(along, up), normal) > 0.0));
            let face = match (axis, high) {
                (1, true) => 0,
                (1, false) => 2,
                _ => 1,
            };
            let mark = Mark::Face(Side { base, along, up, corners, block: cube.block, face, light: shade(normal), alpha: cube.alpha * rise * fade, dark, skin });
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
    under.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
    marks.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    let atlas = Atlas::of(&cx.out.ctx);
    let mut atlas = atlas.lock().unwrap_or_else(PoisonError::into_inner);
    cx.out.texture(atlas.handle.id());
    for (depth, mark) in under.iter().map(|(_, d, m)| (d, m)).chain(marks.iter().map(|(d, m)| (d, m))) {
        match mark {
            Mark::Face(side) => face(cx, &mut atlas, eye, air, *depth, side),
            Mark::Sprite(i) => picture(cx, &w.sprites[*i], eye, air, *depth, rising),
            Mark::Speck(i) => {
                let s = &w.specks[*i];
                let (low, rise) = rising.at(s.at);
                let Some((at, z)) = eye.see(add(s.at, [0.0, -low, 0.0])).filter(|(at, _)| eye.seen.contains(*at)) else { continue };
                let r = (s.size * eye.lens / z / 2.0).max(0.7);
                let c = seen_as(s.colour, 0.95, s.lit, *depth, air);
                // (One that drifts up to the eye would be a great square: it goes before it gets there.)
                let alpha = s.alpha * rise * fade * (1.0 - smooth((r - 12.0) / 12.0));
                if s.lit {
                    cx.out.haze(colour([c[0], c[1], c[2], 0.3 * alpha]), &|x| haze_ring(at, r * (1.5 + 4.0 * x)));
                }
                cx.out.quad([at + vec2(-r, -r), at + vec2(r, -r), at + vec2(r, r), at + vec2(-r, r)], colour([c[0], c[1], c[2], alpha]));
            }
            Mark::Shadow(i) => {
                let (corners, alpha) = w.shadows[*i];
                if let Some(c) = eye.corners(corners) {
                    cx.out.quad(c, Color32::from_rgba_premultiplied(0, 0, 0, (80.0 * alpha * fade * clear(*depth, air)) as u8));
                }
            }
            Mark::Blob(i) => {
                let (at, reach) = w.blobs[*i];
                let (low, rise) = rising.at(at);
                let ring = |x: f32| (0..16).map(|k| eye.see(add(at, [(k as f32 / 16.0 * TAU).cos() * reach * (0.3 + 0.7 * x), -low, (k as f32 / 16.0 * TAU).sin() * reach * (0.3 + 0.7 * x)])).map(|p| p.0)).collect::<Option<Vec<Pos2>>>();
                if let Some(edge) = ring(1.0).filter(|edge| edge.iter().any(|p| eye.seen.contains(*p))) {
                    cx.out.haze(Color32::from_rgba_premultiplied(0, 0, 0, (70.0 * rise * fade * clear(*depth, air)) as u8), &|x| ring(x).unwrap_or_else(|| edge.clone()));
                }
            }
            Mark::Glow(i) => {
                // (A glow comes with what gives it, and fades into the haze as a light does.)
                let (at, reach, c, strong) = w.glows[*i];
                let (low, rise) = rising.at(at);
                if let Some((p, z)) = eye.see(add(at, [0.0, -low, 0.0])) {
                    let r = reach * eye.lens / z;
                    let strong = strong * fade * rise * (1.0 - 0.7 * (1.0 - clear(*depth, air)));
                    cx.out.haze(colour([f32::from(c[0]), f32::from(c[1]), f32::from(c[2]), strong]), &|x| haze_ring(p, r * (0.2 + 0.8 * x)));
                }
            }
        }
    }
    cx.out.texture(TextureId::default());
    if atlas.changed {
        atlas.changed = false;
        let image = atlas.image.clone();
        atlas.handle.set(image, ATLAS);
    }
}

/// A face as the eye sees it: block by block in its own pixels where a block of it is large
/// enough on the screen to show them, else in the colour it has on the whole; it fades into the
/// haze as far as it is (one that gives light, less). A part of a body shows its skin, whole.
fn face(cx: &mut Cx, atlas: &mut Atlas, eye: &Eye, air: &Air, depth: f32, s: &Side) {
    let (uv, whole) = match s.skin {
        Some((k, side, _)) => (atlas.skin(k.who, k.faces[side]), [0.0; 3]),
        None => atlas.tile(&s.block, s.face),
    };
    let lit = s.block.lit;
    let haze = (1.0 - clear(depth, air)) * if lit { 0.3 } else { 1.0 };
    // (Faces toward the sun warmer and those away from it cooler; by night the other way about.)
    let sun = (s.light - 0.75) * 4.0 * if air.stars { -0.6 } else { 1.0 };
    let own = s.skin.map_or(1.0, |k| k.0.light);
    let light: [f32; 3] = std::array::from_fn(|k| if lit { 1.0 } else { (own * s.light * air.light[k] * (1.0 + 0.1 * sun * [1.0, 0.15, -1.0][k])).min(1.0) });
    let (a, c) = (s.alpha.clamp(0.0, 1.0), s.corners);
    let (na, nu) = (dot(s.along, s.along).sqrt().round().max(1.0) as usize, dot(s.up, s.up).sqrt().round().max(1.0) as usize);
    if s.skin.is_none() && (s.block.plain() || (c[2] - c[0]).length().max((c[3] - c[1]).length()) < 10.0 * na.max(nu) as f32) {
        let colours = s.dark.map(|d| colour(std::array::from_fn(|k| if k < 3 { mix(whole[k] * light[k] * d, f32::from(air.haze[k]), haze) } else { a })));
        cx.out.tile(c, [WHITE_UV; 4], colours);
        return;
    }
    let tint = |d: f32| colour(std::array::from_fn(|k| if k < 3 { 255.0 * light[k] * d * (1.0 - haze) } else { a }));
    let pixels = match s.skin {
        Some((_, _, true)) => [uv.right_bottom(), uv.left_bottom(), uv.left_top(), uv.right_top()],
        _ => [uv.left_bottom(), uv.right_bottom(), uv.right_top(), uv.left_top()],
    };
    if na * nu == 1 || s.skin.is_some() {
        cx.out.tile(c, pixels, s.dark.map(tint));
    } else {
        // (Block by block, each corner seen where it is, so that a long face keeps its perspective.)
        let grid: Vec<Option<Pos2>> = (0..=nu).flat_map(|j| (0..=na).map(move |i| (i, j))).map(|(i, j)| eye.see(add(s.base, add(times(s.along, i as f32 / na as f32), times(s.up, j as f32 / nu as f32)))).map(|p| p.0)).collect();
        let dark = |i: usize, j: usize| {
            let (x, y) = (i as f32 / na as f32, j as f32 / nu as f32);
            tint(mix(mix(s.dark[0], s.dark[1], x), mix(s.dark[3], s.dark[2], x), y))
        };
        for j in 0..nu {
            for i in 0..na {
                let at = |di: usize, dj: usize| grid[(j + dj) * (na + 1) + i + di];
                if let (Some(p0), Some(p1), Some(p2), Some(p3)) = (at(0, 0), at(1, 0), at(1, 1), at(0, 1)) {
                    cx.out.tile([p0, p1, p2, p3], pixels, [dark(i, j), dark(i + 1, j), dark(i + 1, j + 1), dark(i, j + 1)]);
                }
            }
        }
    }
    if haze * a > 0.004 && !s.skin.is_some_and(|k| k.0.outer) {
        // (The haze laid over it, added: it was drawn with as much less of its own light. Not
        // over clothes, which are mostly holes.)
        let fog = air.haze.map(|v| (f32::from(v) * haze * a) as u8);
        cx.out.quad(c, Color32::from_rgba_premultiplied(fog[0], fog[1], fog[2], 0));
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
    }
    // (Grass hangs over the top of the sides, raggedly.)
    if let (Some(rim), 1) = (b.rim, face) {
        if y < 2 + usize::from(rnd(x, 99) < 0.6) + usize::from(rnd(x, 100) < 0.25) {
            c = rim;
        }
    }
    c.map(|k| f32::from(k) * v)
}

/// A picture of pixels as `eye` sees it.
fn picture(cx: &mut Cx, s: &Sprite, eye: &Eye, air: &Air, depth: f32, rising: &Rising) {
    let (low, rise) = rising.at(s.at);
    let (h, w) = (s.rows.len(), s.rows.iter().map(|r| r.len()).max().unwrap_or(0));
    let at = add(s.at, [0.0, -low, 0.0]);
    // (Too small to be seen, or off the screen: nothing.)
    let Some((middle, z)) = eye.see(at) else { return };
    let r = h.max(w) as f32 * dot(s.across, s.across).sqrt() * eye.lens / z;
    if r < 3.0 || !eye.seen.expand(r).contains(middle) {
        return;
    }
    let corner = add(add(at, times(s.across, -(w as f32) / 2.0)), times(s.up, h as f32 / 2.0));
    let points: Vec<Option<Pos2>> = (0..=h).flat_map(|j| (0..=w).map(move |i| (i, j))).map(|(i, j)| eye.see(add(add(corner, times(s.across, i as f32)), times(s.up, -(j as f32)))).map(|p| p.0)).collect();
    let point = |i: usize, j: usize| points[j * (w + 1) + i];
    let fade = cx.fade * rise;
    for (j, row) in s.rows.iter().enumerate() {
        for (i, sign) in row.bytes().enumerate() {
            let (Some((_, [r, g, b, a])), Some(p0), Some(p1), Some(p2), Some(p3)) = (s.colours.iter().find(|(k, _)| *k == sign), point(i, j), point(i + 1, j), point(i + 1, j + 1), point(i, j + 1)) else { continue };
            let c = seen_as([*r, *g, *b], 0.95, s.lit, depth, air);
            cx.out.quad([p0, p1, p2, p3], colour([c[0], c[1], c[2], f32::from(*a) / 255.0 * fade]));
        }
    }
}

// ---------------------------------------------------------------------------------- words ----

/// How many blocks high a capital letter stands.
const ROWS: f32 = 7.0;

/// A word cut into blocks: where each stands (across from its middle, up from its foot line), and
/// how many blocks wide it is.
struct Cut {
    cells: Vec<[i32; 2]>,
    wide: f32,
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
        let cut = Rc::new(Cut { cells: cells.into_iter().map(|[x, y]| [x - wide / 2, y]).collect(), wide: wide as f32 });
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

/// Builds the words into the world as they are sung: the columns of a word drop into place one
/// after another, the whole of it standing a fifth of a second after it began, a puff of dust
/// where they land; in a book (`pop`) a word rises from its page instead, leaning back a little,
/// and lies down on it again as the next is sung.
fn build_words(w: &mut World, said: &[Said], t: f32, pop: bool, shadows: bool) {
    for (k, word) in said.iter().enumerate() {
        let since = t - word.from;
        if since < 0.0 {
            continue;
        }
        let (block, wide) = (word.block, word.cut.wide);
        if pop {
            let (sin, cos) = (1.22 * (spring(since, 0.55, 0.55) - smooth((since - 1.4) / 0.7))).sin_cos();
            w.cells(&word.cut.cells, add(word.foot, [0.0, cos, 0.0]), [[1.0, 0.0, 0.0], [0.0, sin, cos], [0.0, -cos, sin]], 1.0, &|_| block, &|_| ([0.0; 3], 1.0));
        } else {
            let drop = |x: i32| since - 0.16 * (x as f32 / wide + 0.5);
            let lay = |[x, _]: [i32; 2]| ([0.0, 5.0 * (1.0 - spring(drop(x), 0.3, 0.7)), 0.0], smooth(drop(x) / 0.06));
            w.cells(&word.cut.cells, word.foot, UNIT, 1.0, &|_| block, &lay);
            // (Its shadow on the ground, cell by cell: they meet edge to edge, as the cells do.)
            for &cell in word.cut.cells.iter().filter(|_| shadows) {
                let (by, alpha) = lay(cell);
                let at = |dx: f32, dy: f32| {
                    let p = add(add(word.foot, by), [cell[0] as f32 + dx, cell[1] as f32 + dy, 0.5]);
                    [p[0] + SLANT[0] * p[1], 0.02, p[2] + SLANT[1] * p[1]]
                };
                w.shadows.push(([at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)], alpha));
            }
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
    w.blobs.push(([x as f32 + 1.0 + SLANT[0] * high as f32, y as f32 + 0.02, z as f32 + 1.0 + SLANT[1] * high as f32], r as f32 + 1.5));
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

/// Butterflies fluttering about the words, their wings opening and shutting.
fn butterflies(w: &mut World, focus: V3, t: f32) {
    for k in 0..8 {
        let s = t * (0.5 + 0.3 * rnd(k, 185)) + 6.0 * rnd(k, 186);
        let at = add(focus, [(rnd(k, 187) - 0.5) * 50.0 + 6.0 * s.sin(), -2.0 + 3.0 * rnd(k, 188) + 1.2 * (s * 1.7).sin(), 3.0 + 16.0 * rnd(k, 189) + 4.0 * (s * 0.8).cos()]);
        let rows: &'static [&'static str] = if (t * 11.0 + 3.0 * k as f32).sin() > 0.0 { &BUTTERFLY_OPEN } else { &BUTTERFLY_SHUT };
        w.sprite(at, 0.16, rows, if k % 2 == 0 { &BUTTERFLY_ORANGE } else { &BUTTERFLY_BLUE });
    }
}

/// Sparkles drifting about `at`, `reach` blocks round it.
fn sparks(w: &mut World, at: V3, t: f32, n: usize, reach: f32) {
    for k in 0..n {
        let p = add(at, [(rnd(k, 132) - 0.5) * reach * 2.0 + (t * 0.7 + k as f32).sin(), (rnd(k, 133) - 0.5) * reach + (t * 0.5 + k as f32).cos(), (rnd(k, 134) - 0.5) * reach]);
        let on = (t * (1.5 + 2.0 * rnd(k, 135)) + k as f32).sin().max(0.0);
        w.speck(p, 0.3, if k % 3 == 0 { [255, 200, 240] } else { [255, 250, 230] }, on, true);
    }
}

/// Petals blown across the air about `at`.
fn petals(w: &mut World, at: V3, t: f32, colour: [u8; 3]) {
    for k in 0..80 {
        let x = (t * 4.0 + 90.0 * rnd(k, 136)).rem_euclid(90.0) - 45.0;
        let y = 26.0 - (t * 1.8 + 26.0 * rnd(k, 137)).rem_euclid(26.0);
        w.speck(add(at, [x, y - 6.0, -12.0 + 40.0 * rnd(k, 138)]), 0.35, colour, 0.9, false);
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
