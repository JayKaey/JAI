//! Block World's film: the hums (Hum) and what came later (Years, Vanish, Road, Fire, Lighter).
//! A pond at night, a hill through the seasons, a wilting ring of flowers, a lonely road, a
//! campfire and a row of candles. Every scene is a pure function of the song's clock; each line's
//! words come from the line itself, so none of the song is written here.

use crate::mc_actors::{self as actors, Player, Pose};
use crate::mc_film::*;
use crate::mc_render::{Dissolve, Draw, Frame, Lamp, Sky, Sprite, SPOT};
use crate::mc_world::{add, b, scale, Affine, Biome, Block, BlockDef, Model, Vertex, World, NONE, V3};
use crate::party_styles::Place;
use std::f32::consts::{PI, TAU};

/// How the hero is lit in the dark: [shade, sky, block, glow].
const DARK: [u8; 4] = [255, 70, 150, 0];
/// The surface of the pond (a water block's top).
const WATER_TOP: f32 = -1.0 + 14.0 / 16.0;

pub fn prepare(line: &Line, plan: &mut Plan) {
    match line.place {
        Place::Hum => plan.world("hum/pond", |_| pond()),
        Place::Years => {
            for season in 0..3 {
                plan.world(&format!("years/{season}"), move |_| hill(season));
            }
        }
        Place::Vanish => {
            plan.world("vanish/alive", |_| ring(true));
            plan.world("vanish/dead", |_| ring(false));
            for (i, w) in line.words.iter().enumerate() {
                let text = w.text.clone();
                plan.world(&format!("vanish/{}/{i}", line.index), move |kit| crumbling(kit, &text, i));
            }
        }
        Place::Road => {
            plan.world("road/path", |_| path());
            for (i, w) in line.words.iter().enumerate() {
                let text = w.text.clone();
                plan.world(&format!("road/{}/{i}", line.index), move |kit| sign(kit, &text));
            }
        }
        Place::Fire => {
            plan.world("fire/camp", |_| camp());
        }
        Place::Lighter => {
            plan.world("lighter/table", |_| table());
            plan.world("lighter/out", |_| candle(false));
            plan.world("lighter/lit", |_| candle(true));
        }
        _ => {}
    }
}

pub fn draw(s: &Shot, f: &mut Frame) {
    match s.line.place {
        Place::Hum => hum(s, f),
        Place::Years => years(s, f),
        Place::Vanish => vanish(s, f),
        Place::Road => road(s, f),
        Place::Fire => fire(s, f),
        _ => lighter(s, f),
    }
}

// --------------------------------------------------------------------------------- helpers ----

/// A soft spot of light.
fn spot(f: &mut Frame, at: V3, size: f32, colour: [f32; 4]) {
    f.sprites.push(Sprite { at, size, spin: 0.0, layer: SPOT, colour, add: true });
}

/// Dust rising from the box that stands on `base` (half sizes `size`, full height `size[1]`).
fn rising(f: &mut Frame, base: V3, size: V3, count: usize, t: f32, colour: [f32; 3], seed: u32) {
    for k in 0..count {
        let y = (rnd(k, seed) + t * (0.12 + rnd(k, seed + 1) * 0.2) / size[1].max(0.1)).rem_euclid(1.0);
        let sway = (t * (0.6 + rnd(k, seed + 2)) + rnd(k, seed + 3) * 6.3).sin() * 0.4;
        let at = [base[0] + (rnd(k, seed + 4) * 2.0 - 1.0) * size[0] + sway, base[1] + y * size[1], base[2] + (rnd(k, seed + 5) * 2.0 - 1.0) * size[2]];
        let twinkle = 0.6 + 0.4 * (t * (2.0 + rnd(k, seed + 6) * 3.0) + rnd(k, seed + 7) * 9.0).sin();
        spot(f, at, 0.07 + rnd(k, seed + 8) * 0.08, [colour[0], colour[1], colour[2], (y * (1.0 - y) * 4.0).min(1.0) * twinkle]);
    }
}

/// A tree of `height` logs with a round crown.
fn tree(w: &mut World, [x, y, z]: [i32; 3], height: i32, log: Block, leaves: Block) {
    for dy in 0..height {
        w.set([x, y + dy, z], log);
    }
    for dy in -1..=2 {
        let r: i32 = if dy < 1 { 2 } else { 1 };
        for dx in -r..=r {
            for dz in -r..=r {
                if r == 2 && dx.abs() == 2 && dz.abs() == 2 && (dx + dz + dy).rem_euclid(2) == 0 {
                    continue;
                }
                w.put([x + dx, y + height - 1 + dy, z + dz], leaves);
            }
        }
    }
}

/// A cell number to hash on.
fn cell(x: i32, z: i32) -> usize {
    ((x + 64) * 211 + (z + 64)) as usize
}

/// A way of unit length.
fn unit(v: V3) -> V3 {
    scale(v, 1.0 / (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6))
}

/// The ways right and up of a word standing at `at`, turned to the eye.
fn face(f: &Frame, at: V3) -> (V3, V3) {
    facing(&f.camera, at)
}

/// The finish of the night scenes: exposure, bloom, a cool tint.
fn night_post(f: &mut Frame, bloom: f32) {
    f.post.exposure = 1.2;
    f.post.bloom = bloom;
    f.post.saturation = 0.95;
    f.post.tint = [0.92, 0.97, 1.1];
    f.post.vignette = 0.5;
}

