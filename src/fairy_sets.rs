//! Sets use the same metre grid. A pop-up is a reduced model of the actual town.
//! Only the arrangement of blocks is generated. All surfaces come from the client.
use super::*;
use voxel::{b, World};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Set {
    Pier,
    Isles,
    Cave,
    Geode,
    Village,
    Desk,
    Well,
    Popup,
    Beam,
    Track,
    Garden,
    Reef,
    Snow,
    Forge,
    Ruins,
}

pub(super) fn build(set: Set, pack: &Pack) -> Mesh {
    let mut biome = pack.plains.unwrap_or_default();
    if set == Set::Reef {
        biome.water = [0x43, 0xd5, 0xee];
    }
    let mut map = Map(World::new(biome));
    match set {
        Set::Pier => map.pier(),
        Set::Isles => map.isles(),
        Set::Cave | Set::Geode => map.cave(set == Set::Geode),
        Set::Village | Set::Ruins => map.town(set == Set::Ruins),
        Set::Desk => map.desk(),
        Set::Well => map.well(),
        Set::Beam => map.fill([-24, -1, -1], [-5, -1, 0], "quartz_block"),
        Set::Popup => {
            map.house([-4, 0, -1], 6, true);
            map.tree([4, 0, -2], 9, true);
            map.mushroom([9, 0, 1], 4);
        }
        Set::Track => map.track(),
        Set::Garden => map.garden(),
        Set::Reef => map.reef(),
        Set::Snow => map.snow(),
        Set::Forge => map.forge(),
    }
    Mesh { id: id_of(&["set", &format!("{set:?}")]), chunks: map.0.build(pack) }
}

struct Map(World);
type Point = [i32; 3];

const BLOOMS: [&str; 10] = ["pink_petals", "cornflower", "lily_of_the_valley", "short_grass", "poppy", "fern", "peony", "white_tulip", "oxeye_daisy", "allium"];
const ROCK: [&str; 6] = ["stone", "andesite", "mossy_cobblestone", "moss_block", "tuff", "cobblestone"];

impl Map {
    fn put(&mut self, p: Point, tex: &str) {
        self.0.set(p, b(tex));
    }
    fn fill(&mut self, p: Point, q: Point, tex: &str) {
        self.0.fill(p, q, b(tex));
    }
    fn flower(&mut self, [x, y, z]: Point) {
        self.0.put([x, y, z], b(BLOOMS[(rand(x + 67, z - 62) * BLOOMS.len() as f32) as usize]));
    }

    fn lantern(&mut self, x: i32, y: i32, z: i32, n: i32) {
        if n > 0 {
            self.fill([x, y, z], [x, y - n + 1, z], "iron_chain");
        }
        self.put([x, y - n, z], "hanging_lantern");
    }

    fn berries(&mut self, x: i32, y: i32, z: i32, n: i32) {
        for j in 0..n {
            let lit = rand(x + y - j, 85 * z + j) < 0.33;
            let block = match (j + 1 == n, lit) {
                (true, true) => "cave_vines_lit",
                (true, false) => "cave_vines",
                (false, true) => "cave_vines_plant_lit",
                (false, false) => "cave_vines_plant",
            };
            self.put([x, y - j, z], block);
        }
    }

    fn tree(&mut self, [x, y, z]: Point, h: i32, cherry: bool) {
        let trunk = if cherry { "cherry_log" } else { "oak_log" };
        let leaf = if cherry { "cherry_leaves" } else { "oak_leaves" };
        self.fill([x, y, z], [x, y + h - 1, z], trunk);
        for d in [-1, 1] {
            self.fill([x + d, y + h - 3, z], [x + 2 * d, y + h - 3, z], trunk);
            self.fill([x + 2 * d, y + h - 3, z], [x + 2 * d, y + h - 1, z], trunk);
        }
        let r = if h >= 7 { 4 } else { 3 };
        for i in -r..=r {
            for j in -r..=r {
                let d = i * i + j * j;
                if d > r * r + 2 {
                    continue;
                }
                let top = y + h + 1 - (d * 2 / (r * r)) + (rand(i + x, j + z) * 1.8) as i32;
                let bottom = y + h - 1 - (rand(i + x + 17, j + z) * 1.35) as i32;
                self.fill([x + i, bottom, z + j], [x + i, top, z + j], leaf);
                if d > r * r / 2 && rand(x + i, z + j * 17) < 0.16 {
                    if cherry {
                        self.put([x + i, bottom - 1, z + j], leaf);
                    } else {
                        self.berries(x + i, bottom - 1, z + j, 1 + (rand(j, x) * 3.) as i32);
                    }
                }
            }
        }
        self.lantern(x + 2, y + h - 4, z + 1, 1);
    }

