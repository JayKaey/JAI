//! Block World's film: the chorus from the spell to its end (Spell, Daring, Took, Real), and the song's ending. Each line's words stand in light over a plain world until its
//! scenes are built.

use crate::mc_actors::Pose;
use crate::mc_film::*;
use crate::mc_render::{Camera, Dissolve, Frame, Lamp, Sky, Sprite, SPOT};
use crate::mc_world::{add, b, cube, flag, norm, scale, sub, Affine, Biome, Block, BlockDef, World, V3};
use crate::party_styles::Place;
use std::collections::HashSet;

const PI: f32 = std::f32::consts::PI;

pub fn prepare(line: &Line, plan: &mut Plan) {
    match line.place {
        Place::Spell => spell_plan(plan),
        Place::Daring => daring_plan(line, plan),
        Place::Took => took_plan(plan),
        _ => real_plan(line, plan),
    }
}

pub fn draw(s: &Shot, f: &mut Frame) {
    match s.line.place {
        Place::Spell => spell(s, f),
        Place::Daring => daring(s, f),
        Place::Took => took(s, f),
        _ => real(s, f),
    }
}

// ---------------------------------------------------------------------------------- shared ----

/// Seconds into the line at which the `i`-th of `n` words begins.
fn when(s: &Shot, i: usize, n: usize) -> f32 {
    s.since() - s.at(i, n)
}

/// How far the `i`-th of `n` words is written (0-1): left to right over the time it is sung.
fn write(s: &Shot, i: usize, n: usize) -> f32 {
    let d = s.word(i, n).map_or(0.4, |w| (w.to - w.from).max(0.3));
    clamp01(s.at(i, n) / (d * 1.2))
}

/// Pictures in blocks: `rows` top first, one block to a letter; `key` says which block a letter
/// is (None: nothing). They stand in the x-y plane from `at`.
fn art(w: &mut World, rows: &[&str], at: [i32; 3], key: impl Fn(char) -> Option<Block>) {
    for (j, row) in rows.iter().enumerate() {
        for (i, c) in row.chars().enumerate() {
            if let Some(block) = key(c) {
                w.set([at[0] + i as i32, at[1] + (rows.len() - 1 - j) as i32, at[2]], block);
            }
        }
    }
}

/// The cells of a heart `size` across, about `c` in the x-z plane, its point toward +z.
fn heart_at(size: i32, c: [i32; 2]) -> Vec<[i32; 2]> {
    heart(size).into_iter().map(|[x, y]| [c[0] + x, c[1] - y]).collect()
}

/// A block lit by itself (white as a moon): `glow` for how strongly.
fn lit(name: &str, tex: &'static str, glow: u8) -> Block {
    BlockDef::new(name, cube(tex)).light(15, glow).flags(flag::BRIGHT).add()
}

fn lamp(f: &mut Frame, at: V3, colour: [f32; 3], reach: f32) {
    f.lamps.push(Lamp { at, colour, reach });
}

/// A glowing spot of light (a beam's dust, a spark).
fn spot(f: &mut Frame, at: V3, size: f32, colour: [f32; 3], alpha: f32) {
    f.sprites.push(Sprite { at, size, spin: 0.0, layer: SPOT, colour: [colour[0], colour[1], colour[2], alpha], add: true });
}

/// A camera with its own `up` (for rolls, and for looking straight down).
fn view(eye: V3, at: V3, up: V3, fov: f32) -> Camera {
    Camera { up: norm(up), ..look(eye, at, fov) }
}

/// A flash of `colour`, `k` of the way in, eased: it is added to the light before the tone curve,
/// so a straight ramp jumped from black to grey in its first frame.
fn flash(f: &mut Frame, colour: [f32; 3], k: f32) {
    f.post.flash = [colour[0], colour[1], colour[2], smooth(k)];
}

/// The ways right and up of a word laid on the floor, turned by `yaw`, read from the south with
/// the north at the top of the picture.
fn flat(yaw: f32) -> (V3, V3) {
    let (s, c) = yaw.sin_cos();
    ([c, 0.0, -s], [-s, 0.0, -c])
}

// ------------------------------------------------------------------------------------ spell ----

/// Where the pit under the book stands (its heart's middle cell, x and z) and how deep it goes.
const PIT: [i32; 2] = [7, 1];
const DEPTH: i32 = 40;

fn spell_plan(plan: &mut Plan) {
    plan.world("spell/book", |_| book());
    plan.world("spell/patch", |_| {
        let mut w = World::new(Biome::default());
        for [x, z] in heart_at(8, PIT) {
            w.set([x, 1, z], b("calcite"));
            w.set([x, 2, z], b("calcite"));
        }
        w
    });
    plan.world("spell/vortex", |_| vortex());
    for (k, rows) in popups().into_iter().enumerate() {
        plan.world(&format!("spell/popup{k}"), move |_| {
            let mut w = World::new(Biome::default());
            art(&mut w, &rows, [0, 0, 0], |c| {
                let n = match c {
                    'r' => "red_wool",
                    'p' => "pink_wool",
                    'b' => "light_blue_wool",
                    'y' => "yellow_wool",
                    'w' => "white_wool",
                    'g' => "lime_wool",
                    'n' => "brown_wool",
                    _ => return None,
                };
                Some(b(n))
            });
            w
        });
    }
}

/// The pop-ups of the pages (a castle, a tree, a mushroom house) as pictures of blocks.
fn popups() -> [Vec<&'static str>; 3] {
    [
        vec![
            "..r....y....r..",
            "..rr..yyy..rr..",
            ".ppp..www..ppp.",
            ".pbp..wbw..pbp.",
            ".ppp.wwwww.ppp.",
            ".ppwwwwwwwwwppp",
            ".ppwbwwwwwbwppp",
            ".ppwwwbbbwwwppp",
            ".ppwwwbbbwwwppp",
            ".ppwwwwwwwwwppp",
        ],
        vec!["...ggg...", "..ggggg..", ".ggggggg.", "ggggggggg", ".ggggggg.", "..ggggg..", "....n....", "....n....", "....n....", "....n...."],
        vec!["...rrrrr...", "..rrwrrwr..", ".rrrrrrrrr.", "rrwrrrrrwrr", "...wwwww...", "...wwywww..", "...wwywww.."],
    ]
}

