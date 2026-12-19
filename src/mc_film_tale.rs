//! Block World's film: the first verse (Wander, Sight, Design, Dream, Charm, Magic) and the opening before the first line. A meadow at sunrise, a lush cave, a hall of stained glass, islands in pastel clouds,
//! and a glade under a shaft of moonlight. Every scene is a pure function of the song's clock; the words come from the line at run time.

use crate::mc_actors::{Player, Pose};
use crate::mc_film::*;
use crate::mc_render::{Camera, Dissolve, Draw, Frame, Lamp, Sky, Sprite, SPOT};
use crate::mc_world::{add, b, cube, flag, len as dist, lerp, norm, scale, sub, Affine, Biome, Block, BlockDef, Pass, World, V3};
use crate::party_styles::Place;
use std::f32::consts::{PI, TAU};

// ---------------------------------------------------------------------------------- shared ----

/// A number 0-1 that is always the same for one cell and `salt`.
fn cell(x: i32, y: i32, z: i32, salt: u32) -> f32 {
    rnd((i64::from(x) * 73_856_093 ^ i64::from(y) * 19_349_663 ^ i64::from(z) * 83_492_791) as usize, salt)
}

/// One of `list`, chosen by `r` (0-1).
fn pick<T: Copy>(list: &[T], r: f32) -> T {
    list[((r * list.len() as f32) as usize).min(list.len() - 1)]
}

/// The face the words of a place are written in.
fn font_of(place: Place) -> Font {
    match place {
        Place::Dream | Place::Charm => Font::Script,
        Place::Sight | Place::Magic => Font::Didone,
        _ => Font::Serif,
    }
}

/// A soft spot of light.
fn spot(f: &mut Frame, at: V3, size: f32, colour: [f32; 4]) {
    f.sprites.push(Sprite { at, size, spin: 0.0, layer: SPOT, colour, add: true });
}

/// A word of light in the world, turned to face the eye.
#[allow(clippy::too_many_arguments)]
fn say(f: &mut Frame, kit: &Kit, font: Font, text: &str, at: V3, cap: f32, fill: [f32; 3], halo: [f32; 3], reveal: f32, alpha: f32) {
    let (right, up) = facing(&f.camera, at);
    light_word(f, kit, font, text, at, right, up, cap, [fill[0], fill[1], fill[2], alpha], [halo[0], halo[1], halo[2], alpha * 0.9], reveal, true);
}

/// A tree: a trunk and a rounded crown of leaves.
fn tree(w: &mut World, at: [i32; 3], height: i32, log: Block, leaves: Block, reach: f32) {
    let top = at[1] + height;
    let r = reach.ceil() as i32;
    for dx in -r..=r {
        for dz in -r..=r {
            for dy in -2..=3 {
                let d = (dx * dx + dz * dz) as f32 + (dy as f32 * 1.5).powi(2);
                if d <= reach * reach + cell(at[0] + dx, dy, at[2] + dz, 7) * 1.6 {
                    w.put([at[0] + dx, top + dy, at[2] + dz], leaves);
                }
            }
        }
    }
    w.fill([at[0], at[1], at[2]], [at[0], top, at[2]], log);
}

/// The morning sky at `t` s into the song: the sun climbs over the hills.
fn sunrise(t: f32) -> Sky {
    let rise = clamp01(t / 12.0);
    Sky { sun: norm([0.85, 0.03 + 0.3 * rise, -0.45]), sun_light: [3.4, 2.1, 1.1], beams: 1.1, fog_density: 0.009, ..sky_dawn() }
}

/// Word `i` of `n` on an arc across the far side of `c` as the eye sees it.
#[allow(clippy::too_many_arguments)]
fn arc_word(f: &mut Frame, s: &Shot, i: usize, n: usize, c: V3, spread: f32, depth: f32, y: f32, cap: f32, fill: [f32; 3], halo: [f32; 3]) {
    let eye = f.camera.eye;
    let d = norm([c[0] - eye[0], 0.0, c[2] - eye[2]]);
    let side = [-d[2], 0.0, d[0]];
    let u = if n > 1 { i as f32 / (n - 1) as f32 - 0.5 } else { 0.0 };
    let at = add(add(c, scale(d, depth + 0.5 * u * u * spread)), add(scale(side, u * spread), [0.0, y + 0.9 * (i % 2) as f32 - 0.25 * u.abs(), 0.0]));
    let a = s.at(i, n);
    let rise = 0.35 * (1.0 - ease_out(clamp01(a / 0.8)));
    say(f, s.kit, font_of(s.line.place), s.text(i, n), add(at, [0.0, -rise, 0.0]), cap, fill, halo, clamp01(a / 0.45), s.sung(i, n));
}

// --------------------------------------------------------------------------------- meadow ----

/// The path's middle (z) at `x`.
fn path_z(x: f32) -> f32 {
    1.8 * (x * 0.1).sin()
}

/// The top block's height at a column of the meadow: flat along the path, rolling away from it.
fn ground(x: i32, z: i32) -> i32 {
    let (fx, fz) = (x as f32, z as f32);
    let dz = (fz - path_z(fx)).abs();
    let open = clamp01((dz - 10.0) / 8.0);
    let roll = 1.2 + 1.6 * (fx * 0.09 + fz * 0.05).sin() * (fz * 0.07).cos() + 0.09 * dz.min(30.0);
    let far = (fz.abs() - 30.0).max(0.0) * 0.2;
    (open * (roll * if z < 0 { 0.5 } else { 1.0 }) + far).round().max(0.0) as i32
}

/// A small house with a roof, its corner at `at`.
fn house(w: &mut World, at: [i32; 2], tall: i32) {
    let y0 = (0..5).flat_map(|dx| (0..5).map(move |dz| (dx, dz))).map(|(dx, dz)| ground(at[0] + dx, at[1] + dz)).max().unwrap_or(0);
    let (planks, log, stone, roof) = (b("oak_planks"), b("oak_log"), b("cobblestone"), b("spruce_planks"));
    w.fill([at[0], -1, at[1]], [at[0] + 4, y0, at[1] + 4], stone);
    for h in 1..=tall {
        for d in 0..5 {
            for (x, z) in [(d, 0), (d, 4), (0, d), (4, d)] {
                let corner = (x == 0 || x == 4) && (z == 0 || z == 4);
                let door = x == 2 && z == 0 && h <= 2;
                w.set([at[0] + x, y0 + h, at[1] + z], if door { Block::AIR } else if corner { log } else { planks });
            }
        }
    }
    for j in 0..3 {
        w.fill([at[0] + j - 1, y0 + tall + 1 + j, at[1] + j - 1], [at[0] + 5 - j, y0 + tall + 1 + j, at[1] + 5 - j], roof);
    }
}