    fn mushroom(&mut self, [x, y, z]: Point, h: i32) {
        self.fill([x, y, z], [x, y + h - 1, z], "mushroom_stem");
        for j in -2i32..=2 {
            for k in -2i32..=2 {
                if j.abs() + k.abs() > 3 {
                    continue;
                }
                let edge = j.abs().max(k.abs()) == 2;
                self.fill([x + j, y + h - if edge { 2 } else { 0 }, z + k], [x + j, y + h - i32::from(edge), z + k], "red_mushroom_block");
            }
        }
    }

    fn house(&mut self, [x, y, z]: Point, h: i32, teal: bool) {
        let roof = if teal { "oxidized_copper" } else { "red_terracotta" };
        self.fill([x - 3, y, z - 3], [x + 3, y + 1, z + 3], "stone_bricks");
        self.fill([x - 3, y + 2, z - 3], [x + 3, y + h, z + 3], "white_terracotta");
        for d in [-3, 0, 3] {
            for e in [-3, 3] {
                self.fill([x + d, y, z + e], [x + d, y + h + 1, z + e], "dark_oak_log");
                self.fill([x + e, y, z + d], [x + e, y + h + 1, z + d], "dark_oak_log");
            }
        }
        for floor in (y + 2..=y + h).step_by(4) {
            for d in [-1, 1] {
                self.fill([x + 2 * d, floor, z + 3], [x + 2 * d, floor + 1, z + 3], "shroomlight");
                self.fill([x + 3 * d, floor, z - 1], [x + 3 * d, floor + 1, z - 1], "ochre_froglight");
                self.put([x + 2 * d, floor - 1, z + 4], "spruce_slab");
                self.put([x + d, floor, z + 4], "open_spruce_trapdoor");
                self.fill([x + 3 * d, floor - 1, z - 3], [x + 3 * d, floor - 1, z + 3], "spruce_planks");
            }
        }
        for i in 0..=4 {
            let r = 4 - i;
            self.fill([x - r, y + h + 1 + i, z - r], [x + r, y + h + 1 + i, z + r], roof);
            for d in [-1, 1] {
                self.fill([x - r, y + h + i, z + d * r], [x + r, y + h + i, z + d * r], "dark_oak_slab");
            }
        }
        self.put([x, y + h + 6, z], "gold_block");
        self.put([x, y + h + 7, z], "oak_fence");
        self.put([x, y + h + 8, z], "lantern");
        self.put([x, y, z + 4], "cobblestone_stairs");
        self.fill([x, y + 1, z + 3], [x, y + 2, z + 3], "oak_planks");
    }

    fn pier(&mut self) {
        for x in -23i32..=23 {
            for z in -24i32..=18 {
                let r = x.abs() * 2 + z.abs();
                let bank = r > 20 + (z as f32 * 0.52).sin().mul_add(3., 0.) as i32;
                if bank {
                    let y = ((r - 21).max(0) / 8).min(5);
                    self.fill([x, -3, z], [x, y - 1, z], "dirt");
                    self.put([x, y - 1, z], "grass_block");
                    if rand(x, z) < 0.63 {
                        self.flower([x, y, z]);
                    }
                } else {
                    self.put([x, -3, z], if rand(x, z) < 0.37 { "gravel" } else { "clay" });
                    self.fill([x, -2, z], [x, -1, z], "water");
                    if x.abs() > 3 && rand(x, z + 89) < 0.115 {
                        self.put([x, 0, z], "lily_pad");
                    }
                }
            }
        }
        for (x, z) in [(-9, -7), (10, -6), (-11, 5), (12, 6), (-6, -14), (7, -17), (-15, -8), (15, -13), (4, -18)] {
            self.tree([x, 0, z], 6 + ((x + z) & 3), x < 0 || z < -10);
        }
        self.house([-13, 1, -17], 7, true);
        self.house([14, 2, -17], 8, false);
        self.fill([-2, -1, -15], [1, -1, 18], "spruce_planks");
        for z in (-14..17).step_by(4) {
            for x in [-3, 2] {
                self.fill([x, -3, z], [x, 0, z], "stripped_oak_log");
                self.put([x, 1, z], "lantern");
                self.put([x, 0, z + 1], "spruce_trapdoor");
            }
        }
    }