fn book() -> World {
    let mut w = World::new(Biome::default());
    let (wood, cover, trim, page, text) = (b("dark_oak_planks"), b("brown_wool"), b("gold_block"), b("calcite"), b("light_gray_wool"));
    w.fill([-34, -3, -24], [34, -1, 18], wood);
    w.fill([-15, 0, -11], [15, 0, 11], cover);
    for x in -15..=15 {
        w.set([x, 0, -11], trim);
        w.set([x, 0, 11], trim);
    }
    for z in -11..=11 {
        w.set([-15, 0, z], trim);
        w.set([15, 0, z], trim);
    }
    w.fill([-14, 1, -10], [14, 2, 10], page);
    // (The gutter dips; lines of writing run over each page.)
    w.fill([0, 2, -10], [0, 2, 10], Block::AIR);
    for z in (-8..=8).step_by(2) {
        for x in 2..=12 {
            for side in [-1, 1] {
                if rnd((x * 31 + z * 7 + side * 977 + 4000) as usize, 3) < 0.82 {
                    w.set([side * x, 2, z], text);
                }
            }
        }
    }
    // (The shelves behind, and candles.)
    w.fill([-34, -1, -25], [34, 16, -25], b("bookshelf"));
    for (x, z) in [(-20, -8), (20, -9), (-22, 8)] {
        w.set([x, 0, z], b("white_candles"));
    }
    w.set([22, 0, 5], b("lantern"));
    // (The pit: its mass, then a heart cut through the book and the desk, wider as it goes down.)
    let size_at = |y: i32| 8 + (((2 - y).max(0) as f32) * 0.3) as i32;
    for y in -DEPTH - 4..=-1 {
        for [x, z] in heart_at(size_at(y) + 9, PIT) {
            let name = match rnd((x * 131 + y * 17 + z * 7 + 9000) as usize, 5) {
                r if r < 0.45 => "deepslate_bricks",
                r if r < 0.65 => "tuff",
                r if r < 0.8 => "cobbled_deepslate",
                r if r < 0.9 => "dripstone_block",
                r if r < 0.96 => "amethyst_block",
                _ => "calcite",
            };
            w.put([x, y, z], b(name));
        }
    }
    let hole: HashSet<[i32; 2]> = heart_at(8, PIT).into_iter().collect();
    for y in -DEPTH..=2 {
        for [x, z] in heart_at(size_at(y), PIT) {
            w.set([x, y, z], Block::AIR);
        }
    }
    // (A lip of torn paper stands about the hole.)
    for &[x, z] in &hole {
        for [dx, dz] in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let p = [x + dx, z + dz];
            if !hole.contains(&p) && !w.get([p[0], 2, p[1]]).is_air() {
                w.set([p[0], 3, p[1]], page);
            }
        }
    }
    for [x, z] in heart_at(size_at(-DEPTH) + 2, PIT) {
        w.set([x, -DEPTH - 1, z], b("purple_concrete"));
    }
    // (Crystals studding the walls.)
    for k in 0..220 {
        let y = -DEPTH + 2 + (rnd(k, 61) * (DEPTH as f32 - 6.0)) as i32;
        let cells = heart_at(size_at(y), PIT);
        let [x, z] = cells[(rnd(k, 62) * cells.len() as f32) as usize % cells.len()];
        if w.get([x, y, z]).is_air() && !w.get([x, y - 1, z]).is_air() {
            w.set([x, y, z], b(["amethyst_cluster", "large_amethyst_bud", "medium_amethyst_bud"][k % 3]));
        }
    }
    w
}

/// The heart-shaped vortex of amethyst on the pit's floor, about its own middle cell.
fn vortex() -> World {
    let mut w = World::new(Biome::default());
    for [x, z] in heart_at(20, [0, 0]) {
        let (r, a) = (((x * x + z * z) as f32).sqrt(), (z as f32).atan2(x as f32));
        let v = (a * 5.0 / (2.0 * PI) + r * 0.16).rem_euclid(1.0);
        let (name, h) = if v < 0.4 {
            ("amethyst_block", 1)
        } else if v < 0.55 {
            ("budding_amethyst", 1)
        } else {
            ("purple_concrete", 0)
        };
        for y in 0..=h {
            w.set([x, y, z], b(name));
        }
        if v < 0.4 && rnd((x * 17 + z * 91 + 500) as usize, 8) > 0.86 {
            w.set([x, 2, z], b("amethyst_cluster"));
        }
    }
    w
}

fn sky_study() -> Sky {
    Sky { top: [0.03, 0.02, 0.02], horizon: [0.05, 0.035, 0.03], sun: norm([0.35, 0.9, 0.45]), sun_light: [2.6, 1.9, 1.2], sun_disc: 0.0, ambient: [0.5, 0.42, 0.38], fog: [0.04, 0.03, 0.03], fog_density: 0.004, beams: 0.0, clouds: 0.0, ..Sky::default() }
}

/// When the dive begins (s into the line): a little before the first word of the pit.
fn dive_at(s: &Shot) -> f32 {
    (when(s, 4, 7) - 0.6).clamp(1.0, s.length() - 2.0)
}

/// The eye `since` seconds into the line: over the pages, then down the pit in a spiral.
fn spell_camera(s: &Shot, since: f32) -> Camera {
    let td = dive_at(s);
    let k = smooth(since.min(td) / td.max(0.1));
    let (pre_eye, pre_at) = (mix3([0.0, 17.0, 13.0], [4.5, 13.0, 9.0], k), mix3([1.0, 3.0, 2.0], [5.0, 3.0, 1.0], k));
    let u = (since - td).max(0.0);
    let p = clamp01(u / (s.length() - td).max(1.0));
    let a = 0.5 + 4.8 * smooth(p) + p;
    let r = mix(3.0, 1.4, p);
    let y = mix(14.0, 3.0 - DEPTH as f32, smooth(p));
    let (px, pz) = (PIT[0] as f32 + 0.5, PIT[1] as f32 + 0.5);
    let eye = [px + r * a.cos(), y, pz + r * a.sin()];
    let at = [px, y - 9.0, pz];
    let j = smooth(u / 1.1);
    let up = mix3([0.0, 1.0, -0.5], [-a.sin(), 0.0, a.cos()], j);
    view(mix3(pre_eye, eye, j), mix3(pre_at, at, j), up, mix(0.8, 1.15, j))
}