/// The sky at `a` days into a time-lapse (0: sunrise, 0.25: noon, 0.5: sunset, 0.75: midnight).
fn clock_sky(a: f32) -> Sky {
    let day = a.rem_euclid(1.0);
    let ang = day * TAU;
    let e = ang.sin();
    let dir = [ang.cos() * 0.9, e, 0.35];
    let edge = if day < 0.5 { sky_dawn() } else { sky_dusk() };
    let moonlit = Sky { ambient: [0.16, 0.2, 0.36], ..sky_night() };
    let mut sky = if e > 0.0 { sky_mix(&edge, &sky_noon(), smooth(e / 0.45)) } else { sky_mix(&edge, &moonlit, smooth(-e / 0.4)) };
    // (Below the horizon the light is the moon's: the sun's path mirrored, so it never swings round in one frame.)
    sky.sun = unit([dir[0], e.abs().max(0.04), dir[2]]);
    sky
}

// ------------------------------------------------------------------------------------- hum ----

fn pond() -> World {
    let mut w = World::new(Biome { grass: [0x4A, 0x70, 0x38], foliage: [0x2E, 0x5A, 0x22], water: [0x1E, 0x3C, 0x78] });
    let (grass, dirt, bank, water) = (b("grass_block"), b("dirt"), b("coarse_dirt"), b("water"));
    let flowers = ["allium", "cornflower", "oxeye_daisy", "azure_bluet", "lily_of_the_valley"];
    for x in -28..=28 {
        for z in -22..=34 {
            let h = cell(x, z);
            let r = (x as f32).hypot(z as f32 - 8.0) + rnd(h, 3);
            w.fill([x, -4, z], [x, -2, z], dirt);
            if r < 8.6 {
                w.set([x, -1, z], water);
                if r < 7.4 && rnd(h, 4) < 0.05 {
                    w.set([x, 0, z], b("lily_pad"));
                }
            } else if r < 10.2 {
                w.set([x, -1, z], bank);
                if rnd(h, 5) < 0.2 {
                    w.set([x, 0, z], b("tall_grass"));
                }
            } else {
                w.set([x, -1, z], grass);
                let p = rnd(h, 5);
                if p < 0.2 {
                    w.set([x, 0, z], b("short_grass"));
                } else if p < 0.25 {
                    w.set([x, 0, z], b(flowers[(rnd(h, 6) * 5.0) as usize % 5]));
                }
            }
        }
    }
    for k in 0..60 {
        let (x, z) = ((rnd(k, 11) * 52.0 - 26.0) as i32, (rnd(k, 12) * 50.0 - 18.0) as i32);
        let far = (x as f32).hypot(z as f32 - 8.0) < 13.0 || (z > 10 && x.abs() < 13) || (x.abs() < 4 && z < 3);
        if !far {
            let (log, leaves) = if rnd(k, 13) < 0.5 { (b("spruce_log"), b("spruce_leaves")) } else { (b("oak_log"), b("oak_leaves")) };
            tree(&mut w, [x, 0, z], 4 + (rnd(k, 14) * 4.0) as i32, log, leaves);
        }
    }
    w
}

/// Her, as stars: dots (place in blocks, size) outlining a figure with wings.
fn her_points() -> Vec<([f32; 2], f32)> {
    let mut p: Vec<([f32; 2], f32)> = Vec::new();
    // (A row of dots from `a` to `c`, and its mirror image where `both`.)
    let mut line = |a: [f32; 2], c: [f32; 2], size: f32, both: bool| {
        let n = ((c[0] - a[0]).hypot(c[1] - a[1]) / 0.55).ceil().max(1.0) as usize;
        for k in 0..=n {
            let u = k as f32 / n as f32;
            let at = [a[0] + (c[0] - a[0]) * u, a[1] + (c[1] - a[1]) * u];
            p.push((at, size));
            if both && at[0].abs() > 0.01 {
                p.push(([-at[0], at[1]], size));
            }
        }
    };
    for k in 0..12 {
        let a = k as f32 / 12.0 * TAU;
        let at = [a.cos() * 0.9, 6.3 + a.sin() * 0.9];
        line(at, at, 0.2, false);
    }
    line([0.0, 5.3], [0.0, 0.2], 0.2, false);
    line([0.0, 4.6], [2.4, 2.8], 0.18, true);
    line([0.0, 0.2], [1.0, -4.2], 0.18, true);
    for w in [[0.5, 4.8], [3.0, 7.6], [6.0, 10.0], [9.0, 10.8], [8.8, 7.5], [7.0, 5.0], [4.4, 3.2], [0.8, 3.8]].windows(2) {
        line(w[0], w[1], 0.2, true);
    }
    for w in [[4.4, 3.2], [6.0, 0.5], [4.4, -1.6], [2.0, 1.2], [0.7, 3.0]].windows(2) {
        line(w[0], w[1], 0.2, true);
    }
    for tip in [[9.0, 10.8], [6.0, 0.5], [2.4, 2.8], [1.0, -4.2]] {
        line(tip, tip, 0.5, true);
    }
    p
}

/// Stardust drawn into her shape about `c`: `gather` 0-1 how far it has come, `power` how bright.
pub(crate) fn constellation(f: &mut Frame, t: f32, c: V3, gather: f32, power: f32) {
    for (j, (p, size)) in her_points().iter().enumerate() {
        let target = [c[0] + p[0] * 1.15, c[1] + p[1] * 1.15, c[2]];
        let from = [target[0] + (rnd(j, 40) - 0.5) * 44.0, target[1] + (rnd(j, 41) - 0.3) * 34.0, target[2] + (rnd(j, 42) - 0.5) * 24.0];
        let g = ease_out(clamp01(gather * 1.6 - rnd(j, 43) * 0.6));
        let tw = 0.75 + 0.25 * (t * (1.5 + rnd(j, 44) * 2.0) + j as f32).sin();
        spot(f, mix3(from, target, g), size * (1.0 + 0.8 * power) * 2.0, [1.6, 2.0, 3.2, tw * (0.55 + 0.6 * power) * (0.3 + 0.7 * g)]);
    }
}

