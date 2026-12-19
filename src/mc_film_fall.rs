//! Block World's film: the climb before the chorus (Higher) and the chorus from the fall to the book (Fall, Fairy, Book). One tall shaft holds the climb and the fall and ends in a
//! meadow; the fairy's void, the village under the red heart and the library with its book follow.

use crate::mc_actors::{self as actors, Player, Pose, Wings};
use crate::mc_film::*;
use crate::mc_render::{Dissolve, Draw, Frame, Lamp, Sky};
use crate::mc_world::{add, b, len, norm, sub, Affine, Biome, Block, World, V3};
use crate::party_styles::Place;
use std::collections::HashSet;

/// The shaft's roof begins at this height; the ground above it (the rim) is three blocks on.
const TOP: i32 = 72;
const RIM: f32 = (TOP + 3) as f32;
/// The shaft's mouth in the roof (radius), and the meadow's ground height.
const MOUTH: f32 = 7.5;
const FLOOR: f32 = 1.0;
const PI: f32 = std::f32::consts::PI;

/// The `i`-th of `n` words of `line` (as `Shot::text` finds it).
fn pick(line: &Line, i: usize, n: usize) -> String {
    let m = line.words.len();
    line.words.get(((i * m + n / 2) / n.max(1)).min(m.saturating_sub(1))).map_or(String::new(), |w| w.text.clone())
}

/// A number 0-1 fixed by a cell.
fn cell(x: i32, y: i32, z: i32, salt: u32) -> f32 {
    rnd((x + 400) as usize * 160_001 + (y + 400) as usize * 811 + (z + 400) as usize, salt)
}

/// How far from the shaft's axis its wall stands at height `y`, looking along angle `a`: a
/// winding shaft that opens into a grotto at the bottom.
fn wall(y: f32, a: f32) -> f32 {
    12.0 + 1.3 * (a * 3.0 + y * 0.13).sin() + (a * 5.0 - y * 0.09 + 1.0).sin() + 11.0 * smooth((16.0 - y) / 16.0)
}

fn polar(x: i32, z: i32) -> (f32, f32) {
    let (cx, cz) = (x as f32 + 0.5, z as f32 + 0.5);
    ((cx * cx + cz * cz).sqrt(), cz.atan2(cx))
}

// ---------------------------------------------------------------------------------- worlds ----

/// The shaft: a roof with a mouth, a winding wall of stone, moss and dripstone with ledges, vines
/// and bridges hung with lanterns, and the grotto's meadow of petals at the bottom.
fn shaft() -> World {
    let mut w = World::new(Biome::default());
    let wall_stone = [b("stone"), b("tuff"), b("dripstone_block"), b("andesite"), b("deepslate")];
    let (moss, rock) = (b("moss_block"), b("stone"));
    for y in -3..TOP + 3 {
        for x in -34..=34 {
            for z in -34..=34 {
                let (d, a) = polar(x, z);
                let r = wall(y as f32, a);
                let k = (cell(x, y, z, 1) * wall_stone.len() as f32) as usize;
                if y < 1 {
                    if d < wall(0.0, a) + 4.0 {
                        w.set([x, y, z], if y == 0 { b("grass_block") } else if y == -1 { b("dirt") } else { rock });
                    }
                } else if y < TOP {
                    if d >= r && d < r + 4.0 {
                        let near = d < r + 1.2;
                        let mossy = ((x as f32 * 0.4 + y as f32 * 0.25).sin() + (z as f32 * 0.5 - y as f32 * 0.3).sin()) > 0.9;
                        w.set([x, y, z], if !near { rock } else if mossy { moss } else if y < 10 { b("deepslate") } else { wall_stone[k.min(wall_stone.len() - 1)] });
                    }
                } else if (MOUTH..34.0).contains(&d) {
                    w.set([x, y, z], if y == TOP + 2 { b("grass_block") } else if y == TOP + 1 { b("dirt") } else if cell(x, y, z, 14) < 0.3 { moss } else { wall_stone[k % 4] });
                }
            }
        }
    }
    ledges(&mut w);
    for (k, y) in [14, 27, 40, 53, 66].into_iter().enumerate() {
        bridge(&mut w, y, k % 2 == 0, k);
    }
    meadow(&mut w);
    rim(&mut w);
    w
}

/// Ledges jutting from the wall with azalea on them, dripstone and glow berry vines under.
fn ledges(w: &mut World) {
    let (drip, point, lit, vine) = (b("dripstone_block"), b("pointed_dripstone"), b("cave_vines_lit"), b("cave_vines"));
    let (azalea, bloom, carpet, lichen) = (b("azalea_leaves"), b("flowering_azalea_leaves"), b("moss_carpet"), b("glow_lichen"));
    for y in 8..TOP - 3 {
        for x in -26..=26 {
            for z in -26..=26 {
                let (d, a) = polar(x, z);
                let r = wall(y as f32, a);
                if d < r - 1.0 || d >= r + 0.2 || cell(x, y, z, 2) > 0.09 {
                    continue;
                }
                let (cx, cz) = ((x as f32 + 0.5) / d, (z as f32 + 0.5) / d);
                let at = [x - cx.round() as i32, y, z - cz.round() as i32];
                w.put(at, if cell(x, y, z, 3) < 0.5 { b("moss_block") } else { drip });
                match (cell(x, y, z, 4) * 4.0) as u32 {
                    0 => w.put([at[0], y + 1, at[2]], if cell(x, y, z, 5) < 0.5 { azalea } else { bloom }),
                    1 => w.put([at[0], y + 1, at[2]], carpet),
                    2 => w.put([at[0], y + 1, at[2]], lichen),
                    _ => {}
                }
                if cell(x, y, z, 6) < 0.5 {
                    w.put([at[0], y - 1, at[2]], point);
                } else {
                    let len = 2 + (cell(x, y, z, 7) * 6.0) as i32;
                    for k in 1..len {
                        w.put([at[0], y - k, at[2]], vine);
                    }
                    w.put([at[0], y - len, at[2]], lit);
                }
            }
        }
    }
}