fn spell(s: &Shot, f: &mut Frame) {
    const N: usize = 7;
    let (t, td) = (s.since(), dive_at(s));
    let dive = clamp01((t - td) / 0.9);
    f.camera = spell_camera(s, t);
    let late = s.line.nth > 0;
    let study = if late { Sky { sun_light: [0.7, 0.95, 1.5], ambient: [0.3, 0.34, 0.5], stars: 0.8, ..sky_study() } } else { sky_study() };
    f.sky = sky_mix(&study, &sky_cave(), smooth(dive * 1.4));
    f.shadow = ([0.0, 0.0, 0.0], 34.0);
    f.post.exposure = mix(1.05, 1.25, dive);
    f.post.vignette = 0.5;
    draw_world(f, s.kit, "spell/book", Affine::ID);
    // (The tear: a patch of page over the hole dissolves from the middle outward, glowing violet.)
    let tear = clamp01((t - td + 0.4) / 1.0);
    if tear < 1.0 {
        let drawn = tear > 0.0;
        let c = [PIT[0] as f32 + 0.5, 2.0, PIT[1] as f32 + 0.5];
        if let Some(d) = draw_world(f, s.kit, "spell/patch", Affine::ID) {
            if drawn {
                d.dissolve = Some(Dissolve { origin: c, radius: mix(-2.6, 10.0, tear), edge: 2.5, colour: [1.4, 0.5, 2.2], inward: true });
            }
        }
    }
    // (The pop-ups rise off the pages one after the other, hinged at their feet.)
    for (k, (x, z, w)) in [(-6.5, -3.0, 15.0), (11.0, -9.0, 9.0), (-9.0, 8.0, 11.0)].into_iter().enumerate() {
        let rise = ease_out((t + 0.9 - 0.35 * k as f32) / 1.1);
        let sway = (s.t * 1.3 + k as f32).sin() * 0.02 * rise;
        let m = Affine::at([x - w / 2.0, 3.0, z]).then_inner(&Affine::turn(0, sway - (1.0 - rise) * PI / 2.0 * 0.96));
        draw_world(f, s.kit, &format!("spell/popup{k}"), m);
    }
    // (The vortex turns.)
    let c = [PIT[0] as f32 + 0.5, -(DEPTH as f32), PIT[1] as f32 + 0.5];
    draw_world(f, s.kit, "spell/vortex", Affine::at(c).then_inner(&Affine::turn(1, s.t * 0.9)).then_inner(&Affine::at([-0.5, 0.0, -0.5])));
    // (Light: candles over the pages; violet from the floor; the eye carries a lamp down.)
    let candle = if late { 2.4 } else { 1.6 };
    lamp(f, [-20.0, 3.0, -8.0], [candle, 1.0, 0.5], 14.0);
    lamp(f, [20.0, 3.0, -9.0], [candle, 1.0, 0.5], 14.0);
    lamp(f, [-6.0, 6.0, 8.0], scale([1.6, 1.0, 0.5], if late { 1.2 } else { 0.0 }), 16.0);
    lamp(f, [3.0, 9.0, 4.0], [1.2, 0.9, 0.6], 22.0);
    lamp(f, [c[0], c[1] + 3.0, c[2]], [2.4, 0.9, 3.6], 40.0);
    lamp(f, add(f.camera.eye, [0.0, -3.0, 0.0]), scale([2.2, 1.7, 2.6], dive), 30.0);
    motes(f, [c[0], c[1] + 4.0, c[2]], 9.0, 70, s.t, [1.2, 0.5, 2.0], 31);
    motes(f, [PIT[0] as f32, 8.0, PIT[1] as f32], 10.0, if late { 110 } else { 40 }, s.t, [1.4, 1.0, 0.6], 41);
    // (Words: the first three in ink on the pages; three in the pit (the fourth is sung as the eye
    // dives, so on the page it was never seen); the last about the vortex.)
    let fade = 1.0 - smooth((t - when(s, 3, N).min(td + 0.3)) / 0.5);
    for (i, (x, z, yaw)) in [(-2.4, 4.4, -0.08), (-3.4, -0.6, 0.06), (2.6, -1.2, 0.04)].into_iter().enumerate() {
        let (right, up) = flat(yaw);
        light_word(f, s.kit, Font::Script, s.text(i, N), [x, 3.04, z], right, up, 2.4, [0.012, 0.01, 0.014, fade], [0.0; 4], write(s, i, N), true);
    }
    for i in 3..6 {
        let cam = spell_camera(s, when(s, i, N) + 0.7);
        let at = [PIT[0] as f32 + 0.5, cam.eye[1] - 7.0, PIT[1] as f32 + 0.5];
        let (right, up) = facing(&cam, at);
        let o = i.max(4) as f32 - 4.5;
        let at = add(add(at, scale(right, o * 2.4)), scale(up, o * -0.8));
        // (Each stands on the pit's axis, where the eye looks, below where the eye will be: the eye
        // spirals down through it, so it dims before it is passed.)
        let near = smooth((crate::mc_world::len(sub(f.camera.eye, at)) - 3.5) / 3.5);
        light_word(f, s.kit, Font::Didone, s.text(i, N), at, right, up, 2.3, [2.6, 2.1, 3.0, near], [1.0, 0.5, 2.0, 0.9 * near], write(s, i, N), false);
    }
    // (The last word set round the vortex, letter by letter, turning slowly.)
    let letters: Vec<char> = s.text(6, N).chars().collect();
    let m = letters.len().max(1);
    let (ring, cap) = (9.0, 1.7);
    for (k, ch) in letters.iter().enumerate() {
        let th = -PI / 2.0 + s.t * 0.25 + (k as f32 - (m - 1) as f32 / 2.0) * (cap * 0.95 / ring);
        let (sn, cs) = th.sin_cos();
        let at = [c[0] + cs * ring, c[1] + 2.6, c[2] + sn * ring];
        let shown = clamp01(write(s, 6, N) * m as f32 - k as f32 + 0.2);
        light_word(f, s.kit, Font::Didone, &ch.to_string(), at, [sn, 0.0, -cs], [-cs, 0.0, -sn], cap, [3.0, 2.2, 3.4, 1.0], [1.4, 0.6, 2.4, 1.0], shown, false);
    }
    // (The line ends falling into the violet.)
    flash(f, [0.55, 0.3, 0.95], (t - (s.length() - 0.45)) / 0.4);
}

// ----------------------------------------------------------------------------------- daring ----

/// How far the hero has run (blocks along +z) `t` seconds into the line: a stroll, then a sprint
/// that begins at `tb`.
fn run_z(t: f32, tb: f32) -> f32 {
    let u = ((t - tb) / 1.5).max(0.0);
    let ramp = if u < 1.0 { u * u * u - u * u * u * u / 2.0 } else { 0.5 + (u - 1.0) };
    2.0 + 1.4 * t + 11.0 * 1.5 * ramp
}

const RUNWAY: i32 = 78;

fn daring_plan(line: &Line, plan: &mut Plan) {
    plan.world("daring/runway", |_| runway());
    plan.world("daring/moon", |_| moon());
    let text = line.words.last().map(|w| w.text.clone()).unwrap_or_default();
    plan.world(&format!("daring/gold/{}", line.index), move |kit| {
        let mut w = World::new(Biome::default());
        build_word(&mut w, kit, &text, Font::Blocky, 9, [0, 0, 0], 3, |_, _, _| b("gold_block"));
        w
    });
}

fn runway() -> World {
    let mut w = World::new(Biome::default());
    let (dark, pale, silver) = (b("black_concrete"), b("white_concrete"), b("iron_block"));
    for z in -14..=RUNWAY {
        for x in -4..=4 {
            let block = if z < 12 {
                silver
            } else if (x + z) & 1 == 0 {
                dark
            } else {
                pale
            };
            w.set([x, -1, z], block);
        }
    }
    for z in 14..=RUNWAY {
        if z % 2 == 0 {
            for x in [-6, 6] {
                w.set([x, -1, z], b("netherrack"));
                w.set([x, 0, z], b("fire"));
                if z % 6 == 0 {
                    w.set([x, 1, z], b("fire"));
                }
            }
        }
        if z % 10 == 0 {
            for x in [-8, 8] {
                w.set([x, -1, z], b("netherrack"));
                w.set([x, 0, z], b("campfire"));
            }
        }
    }
    // (Floating islands with mushrooms and cherry trees beside it.)
    for (k, z) in (22..RUNWAY - 6).step_by(9).enumerate() {
        let x = if k % 2 == 0 { -11 } else { 11 };
        w.fill([x - 1, -3, z - 1], [x + 1, -2, z + 1], b("grass_block"));
        if k % 3 == 0 {
            w.fill([x, -1, z], [x, 1, z], b("mushroom_stem"));
            w.fill([x - 1, 2, z - 1], [x + 1, 2, z + 1], b("red_mushroom_block"));
        } else {
            w.fill([x, -1, z], [x, 2, z], b("cherry_log"));
            w.fill([x - 1, 3, z - 1], [x + 1, 4, z + 1], b("cherry_leaves"));
        }
    }
    w
}

fn moon() -> World {
    let mut w = World::new(Biome::default());
    let (a, g) = (lit("film_moon", "white_concrete", 30), lit("film_moon_grey", "gray_concrete", 30));
    for y in -13..=13 {
        for x in -13..=13 {
            if x * x + y * y <= 13 * 13 {
                let crater = rnd(((x + 20) * 61 + (y + 20)) as usize, 12) > 0.93 || ((x - 4) * (x - 4) + (y + 5) * (y + 5) < 6);
                w.set([x, y, 0], if crater { g } else { a });
                w.set([x, y, 1], a);
            }
        }
    }
    w
}

fn sky_dark() -> Sky {
    Sky { moon: 0.0, sun_light: [0.0; 3], ambient: [0.1, 0.1, 0.16], ..sky_night() }
}