fn hum(s: &Shot, f: &mut Frame) {
    let (t, k, nth) = (s.t, s.k(), s.line.nth);
    // (The second hums are brighter each time: her stars gather, then shine.)
    let power = [0.0, 0.0, 0.4, 0.7, 1.0][nth.min(4)];
    let gather = if nth == 2 { smooth(k * 1.2) } else { 1.0 };
    draw_world(f, s.kit, "hum/pond", Affine::ID);
    f.water = Some(WATER_TOP);
    f.sky = sky_night();
    f.sky.sun = unit([0.6, 0.4, 0.7]);
    f.sky.ambient = [0.16, 0.2, 0.36];
    night_post(f, 1.0 + 0.25 * power);
    f.post.aperture = 0.08;
    f.post.focus = 12.0;
    f.shadow = ([0.0, 0.0, 2.0], 16.0);
    f.lamps.push(Lamp { at: [0.0, 7.0, 3.0], colour: [0.5, 0.7, 1.4], reach: 30.0 });
    let tilt = if power > 0.0 { smooth((k - 0.1) / 0.9) * (0.28 + 0.3 * power) } else { 0.0 };
    // (The eye sinks as it tilts up, so he stays in the picture instead of falling out of its bottom.)
    let mut eye = mix3([-3.6, 3.5, -8.2], [-1.2, 3.6, -6.4], smooth(k));
    eye[1] -= 3.4 * tilt;
    f.camera = look(eye, mix3([0.0, 1.6, 7.0], [0.0, 14.0, 30.0], tilt), 1.0);
    let me = hero(s.kit, [0.3, 0.0, -1.3], 0.0, Pose { head: [-0.25 * tilt, 0.0, 0.0], ..Pose::STAND });
    put(f, &Player { light: DARK, ..me });
    // (A ripple spreads from where each word falls on the water.)
    let n = s.count().max(1);
    for i in 0..n {
        let x = (i as f32 - (n - 1) as f32 / 2.0) * 3.8;
        let since = s.at(i, n);
        if (0.0..3.6).contains(&since) {
            let r = 0.4 + since * 2.4;
            let fade = (1.0 - since / 3.6) * clamp01(since * 8.0);
            for d in 0..48 {
                let a = d as f32 / 48.0 * TAU;
                spot(f, [x * 0.7 + a.cos() * r, WATER_TOP + 0.03, 7.0 + a.sin() * r * 0.8], 0.16, [0.5, 0.8, 1.4, fade * 0.8]);
            }
        }
        let at = [x, 3.0 + 0.2 * (t * 0.7 + i as f32).sin(), 7.5];
        let (right, up) = face(f, at);
        light_word(f, s.kit, Font::Serif, s.text(i, n), at, right, up, 0.95, [1.9, 1.7, 1.2, 1.0], [0.5, 0.8, 1.6, 0.8], s.sung(i, n), false);
    }
    let flies = 18 + 7 * nth.min(4);
    motes(f, [0.0, 1.7, 3.0], 4.5, flies, t, [1.7, 1.9, 0.5], 10);
    motes(f, [0.0, 1.6, 10.0], 6.0, flies, t, [1.6, 1.8, 0.6], 30);
    rising(f, [0.3, 0.0, -1.3], [2.0, 4.0, 2.0], 24 + 12 * nth.min(4), t, [1.8, 1.3, 0.5], 50);
    if nth == 1 {
        f.post.fade = smooth((k - 0.92) / 0.08);
    }
    if power > 0.0 {
        constellation(f, t, [-7.0, 9.0, 38.0], gather, power);
    }
}

// ----------------------------------------------------------------------------------- years ----

/// A grass block under snow: white on top, the game's snowy grass on its sides.
fn snowy_grass() -> Block {
    let side = "grass_block_snow";
    BlockDef::new("snowy_grass", Model::Cube([side, side, "snow", "dirt", side, side])).add()
}

fn hill_h(x: i32, z: i32) -> i32 {
    (6.5 * (-((x * x + z * z) as f32) / 55.0).exp()).round() as i32
}

/// The hill in summer (0), under snow (1) and in blossom (2).
fn hill(season: usize) -> World {
    let grass = if season == 2 { [0xB4, 0xCC, 0x6C] } else { [0x91, 0xBD, 0x59] };
    let mut w = World::new(Biome { grass, ..Biome::default() });
    let top = if season == 1 { snowy_grass() } else { b("grass_block") };
    let blooms = ["pink_tulip", "allium", "oxeye_daisy", "pink_petals", "cornflower"];
    for x in -26..=26 {
        for z in -26..=26 {
            let (h, c) = (hill_h(x, z), cell(x, z));
            w.fill([x, -3, z], [x, h - 1, z], b("dirt"));
            w.set([x, h, z], top);
            if x.abs() > 1 || z.abs() > 1 {
                let p = rnd(c, 5);
                match season {
                    0 if p < 0.3 => w.set([x, h + 1, z], b(if p < 0.04 { "dandelion" } else { "short_grass" })),
                    1 if p < 0.3 => w.set([x, h + 1, z], b("snow")),
                    2 if p < 0.3 => w.set([x, h + 1, z], b(if p < 0.2 { "short_grass" } else { blooms[(rnd(c, 6) * 5.0) as usize % 5] })),
                    _ => {}
                }
            }
        }
    }
    let (log, leaves) = [(b("oak_log"), b("oak_leaves")), (b("spruce_log"), b("spruce_leaves")), (b("cherry_log"), b("cherry_leaves"))][season];
    for k in 0..16 {
        let (a, r) = (rnd(k, 21) * TAU, 8.0 + rnd(k, 22) * 12.0);
        let (x, z) = ((a.cos() * r) as i32, (a.sin() * r) as i32);
        // (None on the side the eye is on.)
        if z < -3 {
            continue;
        }
        tree(&mut w, [x, hill_h(x, z) + 1, z], 4 + (rnd(k, 23) * 3.0) as i32, log, leaves);
    }
    w
}