/// The meadow of the walk: a path through flowers and birches under hills, a village at its far end.
fn meadow() -> World {
    let mut w = World::new(Biome::default());
    let (grass, dirt, path) = (b("grass_block"), b("dirt"), b("dirt_path"));
    let flowers = ["dandelion", "poppy", "cornflower", "allium", "azure_bluet", "oxeye_daisy", "pink_tulip", "red_tulip", "white_tulip", "lily_of_the_valley"].map(b);
    let (short, fern) = (b("short_grass"), b("fern"));
    for x in -30..=125 {
        for z in -42..=42 {
            let top = ground(x, z);
            w.fill([x, -1, z], [x, top - 1, z], dirt);
            let dz = (z as f32 - path_z(x as f32)).abs();
            if dz < 1.5 + 0.5 * cell(x, 0, z, 3) {
                w.set([x, top, z], path);
                continue;
            }
            w.set([x, top, z], grass);
            let (r, dens) = (cell(x, 1, z, 5), if dz < 4.5 || dz > 9.0 && dz < 14.0 { 0.3 } else if dz < 9.0 { 0.04 } else { 0.1 });
            if r < dens {
                w.set([x, top + 1, z], pick(&flowers, cell(x, 2, z, 6)));
            } else if r < dens + 0.22 {
                w.set([x, top + 1, z], if cell(x, 3, z, 8) < 0.2 { fern } else { short });
            }
        }
    }
    let (birch, bl, oak, ol) = (b("birch_log"), b("birch_leaves"), b("oak_log"), b("oak_leaves"));
    for k in 0..90 {
        let (x, z) = (-26 + (rnd(k, 11) * 150.0) as i32, -34 + (rnd(k, 12) * 68.0) as i32);
        if (z as f32 - path_z(x as f32)).abs() < 5.0 || z > 6 && x < 40 || (84..124).contains(&x) && z.abs() < 16 {
            continue;
        }
        let h = 5 + (rnd(k, 13) * 3.0) as i32;
        if rnd(k, 14) < 0.7 {
            tree(&mut w, [x, ground(x, z) + 1, z], h, birch, bl, 2.3);
        } else {
            tree(&mut w, [x, ground(x, z) + 1, z], h - 1, oak, ol, 2.7);
        }
    }
    for (k, (x, z)) in [(90, -12), (98, 8), (106, -7), (113, 10), (118, -13), (124, 6)].into_iter().enumerate() {
        house(&mut w, [x, z], 3 + (k % 2) as i32);
    }
    w.fill([100, 1, -3], [102, 10, -1], b("stone_bricks"));
    w.fill([99, 11, -4], [103, 11, 0], b("spruce_planks"));
    w
}

/// How far along the path he is, `since` the first line began: he sets off a breath before it.
fn hero_x(since: f32) -> f32 {
    let w = (since + 0.7).max(0.0);
    2.0 + 3.2 * if w < 0.7 { w * w / 1.4 } else { w - 0.35 }
}

/// Where he stands at `since`.
fn walker_at(since: f32) -> V3 {
    let x = hero_x(since);
    [x, 1.0, path_z(x) + 0.5]
}

/// Him on the path at `since`: walking, facing along it.
fn walker(kit: &Kit, since: f32) -> Player {
    let x = hero_x(since);
    let ahead = path_z(x + 0.5) - path_z(x - 0.5);
    let pose = Pose::mix(&Pose::STAND, &Pose::walk(x * 3.3), clamp01((since + 0.7) / 0.5));
    hero(kit, walker_at(since), PI / 2.0 - ahead.atan(), pose)
}

/// The eye beside him, tracking him along the path.
fn wander_cam(since: f32) -> Camera {
    let h = walker_at(since);
    look([h[0] - 0.6 + 0.8 * (since * 0.35).sin(), 2.7 + 0.2 * (since * 0.5).sin(), h[2] + 5.6], [h[0] + 3.4, 1.9, h[2] - 0.6], 1.0)
}

/// The glint far ahead on the path, as seen at the end of the line (`end` s into it).
fn glint_at(end: f32) -> V3 {
    let x = hero_x(end) + 36.0;
    [x, 4.6, path_z(x) - 1.0]
}

fn meadow_post(f: &mut Frame) {
    f.post.bloom = 0.95;
    f.post.saturation = 1.18;
    f.post.tint = [1.04, 1.0, 0.93];
    f.post.vignette = 0.42;
}

/// Before the first line: the sun comes up over the hills, the title hangs in the sky, and the eye comes down to where he is about to walk.
pub fn opening(s: &Shot, title: &str, f: &mut Frame) {
    let u = clamp01(s.t / s.line.from.max(0.1));
    let e = smooth(u);
    f.sky = sunrise(s.t);
    // (Clear air while the title stands, the morning haze coming in as the eye comes down to him.)
    f.sky.fog_density = mix(0.002, f.sky.fog_density, e);
    draw_world(f, s.kit, "tale/meadow", Affine::ID);
    // (He sets off before the line: the eye ends on the pose the walk follows, so it never starts moving from rest.)
    let (end, h) = (wander_cam(s.since()), walker_at(0.0));
    let eye = mix3([h[0] - 14.0, 18.0, h[2] + 24.0], end.eye, e);
    let at = mix3([h[0] + 44.0, 15.0, -22.0], end.at, ease_out(u));
    f.camera = look(eye, at, mix(0.95, 1.0, e));
    put(f, &walker(s.kit, s.since()));
    meadow_post(f);
    f.post.focus = mix(10.0, 6.5, e);
    f.post.aperture = 0.06 * e;
    f.post.fade = 1.0 - smooth(s.t / 1.3);
    f.shadow = (h, 26.0);
    // (The title hangs over the hills in amethyst, dark against the rising sun so its rays break through the letters, and sinks again before the walk begins.)
    let mut t = World::new(Biome::default());
    build_word(&mut t, s.kit, title, Font::Mine, 8, [0, 0, 0], 1, |_, _, _| b("amethyst_block"));
    let sink = smooth((u - 0.72) / 0.24) + 1.0 - smooth((u - 0.02) / 0.4);
    let place = Affine::at([h[0] + 40.0, 7.0 - 30.0 * sink, -19.0]).then_inner(&Affine::turn(1, -0.878).then_inner(&Affine::scale(1.7)));
    live_world(f, s.kit, &t, &place);
    motes(f, [h[0] + 3.0, 3.0, h[2] + 1.0], 9.0, 50, s.t, [1.6, 1.2, 0.6], 41);
}