fn daring(s: &Shot, f: &mut Frame) {
    const N: usize = 10;
    let (t, len) = (s.since(), s.length());
    let (tb, tc) = ((when(s, 3, N) - 0.25).max(0.9), (when(s, 4, N) - 0.1).max(1.8));
    let hz = |t: f32| run_z(t, tb);
    let h = [0.0, 0.0, hz(t)];
    // (The camera: in front of him in the beam, at his side by the moon, behind him on the way, then up and over.)
    let (k1, k2) = (smooth((t - (tb - 0.5)) / 1.0), smooth((t - tc) / 1.2));
    let key = |a: V3, b: V3, c: V3| mix3(mix3(a, b, k1), c, k2);
    let eye = key([4.0, 1.5, h[2] + 6.0], [9.5, 3.5, h[2] + 2.0], [0.0, 2.9, h[2] - 6.5]);
    let at = key([0.0, 1.2, h[2] - 0.2], [-5.0, 4.0, h[2] + 0.5], [0.0, 2.0, h[2] + 10.0]);
    let up_k = smooth((t - (len - 1.6)) / 1.3);
    let eye = mix3(eye, add(h, [0.0, 30.0, -4.0]), up_k);
    let at = mix3(at, add(h, [0.0, 0.0, 4.0]), up_k);
    f.camera = view(eye, at, mix3([0.0, 1.0, 0.0], [0.0, 0.0, 1.0], up_k), mix(0.95, 1.05, up_k));
    shake(&mut f.camera, 0.03 * smooth((t - tb) / 1.0), s.t);
    f.sky = sky_dark();
    f.post.bloom = mix(0.45, 0.9, k2);
    f.post.vignette = 0.55;
    f.shadow = (h, 30.0);
    draw_world(f, s.kit, "daring/runway", Affine::ID);
    // (The moon stands to his left, following him until the sprint is on.)
    let moon_at = [-19.0, 8.5, hz(t.min(tc))];
    let moon_on = smooth((t - tb + 0.6) / 0.6);
    if moon_on > 0.0 {
        if let Some(d) = draw_world(f, s.kit, "daring/moon", Affine::at(moon_at).then_inner(&Affine::turn(1, PI / 2.0))) {
            d.shadow = false;
            d.dissolve = Some(Dissolve { origin: [0.0; 3], radius: moon_on * 18.0, edge: 2.5, colour: [1.2, 1.2, 1.4], inward: false });
        }
    }
    // (The hero.)
    let phase = s.t * if t < tb { 6.0 } else { 14.0 };
    let pose = if t < tb {
        Pose::walk(phase)
    } else if t < tc {
        Pose::mix(&Pose::run(phase), &Pose::leap(((t - tb) * 1.2).min(1.0)), 0.4)
    } else {
        Pose::run(phase)
    };
    let mut p = hero(s.kit, h, 0.0, pose);
    p.light = [255, 90, 140, 0];
    put(f, &p);
    lamp(f, add(h, [0.0, 3.0, 0.0]), [2.4, 2.3, 2.0], 12.0);
    // (The beam over him, thinning as he sets off.)
    let beam = 1.0 - 0.8 * smooth((t - tb) / 1.2);
    for k in 0..44 {
        let u = k as f32 / 43.0;
        spot(f, [mix(-9.0, 0.0, u), mix(16.0, 1.0, u), mix(h[2] - 7.0, h[2], u)], mix(0.9, 5.5, u), [1.0, 0.95, 0.85], 0.04 * beam);
    }
    motes(f, add(h, [-2.0, 5.0, 0.0]), 5.0, 36, s.t, [1.6, 1.5, 1.3], 55);
    // (Words 0-2: white, high-contrast, standing in the beam in front of him, far enough from the
    // eye that the last is not beside it; he walks through the gap after the second.)
    let gone = 1.0 - smooth((t - tb - 0.3) / 0.6);
    let cap = 1.6;
    let widths: Vec<f32> = (0..3).map(|i| word_width(s.kit, Font::Didone, s.text(i, N), cap)).collect();
    let xs = row(&widths, 0.9);
    let shift = -(xs[1] + widths[1] / 2.0 + 0.45);
    for (i, x) in xs.into_iter().enumerate() {
        light_word(f, s.kit, Font::Didone, s.text(i, N), [x + shift, 1.2 + 0.25 * i as f32, 4.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], cap, [2.6, 2.6, 2.5, gone], [1.0, 1.0, 1.0, 0.4 * gone], write(s, i, N), false);
    }
    // (Word 3 across the moon, in black.)
    let fade3 = 1.0 - smooth((t - tc - 0.3) / 0.5);
    light_word(f, s.kit, Font::Didone, s.text(3, N), [moon_at[0] + 2.2, moon_at[1], moon_at[2]], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], 6.0, [0.02, 0.02, 0.03, fade3], [0.0; 4], write(s, 3, N), false);
    // (Words 4-8: neon along the runway, each ahead of him where it was sung.)
    let neon = [[3.0, 0.5, 0.45], [3.2, 0.6, 2.0], [1.8, 0.8, 3.4], [3.2, 0.9, 1.2], [3.4, 1.6, 0.4]];
    let place = [(-4.4, 3.4), (4.2, 5.6), (-5.4, 7.2), (3.8, 3.6), (-0.7, 11.0)];
    for i in 4..9 {
        let z = hz(when(s, i, N)) + 26.0 + 5.0 * (i - 4) as f32;
        let ((x, y), c) = (place[i - 4], neon[i - 4]);
        light_word(f, s.kit, Font::Blocky, s.text(i, N), [x, y, z], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.9, [c[0], c[1], c[2], 1.0], [c[0], c[1], c[2], 0.7], write(s, i, N), false);
        lamp(f, [x, y, z - 1.0], scale(c, 0.35), 7.0);
        if s.line.nth > 0 {
            burst(f, [x, y, z], s.at(i, N), 60, 9.0, 0.9, c, SPOT, 200 + i as u32);
        }
    }
    // (Fire's light along the way, and embers.)
    for k in 0..4 {
        let z = h[2] + 4.0 + k as f32 * 7.0;
        lamp(f, [-6.0, 1.5, z], [2.0, 0.8, 0.25], 11.0);
        lamp(f, [6.0, 1.5, z + 3.0], [2.0, 0.8, 0.25], 11.0);
    }
    if t > tb {
        motes(f, add(h, [0.0, 2.0, 9.0]), 9.0, if s.line.nth > 0 { 150 } else { 70 }, s.t, [2.4, 0.9, 0.25], 77);
    }
    // (The last word in gold at the runway's end.)
    let rise = clamp01((s.at(9, N) + 0.1) / 0.8);
    if rise > 0.0 {
        if let Some(d) = draw_world(f, s.kit, &format!("daring/gold/{}", s.line.index), Affine::at([0.0, 0.0, RUNWAY as f32 + 1.0]).then_inner(&Affine::turn(1, PI))) {
            d.dissolve = Some(Dissolve { origin: [0.0, 4.0, 0.0], radius: rise * 26.0, edge: 8.0, colour: [3.0, 2.0, 0.5], inward: false });
        }
        lamp(f, [0.0, 6.0, RUNWAY as f32 - 6.0], [2.6, 1.9, 0.6], 22.0);
    }
    flash(f, [1.0, 1.0, 1.0], (t - (len - 0.4)) / 0.35);
}

// ------------------------------------------------------------------------------------- took ----

/// The size of the garden's heart (cells across, about) and where its point lies.
const GARDEN: i32 = 26;

fn took_plan(plan: &mut Plan) {
    plan.world("took/garden", |_| garden());
    plan.world("took/pad", |_| pad());
    plan.world("took/heart", |_| heart3d(false));
    plan.world("reef/world", |_| reef());
}