    fn isles(&mut self) {
        for (x, y, z, r) in
            [(0, 0, 0, 6), (-12, 5, -11, 5), (10, 4, -13, 5), (1, 8, -23, 6), (15, 10, -4, 4), (-13, -3, 3, 4), (20, -5, -16, 5), (-22, 13, -21, 6)]
        {
            for i in -r..=r {
                for j in -r..=r {
                    let d = i * i + j * j;
                    if d >= r * r {
                        continue;
                    }
                    let base = y - (r * r - d) / r - 2;
                    self.fill([x + i, base, z + j], [x + i, y - 2, z + j], if d % 7 == 0 { "moss_block" } else { "stone" });
                    self.put([x + i, y - 1, z + j], "grass_block");
                    if rand(x + i, z + j) < 0.55 {
                        self.flower([x + i, y, z + j]);
                    }
                    if rand(z + j, i + 137) < 0.2 {
                        self.berries(x + i, base - 1, z + j, 2 + d % 5);
                    }
                }
            }
            if x == 0 {
                self.tree([-4, 0, -2], 6, true);
                self.mushroom([4, 0, -3], 3);
            } else if r > 4 {
                self.house([x, y, z], 5, x < 0);
            } else {
                self.tree([x, y, z], 6, x > 0);
            }
        }
    }

    fn cave(&mut self, geode: bool) {
        let ledge = if geode { "budding_amethyst" } else { "dripstone_block" };
        for x in -23i32..=23 {
            for z in -22i32..=20 {
                let r = ((x * x + z * z) as f32).sqrt();
                if r > 23.5 {
                    continue;
                }
                let ground = ((r - 9.).max(0.) * 0.41 + rand(x, z) * 0.82) as i32;
                self.fill([x, -2, z], [x, ground - 1, z], "stone");
                let pool = (x - 7) * (x - 7) + (z + 5) * (z + 5) < 25;
                self.put(
                    [x, ground - 1, z],
                    if pool {
                        "water"
                    } else if rand(z, x) > 0.21 {
                        "moss_block"
                    } else {
                        "grass_block"
                    },
                );
                if !pool && rand(x, z) < 0.55 {
                    if r < 6.2 || rand(x, z + 38) > 0.5 {
                        self.put([x, ground, z], "pink_petals");
                    } else {
                        self.flower([x, ground, z]);
                    }
                }
                if r > 16. && r < 22.5 {
                    // Gaps in the south-west wall give the sun a real aperture.
                    for level in 0..12 {
                        let top = level * 4;
                        if z < -7 && (-17..-11).contains(&x) && top > 12 && top < 41 {
                            continue;
                        }
                        let thickness = rand(x / 3 + level, z / 2) * 3.1 + (top as f32 * 0.42).sin();
                        if r < 17. + thickness {
                            continue;
                        }
                        let rock = if geode && rand(x / 2, z / 2 + level) < 0.47 { "amethyst_block" } else { ROCK[(rand(x + level, z / 3) * 6.) as usize] };
                        self.fill([x, top, z], [x, top + 3, z], rock);
                        if r < 20.5 && rand(x - level, z) < 0.037 {
                            self.berries(x, top - 1, z, 3 + level % 6);
                        }
                    }
                }
                if !(6.8..=21.).contains(&r) || x < -3 && z < -2 {
                    continue;
                }
                // No vine can cross the crane's run down to the bridge, even on the reverse pass.
                if (-11..=10).contains(&x) && (-9..=13).contains(&z) {
                    continue;
                }
                let hanging = rand(x - 9, z * 2 + 9);
                self.fill([x, 43, z], [x, 44 + (hanging * 3.) as i32, z], "tuff");
                if hanging < 0.24 {
                    let n = 1 + (rand(x + 17, z * 3) * 6.) as i32;
                    self.fill([x, 43 - n, z], [x, 42, z], "pointed_dripstone");
                } else if hanging < 0.36 {
                    self.berries(x, 42, z, 3 + (rand(x, z) * 17.) as i32);
                }
            }
        }
        for d in [-1, 1] {
            for j in 0..13 {
                let x = d * (8 + j % 6);
                let z = (j * 7) % 23 - 12;
                let top = 1 + (rand(x, z) * 5.) as i32;
                self.fill([x, 0, z], [x, top, z], if j % 3 == 0 { "mossy_stone_bricks" } else { ledge });
                self.put([x, top + 1, z], if j % 2 == 0 { "amethyst_cluster" } else { "large_amethyst_bud" });
            }
            self.tree([d * 11, 2, -9], 8, true);
            self.tree([d * 12, 2, 4], 7, false);
        }
        for x in -19i32..=19 {
            let z = -6;
            self.fill([x, 21, z - 1], [x, 21, z + 1], "oak_planks");
            for k in [z - 1, z + 1] {
                self.put([x, 22, k], "oak_fence");
                if x % 5 == 0 {
                    self.fill([x, 22, k], [x, 23, k], "stripped_oak_log");
                    self.put([x, 24, k], "lantern");
                    self.lantern(x, 20, k, 2);
                    if x.abs() >= 7 {
                        self.fill([x, 0, k], [x, 20, k], "spruce_log");
                    }
                } else if x % 3 == 0 {
                    self.berries(x, 20, k, 5 + x.abs() % 5);
                }
            }
        }
        // The rim stops at the jump, leaving a clear line down to the flower bed.
        for x in -6i32..=-3 {
            for z in -3i32..=0 {
                let drop = (4 - (x + 5).abs() - (z + 2).abs()).max(0);
                self.fill([x, 32 - drop, z], [x, 33, z], ledge);
                if x < -3 && (x * z) % 4 == 1 {
                    self.put([x, 34, z], "amethyst_cluster");
                }
                if (x + z) % 3 == 0 {
                    self.berries(x, 31 - drop, z, 3);
                }
            }
        }
        self.fill([-6, 18, -3], [-5, 32, -2], ledge);
        for y in 0..18 {
            let x = -6 - (18 - y) / 4;
            self.fill([x, y, -3], [x + 1, y, -2], ledge);
        }
        for k in [-12, -9, 9, 13] {
            self.fill([k, 2, -11], [k, 40, -11], "water");
            self.fill([k - 1, 39, -12], [k + 1, 41, -12], "pointed_dripstone");
        }
    }