fn wander(s: &Shot, f: &mut Frame) {
    let (since, span) = (s.since(), s.length());
    f.sky = sunrise(s.t);
    draw_world(f, s.kit, "tale/meadow", Affine::ID);
    let p = walker(s.kit, since);
    put(f, &p);
    // (The last words: the eye leaves his side and finds the glint far ahead.)
    let e = smooth(clamp01((since - 0.7 * span) / (0.3 * span)));
    let g = glint_at(span);
    let base = wander_cam(since);
    let eye = mix3(base.eye, add(p.at, [-2.6, 1.9, 2.5]), e);
    f.camera = look(eye, mix3(base.at, g, e), mix(1.0, 0.62, e));
    meadow_post(f);
    f.post.focus = 6.5;
    f.post.aperture = 0.06 * (1.0 - e);
    f.shadow = (p.at, 26.0);
    let n = 13;
    for i in 0..n {
        let a = s.at(i, n);
        if a < 0.0 {
            continue;
        }
        let from = s.t - a - s.line.from;
        let wx = hero_x(from) + 4.5 + 0.9 * i as f32;
        let base = [wx, 2.2 + (i % 3) as f32 * 0.75, path_z(wx) - 3.0 - (i % 2) as f32 * 1.6];
        // (A word sung as the eye turns to the glint waits where the eye will look, left to right in
        // the order sung.)
        let turn = clamp01((from - 0.7 * span) / (0.3 * span));
        let end = add(walker_at(span), [-2.6, 1.9, 2.5]);
        let mid = add(end, scale(norm(sub(g, end)), 9.0));
        let (right, up) = facing(&look(end, g, 0.62), mid);
        let seen = add(add(mid, scale(right, 7.0 * turn - 3.5)), scale(up, 0.7 * (i % 2) as f32 - 0.9));
        let base = mix3(base, seen, smooth(clamp01(turn * 3.0)));
        let at = add(base, [0.0, 0.8 * ease_out(clamp01(a / 1.2)), 0.0]);
        let alpha = 1.0 - smooth((a - 3.6) / 1.6);
        say(f, s.kit, Font::Serif, s.text(i, n), at, 1.05, [2.4, 2.1, 1.5], [1.3, 0.8, 0.35], clamp01(a / 0.5), alpha);
        burst(f, [base[0], 1.4, base[2]], a, 12, 1.6, 1.3, [1.5, 1.1, 0.5], SPOT, 100 + i as u32 * 7);
    }
    motes(f, [p.at[0] + 3.0, 2.5, p.at[2]], 9.0, 60, s.t, [1.6, 1.2, 0.6], 41);
    // (A glint far ahead: it begins with the last words and flares as the eye finds it.)
    let a = s.at(n - 2, n);
    if a > 0.0 {
        let k = smooth(a / 0.6) * (1.0 + 0.25 * (s.t * 9.0).sin());
        spot(f, g, 10.0 * k, [2.6, 2.0, 1.2, 0.9]);
        f.sprites.push(Sprite { at: g, size: 7.0 * k, spin: s.t * 0.5, layer: s.kit.layer("particle/glint"), colour: [3.0, 2.8, 2.2, 1.0], add: true });
    }
    f.post.flash = [1.0, 0.96, 0.86, smooth((since - (span - 0.7)) / 0.7)];
}

// ----------------------------------------------------------------------------------- cave ----

/// Is the cell of the cave's hall open air: a half-ellipsoid with an arch cut through its far wall.
fn cave_air(x: i32, y: i32, z: i32) -> bool {
    if y < 1 {
        return false;
    }
    let (fx, fy, fz) = (x as f32, y as f32, z as f32);
    let wob = 1.0 + 0.08 * (fx * 0.7 + fz * 0.4).sin() + 0.06 * (fy * 0.9 - fz * 0.5).cos();
    let hall = ((fx / 13.0).powi(2) + ((fy - 1.0) / 10.0).powi(2) + ((fz - 8.0) / 20.0).powi(2)) * wob <= 1.0;
    hall || fz >= 16.0 && (fx / 7.2).powi(2) + ((fy - 1.0) / 9.0).powi(2) <= wob
}

/// A mossy cave with its mouth at the far end (z 28): vines, azaleas, dripstone, a pool.
fn cave() -> World {
    let mut w = World::new(Biome::default());
    let rock = ["stone", "tuff", "mossy_cobblestone", "dripstone_block", "cobbled_deepslate", "moss_block"].map(b);
    let (grass, moss, dirt, water) = (b("grass_block"), b("moss_block"), b("dirt"), b("water"));
    for x in -18..=18 {
        for z in -12..=44 {
            for y in -3..=18 {
                if z > 28 && y > 0 {
                    continue;
                }
                let at = [x, y, z];
                if y <= 0 {
                    let r = cell(x, 0, z, 21);
                    w.set(at, if y < 0 { dirt } else if r < 0.5 { grass } else { moss });
                } else if !cave_air(x, y, z) {
                    let r = cell(x, y, z, 22);
                    w.set(at, if r < 0.45 { rock[0] } else { pick(&rock, 0.2 + r * 0.8) });
                }
            }
        }
    }
    for x in -7..=-3 {
        for z in 4..=8 {
            if (x + 5) * (x + 5) + (z - 6) * (z - 6) <= 5 {
                w.set([x, 0, z], water);
            }
        }
    }
    let (vine, vine_end, drip) = (b("cave_vines_plant_lit"), b("cave_vines_lit"), b("pointed_dripstone"));
    let (azalea, bloom, carpet, short, fern, roots) = (b("azalea_leaves"), b("flowering_azalea_leaves"), b("moss_carpet"), b("short_grass"), b("fern"), b("hanging_roots"));
    for x in -17..=17 {
        for z in -11..=27 {
            for y in 1..=17 {
                if !w.get([x, y, z]).is_air() {
                    continue;
                }
                let r = cell(x, y, z, 23);
                if !w.get([x, y + 1, z]).is_air() {
                    let near = if z >= 15 { 0.1 } else { 0.07 };
                    if r < near {
                        let n = 2 + (cell(x, y, z, 24) * 5.0) as i32;
                        for d in 0..n {
                            if !w.get([x, y - d, z]).is_air() {
                                break;
                            }
                            w.set([x, y - d, z], if d == n - 1 { vine_end } else { vine });
                        }
                    } else if r < near + 0.05 {
                        w.set([x, y, z], drip);
                    } else if r < near + 0.07 {
                        w.set([x, y, z], roots);
                    }
                } else if y == 1 && w.get([x, 0, z]) != water {
                    if r < 0.02 {
                        w.set([x, 1, z], bloom);
                        w.set([x, 2, z], azalea);
                    } else if r < 0.05 {
                        w.set([x, 1, z], azalea);
                    } else if r < 0.2 {
                        w.set([x, 1, z], carpet);
                    } else if r < 0.34 {
                        w.set([x, 1, z], if cell(x, 3, z, 25) < 0.25 { fern } else { short });
                    } else if r < 0.345 {
                        w.set([x, 1, z], b("red_mushroom"));
                    }
                }
            }
        }
    }
    // (The ledge before the mouth: grass, a few trees, the world beyond lost in haze.)
    for x in -17..=17 {
        for z in 29..=44 {
            if cell(x, 1, z, 27) < 0.22 {
                w.set([x, 1, z], short);
            }
        }
    }
    for (x, z) in [(-9, 34), (8, 36), (-3, 41), (13, 31), (-14, 40)] {
        tree(&mut w, [x, 1, z], 5, b("birch_log"), b("birch_leaves"), 2.4);
    }
    w
}

fn cave_sky() -> Sky {
    Sky { sun: norm([0.18, 0.5, 0.85]), sun_light: [3.6, 2.7, 1.6], ambient: [0.1, 0.12, 0.16], least: [0.03, 0.035, 0.05], fog: [0.4, 0.34, 0.28], fog_density: 0.02, beams: 2.2, clouds: 0.3, ..sky_dawn() }
}

