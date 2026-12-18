//! The world of blocks (`Kind::World`; Fairy's show in `party_shows`): a place built of cubes for
//! each line of the song, seen by an eye that flies through it, the line's words built into it
//! block by block as they are sung. Lengths here are blocks: x right, y up, z away from the eye.

use super::super::draw::haze_ring;
use super::*;
use crate::party_styles::{Phrase, Place};
use eframe::egui::{epaint::WHITE_UV, pos2, ColorImage, Context, Id, TextureFilter, TextureHandle, TextureId, TextureOptions, TextureWrapMode};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::f32::consts::TAU;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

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
const DEEP: Block = made([62, 58, 78], 0.2, Pattern::Stone);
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
const PRINT: Block = one([200, 182, 156], 0.0);
const COVER: Block = one([130, 46, 40], 0.12);
const WAX: Block = one([244, 236, 218], 0.04);
const INK: Block = made([58, 44, 84], 0.08, Pattern::Cut);
const PALE: Block = one([226, 226, 234], 0.06);
const TERRACE: Block = one([150, 152, 170], 0.08);
const TERRACE_DARK: Block = one([124, 126, 146], 0.08);
const NIGHT_WATER: Block = made([34, 56, 104], 0.06, Pattern::Water);
const COAL: Block = one([38, 36, 46], 0.1);
const OBSIDIAN: Block = made([34, 20, 52], 0.22, Pattern::Stone);
const AMETHYST: Block = one([140, 84, 210], 0.3);
const HEART: Block = one([228, 40, 72], 0.1);
const HEART_DEEP: Block = one([152, 18, 48], 0.12);
const HEART_SHINE: Block = one([255, 150, 184], 0.06);
const HEDGE: Block = made([40, 94, 46], 0.26, Pattern::Leaves);
const CORAL: [Block; 4] = [one([250, 104, 120], 0.2), one([255, 168, 60], 0.2), one([178, 90, 232], 0.22), one([72, 206, 208], 0.2)];
const KELP: Block = made([58, 152, 78], 0.2, Pattern::Leaves);
const SKIN: Block = one([250, 210, 182], 0.04);
const HAIR: Block = one([252, 214, 104], 0.14);
const DRESS: Block = one([255, 162, 206], 0.08);
const SHOE: Block = one([208, 92, 152], 0.08);
const EYES: Block = one([60, 70, 140], 0.0);
const SPINES: [Block; 5] = [one([150, 46, 46], 0.16), one([46, 84, 146], 0.16), one([58, 116, 66], 0.16), one([182, 138, 58], 0.16), one([104, 58, 126], 0.16)];
const SHINE: Block = light([255, 252, 240]);
const MOON_LIGHT: Block = light([236, 238, 248]);
const MOON_SEA: Block = light([190, 196, 216]);
const MOON_STONE: Block = light([186, 198, 255]);
const PINK: Block = made([246, 166, 200], 0.08, Pattern::Cut);
const LANTERN: Block = light([255, 206, 120]);
const FLAME: Block = light([255, 192, 86]);
const SPELL: Block = light([214, 172, 255]);
const SEA_LIGHT: Block = light([172, 255, 236]);
const ROSE_LIGHT: Block = light([255, 124, 160]);
const DUSK_LIGHT: Block = light([255, 236, 208]);
/// Clouds: lit by the sky, so darker below than above, and not lost in the haze.
const CLOUD: Block = Block { top: [250, 250, 255], side: [230, 234, 246], low: [204, 210, 228], rim: None, grain: 0.0, pattern: Pattern::Fine, lit: true };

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
/// a desk), and whether it rises with its place.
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
            self.cubes.push(Cube { at: cell.map(|c| c as f32), edges: UNIT, block, alpha: 1.0, covered: 0, cell: Some(cell), under: false, rises: true });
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
            self.cubes.push(Cube { at, edges: [[piece[0], 0.0, 0.0], [0.0, piece[1], 0.0], [0.0, 0.0, piece[2]]], block, alpha: 1.0, covered, cell: None, under, rises: true });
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
            self.cubes.push(Cube { at, edges: [across, up, times(away, deep)], block: block([x, y]), alpha, covered, cell: None, under: false, rises: false });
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
/// light on it, how strongly it shows, and how dark each corner is for the blocks round it.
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
        under.push((at[1], depth, Mark::Face(Side { base, along, up, corners, block, face: 0, light: shade([0.0, 1.0, 0.0]), alpha: rise * fade, dark: [1.0; 4] })));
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
            let face = match (axis, high) {
                (1, true) => 0,
                (1, false) => 2,
                _ => 1,
            };
            let mark = Mark::Face(Side { base, along, up, corners, block: cube.block, face, light: shade(normal), alpha: cube.alpha * rise * fade, dark });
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
                if s.lit {
                    cx.out.haze(colour([c[0], c[1], c[2], 0.3 * s.alpha * rise * fade]), &|x| haze_ring(at, r * (1.5 + 4.0 * x)));
                }
                cx.out.quad([at + vec2(-r, -r), at + vec2(r, -r), at + vec2(r, r), at + vec2(-r, r)], colour([c[0], c[1], c[2], s.alpha * rise * fade]));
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
/// haze as far as it is (one that gives light, less).
fn face(cx: &mut Cx, atlas: &mut Atlas, eye: &Eye, air: &Air, depth: f32, s: &Side) {
    let (uv, whole) = atlas.tile(&s.block, s.face);
    let lit = s.block.lit;
    let haze = (1.0 - clear(depth, air)) * if lit { 0.3 } else { 1.0 };
    // (Faces toward the sun warmer and those away from it cooler; by night the other way about.)
    let sun = (s.light - 0.75) * 4.0 * if air.stars { -0.6 } else { 1.0 };
    let light: [f32; 3] = std::array::from_fn(|k| if lit { 1.0 } else { (s.light * air.light[k] * (1.0 + 0.1 * sun * [1.0, 0.15, -1.0][k])).min(1.0) });
    let (a, c) = (s.alpha.clamp(0.0, 1.0), s.corners);
    let (na, nu) = (dot(s.along, s.along).sqrt().round().max(1.0) as usize, dot(s.up, s.up).sqrt().round().max(1.0) as usize);
    if s.block.plain() || (c[2] - c[0]).length().max((c[3] - c[1]).length()) < 10.0 * na.max(nu) as f32 {
        let colours = s.dark.map(|d| colour(std::array::from_fn(|k| if k < 3 { mix(whole[k] * light[k] * d, f32::from(air.haze[k]), haze) } else { a })));
        cx.out.tile(c, [WHITE_UV; 4], colours);
        return;
    }
    let tint = |d: f32| colour(std::array::from_fn(|k| if k < 3 { 255.0 * light[k] * d * (1.0 - haze) } else { a }));
    let pixels = [uv.left_bottom(), uv.right_bottom(), uv.right_top(), uv.left_top()];
    if na * nu == 1 {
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
    if haze * a > 0.004 {
        // (The haze laid over it, added: it was drawn with as much less of its own light.)
        let fog = air.haze.map(|v| (f32::from(v) * haze * a) as u8);
        cx.out.quad(c, Color32::from_rgba_premultiplied(fog[0], fog[1], fog[2], 0));
    }
}

/// The pictures of the blocks' faces, sixteen pixels a side, made as each is first drawn. Each
/// stands in a cell with its edge pixels once more round it, so that smoothing a small face never
/// takes its neighbour's; the first cell is white, where egui's own white pixel is, so that all
/// else is drawn with the atlas as before.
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
        // (The blocks there are fill a fourth of it; were it ever full, it would begin again.)
        if self.tiles.len() + 1 >= CELLS * CELLS {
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

/// `word` in capitals of blocks (across from its left, up from its foot line), and how wide it is;
/// None if a letter of it has none.
fn blocky(word: &str) -> Option<(Vec<[i32; 2]>, i32)> {
    let (mut cells, mut x) = (Vec::new(), 0);
    for c in word.chars().flat_map(char::to_uppercase) {
        let (_, top, lines) = GLYPHS.iter().find(|(k, _, _)| *k == c)?;
        for (j, line) in lines.iter().enumerate() {
            cells.extend(line.bytes().enumerate().filter(|(_, b)| *b == b'#').map(|(i, _)| [x + i as i32, top - j as i32]));
        }
        x += lines.iter().map(|l| l.len()).max().unwrap_or(0) as i32 + 1;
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

/// Capitals of blocks, five by seven (a few narrower), of my own drawing: each letter, the row of
/// its first line (its foot line's is 0), and its lines from the top.
const GLYPHS: [(char, i32, &[&str]); 52] = [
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

// --------------------------------------------------------------------------------- places ----

/// The place a phrase stands in: its own, else one for each line in turn.
fn place_of(p: &Phrase) -> Place {
    p.place.unwrap_or(Place::ALL[p.line % Place::ALL.len()])
}

/// The line `phrase` stands in, built into its place as its words are sung.
pub(super) fn line(cx: &mut Cx, phrase: usize) {
    let score = cx.score;
    let place = place_of(&score.phrases[phrase]);
    // (Phrases one after another in the same place share it: a line cut in two.)
    let same = |p: &usize| score.phrases[*p].kind == Kind::World && place_of(&score.phrases[*p]) == place;
    let first = (0..=phrase).rev().take_while(same).last().unwrap_or(phrase);
    let last = (phrase..score.phrases.len()).take_while(same).last().unwrap_or(phrase);
    let words = &score.words[score.phrases[first].first..score.phrases[last].first + score.phrases[last].n];
    let texts: Vec<(&str, f32)> = words.iter().map(|w| (w.text.as_str(), w.from)).collect();
    stage(cx, place, &texts, cx.t - score.phrases[first].from + 0.08);
}

/// While nothing is sung: before the first line, the song's title built in its own place; in a
/// pause, the last line's place as it was; after the last line, that place going dark.
pub(super) fn between(cx: &mut Cx, s: &Scene, place: Place) {
    let score = cx.score;
    let done = score.phrases.iter().take_while(|p| p.until <= cx.t).count();
    if done == 0 {
        let texts: Vec<(&str, f32)> = super::breaks::name(s.title).split_whitespace().enumerate().map(|(k, word)| (word, 0.8 + 0.45 * k as f32)).collect();
        return stage(cx, place, &texts, cx.t);
    }
    if score.next(cx.t).is_none() {
        cx.fade *= 1.0 - smooth((cx.t - score.phrases[done - 1].until - 1.0) / 5.0);
    }
    line(cx, done - 1);
}

/// `place` with `texts` (each word, and when it is sung) built into it, `since` seconds after it
/// began to be built.
fn stage(cx: &mut Cx, place: Place, texts: &[(&str, f32)], since: f32) {
    let t = cx.t;
    let (air, blocks) = look(place);
    let cuts: Vec<Rc<Cut>> = texts.iter().map(|(text, _)| cut(text)).collect();
    let feet = lay(place, &cuts.iter().map(|c| c.wide).collect::<Vec<_>>());
    let said: Vec<Said> = cuts.into_iter().zip(feet).zip(texts).enumerate().map(|(k, ((cut, foot), (_, from)))| Said { cut, from: *from, foot, block: blocks[k % blocks.len()] }).collect();
    // (The eye rests on the last word begun, and goes on to the next as it begins.)
    let reach: f32 = said.iter().skip(1).map(|w| spring(t - w.from + 0.1, 0.5, 0.85)).sum();
    let k = (reach.max(0.0) as usize).min(said.len().saturating_sub(1));
    let (focus, wide) = match (said.get(k), said.get(k + 1)) {
        (Some(a), Some(b)) => {
            let x = (reach - k as f32).clamp(0.0, 1.0);
            (lerp(a.middle(), b.middle(), x), mix(a.cut.wide, b.cut.wide, x))
        }
        (Some(a), None) => (a.middle(), a.cut.wide),
        _ => ([0.0, 3.0 + ROWS / 2.0, 0.0], 30.0),
    };
    let across = (FOV / 2.0).tan() * cx.half.x / cx.half.y;
    let (at, to, roll) = rig(place, focus, (wide / (0.9 * across)).clamp(24.0, 90.0), since);
    let eye = Eye::new(cx, at, to, roll);
    let mut w = World::default();
    build(&mut w, place, focus, at, t, cx.kick);
    build_words(&mut w, &said, t, place == Place::Book, !matches!(place, Place::Fall | Place::Book));
    draw(cx, &w, &eye, &air, &Rising { middle: focus, since });
    match place {
        Place::Sea => rays(cx, t, Color32::from_rgb(200, 240, 255)),
        Place::Meadow => rays(cx, t, Color32::from_rgb(255, 232, 190)),
        _ => {}
    }
    // (The edges of the picture a little darker, as through a lens.)
    let (mid, half, u, fade) = (cx.mid, cx.half, cx.u, cx.fade);
    cx.out.net(8, 6, &|x, y| {
        let r = vec2(x * 2.0 - 1.0, y * 2.0 - 1.0).length();
        (mid + vec2((x * 2.0 - 1.0) * half.x, (y * 2.0 - 1.0) * half.y) * u, Color32::from_rgba_premultiplied(0, 0, 0, (90.0 * fade * smooth((r - 0.55) / 0.85)) as u8))
    });
}

/// The light of a place, and what its words are built of, in turn.
fn look(place: Place) -> (Air, &'static [Block]) {
    let air = |sky, haze, fades, light, stars| Air { sky, haze, fades, light, stars, moon: false };
    match place {
        Place::Fall => (air([[14, 10, 30], [64, 46, 96]], [40, 30, 64], [30.0, 150.0], [0.8, 0.8, 0.95], false), &[PLANK, SPELL]),
        Place::Meadow => (air([[104, 156, 232], [255, 214, 192]], [232, 214, 206], [70.0, 230.0], [1.0, 0.97, 0.92], false), &[PLANK, PINK]),
        Place::Wings => (air([[36, 24, 70], [238, 152, 196]], [176, 124, 172], [50.0, 200.0], [0.9, 0.8, 0.95], true), &[SHINE]),
        Place::Heart => (air([[70, 40, 110], [255, 162, 140]], [222, 142, 150], [60.0, 210.0], [1.0, 0.88, 0.86], false), &[SHINE]),
        Place::Book => (air([[22, 13, 8], [66, 40, 22]], [38, 24, 14], [90.0, 260.0], [1.0, 0.86, 0.66], false), &[INK]),
        Place::Portal => (air([[8, 4, 26], [58, 20, 96]], [36, 12, 64], [60.0, 220.0], [0.82, 0.72, 1.0], true), &[SPELL, SHINE]),
        Place::Moon => (air([[4, 6, 18], [26, 32, 62]], [16, 20, 40], [90.0, 300.0], [0.72, 0.76, 0.95], true), &[MOON_STONE]),
        Place::Garden => (Air { moon: true, ..air([[6, 10, 26], [34, 44, 72]], [14, 22, 34], [40.0, 170.0], [0.6, 0.7, 0.9], true) }, &[ROSE_LIGHT, DUSK_LIGHT]),
        Place::Sea => (air([[34, 140, 190], [8, 40, 80]], [18, 70, 116], [24.0, 120.0], [0.62, 0.86, 1.0], false), &[SEA_LIGHT]),
        Place::Forest => (Air { moon: true, ..air([[4, 10, 18], [22, 42, 50]], [18, 36, 42], [30.0, 160.0], [0.52, 0.62, 0.74], true) }, &[SHINE]),
    }
}

/// Where words as wide as `wides` (blocks) stand in `place`.
fn lay(place: Place, wides: &[f32]) -> Vec<V3> {
    match place {
        // (Down the shaft, one below the other, a little to either side.)
        Place::Fall => (0..wides.len()).map(|k| [if k % 2 == 0 { -3.0 } else { 3.0 }, -18.0 * k as f32, 0.0]).collect(),
        // (Down the path, one further on than the other.)
        Place::Garden => (0..wides.len()).map(|k| [0.0, 3.0, 34.0 * k as f32]).collect(),
        // (Line by line down the left page, then the right one.)
        Place::Book => {
            let (mut x, mut row) = (0.0, 0);
            wides
                .iter()
                .map(|wide| {
                    if x > 0.0 && x + wide > 60.0 {
                        (x, row) = (0.0, row + 1);
                    }
                    let foot = [-63.0 + 68.0 * (row / 5) as f32 + x + wide / 2.0, 0.6, 26.0 - 14.0 * (row % 5) as f32];
                    x += wide + 4.0;
                    foot
                })
                .collect()
        }
        // (In a row.)
        _ => {
            let (y, z) = match place {
                Place::Wings => (3.0, -10.0),
                Place::Heart | Place::Portal => (3.0, -6.0),
                Place::Sea => (4.0, 0.0),
                _ => (3.0, 0.0),
            };
            let mut x = 0.0;
            wides
                .iter()
                .map(|wide| {
                    x += wide + 6.0;
                    [x - wide / 2.0 - 6.0, y, z]
                })
                .collect()
        }
    }
}

/// Where the eye is, what it looks at and how it is tipped, `distance` from `focus`, `s` seconds
/// into a place: it comes nearer as the place is built, and never stands quite still.
fn rig(place: Place, focus: V3, distance: f32, s: f32) -> (V3, V3, f32) {
    let d = distance * (1.0 + 0.4 * (1.0 - smooth(s / 1.4)));
    let sway = |pace: f32| (s * pace).sin();
    match place {
        Place::Fall => (add(focus, [2.0 * sway(0.6), d * 0.62, -d * 0.72]), add(focus, [0.0, -2.0, 0.0]), 0.05 * sway(0.8)),
        Place::Meadow => (add(focus, [-0.2 * d + 1.4 * s.min(8.0), 4.0 + 0.4 * sway(0.9), -d]), add(focus, [0.0, 1.0, 0.0]), 0.0),
        Place::Wings => {
            let a = 0.25 * sway(0.35);
            (add(focus, [d * a.sin(), 3.0, -d * a.cos()]), add(focus, [0.0, 5.0, 0.0]), 0.0)
        }
        Place::Heart => (add(focus, [0.0, 3.0 + 0.6 * sway(0.7), -d]), add(focus, [0.0, 3.0, 0.0]), 0.0),
        Place::Book => {
            // (Over the middle of the page, turned a little toward the word: the whole page in sight.)
            let page = [mix(if focus[0] < 0.0 { -34.0 } else { 35.0 }, focus[0], 0.3), focus[1], mix(-2.0, focus[2], 0.3)];
            let d = d.max(76.0);
            (add(page, [0.0, d * 0.85, -d * 0.53]), add(page, [0.0, 1.0, 0.0]), 0.0)
        }
        Place::Portal => (add(focus, [3.0 * sway(0.4), 2.0, -d]), add(focus, [0.0, 2.0, 0.0]), 0.08 * sway(0.45)),
        Place::Moon => (add(focus, [0.0, 6.0, -d]), add(focus, [0.0, 2.0, 0.0]), 0.0),
        Place::Garden => (add(focus, [1.5 * sway(0.5), 7.0, -d]), focus, 0.0),
        Place::Sea => (add(focus, [2.0 * sway(0.4), 2.0 + sway(0.7), -d]), add(focus, [0.0, 1.0 + 0.5 * sway(0.5), 0.0]), 0.04 * sway(0.5)),
        Place::Forest => (add(focus, [0.12 * d * sway(0.25), 3.5, -d]), add(focus, [0.0, 2.5, 0.0]), 0.0),
    }
}

/// Builds `place` about `focus` as the eye at `eye` sees it at `t`, its heart beating with `kick`.
fn build(w: &mut World, place: Place, focus: V3, eye: V3, t: f32, kick: f32) {
    let [fx, fy, fz] = focus;
    // (From behind the eye, so the ground never ends in front of it.)
    let (xs, zs) = ([fx - 100.0, fx + 100.0], [fz.min(eye[2]) - 12.0, fz + 180.0]);
    match place {
        Place::Fall => {
            // (A deep shaft: its stone in layers, hollows in it, moss in patches and lichen glowing
            // in clusters on it, beams across it, and dust rushing up past the eye as it falls.)
            let fy = fy as i32;
            let rock = |a: f32, b: f32| (b * 0.3 + 1.6 * (a * 0.16).sin()).sin() + 0.7 * (a * 0.11 + b * 0.05).sin();
            let moss = |a: f32, b: f32| (a * 0.23 + 2.0 * (b * 0.13).sin()).sin() * (b * 0.19 + (a * 0.07).sin()).sin();
            for y in fy - 40..fy + 26 {
                for x in -24..=24 {
                    let (r, m) = (rock(x as f32, y as f32), moss(x as f32, y as f32));
                    let back = 9 + i32::from(r > 0.95);
                    w.put([x, y, back], if m > 0.5 { MOSSY } else if r < -0.6 { DEEP } else { STONE });
                    if m > 0.62 && hash(x, y) % 4 == 0 {
                        w.speck([x as f32 + 0.5, y as f32 + 0.5, back as f32 - 0.3], 0.5, [140, 255, 200], 1.0, true);
                    }
                }
                for x in [-25, 25] {
                    for z in -10..9 {
                        w.put([x, y, z], if rock(z as f32 * 1.3 + x as f32, y as f32) < -0.6 { DEEP } else if moss(z as f32 + x as f32, y as f32) > 0.6 { MOSSY } else { STONE });
                    }
                }
                if y.rem_euclid(23) == 0 {
                    w.boxed([-24.0, y as f32, 7.0], [49.0, 1.0, 1.5], PLANK, false);
                }
            }
            for band in (fy - 40).div_euclid(60)..=(fy + 26).div_euclid(60) {
                for k in 0..36 {
                    let n = hash(band, k);
                    let y = band as f32 * 60.0 + (t * 26.0 + 60.0 * rnd(n, 86)).rem_euclid(60.0);
                    w.speck([(rnd(n, 87) - 0.5) * 44.0, y, (rnd(n, 88) - 0.5) * 16.0], 0.3, [210, 200, 255], 0.5, false);
                }
            }
        }
        Place::Meadow => {
            // (Grassland in the morning: oaks, birches, pines and trees in blossom, flowers in the
            // grass, butterflies, petals blown across it.)
            land(w, focus, eye, t, &[(BARK, LEAF, false), (BARK, BLOSSOM, false), (BIRCH, LEAF, false), (BARK, PINE, true)], MOSSY);
            flowers(w, focus, eye, [&FLOWER, &TULIP, &TUFT]);
            butterflies(w, focus, t);
            petals(w, focus, t, [255, 190, 216]);
            clouds(w, eye, t);
        }
        Place::Wings => {
            // (A lilac dusk over birches in bloom and pines; the fairy above the words, her wings
            // beating.)
            land(w, focus, eye, t, &[(BIRCH, LILAC, false), (BIRCH, LEAF, false), (BARK, PINE, true)], LILAC);
            flowers(w, focus, eye, [&FLOWER, &TUFT, &FLOWER]);
            let flying = add(focus, [0.0, 7.0 + 0.6 * (t * 1.7).sin(), 14.0]);
            fairy(w, flying, t, 1.5);
            sparks(w, add(flying, [0.0, 6.0, 0.0]), t, 60, 16.0);
        }
        Place::Heart => {
            // (Grassland at sunset: a great heart of blocks beating over it, little hearts rising.)
            land(w, focus, eye, t, &[(BARK, BLOSSOM, false), (BARK, LEAF, false), (BIRCH, BLOSSOM, false)], MOSSY);
            flowers(w, focus, eye, [&TULIP, &MUSHROOM, &FLOWER]);
            butterflies(w, focus, t);
            heart(w, add(focus, [0.0, 10.0, 24.0]), 1.5 * (1.0 + 0.06 * kick), 2.0);
            clouds(w, eye, t);
            for k in 0..16 {
                let y = (t * 2.4 + 34.0 * rnd(k, 101)).rem_euclid(34.0);
                w.sprite([fx + (rnd(k, 102) - 0.5) * 70.0, y, fz + 4.0 + 14.0 * rnd(k, 103)], 0.45, &LITTLE_HEART, &BLOOMS);
            }
            sparks(w, add(focus, [0.0, 10.0, 16.0]), t, 40, 24.0);
        }
        Place::Book => {
            // (A book open on a desk by candlelight, shelves behind: its words stand up from its
            // pages as they are sung.)
            w.boxed([-120.0, -2.4, -70.0], [240.0, 1.6, 170.0], PLANK, true);
            for (at, size) in [([-69.0, -0.8, -40.0], [2.0, 1.1, 78.0]), ([67.0, -0.8, -40.0], [2.0, 1.1, 78.0]), ([-67.0, -0.8, -40.0], [134.0, 1.1, 2.0]), ([-67.0, -0.8, 36.0], [134.0, 1.1, 2.0]), ([-2.0, -0.8, -38.0], [4.0, 1.1, 74.0])] {
                w.boxed(at, size, COVER, true);
            }
            for x in [-67.0, 2.0] {
                w.boxed([x, -0.4, -38.0], [65.0, 1.0, 74.0], PAGE, true);
                // (Lines of print, too small to read.)
                for k in 0..24 {
                    let n = hash(x as i32, k);
                    w.boxed([x + 4.0, 0.6, 32.0 - 2.9 * k as f32], [44.0 + 13.0 * rnd(n, 104), 0.03, 0.45], PRINT, true);
                }
            }
            let candle = [80.0, -0.8, 18.0];
            w.boxed(candle, [3.0, 10.0, 3.0], WAX, false);
            let flicker = 0.2 * (t * 13.0).sin() * (t * 7.3).cos();
            w.boxed(add(candle, [1.0, 10.0, 1.0]), [1.0, 2.2 + flicker, 1.0], FLAME, false);
            w.glows.push((add(candle, [1.5, 11.5, 1.5]), 30.0, [255, 190, 110], 0.34 + 0.1 * flicker));
            // (A shorter candle on the other side, an inkwell with its quill by the right page.)
            let other = [-86.0, -0.8, 24.0];
            w.boxed(other, [3.0, 6.5, 3.0], WAX, false);
            w.boxed(add(other, [1.0, 6.5, 1.0]), [1.0, 2.0 - flicker, 1.0], FLAME, false);
            w.glows.push((add(other, [1.5, 7.8, 1.5]), 24.0, [255, 186, 100], 0.26 - 0.08 * flicker));
            w.boxed([76.0, -0.8, -14.0], [5.0, 4.0, 5.0], COAL, false);
            w.boxed([77.0, 3.2, -13.0], [3.0, 0.3, 3.0], INK, false);
            w.sprite([79.0, 3.4, -11.5], 1.0, &QUILL_FEATHER, &QUILL);
            for row in 0..6 {
                let y = -0.8 + 13.0 * row as f32;
                w.boxed([-150.0, y, 104.0], [300.0, 1.0, 7.0], BARK, false);
                let mut x = -149.0;
                while x < 147.0 {
                    let n = hash(x as i32, row);
                    let (wide, tall) = (2.6 + 2.2 * rnd(n, 104), 8.0 + 3.5 * rnd(n, 105));
                    w.boxed([x, y + 1.0, 104.5], [wide, tall, 5.5], SPINES[n % SPINES.len()], false);
                    x += wide + 0.25;
                }
            }
            sparks(w, add(focus, [0.0, 6.0, 0.0]), t, 24, 20.0);
        }
        Place::Portal => {
            // (A gate of dark stone, runes glowing on it, a whirl of violet blocks turning in it
            // behind the words, sparks drawn into its heart; a floor of dark stone veined with
            // crystal, crystals growing from it, rocks afloat about the gate.)
            let vein = |x: f32, z: f32| (x * 0.21 + 2.0 * (z * 0.11).sin()).sin() + (z * 0.17 + 1.5 * (x * 0.09).sin()).sin();
            w.floor(xs, zs, 0.0, eye, &|x, z| {
                let v = vein(x as f32, z as f32);
                Some(if v > 1.55 { AMETHYST } else if v < -1.3 { DEEP } else { OBSIDIAN })
            });
            let middle = add(focus, [0.0, 8.0, 34.0]);
            for k in 0..76 {
                let a = k as f32 / 76.0 * TAU;
                let at = add(middle, [37.0 * a.cos() - 1.5, 35.0 * a.sin() - 1.5, 5.0]);
                if at[1] > -1.5 {
                    w.boxed(at, [3.0; 3], if k % 6 == 0 { SPELL } else { OBSIDIAN }, false);
                }
            }
            for k in 0..240 {
                let ring = rnd(k, 106);
                let a = rnd(k, 107) * TAU + t * (1.1 - 0.6 * ring);
                let size = 0.8 + 1.8 * rnd(k, 108) * (1.0 - 0.5 * ring);
                let r = 6.0 + 26.0 * ring;
                w.boxed(add(middle, [r * a.cos() - size / 2.0, r * a.sin() * 0.9 - size / 2.0, 4.0 * ring]), [size; 3], if k % 5 == 0 { SPELL } else { AMETHYST }, false);
            }
            w.glows.push((middle, 26.0, [190, 120, 255], 0.5 + 0.15 * kick));
            for k in 0..80 {
                let x = (t * 0.45 + rnd(k, 109)).fract();
                let a = rnd(k, 110) * TAU + x * 4.0;
                let r = 36.0 * (1.0 - x);
                w.speck(add(middle, [r * a.cos(), r * a.sin() * 0.9, -2.0]), 0.5, [230, 200, 255], smooth(x * 4.0) * (1.0 - smooth((x - 0.85) / 0.15)), true);
            }
            // (Crystals growing from the floor, and rocks afloat about the whirl, rising and falling.)
            for (x, z, n) in scatter([fx - 90.0, fx + 90.0], [fz + 8.0, fz + 150.0], 13.0, 190) {
                if rnd(n, 191) < 0.5 {
                    for k in 0..3 + n % 4 {
                        let (dx, dz, high) = ((rnd(n, 192 + k as u32) - 0.5) * 2.5, (rnd(n, 196 + k as u32) - 0.5) * 2.5, 1.0 + 4.5 * rnd(n, 200 + k as u32));
                        w.boxed([x + dx, 0.0, z + dz], [0.7, high, 0.7], AMETHYST, false);
                        w.boxed([x + dx, high, z + dz], [0.7, 0.5, 0.7], SPELL, false);
                    }
                    w.glows.push(([x, 2.0, z], 6.0, [190, 120, 255], 0.16));
                }
            }
            for k in 0..9 {
                let at = add(middle, [(rnd(k, 205) - 0.5) * 110.0, -4.0 + 26.0 * rnd(k, 206) + 1.5 * (t * 0.6 + k as f32).sin(), 20.0 * rnd(k, 207) - 6.0]);
                let size = 3.0 + 4.0 * rnd(k, 208);
                // (Narrower and narrower below, crystals on top.)
                for (step, (wide, deep)) in [(1.0, 0.3), (0.66, 0.3), (0.34, 0.25)].into_iter().enumerate() {
                    let down = [0.0, 0.3, 0.6][step];
                    w.boxed(add(at, [-size * wide / 2.0, -size * (down + deep), -size * wide / 2.0]), [size * wide, size * deep, size * wide], OBSIDIAN, false);
                }
                for c in 0..3 {
                    let (dx, dz, high) = ((rnd(k * 3 + c, 209) - 0.5) * size * 0.6, (rnd(k * 3 + c, 210) - 0.5) * size * 0.6, 0.8 + 1.6 * rnd(k * 3 + c, 211));
                    w.boxed(add(at, [dx - 0.3, 0.0, dz - 0.3]), [0.6, high, 0.6], AMETHYST, false);
                    w.boxed(add(at, [dx - 0.3, high, dz - 0.3]), [0.6, 0.4, 0.6], SPELL, false);
                }
            }
        }
        Place::Moon => {
            // (A still lake under a full moon and the stars, the words over its water: a terrace of
            // pale stone at its edge, moonstones glowing along it, pillars of old standing in the
            // water, the moon's light glittering on it, hills dark beyond.)
            let shore = (fz / 4.0).floor() * 4.0 - 4.0;
            w.floor(xs, [zs[0], shore - 0.01], 0.0, eye, &|x, z| Some(if (x.div_euclid(3) + z.div_euclid(3)).rem_euclid(2) == 0 { TERRACE } else { TERRACE_DARK }));
            w.floor(xs, [shore, fz + 300.0], -0.8, eye, &|_, _| Some(NIGHT_WATER));
            hills(w, focus);
            let disc: Vec<[i32; 2]> = (-15..=15).flat_map(|x| (-15..=15).map(move |y| [x, y])).filter(|[x, y]| x * x + y * y <= 225).collect();
            let middle = add(focus, [-40.0, 95.0, 320.0]);
            let sea = |x: i32, y: i32| [(5, -3, 20), (-6, 5, 12), (-2, -8, 6), (7, 7, 5), (-9, -2, 4)].iter().any(|(a, b, r)| (x - a).pow(2) + (y - b).pow(2) < *r);
            w.cells(&disc, middle, [[3.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 3.0]], 1.0, &|[x, y]| if sea(x, y) { MOON_SEA } else { MOON_LIGHT }, &|_| ([0.0; 3], 1.0));
            w.glows.push((add(middle, [0.0, 0.0, -20.0]), 110.0, [200, 210, 255], 0.26));
            // (Its light on the water: glints along the way from the eye to it, as wide as near.)
            let (near, end) = (shore + 2.0 - eye[2], 300.0 - eye[2]);
            for k in 0..240 {
                let ahead = near * (end / near).powf(rnd(k, 213));
                let x = eye[0] + (middle[0] - eye[0]) * ahead / (middle[2] - eye[2]) + (rnd(k, 214) - 0.5) * 0.12 * ahead;
                let glint = (t * (1.6 + 2.0 * rnd(k, 215)) + 9.0 * rnd(k, 216)).sin();
                if glint > 0.1 {
                    w.speck([x, -0.7, eye[2] + ahead], 0.5 + 0.004 * ahead, [226, 234, 255], glint, true);
                }
            }
            // (Moonstones along the terrace's edge.)
            for i in ((fx - 120.0) / 11.0) as i32..=((fx + 120.0) / 11.0) as i32 {
                let x = i as f32 * 11.0;
                w.boxed([x - 0.4, 0.0, shore - 1.6], [0.8, 0.9, 0.8], MOON_STONE, false);
                w.glows.push(([x, 0.9, shore - 1.2], 4.0, [186, 198, 255], 0.16));
            }
            // (Pillars of pale stone standing in the water, some whole, some broken.)
            for (x, z, n) in scatter([fx - 130.0, fx + 130.0], [shore + 16.0, fz + 130.0], 24.0, 217) {
                if rnd(n, 218) < 0.6 {
                    let high = 5.0 + (10.0 * rnd(n, 219)).floor();
                    w.boxed([x - 1.0, -0.8, z - 1.0], [2.0, high + 0.8, 2.0], PALE, false);
                    if high > 10.0 {
                        w.boxed([x - 1.6, high, z - 1.6], [3.2, 1.0, 3.2], PALE, false);
                    }
                }
            }
        }
        Place::Garden => {
            // (A path of checks between hedges at night, under the moon: roses on the hedges,
            // lanterns along the path, round trees and trees in blossom beyond, fireflies over it.)
            let fz = fz as i32;
            w.floor([-70.0, 70.0], [zs[0].min(fz as f32 - 30.0), fz as f32 + 170.0], 0.0, eye, &|x, z| Some(if x.abs() > 6 { GRASS } else if (x.div_euclid(2) + z.div_euclid(2)).rem_euclid(2) == 0 { PALE } else { STONE }));
            for z in fz - 30..fz + 170 {
                for side in [-1, 1] {
                    // (A little uneven along its top.)
                    for y in 0..5 + i32::from(hash(z.div_euclid(3), side) % 3 == 0) {
                        for d in 9..12 {
                            w.put([side * d - i32::from(side < 0), y, z], HEDGE);
                        }
                    }
                    let n = hash(z, side);
                    if rnd(n, 111) < 0.45 {
                        w.sprite([side as f32 * 8.8, 1.0 + 3.0 * rnd(n, 112), z as f32], 0.2, &TULIP, &BLOOMS);
                    }
                    if z.rem_euclid(16) == 0 {
                        w.put([side * 7 - i32::from(side < 0), 0, z], LANTERN);
                        w.glows.push(([side as f32 * 7.5, 1.5, z as f32 + 0.5], 8.0, [255, 200, 120], 0.35));
                    }
                }
            }
            for (x, z, n) in scatter([-64.0, 64.0], [fz as f32 - 30.0, fz as f32 + 120.0], 11.0, 117) {
                if x.abs() > 17.0 && rnd(n, 118) < 0.7 {
                    w.tree([x as i32, 0, z as i32], 4 + (rnd(n, 119) * 3.0) as i32, BARK, if n % 3 == 0 { BLOSSOM } else { LEAF }, n);
                }
            }
            for (x, z, n) in scatter([-8.0, 8.0], [fz as f32 - 20.0, fz as f32 + 150.0], 6.0, 113) {
                let at = [x + 2.0 * (t * 0.7 + n as f32).sin(), 2.0 + 8.0 * rnd(n, 114) + (t * 1.3 + n as f32).sin(), z];
                w.speck(at, 0.3, [220, 255, 140], 0.4 + 0.6 * (t * 3.0 + n as f32).sin().abs(), true);
            }
        }
        Place::Sea => {
            // (The sea floor: sand, coral and kelp swaying; a heart hanging on a line from above;
            // fish swimming by, bubbles rising.)
            w.floor(xs, [zs[0], fz + 130.0], 0.0, eye, &|x, z| Some(if hash(x, z) % 23 == 0 { STONE } else { SAND }));
            for (x, z, n) in scatter([fx - 70.0, fx + 70.0], [fz + 6.0, fz + 90.0], 7.0, 115) {
                if rnd(n, 116) < 0.35 {
                    for y in 0..1 + (rnd(n, 117) * 4.0) as i32 {
                        w.put([x as i32, y, z as i32], CORAL[n % 4]);
                    }
                } else if rnd(n, 118) < 0.4 {
                    for y in 0..10 {
                        let sway = (t * 1.1 + y as f32 * 0.4 + n as f32).sin() * 0.12 * y as f32;
                        w.boxed([x + sway, y as f32, z], [0.8, 1.0, 0.8], KELP, false);
                    }
                }
            }
            let swing = 0.07 * (t * 0.9).sin();
            let top = add(focus, [3.0, 52.0, 16.0]);
            let hang = add(top, [40.0 * swing, -40.0, 0.0]);
            for k in 0..40 {
                w.boxed(lerp(top, hang, k as f32 / 40.0), [0.25, 1.0, 0.25], PALE, false);
            }
            heart(w, add(hang, [0.0, -6.5, 0.0]), 0.9 * (1.0 + 0.05 * kick), 2.0);
            for k in 0..10 {
                let x = (t * (2.0 + 2.0 * rnd(k, 119)) + 120.0 * rnd(k, 120)).rem_euclid(120.0) - 60.0;
                let way = if k % 2 == 0 { 1.0 } else { -1.0 };
                let at = add(focus, [-x * way, 2.0 + 16.0 * rnd(k, 121), 10.0 + 30.0 * rnd(k, 122)]);
                w.sprites.push(Sprite { at, across: [0.45 * way, 0.0, 0.0], up: [0.0, 0.45, 0.0], rows: &FISH, colours: &BLOOMS, lit: false });
            }
            for k in 0..60 {
                let y = (t * 3.0 + 40.0 * rnd(k, 123)).rem_euclid(40.0);
                w.speck(add(focus, [(rnd(k, 124) - 0.5) * 60.0 + (t * 2.0 + k as f32).sin() * 0.5, y - 6.0, (rnd(k, 125) - 0.4) * 30.0]), 0.4, [210, 240, 255], 0.55, false);
            }
        }
        Place::Forest => {
            // (A clearing in a wood at night, a path through it lit by lanterns, the words standing
            // in it: great trees behind it with broad dark crowns, pale birches and pines among
            // them, the trees further off lost in the mist; moss, fallen leaves, ferns, rocks and
            // mushrooms on the ground, some of them glowing, fireflies over all of it. Nothing of
            // it moves with the eye.)
            let path = |x: f32| -6.0 + 1.6 * (x * 0.07).sin() + 0.8 * (x * 0.19 + 1.0).sin();
            let patch = |x: f32, z: f32| (x * 0.11 + 1.8 * (z * 0.07).sin()).sin() + (z * 0.13 + 0.03 * x).sin();
            let open = |x: f32, z: f32| (z - path(x)).abs() > 3.0;
            w.floor([fx - 110.0, fx + 110.0], zs, 0.0, eye, &|x, z| {
                let (xf, zf) = (x as f32 + 0.5, z as f32 + 0.5);
                let (off, n) = ((zf - path(xf)).abs(), patch(xf, zf));
                Some(if off < 1.3 || off < 2.0 && hash(x, z) % 3 == 0 {
                    PATH
                } else if n > 0.9 {
                    MOSSY
                } else {
                    GRASS
                })
            });
            // (The trees: none in the clearing.)
            for (x, z, n) in scatter([fx - 150.0, fx + 150.0], [9.0, 170.0], 9.0, 126) {
                let ahead = z - eye[2];
                if rnd(n, 127) < 0.12 || ahead > 165.0 || (x - eye[0]).abs() > ahead + 12.0 {
                    continue;
                }
                let foot = [x.floor() as i32, 0, z.floor() as i32];
                match n % 8 {
                    _ if ahead > 70.0 => far_tree(w, foot, n),
                    0 | 1 => w.tree(foot, 7 + (rnd(n, 132) * 4.0) as i32, BIRCH, NIGHT_LEAF, n),
                    2 if z > 30.0 => w.pine(foot, 13 + (rnd(n, 132) * 5.0) as i32, BARK, PINE),
                    _ => oak(w, foot, n),
                }
                // (Glowing mushrooms in the moss at the foot of some.)
                if n % 3 == 0 {
                    for k in 0..3 {
                        let at = [x + 2.6 * (rnd(n + k, 141) - 0.3), 0.0, z - 1.2 - 1.6 * rnd(n + k, 142)];
                        w.sprite(at, 0.16, &GLOW_SHROOM, &GLOW_SHROOMS);
                        w.sprites.last_mut().expect("just put").lit = true;
                    }
                    w.glows.push(([x + 0.8, 0.6, z - 2.0], 3.4, [110, 220, 255], 0.3));
                }
            }
            // (Lanterns on posts along the path, on either side of it by turns.)
            for k in ((fx - 120.0) / 14.0).floor() as i32..=((fx + 120.0) / 14.0).ceil() as i32 {
                let x = 14.0 * k as f32 + 3.0;
                let z = if k % 2 == 0 { path(x) - 3.2 } else { 6.5 };
                w.boxed([x - 0.15, 0.0, z - 0.15], [0.3, 2.4, 0.3], BARK, false);
                w.boxed([x - 0.4, 2.4, z - 0.4], [0.8, 0.12, 0.8], COAL, false);
                w.boxed([x - 0.32, 2.52, z - 0.32], [0.64, 0.7, 0.64], LANTERN, false);
                w.boxed([x - 0.45, 3.22, z - 0.45], [0.9, 0.16, 0.9], COAL, false);
                w.glows.push(([x, 2.9, z], 7.5, [255, 178, 96], 0.42 + 0.06 * (t * 7.0 + k as f32).sin()));
            }
            // (Logs fallen in the wood, moss on them; rocks and bushes at its edge.)
            for (x, z, n) in scatter([fx - 100.0, fx + 100.0], [10.0, 110.0], 26.0, 135) {
                let long = 5.0 + (6.0 * rnd(n, 136)).floor();
                let size = if n % 2 == 0 { [long, 1.0, 1.0] } else { [1.0, 1.0, long] };
                w.boxed([x.floor(), 0.0, z.floor()], size, BARK, false);
                w.boxed([x.floor(), 1.0, z.floor()], [size[0], 0.2, size[2]], MOSSY, false);
            }
            for (x, z, n) in scatter([fx - 90.0, fx + 90.0], [9.0, 60.0], 11.0, 143) {
                let (i, j) = (x as i32, z as i32);
                if rnd(n, 144) < 0.45 {
                    continue;
                }
                for (di, dy, dj) in [(0, 0, 0), (1, 0, 0), (0, 0, 1), (0, 1, 0), (1, 0, 1)].into_iter().take(1 + n % 5) {
                    w.put([i + di, dy, j + dj], if n % 3 == 0 { LEAF } else if rnd(n ^ hash(di, dj + 5 * dy), 145) < 0.4 { MOSSY } else { STONE });
                }
            }
            // (Ferns, grass, flowers and mushrooms near enough to be seen.)
            for (x, z, n) in scatter([fx - 70.0, fx + 70.0], [zs[0], 50.0], 3.2, 137) {
                if far([x, 0.0, z], eye) > 80.0 || !open(x, z) || (-1.0..2.5).contains(&z) {
                    continue;
                }
                match n % 9 {
                    0 | 1 => w.sprite([x, 0.0, z], 0.22, &FERN, &BLOOMS),
                    2 => w.sprite([x, 0.0, z], 0.16, &MUSHROOM, &BLOOMS),
                    3 => w.sprite([x, 0.0, z], 0.15, &FLOWER, &NIGHT_BLOOMS),
                    _ => w.sprite([x, 0.0, z], 0.2, &TUFT, &BLOOMS),
                }
            }
            for k in 0..70 {
                let at = [fx - 50.0 + rnd(k, 128) * 100.0 + (t * 0.6 + k as f32).sin() * 2.0, 0.8 + 11.0 * rnd(k, 129) + (t * 0.9 + k as f32).cos() * 1.5, -14.0 + rnd(k, 130) * 50.0];
                w.speck(at, 0.24, [220, 255, 150], 0.4 + 0.6 * (t * 2.0 + k as f32 * 1.7).sin().abs(), true);
            }
        }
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

/// A tree far off in the mist, in a few boxes: a birch's or an oak's.
fn far_tree(w: &mut World, [x, y, z]: [i32; 3], n: usize) {
    let (x, y, z) = (x as f32, y as f32, z as f32);
    let (high, r) = ((9.0 + 8.0 * rnd(n, 132)).floor(), 3.5 + (n % 3) as f32);
    let (bark, thick) = if n % 8 < 2 { (BIRCH, 1.0) } else { (BARK, 2.0) };
    w.boxed([x, y, z], [thick, high, thick], bark, false);
    let [cx, cz] = [x + thick / 2.0, z + thick / 2.0];
    w.boxed([cx - r, y + high, cz - r], [2.0 * r, 3.0, 2.0 * r], NIGHT_LEAF, false);
    w.boxed([cx - r + 1.0, y + high + 3.0, cz - r + 1.0], [2.0 * r - 2.0, 1.5, 2.0 * r - 2.0], NIGHT_LEAF, false);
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

/// The fairy, `size` blocks to a pixel of her: a pink dress, golden hair with a wreath, and four
/// great wings that beat slowly.
fn fairy(w: &mut World, at: V3, t: f32, size: f32) {
    let wave = 0.4 * (t * 2.3).sin();
    let wreath = (0..8).map(|k| {
        let a = k as f32 / 8.0 * TAU;
        ([-0.25 + 1.45 * a.cos(), 8.2, -0.05 + 1.45 * a.sin()], [0.5, 0.5, 0.5], if k % 2 == 0 { DRESS } else { LEAF })
    });
    let body = [
        ([-0.9, 0.0, -0.4], [0.7, 2.2, 0.8], SKIN),
        ([0.2, 0.0, -0.4], [0.7, 2.2, 0.8], SKIN),
        ([-0.95, -0.3, -0.5], [0.8, 0.4, 1.0], SHOE),
        ([0.15, -0.3, -0.5], [0.8, 0.4, 1.0], SHOE),
        ([-1.6, 1.8, -0.9], [3.2, 1.8, 1.8], DRESS),
        ([-1.2, 3.6, -0.7], [2.4, 2.0, 1.4], DRESS),
        ([-2.0, 3.0 + wave, -0.4], [0.7, 2.5, 0.8], SKIN),
        ([1.3, 3.0 - wave, -0.4], [0.7, 2.5, 0.8], SKIN),
        ([-1.2, 5.6, -1.2], [2.4, 2.4, 2.4], SKIN),
        ([-0.75, 6.6, -1.3], [0.4, 0.5, 0.1], EYES),
        ([0.35, 6.6, -1.3], [0.4, 0.5, 0.1], EYES),
        ([-1.4, 7.6, -1.4], [2.8, 0.8, 2.9], HAIR),
        ([-1.4, 4.2, 0.2], [2.8, 3.5, 1.3], HAIR),
    ];
    for (from, dims, block) in body.into_iter().chain(wreath) {
        w.boxed(add(at, times(from, size)), times(dims, size), block, false);
    }
    // (The wings sweep back as they beat: an upper and a lower one to each side, the same picture
    // laid the other way on the left.)
    let beat = 0.35 + 0.3 * (t * 3.1).sin();
    for side in [1.0, -1.0] {
        let across = times([side * beat.cos(), 0.0, beat.sin()], 0.55 * size);
        let root = add(at, times([side * 0.4, 4.6, 0.6], size));
        for (rows, by) in [(&WING_HIGH[..], 3.0), (&WING_LOW[..], -1.9)] {
            let middle = add(add(root, times(across, rows[0].len() as f32 / 2.0)), [0.0, by * size, 0.0]);
            w.sprites.push(Sprite { at: middle, across, up: [0.0, 0.55 * size, 0.0], rows, colours: &WING, lit: true });
        }
    }
    w.glows.push((add(at, times([0.0, 5.0, 1.0], size)), 12.0 * size, [255, 190, 240], 0.26));
}

/// Sparkles drifting about `at`, `reach` blocks round it.
fn sparks(w: &mut World, at: V3, t: f32, n: usize, reach: f32) {
    for k in 0..n {
        let p = add(at, [(rnd(k, 132) - 0.5) * reach * 2.0 + (t * 0.7 + k as f32).sin(), (rnd(k, 133) - 0.5) * reach + (t * 0.5 + k as f32).cos(), (rnd(k, 134) - 0.5) * reach]);
        let on = (t * (1.5 + 2.0 * rnd(k, 135)) + k as f32).sin().max(0.0);
        w.speck(p, 0.3, if k % 3 == 0 { [255, 200, 240] } else { [255, 250, 230] }, on, true);
    }
}

/// Grassland about `focus`, as the eye at `eye` sees it at `t`: a river winding across it behind
/// the words, sand on its banks and a light glinting on it, paths crossing it on bridges of
/// planks, low mounds and boulders beyond it, bushes, trees of the kinds `trees` names (bark,
/// leaves, whether a pine) by turns, flowers, `strewn` here and there in the grass, and hills far
/// off. Everything stands where it is in the world, wherever the eye goes.
fn land(w: &mut World, focus: V3, eye: V3, t: f32, trees: &[(Block, Block, bool)], strewn: Block) {
    let [fx, _, fz] = focus;
    let river = |x: f32| fz + 36.0 + 7.0 * (x * 0.045).sin() + 3.0 * (x * 0.11 + 1.0).sin();
    // (A path every ninety blocks, from the front to the back, crossing the river.)
    let path = |x: f32, z: f32| {
        let k = ((x - 25.0) / 90.0).round();
        (x - 90.0 * k - 25.0 - 5.0 * (z * 0.05 + k).sin()).abs()
    };
    let free = |x: f32, z: f32, room: f32| (z - river(x)).abs() > 4.0 + room && path(x, z) > 1.5 + room;
    w.floor([fx - 110.0, fx + 110.0], [fz.min(eye[2]) - 12.0, fz + 180.0], 0.0, eye, &|x, z| {
        let (xf, zf) = (x as f32 + 0.5, z as f32 + 0.5);
        let r = (zf - river(xf)).abs();
        Some(if r < 2.6 {
            WATER
        } else if path(xf, zf) < 1.5 {
            PATH
        } else if r < 4.0 {
            SAND
        } else if hash(x, z) % 23 == 0 {
            strewn
        } else {
            GRASS
        })
    });
    hills(w, focus);
    for k in ((fx - 140.0) / 90.0).round() as i32..=((fx + 140.0) / 90.0).round() as i32 {
        let z = river(90.0 * k as f32 + 25.0);
        let x = 90.0 * k as f32 + 25.0 + 5.0 * (z * 0.05 + k as f32).sin();
        w.boxed([x - 2.0, 0.0, z - 5.0], [4.0, 0.5, 10.0], PLANK, false);
        for (dx, dz) in [(-2.0, -5.0), (1.7, -5.0), (-2.0, 4.7), (1.7, 4.7)] {
            w.boxed([x + dx, 0.5, z + dz], [0.3, 1.2, 0.3], BARK, false);
        }
    }
    // (Light glinting on the water.)
    for k in 0..40 {
        let x = fx + (rnd(k, 171) - 0.5) * 140.0;
        let glint = (t * (1.5 + rnd(k, 172)) + 7.0 * rnd(k, 173)).sin();
        if glint > 0.4 {
            w.speck([x, 0.08, river(x) + (rnd(k, 174) - 0.5) * 4.0], 0.22, [255, 255, 255], glint - 0.4, true);
        }
    }
    // (Low mounds of grass beyond the river, a block to three high.)
    for i in (fx - 90.0) as i32..=(fx + 90.0) as i32 {
        for j in (fz + 46.0) as i32..=(fz + 125.0) as i32 {
            let (x, z) = (i as f32 + 0.5, j as f32 + 0.5);
            let n = (x * 0.09 + 2.0 * (z * 0.05).sin()).sin() + 0.8 * (z * 0.08 + x * 0.03).sin();
            let high = (((n - 0.75) * 2.4).floor() as i32).clamp(0, 3);
            if high > 0 && free(x, z, 2.0) {
                for y in 0..high {
                    w.put([i, y, j], if y + 1 == high { GRASS } else { DIRT });
                }
            }
        }
    }
    // (Boulders, some grown with moss.)
    for (x, z, n) in scatter([fx - 110.0, fx + 110.0], [fz + 16.0, fz + 150.0], 26.0, 175) {
        if rnd(n, 176) < 0.4 && free(x, z, 3.0) {
            let (i, j) = (x as i32, z as i32);
            for (di, dy, dj) in [(0, 0, 0), (1, 0, 0), (0, 0, 1), (1, 0, 1), (0, 1, 0), (1, 1, 1), (-1, 0, 0)].into_iter().take(3 + n % 5) {
                w.put([i + di, dy, j + dj], if rnd(n ^ hash(di, dj + 7 * dy), 177) < 0.35 { MOSSY } else { STONE });
            }
        }
    }
    // (Bushes.)
    for (x, z, n) in scatter([fx - 90.0, fx + 90.0], [fz - 24.0, fz + 130.0], 11.0, 178) {
        if rnd(n, 179) < 0.3 && free(x, z, 1.0) && (z > fz + 12.0 || z < fz - 8.0) {
            let (i, j, leaf) = (x as i32, z as i32, trees[n % trees.len()].1);
            for (di, dy, dj) in [(0, 0, 0), (1, 0, 0), (0, 1, 0), (0, 0, 1)].into_iter().take(1 + n % 4) {
                w.put([i + di, dy, j + dj], leaf);
            }
        }
    }
    // (Trees behind the words, a kind for each by turns.)
    for (x, z, n) in scatter([fx - 130.0, fx + 130.0], [fz + 16.0, fz + 175.0], 15.0, 180) {
        if rnd(n, 181) < 0.55 && free(x, z, 3.0) {
            let (bark, leaf, pine) = trees[n % trees.len()];
            let foot = [x as i32, 0, z as i32];
            if pine {
                w.pine(foot, 6 + (rnd(n, 182) * 4.0) as i32, bark, leaf);
            } else {
                w.tree(foot, 4 + (rnd(n, 182) * 3.0) as i32, bark, leaf, n);
            }
        }
    }
}

/// Hills of grass along the far side of a place, in columns four blocks wide; a side is drawn
/// only where its neighbour is lower.
fn hills(w: &mut World, focus: V3) {
    let high = |i: i32, j: i32| {
        let (x, z) = (i as f32 * 4.0, j as f32 * 4.0);
        let rise = smooth((z - focus[2] - 150.0) / 70.0);
        (rise * (6.0 + 4.0 * (x * 0.031).sin() + 3.0 * (z * 0.043 + x * 0.012).cos() + 2.0 * rnd(hash(i, j), 161))).round()
    };
    for i in ((focus[0] - 220.0) / 4.0) as i32..=((focus[0] + 220.0) / 4.0) as i32 {
        for j in ((focus[2] + 150.0) / 4.0) as i32..=((focus[2] + 300.0) / 4.0) as i32 {
            let h = high(i, j);
            if h >= 1.0 {
                let covered = u8::from(high(i - 1, j) >= h) | u8::from(high(i + 1, j) >= h) << 1 | 1 << 2 | u8::from(high(i, j - 1) >= h) << 4 | u8::from(high(i, j + 1) >= h) << 5;
                w.cubes.push(Cube { at: [i as f32 * 4.0, 0.0, j as f32 * 4.0], edges: [[4.0, 0.0, 0.0], [0.0, h, 0.0], [0.0, 0.0, 4.0]], block: GRASS, alpha: 1.0, covered, cell: None, under: false, rises: true });
            }
        }
    }
}

/// Clouds of blocks drifting high over a place.
fn clouds(w: &mut World, eye: V3, t: f32) {
    let drift = t * 1.5;
    for (x, z, n) in scatter([eye[0] - 300.0 - drift, eye[0] + 300.0 - drift], [eye[2] + 20.0, eye[2] + 460.0], 56.0, 150) {
        if rnd(n, 151) < 0.4 {
            continue;
        }
        let first = w.cubes.len();
        w.boxed([x + drift, 62.0 + 16.0 * rnd(n, 152), z], [14.0 + 26.0 * rnd(n, 153), 4.0, 10.0 + 16.0 * rnd(n, 154)], CLOUD, false);
        for cube in &mut w.cubes[first..] {
            cube.alpha = 0.9;
            cube.rises = false;
        }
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
const MUSHROOM: [&str; 5] = [".rrrr.", "rrwrrw", "rwrrrr", "..ww..", "..ww.."];
const GLOW_SHROOM: [&str; 5] = [".bbb.", "bbwbb", "bbbbb", "..s..", "..s.."];
const QUILL_FEATHER: [&str; 14] = ["......ww", ".....www", "....wwws", "....wwsw", "...wwsww", "...wsww.", "..wwsw..", "..wsww..", ".wwsw...", ".wsw....", ".ws.....", "ws......", "s.......", "s......."];
const FERN: [&str; 6] = ["l..l.l..l", ".l.lsl.l.", "..lslsl..", "l.lsssl.l", ".llsssll.", "...sss..."];
const LITTLE_HEART: [&str; 6] = [".hh.hh.", "hwhhhhh", "hhhhhhh", ".hhhhh.", "..hhh..", "...h..."];
const FISH: [&str; 5] = ["...oooo....", ".oowoowo.oo", "oeowoowoooo", ".oowoowo.oo", "...oooo...."];

/// A quill's feather and its shaft.
const QUILL: [(u8, [u8; 4]); 2] = [(b'w', [246, 242, 232, 255]), (b's', [150, 136, 120, 255])];
/// Mushrooms that glow, and flowers at night.
const GLOW_SHROOMS: [(u8, [u8; 4]); 3] = [(b'b', [110, 214, 255, 255]), (b'w', [224, 250, 255, 255]), (b's', [200, 230, 240, 255])];
const NIGHT_BLOOMS: [(u8, [u8; 4]); 4] = [(b'p', [140, 176, 255, 255]), (b'c', [255, 244, 200, 255]), (b's', [50, 120, 60, 255]), (b'l', [70, 150, 70, 255])];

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