    fn town(&mut self, ruins: bool) {
        for x in -18i32..=18 {
            for z in -15i32..=21 {
                if x * x + (z - 2) * (z - 2) > 392 {
                    continue;
                }
                let path = x.abs() <= 2 && z >= -1;
                let brick = if rand(x, z) < 0.24 { "mossy_stone_bricks" } else { "stone_bricks" };
                self.put([x, -1, z], if path { brick } else { "grass_block" });
                if !path && rand(x, z + 3) < 0.74 {
                    self.flower([x, 0, z]);
                }
                if ruins && x.abs() > 5 && rand(x, z) < 0.15 {
                    self.put([x, 0, z], "amethyst_cluster");
                }
            }
        }
        for d in [-1, 1] {
            self.tree([6 * d, 0, -3], 8, true);
            self.tree([13 * d, 0, 1], 9, false);
            self.tree([d * 2, 0, -9], 10, false);
            self.mushroom([7 * d, 0, 1], 4);
            self.mushroom([11 * d, 0, 12], 5);
            self.house([11 * d, 0, 7], if d > 0 { 9 } else { 7 }, d < 0);
            self.house([9 * d, 0, -10], 6, d > 0);
            for z in [4, 9, 15] {
                self.fill([d * 3, 0, z], [d * 3, 1, z], "dark_oak_fence");
                self.put([d * 3, 2, z], "lantern");
            }
            // Colour-striped market awning, with a timber counter underneath.
            for x in 4..=8 {
                self.fill([x * d, 0, 8], [x * d, 0, 9], "oak_planks");
                if x % 4 == 0 {
                    self.fill([x * d, 1, 9], [x * d, 3, 9], "spruce_fence");
                }
                self.fill(
                    [x * d, 3, 7],
                    [x * d, 3, 10],
                    if x % 2 == 0 {
                        "white_wool"
                    } else if d > 0 {
                        "red_wool"
                    } else {
                        "cyan_wool"
                    },
                );
            }
            if ruins {
                for j in 0..5 {
                    let x = (3 + j) * d;
                    self.fill([x, 0, -6], [x, 6 + j, -6], "deepslate_bricks");
                    self.put([x, 7 + j, -6], "soul_lantern");
                }
            }
        }
        for i in -5..6 {
            self.berries(i, 10, -4, 1 + (rand(31, i) * 4.) as i32);
            self.put([i, 11, -4], "oak_leaves");
        }
    }