/// The fairy over the cave's floor at `t`.
fn cave_fairy(t: f32) -> V3 {
    [0.6 + 0.25 * (t * 0.7).sin(), 4.8 + 0.4 * (t * 1.1).sin(), 12.0]
}

fn sight(s: &Shot, f: &mut Frame) {
    let (since, span, k, t) = (s.since(), s.length(), s.k(), s.t);
    f.sky = cave_sky();
    draw_world(f, s.kit, "tale/cave", Affine::ID);
    let fp = cave_fairy(t);
    // (The eye walks in over his shoulder and climbs toward her.)
    let keys = [(0.0, [2.2, 1.6, -5.0]), (0.35, [2.6, 2.4, 1.6]), (0.75, [1.4, 3.6, 5.2]), (1.0, [0.8, 4.4, 8.4])];
    let aim = [(0.0, [0.2, 3.6, 10.0]), (0.5, [0.4, 4.3, 11.0]), (1.0, fp)];
    f.camera = look(rail(&keys, k), rail(&aim, k), mix(1.05, 0.75, smooth(clamp01((k - 0.7) / 0.3))));
    f.post.bloom = 1.35;
    f.post.saturation = 1.2;
    f.post.vignette = 0.5;
    f.post.focus = dist(sub(fp, f.camera.eye));
    f.post.aperture = 0.3 * smooth(clamp01((k - 0.65) / 0.3));
    f.water = Some(14.0 / 16.0);
    f.shadow = ([0.0, 4.0, 6.0], 24.0);
    let seen = smooth(clamp01((since - 0.4) / 2.0));
    let mut me = hero(s.kit, [-1.8, 1.0, 3.2], 0.35, Pose::mix(&Pose::STAND, &Pose::reach(1.0), smooth(clamp01((k - 0.45) / 0.2))));
    me.pose.head = [-0.3 * seen, 0.2 * seen, 0.0];
    me.light = [230, 110, 150, 0];
    put(f, &me);
    let open = mix(0.2, 0.75, smooth(k));
    let her = fairy(s.kit, sub(fp, [0.0, 0.95, 0.0]), PI, Pose::float(t));
    put(f, &her);
    wings_on(s.kit, f, &her, open, 0.12 * (t * 2.4).sin(), 200, None);
    aura(f, add(fp, [0.0, 0.2, 0.0]), [1.7, 1.3, 1.0], 6.0 + 4.0 * seen, t);
    motes(f, [0.5, 4.5, 7.0], 6.5, 110, t, [1.4, 1.1, 0.7], 31);
    let n = 9;
    for i in 0..n {
        let a = s.at(i, n);
        if a < 0.0 {
            continue;
        }
        let side = if i % 2 == 0 { -1.0 } else { 1.0 };
        let at = [side * (3.9 + 0.3 * (i / 2) as f32), 9.2 - i as f32 * 0.72 + 0.3 * (1.0 - ease_out(clamp01(a / 0.9))), 16.0 + 0.3 * i as f32];
        say(f, s.kit, Font::Didone, s.text(i, n), at, 1.0, [2.3, 2.2, 1.8], [0.55, 1.0, 0.5], clamp01(a / 0.5), 1.0);
    }
    f.post.flash = [1.0, 0.95, 0.9, (1.0 - smooth(since / 0.9)).max(smooth((since - (span - 0.8)) / 0.8))];
}

// ------------------------------------------------------------------------------------ hall ----

const GLASS: [&str; 6] = ["pink", "magenta", "purple", "light_blue", "cyan", "yellow"];

/// A round hall of pillars and stained glass, open to the sky, its floor in rings.
fn hall() -> World {
    let mut w = World::new(Biome::default());
    let (black, deep, quartz, gem, gold) = (b("polished_blackstone"), b("polished_deepslate"), b("quartz_block"), b("amethyst_block"), b("glowstone"));
    for x in -19..=19 {
        for z in -19..=19 {
            let r = ((x * x + z * z) as f32).sqrt();
            if r > 17.5 {
                continue;
            }
            let block = if r < 3.0 {
                quartz
            } else if r < 4.0 {
                gem
            } else if (7.0..8.0).contains(&r) {
                gold
            } else if (x + z) % 2 == 0 {
                black
            } else {
                deep
            };
            w.fill([x, -2, z], [x, 0, z], block);
        }
    }
    let glass: Vec<Block> = GLASS.iter().map(|c| b(&format!("{c}_stained_glass"))).collect();
    let band = 24;
    for seg in 0..band {
        let a0 = seg as f32 / band as f32 * TAU;
        for step in 0..8 {
            let a = a0 + step as f32 / 8.0 * TAU / band as f32;
            let (x, z) = ((a.cos() * 15.5).round() as i32, (a.sin() * 15.5).round() as i32);
            if step == 0 {
                w.fill([x, 1, z], [x, 16, z], quartz);
                w.set([x, 17, z], b("quartz_slab"));
            } else {
                w.fill([x, 2, z], [x, 14, z], glass[seg % glass.len()]);
                w.set([x, 1, z], quartz);
                w.fill([x, 15, z], [x, 16, z], quartz);
            }
        }
    }
    for k in 0..40 {
        let a = rnd(k, 31) * TAU;
        let r = 9.0 + rnd(k, 32) * 5.0;
        w.set([(a.cos() * r).round() as i32, 1, (a.sin() * r).round() as i32], b("amethyst_cluster"));
    }
    w
}

/// The last word of the line, built of stained glass that shines by itself, in colours that run along it.
fn glass_word(kit: &Kit, text: &str) -> World {
    let mut w = World::new(Biome::default());
    let wide = kit.cells(Font::Mine, text, 8).1.max(1);
    let glass: Vec<Block> = GLASS
        .iter()
        .map(|c| {
            let tex: &'static str = Box::leak(format!("{c}_stained_glass").into_boxed_str());
            BlockDef::new(&format!("lit_{c}_glass"), cube(tex)).pass(Pass::Translucent).flags(flag::GLOSS | flag::BRIGHT).light(8, 140).add()
        })
        .collect();
    build_word(&mut w, kit, text, Font::Mine, 8, [0, 0, 0], 2, |x, _, _| glass[((x * glass.len() as i32 / wide) as usize).min(glass.len() - 1)]);
    w
}

fn design_sky() -> Sky {
    Sky { sun: norm([0.25, 0.5, -0.8]), sun_light: [3.0, 2.0, 1.8], ambient: [0.3, 0.26, 0.45], top: [0.1, 0.08, 0.3], horizon: [0.3, 0.14, 0.34], fog: [0.35, 0.22, 0.4], fog_density: 0.005, beams: 1.2, ..sky_dusk() }
}