fn years(s: &Shot, f: &mut Frame) {
    let (t, k) = (s.t, s.k());
    let n = s.count().max(1);
    // (A day and a half in a few seconds; the seasons are swept over the hill, front to back.)
    let day = if k < 0.68 { 0.03 + 1.45 * k } else { 1.016 + 0.26 * (k - 0.68) };
    f.sky = clock_sky(day);
    f.sky.beams = 0.5;
    let sweep = |from: f32, to: f32| smooth((k - from) / (to - from));
    let (snow, bloom) = (sweep(0.22, 0.4), sweep(0.62, 0.8));
    // (One season takes the hill from the last, block by block: the one going is gone wherever the
    // one coming stands, so no grass shows through the snow, nor snow through the blossom. At the
    // end the wave is past the hill's far corner, 65 blocks off, by more than its edge.)
    let (from, p, glow) = if bloom > 0.0 { (1, bloom, [0.5, 0.2, 0.3]) } else { (0, snow, [0.3, 0.4, 0.6]) };
    let wave = Dissolve { origin: [20.0, 0.0, -20.0], radius: p * 76.0, edge: 9.0, colour: glow, inward: false };
    for (season, shown, dissolve) in [(from, p < 1.0, Dissolve { inward: true, colour: [0.0; 3], ..wave }), (from + 1, p > 0.0, wave)] {
        if shown {
            if let Some(d) = draw_world(f, s.kit, ["years/0", "years/1", "years/2"][season], Affine::ID) {
                d.dissolve = (p > 0.0 && p < 1.0).then_some(dissolve);
            }
        }
    }
    f.post.tint = mix3(mix3([1.06, 1.0, 0.94], [0.88, 0.97, 1.12], snow), [1.12, 1.0, 1.04], bloom);
    f.post.bloom = 0.8;
    f.post.aperture = 0.15;
    f.post.focus = 14.0;
    f.shadow = ([0.0, 6.0, 0.0], 16.0);
    let me = hero(s.kit, [0.0, hill_h(0, 0) as f32 + 1.0 - 0.56, 0.0], PI / 2.0, Pose::sit());
    let light = if day.rem_euclid(1.0) > 0.52 { DARK } else { me.light };
    put(f, &Player { light, ..me });
    let a = mix(2.5, 3.6, smooth(k));
    f.camera = look([12.0 * a.sin(), 8.6 + k, 12.0 * a.cos()], [0.0, 8.5, 0.0], 0.95);
    // (The row of words hangs above him, turned to the eye wherever the eye goes, made smaller
    // where it would stand wider than the picture.)
    let top = [0.0, 12.0, 0.0];
    let (right, up) = face(f, top);
    let widths: Vec<f32> = (0..n).map(|i| word_width(s.kit, Font::Serif, s.text(i, n), 1.15)).collect();
    let xs = row(&widths, 0.5);
    let wide = xs.last().zip(widths.last()).map_or(1.0, |(x, w)| 2.0 * x + w);
    let fit = (0.86 * picture_width(&f.camera, top) / wide).min(1.0);
    for (i, x) in xs.into_iter().enumerate() {
        let at = add(add(top, scale(right, x * fit)), scale(up, 0.5 * ((i % 2) as f32 - 0.5)));
        light_word(f, s.kit, Font::Serif, s.text(i, n), at, right, up, 1.15 * fit, [1.9, 1.5, 0.9, 1.0], [1.0, 0.5, 0.2, 0.9], s.sung(i, n), false);
    }
    // (In from black, and out to it: Vanish begins in the dark, and cut to from the light it blinked.)
    f.post.fade = smooth(1.0 - s.since() / 0.3).max(smooth((s.since() - s.length() + 0.3) / 0.3));
    petals(f, s.kit, [0.0, 9.0, 0.0], [10.0, 6.0, 10.0], (bloom * 40.0) as usize, t);
}

// ---------------------------------------------------------------------------------- vanish ----

/// The ring of flowers on a lawn (alive), or the same place dead.
fn ring(alive: bool) -> World {
    let mut w = World::new(Biome::default());
    let kinds = ["poppy", "pink_tulip", "cornflower", "allium", "oxeye_daisy", "dandelion"];
    for x in -36..=36 {
        for z in -36..=36 {
            let (c, r) = (cell(x, z), (x as f32).hypot(z as f32));
            w.fill([x, -4, z], [x, -2, z], b("dirt"));
            w.set([x, -1, z], b(if alive { "grass_block" } else { "coarse_dirt" }));
            let on_ring = (r - 3.7).abs() < 0.6 || (r - 4.8).abs() < 0.55;
            if on_ring || (r > 5.5 && rnd(c, 7) < 0.12) {
                let flower = if alive { kinds[(rnd(c, 8) * 6.0) as usize % 6] } else { "dead_bush" };
                if alive || rnd(c, 9) < 0.7 {
                    w.set([x, 0, z], b(flower));
                }
            } else if alive && rnd(c, 10) < 0.3 {
                w.set([x, 0, z], b("short_grass"));
            }
        }
    }
    w
}

fn crumbling(kit: &Kit, text: &str, i: usize) -> World {
    let mut w = World::new(Biome::default());
    let mats = [b("mossy_cobblestone"), b("moss_block"), b("coarse_dirt"), b("cobblestone"), b("mossy_stone_bricks")];
    build_word(&mut w, kit, text, Font::Heavy, 6, [0, 0, 0], 2, |x, y, z| mats[(rnd((x * 7 + y * 13 + z * 5) as usize + i * 31, 9) * 5.0) as usize % 5]);
    w
}