/// A walkway of planks from wall to wall at height `y` (along x, or along z), lanterns on its
/// rails and chains hanging a lantern each.
fn bridge(w: &mut World, y: i32, along_x: bool, k: usize) {
    let (plank, fence, lantern) = (b("oak_planks"), b("oak_fence"), b("lantern"));
    let off = if along_x { [-9, -8][k % 2] } else { [7, 6][k % 2] };
    let free = |x: i32, z: i32| {
        let (d, a) = polar(x, z);
        d < wall(y as f32, a) + 0.5
    };
    for u in -30..=30 {
        for e in 0..3 {
            let [x, z] = if along_x { [u, off + e] } else { [off + e, u] };
            if !free(x, z) {
                continue;
            }
            w.set([x, y, z], plank);
            if e != 1 {
                w.put([x, y + 1, z], fence);
                if u.rem_euclid(3) == 0 {
                    w.put([x, y + 2, z], lantern);
                }
            }
            if e == 1 && u.rem_euclid(7) == 0 {
                w.put([x, y - 1, z], b("iron_chain"));
                w.put([x, y - 2, z], b("hanging_lantern"));
            }
        }
    }
}

/// A cherry tree: a log of `h` and a crown of leaves.
fn tree(w: &mut World, [x, y, z]: [i32; 3], h: i32, wood: &str) {
    let (log, leaves) = (b(&format!("{wood}_log")), b(&format!("{wood}_leaves")));
    for k in 0..h {
        w.set([x, y + k, z], log);
    }
    for dy in -2..=2i32 {
        for dx in -3..=3i32 {
            for dz in -3..=3i32 {
                if dx * dx + dz * dz + dy * dy * 2 < 10 && cell(x + dx, y + h + dy, z + dz, 8) > 0.12 {
                    w.put([x + dx, y + h + dy, z + dz], leaves);
                }
            }
        }
    }
}

/// What grows on the grass at height `y`: petals, flowers, grass and the odd mushroom.
fn grow(w: &mut World, x: i32, y: i32, z: i32, petals: f32) {
    let r = cell(x, y, z, 9);
    let name = if r < petals {
        "pink_petals"
    } else if r < petals + 0.1 {
        ["short_grass", "fern", "short_grass"][(cell(x, y, z, 10) * 3.0) as usize % 3]
    } else if r < petals + 0.15 {
        ["poppy", "azure_bluet", "allium", "cornflower", "white_tulip", "pink_tulip", "lily_of_the_valley", "red_mushroom"][(cell(x, y, z, 11) * 8.0) as usize % 8]
    } else {
        return;
    };
    w.put([x, y, z], b(name));
}

/// The grotto's floor: grass under a drift of petals, a pool, trees.
fn meadow(w: &mut World) {
    for x in -26..=26 {
        for z in -26..=26 {
            let (d, a) = polar(x, z);
            if d >= wall(0.0, a) - 0.5 {
                continue;
            }
            let (px, pz) = (x as f32 - 7.0, z as f32 + 3.0);
            if px * px + pz * pz < 12.0 {
                w.set([x, -1, z], b("clay"));
                w.set([x, 0, z], b("water"));
            } else {
                if d < 6.0 {
                    if cell(x, 1, z, 9) < 0.55 {
                        w.put([x, 1, z], b("pink_petals"));
                    }
                } else {
                    grow(w, x, 1, z, if d < 13.0 { 0.45 } else { 0.2 });
                }
            }
        }
    }
    for p in [[-13, -9], [13, -11], [-11, 10], [14, 7]] {
        tree(w, [p[0], 1, p[1]], 5, "cherry");
    }
}

/// The ground above the shaft: grass, petals, cherry trees round the mouth.
fn rim(w: &mut World) {
    for x in -30..=30 {
        for z in -30..=30 {
            let (d, _) = polar(x, z);
            if (MOUTH + 1.0..32.0).contains(&d) && !(x.abs() <= 3 && (6..=17).contains(&z)) {
                grow(w, x, TOP + 3, z, 0.3);
            }
        }
    }
    for p in [[-14, -10], [15, -8], [-12, 14], [16, 12], [0, -18], [-22, 2], [22, 0]] {
        tree(w, [p[0], TOP + 3, p[1]], 6, "cherry");
    }
}

/// A word of blocks for the fall's `i`-th word, each in its own stuff: dripstone, amethyst,
/// leaves, oak, moss.
fn word_world(kit: &Kit, text: &str, i: usize) -> World {
    let mut w = World::new(Biome::default());
    let names: [&[&str]; 5] = [&["dripstone_block"], &["amethyst_block", "amethyst_block", "budding_amethyst"], &["azalea_leaves", "oak_leaves", "flowering_azalea_leaves", "moss_block"], &["birch_planks", "birch_planks", "oak_planks"], &["calcite", "calcite", "calcite", "calcite", "moss_block", "mossy_stone_bricks"]];
    let blocks: Vec<Block> = names[i.min(4)].iter().map(|n| b(n)).collect();
    build_word(&mut w, kit, text, Font::Mine, 8, [0, 0, 0], 2, |x, y, z| blocks[(cell(x, y, z, 12) * blocks.len() as f32) as usize % blocks.len()]);
    let Some((lo, hi)) = w.bounds() else { return w };
    for y in lo[1]..=hi[1] {
        for x in lo[0]..=hi[0] {
            for z in lo[2]..=hi[2] {
                if w.get([x, y, z]).is_air() {
                    continue;
                }
                let r = cell(x, y, z, 13);
                let (up, down) = (w.get([x, y + 1, z]).is_air(), w.get([x, y - 1, z]).is_air());
                match i {
                    0 if down && r < 0.6 => w.put([x, y - 1, z], b("pointed_dripstone")),
                    1 if up && r < 0.7 => w.put([x, y + 1, z], b("amethyst_cluster")),
                    2 if up && r < 0.4 => w.put([x, y + 1, z], b(["short_grass", "poppy", "azure_bluet", "fern"][(r * 10.0) as usize % 4])),
                    4 if up && r < 0.5 => w.put([x, y + 1, z], b(["moss_carpet", "short_grass", "fern"][(r * 10.0) as usize % 3])),
                    _ => {}
                }
            }
        }
    }
    w
}

pub fn prepare(line: &Line, plan: &mut Plan) {
    plan.world("fall/shaft", |_| shaft());
    match line.place {
        Place::Fall => {
            for i in 0..5 {
                let text = pick(line, i, 5);
                plan.world(&format!("fall/{}/w{i}", line.index), move |kit| word_world(kit, &text, i));
            }
        }
        Place::Fairy => {
            plan.world("fall/outline", |_| heart_world(9, false));
            plan.world("fall/heart", |_| heart_world(9, true));
            plan.world("fall/village", |_| village());
        }
        Place::Book => {
            plan.world("fall/village", |_| village());
            plan.world("fall/library", |_| library());
            plan.world("fall/page", page_text);
            plan.world("fall/leaf_r", |_| leaf(1));
            plan.world("fall/leaf_l", |_| leaf(-1));
            for i in 0..3 {
                let text = pick(line, i, 6);
                plan.world(&format!("fall/{}/v{i}", line.index), move |kit| village_word(kit, &text, i));
            }
        }
        _ => {}
    }
}