/// Spiral arms of light about `c`, turning, coloured pink, violet and blue.
fn swirl(f: &mut Frame, c: V3, t: f32, count: usize, reach: f32, tight: f32) {
    let palette = [[2.4, 0.6, 1.2], [1.4, 0.7, 2.6], [0.6, 1.5, 2.6], [2.6, 1.8, 1.0], [2.2, 0.9, 2.0]];
    for j in 0..count {
        let (arm, u) = (j % 5, (j / 5) as f32 / (count / 5) as f32);
        let a = arm as f32 * TAU / 5.0 + u * 6.5 * tight - t * (1.2 - 0.5 * u);
        let r = (0.8 + u * reach) * (0.8 + 0.2 * (t * 0.7 + arm as f32).sin());
        let at = add(c, [a.cos() * r, (u - 0.5) * 5.2 * tight + 0.4 * (a * 2.0 + t).sin(), a.sin() * r]);
        let fade = (1.0 - u * 0.7) * (0.6 + 0.4 * (t * 3.0 + j as f32).sin());
        let p = palette[arm];
        spot(f, at, 0.1 + 0.12 * (1.0 - u), [p[0], p[1], p[2], fade]);
    }
}

fn design(s: &Shot, f: &mut Frame) {
    let (k, t) = (s.k(), s.t);
    f.sky = design_sky();
    draw_world(f, s.kit, "tale/hall", Affine::ID);
    let c = [0.0, 5.4, 0.0];
    // (The eye orbits her: from her left side round to the front.)
    let a = mix(-1.0, 0.5, smooth(k));
    let r = mix(5.8, 4.0, smooth(k));
    f.camera = look(add(c, [a.sin() * r, 0.3 + 0.8 * (k * PI).sin(), a.cos() * r]), add(c, [0.0, 0.1, 0.0]), 1.0);
    f.post.bloom = 1.25;
    f.post.saturation = 1.25;
    f.post.vignette = 0.45;
    f.post.focus = r;
    f.post.aperture = 0.22;
    f.shadow = ([0.0, 4.0, 0.0], 22.0);
    let open = smooth(clamp01((k - 0.08) / 0.8));
    let mut her = fairy(s.kit, sub(c, [0.0, 0.95, 0.0]), 0.0, Pose::float(t));
    her.light = [255, 255, 0, 0];
    put(f, &her);
    wings_on(s.kit, f, &her, open, 0.06 * open * (t * 2.0).sin(), 210, None);
    f.lamps.push(Lamp { at: add(c, [0.0, 0.5, 1.5]), colour: [1.6, 0.9, 1.6], reach: 11.0 });
    f.lamps.push(Lamp { at: add(c, [3.0 * (t * 0.6).cos(), -1.0, 3.0 * (t * 0.6).sin()]), colour: [0.5, 1.0, 1.8], reach: 8.0 });
    swirl(f, c, t, 320, 4.0, 1.0 - 0.35 * k);
    motes(f, c, 7.0, 40, t, [1.8, 1.2, 1.8], 51);
    // (The last word, built of stained glass behind her, grows from its middle as it is sung.)
    let n = 8;
    let at = s.at(n - 1, n);
    if let Some(m) = s.kit.world("tale/glass_word").filter(|_| at > -0.1) {
        // (Up to the left of her wing, sized to fit there: higher and larger, it stood out of the picture.)
        let sc = (4.6 / s.kit.cells(Font::Mine, &s.text(n - 1, n), 8).1.max(4) as f32).min(0.3);
        let o = Affine::at([-6.9, 7.4 - 4.0 * sc, -1.35]).then_inner(&Affine::turn(1, 0.92).then_inner(&Affine::scale(sc)));
        let dissolve = Dissolve { origin: [0.0, 4.0, 0.0], radius: 3.0 + 40.0 * ease_out(clamp01(at / 1.2)), edge: 6.0, colour: [1.8, 0.8, 1.6], inward: false };
        f.draws.push(Draw { at: o, dissolve: Some(dissolve), ..Draw::new(&m) });
    }
    // (The earlier words come to either side of her, one by one, climbing as they are sung.)
    for i in 0..n - 1 {
        let a = s.at(i, n);
        if a < 0.0 {
            continue;
        }
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let (col, row) = (i / 2, i % 3);
        let at = add(c, [side * (2.5 + 0.35 * col as f32), -1.1 + 0.8 * row as f32 + 0.5 * ease_out(clamp01(a / 1.0)), -1.2 - 0.3 * i as f32]);
        say(f, s.kit, Font::Serif, s.text(i, n), at, 0.7, [2.4, 2.0, 2.4], [1.4, 0.5, 1.4], clamp01(a / 0.5), 1.0 - smooth((a - 3.0) / 1.2));
    }
    f.post.flash = [1.0, 0.95, 0.95, (1.0 - smooth(s.since() / 0.9)).max(smooth((s.since() - (s.length() - 0.8)) / 0.8))];
}

// ----------------------------------------------------------------------------------- dream ----

/// An island of grass with its rock hanging beneath, its edge uneven.
fn island(w: &mut World, c: [i32; 3], radius: f32, phase: f32) {
    let (grass, dirt, stone, tuff) = (b("grass_block"), b("dirt"), b("stone"), b("tuff"));
    let rr = radius.ceil() as i32 + 3;
    for dx in -rr..=rr {
        for dz in -rr..=rr {
            let (fx, fz) = (dx as f32, dz as f32);
            let a = fz.atan2(fx);
            let edge = radius * (1.0 + 0.16 * (a * 3.0 + phase).sin() + 0.08 * (a * 7.0 - phase).sin());
            let d = (fx * fx + fz * fz).sqrt();
            if d > edge {
                continue;
            }
            let depth = 2 + (radius * 1.3 * (1.0 - d / edge).powf(1.2)) as i32;
            for k in 0..depth {
                let at = [c[0] + dx, c[1] - k, c[2] + dz];
                w.set(at, if k == 0 { grass } else if k < 3 { dirt } else if cell(at[0], at[1], at[2], 41) < 0.25 { tuff } else { stone });
            }
        }
    }
}

/// A cloud: a flattened heap of white wool.
fn cloud(w: &mut World, c: [i32; 3], r: [f32; 3], salt: u32) {
    let (white, pink) = (b("white_wool"), b("pink_wool"));
    for dx in -(r[0] as i32)..=r[0] as i32 {
        for dy in -(r[1] as i32)..=r[1] as i32 {
            for dz in -(r[2] as i32)..=r[2] as i32 {
                let e = (dx as f32 / r[0]).powi(2) + (dy as f32 / r[1]).powi(2) + (dz as f32 / r[2]).powi(2);
                if e <= 0.8 + 0.3 * cell(c[0] + dx, c[1] + dy, c[2] + dz, salt) - 0.2 * (dy as f32 / r[1]).max(0.0) {
                    w.set([c[0] + dx, c[1] + dy, c[2] + dz], if dy < 0 && cell(dx, dy, dz, salt + 1) < 0.15 { pink } else { white });
                }
            }
        }
    }
}

const ISLANDS: [([i32; 3], f32); 6] = [([0, 0, 0], 9.0), ([24, 5, 12], 7.0), ([48, -1, -2], 11.0), ([-10, -7, 28], 6.0), ([32, -9, -26], 8.0), ([72, 6, 22], 7.0)];