    fn desk(&mut self) {
        // A genuine through-hole. The leaves, gilded covers and paper hide it
        // until they fold away, so the lens can go directly down the shaft.
        for x in -13i32..=13 {
            for z in -10i32..=10 {
                if x.abs() >= 4 || z.abs() >= 4 {
                    self.put([x, -1, z], if (x + 2 * z) % 7 == 0 { "spruce_planks" } else { "dark_oak_planks" });
                }
            }
        }
        for x in -14i32..=14 {
            let frame = x % 5 == 0;
            self.fill([x, 0, -10], [x, 14, -10], if frame { "spruce_log" } else { "bookshelf" });
            for y in [0, 5, 10, 14] {
                self.put([x, y, -9], "spruce_slab");
            }
            if frame {
                self.lantern(x, 8, -9, 4);
            }
        }
        for d in [-1, 1] {
            for z in -10i32..=9 {
                let x = d * 13;
                let window = z.abs() < 6 && z % 4 != 0;
                self.fill(
                    [x, 0, z],
                    [x, 15, z],
                    if window {
                        "yellow_stained_glass"
                    } else if z % 4 == 0 {
                        "dark_oak_log"
                    } else {
                        "bookshelf"
                    },
                );
                self.put([x - d, 0, z], "spruce_stairs");
            }
            self.fill([d * 11, 0, -5], [d * 10, 3, -4], "bookshelf");
            self.fill([d * 11, 4, -5], [d * 10, 4, -4], "spruce_slab");
            for (x, z) in [(7, -5), (9, -3), (8, 2), (5, -7)] {
                self.put([d * x, 0, z], "white_candles");
                self.put([d * x + d, 0, z], "candles");
            }
            self.put([d * 6, 0, -5], "lantern");
            self.lantern(d * 7, 8, -6, 5);
            self.fill([d * 7, 9, -7], [d * 13, 9, -6], "oak_log");
        }
    }

    fn well(&mut self) {
        for y in -29..=-1 {
            let r = if y < -8 { 5.4 } else { 4. };
            for x in -7i32..=7 {
                for z in -7i32..=7 {
                    let d = ((x * x + z * z) as f32).sqrt();
                    if d >= r && d < r + 1.6 {
                        let stone = if y < -11 && rand(y + x, z) > 0.34 {
                            "amethyst_block"
                        } else if y % 4 == 0 {
                            "polished_deepslate"
                        } else {
                            "stone_bricks"
                        };
                        self.put([x, y, z], stone);
                        if y < -11 && rand(x + y, z) < 0.13 {
                            self.put([x - x.signum(), y, z - z.signum()], "amethyst_cluster");
                        }
                    }
                }
            }
            if y % 4 == 0 {
                for k in 0..4 {
                    let a = k as f32 * HALF + y as f32 * 0.082;
                    let x = ((r - 1.1) * a.cos()).round() as i32;
                    let z = ((r - 1.1) * a.sin()).round() as i32;
                    self.put([x, y, z], "dark_oak_fence");
                    self.lantern(x, y - 1, z, 1);
                }
            }
        }
    }

    fn track(&mut self) {
        for z in -31i32..=1 {
            for x in -3i32..3 {
                self.put([x, -1, z], if (x + z) & 1 == 0 { "white_concrete" } else { "black_concrete" });
            }
            if z % 4 == 0 {
                for d in [-1, 1] {
                    let x = if d > 0 { 3 } else { -4 };
                    self.put([x, -1, z], "polished_blackstone");
                    self.put([x, 0, z], "fire");
                    self.put([x + d, -1, z], "grass_block");
                    self.put([x + d, 0, z], if (z / 4 + d) % 3 == 0 { "red_mushroom" } else { "cherry_sapling" });
                    if z % 12 == 0 {
                        self.mushroom([x + 3 * d, -1, z - 1], 3);
                    }
                }
            }
        }
    }