// ----------------------------------------------------------------------------------- looks ----

/// The shaft's light: the sun straight above, the mouth shining a column down, lantern light
/// warm; by night the moon in its place.
fn shaft_sky(nth: usize) -> Sky {
    let day = nth == 0;
    Sky {
        sun: norm([0.05, 1.0, 0.07]),
        sun_light: if day { [3.4, 3.0, 2.3] } else { [0.5, 0.6, 1.0] },
        ambient: if day { [0.2, 0.26, 0.3] } else { [0.12, 0.14, 0.26] },
        torch: [2.1, 1.4, 0.7],
        fog: if day { [0.12, 0.2, 0.16] } else { [0.03, 0.05, 0.09] },
        fog_density: 0.014,
        beams: if day { 1.0 } else { 0.8 },
        ..if day { sky_noon() } else { sky_night() }
    }
}

/// Her light and her wings: she hovers at `at` with her wings beating.
fn fairy_at(s: &Shot, f: &mut Frame, at: V3, yaw: f32, glow: f32) {
    let p = fairy(s.kit, at, yaw, Pose::float(s.t));
    put(f, &p);
    wings_on(s.kit, f, &p, 1.0, (s.t * 7.0).sin() * 0.4, 200, None);
    aura(f, add(at, [0.0, 1.0, 0.0]), [1.6 * glow, glow, 0.7 * glow], 14.0, s.t);
}

// ------------------------------------------------------------------------------------ higher ----

/// Where he stands at the climb's end: the shaft's lip.
const LIP: V3 = [0.0, RIM, 7.3];

fn higher(s: &Shot, f: &mut Frame) {
    let k = s.k();
    let t_up = 0.76;
    let y_of = |k: f32| mix(6.0, RIM, 1.0 - (1.0 - clamp01(k / t_up)).powf(1.7));
    let y = y_of(k);
    f.sky = shaft_sky(s.line.nth);
    f.post.exposure = 1.05;
    f.post.bloom = 0.9;
    f.post.vignette = 0.5;
    draw_world(f, s.kit, "fall/shaft", Affine::ID);
    let phi = |t: f32| 0.6 + 0.5 * (t - s.line.from);
    let spin = phi(s.t);
    let walk = smooth((k - t_up) / (0.96 - t_up));
    let pos = [0.0, y, LIP[2] * walk];
    // (He rises on the axis, carried; then walks to the lip and turns to look down.)
    let turn = smooth((k - 0.9) / 0.08);
    let carried = Pose { arm_r: [2.8, 0.0, -0.2], arm_l: [2.8, 0.0, 0.2], ..Pose::float(s.t) };
    let mut p = hero(s.kit, pos, PI * turn, Pose::mix(&carried, &Pose::walk(s.t * 7.0), walk * (1.0 - turn)));
    p.light = [255, 110, 210, 0];
    put(f, &p);
    fairy_at(s, f, add(pos, [0.3 * spin.sin(), 3.6, 0.3 * spin.cos()]), spin + PI, 1.0 + 0.6 * s.line.nth as f32);
    f.lamps.push(Lamp { at: add(pos, [0.0, 1.0, 0.0]), colour: [1.2, 0.9, 0.6], reach: 9.0 });
    motes(f, add(pos, [0.0, 1.6, 0.0]), 4.0, 40 + 30 * s.line.nth, s.t, [1.4, 1.0, 0.6], 91);
    // (The eye climbs with him, below and behind, circling; at the end it settles behind his shoulder.)
    // (It rises above the rim while still inside the mouth, so it never sits in the ground slab.)
    let ride = [pos[0] + 6.0 * spin.cos(), pos[1] - 1.0 + 2.6 * smooth((k - 0.6) / 0.2), pos[2] + 6.0 * spin.sin()];
    let end = smooth((k - 0.78) / 0.22);
    let behind = [0.0, LIP[1] + 1.8, LIP[2] + 6.4];
    f.camera = look(mix3(ride, behind, end), mix3(add(pos, [0.0, 2.6, 0.0]), [0.0, RIM - 1.5, LIP[2] - 3.3], end), 1.0);
    // (The words stand on the wall opposite the eye as each is sung, either side of him; each rises
    // with him for a second, a little slower than he climbs, then stays as he climbs on. One sung
    // once he is up stands over the far rim, to one side of him or the other.)
    let n = 5;
    for i in 0..n {
        let t_i = s.t - s.at(i, n);
        let k_i = (t_i - s.line.from) / s.length();
        let up = k_i > 0.55;
        let side = if i % 2 == 0 { 1.0 } else { -1.0 } * if up { 0.65 } else { 0.45 };
        let rise = y_of(k.clamp(k_i, k_i + 1.0 / s.length())) - y_of(k_i);
        let yi = if up { RIM + 2.6 } else { y_of(k_i) + 5.5 + 1.6 * (i % 2) as f32 + 0.95 * rise };
        let ai = phi(t_i + 0.5) + PI + side;
        let at = [8.0 * ai.cos(), yi, 8.0 * ai.sin()];
        // (A word on the way up gives way to the next as that one is sung.)
        let next = if up || i + 1 >= n { 0.0 } else { smooth((s.at(i + 1, n) - 0.15) / 0.3) };
        let fade = (1.0 - smooth((k - k_i.max(0.58) - 0.16) / 0.1)) * (1.0 - next);
        let to_eye = norm(sub(f.camera.eye, at));
        let right = norm([to_eye[2], 0.0, -to_eye[0]]);
        light_word(f, s.kit, Font::Serif, s.text(i, n), at, right, [0.0, 1.0, 0.0], 3.2, [2.6 * fade, 2.3 * fade, 1.7 * fade, fade.max(0.001)], [1.3, 0.8, 0.3, 0.7 * fade], s.sung(i, n), false);
    }
    f.shadow = (pos, 30.0);
}

// -------------------------------------------------------------------------------------- fall ----