fn garden() -> World {
    let mut w = World::new(Biome::default());
    // (Its point toward -z, so the path runs north up the picture.)
    let inside: HashSet<[i32; 2]> = heart(GARDEN).into_iter().collect();
    let near: HashSet<[i32; 2]> = heart(GARDEN + 10).into_iter().collect();
    let tip = inside.iter().map(|c| c[1]).min().unwrap_or(-18);
    // (Ground, and the forest outside as a canopy of leaves at ragged heights.)
    for x in -46..=46 {
        for z in -46..=46 {
            w.set([x, -1, z], b("grass_block"));
            if !near.contains(&[x, z]) {
                let r = rnd((x * 101 + z * 7 + 30000) as usize, 14);
                let name = if r < 0.55 { "oak_leaves" } else if r < 0.8 { "dark_oak_leaves" } else if r < 0.9 { "cherry_leaves" } else { "spruce_leaves" };
                let top = 2 + (rnd((x * 13 + z * 57 + 80000) as usize, 15) * 4.0) as i32;
                w.set([x, top, z], b(name));
                w.set([x, top - 1, z], b(name));
            }
        }
    }
    // (The hedge about the heart, with red flowers on top.)
    for &[x, z] in &inside {
        let edge = [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|[dx, dz]| !inside.contains(&[x + dx, z + dz]));
        if edge {
            let name = if rnd((x * 11 + z * 3 + 5) as usize, 16) < 0.15 { "flowering_azalea_leaves" } else { "oak_leaves" };
            w.set([x, 0, z], b(name));
            w.set([x, 1, z], b(name));
            if rnd((x * 5 + z * 29 + 7) as usize, 17) < 0.4 {
                w.set([x, 2, z], b(["poppy", "red_tulip", "pink_tulip"][((x + z).rem_euclid(3)) as usize]));
            }
        }
    }
    // (Lawn and flower beds inside; the path of stone from the point to the middle.)
    let flowers = ["poppy", "dandelion", "pink_tulip", "allium", "cornflower", "azure_bluet", "red_tulip", "oxeye_daisy", "blue_orchid"];
    for &[x, z] in &near {
        if !inside.contains(&[x, z]) {
            let r = rnd((x * 43 + z * 5 + 95000) as usize, 22);
            if r < 0.5 {
                w.set([x, 0, z], b(if r < 0.36 { "poppy" } else { "rose_bush" }));
            }
        }
    }
    for &[x, z] in &inside {
        let r = rnd((x * 37 + z * 11 + 90000) as usize, 18);
        let patch = rnd(((x + 60) / 3 * 41 + (z + 60) / 3) as usize, 23);
        if w.get([x, 0, z]).is_air() {
            if r < 0.7 {
                w.set([x, 0, z], b(flowers[(patch * 100.0) as usize % flowers.len()]));
            } else if r < 0.8 {
                w.set([x, 0, z], b("short_grass"));
            }
        }
    }
    for z in tip..=8 {
        for x in -1..=1 {
            let r = rnd((x * 7 + z * 19 + 200) as usize, 19);
            w.set([x, -1, z], b(if r < 0.5 { "stone_bricks" } else if r < 0.8 { "cobblestone" } else { "mossy_cobblestone" }));
            w.set([x, 0, z], Block::AIR);
        }
    }
    for [x, z] in disc(7, [0, 3]) {
        w.set([x, -1, z], b("stone_bricks"));
        w.set([x, 0, z], Block::AIR);
    }
    // (Lantern posts along the path; two cherry trees in the lobes.)
    for z in (tip + 3..=8).step_by(5) {
        for x in [-3, 3] {
            w.set([x, 0, z], b("oak_fence"));
            w.set([x, 1, z], b("oak_fence"));
            w.set([x, 2, z], b("lantern"));
        }
    }
    for x in [-9, 9] {
        let z = 9;
        w.fill([x, 0, z], [x, 4, z], b("cherry_log"));
        for dy in 0..=3 {
            let r = 3 - dy / 2;
            for dx in -r..=r {
                for dz in -r..=r {
                    if dx * dx + dz * dz <= r * r + 1 && (dx != 0 || dz != 0 || dy > 0) {
                        w.put([x + dx, 4 + dy, z + dz], b("cherry_leaves"));
                    }
                }
            }
        }
    }
    w
}

/// The cells within `r` of `c` (a plaza).
fn disc(r: i32, c: [i32; 2]) -> Vec<[i32; 2]> {
    let mut out = Vec::new();
    for x in -r..=r {
        for z in -r..=r {
            if x * x + z * z <= r * r {
                out.push([c[0] + x, c[1] + z]);
            }
        }
    }
    out
}

/// The pink heart that rises out of the garden: a pad of pink blocks with a rim of flowers.
fn pad() -> World {
    let mut w = World::new(Biome::default());
    let cells: HashSet<[i32; 2]> = heart(18).into_iter().collect();
    for &[x, z] in &cells {
        let edge = [[1, 0], [-1, 0], [0, 1], [0, -1]].iter().any(|[dx, dz]| !cells.contains(&[x + dx, z + dz]));
        w.set([x, 0, z], b("pink_concrete"));
        w.set([x, 1, z], b("pink_concrete"));
        if edge {
            w.set([x, 2, z], b(["pink_tulip", "white_tulip", "azure_bluet", "red_tulip"][(rnd((x * 3 + z * 17 + 61) as usize, 20) * 4.0) as usize % 4]));
        }
    }
    w
}

/// A heart standing in the x-y plane about its own middle, puffed up like an apple: red blocks,
/// or (with `roses`) roses (red and pink wool) with a ring of leaves.
fn heart3d(roses: bool) -> World {
    let mut w = World::new(Biome::default());
    let deep: i32 = 5;
    for z in -deep..=deep {
        let size = 16 - ((z.abs() as f32) * 1.5) as i32;
        for [x, y] in heart(size) {
            let r = rnd((x * 31 + y * 17 + z * 7 + 70000) as usize, 21);
            let name = if roses {
                match r {
                    r if r < 0.4 => "red_wool",
                    r if r < 0.7 => "pink_wool",
                    r if r < 0.85 => "red_concrete",
                    r if r < 0.93 => "nether_wart_block",
                    _ => "white_wool",
                }
            } else if r < 0.75 {
                "red_concrete"
            } else {
                "red_wool"
            };
            w.set([x, y, z], b(name));
            if roses && z.abs() == deep && r > 0.8 {
                w.set([x, y, z + z.signum()], b("azalea_leaves"));
            }
        }
    }
    if !roses {
        // (A golden hook through the cleft, and the chain up from it.)
        let top = (-3..=3).filter_map(|x: i32| (0..30).rev().find(|&y| !w.get([x, y, 0]).is_air())).max().unwrap_or(10);
        let rows = ["..gg....", ".g..g...", "..gg....", "...g....", "...g....", "...g....", "...g....", "...g..g.", "...g..gg", "...gg.g.", "....ggg."];
        art(&mut w, &rows, [-3, top - 8, 0], |c| (c == 'g').then(|| b("gold_block")));
        w.fill([0, top + 4, 0], [0, top + 40, 0], b("iron_chain"));
    }
    w
}

/// The sea with its reef: sand, water, coral and weed.
fn reef() -> World {
    let mut w = World::new(Biome::default());
    let (sand, water) = (b("sand"), b("water"));
    for x in -28..=28 {
        for z in -28..=28 {
            let floor = -14 + i32::from(x * x + z * z > 300 && rnd((x * 97 + z * 31 + 7000) as usize, 4) > 0.75);
            w.set([x, floor, z], sand);
            for y in floor + 1..=-1 {
                w.set([x, y, z], water);
            }
        }
    }
    let corals = ["tube", "brain", "bubble", "fire", "horn"];
    for k in 0..520 {
        let (x, z) = ((rnd(k, 71) * 54.0 - 27.0) as i32, (rnd(k, 72) * 54.0 - 27.0) as i32);
        if x * x + z * z < 16 {
            continue;
        }
        let c = corals[k % 5];
        let y = i32::from(w.get([x, -14, z]).is_air()) - 13;
        match k % 7 {
            0 | 1 => {
                for h in 0..=(rnd(k, 73) * 3.0) as i32 {
                    w.set([x, y + h, z], b(&format!("{c}_coral_block")));
                }
                w.set([x, y + 1 + (rnd(k, 73) * 3.0) as i32, z], b(&format!("{c}_coral")));
            }
            2 | 3 => w.set([x, y, z], b(&format!("{c}_coral_fan"))),
            4 => {
                for h in 0..4 + (rnd(k, 74) * 5.0) as i32 {
                    w.set([x, y + h, z], b(if h > 3 { "kelp" } else { "kelp_plant" }));
                }
            }
            5 => w.set([x, y, z], b("seagrass")),
            _ => {
                w.set([x, y, z], b("sea_lantern"));
                w.set([x + 1, y, z], b(&format!("{c}_coral_block")));
            }
        }
    }
    w
}

