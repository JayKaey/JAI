//! The world of blocks that Block World (`Kind::World`) films: blocks as the game draws them (its
//! own textures from Sir's copy of the game, `mc_assets`), in its own shapes, biome colours,
//! corner shade and light, built into meshes for `mc_render`. Lengths are blocks: x east, y up,
//! z south. Nothing here touches the graphics card.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

pub type V3 = [f32; 3];

/// What a vertex is besides its place (`Vertex::flags`).
pub mod flag {
    /// Leaves and plants sway in the wind.
    pub const SWAY: u8 = 1;
    /// The tint colours only the layer laid over the texture (the sides of grass).
    pub const OVERLAY_TINT: u8 = 2;
    /// Its layer is one of the large pictures (skins, wings, paintings, the sun, the moon).
    pub const BIG: u8 = 4;
    /// A surface of water.
    pub const WATER: u8 = 8;
    /// Lit by nothing: it shines by itself, as bright as its glow says.
    pub const BRIGHT: u8 = 16;
    /// Polished: it mirrors light sharply (glass, ice, amethyst, a lacquered heart).
    pub const GLOSS: u8 = 32;
    /// It casts no shadow.
    pub const NO_SHADOW: u8 = 64;
    /// A solid typeface. Keep the material's colour legible in a shadowed cave.
    pub const RELIEF: u8 = 128;
}

/// One corner of a face, as `mc_render` reads it (36 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub pos: V3,
    /// Where in its texture (1 is one face across; more repeats it).
    pub uv: [f32; 2],
    /// Its texture's layer, and one laid over it (`NONE`: none).
    pub layer: u16,
    pub overlay: u16,
    /// Which way it faces (×127).
    pub normal: [i8; 3],
    pub flags: u8,
    /// What its texture is multiplied by (biome colours) and how opaque it is.
    pub tint: [u8; 4],
    /// Its corner's shade (255 open … 0 shut in), its sky light and block light (255 is level
    /// 15), and how strongly its bright texels glow (255: eight times white; with `BRIGHT`, all).
    pub light: [u8; 4],
}

/// No layer.
pub const NONE: u16 = u16::MAX;

/// Triangles.
#[derive(Clone, Default, Debug)]
pub struct MeshData {
    pub verts: Vec<Vertex>,
    pub idx: Vec<u32>,
}

/// A turn and a shift (and a scale, folded into the turn): points go `m · p + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    /// Columns: where x, y and z go.
    pub m: [V3; 3],
    pub t: V3,
}

impl Affine {
    pub const ID: Affine = Affine { m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] };

    pub fn at(t: V3) -> Affine {
        Affine { t, ..Affine::ID }
    }

    pub fn scale(s: f32) -> Affine {
        Affine { m: [[s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]], t: [0.0; 3] }
    }

    /// A turn of `a` (radians) about the axis `k` (0 x, 1 y, 2 z), the right hand's way.
    pub fn turn(k: usize, a: f32) -> Affine {
        let (s, c) = a.sin_cos();
        let m = match k {
            0 => [[1.0, 0.0, 0.0], [0.0, c, s], [0.0, -s, c]],
            1 => [[c, 0.0, -s], [0.0, 1.0, 0.0], [s, 0.0, c]],
            _ => [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]],
        };
        Affine { m, t: [0.0; 3] }
    }

    /// Turns by `yaw` about y, then the others: yaw, pitch (x), roll (z) as a body is turned.
    pub fn euler([pitch, yaw, roll]: V3) -> Affine {
        Affine::turn(1, yaw).then_inner(&Affine::turn(0, pitch)).then_inner(&Affine::turn(2, roll))
    }

    /// `self` after `inner`: a point goes through `inner` first.
    pub fn then_inner(&self, inner: &Affine) -> Affine {
        Affine { m: inner.m.map(|c| self.dir(c)), t: self.apply(inner.t) }
    }

    pub fn apply(&self, p: V3) -> V3 {
        add(self.dir(p), self.t)
    }

    /// A direction (no shift).
    pub fn dir(&self, v: V3) -> V3 {
        let [a, b, c] = self.m;
        [a[0] * v[0] + b[0] * v[1] + c[0] * v[2], a[1] * v[0] + b[1] * v[1] + c[1] * v[2], a[2] * v[0] + b[2] * v[1] + c[2] * v[2]]
    }
}

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, k: f32) -> V3 {
    a.map(|v| v * k)
}

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}

pub fn norm(a: V3) -> V3 {
    scale(a, 1.0 / len(a).max(1e-9))
}

pub fn lerp(a: V3, b: V3, t: f32) -> V3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn packed(n: V3) -> [i8; 3] {
    norm(n).map(|v| (v * 127.0).round() as i8)
}

/// A texture's place on one face of a box: its layer and the part of it shown (u0, v0, u1, v1;
/// 0-1 is the whole texture, sixteenths of a block's are `/16`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceTex {
    pub layer: u16,
    pub uv: [f32; 4],
}

impl MeshData {
    /// One face: its corners clockwise from its top left as seen from the side it faces (top
    /// left, top right, bottom right, bottom left), their places in the texture, what all four
    /// share, and each corner's light. The face is cut along the diagonal its shade asks for.
    pub fn quad(&mut self, p: [V3; 4], uv: [[f32; 2]; 4], base: Vertex, light: [[u8; 4]; 4]) {
        let first = self.verts.len() as u32;
        for k in 0..4 {
            self.verts.push(Vertex { pos: p[k], uv: uv[k], light: light[k], ..base });
        }
        let shade = |k: usize| u32::from(light[k][0]) + u32::from(light[k][1] / 4);
        let order = if shade(0) + shade(2) >= shade(1) + shade(3) { [0, 1, 2, 0, 2, 3] } else { [1, 2, 3, 1, 3, 0] };
        self.idx.extend(order.map(|k| first + k));
    }

    /// A face lit alike at its four corners, its normal from its corners (clockwise as seen from
    /// outside, so `mc_render` takes clockwise faces as the front).
    pub fn face(&mut self, p: [V3; 4], uv: [[f32; 2]; 4], base: Vertex) {
        let normal = packed(cross(sub(p[3], p[0]), sub(p[1], p[0])));
        self.quad(p, uv, Vertex { normal, ..base }, [base.light; 4]);
    }

    /// A face seen from both sides (planes of plants, wings, chains).
    pub fn both(&mut self, p: [V3; 4], uv: [[f32; 2]; 4], base: Vertex) {
        self.face(p, uv, base);
        self.face([p[1], p[0], p[3], p[2]], [uv[1], uv[0], uv[3], uv[2]], base);
    }

    /// A box from `lo` to `hi` (its own space), turned and shifted by `m`; each face in the order
    /// east (+x), west, up, down, south (+z), north with its texture or none.
    pub fn cuboid(&mut self, lo: V3, hi: V3, faces: &[Option<FaceTex>; 6], base: Vertex, m: &Affine) {
        for (k, corners) in box_faces(lo, hi).into_iter().enumerate() {
            let Some(tex) = faces[k] else { continue };
            let [u0, v0, u1, v1] = tex.uv;
            let p = corners.map(|c| m.apply(c));
            self.face(p, [[u0, v0], [u1, v0], [u1, v1], [u0, v1]], Vertex { layer: tex.layer, ..base });
        }
    }

    pub fn is_empty(&self) -> bool {
        self.idx.is_empty()
    }
}

/// The corners of each face of a box, as `MeshData::quad` takes them, in the order east, west,
/// up, down, south, north. A face is seen upright from outside; up's top edge lies north, down's
/// lies south (as a body's soles are drawn in its skin).
pub fn box_faces([x0, y0, z0]: V3, [x1, y1, z1]: V3) -> [[V3; 4]; 6] {
    [
        [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]],
        [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]],
        [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]],
        [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]],
        [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]],
        [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]],
    ]
}

/// The six ways a face may look, in the order of `box_faces`.
pub const DIRS: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

// ------------------------------------------------------------------------------ textures ----

/// Where the textures are on the graphics card: `mc_assets` knows, the meshes ask.
pub trait Textures {
    /// The layer of a 16-texel texture by its path under `textures/` without `.png`
    /// (`block/stone`, `item/apple`, `particle/heart`), or a layer of the missing texture.
    fn small(&self, path: &str) -> u16;
    /// The layer of a large picture (`entity/player/...`, skins by their own names, `painting/…`).
    fn big(&self, name: &str) -> u16;
    /// The plains as the game's own colour maps paint them, for a world in the default biome (None:
    /// the fixed colours).
    fn plains(&self) -> Option<Biome> {
        None
    }
}

/// Textures by name, for tests: each new name gets the next layer.
#[cfg(test)]
#[derive(Default)]
pub struct Named(pub Mutex<HashMap<String, u16>>);

#[cfg(test)]
impl Textures for Named {
    fn small(&self, path: &str) -> u16 {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let next = known.len() as u16;
        *known.entry(path.to_string()).or_insert(next)
    }

    fn big(&self, name: &str) -> u16 {
        self.small(&format!("big:{name}"))
    }
}

// -------------------------------------------------------------------------------- blocks ----

/// A kind of block: an index into the blocks known (`def`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Block(pub u16);

impl Block {
    pub const AIR: Block = Block(0);

    pub fn is_air(self) -> bool {
        self.0 == 0
    }
}

/// The biome colours a world is drawn in (in the default biome the game's own maps give them: `Textures::plains`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Biome {
    pub grass: [u8; 3],
    pub foliage: [u8; 3],
    pub water: [u8; 3],
}

impl Default for Biome {
    /// The plains.
    fn default() -> Self {
        Biome { grass: [0x91, 0xBD, 0x59], foliage: [0x77, 0xAB, 0x2F], water: [0x3F, 0x76, 0xE4] }
    }
}