/// Floating islands in pastel clouds: cherry trees, flowers, a pond and a waterfall.
fn islands() -> World {
    let mut w = World::new(Biome { grass: [0xA8, 0xD0, 0x6A], foliage: [0x90, 0xC0, 0x50], water: [0x6A, 0xA8, 0xF0] });
    for (k, (c, r)) in ISLANDS.iter().enumerate() {
        island(&mut w, *c, *r, k as f32 * 1.7);
    }
    let (clog, cleaf) = (b("cherry_log"), b("cherry_leaves"));
    let flowers = ["pink_tulip", "allium", "azure_bluet", "lily_of_the_valley", "pink_petals", "cornflower", "oxeye_daisy"].map(b);
    let (short, water) = (b("short_grass"), b("water"));
    for (k, (c, r)) in ISLANDS.iter().enumerate() {
        let rr = *r as i32;
        for dx in -rr..=rr {
            for dz in -rr..=rr {
                let at = [c[0] + dx, c[1], c[2] + dz];
                if w.get(at).is_air() || !w.get([at[0], at[1] + 1, at[2]]).is_air() {
                    continue;
                }
                let q = cell(at[0], at[1], at[2], 43);
                if q < 0.16 {
                    w.set([at[0], at[1] + 1, at[2]], pick(&flowers, cell(at[0], 1, at[2], 44)));
                } else if q < 0.34 {
                    w.set([at[0], at[1] + 1, at[2]], short);
                }
            }
        }
        let trees: &[(i32, i32)] = match k {
            0 => &[(-5, -5), (5, -6)],
            1 => &[(-3, -5)],
            2 => &[(4, 3), (-6, -4), (7, -6)],
            _ => &[(1, 1)],
        };
        for (dx, dz) in trees {
            tree(&mut w, [c[0] + dx, c[1] + 1, c[2] + dz], 5, clog, cleaf, 3.1);
        }
    }
    // (The pond on the second island, and its water pouring off the edge.)
    let (c, r) = ISLANDS[1];
    for dx in 2..=4 {
        for dz in -1..=1 {
            w.set([c[0] + dx, c[1], c[2] + dz], water);
        }
    }
    let edge = c[0] + r as i32 + 1;
    for x in c[0] + 5..=edge {
        w.set([x, c[1], c[2]], water);
    }
    w.fill([edge, c[1] - 26, c[2]], [edge, c[1], c[2]], water);
    for k in 0..46 {
        let cx = -14 + (rnd(k, 51) * 100.0) as i32;
        let cz = -34 + (rnd(k, 52) * 74.0) as i32;
        let (cy, cz) = if k % 6 == 0 { (4 + (rnd(k, 53) * 16.0) as i32, -34 - (rnd(k, 52) * 14.0) as i32) } else { (-24 + (rnd(k, 53) * 18.0) as i32, cz) };
        cloud(&mut w, [cx, cy, cz], [5.0 + rnd(k, 54) * 6.0, 1.8 + rnd(k, 55) * 1.6, 4.0 + rnd(k, 56) * 5.0], 60 + k as u32);
    }
    w
}

/// The sky of the dream: lilac and rose, warming toward gold as `w` (0-1) goes up.
fn dream_sky(w: f32) -> Sky {
    let day = Sky {
        top: [0.4, 0.34, 0.8],
        horizon: [1.0, 0.64, 0.84],
        sun: norm([-0.5, 0.4, -0.7]),
        sun_light: [2.9, 2.0, 2.2],
        ambient: [0.78, 0.66, 0.95],
        fog: [0.96, 0.7, 0.88],
        fog_density: 0.007,
        beams: 1.0,
        clouds: 0.9,
        ..sky_dusk()
    };
    let gold = Sky { top: [0.35, 0.3, 0.75], horizon: [1.0, 0.6, 0.4], sun: norm([-0.8, 0.14, -0.5]), sun_light: [3.4, 1.9, 0.9], fog: [1.0, 0.65, 0.5], ..day };
    sky_mix(&day, &gold, w)
}

/// Where the two come to rest on the last island.
const LAND: V3 = [47.0, 0.0, -1.0];

/// Along the way between the islands: `p` 0-4.
fn route(p: f32) -> V3 {
    rail(&[(0.0, [-3.0, 1.0, 1.0]), (1.0, [12.0, 9.5, 7.0]), (2.0, [24.0, 14.0, 12.0]), (3.0, [37.0, 9.0, 5.0]), (4.0, [LAND[0] - 0.7, LAND[1], LAND[2]])], p)
}

/// The eye about `c`: `phi` 0 behind them (along -x), a quarter turn (1.57) beside them on the +z side, `r` away.
fn about(c: V3, phi: f32, r: f32, lift: f32) -> V3 {
    add(c, [-phi.cos() * r, lift, phi.sin() * r])
}

fn dream(s: &Shot, f: &mut Frame) {
    let (k, t, span) = (s.k(), s.t, s.length());
    f.sky = dream_sky(0.35 * k);
    draw_world(f, s.kit, "tale/islands", Affine::ID);
    let flow = |k: f32| 4.0 * smooth(k);
    let feet = route(flow(k));
    let heading = sub(route(flow(k) + 0.05), route((flow(k) - 0.05).max(0.0)));
    let yaw = heading[0].atan2(heading[2]);
    let land = smooth((k - 0.82) / 0.18);
    let mut me = hero(s.kit, feet, yaw, Pose::mix(&Pose::float(t), &Pose::STAND, land));
    me.turn[0] = 0.25 * (1.0 - land);
    me.pose.arm_l = lerp(me.pose.arm_l, [2.9, 0.0, 0.1], 1.0 - land);
    me.light = [255, 200, 255, 0];
    put(f, &me);
    let her_at = add(feet, [0.8 * yaw.cos() * (1.0 - land) + 1.4 * land, 1.35 - 0.2 * land + 0.15 * (t * 1.3).sin(), -0.8 * yaw.sin() * (1.0 - land)]);
    let her = fairy(s.kit, her_at, mix(yaw, -PI / 2.0, land), Pose::float(t));
    put(f, &her);
    wings_on(s.kit, f, &her, 0.8, 0.2 * (t * 3.0).sin(), 160, None);
    aura(f, add(her_at, [0.0, 1.0, 0.0]), [1.7, 1.0, 1.5], 7.0, t);
    // (The eye trails them, then swings round beside them as they come down.)
    let eye = |k: f32| {
        let c = add(route(flow(k)), [0.7, 1.35, 0.0]);
        look(about(c, mix(0.5, 1.5, smooth(k)), mix(8.0, 5.6, smooth(k)), 0.3 + 0.9 * k), add(c, [2.0 * (1.0 - k), 0.6 * (1.0 - k), 0.0]), 1.0)
    };
    let c = add(feet, [0.7, 1.35, 0.0]);
    f.camera = eye(k);
    f.post.bloom = 1.1;
    f.post.saturation = 1.2;
    f.post.tint = [1.03, 0.97, 1.05];
    f.post.focus = dist(sub(c, f.camera.eye));
    f.post.aperture = 0.1;
    f.shadow = (c, 28.0);
    f.post.flash = [1.0, 0.92, 1.0, 1.0 - smooth(s.since() / 0.9)];
    petals(f, s.kit, c, [9.0, 5.0, 9.0], 60, t);
    motes(f, c, 8.0, 50, t, [1.6, 1.1, 1.6], 61);
    // (Each word waits on the way ahead of them, among the clouds, to the right of them as the eye
    // then saw them: where the way turns from the eye they would stand behind her wings.)
    let n = 9;
    for i in 0..n {
        let a = s.at(i, n);
        if a < 0.0 {
            continue;
        }
        let from = clamp01((s.t - a - s.line.from) / span);
        let (right, _) = facing(&eye(from), route(flow(from)));
        let at = add(add(route(flow(from) + 0.8), [0.0, 1.0 + (i % 3) as f32 * 0.9, 0.0]), scale(right, 2.5));
        // (A word they pass close by the eye fades rather than fill the picture.)
        let near = smooth((dist(sub(at, f.camera.eye)) - 3.0) / 3.0);
        say(f, s.kit, Font::Script, s.text(i, n), at, 1.7, [2.3, 1.9, 2.4], [1.3, 0.5, 1.2], clamp01(a / 0.5), near * (1.0 - smooth((a - 3.0) / 1.5)));
    }
}