fn vanish(s: &Shot, f: &mut Frame) {
    let (t, k) = (s.t, s.k());
    let n = s.count().max(1);
    let wilt = smooth((k - 0.08) / 0.75);
    f.sky = sky_mix(&sky_dusk(), &sky_night(), 0.12 + 0.4 * wilt);
    f.sky.sun = unit([-0.8, 0.16, 0.2]);
    // (The flowers go from the outside in, and the dead ground comes in behind them.)
    let sweep = Dissolve { origin: [0.0, 0.0, 0.0], radius: (1.0 - wilt) * 24.0, edge: 8.0, colour: [0.0; 3], inward: false };
    if wilt < 0.995 {
        if let Some(d) = draw_world(f, s.kit, "vanish/alive", Affine::ID) {
            d.dissolve = Some(sweep);
        }
    }
    if wilt > 0.005 {
        if let Some(d) = draw_world(f, s.kit, "vanish/dead", Affine::scale(1.004)) {
            d.dissolve = Some(Dissolve { inward: true, colour: [0.0; 3], ..sweep });
        }
    }
    f.post.saturation = mix(1.15, 0.35, wilt);
    f.post.tint = mix3([1.1, 0.96, 0.9], [0.82, 0.9, 1.08], wilt);
    f.post.vignette = 0.45 + 0.2 * wilt;
    f.post.aperture = 0.2;
    f.post.focus = 14.0;
    f.shadow = ([0.0, 3.0, 0.0], 14.0);
    f.camera = look(mix3([3.5, 6.5, 13.5], [-2.0, 8.0, 11.0], smooth(k)), [0.0, 4.6 + 2.0 * k, -2.0], 1.05);
    // (Her light goes out with the flowers.)
    let glow = 1.0 - wilt;
    f.lamps.push(Lamp { at: [0.0, 1.2, 0.0], colour: [1.6 * glow, 0.7 * glow, glow], reach: 9.0 });
    motes(f, [0.0, 1.8, 0.0], 4.2, (30.0 * glow) as usize, t, [2.0, 0.8, 1.3], 60);
    for i in 0..n {
        let Some(sung) = s.word(i, n) else { continue };
        let width = word_width(s.kit, Font::Heavy, &sung.text, 6.0);
        // (Two rows of two: the first two words above, the next two below.)
        let at = [if i % 2 == 0 { -width / 2.0 - 1.5 } else { width / 2.0 + 1.5 }, if i < 2 { 8.8 } else { 5.0 }, -6.0];
        let since = s.at(i, n);
        let rest = (s.line.until - sung.from).max(0.5);
        let (start, span) = ((0.45 * rest).min(0.9), (0.55 * rest).min(1.4));
        let crumble = clamp01((since - start) / span);
        let appear = clamp01(since / 0.3);
        let Some(mesh) = s.kit.world(&format!("vanish/{}/{i}", s.line.index)) else { continue };
        if appear <= 0.0 || crumble >= 1.0 {
            continue;
        }
        let origin = [-width / 2.0, 2.0, 0.0];
        let dissolve = if crumble > 0.0 {
            Dissolve { origin, radius: crumble * (width + 10.0), edge: 8.0, colour: [0.4, 0.22, 0.08], inward: true }
        } else {
            Dissolve { origin, radius: appear * (width + 10.0), edge: 3.0, colour: [0.4, 0.4, 0.3], inward: false }
        };
        f.draws.push(Draw { at: Affine::at(at), dissolve: Some(dissolve), ..Draw::new(&mesh) });
        // (Blocks fall from the letters as the crumbling reaches them.)
        let layer = s.kit.layer(["block/mossy_cobblestone", "block/moss_block", "block/coarse_dirt"][i % 3]);
        for j in 0..36 {
            let u = rnd(j + 100 * i, 70);
            let fall = since - start - u * span;
            if (0.0..1.6).contains(&fall) {
                let at = [at[0] + (u - 0.5) * width + (rnd(j, 71) - 0.5) * 1.5, at[1] + 2.0 + rnd(j + 100 * i, 72) * 5.0 - 4.4 * fall * fall, at[2] + rnd(j, 73) * 1.5];
                f.sprites.push(Sprite { at, size: 0.28 + 0.2 * rnd(j, 74), spin: fall * (rnd(j, 75) * 6.0 - 3.0), layer, colour: [1.0, 1.0, 1.0, 1.0 - smooth((fall - 1.0) / 0.6)], add: false });
            }
        }
    }
    f.post.fade = smooth((k - 0.93) / 0.07).max(smooth(1.0 - s.since() / 0.3));
}

// ------------------------------------------------------------------------------------ road ----

fn path_top(x: i32) -> i32 {
    ((x.abs() - 11).max(0) as f32 * 0.4) as i32 - 1
}

fn path() -> World {
    let mut w = World::new(Biome { grass: [0x78, 0x90, 0x48], foliage: [0x50, 0x70, 0x30], ..Biome::default() });
    let (fence, lantern) = (b("oak_fence"), b("lantern"));
    for x in -34..=34 {
        for z in -74..=16 {
            let (c, top) = (cell(x, z), path_top(x));
            w.fill([x, -4, z], [x, top - 1, z], b("dirt"));
            w.set([x, top, z], if x.abs() <= 1 { b("dirt_path") } else if x.abs() == 2 && rnd(c, 2) < 0.5 { b("coarse_dirt") } else { b("grass_block") });
            if x.abs() > 3 && rnd(c, 5) < 0.3 {
                w.set([x, top + 1, z], b(if rnd(c, 6) < 0.1 { "dandelion" } else { "short_grass" }));
            }
        }
    }
    for z in -74..=16 {
        for x in [-3, 3] {
            w.set([x, 0, z], fence);
            if z.rem_euclid(7) == 0 {
                w.set([x, 1, z], lantern);
            }
        }
    }
    for k in 0..70 {
        let x = ((rnd(k, 31) * 2.0 - 1.0) * 28.0) as i32;
        if x.abs() < 6 {
            continue;
        }
        let (log, leaves) = if rnd(k, 33) < 0.6 { (b("spruce_log"), b("spruce_leaves")) } else { (b("oak_log"), b("oak_leaves")) };
        tree(&mut w, [x, path_top(x) + 1, (rnd(k, 32) * 86.0 - 72.0) as i32], 4 + (rnd(k, 34) * 5.0) as i32, log, leaves);
    }
    w
}