fn fall(s: &Shot, f: &mut Frame) {
    let n = 5;
    let last = s.line.words.last().map_or(s.line.from + 0.6 * s.length(), |w| w.from);
    let t_imp = (s.word(4, n).map_or(last, |w| w.from) + 0.42).min(s.line.until - 0.9);
    let dur = (t_imp - s.line.from).max(0.5);
    let drop = |t: f32| {
        let u = clamp01((t - s.line.from) / dur);
        RIM - (RIM - FLOOR) * (0.55 * u + 0.45 * u * u)
    };
    let u = clamp01(s.since() / dur);
    let m = (s.t - t_imp) / (s.line.until - t_imp).max(0.5);
    let y = drop(s.t);
    let out = smooth(s.since() / 0.7);
    let pos = [mix(LIP[0], -1.5, out), y, mix(LIP[2], 0.0, out)];
    f.sky = shaft_sky(s.line.nth);
    f.post.bloom = 0.9;
    f.post.vignette = 0.5;
    draw_world(f, s.kit, "fall/shaft", Affine::ID);
    let mut p = hero(s.kit, pos, mix(PI, 0.0, out), Pose::fall(s.t));
    p.light = if y > 8.0 { [255, 60, 210, 0] } else { [255, 170, 150, 0] };
    if m > 0.0 {
        // (He lands in the petals and lies there, face up.)
        let lie = smooth(m / 0.25);
        p = hero(s.kit, [pos[0], FLOOR - 0.5 * lie, pos[2]], 1.2 * lie, Pose::mix(&Pose::fall(s.t), &Pose::lie(), lie));
        p.turn = [-1.4 * lie, 0.0, 0.0];
        p.light = [255, 190, 120, 0];
        for c in 0..4 {
            burst(f, [pos[0], 1.3, pos[2]], s.t - t_imp, 40, 6.0, 1.8, [1.0; 3], s.kit.layer(&format!("particle/cherry_{}", c * 3)), 20 + c as u32);
        }
        petals(f, s.kit, [0.0, 4.0, 0.0], [12.0, 4.0, 12.0], 60, s.t);
        // (Then she glides down out of the light to the meadow.)
        let glide = smooth((m - 0.3) / 0.7);
        let at = mix3([3.0, 14.0, -9.0], MEET, glide);
        let fp = fairy(s.kit, at, PI, Pose::float(s.t));
        put(f, &fp);
        wings_on(s.kit, f, &fp, 1.0, (s.t * 6.0).sin() * 0.35, 220, None);
        aura(f, add(at, [0.0, 0.8, 0.0]), [1.4 * glide, 1.2 * glide, 1.5 * glide], 14.0, s.t);
    }
    put(f, &p);
    // (Each word stands where he will be as it is sung, below him and behind, and is written
    // into being from its first letter as he falls to it.)
    for i in 0..n {
        let Some(w) = s.word(i, n) else { continue };
        let Some(mesh) = s.kit.world(&format!("fall/{}/w{i}", s.line.index)) else { continue };
        let width = s.kit.cells(Font::Mine, s.text(i, n), 8).1.max(4) as f32;
        let sc = if i == 4 { (26.0 / width).clamp(0.9, 2.2) } else { (18.0 / width).clamp(0.9, 2.0) };
        let (x, base, z) = if i == 4 { (0.0, FLOOR, -11.5) } else { ([-1.5, 1.5, -1.0, 1.0][i], drop(w.from.max(s.line.from) + 0.5) - 1.0 - 4.0 * sc, -5.0 - 0.6 * i as f32) };
        let age = s.at(i, n);
        if age < 0.0 {
            continue;
        }
        let reach = ease_out(age / 0.5) * (width + 12.0);
        f.draws.push(Draw {
            at: Affine::at([x, base, z]).then_inner(&Affine::scale(sc)),
            dissolve: (reach < width + 11.5).then_some(Dissolve { origin: [-width / 2.0, 4.0, 0.0], radius: reach, edge: 4.0, colour: [1.6, 1.3, 0.8], inward: false }),
            ..Draw::new(&mesh)
        });
    }
    // (The eye falls with him, above and behind; at the ground it drops to the petals.)
    let low = smooth(m / 0.3);
    // (He leaves the lip first: the eye slides over the mouth, above the roof, and only then sinks
    // down the shaft after him; it never passes through the ring of ground around the mouth.)
    let lip = smooth(s.since() / 0.3);
    // (It sets off from where Higher left it, behind him over the lip, with the same width of view.)
    let eye_y = mix(RIM + 1.8 + 0.7 * lip, y + 1.8, smooth((s.since() - 0.3) / 0.6));
    // (The eye starts easing toward the petals just before he lands, so it does not stop dead with him.)
    let near = smooth((s.t - t_imp + 0.5) / 0.5);
    let eye = mix3([pos[0] * 0.5 - 0.5 * lip, eye_y, mix(LIP[2] + 6.4, 6.0, lip)], [-2.6 + 0.5 * m, 1.8, 3.8 - 0.4 * m], near);
    f.camera = look(eye, mix3([pos[0], y - 1.5 - 2.5 * smooth(s.since() / 0.8), pos[2] - 3.3], [0.0, 2.4, -7.0], near), mix(mix(1.0, 1.1, lip), 0.95, low));
    f.post.focus = mix(10.0, 5.5, low);
    f.post.aperture = 0.2 * low;
    f.lamps.push(Lamp { at: [0.0, 10.0, -9.0], colour: [1.2, 1.3, 1.0], reach: 24.0 });
    // (The shaking of the fall dies away over the landing instead of stopping in one frame.)
    shake(&mut f.camera, 0.1 * u * (1.0 - low), s.t);
    f.post.flash = [1.0, 1.0, 1.0, pulse(s.t - t_imp + 0.05, 0.05, 0.5) * 0.95];
    f.lamps.push(Lamp { at: [pos[0], y - 1.0, 3.0], colour: scale3([1.5, 1.25, 0.9], 1.0 + 0.7 * s.line.nth as f32), reach: 18.0 });
    f.shadow = (if m > 0.0 { [0.0, 2.0, 0.0] } else { pos }, 28.0);
}

// ---------------------------------------------------------------------------------- village ----

/// The heart's middle: in the void before the village, then over it.
const HEART: V3 = [0.0, 14.0, 0.0];

/// A heart of blocks about its middle: the pixel outline of white (`solid` false: one block
/// thick), or the big red one of five blocks' depth.
fn heart_world(size: i32, solid: bool) -> World {
    let mut w = World::new(Biome::default());
    let cells = heart(size);
    let set: HashSet<[i32; 2]> = cells.iter().copied().collect();
    let red = [b("red_concrete"), b("red_concrete"), b("redstone_block"), b("red_wool")];
    for [x, y] in cells {
        if solid {
            for z in -2..=2 {
                w.set([x, y, z], red[(cell(x, y, z, 15) * 4.0) as usize % 4]);
            }
        } else if [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|d| !set.contains(&[x + d[0], y + d[1]])) {
            w.set([x, y, 0], b("white_concrete"));
        }
    }
    w
}