    fn garden(&mut self) {
        // Trace the very same silhouette as the heart that lifts off the ground.
        // Its unsigned distance gives the width of the rose hedge and the terraces.
        let rim: Vec<_> = (0..=144)
            .map(|k| {
                let [x, y, _] = props::heart_point(k as f32 * TAU / 144.);
                [19.6 * x, -41.7 - 21.2 * y]
            })
            .collect();
        for x in -69i32..=69 {
            for z in -84i32..=-1 {
                let (f, g) = (x as f32 + 0.5, z as f32 + 0.5);
                let mut inside = false;
                let mut distance = f32::MAX;
                if f.abs() < 27. && (g + 42.).abs() < 28. {
                    for pair in rim.windows(2) {
                        let ([a, b], [c, d]) = (pair[0], pair[1]);
                        if (b > g) != (d > g) && f < a + (c - a) * (g - b) / (d - b) {
                            inside = !inside;
                        }
                        distance = distance.min((a - f).powi(2) + (b - g).powi(2));
                    }
                    distance = distance.sqrt();
                }
                let edge = distance < 1.17;
                let track = (-3..3).contains(&x) && z >= -31;
                let gate = f.abs() < 5.4 && z >= -32;
                let lane = f.abs() < 2. && (-53..-31).contains(&z);
                let ridge = (1.74 * (f * 0.153).sin() + 1.29 * (g * 0.36).cos()).floor() as i32;
                let y = if gate {
                    -2
                } else if lane || track {
                    0
                } else if edge {
                    3
                } else if inside {
                    (3. - 0.39 * distance).max(0.) as i32
                } else if distance < 5. {
                    2 - distance.floor() as i32
                } else {
                    -7 + ridge
                };
                self.fill([x, -12, z], [x, y - 2, z], "mossy_stone_bricks");
                if track {
                    continue;
                }
                let cap = if gate {
                    "moss_block"
                } else if lane {
                    if rand(x, z) < 0.32 {
                        "mossy_stone_bricks"
                    } else {
                        "stone_bricks"
                    }
                } else if edge {
                    "red_concrete"
                } else if rand(z, x) > 0.26 {
                    "moss_block"
                } else {
                    "grass_block"
                };
                self.put([x, y - 1, z], cap);
                if edge {
                    self.put([x, y, z], "rose_bush");
                } else if !lane && rand(x, z) < if inside { 0.37 } else { 0.12 } {
                    self.flower([x, y, z]);
                }
            }
        }
        for d in [-1, 1] {
            for (x, z) in [(7i32, -49), (12, -43), (7, -36), (14, -51), (21, -24), (25, -41), (11, -64), (30, -54), (22, -62)] {
                let x = if d == 1 { x } else { -x - 1 };
                let outside = x.abs() > 17 || z < -60;
                self.tree([x, if outside { -8 } else { 0 }, z], if outside { 8 } else { 4 }, z == -49 || z == -36);
            }
            for z in (-50..-33).step_by(4) {
                let x = if d > 0 { 2 } else { -3 };
                self.fill([x, 0, z], [x, 1, z], "stone_bricks");
                self.put([x, 2, z], "stone_brick_slab");
                self.put([x, 3, z], "lantern");
            }
        }
    }

    fn reef(&mut self) {
        for x in -18i32..=18 {
            for z in -17i32..=16 {
                let r = ((x * x + z * z) as f32).sqrt();
                if r > 19. {
                    continue;
                }
                let depth = if z < -6 && x.abs() > 5 { 0 } else { (8.84 - (r - 6.).max(0.) * 1.12).max(0.) as i32 };
                let floor = -depth;
                if depth > 0 {
                    self.fill([x, -13, z], [x, floor - 1, z], if rand(x, z) < 0.33 { "sandstone" } else { "sand" });
                    self.fill([x, floor, z], [x, -1, z], "water");
                    if x.abs() >= 3 || z < -1 {
                        let kind = rand(x, z);
                        if kind < 0.44 {
                            let j = (rand(z, x) * 4.) as usize;
                            let coral = ["tube_coral_block", "bubble_coral_block", "brain_coral_block", "fire_coral_block"][j];
                            let tip = ["tube_coral_fan", "bubble_coral", "brain_coral_fan", "fire_coral"][j];
                            let top = (floor + (rand(x + 23, z) * 3.) as i32).min(-2);
                            if top >= floor {
                                self.fill([x, floor, z], [x, top, z], coral);
                                self.put([x, top + 1, z], tip);
                            }
                        } else if kind < 0.55 && floor <= -5 {
                            let top = (floor + (rand(x, z + 13) * 7.) as i32).min(-2);
                            self.fill([x, floor, z], [x, top, z], "kelp_plant");
                            self.put([x, top + 1, z], "kelp");
                        } else if kind < 0.77 {
                            self.put([x, floor, z], "seagrass");
                        }
                    }
                } else {
                    let height = ((r - 11.).max(0.) * 2.7 + rand(x, z)).floor() as i32;
                    self.fill([x, -13, z], [x, height - 1, z], if x % 5 == 0 { "deepslate" } else { "stone" });
                    self.put([x, height - 1, z], "moss_block");
                    self.flower([x, height, z]);
                    if z < -11 || x.abs() > 13 {
                        self.put([x, 14, z], "moss_block");
                        if rand(x + 21, z) < 0.29 {
                            self.berries(x, 13, z, (rand(z, 12 + x) * 9.) as i32 + 3);
                        }
                    }
                }
            }
        }
        for d in [-1, 1] {
            self.tree([7 * d, 0, -7], 9, d > 0);
            self.tree([11 * d, 0, -5], 8, false);
            self.fill([d * 9, 0, -7], [d * 9, 12, -7], "dark_oak_log");
            for j in 0..4 {
                let x = d * (3 + 2 * j);
                self.fill([x, 10, -8], [x, 12, -8], "spruce_planks");
                self.lantern(x, 9, -8, 2 + j % 3);
                self.berries(x + d, 9, -8, j + 3);
            }
        }
    }