fn sign_width(kit: &Kit, text: &str) -> i32 {
    word_width(kit, Font::Serif, text, 0.7).ceil() as i32 + 2
}

/// A board of planks on two posts, wide enough for `text`, centred on x 0.5.
fn sign(kit: &Kit, text: &str) -> World {
    let mut w = World::new(Biome::default());
    let half = sign_width(kit, text) / 2;
    w.fill([-half, 2, 0], [half, 3, 0], b("spruce_planks"));
    for x in [-half, half] {
        w.fill([x, 0, 0], [x, 1, 0], b("oak_fence"));
    }
    w
}

fn road(s: &Shot, f: &mut Frame) {
    let (t, k, since) = (s.t, s.k(), s.since());
    let n = s.count().max(1);
    let walk = |since: f32| 6.0 - 3.4 * since;
    let z = walk(since);
    f.sky = sky_mix(&sky_dusk(), &sky_night(), 0.5 * k);
    f.sky.sun = unit([0.45, 0.14 - 0.1 * k, -0.88]);
    f.sky.beams = 0.5;
    f.sky.fog_density = 0.008;
    f.post.tint = [1.05, 0.98, 0.96];
    f.post.bloom = 0.9;
    f.post.aperture = 0.2;
    f.post.focus = 8.0;
    f.shadow = ([0.0, 0.0, z - 4.0], 22.0);
    draw_world(f, s.kit, "road/path", Affine::ID);
    f.camera = look([1.7, mix(2.5, 2.1, k), z + 6.0], [0.0, 1.9, z - 7.0], 1.0);
    let me = hero(s.kit, [0.3, 0.0, z], PI, Pose::walk(since * 7.0));
    put(f, &Player { light: [255, 120, 170, 0], ..me });
    // (Her glow follows a few steps behind him.)
    let glow = [0.3 + 0.2 * (t * 1.3).sin(), 1.7 + 0.15 * (t * 2.1).sin(), z + 2.3];
    f.lamps.push(Lamp { at: glow, colour: [0.9, 0.8, 0.6], reach: 6.0 });
    spot(f, glow, 0.5, [1.6, 1.4, 0.9, 0.7]);
    for d in 1..9 {
        let d = d as f32;
        spot(f, [glow[0] + 0.08 * d * (t * 2.0 + d).sin(), glow[1] - 0.04 * d, glow[2] + 0.35 * d], 0.2 - 0.015 * d, [1.4, 1.2, 0.8, 0.6 - 0.07 * d]);
    }
    motes(f, glow, 1.4, 14, t, [1.6, 1.4, 0.9], 80);
    motes(f, [0.0, 1.8, z - 6.0], 7.0, 22, t, [1.6, 1.8, 0.6], 90);
    for i in 0..n {
        let Some(sung) = s.word(i, n) else { continue };
        let sz = walk(sung.from - s.line.from) - 13.0;
        let width = sign_width(s.kit, &sung.text) as f32;
        // (Four lanes, so a sign behind another is not hidden by it.)
        let out = 4.4 + width / 2.0 + if i % 4 > 1 { 5.5 } else { 0.0 };
        let sx = if i % 2 == 0 { out } else { -out };
        draw_world(f, s.kit, &format!("road/{}/{i}", s.line.index), Affine::at([sx - 0.5, 0.0, sz]));
        let at = [sx, 3.0, sz + 1.1];
        let (right, up) = face(f, at);
        let lit = s.sung(i, n);
        light_word(f, s.kit, Font::Serif, &sung.text, at, right, up, 0.7, [1.9, 1.6, 1.0, 1.0], [1.0, 0.6, 0.2, 0.8], lit, true);
        if lit > 0.0 {
            f.lamps.push(Lamp { at: [sx, 3.5, sz + 2.5], colour: [1.4 * lit, 0.9 * lit, 0.45 * lit], reach: 7.0 });
        }
    }
    f.post.fade = smooth((k - 0.94) / 0.06).max(smooth(1.0 - since / 0.3));
}

// ------------------------------------------------------------------------------------ fire ----

fn camp() -> World {
    let mut w = World::new(Biome { grass: [0x40, 0x60, 0x30], foliage: [0x28, 0x48, 0x20], ..Biome::default() });
    for x in -24..=24 {
        for z in -24..=24 {
            let (c, r) = (cell(x, z), (x as f32).hypot(z as f32));
            w.fill([x, -4, z], [x, -2, z], b("dirt"));
            w.set([x, -1, z], b(if r < 7.0 + rnd(c, 2) * 2.0 { "coarse_dirt" } else { "grass_block" }));
            if r > 3.0 && rnd(c, 5) < 0.14 {
                w.set([x, 0, z], b("short_grass"));
            }
        }
    }
    w.set([0, 0, 0], b("campfire"));
    for a in 0..9 {
        let a = a as f32 / 9.0 * TAU;
        // (Only the stones behind the fire, so the flames show.)
        if a.sin() < 0.3 {
            w.set([(a.cos() * 2.0).round() as i32, 0, (a.sin() * 2.0).round() as i32], b("cobblestone"));
        }
    }
    w.set([-4, 0, 0], b("oak_log"));
    w.set([4, 0, -2], b("oak_log"));
    for k in 0..40 {
        let (a, r) = (rnd(k, 41) * TAU, 11.0 + rnd(k, 42) * 11.0);
        tree(&mut w, [(a.cos() * r) as i32, 0, (a.sin() * r) as i32], 6 + (rnd(k, 43) * 4.0) as i32, b("spruce_log"), b("spruce_leaves"));
    }
    w
}