/// The two come to rest by the cherry tree on the last island, close, the eye circling.
fn charm(s: &Shot, f: &mut Frame) {
    let (k, t) = (s.k(), s.t);
    f.sky = dream_sky(0.35 + 0.4 * k);
    draw_world(f, s.kit, "tale/islands", Affine::ID);
    let hold = Pose::mix(&Pose::STAND, &Pose::reach(0.9), smooth(k * 3.0));
    let mut me = hero(s.kit, [LAND[0] - 0.7, LAND[1], LAND[2]], PI / 2.0, hold);
    me.light = [255, 210, 235, 0];
    put(f, &me);
    let her_at = [LAND[0] + 0.7, LAND[1] + 1.15 + 0.25 * smooth(k * 2.0) + 0.15 * (t * 1.3).sin(), LAND[2]];
    let her = fairy(s.kit, her_at, -PI / 2.0, Pose::float(t));
    put(f, &her);
    wings_on(s.kit, f, &her, 0.8, 0.2 * (t * 3.0).sin(), 190, None);
    let c = [LAND[0], 1.35, LAND[2]];
    aura(f, add(c, [0.4, 0.4, 0.0]), [2.0, 1.2, 0.9], 8.0, t);
    // (The eye of the dream goes on round them, closing in; the focus draws the background soft.)
    let r = mix(5.6, 4.4, smooth(k));
    f.camera = look(about(c, mix(1.5, 1.95, smooth(k)), r, mix(1.2, 1.4, smooth(k))), add(c, [0.0, 0.9 * smooth(k * 2.0), 0.0]), mix(1.0, 1.1, smooth(k)));
    f.post.bloom = 1.1;
    f.post.saturation = 1.2;
    f.post.tint = [1.03, 0.97, 1.05];
    f.post.focus = r;
    f.post.aperture = 0.1;
    f.shadow = (c, 24.0);
    // (Hearts rise between them all the time, and a burst of them comes with each word.)
    let heart_layer = s.kit.layer("particle/heart");
    for j in 0..22 {
        let age = (t * 0.45 + j as f32 / 22.0).fract();
        let at = add(c, [(rnd(j, 71) - 0.5) * 1.4 + 0.3 * (age * 7.0 + j as f32).sin(), 0.4 + age * 3.2, (rnd(j, 72) - 0.5) * 1.2]);
        f.sprites.push(Sprite { at, size: 0.22 + 0.2 * rnd(j, 73), spin: 0.0, layer: heart_layer, colour: [1.0, 1.0, 1.0, 1.0 - age * age], add: false });
    }
    petals(f, s.kit, c, [6.0, 4.0, 6.0], 40, t);
    motes(f, c, 4.0, 40, t, [2.0, 1.2, 0.8], 81);
    let n = 7;
    for i in 0..n {
        burst(f, add(c, [0.0, 0.9, 0.0]), s.at(i, n), 7, 2.6, 1.6, [1.0, 1.0, 1.0], heart_layer, 200 + i as u32 * 5);
        arc_word(f, s, i, n, c, 8.0, 1.4, 1.9, 0.95, [2.4, 2.0, 2.2], [1.6, 0.6, 0.9]);
    }
}

// ----------------------------------------------------------------------------------- magic ----

/// The bottom of a deep sinkhole: a round glade, mossy walls rising to a shaft that opens to the sky far above.
fn glade() -> World {
    let mut w = World::new(Biome::default());
    let rock = ["stone", "tuff", "mossy_cobblestone", "moss_block", "moss_block", "dripstone_block"].map(b);
    let (grass, moss, dirt) = (b("grass_block"), b("moss_block"), b("dirt"));
    let inner = |y: f32, a: f32| -> f32 {
        let narrow = if y > 24.0 { (y - 24.0) * 0.22 } else { 0.0 };
        11.5 + 1.4 * (y * 0.3 + a * 3.0).sin() + (a * 5.0 - y * 0.17).sin() - narrow - 0.045 * (y - 6.0).abs()
    };
    for x in -21..=21 {
        for z in -21..=21 {
            let (r, a) = (((x * x + z * z) as f32).sqrt(), (z as f32).atan2(x as f32));
            for y in -3..=46 {
                if r > 20.5 || y > 0 && r <= inner(y as f32, a) {
                    continue;
                }
                let q = cell(x, y, z, 91);
                let block = if y < 0 {
                    dirt
                } else if y == 0 {
                    if r < 8.5 && q < 0.8 { grass } else { moss }
                } else if y == 46 {
                    grass
                } else {
                    pick(&rock, q)
                };
                w.set([x, y, z], block);
            }
        }
    }
    let (vine, vine_end, carpet, short, shroom) = (b("cave_vines_plant_lit"), b("cave_vines_lit"), b("moss_carpet"), b("short_grass"), b("red_mushroom"));
    for x in -12..=12 {
        for z in -12..=12 {
            let (r, q) = (((x * x + z * z) as f32).sqrt(), cell(x, 1, z, 92));
            if r > 11.0 || !w.get([x, 1, z]).is_air() || w.get([x, 0, z]).is_air() {
                continue;
            }
            if q < 0.16 {
                w.set([x, 1, z], carpet);
            } else if q < 0.3 {
                w.set([x, 1, z], short);
            } else if q < 0.306 {
                w.set([x, 1, z], shroom);
            }
        }
    }
    for k in 0..36 {
        let a = rnd(k, 95) * TAU;
        let r = 9.0 + rnd(k, 96) * 2.0;
        w.put([(a.cos() * r).round() as i32, 1, (a.sin() * r).round() as i32], b("amethyst_cluster"));
    }
    for k in 0..44 {
        let a = k as f32 / 44.0 * TAU + rnd(k, 93) * 0.1;
        let r = inner(45.0, a) - 0.6;
        let (x, z) = ((a.cos() * r).round() as i32, (a.sin() * r).round() as i32);
        let n = 3 + (rnd(k, 94) * 7.0) as i32;
        for d in 0..n {
            w.set([x, 45 - d, z], if d == n - 1 { vine_end } else { vine });
        }
    }
    w
}