/// A cottage with its corner posts, windows, door and pitched roof (a stepped one).
fn house(w: &mut World, [x0, z0]: [i32; 2], [wx, wz, h]: [i32; 3], walls: &str, roof: &str, k: i32) {
    let (log, glass, wall, top) = (b("dark_oak_log"), b("glass"), b(walls), b(roof));
    w.fill([x0, 0, z0], [x0 + wx - 1, 0, z0 + wz - 1], b("spruce_planks"));
    for y in 1..=h {
        for x in x0..x0 + wx {
            for z in z0..z0 + wz {
                let (ex, ez) = (x == x0 || x == x0 + wx - 1, z == z0 || z == z0 + wz - 1);
                if ex || ez {
                    let door = y <= 2 && z == z0 + wz / 2 && (x == x0 || x == x0 + wx - 1) && (x0 < 0) == (x > x0);
                    w.set([x, y, z], if door { Block::AIR } else if ex && ez { log } else if y == 3 && (x + z + k) % 3 == 0 { glass } else { wall });
                }
            }
        }
    }
    for l in 0..=wx / 2 {
        for x in x0 - 1 + l..=x0 + wx - l {
            for z in z0 - 1..=z0 + wz {
                w.set([x, h + 1 + l, z], top);
            }
        }
    }
}

/// A big red mushroom cottage.
fn mushroom(w: &mut World, [x, z]: [i32; 2]) {
    let (stem, cap, spot) = (b("mushroom_stem"), b("red_mushroom_block"), b("white_wool"));
    w.fill([x - 1, 1, z - 1], [x + 1, 5, z + 1], stem);
    for (y, r) in [(6, 6.0), (7, 5.0), (8, 3.5), (9, 1.8)] {
        for dx in -6..=6i32 {
            for dz in -6..=6i32 {
                if ((dx * dx + dz * dz) as f32) < r * r {
                    w.set([x + dx, y, z + dz], if y >= 7 && cell(x + dx, y, z + dz, 16) < 0.15 { spot } else { cap });
                }
            }
        }
    }
}

/// The village: a cobbled road from the south to a plaza, cottages and a mushroom house along it,
/// lantern posts, trees, flowers.
fn village() -> World {
    let mut w = World::new(Biome::default());
    w.fill([-34, -2, -46], [34, -1, 32], b("dirt"));
    w.fill([-34, 0, -46], [34, 0, 32], b("grass_block"));
    for x in -3..=2 {
        for z in -46..=32 {
            w.set([x, 0, z], if cell(x, 0, z, 17) < 0.35 { b("mossy_cobblestone") } else if cell(x, 0, z, 18) < 0.5 { b("cobblestone") } else { b("stone_bricks") });
        }
    }
    for x in -9..=8 {
        for z in -6..=8 {
            let d = ((x as f32 - 0.0).powi(2) + (z as f32 - 1.0).powi(2)).sqrt();
            if d < 8.0 {
                w.set([x, 0, z], if cell(x, 0, z, 17) < 0.4 { b("mossy_stone_bricks") } else { b("stone_bricks") });
            }
        }
    }
    let kinds = [("oak_planks", "spruce_planks"), ("stone_bricks", "dark_oak_planks"), ("birch_planks", "cherry_planks"), ("spruce_planks", "stone_bricks")];
    for (k, z) in [-40, -31, -22, -13].into_iter().enumerate() {
        house(&mut w, [-13, z], [7, 7, 4 + (k as i32 % 2)], kinds[k].0, kinds[k].1, k as i32);
        if k != 0 {
            house(&mut w, [7, z + 2], [7, 7, 4 + ((k as i32 + 1) % 2)], kinds[3 - k].0, kinds[3 - k].1, k as i32 + 1);
        }
    }
    mushroom(&mut w, [11, -38]);
    for z in (-44..=10).step_by(6) {
        for x in [-4, 3] {
            w.set([x, 1, z], b("oak_fence"));
            w.set([x, 2, z], b("oak_fence"));
            w.set([x, 3, z], b("lantern"));
        }
    }
    for p in [[-22, -30], [-24, -12], [22, -26], [24, -8], [-20, 14], [20, 16], [-16, 24], [16, 26]] {
        tree(&mut w, [p[0], 1, p[1]], 5, if p[0] < 0 { "oak" } else { "cherry" });
    }
    for x in -33..=33 {
        for z in -45..=31 {
            if w.get([x, 0, z]) == b("grass_block") && x.abs() > 3 {
                grow(&mut w, x, 1, z, 0.1);
            }
        }
    }
    w
}

/// A word of blocks for the village road, its own stuff for each of the three.
fn village_word(kit: &Kit, text: &str, i: usize) -> World {
    let mut w = World::new(Biome::default());
    let stuff = [["quartz_block", "calcite"], ["stone_bricks", "mossy_stone_bricks"], ["calcite", "white_wool"]][i.min(2)].map(b);
    build_word(&mut w, kit, text, Font::Mine, 8, [0, 0, 0], 2, |x, y, z| stuff[(cell(x, y, z, 19) * 2.0) as usize % 2]);
    w
}

// ---------------------------------------------------------------------------------- library ----

/// A library desk under lanterns: shelves of books round it, candles and a lantern on it, and an
/// cover and a red ribbon (its pages are `leaf`s).
fn library() -> World {
    let mut w = World::new(Biome::default());
    let (oak, shelf, log) = (b("dark_oak_planks"), b("bookshelf"), b("dark_oak_log"));
    w.fill([-17, 0, -17], [17, 0, 17], oak);
    w.fill([-17, 15, -17], [17, 16, 17], oak);
    w.fill([-17, 1, 12], [17, 14, 13], shelf);
    w.fill([-17, 1, -17], [-16, 14, 13], shelf);
    w.fill([16, 1, -17], [17, 14, 13], shelf);
    w.fill([-17, 1, -17], [17, 14, -16], shelf);
    w.fill([-11, 4, -8], [11, 4, 8], oak);
    for [x, z] in [[-11, -8], [11, -8], [-11, 8], [11, 8]] {
        w.fill([x, 1, z], [x, 3, z], log);
    }
    w.fill([-9, 5, -6], [9, 5, 6], b("spruce_planks"));
    w.fill([0, 6, -5], [0, 6, 5], b("spruce_planks"));
    w.fill([0, 7, -6], [0, 7, -9], b("red_carpet"));
    for (x, z, name) in [(-10, 1, "white_candles"), (-9, 3, "candles"), (-10, 4, "candles"), (10, 2, "lantern"), (9, -3, "white_candles")] {
        w.set([x, 5, z], b(name));
    }
    for [x, z] in [[-8, -8], [8, -8], [-8, 8], [8, 8], [0, 0]] {
        for y in 12..=14 {
            w.set([x, y, z], b("iron_chain"));
        }
        w.set([x, 11, z], b("hanging_lantern"));
    }
    w
}