fn fire(s: &Shot, f: &mut Frame) {
    let (t, k) = (s.t, s.k());
    let n = s.count().max(1);
    f.sky = sky_night();
    f.sky.sun = unit([-0.3, 0.6, -0.7]);
    night_post(f, 1.2);
    f.post.tint = [1.0, 0.94, 0.98];
    f.post.aperture = 0.2;
    f.post.focus = 8.0;
    f.shadow = ([0.0, 0.0, 0.0], 14.0);
    draw_world(f, s.kit, "fire/camp", Affine::ID);
    // (Slowly in, then a rush into the flames.)
    let rush = smooth((k - 0.9) / 0.1);
    f.camera = look(mix3([mix(2.4, 1.2, k), mix(2.3, 1.6, k), mix(9.5, 6.4, k)], [0.3, 1.2, 1.2], rush), mix3([0.0, 2.4, 0.0], [0.0, 1.8, 0.0], rush), 1.0);
    // (She stands in the flames, orange to the last thread.)
    let her = fairy(s.kit, [0.0, 0.5, 0.0], 0.0, Pose::float(t));
    put(f, &Player { tint: [255, 140, 50, 255], glow: 255, light: [255, 255, 255, 0], ..her });
    let me = hero(s.kit, [-3.5, 0.44, 0.5], PI / 2.0, Pose::sit());
    put(f, &Player { light: [255, 90, 220, 0], ..me });
    let flick = 0.85 + 0.15 * (t * 11.0).sin() * (t * 7.3).cos();
    f.lamps.push(Lamp { at: [0.0, 1.5, 0.0], colour: [2.6 * flick, 1.1 * flick, 0.35 * flick], reach: 16.0 });
    let flame = s.kit.layer("particle/flame");
    for j in 0..16 {
        let (a, up) = (rnd(j, 51) * TAU, (rnd(j, 52) + t * (0.5 + rnd(j, 53) * 0.6)).rem_euclid(1.0));
        let r = (0.6 - up * 0.4) * rnd(j, 54) * 2.0;
        f.sprites.push(Sprite { at: [a.cos() * r, 0.4 + up * 2.8, a.sin() * r], size: 1.1 - 0.5 * up, spin: 0.0, layer: flame, colour: [2.2, 1.2, 0.5, (1.0 - up) * 0.9], add: true });
    }
    rising(f, [0.0, 0.5, 0.0], [1.4, 8.0, 1.4], 70, t, [2.4, 1.0, 0.25], 100);
    for i in 0..n - 1 {
        let u = i as f32 / (n - 1).max(1) as f32 - 0.5;
        let at = [u * 13.0, 4.6 + 0.8 * (1.0 - 4.0 * u * u), -2.5];
        let (right, up) = face(f, at);
        light_word(f, s.kit, Font::Serif, s.text(i, n), at, right, up, 0.85, [2.0, 1.4, 0.8, 1.0], [1.2, 0.5, 0.15, 0.9], s.sung(i, n), false);
    }
    // (The last word burns: its letters in white-hot light, a flame on every cell, lit from the first letter to the last.)
    if let Some(last) = s.line.words.last() {
        let since = s.t - last.from;
        if since > 0.0 {
            let (cap, rows, mid) = (3.4, 7u32, [0.0, 3.0, -6.5]);
            let (right, up) = face(f, mid);
            let lit = smooth(since / 0.6);
            light_word(f, s.kit, Font::Heavy, &last.text, mid, right, up, cap, [2.2, 1.3, 0.45, 1.0], [1.6, 0.6, 0.15, 0.8], lit, false);
            let (cells, width) = s.kit.cells(Font::Heavy, &last.text, rows);
            let pitch = cap / rows as f32;
            let flame = s.kit.layer("particle/flame");
            for (j, [cx, cy]) in cells.iter().enumerate() {
                let u = (*cx as f32 + 0.5) / width.max(1) as f32;
                if rnd(j, 80) > 0.55 || u > lit {
                    continue;
                }
                let flick = 0.7 + 0.3 * (t * (6.0 + rnd(j, 81) * 6.0) + j as f32).sin();
                let base = add(mid, add(scale(right, ((*cx as f32 + 0.5) - width as f32 / 2.0) * pitch), scale(up, (*cy as f32 + 0.5 - rows as f32 / 2.0) * pitch + 0.3)));
                f.sprites.push(Sprite { at: base, size: 0.9 * flick, spin: 0.0, layer: flame, colour: [2.2, 1.1, 0.4, 0.8], add: true });
            }
            f.lamps.push(Lamp { at: [0.0, 3.0, -4.0], colour: [2.2, 1.0, 0.3], reach: 12.0 });
        }
    }
    f.post.flash = [1.0, 0.55, 0.15, 0.95 * rush * rush];
}

// ---------------------------------------------------------------------------------- lighter ----

fn table() -> World {
    let mut w = World::new(Biome { grass: [0x40, 0x60, 0x30], foliage: [0x28, 0x48, 0x20], ..Biome::default() });
    for x in -26..=26 {
        for z in -22..=22 {
            w.fill([x, -4, z], [x, -2, z], b("dirt"));
            w.set([x, -1, z], b("grass_block"));
            if rnd(cell(x, z), 5) < 0.12 {
                w.set([x, 0, z], b("short_grass"));
            }
        }
    }
    for x in -10..=10 {
        for z in 0..=1 {
            w.set([x, 0, z], b("dark_oak_slab"));
        }
    }
    for k in 0..40 {
        let (x, z) = ((rnd(k, 61) * 50.0 - 25.0) as i32, (-rnd(k, 62) * 22.0 - 6.0) as i32);
        tree(&mut w, [x, 0, z], 5 + (rnd(k, 63) * 4.0) as i32, b("spruce_log"), b("spruce_leaves"));
    }
    w
}