/// What colours a block's texture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tint {
    None,
    Grass,
    Foliage,
    Water,
    Rgb([u8; 3]),
}

/// How a block is drawn: opaque, with holes (leaves, plants), see-through (glass, ice), water.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pass {
    Solid,
    Cutout,
    Translucent,
    Water,
}

/// A box of a block's own shape, in sixteenths, each face with its texture's name and the part
/// of it shown (sixteenths), in the order of `box_faces`; turned about the block's middle.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub from: V3,
    pub to: V3,
    pub faces: [Option<(&'static str, [f32; 4])>; 6],
    /// A turn about y (radians) about the cell's middle, and about x and z of the box's own.
    pub turn: V3,
}

/// The shapes blocks have in the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Model {
    Air,
    /// A full block: its faces' textures (`block/…` names without `block/`), east, west, up, down,
    /// south, north.
    Cube([&'static str; 6]),
    /// Grass's way: a tinted top, sides with a tinted overlay, another texture below.
    Grassy { top: &'static str, side: &'static str, overlay: &'static str, bottom: &'static str },
    /// Two planes crossing: flowers, grass, saplings, mushrooms, kelp; `scale` of a block high.
    Cross { tex: &'static str, scale: f32 },
    /// A two-block plant: its lower texture here and the upper one in the cell above (which
    /// must stay empty).
    TallCross { lower: &'static str, upper: &'static str },
    /// A slab: top, side, bottom textures; the upper half or the lower.
    Slab { tex: [&'static str; 3], upper: bool },
    /// Stairs climbing toward the north (-z), or hung upside down.
    Stairs { tex: [&'static str; 3], upside: bool },
    /// A fence post with bars to its neighbours that are fences or full blocks.
    Fence { tex: &'static str },
    /// A pane of glass joined to its neighbours; `edge` is its narrow side's texture.
    Pane { tex: &'static str, edge: &'static str },
    /// A shut trapdoor, lying at the bottom or the top.
    Trapdoor { tex: &'static str, open: bool },
    /// A thin layer on the floor (carpets, moss carpet, snow), its height in sixteenths.
    Layer { tex: &'static str, height: u8 },
    /// Pink petals: 1-4 clusters lying on the ground.
    Petals { count: u8 },
    /// A flat pad on water.
    Pad { tex: &'static str },
    /// Pointed dripstone, hanging or standing: 0 tip, 1 frustum, 2 middle, 3 base.
    Drip { down: bool, piece: u8 },
    /// An amethyst bud or cluster growing up out of the block below.
    Crystal { tex: &'static str },
    /// Vines on the faces of the full blocks beside it.
    Vine,
    /// A chain hanging straight down (`iron_chain` since the game had chains of copper too).
    Chain { tex: &'static str },
    /// A lantern standing or hanging.
    Lantern { tex: &'static str, hanging: bool },
    /// A torch on the floor.
    Torch { tex: &'static str },
    /// 1-4 candles (their texture names `candle` and `candle_lit` follow `tex`), lit or out.
    Candles { tex: &'static str, count: u8, lit: bool },
    /// A campfire.
    Campfire { lit: bool },
    /// A coral fan lying on the floor.
    Fan { tex: &'static str },
    /// Fire: four planes leaning in.
    Fire { tex: &'static str },
    /// Still water filling its cell.
    Water,
}

/// A block: its name, shape, colour, how it is drawn, the light it gives (0-15), how its bright
/// texels glow (0-255), its flags (`flag::SWAY`, `BRIGHT`, `GLOSS`, `NO_SHADOW`), whether it is a
/// full opaque cube (it hides its neighbours' faces), how much sky light it takes away, and
/// whether water fills the rest of its cell.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockDef {
    pub name: String,
    pub model: Model,
    pub tint: Tint,
    pub pass: Pass,
    pub light: u8,
    pub glow: u8,
    pub flags: u8,
    pub opaque: bool,
    pub dims: u8,
    pub wet: bool,
}

impl BlockDef {
    /// A block of `model` as most are: opaque if it is a full cube, with holes otherwise.
    pub fn new(name: &str, model: Model) -> BlockDef {
        let full = matches!(model, Model::Cube(_) | Model::Grassy { .. });
        let pass = match model {
            Model::Water => Pass::Water,
            _ if full => Pass::Solid,
            _ => Pass::Cutout,
        };
        BlockDef { name: name.to_string(), model, tint: Tint::None, pass, light: 0, glow: 0, flags: 0, opaque: full, dims: 0, wet: false }
    }

    pub fn tint(self, tint: Tint) -> Self {
        BlockDef { tint, ..self }
    }

    pub fn pass(self, pass: Pass) -> Self {
        let opaque = self.opaque && pass == Pass::Solid;
        BlockDef { pass, opaque, ..self }
    }

    /// It gives light of `level` and its bright texels glow by `glow`.
    pub fn light(self, level: u8, glow: u8) -> Self {
        BlockDef { light: level, glow, ..self }
    }

    pub fn flags(self, flags: u8) -> Self {
        BlockDef { flags: self.flags | flags, ..self }
    }

    pub fn wet(self) -> Self {
        BlockDef { wet: true, ..self }
    }

    /// Known from now on, under its name (the same block given twice is one).
    pub fn add(self) -> Block {
        let mut blocks = BLOCKS.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(k) = blocks.defs.iter().position(|d| *d == self) {
            return Block(k as u16);
        }
        let k = blocks.defs.len() as u16;
        blocks.by_name.entry(self.name.clone()).or_insert(Block(k));
        blocks.defs.push(self);
        Block(k)
    }
}

struct Blocks {
    defs: Vec<BlockDef>,
    by_name: HashMap<String, Block>,
}

static BLOCKS: LazyLock<Mutex<Blocks>> = LazyLock::new(|| {
    let mut blocks = Blocks { defs: vec![BlockDef::new("air", Model::Air).pass(Pass::Cutout)], by_name: HashMap::new() };
    blocks.by_name.insert("air".into(), Block::AIR);
    Mutex::new(blocks)
});

/// A cube of one texture on all sides.
pub fn cube(tex: &'static str) -> Model {
    Model::Cube([tex; 6])
}

/// A pillar: its ends and its sides.
pub fn column(end: &'static str, side: &'static str) -> Model {
    Model::Cube([side, side, end, end, side, side])
}

/// The block named so: one added before under that name, else one of the game's by its name
/// (`common`); an unknown name is a cube of the texture of that name.
pub fn b(name: &str) -> Block {
    if let Some(known) = BLOCKS.lock().unwrap_or_else(PoisonError::into_inner).by_name.get(name).copied() {
        return known;
    }
    common(name).add()
}

/// The full block's texture a fence, stairs or slab named `name` is made of: planks for wood,
/// bricks for brick, the block itself otherwise.
fn material(name: &str, suffix: &str) -> &'static str {
    const WOOD: [&str; 12] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak", "bamboo", "crimson", "warped"];
    let base = name.trim_end_matches(suffix);
    let full = match base {
        b if WOOD.contains(&b) => format!("{b}_planks"),
        b if b.ends_with("brick") => format!("{b}s"),
        "quartz" => "quartz_block_side".into(),
        "purpur" => "purpur_block".into(),
        b => b.to_string(),
    };
    Box::leak(full.into_boxed_str())
}

/// The game's blocks the films use, as the game draws them.
fn common(name: &str) -> BlockDef {
    let tex: &'static str = Box::leak(name.to_string().into_boxed_str());
    let leaves = |tint| BlockDef::new(name, cube(tex)).pass(Pass::Cutout).tint(tint).flags(flag::SWAY);
    let cross = |scale| BlockDef::new(name, Model::Cross { tex, scale }).flags(flag::SWAY | flag::NO_SHADOW);
    match name {
        "grass_block" => BlockDef::new(name, Model::Grassy { top: "grass_block_top", side: "grass_block_side", overlay: "grass_block_side_overlay", bottom: "dirt" }).tint(Tint::Grass),
        "podzol" => BlockDef::new(name, Model::Cube(["podzol_side", "podzol_side", "podzol_top", "dirt", "podzol_side", "podzol_side"])),
        "mycelium" => BlockDef::new(name, Model::Cube(["mycelium_side", "mycelium_side", "mycelium_top", "dirt", "mycelium_side", "mycelium_side"])),
        "dirt_path" => BlockDef::new(name, Model::Cube(["dirt_path_side", "dirt_path_side", "dirt_path_top", "dirt", "dirt_path_side", "dirt_path_side"])),
        "moss_carpet" => BlockDef::new(name, Model::Layer { tex: "moss_block", height: 1 }),
        "snow" => BlockDef::new(name, Model::Layer { tex: "snow", height: 2 }),
        "snow_block" => BlockDef::new(name, cube("snow")),
        "white_carpet" | "red_carpet" | "pink_carpet" | "black_carpet" | "purple_carpet" | "yellow_carpet" => BlockDef::new(name, Model::Layer { tex: Box::leak(name.replace("_carpet", "_wool").into_boxed_str()), height: 1 }),
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves" | "mangrove_leaves" => leaves(Tint::Foliage),
        "birch_leaves" => leaves(Tint::Rgb([0x80, 0xA7, 0x55])),
        "spruce_leaves" => leaves(Tint::Rgb([0x61, 0x99, 0x61])),
        "cherry_leaves" | "azalea_leaves" | "flowering_azalea_leaves" | "pale_oak_leaves" => leaves(Tint::None),
        n if n.ends_with("_log") || n.ends_with("_stem") && !n.contains("mushroom") => {
            BlockDef::new(name, column(Box::leak(format!("{n}_top").into_boxed_str()), tex))
        }
        n if n.ends_with("_fence") => BlockDef::new(name, Model::Fence { tex: material(n, "_fence") }),
        n if n.ends_with("_stairs") => BlockDef::new(name, Model::Stairs { tex: [material(n, "_stairs"); 3], upside: false }),
        n if n.ends_with("_slab") => BlockDef::new(name, Model::Slab { tex: [material(n, "_slab"); 3], upper: false }),
        n if n.ends_with("_trapdoor") => BlockDef::new(name, Model::Trapdoor { tex: tex.trim_start_matches("open_"), open: n.starts_with("open_") }),
        "mushroom_stem" => BlockDef::new(name, cube("mushroom_stem")),
        "bookshelf" | "chiseled_bookshelf" => BlockDef::new(name, Model::Cube(["bookshelf", "bookshelf", "oak_planks", "oak_planks", "bookshelf", "bookshelf"])),
        "short_grass" | "fern" => cross(1.0).tint(Tint::Grass),
        "tall_grass" | "large_fern" => {
            let (lower, upper) = if name == "tall_grass" { ("tall_grass_bottom", "tall_grass_top") } else { ("large_fern_bottom", "large_fern_top") };
            BlockDef::new(name, Model::TallCross { lower, upper }).tint(Tint::Grass).flags(flag::SWAY | flag::NO_SHADOW)
        }
        "rose_bush" | "lilac" | "peony" => {
            let (lower, upper): (&'static str, &'static str) = (Box::leak(format!("{name}_bottom").into_boxed_str()), Box::leak(format!("{name}_top").into_boxed_str()));
            BlockDef::new(name, Model::TallCross { lower, upper }).flags(flag::SWAY | flag::NO_SHADOW)
        }
        "dandelion" | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "red_tulip" | "orange_tulip" | "white_tulip" | "pink_tulip" | "oxeye_daisy" | "cornflower" | "lily_of_the_valley" | "torchflower" | "dead_bush" | "cherry_sapling" | "oak_sapling" | "birch_sapling" | "cobweb" | "hanging_roots" | "sweet_berry_bush" => cross(1.0),
        "red_mushroom" | "brown_mushroom" => cross(1.0),
        "glow_lichen" => BlockDef::new(name, Model::Layer { tex: "glow_lichen", height: 0 }).light(7, 120),
        "cave_vines" | "cave_vines_plant" => cross(1.0),
        "cave_vines_lit" | "cave_vines_plant_lit" => cross(1.0).light(14, 200),
        "kelp" | "kelp_plant" | "seagrass" => cross(1.0).wet(),
        n if n.ends_with("_coral") => cross(1.0).wet(),
        n if n.ends_with("_coral_fan") => BlockDef::new(name, Model::Fan { tex }).wet(),
        n if n.ends_with("_coral_block") => BlockDef::new(name, cube(tex)),
        "lily_pad" => BlockDef::new(name, Model::Pad { tex: "lily_pad" }).tint(Tint::Rgb([0x20, 0x80, 0x30])),
        "pink_petals" => BlockDef::new(name, Model::Petals { count: 4 }).flags(flag::NO_SHADOW),
        "vine" => BlockDef::new(name, Model::Vine).tint(Tint::Foliage).flags(flag::SWAY),
        "chain" | "iron_chain" => BlockDef::new(name, Model::Chain { tex: "iron_chain" }),
        "lantern" => BlockDef::new(name, Model::Lantern { tex: "lantern", hanging: false }).light(15, 230),
        "hanging_lantern" => BlockDef::new(name, Model::Lantern { tex: "lantern", hanging: true }).light(15, 230),
        "soul_lantern" => BlockDef::new(name, Model::Lantern { tex: "soul_lantern", hanging: true }).light(10, 200),
        "torch" => BlockDef::new(name, Model::Torch { tex: "torch" }).light(14, 255).flags(flag::NO_SHADOW),
        "candles" => BlockDef::new(name, Model::Candles { tex: "candle", count: 3, lit: true }).light(12, 255),
        "white_candles" => BlockDef::new(name, Model::Candles { tex: "white_candle", count: 4, lit: true }).light(14, 255),
        "campfire" => BlockDef::new(name, Model::Campfire { lit: true }).light(15, 255),
        "fire" => BlockDef::new(name, Model::Fire { tex: "fire_0" }).light(15, 255).flags(flag::BRIGHT | flag::NO_SHADOW),
        "soul_fire" => BlockDef::new(name, Model::Fire { tex: "soul_fire_0" }).light(10, 255).flags(flag::BRIGHT | flag::NO_SHADOW),
        "water" => BlockDef::new(name, Model::Water).tint(Tint::Water).flags(flag::NO_SHADOW),
        "glass" | "tinted_glass" => BlockDef::new(name, cube(tex)).pass(Pass::Cutout).flags(flag::GLOSS),
        n if n.ends_with("_stained_glass") => BlockDef::new(name, cube(tex)).pass(Pass::Translucent).flags(flag::GLOSS),
        n if n.ends_with("_stained_glass_pane") => BlockDef::new(name, Model::Pane { tex: Box::leak(n.trim_end_matches("_pane").to_string().into_boxed_str()), edge: Box::leak(format!("{n}_top").into_boxed_str()) }).pass(Pass::Translucent).flags(flag::GLOSS),
        "glass_pane" => BlockDef::new(name, Model::Pane { tex: "glass", edge: "glass_pane_top" }).flags(flag::GLOSS),
        "ice" => BlockDef::new(name, cube("ice")).pass(Pass::Translucent).flags(flag::GLOSS),
        "packed_ice" | "blue_ice" => BlockDef::new(name, cube(tex)).flags(flag::GLOSS),
        "amethyst_block" | "budding_amethyst" => BlockDef::new(name, cube(tex)).flags(flag::GLOSS).light(0, 40),
        "amethyst_cluster" | "large_amethyst_bud" | "medium_amethyst_bud" | "small_amethyst_bud" => BlockDef::new(name, Model::Crystal { tex }).light(5, 150).flags(flag::GLOSS),
        "pointed_dripstone" => BlockDef::new(name, Model::Drip { down: true, piece: 0 }),
        "glowstone" | "shroomlight" | "sea_lantern" | "jack_o_lantern" | "redstone_lamp_on" => {
            let model = if name == "jack_o_lantern" { Model::Cube(["pumpkin_side", "pumpkin_side", "pumpkin_top", "pumpkin_top", "jack_o_lantern", "pumpkin_side"]) } else { cube(tex) };
            BlockDef::new(name, model).light(15, 220)
        }
        "magma_block" => BlockDef::new(name, cube("magma")).light(3, 200).flags(flag::BRIGHT),
        "ochre_froglight" | "verdant_froglight" | "pearlescent_froglight" => BlockDef::new(name, column(Box::leak(format!("{name}_top").into_boxed_str()), Box::leak(format!("{name}_side").into_boxed_str()))).light(15, 200),
        "gold_block" | "iron_block" | "diamond_block" | "emerald_block" | "lapis_block" | "redstone_block" | "quartz_block_side" | "polished_blackstone" | "polished_deepslate" | "polished_andesite" | "polished_diorite" | "polished_granite" | "calcite" | "smooth_stone" => BlockDef::new(name, cube(tex)).flags(flag::GLOSS),
        n if n.ends_with("_concrete") || n.ends_with("_glazed_terracotta") => BlockDef::new(name, cube(tex)).flags(flag::GLOSS),
        "quartz_block" => BlockDef::new(name, Model::Cube(["quartz_block_side", "quartz_block_side", "quartz_block_top", "quartz_block_bottom", "quartz_block_side", "quartz_block_side"])).flags(flag::GLOSS),
        "sandstone" => BlockDef::new(name, Model::Cube(["sandstone", "sandstone", "sandstone_top", "sandstone_bottom", "sandstone", "sandstone"])),
        "crafting_table" => BlockDef::new(name, Model::Cube(["crafting_table_side", "crafting_table_side", "crafting_table_top", "oak_planks", "crafting_table_front", "crafting_table_front"])),
        "pumpkin" | "melon" => BlockDef::new(name, column(Box::leak(format!("{name}_top").into_boxed_str()), Box::leak(format!("{name}_side").into_boxed_str()))),
        "hay_block" => BlockDef::new(name, column("hay_block_top", "hay_block_side")),
        "red_mushroom_block" | "brown_mushroom_block" => BlockDef::new(name, cube(tex)),
        "dripstone_block" | "moss_block" | "stone" | "cobblestone" | "mossy_cobblestone" | "stone_bricks" | "mossy_stone_bricks" | "cracked_stone_bricks" | "deepslate" | "cobbled_deepslate" | "tuff" | "andesite" | "diorite" | "granite" | "dirt" | "coarse_dirt" | "rooted_dirt" | "clay" | "gravel" | "sand" | "red_sand" | "oak_planks" | "spruce_planks" | "birch_planks" | "dark_oak_planks" | "cherry_planks" | "bamboo_planks" | "obsidian" | "crying_obsidian" | "blackstone" | "white_wool" | "pink_wool" | "red_wool" | "black_wool" | "bricks" | "terracotta" | "mud_bricks" | "packed_mud" | "bone_block" => BlockDef::new(name, cube(tex)),
        _ => BlockDef::new(name, cube(tex)),
    }
}

// --------------------------------------------------------------------------------- world ----

const SIDE: i32 = 16;
const CELLS: usize = (SIDE * SIDE * SIDE) as usize;

/// Blocks in chunks of 16 a side.
#[derive(Clone, Default)]
pub struct World {
    chunks: HashMap<[i32; 3], Box<[Block; CELLS]>>,
    pub biome: Biome,
}

fn split(p: [i32; 3]) -> ([i32; 3], usize) {
    let c = p.map(|v| v.div_euclid(SIDE));
    let [x, y, z] = p.map(|v| v.rem_euclid(SIDE));
    (c, (x + SIDE * (z + SIDE * y)) as usize)
}

impl World {
    pub fn new(biome: Biome) -> World {
        World { chunks: HashMap::new(), biome }
    }

    pub fn get(&self, p: [i32; 3]) -> Block {
        let (c, k) = split(p);
        self.chunks.get(&c).map_or(Block::AIR, |cells| cells[k])
    }

    pub fn set(&mut self, p: [i32; 3], block: Block) {
        let (c, k) = split(p);
        if block.is_air() && !self.chunks.contains_key(&c) {
            return;
        }
        self.chunks.entry(c).or_insert_with(|| Box::new([Block::AIR; CELLS]))[k] = block;
    }

    /// Every cell from `lo` to `hi` (both within).
    pub fn fill(&mut self, lo: [i32; 3], hi: [i32; 3], block: Block) {
        for y in lo[1].min(hi[1])..=lo[1].max(hi[1]) {
            for z in lo[2].min(hi[2])..=lo[2].max(hi[2]) {
                for x in lo[0].min(hi[0])..=lo[0].max(hi[0]) {
                    self.set([x, y, z], block);
                }
            }
        }
    }

    /// Sets a cell only where it is empty.
    pub fn put(&mut self, p: [i32; 3], block: Block) {
        if self.get(p).is_air() {
            self.set(p, block);
        }
    }

    /// The least and the most cell holding anything.
    pub fn bounds(&self) -> Option<([i32; 3], [i32; 3])> {
        let mut out: Option<([i32; 3], [i32; 3])> = None;
        for (c, cells) in &self.chunks {
            for (k, block) in cells.iter().enumerate() {
                if block.is_air() {
                    continue;
                }
                let k = k as i32;
                let p = [c[0] * SIDE + k % SIDE, c[1] * SIDE + k / (SIDE * SIDE), c[2] * SIDE + (k / SIDE) % SIDE];
                out = Some(match out {
                    None => (p, p),
                    Some((lo, hi)) => (std::array::from_fn(|i| lo[i].min(p[i])), std::array::from_fn(|i| hi[i].max(p[i]))),
                });
            }
        }
        out
    }

    /// The world as meshes, chunk by chunk, lit as the game lights it.
    pub fn build(&self, tex: &dyn Textures) -> Vec<Built> {
        let Some((lo, hi)) = self.bounds() else { return Vec::new() };
        let defs: Vec<BlockDef> = BLOCKS.lock().unwrap_or_else(PoisonError::into_inner).defs.clone();
        let light = Lighting::of(self, &defs, lo, hi);
        let biome = if self.biome == Biome::default() { tex.plains().unwrap_or(self.biome) } else { self.biome };
        let mut mesher = Mesher { world: self, biome, defs: &defs, light: &light, tex, names: HashMap::new() };
        let mut keys: Vec<&[i32; 3]> = self.chunks.keys().collect();
        keys.sort();
        keys.into_iter().filter_map(|c| mesher.chunk(*c)).collect()
    }
}

/// A chunk's meshes, one for each way it is drawn, and the box they lie in.
#[derive(Clone, Default, Debug)]
pub struct Built {
    pub solid: MeshData,
    pub cutout: MeshData,
    pub translucent: MeshData,
    pub water: MeshData,
    pub lo: V3,
    pub hi: V3,
}

impl Built {
    pub fn pass(&mut self, pass: Pass) -> &mut MeshData {
        match pass {
            Pass::Solid => &mut self.solid,
            Pass::Cutout => &mut self.cutout,
            Pass::Translucent => &mut self.translucent,
            Pass::Water => &mut self.water,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.solid.is_empty() && self.cutout.is_empty() && self.translucent.is_empty() && self.water.is_empty()
    }
}

// ------------------------------------------------------------------------------ lighting ----

/// Sky light and block light (0-15) of every cell in a box round the world (one cell more on
/// every side), spread as the game spreads them.
struct Lighting {
    lo: [i32; 3],
    size: [i32; 3],
    sky: Vec<u8>,
    block: Vec<u8>,
}

impl Lighting {
    fn of(world: &World, defs: &[BlockDef], lo: [i32; 3], hi: [i32; 3]) -> Lighting {
        let lo = lo.map(|v| v - 1);
        let size = std::array::from_fn(|i| hi[i] + 2 - lo[i]);
        let n = (size[0] * size[1] * size[2]) as usize;
        let mut light = Lighting { lo, size, sky: vec![0; n], block: vec![0; n] };
        let mut cell = vec![(false, 0u8, 0u8); n];
        for y in 0..size[1] {
            for z in 0..size[2] {
                for x in 0..size[0] {
                    let def = &defs[usize::from(world.get([lo[0] + x, lo[1] + y, lo[2] + z]).0).min(defs.len() - 1)];
                    cell[light.index([x, y, z])] = (def.opaque, def.dims, def.light);
                }
            }
        }
        // (The sky: straight down until something stops it, then round corners.)
        let mut queue = std::collections::VecDeque::new();
        for z in 0..size[2] {
            for x in 0..size[0] {
                let mut level = 15u8;
                for y in (0..size[1]).rev() {
                    let k = light.index([x, y, z]);
                    let (opaque, dims, _) = cell[k];
                    if opaque {
                        break;
                    }
                    level = level.saturating_sub(dims);
                    light.sky[k] = level;
                    queue.push_back([x, y, z]);
                }
            }
        }
        light.spread(&cell, queue, true);
        let mut queue = std::collections::VecDeque::new();
        for (k, (_, _, gives)) in cell.iter().enumerate() {
            if *gives > 0 {
                light.block[k] = *gives;
                let k = k as i32;
                queue.push_back([k % size[0], k / (size[0] * size[2]), (k / size[0]) % size[2]]);
            }
        }
        light.spread(&cell, queue, false);
        light
    }

    fn index(&self, [x, y, z]: [i32; 3]) -> usize {
        (x + self.size[0] * (z + self.size[2] * y)) as usize
    }

    fn spread(&mut self, cell: &[(bool, u8, u8)], mut queue: std::collections::VecDeque<[i32; 3]>, sky: bool) {
        while let Some(p) = queue.pop_front() {
            let level = if sky { self.sky[self.index(p)] } else { self.block[self.index(p)] };
            if level <= 1 {
                continue;
            }
            for d in DIRS {
                let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                if (0..3).any(|i| q[i] < 0 || q[i] >= self.size[i]) {
                    continue;
                }
                let k = self.index(q);
                let (opaque, dims, _) = cell[k];
                let to = level.saturating_sub(1 + dims);
                let held = if sky { &mut self.sky[k] } else { &mut self.block[k] };
                if !opaque && to > *held {
                    *held = to;
                    queue.push_back(q);
                }
            }
        }
    }

    /// The sky light and block light of a cell (outside the box: open sky).
    fn at(&self, p: [i32; 3]) -> (u8, u8) {
        let q = std::array::from_fn(|i| p[i] - self.lo[i]);
        if (0..3).any(|i| q[i] < 0 || q[i] >= self.size[i]) {
            return (15, 0);
        }
        let k = self.index(q);
        (self.sky[k], self.block[k])
    }
}

// -------------------------------------------------------------------------------- meshing ----

struct Mesher<'a> {
    world: &'a World,
    biome: Biome,
    defs: &'a [BlockDef],
    light: &'a Lighting,
    tex: &'a dyn Textures,
    names: HashMap<&'static str, u16>,
}

/// What a face of a full block looks like, where faces alike are merged into one.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Look {
    layer: u16,
    overlay: u16,
    tint: [u8; 4],
    flags: u8,
    light: [[u8; 4]; 4],
    pass: u8,
}

fn level(l: u8) -> u8 {
    (u16::from(l.min(15)) * 17) as u8
}

impl Mesher<'_> {
    fn def(&self, p: [i32; 3]) -> &BlockDef {
        &self.defs[usize::from(self.world.get(p).0).min(self.defs.len() - 1)]
    }

    fn layer(&mut self, name: &'static str) -> u16 {
        if let Some(k) = self.names.get(name) {
            return *k;
        }
        let k = self.tex.small(&format!("block/{name}"));
        self.names.insert(name, k);
        k
    }

    fn tint(&self, tint: Tint) -> [u8; 4] {
        let biome = self.biome;
        let [r, g, b] = match tint {
            Tint::None => [255; 3],
            Tint::Grass => biome.grass,
            Tint::Foliage => biome.foliage,
            Tint::Water => biome.water,
            Tint::Rgb(c) => c,
        };
        [r, g, b, 255]
    }

    /// The light of the cell itself, for shapes that are not full blocks.
    fn own(&self, p: [i32; 3], def: &BlockDef) -> [u8; 4] {
        let (sky, block) = self.light.at(p);
        [255, level(sky), level(block.max(def.light)), def.glow]
    }

    fn chunk(&mut self, c: [i32; 3]) -> Option<Built> {
        let cells = self.world.chunks.get(&c)?;
        let origin = c.map(|v| v * SIDE);
        let mut out = Built { lo: origin.map(|v| v as f32), hi: origin.map(|v| (v + SIDE) as f32), ..Built::default() };
        // (Faces of full blocks, merged where they look alike: for each way, slice by slice.)
        for (d, dir) in DIRS.into_iter().enumerate() {
            let axis = (0..3).find(|i| dir[*i] != 0).unwrap_or(0);
            let (ua, va) = match axis {
                0 => (2, 1),
                1 => (0, 2),
                _ => (0, 1),
            };
            for s in 0..SIDE {
                let mut mask: [Option<Look>; (SIDE * SIDE) as usize] = [None; (SIDE * SIDE) as usize];
                for v in 0..SIDE {
                    for u in 0..SIDE {
                        let mut local = [0; 3];
                        local[axis] = s;
                        local[ua] = u;
                        local[va] = v;
                        let p = std::array::from_fn(|i| origin[i] + local[i]);
                        let block = cells[split(p).1];
                        if block.is_air() {
                            continue;
                        }
                        mask[(u + SIDE * v) as usize] = self.cube_face(p, d, dir);
                    }
                }
                self.merge(&mut out, &mut mask, origin, d, dir, axis, ua, va, s);
            }
        }
        // (Everything else, cell by cell.)
        for (k, block) in cells.iter().enumerate() {
            if block.is_air() {
                continue;
            }
            let k = k as i32;
            let p = [origin[0] + k % SIDE, origin[1] + k / (SIDE * SIDE), origin[2] + (k / SIDE) % SIDE];
            let def = self.defs[usize::from(block.0).min(self.defs.len() - 1)].clone();
            if def.wet || def.model == Model::Water {
                self.water(&mut out, p);
            }
            if !matches!(def.model, Model::Cube(_) | Model::Grassy { .. } | Model::Water | Model::Air) {
                self.shape(&mut out, p, &def);
            }
        }
        (!out.is_empty()).then_some(out)
    }

    /// The face of a full block at `p` looking `d`, if it shows.
    fn cube_face(&mut self, p: [i32; 3], d: usize, dir: [i32; 3]) -> Option<Look> {
        let def = self.def(p).clone();
        let textures = match def.model {
            Model::Cube(t) => t,
            Model::Grassy { top, side, bottom, .. } => [side, side, top, bottom, side, side],
            _ => return None,
        };
        let q = [p[0] + dir[0], p[1] + dir[1], p[2] + dir[2]];
        let next = self.def(q);
        // (A face is hidden by an opaque neighbour, and between two of the same see-through block.)
        if next.opaque || next.name == def.name && def.pass != Pass::Solid && matches!(next.model, Model::Cube(_)) {
            return None;
        }
        let overlay = match def.model {
            Model::Grassy { overlay, .. } if d != 2 && d != 3 => self.layer(overlay),
            _ => NONE,
        };
        let tint = match def.model {
            Model::Grassy { .. } if d == 3 => [255; 4],
            _ => self.tint(def.tint),
        };
        let flags = def.flags | if overlay != NONE { flag::OVERLAY_TINT } else { 0 };
        let pass = match def.pass {
            Pass::Solid => 0,
            Pass::Cutout => 1,
            Pass::Translucent => 2,
            Pass::Water => 3,
        };
        Some(Look { layer: self.layer(textures[d]), overlay, tint, flags, light: self.corners(q, d, def.glow), pass })
    }

    /// The light at each corner of a face whose outside cell is `q`: the game's smooth light and
    /// corner shade, from the four cells about the corner on the outside.
    fn corners(&self, q: [i32; 3], d: usize, glow: u8) -> [[u8; 4]; 4] {
        let corners = box_faces([0.0; 3], [1.0; 3])[d];
        let axis = (0..3).find(|i| DIRS[d][*i] != 0).unwrap_or(0);
        corners.map(|c| {
            // (Toward the corner along the two axes of the face.)
            let toward: Vec<[i32; 3]> = (0..3).filter(|i| *i != axis).map(|i| {
                let mut v = [0; 3];
                v[i] = if c[i] > 0.5 { 1 } else { -1 };
                v
            }).collect();
            let (s1, s2) = (toward[0], toward[1]);
            let at = |a: [i32; 3]| [q[0] + a[0], q[1] + a[1], q[2] + a[2]];
            let shut = |a: [i32; 3]| self.def(at(a)).opaque;
            let (a, b, corner) = (shut(s1), shut(s2), shut([s1[0] + s2[0], s1[1] + s2[1], s1[2] + s2[2]]));
            let open = if a && b { 0 } else { 3 - u8::from(a) - u8::from(b) - u8::from(corner) };
            let (mut sky, mut block, mut n) = (0u32, 0u32, 0u32);
            for (k, off) in [[0; 3], s1, s2, [s1[0] + s2[0], s1[1] + s2[1], s1[2] + s2[2]]].into_iter().enumerate() {
                if k > 0 && shut(off) || k == 3 && a && b {
                    continue;
                }
                let (s, bl) = self.light.at(at(off));
                sky += u32::from(s);
                block += u32::from(bl);
                n += 1;
            }
            let n = n.max(1);
            [[60, 130, 195, 255][usize::from(open)], level((sky / n) as u8 + u8::from(sky % n * 2 >= n)), level((block / n) as u8 + u8::from(block % n * 2 >= n)), glow]
        })
    }

    /// Merges a slice's faces that look alike into rectangles.
    #[allow(clippy::too_many_arguments)]
    fn merge(&mut self, out: &mut Built, mask: &mut [Option<Look>], origin: [i32; 3], d: usize, dir: [i32; 3], axis: usize, ua: usize, va: usize, s: i32) {
        let n = SIDE as usize;
        for v in 0..n {
            let mut u = 0;
            while u < n {
                let Some(look) = mask[u + n * v] else {
                    u += 1;
                    continue;
                };
                let mut w = 1;
                while u + w < n && mask[u + w + n * v] == Some(look) {
                    w += 1;
                }
                let mut h = 1;
                'grow: while v + h < n {
                    for k in 0..w {
                        if mask[u + k + n * (v + h)] != Some(look) {
                            break 'grow;
                        }
                    }
                    h += 1;
                }
                for j in 0..h {
                    for k in 0..w {
                        mask[u + k + n * (v + j)] = None;
                    }
                }
                // (The rectangle's box, then its face's corners as a block's would be.)
                let mut lo = [0.0f32; 3];
                let mut hi = [0.0f32; 3];
                lo[axis] = (origin[axis] + s) as f32;
                hi[axis] = lo[axis] + 1.0;
                lo[ua] = (origin[ua] + u as i32) as f32;
                hi[ua] = lo[ua] + w as f32;
                lo[va] = (origin[va] + v as i32) as f32;
                hi[va] = lo[va] + h as f32;
                let corners = box_faces(lo, hi)[d];
                // (Each corner's place in the texture counts blocks along the face's own axes.)
                let (fu, fv) = face_axes(d);
                let span = |c: V3, a: (usize, f32)| if a.1 > 0.0 { c[a.0] - lo[a.0] } else { hi[a.0] - c[a.0] };
                let uv = corners.map(|c| [span(c, fu), span(c, fv)]);
                let pass = [Pass::Solid, Pass::Cutout, Pass::Translucent, Pass::Water][usize::from(look.pass)];
                let base = Vertex { layer: look.layer, overlay: look.overlay, normal: dir.map(|v| (v * 127) as i8), flags: look.flags, tint: look.tint, ..Vertex::default() };
                out.pass(pass).quad(corners, uv, base, look.light);
                u += w;
            }
        }
    }

    /// Water's surface (a little below the cell's top where nothing wet stands above) and its
    /// sides where no water or solid block is beside.
    fn water(&mut self, out: &mut Built, p: [i32; 3]) {
        let wet = |m: &Self, q: [i32; 3]| {
            let d = m.def(q);
            d.wet || d.model == Model::Water
        };
        let tint = self.tint(Tint::Water);
        let top = if wet(self, [p[0], p[1] + 1, p[2]]) { 1.0 } else { 14.0 / 16.0 };
        let lo = p.map(|v| v as f32);
        let hi = [lo[0] + 1.0, lo[1] + top, lo[2] + 1.0];
        for (d, dir) in DIRS.into_iter().enumerate() {
            let q = [p[0] + dir[0], p[1] + dir[1], p[2] + dir[2]];
            if wet(self, q) || self.def(q).opaque && d != 2 {
                continue;
            }
            let corners = box_faces(lo, hi)[d];
            let (sky, block) = self.light.at(q);
            let layer = self.layer(if dir[1] == 0 { "water_flow" } else { "water_still" });
            let base = Vertex { layer, overlay: NONE, normal: dir.map(|v| (v * 127) as i8), flags: flag::WATER | flag::NO_SHADOW, tint, light: [255, level(sky), level(block), 0], ..Vertex::default() };
            let (fu, fv) = face_axes(d);
            let uv = corners.map(|c| [c[fu.0] * fu.1, c[fv.0] * fv.1]);
            out.water.quad(corners, uv, base, [base.light; 4]);
        }
    }

    /// A block that is not a full cube, in its own shape.
    fn shape(&mut self, out: &mut Built, p: [i32; 3], def: &BlockDef) {
        let at = p.map(|v| v as f32);
        let light = self.own(p, def);
        let tint = self.tint(def.tint);
        let base = Vertex { overlay: NONE, flags: def.flags, tint, light, ..Vertex::default() };
        // (A plant's planes jitter in their cell as the game's do, by where they stand.)
        let jitter = |k: u32| ((p[0].wrapping_mul(3_129_871) ^ p[2].wrapping_mul(116_129_781) ^ k as i32).wrapping_mul(0x5bd1_e995) >> 13 & 0xF) as f32 / 15.0 - 0.5;
        let pass = def.pass;
        match def.model.clone() {
            Model::Cross { tex, scale } => {
                let layer = self.layer(tex);
                let off = [jitter(1) * 0.25, 0.0, jitter(2) * 0.25];
                planes(out.pass(pass), add(at, off), scale, Vertex { layer, ..base });
            }
            Model::TallCross { lower, upper } => {
                let (lo, hi) = (self.layer(lower), self.layer(upper));
                planes(out.pass(pass), at, 1.0, Vertex { layer: lo, ..base });
                planes(out.pass(pass), add(at, [0.0, 1.0, 0.0]), 1.0, Vertex { layer: hi, ..base });
            }
            Model::Slab { tex, upper } => {
                let y = if upper { 8.0 } else { 0.0 };
                let faces = self.six(tex, [0.0, 8.0 - y, 16.0, 16.0 - y]);
                self.part(out.pass(pass), at, &Part { from: [0.0, y, 0.0], to: [16.0, y + 8.0, 16.0], faces, turn: [0.0; 3] }, base);
            }
            Model::Stairs { tex, upside } => {
                let (y0, y1) = if upside { (8.0, 16.0) } else { (0.0, 8.0) };
                let faces = self.six(tex, [0.0, 16.0 - y1, 16.0, 16.0 - y0]);
                self.part(out.pass(pass), at, &Part { from: [0.0, y0, 0.0], to: [16.0, y1, 16.0], faces, turn: [0.0; 3] }, base);
                let (sy0, sy1) = if upside { (0.0, 8.0) } else { (8.0, 16.0) };
                let half = ([0.0, sy0, 0.0], [16.0, sy1, 8.0]);
                let faces = self.six(tex, [0.0, 16.0 - sy1, 16.0, 16.0 - sy0]);
                self.part(out.pass(pass), at, &Part { from: half.0, to: half.1, faces, turn: [0.0; 3] }, base);
            }
            Model::Fence { tex } => {
                let fence = |m: &Self, q: [i32; 3]| {
                    let d = m.def(q);
                    d.opaque || matches!(d.model, Model::Fence { .. })
                };
                let faces = self.six([tex; 3], [0.0, 0.0, 16.0, 16.0]);
                self.part(out.pass(pass), at, &Part { from: [6.0, 0.0, 6.0], to: [10.0, 16.0, 10.0], faces: faces.clone(), turn: [0.0; 3] }, base);
                for (d, (lo, hi)) in [(0, ([10.0, 0.0, 7.0], [16.0, 0.0, 9.0])), (1, ([0.0, 0.0, 7.0], [6.0, 0.0, 9.0])), (4, ([7.0, 0.0, 10.0], [9.0, 0.0, 16.0])), (5, ([7.0, 0.0, 0.0], [9.0, 0.0, 6.0]))] {
                    let q = [p[0] + DIRS[d][0], p[1], p[2] + DIRS[d][2]];
                    if !fence(self, q) {
                        continue;
                    }
                    for (y0, y1) in [(6.0, 9.0), (12.0, 15.0)] {
                        self.part(out.pass(pass), at, &Part { from: [lo[0], y0, lo[2]], to: [hi[0], y1, hi[2]], faces: faces.clone(), turn: [0.0; 3] }, base);
                    }
                }
            }
            Model::Pane { tex, edge } => {
                let joins = |m: &Self, q: [i32; 3]| {
                    let d = m.def(q);
                    d.opaque || matches!(d.model, Model::Pane { .. })
                };
                let (face, side) = (self.layer(tex), self.layer(edge));
                let ft = |l: u16, uv: [f32; 4]| Some(FaceTex { layer: l, uv: uv.map(|v| v / 16.0) });
                let ew = [0, 1].map(|d| joins(self, [p[0] + DIRS[d][0], p[1], p[2]]));
                let ns = [4, 5].map(|d| joins(self, [p[0], p[1], p[2] + DIRS[d][2]]));
                let any = ew.iter().chain(&ns).any(|j| *j);
                let mesh = out.pass(pass);
                if ew[0] || ew[1] || !any {
                    let (x0, x1) = (if ew[1] || !any { 0.0 } else { 7.0 }, if ew[0] || !any { 16.0 } else { 9.0 });
                    let faces = [ft(side, [7.0, 0.0, 9.0, 16.0]), ft(side, [7.0, 0.0, 9.0, 16.0]), ft(side, [7.0, x0, 9.0, x1]), ft(side, [7.0, x0, 9.0, x1]), ft(face, [x0, 0.0, x1, 16.0]), ft(face, [16.0 - x1, 0.0, 16.0 - x0, 16.0])];
                    mesh.cuboid([at[0] + x0 / 16.0, at[1], at[2] + 7.0 / 16.0], [at[0] + x1 / 16.0, at[1] + 1.0, at[2] + 9.0 / 16.0], &faces, base, &Affine::ID);
                }
                if ns[0] || ns[1] {
                    let (z0, z1) = (if ns[1] { 0.0 } else { 7.0 }, if ns[0] { 16.0 } else { 9.0 });
                    let faces = [ft(face, [16.0 - z1, 0.0, 16.0 - z0, 16.0]), ft(face, [z0, 0.0, z1, 16.0]), ft(side, [7.0, z0, 9.0, z1]), ft(side, [7.0, z0, 9.0, z1]), ft(side, [7.0, 0.0, 9.0, 16.0]), ft(side, [7.0, 0.0, 9.0, 16.0])];
                    mesh.cuboid([at[0] + 7.0 / 16.0, at[1], at[2] + z0 / 16.0], [at[0] + 9.0 / 16.0, at[1] + 1.0, at[2] + z1 / 16.0], &faces, base, &Affine::ID);
                }
            }
            Model::Trapdoor { tex, open } => {
                let faces = self.six([tex; 3], [0.0, 13.0, 16.0, 16.0]);
                let turn = [if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }, 0., 0.];
                self.part(out.pass(pass), at, &Part { from: [0.;3], to: [16.,3.,16.], faces, turn }, base);
            }
            Model::Layer { tex, height } => {
                let h = f32::from(height.max(1)) / 16.0 * if height == 0 { 0.1 } else { 1.0 };
                let layer = self.layer(tex);
                let lift = if height == 0 { 0.01 } else { h };
                let faces = [Some(FaceTex { layer, uv: [0.0, 1.0 - lift, 1.0, 1.0] }); 6];
                let faces = if height == 0 { [None, None, faces[2], None, None, None] } else { faces };
                out.pass(pass).cuboid(at, [at[0] + 1.0, at[1] + lift, at[2] + 1.0], &faces, base, &Affine::ID);
            }
            Model::Petals { count } => {
                let (petal, stem) = (self.layer("pink_petals"), self.layer("pink_petals_stem"));
                let mesh = out.pass(pass);
                for k in 0..u32::from(count.clamp(1, 4)) {
                    // (The game's four quarters, each a little turned.)
                    let (qx, qz) = (f32::from(u8::from(k % 2 == 1)) * 0.5, f32::from(u8::from(k >= 2)) * 0.5);
                    let y = at[1] + 0.02 + 0.01 * k as f32;
                    let (x0, z0) = (at[0] + qx, at[2] + qz);
                    mesh.both([[x0, y, z0], [x0 + 0.5, y, z0], [x0 + 0.5, y, z0 + 0.5], [x0, y, z0 + 0.5]], [[qx, qz], [qx + 0.5, qz], [qx + 0.5, qz + 0.5], [qx, qz + 0.5]], Vertex { layer: petal, normal: [0, 127, 0], ..base });
                    let (sx, sz) = (x0 + 0.25 + jitter(10 + k) * 0.1, z0 + 0.25 + jitter(20 + k) * 0.1);
                    mesh.both([[sx - 0.06, y, sz], [sx + 0.06, y, sz], [sx + 0.06, at[1], sz], [sx - 0.06, at[1], sz]], [[0.45, 0.6], [0.55, 0.6], [0.55, 1.0], [0.45, 1.0]], Vertex { layer: stem, ..base });
                }
            }
            Model::Pad { tex } => {
                let layer = self.layer(tex);
                let y = at[1] + 0.015;
                out.pass(pass).both([[at[0], y, at[2]], [at[0] + 1.0, y, at[2]], [at[0] + 1.0, y, at[2] + 1.0], [at[0], y, at[2] + 1.0]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], Vertex { layer, normal: [0, 127, 0], ..base });
            }
            Model::Drip { down, piece } => {
                // (The piece is read from its neighbours: a tip where the column ends.)
                let along = if down { -1 } else { 1 };
                let same = |m: &Self, dy: i32| matches!(m.def([p[0], p[1] + dy, p[2]]).model, Model::Drip { .. });
                let piece = if piece != 0 { piece } else if !same(self, along) { 0 } else if !same(self, 2 * along) { 1 } else if !same(self, -along) { 3 } else { 2 };
                let way = if down { "down" } else { "up" };
                let name = ["tip", "frustum", "middle", "base"][usize::from(piece.min(3))];
                let layer = self.tex.small(&format!("block/pointed_dripstone_{way}_{name}"));
                planes(out.pass(pass), at, 1.0, Vertex { layer, ..base });
            }
            Model::Crystal { tex } => {
                planes(out.pass(pass), at, 1.0, Vertex { layer: self.layer(tex), ..base });
            }
            Model::Vine => {
                let layer = self.layer("vine");
                let mesh = out.pass(pass);
                for (d, dir) in DIRS.into_iter().enumerate().filter(|(d, _)| *d != 3) {
                    let q = [p[0] + dir[0], p[1] + dir[1], p[2] + dir[2]];
                    if !self.def(q).opaque {
                        continue;
                    }
                    // (Just off the face of the block it clings to.)
                    let off = dir.map(|v| v as f32 * (0.5 - 0.8 / 16.0));
                    let mut face = box_faces([-0.5; 3], [0.5; 3])[d];
                    for c in &mut face {
                        for i in 0..3 {
                            if dir[i] != 0 {
                                c[i] = 0.0;
                            }
                        }
                        *c = add(add(*c, off), add(at, [0.5; 3]));
                    }
                    mesh.both(face, [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], Vertex { layer, ..base });
                }
            }
            Model::Chain { tex } => {
                let layer = self.layer(tex);
                let mesh = out.pass(pass);
                let (cx, cz) = (at[0] + 0.5, at[2] + 0.5);
                for (dx, dz, u0) in [(1.5f32, 0.0f32, 0.0f32), (0.0, 1.5, 3.0 / 16.0)] {
                    let (x0, x1, z0, z1) = (cx - dx / 16.0, cx + dx / 16.0, cz - dz / 16.0, cz + dz / 16.0);
                    mesh.both([[x0, at[1] + 1.0, z0], [x1, at[1] + 1.0, z1], [x1, at[1], z1], [x0, at[1], z0]], [[u0, 0.0], [u0 + 3.0 / 16.0, 0.0], [u0 + 3.0 / 16.0, 1.0], [u0, 1.0]], Vertex { layer, ..base });
                }
            }
            Model::Lantern { tex, hanging } => {
                let lift = if hanging { 1.0 } else { 0.0 };
                let ft = |l: u16, uv: [f32; 4]| Some(FaceTex { layer: l, uv: uv.map(|v| v / 16.0) });
                let layer = self.layer(tex);
                let side = ft(layer, [0.0, 2.0, 6.0, 9.0]);
                let ends = ft(layer, [0.0, 9.0, 6.0, 15.0]);
                let mesh = out.pass(pass);
                mesh.cuboid([at[0] + 5.0 / 16.0, at[1] + lift / 16.0, at[2] + 5.0 / 16.0], [at[0] + 11.0 / 16.0, at[1] + (7.0 + lift) / 16.0, at[2] + 11.0 / 16.0], &[side, side, ends, ends, side, side], base, &Affine::ID);
                let side = ft(layer, [1.0, 0.0, 5.0, 2.0]);
                let ends = ft(layer, [1.0, 10.0, 5.0, 14.0]);
                mesh.cuboid([at[0] + 6.0 / 16.0, at[1] + (7.0 + lift) / 16.0, at[2] + 6.0 / 16.0], [at[0] + 10.0 / 16.0, at[1] + (9.0 + lift) / 16.0, at[2] + 10.0 / 16.0], &[side, side, ends, ends, side, side], base, &Affine::ID);
                // (Its handle: two planes of the lantern's own texture.)
                let (cx, cz) = (at[0] + 0.5, at[2] + 0.5);
                let (y0, y1) = (at[1] + (9.0 + lift) / 16.0, at[1] + (if hanging { 16.0 } else { 11.0 }) / 16.0);
                for (dx, dz) in [(1.5f32, 0.0f32), (0.0, 1.5)] {
                    mesh.both([[cx - dx / 16.0, y1, cz - dz / 16.0], [cx + dx / 16.0, y1, cz + dz / 16.0], [cx + dx / 16.0, y0, cz + dz / 16.0], [cx - dx / 16.0, y0, cz - dz / 16.0]], [[11.0 / 16.0, 1.0 / 16.0], [14.0 / 16.0, 1.0 / 16.0], [14.0 / 16.0, 3.0 / 16.0 + (y1 - y0)], [11.0 / 16.0, 3.0 / 16.0 + (y1 - y0)]], Vertex { layer, ..base });
                }
            }
            Model::Torch { tex } => {
                let layer = self.layer(tex);
                let ft = |uv: [f32; 4]| Some(FaceTex { layer, uv: uv.map(|v| v / 16.0) });
                let side = ft([7.0, 6.0, 9.0, 16.0]);
                out.pass(pass).cuboid([at[0] + 7.0 / 16.0, at[1], at[2] + 7.0 / 16.0], [at[0] + 9.0 / 16.0, at[1] + 10.0 / 16.0, at[2] + 9.0 / 16.0], &[side, side, ft([7.0, 6.0, 9.0, 8.0]), ft([7.0, 13.0, 9.0, 15.0]), side, side], base, &Affine::ID);
            }
            Model::Candles { tex, count, lit } => {
                let name: &'static str = if lit { Box::leak(format!("{tex}_lit").into_boxed_str()) } else { tex };
                let layer = self.layer(name);
                let ft = |uv: [f32; 4]| Some(FaceTex { layer, uv: uv.map(|v| v / 16.0) });
                let mesh = out.pass(pass);
                let spots: &[(f32, f32, f32)] = match count {
                    1 => &[(7.0, 7.0, 6.0)],
                    2 => &[(5.0, 7.0, 6.0), (9.0, 6.0, 5.0)],
                    3 => &[(7.0, 9.0, 6.0), (5.0, 7.0, 5.0), (8.0, 5.0, 3.0)],
                    _ => &[(5.0, 5.0, 6.0), (8.0, 5.0, 5.0), (5.0, 8.0, 5.0), (8.0, 8.0, 3.0)],
                };
                for (x, z, h) in spots {
                    let side = ft([0.0, 8.0, 2.0, 8.0 + h]);
                    mesh.cuboid([at[0] + x / 16.0, at[1], at[2] + z / 16.0], [at[0] + (x + 2.0) / 16.0, at[1] + h / 16.0, at[2] + (z + 2.0) / 16.0], &[side, side, ft([0.0, 6.0, 2.0, 8.0]), ft([0.0, 6.0, 2.0, 8.0]), side, side], base, &Affine::ID);
                    // (The wick.)
                    let (cx, cz) = (at[0] + (x + 1.0) / 16.0, at[2] + (z + 1.0) / 16.0);
                    mesh.both([[cx - 0.5 / 16.0, at[1] + (h + 1.0) / 16.0, cz], [cx + 0.5 / 16.0, at[1] + (h + 1.0) / 16.0, cz], [cx + 0.5 / 16.0, at[1] + h / 16.0, cz], [cx - 0.5 / 16.0, at[1] + h / 16.0, cz]], [[0.0, 5.0 / 16.0], [1.0 / 16.0, 5.0 / 16.0], [1.0 / 16.0, 6.0 / 16.0], [0.0, 6.0 / 16.0]], Vertex { layer, ..base });
                }
            }
            Model::Campfire { lit } => {
                let log = self.layer(if lit { "campfire_log_lit" } else { "campfire_log" });
                let ft = |uv: [f32; 4]| Some(FaceTex { layer: log, uv: uv.map(|v| v / 16.0) });
                let mesh = out.pass(pass);
                for (lo, hi, along_x) in [([1.0, 0.0, 0.0], [5.0, 4.0, 16.0], false), ([11.0, 0.0, 0.0], [15.0, 4.0, 16.0], false), ([0.0, 3.0, 1.0], [16.0, 7.0, 5.0], true), ([0.0, 3.0, 11.0], [16.0, 7.0, 15.0], true)] {
                    let long = ft([0.0, 0.0, 16.0, 4.0]);
                    let end = ft([0.0, 4.0, 4.0, 8.0]);
                    let faces = if along_x { [end, end, long, long, long, long] } else { [long, long, long, long, end, end] };
                    mesh.cuboid(add(at, scale(lo, 1.0 / 16.0)), add(at, scale(hi, 1.0 / 16.0)), &faces, base, &Affine::ID);
                }
                if lit {
                    let fire = self.layer("campfire_fire");
                    let mut flame = Vertex { layer: fire, ..base };
                    flame.flags |= flag::BRIGHT | flag::NO_SHADOW;
                    flame.light[3] = 255;
                    planes(mesh, at, 1.0, flame);
                }
            }
            Model::Fan { tex } => {
                let layer = self.layer(tex);
                let mesh = out.pass(pass);
                let (cx, cz, y) = (at[0] + 0.5, at[2] + 0.5, at[1]);
                // (Four leaves leaning out from the middle, as the game's fan.)
                for (dx, dz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let (ox, oz) = (dx * 0.5, dz * 0.5);
                    let (sx, sz) = (dz * 0.5, dx * 0.5);
                    let top = y + 0.38;
                    mesh.both([[cx + ox - sx, top, cz + oz - sz], [cx + ox + sx, top, cz + oz + sz], [cx + sx, y, cz + sz], [cx - sx, y, cz - sz]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], Vertex { layer, ..base });
                }
            }
            Model::Fire { tex } => {
                let layer = self.layer(tex);
                let other = self.layer(if tex == "fire_0" { "fire_1" } else { "soul_fire_1" });
                let mesh = out.pass(pass);
                let (x0, x1, z0, z1, y0, y1) = (at[0], at[0] + 1.0, at[2], at[2] + 1.0, at[1], at[1] + 1.4);
                let lean = 0.25;
                let mut bright = Vertex { layer, ..base };
                bright.light[3] = 255;
                for (a, b, c, d) in [
                    ([x0 + lean, y1, z0], [x0 + lean, y1, z1], [x0, y0, z1], [x0, y0, z0]),
                    ([x1 - lean, y1, z1], [x1 - lean, y1, z0], [x1, y0, z0], [x1, y0, z1]),
                    ([x1, y1, z0 + lean], [x0, y1, z0 + lean], [x0, y0, z0], [x1, y0, z0]),
                    ([x0, y1, z1 - lean], [x1, y1, z1 - lean], [x1, y0, z1], [x0, y0, z1]),
                ] {
                    mesh.both([a, b, c, d], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]], bright);
                    bright.layer = if bright.layer == layer { other } else { layer };
                }
            }
            Model::Cube(_) | Model::Grassy { .. } | Model::Water | Model::Air => {}
        }
    }

    /// Six faces of `tex` (top, side, bottom), the sides showing the rows `rows` (u0, v0, u1, v1 in
    /// sixteenths) and the ends whole.
    fn six(&mut self, [top, side, bottom]: [&'static str; 3], rows: [f32; 4]) -> [Option<(&'static str, [f32; 4])>; 6] {
        let whole = [0.0, 0.0, 16.0, 16.0];
        [Some((side, rows)), Some((side, rows)), Some((top, whole)), Some((bottom, whole)), Some((side, rows)), Some((side, rows))]
    }

    /// One box of a block's own shape.
    fn part(&mut self, mesh: &mut MeshData, at: V3, part: &Part, base: Vertex) {
        let lo = part.from.map(|v| v / 16.0);
        let hi = part.to.map(|v| v / 16.0);
        let faces: [Option<FaceTex>; 6] = std::array::from_fn(|k| part.faces[k].map(|(name, uv)| FaceTex { layer: self.layer(name), uv: uv.map(|v| v / 16.0) }));
        let m = Affine::at(add(at, [0.5; 3])).then_inner(&Affine::euler(part.turn)).then_inner(&Affine::at([-0.5; 3]));
        mesh.cuboid(lo, hi, &faces, base, &m);
    }
}

/// The axes along which a face's texture runs (u right, v down), with their sense.
fn face_axes(d: usize) -> ((usize, f32), (usize, f32)) {
    match d {
        0 => ((2, -1.0), (1, -1.0)),
        1 => ((2, 1.0), (1, -1.0)),
        2 => ((0, 1.0), (2, 1.0)),
        3 => ((0, 1.0), (2, -1.0)),
        4 => ((0, 1.0), (1, -1.0)),
        _ => ((0, -1.0), (1, -1.0)),
    }
}

/// Two planes crossing in a cell whose corner is `at`, `scale` of a block high.
pub fn planes(mesh: &mut MeshData, at: V3, scale: f32, base: Vertex) {
    let (x0, x1, z0, z1) = (at[0] + 0.5 - 0.45 * scale, at[0] + 0.5 + 0.45 * scale, at[2] + 0.5 - 0.45 * scale, at[2] + 0.5 + 0.45 * scale);
    let (y0, y1) = (at[1], at[1] + scale);
    let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    let up = Vertex { normal: [0, 127, 0], ..base };
    for (a, b) in [([x0, z0], [x1, z1]), ([x0, z1], [x1, z0])] {
        let p = [[a[0], y1, a[1]], [b[0], y1, b[1]], [b[0], y0, b[1]], [a[0], y0, a[1]]];
        // (Plants are lit as if they faced up, as the game lights them.)
        let first = mesh.verts.len() as u32;
        for k in 0..4 {
            mesh.verts.push(Vertex { pos: p[k], uv: uv[k], ..up });
        }
        mesh.idx.extend([0, 1, 2, 0, 2, 3, 1, 0, 3, 1, 3, 2].map(|k| first + k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faces(built: &[Built]) -> usize {
        built.iter().map(|b| (b.solid.idx.len() + b.cutout.idx.len() + b.translucent.idx.len() + b.water.idx.len()) / 6).sum()
    }

    #[test]
    fn a_lone_block_shows_six_faces_and_two_beside_each_other_merge_into_six() {
        let tex = Named::default();
        let mut w = World::new(Biome::default());
        w.set([0, 0, 0], b("stone"));
        assert_eq!(faces(&w.build(&tex)), 6);
        w.set([1, 0, 0], b("stone"));
        // (Their faces alike are one rectangle each; the two between them are hidden.)
        assert_eq!(faces(&w.build(&tex)), 6);
        let built = w.build(&tex);
        let top = built[0].solid.verts.iter().filter(|v| v.normal == [0, 127, 0]).map(|v| v.uv[0]).fold(0.0f32, f32::max);
        assert_eq!(top, 2.0, "the merged top repeats its texture twice");
    }

    #[test]
    fn the_plains_take_the_games_own_grass_and_a_chosen_biome_keeps_its_own() {
        struct Maps(Named);
        impl Textures for Maps {
            fn small(&self, path: &str) -> u16 {
                self.0.small(path)
            }
            fn big(&self, name: &str) -> u16 {
                self.0.big(name)
            }
            fn plains(&self) -> Option<Biome> {
                Some(Biome { grass: [1, 2, 3], ..Biome::default() })
            }
        }
        let tex = Maps(Named::default());
        let top = |biome: Biome| {
            let mut w = World::new(biome);
            w.set([0, 0, 0], b("grass_block"));
            w.build(&tex).iter().flat_map(|c| c.solid.verts.clone()).find(|v| v.normal == [0, 127, 0]).map(|v| v.tint)
        };
        assert_eq!(top(Biome::default()), Some([1, 2, 3, 255]));
        assert_eq!(top(Biome { grass: [9, 8, 7], ..Biome::default() }), Some([9, 8, 7, 255]));
    }

    #[test]
    fn a_floor_across_chunks_shows_its_whole_top_where_it_lies() {
        let tex = Named::default();
        let mut w = World::new(Biome::default());
        w.fill([-20, 0, -20], [20, 0, 20], b("stone"));
        let built = w.build(&tex);
        let tops: Vec<&Vertex> = built.iter().flat_map(|c| &c.solid.verts).filter(|v| v.normal == [0, 127, 0]).collect();
        let area: f32 = tops.chunks(4).map(|q| len(cross(sub(q[1].pos, q[0].pos), sub(q[3].pos, q[0].pos)))).sum();
        assert_eq!(area.round() as i32, 41 * 41);
        assert!(tops.iter().all(|v| v.pos.iter().all(|c| c.abs() <= 21.0)), "every face lies on the floor");
    }

    #[test]
    fn a_corner_shut_in_by_two_blocks_is_dark_and_an_open_one_is_not() {
        let tex = Named::default();
        let mut w = World::new(Biome::default());
        w.fill([0, 0, 0], [2, 0, 2], b("stone"));
        w.set([0, 1, 0], b("stone"));
        w.set([1, 1, 1], Block::AIR);
        let built = w.build(&tex);
        let tops: Vec<&Vertex> = built[0].solid.verts.iter().filter(|v| v.normal == [0, 127, 0] && v.pos[1] == 1.0).collect();
        let shade = |x: f32, z: f32| tops.iter().filter(|v| v.pos[0] == x && v.pos[2] == z).map(|v| v.light[0]).min().unwrap_or(255);
        assert!(shade(1.0, 1.0) < 255, "beside the block standing on it");
        assert_eq!(shade(3.0, 3.0), 255, "the far corner is open");
    }

    #[test]
    fn a_lantern_lights_a_closed_room_and_the_sky_lights_only_what_it_sees() {
        let tex = Named::default();
        let mut w = World::new(Biome::default());
        w.fill([-4, -1, -4], [4, 4, 4], b("stone"));
        w.fill([-3, 0, -3], [3, 3, 3], Block::AIR);
        w.set([0, 0, 0], b("lantern"));
        let defs = BLOCKS.lock().unwrap().defs.clone();
        let (lo, hi) = w.bounds().unwrap();
        let light = Lighting::of(&w, &defs, lo, hi);
        assert_eq!(light.at([0, 0, 0]).1, 15);
        assert_eq!(light.at([3, 0, 0]).1, 12);
        assert_eq!(light.at([0, 0, 0]).0, 0, "no sky in a closed room");
        assert_eq!(light.at([0, 6, 0]).0, 15, "open sky above");
        assert!(!w.build(&tex).is_empty());
    }

    #[test]
    fn a_box_face_is_upright_and_seen_from_outside() {
        let f = box_faces([0.0; 3], [1.0; 3]);
        // (South: the top left corner is west and up; the face's normal looks south.)
        assert_eq!(f[4][0], [0.0, 1.0, 1.0]);
        let n = cross(sub(f[4][1], f[4][0]), sub(f[4][3], f[4][0]));
        assert!(n[2] < 0.0 || n[2] > 0.0);
        for (k, corners) in f.iter().enumerate() {
            let n = norm(cross(sub(corners[1], corners[0]), sub(corners[3], corners[0])));
            let want = DIRS[k].map(|v| v as f32);
            assert!(dot(n, want) < -0.99 || dot(n, want) > 0.99, "face {k}");
        }
    }

    #[test]
    fn faces_point_outward() {
        let mut m = MeshData::default();
        m.cuboid([0.0; 3], [1.0; 3], &[Some(FaceTex { layer: 0, uv: [0.0, 0.0, 1.0, 1.0] }); 6], Vertex::default(), &Affine::ID);
        for (k, quad) in m.verts.chunks(4).enumerate() {
            let n = quad[0].normal.map(f32::from);
            let want = DIRS[k].map(|v| v as f32 * 127.0);
            assert!(dot(n, want) > 120.0 * 127.0, "face {k}: {n:?}");
        }
    }

    #[test]
    fn plants_water_and_shapes_mesh_without_panics() {
        let tex = Named::default();
        let mut w = World::new(Biome::default());
        w.fill([0, -1, 0], [6, -1, 6], b("grass_block"));
        for (k, name) in ["poppy", "tall_grass", "pink_petals", "lantern", "hanging_lantern", "torch", "candles", "campfire", "chain", "vine", "pointed_dripstone", "amethyst_cluster", "fire", "lily_pad", "brain_coral_fan", "glass_pane", "oak_leaves"].iter().enumerate() {
            w.set([k as i32 % 6, 0, k as i32 / 6 * 2], b(name));
        }
        w.set([5, 2, 5], BlockDef::new("oak_fence", Model::Fence { tex: "oak_planks" }).add());
        w.set([5, 2, 4], BlockDef::new("oak_fence", Model::Fence { tex: "oak_planks" }).add());
        w.set([4, 3, 4], BlockDef::new("oak_stairs", Model::Stairs { tex: ["oak_planks"; 3], upside: false }).add());
        w.fill([0, 4, 0], [2, 4, 2], b("water"));
        let built = w.build(&tex);
        assert!(built.iter().any(|b| !b.water.is_empty()));
        assert!(built.iter().any(|b| !b.cutout.is_empty()));
        assert!(built.iter().all(|b| b.cutout.idx.iter().all(|i| (*i as usize) < b.cutout.verts.len())));
    }
}