/// One leaf of the open book: a stack of pages of 8 by 11 blocks, `side` 1 on the right of the
/// spine (x from 0), -1 on the left.
fn leaf(side: i32) -> World {
    let mut w = World::new(Biome::default());
    let (lo, hi) = (if side > 0 { 0 } else { -8 }, if side > 0 { 7 } else { -1 });
    w.fill([lo, 0, -5], [hi, 1, 5], b("quartz_block"));
    w
}

/// Lines of small writing for the book's pages (no real words: made-up letters), laid in the x-y
/// plane, a page wide.
fn page_text(kit: &Kit) -> World {
    let mut w = World::new(Biome::default());
    let ink = b("black_wool");
    let letters = b"aeioustnrlmdcphb";
    for row in 0..18usize {
        let text: String = (0..24).map(|c| if rnd(row * 31 + c, 78) < 0.17 { ' ' } else { letters[(rnd(row * 31 + c, 77) * letters.len() as f32) as usize % letters.len()] as char }).collect();
        build_word(&mut w, kit, &text, Font::Mine, 8, [0, -11 * row as i32, 0], 1, |_, _, _| ink);
    }
    w
}

// ------------------------------------------------------------------------------------ fairy ----

/// Her place while she glides in over the meadow and hovers there.
const MEET: V3 = [1.0, 3.4, -2.5];

/// Her wings spread behind `p`, beating by `flap`, the word `label` inlaid across them in yellow
/// glass (twice the game's pixels where it fits).
fn wings_labelled(kit: &Kit, f: &mut Frame, p: &Player, flap: f32, label: Option<&str>) {
    let back = Affine::euler(p.turn).dir([0.0, 1.35 * p.size, -0.25 * p.size]);
    let w = Wings { at: add(p.at, back), turn: p.turn, span: 3.6 * p.size, open: 1.0, flap, glow: 220 };
    let cells = label.filter(|l| !l.is_empty()).map(|l| {
        let (cells, width) = kit.cells(Font::Mine, l, 8);
        let k = if width <= 28 { 2 } else { 1 };
        cells.iter().flat_map(|&[x, y]| (0..k * k).map(move |q| [k * x + q % k, k * y + q / k])).collect::<Vec<_>>()
    });
    actors::wings(&w, kit.pack.as_ref(), cells.as_deref(), &mut f.live[2]);
}

/// A light word standing in the world, facing the eye.
#[allow(clippy::too_many_arguments)]
fn say(s: &Shot, f: &mut Frame, font: Font, text: &str, at: V3, cap: f32, reveal: f32, fill: [f32; 4], halo: [f32; 4]) {
    let (right, up) = facing(&f.camera, at);
    light_word(f, s.kit, font, text, at, right, up, cap, fill, halo, reveal, false);
}