/// A cluster of four candles, lit or out.
fn candle(lit: bool) -> World {
    let mut w = World::new(Biome::default());
    let block = if lit { BlockDef::new("white_candles", Model::Candles { tex: "white_candle", count: 4, lit: true }).light(14, 255) } else { BlockDef::new("white_candles_out", Model::Candles { tex: "white_candle", count: 4, lit: false }) };
    w.set([0, 0, 0], block.add());
    w
}

fn lighter(s: &Shot, f: &mut Frame) {
    let (t, k) = (s.t, s.k());
    let n = s.count().max(1);
    f.sky = sky_night();
    f.sky.sun = unit([0.3, 0.55, -0.8]);
    f.sky.ambient = [0.14, 0.18, 0.32];
    night_post(f, 1.2);
    f.post.aperture = 0.2;
    f.post.focus = 9.0;
    f.shadow = ([0.0, 1.0, 0.0], 14.0);
    draw_world(f, s.kit, "lighter/table", Affine::ID);
    let x_of = |i: usize| (i as f32 - (n - 1) as f32 / 2.0) * 3.0;
    let big = 1.8;
    let place = |x: f32| Affine::at([x - 0.5 * big, 0.5, 1.0 - 0.5 * big]).then_inner(&Affine::scale(big));
    // (He walks along the table behind the candles, lighting each as its word is sung.)
    let keys: Vec<(f32, V3)> = (0..n).map(|i| (s.line.words.get(i).map_or(i as f32, |w| w.from) - s.line.from, [x_of(i) + 0.34, 0.0, -0.5])).collect();
    let here = rail(&keys, s.since());
    let speed = (rail(&keys, s.since() + 0.05)[0] - rail(&keys, s.since() - 0.05)[0]).abs() / 0.1;
    let walk = Pose::mix(&Pose::STAND, &Pose::walk(t * 6.0), clamp01(speed / 1.5));
    let me = hero(s.kit, here, 0.0, Pose { arm_r: Pose::reach(1.0).arm_r, head: [0.15, 0.0, 0.0], ..walk });
    put(f, &Player { light: DARK, ..me });
    let hand = add(here, [-0.32, 1.45, 0.8]);
    // (The core's `item` leaves the overlay layer at 0, so he is drawn through the actors' own.)
    let layer = s.kit.layer("item/flint_and_steel");
    let steel = Vertex { overlay: NONE, tint: [255; 4], light: [255, 255, 0, 0], ..Vertex::default() };
    actors::item(layer, &s.kit.alpha(layer), &Affine::at(hand).then_inner(&Affine::turn(2, 0.5).then_inner(&Affine::scale(0.8))), steel, &mut f.live[1]);
    let pull = smooth(k / 0.4);
    let flame = s.kit.layer("particle/flame");
    for i in 0..n {
        let x = x_of(i);
        let since = s.at(i, n);
        let on = since >= 0.0;
        if let Some(mesh) = s.kit.world(if on { "lighter/lit" } else { "lighter/out" }) {
            f.draws.push(Draw { at: place(x), ..Draw::new(&mesh) });
        }
        let top = [x, 0.5 + 0.5 * big, 1.0];
        if on {
            let flick = 0.9 + 0.1 * (t * 13.0 + i as f32 * 2.0).sin();
            let g = ease_out(clamp01(since / 0.4));
            f.sprites.push(Sprite { at: top, size: 0.55 * g * flick, spin: 0.0, layer: flame, colour: [2.4, 1.3, 0.5, 1.0], add: true });
            spot(f, [x, 0.6 + 0.5 * big, 1.0], g, [1.2, 0.6, 0.2, 0.35 * g]);
            f.lamps.push(Lamp { at: [x, 1.8, 1.6], colour: [2.2 * g * flick, 1.15 * g * flick, 0.45 * g * flick], reach: 8.0 });
            burst(f, top, since, 16, 2.4, 0.9, [2.2, 1.5, 0.6], SPOT, 120 + i as u32);
        }
        // (Lower while the eye is in close, so the first word stands in the picture.)
        let at = [x, 2.7 - 0.6 * (1.0 - pull) + 0.3 * smooth(since / 1.5), 1.0];
        let (right, up) = face(f, at);
        light_word(f, s.kit, Font::Serif, s.text(i, n), at, right, up, 0.85, [2.0, 1.5, 0.9, 1.0], [1.2, 0.6, 0.2, 0.9], s.sung(i, n), false);
    }
    // (A spark first, in close; then the camera draws back to the whole row, further for a longer row, and climbs.)
    let climb = smooth((k - 0.78) / 0.22);
    let eye = mix3(mix3([x_of(0) - 1.0, 1.7, 3.6], [0.0, 2.6, 9.5 + 2.6 * (n as f32 - 5.0).max(0.0)], pull), [0.0, 6.0, 11.0 + 2.6 * (n as f32 - 5.0).max(0.0)], climb);
    let aim = mix3(mix3([x_of(0) + 0.3, 1.5, 0.5], [0.0, 1.3, 0.5], pull), [0.0, 16.0, -14.0], climb);
    f.camera = look(eye, aim, 1.0);
    rising(f, [0.0, 1.5, 1.0], [8.0, 10.0, 1.0], 50, t, [2.0, 1.3, 0.5], 140);
    f.post.flash = [1.0, 0.55, 0.15, 0.6 * (1.0 - smooth(s.since() / 0.4))];
}