fn sky_dusk_sea() -> Sky {
    Sky { top: [0.015, 0.03, 0.14], horizon: [0.42, 0.16, 0.48], sun: norm([-0.6, 0.15, 0.4]), sun_light: [1.2, 0.7, 1.3], sun_disc: 0.0, stars: 0.7, ambient: [0.3, 0.3, 0.55], fog: [0.22, 0.12, 0.35], fog_density: 0.006, beams: 0.6, clouds: 0.2, ..Sky::default() }
}

fn sky_garden(night: bool) -> Sky {
    if night {
        Sky { moon: 1.0, ambient: [0.16, 0.2, 0.34], sun_light: [0.5, 0.6, 0.95], ..sky_night() }
    } else {
        Sky { sun: norm([0.45, 0.85, 0.2]), ..sky_noon() }
    }
}

fn took(s: &Shot, f: &mut Frame) {
    const N: usize = 11;
    let (t, len, night) = (s.since(), s.length(), s.line.nth > 0);
    let t6 = when(s, 6, N).max(1.2);
    let (cut, after) = (t6 + 0.15, t - t6 - 0.15);
    let k1 = clamp01(t / t6);
    if after < 0.0 {
        // (From above: the garden in the shape of a heart, the path, the words stacked along it, the fairy.)
        f.sky = sky_garden(night);
        f.shadow = ([0.0, 0.0, 0.0], 46.0);
        f.camera = look([0.0, mix(40.0, 27.0, smooth(k1)), mix(-27.0, -11.0, smooth(k1))], [0.0, 0.0, mix(-3.0, 3.0, smooth(k1))], 0.85);
        draw_world(f, s.kit, "took/garden", Affine::ID);
        let rise = smooth((t - (t6 - 1.5)) / 1.4);
        if rise > 0.0 {
            // (The pad dissolves in from the middle: a slab rising through the lawn put it all in one frame.)
            if let Some(d) = draw_world(f, s.kit, "took/pad", Affine::at([0.0, 0.3, 3.0])) {
                d.dissolve = Some(Dissolve { origin: [0.0, 1.0, 3.0], radius: rise * 24.0, edge: 6.0, colour: [2.0, 0.8, 1.2], inward: false });
            }
        }
        let hz = mix(-20.0, 3.0, smooth(clamp01(t / (t6 + 0.2))));
        let mut p = hero(s.kit, [0.0, 0.0, hz], 0.0, Pose::run(s.t * 12.0));
        p.size = 2.6;
        p.light = if night { [200, 90, 140, 0] } else { LIT_DAY };
        put(f, &p);
        // (The fairy hovers over the heart, lying on her back to face the eye.)
        let at = [2.2 * (s.t * 0.9).sin(), 6.5 + 0.4 * (s.t * 1.7).sin(), 7.0 + 1.5 * (s.t * 0.6).cos()];
        let mut fp = fairy(s.kit, at, PI, Pose::float(s.t));
        fp.size = 2.6;
        fp.turn = [-1.25, PI, 0.0];
        put(f, &fp);
        wings_on(s.kit, f, &fp, 1.0, 0.35 * (s.t * 9.0).sin(), 90, None);
        aura(f, add(at, [0.0, 1.0, 0.0]), [1.8, 1.3, 1.9], 14.0, s.t);
        for i in 0..6 {
            let (right, up) = ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
            let z = -14.0 + 4.5 * i as f32;
            light_word(f, s.kit, Font::Book, s.text(i, N), [0.0, 0.2, z], right, up, 2.3, [2.8, 2.2, 2.6, 1.0], [1.8, 0.8, 1.4, 0.8], write(s, i, N), false);
        }
        // (The word of the heart, written across the pad as it comes up.)
        light_word(f, s.kit, Font::Script, s.text(6, N), [0.0, 2.7, 3.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 5.0, [2.8, 1.8, 2.4, 1.0], [2.0, 0.6, 1.2, 0.9], clamp01((t - (t6 - 0.5)) / 0.55), false);
        petals(f, s.kit, [0.0, 8.0, 0.0], [18.0, 8.0, 18.0], if night { 90 } else { 40 }, s.t);
        if night {
            motes(f, [0.0, 3.0, 2.0], 22.0, 110, s.t, [1.6, 1.9, 0.6], 91);
            for z in (-14..=6).step_by(10) {
                lamp(f, [-3.0, 3.0, z as f32], [1.8, 1.2, 0.6], 12.0);
                lamp(f, [3.0, 3.0, z as f32], [1.8, 1.2, 0.6], 12.0);
            }
        }
        // (The burst that ends it.)
        burst(f, [0.0, 3.0, 3.0], t - t6, 140, 22.0, 1.0, [3.0, 2.2, 2.6], SPOT, 5);
        flash(f, [1.0, 1.0, 1.0], smooth((t - t6 + 0.05) / 0.2));
        f.post.bloom = 0.8;
        return;
    }
    // (The red heart, bound in chains, hung from a hook over the sea.)
    let k = clamp01(after / (len - cut));
    let sink = smooth((t - (len - 1.2)) / 1.1);
    let hy = mix(16.0, 3.0, sink);
    f.sky = Sky { stars: if night { 1.0 } else { 0.7 }, ..sky_dusk_sea() };
    f.shadow = ([0.0, 4.0, 0.0], 40.0);
    let a = mix(-0.55, 0.35, smooth(k));
    let center = [0.0, hy, 0.0];
    let eye = add(center, [32.0 * a.sin(), 2.0 - 1.5 * sink, 32.0 * a.cos()]);
    f.camera = look(eye, add(center, [0.0, 1.0, 0.0]), 0.85);
    draw_world(f, s.kit, "reef/world", Affine::ID);
    f.water = Some(-1.0 + 14.0 / 16.0);
    draw_world(f, s.kit, "took/heart", Affine::at(center));
    lamp(f, add(center, [0.0, 2.0, 14.0]), [2.4, 0.6, 0.7], 34.0);
    lamp(f, add(center, [-12.0, 10.0, 8.0]), [1.2, 0.9, 2.0], 30.0);
    // (The chain of light winding about it, and sparks from the water.)
    for i in 0..110 {
        let u = i as f32 / 109.0;
        let ang = u * PI * 2.0 * 2.3 + s.t * 1.2;
        let at = add(center, [14.5 * ang.cos(), -12.0 + 26.0 * u, 14.5 * ang.sin()]);
        f.sprites.push(Sprite { at, size: 0.9, spin: ang, layer: s.kit.layer("block/iron_chain"), colour: [1.0, 0.85, 0.5, 1.0], add: false });
        spot(f, at, 1.1, [2.4, 1.6, 0.6], 0.55);
    }
    motes(f, [0.0, 2.0, 0.0], 20.0, if night { 260 } else { 120 }, s.t, [1.4, 1.2, 2.0], 97);
    // (The last words on the heart's face, in script.)
    let spots = [(-4.5, 5.0), (3.5, 0.5), (-3.0, -4.0), (2.0, -5.5)];
    for (j, i) in (7..N).enumerate() {
        let (x, y) = spots[j % 4];
        light_word(f, s.kit, Font::Script, s.text(i, N), add(center, [x, y, 5.8]), [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 3.4, [1.7, 1.3, 3.2, 1.0], [1.1, 0.6, 2.2, 0.8], write(s, i, N), false);
    }
    let fade = 1.0 - clamp01(after / 0.55);
    let dive = smooth((t - (len - 0.5)) / 0.4);
    flash(f, [mix(1.0, 0.7, dive), 1.0, 1.0], fade.max(dive));
    f.post.bloom = 0.8;
}

const LIT_DAY: [u8; 4] = [255, 255, 0, 0];

// ------------------------------------------------------------------------------------- real ----

fn real_plan(line: &Line, plan: &mut Plan) {
    plan.world("reef/world", |_| reef());
    plan.world("real/heart", |_| heart3d(true));
    plan.world("real/pond", |_| pond());
    let text = line.words.get(3).map(|w| w.text.clone()).unwrap_or_default();
    plan.world(&format!("real/moss/{}", line.index), move |kit| {
        let mut w = World::new(Biome::default());
        build_word(&mut w, kit, &text, Font::Heavy, 12, [0, 0, 0], 2, |x, y, _| b(["moss_block", "mossy_cobblestone", "mossy_stone_bricks"][((x * 3 + y * 5) as usize + (rnd((x * 17 + y) as usize, 24) * 3.0) as usize) % 3]));
        w
    });
}

/// The pond in the dark wood: banks, trees with glowing vines, lanterns, posts.
fn pond() -> World {
    let mut w = World::new(Biome { water: [0x1a, 0x3a, 0x52], ..Biome::default() });
    let in_pond = |x: i32, z: i32, k: f32| ((x as f32) / (11.0 * k)).powi(2) + ((z as f32 - 6.0) / (8.0 * k)).powi(2) <= 1.0;
    for x in -38..=38 {
        for z in -38..=38 {
            if in_pond(x, z, 1.0) {
                w.set([x, -3, z], b("clay"));
                w.set([x, -2, z], b("water"));
                w.set([x, -1, z], b("water"));
            } else {
                let r = rnd((x * 53 + z * 29 + 123) as usize, 25);
                w.set([x, -1, z], b(if r < 0.12 { "podzol" } else if r < 0.2 { "moss_block" } else { "grass_block" }));
                if !in_pond(x, z, 1.25) && r > 0.55 && r < 0.72 {
                    let n = ["fern", "short_grass", "red_mushroom", "brown_mushroom", "fern"][((r * 100.0) as usize) % 5];
                    w.set([x, 0, z], b(n));
                }
            }
        }
    }
    // (Trees: dark oaks round the pond, glowing berries hanging from their crowns.)
    for k in 0..46 {
        let (x, z) = ((rnd(k, 81) * 70.0 - 35.0) as i32, (rnd(k, 82) * 56.0 - 34.0) as i32);
        if in_pond(x, z, 1.5) || (z > 12 && x.abs() < 8) || (z > -9 && z < -2 && x.abs() < 6) {
            continue;
        }
        let h = 9 + (rnd(k, 83) * 5.0) as i32;
        w.fill([x, 0, z], [x + 1, h, z + 1], b("dark_oak_log"));
        for dy in 0..=3 {
            let r = 5 - dy;
            for dx in -r..=r {
                for dz in -r..=r {
                    if dx * dx + dz * dz <= r * r {
                        w.put([x + dx, h - 1 + dy, z + dz], b("dark_oak_leaves"));
                    }
                }
            }
        }
        for j in 0..9 {
            let (vx, vz) = (x + (rnd(k * 9 + j, 84) * 7.0 - 3.5) as i32, z + (rnd(k * 9 + j, 85) * 7.0 - 3.5) as i32);
            let n = 1 + (rnd(k * 9 + j, 86) * 3.0) as i32;
            if !w.get([vx, h - 1, vz]).is_air() {
                for d in 1..=n {
                    w.put([vx, h - 1 - d, vz], b(if d == n { "cave_vines_lit" } else { "cave_vines_plant_lit" }));
                }
            }
        }
    }
    // (Pale posts and lanterns along the far bank.)
    for x in (-15..=15).step_by(3) {
        let z = -7 - (rnd((x + 40) as usize, 87) * 3.0) as i32;
        w.fill([x, 0, z], [x, 2, z], b("birch_fence"));
        if x % 6 == 0 {
            w.set([x, 3, z], b("lantern"));
        }
    }
    w
}

fn sky_wood() -> Sky {
    Sky { moon: 0.6, stars: 0.6, ambient: [0.2, 0.26, 0.36], sun_light: [0.45, 0.6, 0.9], fog: [0.03, 0.06, 0.07], fog_density: 0.02, ..sky_night() }
}

fn sky_sea() -> Sky {
    Sky { top: [0.05, 0.3, 0.6], horizon: [0.1, 0.5, 0.75], sun: norm([0.2, 0.9, 0.2]), sun_light: [2.6, 2.8, 2.6], sun_disc: 0.0, ambient: [0.25, 0.5, 0.75], fog: [0.04, 0.32, 0.55], fog_density: 0.035, beams: 1.0, clouds: 0.0, under: Some(-1.0 + 14.0 / 16.0), ..Sky::default() }
}

/// The fairy's pose while she yanks her rod: the arm up and back as the heart comes out.
fn yank(k: f32, t: f32) -> Pose {
    let mut p = Pose::float(t);
    p.arm_r = [mix(1.2, 2.7, k), 0.0, -0.15];
    p
}

fn real(s: &Shot, f: &mut Frame) {
    const N: usize = 8;
    let (t, len, last) = (s.since(), s.length(), s.line.nth == 2);
    let a3 = when(s, 3, N).clamp(1.6, len - 0.8);
    let tp = if last { 0.0 } else { (a3 - 1.9).max(1.3) };
    let tr = if last { when(s, 4, N) - 0.2 } else { a3 + 0.1 };
    let water = -1.0 + 14.0 / 16.0;
    if t < tp {
        // (Under the sea: a reef, the heart of roses on its line, words on it.)
        let k = clamp01(t / tp);
        f.sky = sky_sea();
        f.shadow = ([0.0, -4.0, 0.0], 34.0);
        let a = mix(0.6, -0.4, smooth(k));
        let hc = [0.0, mix(-7.5, -4.0, smooth(k)), 0.0];
        let eye = add(hc, [mix(26.0, 22.0, k) * a.sin(), mix(1.0, 2.5, k), mix(26.0, 22.0, k) * a.cos()]);
        f.camera = look(eye, add(hc, [0.0, 0.5, 0.0]), 0.85);
        shake(&mut f.camera, 0.02, s.t);
        draw_world(f, s.kit, "reef/world", Affine::ID);
        let m = Affine::at(hc).then_inner(&Affine::turn(1, 0.25 * (s.t * 0.7).sin())).then_inner(&Affine::scale(0.6));
        draw_world(f, s.kit, "real/heart", m);
        string(f, add(hc, [0.0, 7.0, 0.0]), [0.0, 9.0, 0.0], 0.0, 0.08, s.kit.layer("block/white_concrete"), [255, 255, 230, 255]);
        lamp(f, add(hc, [0.0, 3.0, 10.0]), [2.2, 0.7, 0.8], 28.0);
        motes(f, hc, 14.0, 90, s.t, [1.2, 1.6, 2.0], 33);
        let spots = [(0.0, -0.5), (-3.8, -4.8), (3.6, 3.0)];
        for (i, (x, y)) in spots.into_iter().enumerate() {
            light_word(f, s.kit, Font::Script, s.text(i, N), add(hc, [x, y, 4.4]), [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.2, [2.2, 1.7, 3.0, 1.0], [1.2, 0.6, 2.0, 0.8], write(s, i, N), false);
        }
        flash(f, [0.8, 0.95, 1.0], (t - (tp - 0.35)) / 0.35);
        f.post.bloom = 0.9;
        return;
    }
    // (The pond in the dark wood.)
    let u = t - tp;
    f.sky = if last { Sky { moon: 0.0, stars: 1.0, sun: norm([0.3, -0.4, -0.4]), sun_light: [0.15, 0.2, 0.4], clouds: 0.0, ..sky_wood() } } else { sky_wood() };
    f.water = Some(water);
    f.shadow = ([0.0, 0.0, 0.0], 36.0);
    f.post.bloom = 0.9;
    f.post.vignette = 0.5;
    draw_world(f, s.kit, "real/pond", Affine::ID);
    if !last {
        flash(f, [0.8, 0.95, 1.0], 1.0 - u / 0.4);
    }
    let size = 1.5;
    let bank = [3.0, 0.0, -3.5];
    let first = t >= tr;
    // (The moss wall shows only once the eye is in first person.)
    let reveal = clamp01((s.at(3, N) - (tr - a3).max(0.0)) / 0.9);
    if reveal > 0.0 {
        let c = [0.0, 0.0, -9.0];
        if let Some(d) = draw_world(f, s.kit, &format!("real/moss/{}", s.line.index), Affine::at(c).then_inner(&Affine::turn(1, PI))) {
            d.dissolve = Some(Dissolve { origin: [0.0, 4.0, 0.0], radius: reveal * 40.0, edge: 14.0, colour: [0.6, 1.6, 0.8], inward: false });
        }
    }
    if last {
        for (i, (x, y)) in [(-4.5, 4.4), (0.5, 5.6), (4.8, 4.0)].into_iter().enumerate() {
            light_word(f, s.kit, Font::Script, s.text(i, N), [x, y, -4.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.2, [2.2, 1.9, 3.0, 1.0], [1.2, 0.7, 2.0, 0.8], write(s, i, N) * (1.0 - smooth((t - tr + 0.6) / 0.8)), false);
        }
    }
    // (Lights of the wood.)
    for (x, z) in [(-12.0, -8.0), (0.0, -9.0), (12.0, -8.0), (-10.0, 2.0), (10.0, 14.0)] {
        lamp(f, [x, 3.2, z], [1.8, 1.2, 0.6], 14.0);
    }
    motes(f, [0.0, 3.0, 4.0], 18.0, 120, s.t, [1.5, 1.9, 0.6], 29);
    if !first && !last {
        let yk = clamp01((u - 0.3) / 0.9);
        // (Across the water to the far bank; the heart comes out on her line, and goes to petals.)
        f.camera = look([1.0, mix(1.8, 2.3, smooth(u / 2.0)), mix(15.0, 11.5, smooth(u / 2.0))], [1.5, 2.8, -2.0], 0.8);
        let mut p = fairy(s.kit, bank, 0.0, yank(yk, s.t));
        p.size = size;
        put(f, &p);
        wings_on(s.kit, f, &p, 0.7, 0.2 * (s.t * 7.0).sin(), 60, None);
        let hand = add(bank, [-0.45, 2.0 * size - 0.1, 0.2]);
        let rod = Affine::at(add(hand, [-0.9, 1.0, 0.3])).then_inner(&Affine::turn(2, PI / 2.0)).then_inner(&Affine::scale(2.8));
        item(s.kit, f, "item/fishing_rod", &rod, 0);
        let tip = add(hand, [-2.3, 2.4, 0.3]);
        let rise = ease_out(yk);
        let hp = [mix(-3.5, -0.8, rise), mix(-1.0, 5.2, rise) + 2.5 * (rise * PI).sin(), mix(6.0, -2.6, rise)];
        if yk < 1.0 {
            if let Some(d) = draw_world(f, s.kit, "real/heart", Affine::at(hp).then_inner(&Affine::scale(0.2))) {
                d.glow = 2.0;
            }
            lamp(f, hp, [2.4, 0.5, 0.6], 12.0);
            string(f, tip, add(hp, [0.0, 1.5, 0.0]), 0.6, 0.05, s.kit.layer("block/white_concrete"), [255, 255, 230, 255]);
            burst(f, [hp[0], water, hp[2]], u - 0.3, 40, 5.0, 1.2, [1.0, 1.6, 2.0], SPOT, 12);
        } else {
            burst(f, [-0.8, 5.2, -2.6], u - 1.2, 120, 7.0, 1.4, [3.0, 0.4, 0.5], SPOT, 18);
        }
    } else {
        // (First person: his arm reaches toward her; the last words stand where she is, and she dissolves.)
        let walk = smooth((t - tr) / 2.0);
        let eye = [0.0, 1.7, mix(14.0, 9.5, walk)];
        let td = when(s, 6, N) + 0.3;
        let tilt = if last { smooth((t - td - 0.3) / (len - td - 2.4)) } else { 0.0 };
        // (The last time he looks down at the water, where she is only to be seen in the mirror.)
        let down = if last { smooth((t - (tr - 0.8)) / 1.2) * (1.0 - tilt) } else { 0.0 };
        f.camera = look(eye, [0.0, mix(mix(2.2, 3.0, walk), -1.8, down) + 16.0 * tilt, mix(-3.5, eye[2] - 11.4, down) - 4.0 * tilt], 0.9);
        if last {
            // (As he looks up the night opens, and what is left of her gathers into her stars.)
            f.sky = sky_mix(&f.sky, &sky_night(), tilt);
            crate::mc_film_later::constellation(f, s.t, [0.0, 17.0, -6.0], smooth((t - td - 0.6) / 3.2), 1.0);
        }
        let gone = if last { clamp01((t - td) / 2.0) } else { clamp01(s.at(5, N) / 1.5) };
        let mut p = fairy(s.kit, bank, 0.0, Pose::float(s.t));
        p.size = if last { 2.4 } else { size };
        p.turn = [0.0, 0.0, 0.0];
        p.at = if last { [0.0, 5.0 + 0.2 * (s.t * 1.1).sin(), -2.0] } else { [0.0, 0.0, -3.5] };
        if last {
            p.glow = 255;
        }
        let seen = if last { smooth((t - (tr - 0.8)) / 1.2) } else { 1.0 };
        p.tint = [255, 255, 255, (255.0 * (1.0 - gone) * seen) as u8];
        if gone < 0.98 && seen > 0.0 {
            put(f, &p);
            wings_on(s.kit, f, &p, 0.7, 0.2 * (s.t * 7.0).sin(), (60.0 * (1.0 - gone)) as u8, None);
            if last {
                aura(f, add(p.at, [0.0, 1.2, 0.0]), [0.8, 1.2, 2.4], 14.0, s.t);
            }
        }
        let n = if last { 260 } else { 90 };
        for k in 0..n {
            let (y0, rise) = if last { (p.at[1] + rnd(k, 41) * 2.4, gone * (3.0 + 26.0 * rnd(k, 44))) } else { (rnd(k, 41) * 3.0 * size, gone * (1.5 + 3.5 * rnd(k, 44))) };
            let at = [(rnd(k, 42) - 0.5) * 1.4 + (rnd(k, 43) - 0.5) * gone * 3.0, y0 + rise, -3.5 + (rnd(k, 45) - 0.5) * 1.0];
            spot(f, at, 0.12 + 0.12 * rnd(k, 46), [2.6, 2.2, 3.0], gone * (1.0 - gone * if last { 0.2 } else { 0.6 }));
        }
        let hero_p = hero(s.kit, eye, PI, Pose::STAND);
        // (A warm light just above his hand, so his arm reads as his and not as a shadow.)
        lamp(f, add(eye, [0.7, 0.5, -0.4]), [1.6, 1.3, 1.0], 4.0);
        actors_arm(f, &hero_p, eye, smooth((t - tr) / 0.9) * 0.9, s.t);
        // (The last time they stand low enough for his look down at the water, then rise with his
        // eyes and fade, gathered up with her into her stars.)
        let ys = if last { [3.0, 2.25, 1.5, 0.75] } else { [8.6, 6.6, 4.6, 2.6] };
        let fade = 1.0 - smooth((tilt - 0.4) / 0.4);
        for (j, i) in (4..8).enumerate() {
            light_word(f, s.kit, Font::Mine, s.text(i, N), [0.0, ys[j] + 16.0 * tilt, -2.8], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], if last { 1.0 } else { 1.7 }, [2.8, 2.8, 2.9, fade], [0.0; 4], write(s, i, N), false);
        }
    }
}

/// His right arm as he sees it in first person.
fn actors_arm(f: &mut Frame, p: &crate::mc_actors::Player, eye: V3, reach: f32, t: f32) {
    let forward = sub(f.camera.at, f.camera.eye);
    crate::mc_actors::arm_in_view(p, eye, forward, [0.0, 1.0, 0.0], reach, t, &mut f.live[1]);
}