fn fairy_line(s: &Shot, f: &mut Frame) {
    let n = 8;
    let (t, from) = (s.t, s.line.from);
    let at = |i: usize| s.word(i, n).map_or(from, |w| w.from);
    let (t3, t4, t7) = (at(3).max(from + 0.25), at(4).max(from + 0.6), at(7).max(from + 1.2));
    let void = smooth((t - (t4 - 0.3)) / 0.7);
    let mist = smooth((t - t3) / (t4 - t3).max(0.4) * 1.2);
    let town = smooth((t - (t7 + 0.4)) / 0.8);
    // (She rises from the meadow to the heart as it is drawn; he is lifted after her.)
    let up = smooth((t - (t4 - 0.2)) / 1.0);
    let hot = [1.4 + 0.4 * s.line.nth as f32, 1.2, 1.5];
    let far = smooth((t - (t7 + 0.6)) / 1.2);
    let pf = mix3(mix3(MEET, [2.6, 13.3, -2.0], up), [1.8, 12.0, -6.0], far);
    let aside = mix3([-1.5, FLOOR - 0.5, 0.0], [-4.2, 2.6, -0.8], smooth((t - (from + 0.15)) / (t3 - from + 1.0)));
    let ph = mix3(mix3(aside, [-2.6, 12.2, -2.0], up), [-2.2, 11.2, -6.0], far);
    // (The eye: low behind her at first, then close on her wings, then front of the heart, then back along the road.)
    let keys = [(from, [-2.1, 1.8, 3.4]), (t3 + 0.2, [0.4, 3.6, 2.4]), (t4 - 0.3, [-2.2, 4.1, 1.2]), (t4 + 0.3, [-3.0, 13.6, -15.0]), (t7, [1.0, 13.8, -14.0]), (s.line.until, [0.0, 2.6, -30.0])];
    let looks = [(from, [0.0, 2.4, -7.0]), (t3 + 0.2, [0.9, 3.9, -2.5]), (t4 - 0.3, [0.9, 4.3, -2.0]), (t4 + 0.3, [1.0, 13.6, 0.0]), (t7, [0.5, 13.8, 0.0]), (s.line.until, HEART)];
    f.camera = look(rail(&keys, t), rail(&looks, t), mix(0.95, 1.0, void));
    f.post.focus = mix(5.5, 10.0, up);
    f.post.aperture = 0.2 * (1.0 - up) * (1.0 - smooth((t - from - 0.6) / 0.6));
    let lift = smooth((t - (from + 0.3)) / (t3 - from + 1.0));
    let mut h = hero(s.kit, ph, mix(1.2, 0.0, lift), Pose::mix(&Pose::mix(&Pose::fall(t), &Pose::lie(), 1.0 - lift), &Pose::float(t), lift));
    h.turn = [-1.4 * (1.0 - lift), 0.0, 0.0];
    h.light = [255, 190, 130, 0];
    put(f, &h);
    let fy = mix(PI, 0.0, void);
    let p = fairy(s.kit, pf, fy, Pose::float(t));
    put(f, &p);
    let label = (s.at(3, n) >= 0.0 && t < t7 + 0.2).then(|| s.text(3, n));
    wings_labelled(s.kit, f, &p, (t * 6.0).sin() * 0.35, label);
    aura(f, add(pf, [0.0, 0.8, 0.0]), scale3(hot, 1.0), 14.0, t);
    // (The meadow is the world until it drains of colour and falls away from her; then the void.)
    if let Some(d) = draw_world(f, s.kit, "fall/shaft", Affine::ID) {
        d.saturation = 1.0 - mist;
        d.dissolve = (void > 0.0).then_some(Dissolve { origin: pf, radius: void * 70.0, edge: 8.0, colour: [1.4, 1.4, 1.5], inward: true });
        if void >= 1.0 {
            f.draws.pop();
        }
    }
    let word = format!("fall/{}/w4", s.line.index - 1);
    if let (Some(mesh), false) = (s.kit.world(&word), void >= 1.0) {
        let width = s.kit.cells(Font::Mine, &s.text(4, 5), 8).1.max(4) as f32;
        let (o, sc) = ([0.0, FLOOR, -11.5], (26.0 / width).clamp(0.9, 2.2));
        // (It drains with the shaft, from her; a dissolve is measured in the word's own blocks.)
        let from = sub(pf, o).map(|v| v / sc);
        f.draws.push(Draw { at: Affine::at(o).then_inner(&Affine::scale(sc)), saturation: 1.0 - mist, dissolve: (void > 0.0).then_some(Dissolve { origin: from, radius: void * 70.0 / sc, edge: 8.0, colour: [1.4, 1.4, 1.5], inward: true }), ..Draw::new(&mesh) });
    }
    f.sky = sky_mix(&shaft_sky(s.line.nth), &sky_void([0.0; 3]), smooth((t - (t4 - 0.3)) / 0.3));
    f.post.bloom = 0.9;
    f.post.flash = [1.0, 1.0, 1.0, pulse(t - (t4 + 0.55), 0.06, 0.3) * 0.9 + pulse(t - (t7 + 0.5), 0.06, 0.4) * 0.5];
    // (The void: stars, the heart's white outline drawn in, the words floating in it.)
    if void > 0.0 {
        let k = smooth((t - (t4 - 0.25)) / 0.7);
        if let Some(mesh) = s.kit.world("fall/outline") {
            f.draws.push(Draw { at: Affine::at(HEART).then_inner(&Affine::scale(0.8)), alpha: 1.0 - smooth((t - (t7 + 0.7)) / 0.4), glow: 2.5, dissolve: Some(Dissolve { origin: [0.0, 0.0, 0.0], radius: k * 18.0, edge: 3.0, colour: [1.5, 1.5, 1.5], inward: false }), ..Draw::new(&mesh) });
        }
        motes(f, add(HEART, [0.0, 0.0, -4.0]), 22.0, 90, t, [1.3, 1.3, 1.5], 41);
        f.lamps.push(Lamp { at: add(HEART, [0.0, 0.0, -5.0]), colour: [2.5 * (1.0 - town), 2.5 * (1.0 - town), 2.8 * (1.0 - town)], reach: 30.0 });
        for (i, (dx, dy, font, cap, up_case)) in [(-5.0, 4.9, Font::Serif, 1.4, true), (-0.5, 2.4, Font::Script, 3.8, false), (5.4, -3.4, Font::Serif, 1.3, true)].into_iter().enumerate() {
            let text = if up_case { s.text(4 + i, n).to_uppercase() } else { s.text(4 + i, n).to_string() };
            say(s, f, font, &text, add(HEART, [dx, dy, 0.6]), cap, s.sung(4 + i, n), [2.4, 2.4, 2.6, 1.0], [1.0, 1.0, 1.4, 0.5]);
        }
    }
    // (The word of the cursive: written across the heart and carried on over the village.)
    let width = word_width(s.kit, Font::Script, s.text(7, n), 1.0).max(1.0);
    say(s, f, Font::Script, s.text(7, n), add(HEART, [0.0, 3.0, 0.8]), (24.0 / width).clamp(1.2, 3.6), s.sung(7, n), [2.2, 1.9, 2.6, 1.0], [1.4, 0.7, 1.6, 0.8]);
    if town > 0.0 {
        let reach = town * 90.0;
        if let Some(d) = draw_world(f, s.kit, "fall/village", Affine::ID) {
            d.dissolve = (town < 1.0).then_some(Dissolve { origin: HEART, radius: reach, edge: 10.0, colour: [1.4, 1.2, 1.0], inward: false });
        }
        village_sky(f, s.line.nth, town);
    }
    if let Some(mesh) = s.kit.world("fall/heart") {
        let g = smooth((t - (t7 + 0.2)) / 0.9);
        f.draws.push(Draw { at: Affine::at(HEART).then_inner(&Affine::scale(1.0 + 0.5 * g)), alpha: g.max(0.001), glow: 1.4, ..Draw::new(&mesh) });
        f.lamps.push(Lamp { at: add(HEART, [0.0, 0.0, -6.0]), colour: [2.2 * g, 0.25 * g, 0.3 * g], reach: 30.0 });
    }
    f.shadow = (pf, 28.0);
}

/// The village's light: a bright pink morning, by night moonlit and lantern-lit.
fn village_sky(f: &mut Frame, nth: usize, k: f32) {
    let sky = if nth == 0 { Sky { beams: 1.0, ..sky_dawn() } } else { sky_night() };
    f.sky = sky_mix(&f.sky, &sky, k);
}

/// `v` times `k`.
fn scale3(v: V3, k: f32) -> V3 {
    v.map(|c| c * k)
}

// ------------------------------------------------------------------------------------- book ----