    fn snow(&mut self) {
        for x in -16i32..=16 {
            for z in -31i32..=20 {
                let drift = (x.abs() - 3).max(0) / 3 + (rand(x + 19, z) * 1.1) as i32;
                let road = x.abs() < 3;
                self.fill([x, -2, z], [x, if road { -1 } else { drift - 1 }, z], if road { "packed_ice" } else { "snow_block" });
                if !road {
                    self.put([x, drift, z], "snow");
                }
                if x.abs() == 3 && z % 5 == 1 {
                    self.fill([x, 0, z], [x, 2, z], "spruce_fence");
                    self.put([x, 3, z], "soul_lantern");
                }
            }
        }
        for j in 0..42 {
            let d = if j % 2 == 0 { 1 } else { -1 };
            let x = (6 + (rand(j, 288) * 9.) as i32) * d;
            let z = -28 + (rand(j, 378) * 43.) as i32;
            let h = 7 + (rand(j, 11) * 7.) as i32;
            self.fill([x, 0, z], [x, h, z], "spruce_log");
            for k in 0..=h - 3 {
                let r = (k / 4).min(3);
                for i in -r..=r {
                    for l in -r..=r {
                        if i.abs() + l.abs() > r + 1 {
                            continue;
                        }
                        self.put([x + i, h - k, z + l], "spruce_leaves");
                        self.0.put([x + i, h - k + 1, z + l], b("snow"));
                    }
                }
            }
        }
        self.house([-9, 2, -23], 8, false);
    }

    fn forge(&mut self) {
        self.fill([-14, -2, -17], [14, -1, 16], "deepslate_tiles");
        for x in -14i32..=14 {
            for z in -15i32..=14 {
                if (x.abs() == 3 || z % 9 == 0) && x.abs() >= 3 {
                    self.put([x, -1, z], "magma_block");
                    if rand(x, z) > 0.68 {
                        self.put([x, 0, z], "fire");
                    }
                }
            }
        }
        for d in [-1, 1] {
            for z in (-15..=12).step_by(5) {
                self.fill([d * 9, 0, z], [d * 10, 19, z + 1], "polished_blackstone_bricks");
                for j in 0..5 {
                    let x = (9 - j) * d;
                    self.fill([x, 10 + j, z], [x, 11 + j, z + 1], "cut_copper");
                    self.lantern(x, 10 + j, z + 1, 3 + j);
                }
                self.fill([d * 6, 0, z], [d * 7, 1, z + 1], "polished_blackstone");
                self.put([d * 6, 2, z], "campfire");
            }
        }
        self.fill([-12, 0, -16], [12, 16, -16], "cracked_deepslate_bricks");
        for x in -5i32..=5 {
            for y in 1..=10 - x.abs() {
                let frame = y == 10 - x.abs() || x % 3 == 0 || y % 5 == 1;
                self.put([x, y, -15], if frame { "chiseled_polished_blackstone" } else { "orange_stained_glass" });
                self.put([x, y, -16], if !frame && (x + y) % 3 == 0 { "shroomlight" } else { "magma_block" });
            }
        }
    }
}