/// Roses and other flowers in two rings on the glade's floor.
fn roses() -> World {
    let mut w = World::new(Biome::default());
    let (bush, poppy, red, pink) = (b("rose_bush"), b("poppy"), b("red_tulip"), b("pink_tulip"));
    for k in 0..44 {
        let a = k as f32 / 44.0 * TAU;
        w.set([(a.cos() * 5.4).round() as i32, 1, (a.sin() * 5.4).round() as i32], if k % 3 == 0 { bush } else { poppy });
    }
    for k in 0..28 {
        let a = (k as f32 + 0.5) / 28.0 * TAU;
        w.set([(a.cos() * 4.1).round() as i32, 1, (a.sin() * 4.1).round() as i32], if k % 2 == 0 { red } else { pink });
    }
    w
}

fn magic(s: &Shot, f: &mut Frame) {
    let (since, span, k, t) = (s.since(), s.length(), s.k(), s.t);
    f.sky = Sky { sun: norm([0.3, 0.9, 0.2]), sun_light: [1.1, 1.4, 2.4], ambient: [0.3, 0.34, 0.6], least: [0.07, 0.08, 0.15], fog: [0.1, 0.12, 0.28], fog_density: 0.012, beams: 1.6, moon: 1.0, ..sky_night() };
    draw_world(f, s.kit, "tale/glade", Affine::ID);
    // (The ring blooms round the two, from one point on its edge both ways at once.)
    let bloom = ease_out(clamp01((since - 0.15) / (0.6 * span)));
    if let Some(m) = s.kit.world("tale/roses") {
        let dissolve = Dissolve { origin: [5.4, 1.0, 0.0], radius: 0.5 + 11.5 * bloom, edge: 2.5, colour: [0.7, 0.25, 0.4], inward: false };
        f.draws.push(Draw { dissolve: Some(dissolve).filter(|_| bloom < 1.0), ..Draw::new(&m) });
    }
    let up = ease_in(clamp01((since - (span - 1.7)) / 1.7));
    let mut me = hero(s.kit, [-0.8, 1.0 + 13.0 * up, 0.0], PI / 2.0, Pose::mix(&Pose::reach(0.7), &Pose::float(t), up));
    me.light = [255, 140, 220, 0];
    put(f, &me);
    let her = fairy(s.kit, [0.8, 1.9 + 13.0 * up, 0.0], -PI / 2.0, Pose::float(t));
    put(f, &her);
    wings_on(s.kit, f, &her, 0.75 + 0.2 * up, 0.12 * (t * 3.0).sin(), 220, None);
    let c = [0.0, 2.6 + 13.0 * up, 0.0];
    aura(f, add(c, [0.8, 0.0, 0.0]), [1.5, 1.0, 2.0], 9.0, t);
    f.lamps.push(Lamp { at: [4.0 * (t * 0.8).cos(), 1.6, 4.0 * (t * 0.8).sin()], colour: [1.6, 0.4, 0.7 * bloom], reach: 7.0 * bloom });
    // (The eye circles them, then drops below and looks up the shaft as they rise.)
    let eye = about([0.0, 1.0 + 11.0 * up, 0.0], mix(0.9, 2.2, smooth(k)), mix(8.6, 3.6, up), mix(3.4, 0.6, up));
    f.camera = look(eye, add(c, [0.0, 3.0 * up, 0.0]), mix(1.0, 1.2, up));
    f.post.bloom = 1.4;
    f.post.exposure = 1.25;
    f.post.saturation = 1.2;
    f.post.tint = [0.96, 0.98, 1.08];
    f.post.focus = dist(sub(c, eye));
    f.post.aperture = 0.25 * (1.0 - up);
    f.shadow = ([0.0, 12.0, 0.0], 30.0);
    // (Glyphs of the enchanting table wheel round them in three rings and answer each word.)
    let n = 5;
    let beat = (0..n).map(|i| pulse(s.at(i, n), 0.08, 0.6)).fold(0.0, f32::max);
    for j in 0..66 {
        let ring = j % 3;
        let th = j as f32 * 2.399 + t * (0.95 - 0.25 * ring as f32);
        let r = (2.2 + ring as f32 * 1.35) * (1.0 + 0.3 * beat);
        let at = add(c, [th.cos() * r, -0.3 + 1.6 * (j as f32 * 1.7 + t * 0.7).sin() + ring as f32 * 0.4, th.sin() * r]);
        let layer = s.kit.layer(&format!("particle/sga_{}", (b'a' + ((j * 7) % 26) as u8) as char));
        f.sprites.push(Sprite { at, size: 0.34, spin: 0.0, layer, colour: [0.6 + 0.5 * beat, 0.45, 1.6, 0.8], add: true });
    }
    motes(f, c, 6.0, 60, t, [1.6, 0.8, 2.0], 91);
    for i in 0..n - 1 {
        arc_word(f, s, i, n, c, 9.0, 3.0, 1.0 + 0.5 * i as f32, 0.85, [2.2, 2.0, 2.6], [1.0, 0.5, 1.8]);
    }
    // (The last word is the biggest and burns brightest, over their heads.)
    let a = s.at(n - 1, n);
    let at = add(c, [0.0, 3.2, 0.0]);
    let glow = 0.7 + 0.5 * pulse(a, 0.2, 1.0);
    say(f, s.kit, Font::Didone, s.text(n - 1, n), at, 1.8, [4.0 * glow, 3.2 * glow, 5.0 * glow], [2.0, 0.9, 3.0], clamp01(a / 0.5), 1.0);
    spot(f, at, 7.0 * clamp01(a / 0.4), [1.2, 0.6, 2.0, 0.5 * clamp01(a / 0.5)]);
}

// ------------------------------------------------------------------------------------ plan ----

/// What the opening needs.
pub fn opening_plan(plan: &mut Plan) {
    plan.world("tale/meadow", |_| meadow());
}

pub fn prepare(line: &Line, plan: &mut Plan) {
    match line.place {
        Place::Wander => plan.world("tale/meadow", |_| meadow()),
        Place::Sight => plan.world("tale/cave", |_| cave()),
        Place::Design => {
            plan.world("tale/hall", |_| hall());
            let text = line.words.last().map(|w| w.text.clone()).unwrap_or_default();
            plan.world("tale/glass_word", move |k| glass_word(k, &text));
        }
        Place::Dream | Place::Charm => plan.world("tale/islands", |_| islands()),
        _ => {
            plan.world("tale/glade", |_| glade());
            plan.world("tale/roses", |_| roses());
        }
    }
}

pub fn draw(s: &Shot, f: &mut Frame) {
    match s.line.place {
        Place::Wander => wander(s, f),
        Place::Sight => sight(s, f),
        Place::Design => design(s, f),
        Place::Dream => dream(s, f),
        Place::Charm => charm(s, f),
        _ => magic(s, f),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_walk_is_smooth_and_the_ground_flat_on_the_path() {
        assert!((hero_x(-5.0) - 2.0).abs() < 1e-5);
        assert!(hero_x(1.0) > hero_x(0.5));
        assert!((0..120).all(|x| ground(x, path_z(x as f32).round() as i32) == 0));
    }
}