fn book(s: &Shot, f: &mut Frame) {
    let n = 6;
    let (t, from) = (s.t, s.line.from);
    let t3 = s.word(3, n).map_or(from + 1.6, |w| w.from).max(from + 0.9);
    let flash = pulse(t - (t3 - 0.3), 0.15, 0.3);
    f.post.flash = [1.0, 1.0, 1.0, flash];
    if t < t3 {
        // (Down the road toward the plaza, faster, under the heart; its words stand on the road ahead.)
        // (It runs on into the cut under the flash, and turns down from the heart, where the last line left it.)
        let go = |t: f32| mix(-30.0, -9.0, ease_in(clamp01((t - from) / (t3 - from))));
        let cz = go(t);
        f.camera = look([0.0, 2.6 + 0.8 * smooth((t - from) / (t3 - from)), cz], mix3(HEART, [0.0, 10.0, 0.0], smooth((t - from) / 0.8)), 1.0);
        f.sky = if s.line.nth == 0 { Sky { beams: 1.0, ..sky_dawn() } } else { sky_night() };
        draw_world(f, s.kit, "fall/village", Affine::ID);
        if let Some(mesh) = s.kit.world("fall/heart") {
            f.draws.push(Draw { at: Affine::at(HEART).then_inner(&Affine::scale(1.5)), glow: 1.4, ..Draw::new(&mesh) });
        }
        f.lamps.push(Lamp { at: add(HEART, [0.0, 0.0, -6.0]), colour: [2.2, 0.25, 0.3], reach: 30.0 });
        let drift = [0.0, 3.0, 6.0].map(|c| c * smooth((t - from) / (t3 - from)));
        let (mut hp, mut fp) = (hero(s.kit, add([-2.2, 11.2, -6.0], drift), 0.0, Pose::float(t)), fairy(s.kit, add([1.8, 12.0, -6.0], drift), 0.0, Pose::float(t)));
        hp.light = [255, 200, 160, 0];
        fp.glow = 40;
        put(f, &hp);
        put(f, &fp);
        wings_on(s.kit, f, &fp, 1.0, (t * 6.0).sin() * 0.35, 220, None);
        for i in 0..3 {
            let Some(w) = s.word(i, n) else { continue };
            let Some(mesh) = s.kit.world(&format!("fall/{}/v{i}", s.line.index)) else { continue };
            let age = s.at(i, n);
            if age < 0.0 {
                continue;
            }
            let wd = s.kit.cells(Font::Mine, s.text(i, n), 8).1.max(4) as f32;
            let sc = (13.0 / wd).clamp(0.8, 1.6);
            let x = [-4.0, 4.0, -1.0][i];
            let z = go(w.from) + 13.0 + 3.0 * i as f32;
            let reach = ease_out(age / 0.5) * (wd + 12.0);
            f.draws.push(Draw {
                at: Affine::at([x, 0.0, z]).then_inner(&Affine::turn(1, PI)).then_inner(&Affine::scale(sc)),
                dissolve: (reach < wd + 11.5).then_some(Dissolve { origin: [wd / 2.0, 4.0, 0.0], radius: reach, edge: 4.0, colour: [1.6, 1.4, 1.0], inward: false }),
                // (A word fades out before the eye reaches it, so the eye never walks through its letters.)
                alpha: smooth((z - cz - 2.0) / 6.0),
                ..Draw::new(&mesh)
            });
        }
        motes(f, [0.0, 4.0, cz + 6.0], 10.0, 60, t, [1.4, 1.3, 1.0], 55);
        f.post.exposure = mix(1.0, 1.1, smooth((t - from) / 0.8));
        f.shadow = ([0.0, 2.0, cz + 10.0], 30.0);
        return;
    }
    // (Into the library: the open book on the desk, its words in gold on the pages; the eye pushes in until a page fills the screen.)
    let k = clamp01((t - t3) / (s.line.until - t3).max(0.5));
    let dive = ease_in(k);
    f.sky = Sky { sun_light: [0.0; 3], ambient: [0.4, 0.3, 0.2], torch: [2.8, 1.9, 1.0], beams: 0.0, clouds: 0.0, sun_disc: 0.0, fog: [0.08, 0.05, 0.03], fog_density: 0.012, ..sky_cave() };
    draw_world(f, s.kit, "fall/library", Affine::ID);
    // (The leaves lie tilted up from the spine; their writing lies in their plane.)
    let text = s.kit.world("fall/page");
    for (side, name) in [(1.0, "fall/leaf_r"), (-1.0, "fall/leaf_l")] {
        let tilt = Affine::at([0.0, 6.0, 0.0]).then_inner(&Affine::turn(2, 0.17 * side));
        if let Some(mesh) = s.kit.world(name) {
            f.draws.push(Draw { at: tilt, ..Draw::new(&mesh) });
        }
        if let Some(mesh) = &text {
            f.draws.push(Draw { at: tilt.then_inner(&Affine::at([4.5 * side, 2.1, 4.3])).then_inner(&Affine::turn(0, PI / 2.0)).then_inner(&Affine::turn(1, PI)).then_inner(&Affine::scale(0.05)), ..Draw::new(mesh) });
        }
    }
    f.lamps.push(Lamp { at: [0.0, 11.0, 0.0], colour: [1.8, 1.3, 0.8], reach: 26.0 });
    f.lamps.push(Lamp { at: [-10.0, 7.0, 2.0], colour: [2.0, 1.2, 0.6], reach: 10.0 });
    f.lamps.push(Lamp { at: [10.0, 7.0, 2.0], colour: [2.0, 1.4, 0.7], reach: 10.0 });
    let eye = mix3(mix3([0.0, 14.5, -14.2], [1.0, 11.0, -7.0], smooth(k * 1.4)), [4.6, 10.5, 0.0], dive);
    let at = mix3(mix3([0.0, 5.5, 1.5], [0.5, 7.0, 0.0], smooth(k * 1.4)), [4.6, 8.8, 0.04], dive);
    f.camera = look(eye, at, mix(0.95, 0.8, dive));
    f.post.exposure = mix(1.35, 1.3, dive);
    f.post.focus = len(sub(at, eye));
    f.post.aperture = 0.1;
    let flat = [0.0, 0.3, 0.95];
    let gold = ([1.1, 0.6, 0.06, 1.0], [1.5, 0.75, 0.1, 0.6]);
    for (i, (at, cap)) in [([0.8, 8.25, -2.8], 1.3), ([2.0, 8.45, -1.2], 1.0), ([3.6, 8.7, -0.2], 0.8)].into_iter().enumerate() {
        let text = s.text(3 + i, n);
        let reveal = s.sung(3 + i, n);
        // (The eye dives at the last one: it fades as the eye comes down on it.)
        let near = smooth((len(sub(at, eye)) - 1.5) / 2.0);
        let (fill, halo) = ([gold.0[0], gold.0[1], gold.0[2], near], [gold.1[0], gold.1[1], gold.1[2], 0.9 * near]);
        light_word(f, s.kit, Font::Script, text, at, [-1.0, 0.0, 0.0], flat, cap, fill, halo, reveal, false);
    }
    motes(f, [0.0, 8.0, 0.0], 7.0, 40, t, [1.8, 1.4, 0.8], 61);
    f.shadow = ([0.0, 5.0, 0.0], 24.0);
}

pub fn draw(s: &Shot, f: &mut Frame) {
    match s.line.place {
        Place::Higher => higher(s, f),
        Place::Fall => fall(s, f),
        Place::Fairy => fairy_line(s, f),
        _ => book(s, f),
    }
}
