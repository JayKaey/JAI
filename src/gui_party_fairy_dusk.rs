//! Fairy's film: the second verse: years, her light gone, the road, the fire, the embers.

use super::*;

const AUTUMN: Block = made([226, 118, 34], 0.24, Pattern::Leaves);
const SNOWY: Block = made([238, 244, 252], 0.1, Pattern::Leaves);
const GRASS_DRY: Block = Block { top: [178, 152, 66], side: [134, 96, 64], low: [134, 96, 64], rim: Some([178, 152, 66]), grain: 0.2, pattern: Pattern::Fine, lit: false };
const SNOW: Block = Block { top: [226, 236, 252], side: [134, 96, 64], low: [134, 96, 64], rim: Some([226, 236, 252]), grain: 0.08, pattern: Pattern::Fine, lit: false };
const ROOF: Block = made([152, 60, 48], 0.2, Pattern::Planks);
const ROOF_SNOW: Block = made([232, 238, 248], 0.08, Pattern::Cut);
const OLD_STONE: Block = made([108, 102, 94], 0.24, Pattern::Stone);
const DOOR: Block = made([92, 60, 36], 0.2, Pattern::Planks);
/// The earth the road's words are cut from: two tones of sunlit clay.
const WARM_EARTH: (Block, Block) = (made([226, 138, 76], 0.16, Pattern::Cut), made([250, 204, 138], 0.12, Pattern::Cut));
const PANE: Block = one([140, 178, 210], 0.05);
const MOTE: Block = light([255, 226, 244]);
const COALS: Block = light([214, 64, 26]);
const FLAME_RED: Block = light([255, 96, 30]);
const FLAME_ORANGE: Block = light([255, 150, 50]);
const FLAME_YELLOW: Block = light([255, 218, 104]);
/// The cave the chorus begins in, as its rim shows it: mossy floor, dark rock, vines with glow berries.
const LUSH: Block = made([88, 150, 62], 0.24, Pattern::Fine);
const LUSH_DARK: Block = made([60, 112, 52], 0.26, Pattern::Leaves);
const FLOOR_STONE: Block = made([84, 88, 86], 0.2, Pattern::Stone);
const DEEPSLATE: Block = made([56, 58, 70], 0.2, Pattern::Stone);
const SLATE: Block = made([78, 76, 86], 0.2, Pattern::Stone);
const MOSS_ROCK: Block = Block { rim: Some([76, 126, 56]), ..made([58, 64, 58], 0.2, Pattern::Stone) };
const DRIP: Block = made([214, 208, 196], 0.14, Pattern::Stone);
const VINES: Block = made([48, 104, 50], 0.3, Pattern::Leaves);
/// How wide the cave's round shaft is (blocks from its middle to its wall): the next act's.
const SHAFT: f32 = 28.0;
const FALLS: Block = light([150, 190, 226]);
/// The air inside that cave: dark green, the light of berries and lanterns the only warmth.
const CAVE: Air = Air { sky: [[10, 16, 16], [34, 46, 34]], haze: [24, 36, 30], fades: [80.0, 240.0], light: [1.0, 1.0, 0.9], stars: false, moon: false };
/// The leaves, the ground and the roofs of the four seasons: spring, summer, autumn, winter.
const LEAVES: [Block; 4] = [BLOSSOM, LEAF, AUTUMN, SNOWY];
const GROUNDS: [Block; 4] = [GRASS, GRASS, GRASS_DRY, SNOW];
const ROOFS: [Block; 4] = [ROOF, ROOF, ROOF, ROOF_SNOW];
/// What falls in each season: petals, nothing, leaves, snow.
/// The way to the sun at the road's dusk (not as a unit: low over the horizon ahead, a little to the left).
const SETTING: V3 = [-0.25, 0.12, 1.0];
const FALLING: [u8; 3] = [250, 190, 216];

/// `a` to `b` by `x`, colour by colour.
fn blend(a: [u8; 3], b: [u8; 3], x: f32) -> [u8; 3] {
    std::array::from_fn(|k| mix(f32::from(a[k]), f32::from(b[k]), x) as u8)
}

/// A block lit by a fire or a glow: its colours brighter by `k` (0-1) times `tint` per colour.
fn warmed(b: Block, k: f32, tint: [f32; 3]) -> Block {
    let up = |c: [u8; 3]| -> [u8; 3] { std::array::from_fn(|i| (f32::from(c[i]) * (1.0 + tint[i] * k)).min(255.0) as u8) };
    Block { top: up(b.top), side: up(b.side), low: up(b.low), rim: b.rim.map(up), ..b }
}

/// The air of a day at the sun's height `h` (1 noon, 0 the horizon, -1 midnight): blue by day,
/// gold and rose at its rim, dark blue by night.
fn clock(h: f32) -> Air {
    let day = smooth((h + 0.15) / 0.4);
    let warm = smooth(1.0 - (h / 0.28).abs());
    let top = blend(blend([5, 9, 26], [92, 146, 232], day), [128, 84, 140], warm * 0.6);
    let low = blend(blend([22, 30, 56], [255, 226, 200], day), [255, 146, 84], warm);
    let tint = [1.0, 0.78, 0.62];
    let light: [f32; 3] = std::array::from_fn(|k| mix([0.40, 0.50, 0.72][k], [1.0, 0.97, 0.92][k], day) * mix(1.0, tint[k], warm));
    Air { sky: [top, low], haze: low, fades: [60.0, 380.0], light, stars: false, moon: false }
}

/// The sun and the moon on their round (`turn` of it: 0 the sun rising, 0.25 at noon, 0.5 setting)
/// and the stars of a night as strong as `stars` (0-1), all far off in the sky.
fn heavens(w: &mut World, eye: V3, turn: f32, stars: f32) {
    let a = turn * TAU;
    let at = |s: f32| add(eye, times(unit([-a.cos() * s, a.sin() * s * 0.3, 1.0]), 430.0));
    for (s, size, colour, glow) in [(1.0, 38.0, [255, 232, 160], [255, 190, 110]), (-1.0, 26.0, [226, 232, 250], [150, 170, 230])] {
        if a.sin() * s > 0.02 {
            let up = (a.sin() * s * 12.0).min(1.0);
            w.speck(at(s), size, colour, up, true);
            w.glows.push((at(s), size * 3.5, glow, 0.35 * up));
        }
    }
    for k in 0..50 {
        let (turn, up) = (rnd(k, 321) * TAU, 0.05 + 0.2 * rnd(k, 322));
        let dir = [turn.cos(), up, turn.sin().abs() + 0.4];
        w.speck(add(eye, times(unit(dir), 440.0)), 1.6, [235, 238, 255], stars * (0.35 + 0.65 * rnd(k, 323)), true);
    }
}

/// A house of blocks at `[x, z]`, `wide` by `deep` by `high`, its front toward -z: log corners,
/// planks, a door and windows (lit by night), a stair roof of `roof` and a chimney.
fn house(w: &mut World, [x, z]: [i32; 2], [wide, deep, high]: [i32; 3], walls: Block, roof: Block, night: f32) {
    let window = if night > 0.5 { LANTERN } else { PANE };
    for (dx, dz, dy) in (0..wide).flat_map(|dx| (0..deep).flat_map(move |dz| (0..high).map(move |dy| (dx, dz, dy)))) {
        let edge_x = dx == 0 || dx == wide - 1;
        if !(edge_x || dz == 0 || dz == deep - 1) {
            continue;
        }
        let block = match (dx, dz, dy) {
            _ if edge_x && (dz == 0 || dz == deep - 1) => BARK,
            (_, 0, 0 | 1) if dx == wide / 2 => DOOR,
            (_, 0, 1) if dx % 3 == 1 => window,
            (_, d, 1) if d == deep - 1 && dx % 3 == 1 => window,
            (_, _, 1) if edge_x && dz % 3 == 1 => window,
            _ => walls,
        };
        w.put([x + dx, dy, z + dz], block);
    }
    for i in 0..=deep / 2 {
        if deep - 2 * i < 1 {
            break;
        }
        for (dx, dz) in (-1..=wide).flat_map(|dx| (i..deep - i).map(move |dz| (dx, dz))) {
            w.put([x + dx, high + i, z + dz], roof);
        }
    }
    for dy in 0..deep / 2 + 3 {
        w.put([x + wide - 2, high + dy, z + deep - 2], OLD_STONE);
    }
    if night > 0.5 {
        w.glows.push(([x as f32 + wide as f32 / 2.0, 1.6, z as f32 - 1.0], 8.0, [255, 190, 100], 0.5 * night));
    }
}

/// The village as the season `season` (0 up to 4) has it, at the time of day that `night` (0-1)
/// says: houses about a well and a tower, a path, trees in the leaf of the season (each turning at
/// its own moment), flowers and what falls from the sky.
fn village(w: &mut World, eye: V3, t: f32, season: f32, night: f32) {
    let s = (season as usize).min(3);
    let houses: [([i32; 2], [i32; 3]); 12] = [
        ([-34, 28], [8, 6, 4]),
        ([-50, 40], [7, 6, 3]),
        ([40, 24], [6, 6, 3]),
        ([-42, 68], [8, 7, 5]),
        ([36, 74], [7, 6, 4]),
        ([-18, 24], [6, 6, 3]),
        ([12, 26], [7, 6, 4]),
        ([28, 32], [8, 7, 5]),
        ([-28, 52], [7, 6, 4]),
        ([-2, 58], [9, 7, 5]),
        ([22, 62], [7, 6, 4]),
        ([-12, 74], [8, 6, 4]),
    ];
    for (k, (at, size)) in houses.into_iter().enumerate() {
        house(w, at, size, if k % 2 == 0 { PLANK } else { BIRCH }, ROOFS[s], night);
    }
    // (A stone tower with a pointed roof, and a well in the square.)
    for (dx, dz, dy) in (0..4).flat_map(|dx| (0..4).flat_map(move |dz| (0..12).map(move |dy| (dx, dz, dy)))) {
        if dx == 0 || dx == 3 || dz == 0 || dz == 3 {
            w.put([8 + dx, dy, 44 + dz], if dy % 5 == 4 { MOSSY } else { OLD_STONE });
        }
    }
    for (size, dy) in [(4, 12), (2, 13), (1, 14)] {
        let low = (4 - size) / 2;
        for (dx, dz) in (0..size).flat_map(|dx| (0..size).map(move |dz| (dx, dz))) {
            w.put([8 + low + dx, dy, 44 + low + dz], ROOFS[s]);
        }
    }
    // (Crops in rows, haystacks and a fence along the path.)
    let crop = [made([120, 190, 70], 0.2, Pattern::Leaves), made([70, 150, 52], 0.24, Pattern::Leaves), made([214, 176, 64], 0.2, Pattern::Leaves), SNOW][s];
    for (px, pz) in [(-46.0, 52.0), (40.0, 48.0), (16.0, 40.0), (-20.0, 40.0)] {
        for row in 0..6 {
            w.boxed([px + 1.6 * row as f32, 0.0, pz], [0.9, [0.3, 0.9, 0.9, 0.15][s], 8.0], crop, false);
        }
    }
    for (k, (hx, hz)) in [(-26.0, 20.0), (22.0, 20.0), (-8.0, 22.0), (14.0, 70.0), (-22.0, 66.0)].into_iter().enumerate() {
        w.boxed([hx, 0.0, hz], [1.8, 1.3, 1.8], made([212, 184, 84], 0.18, Pattern::Planks), false);
        if k % 2 == 0 {
            w.boxed([hx + 2.0, 0.0, hz + 0.3], [1.5, 1.0, 1.5], made([212, 184, 84], 0.18, Pattern::Planks), false);
        }
    }
    for k in 0..10 {
        let z = 8.0 + 3.5 * k as f32;
        for side in [-2.6, 2.6] {
            let x = 3.0 * (z * 0.07).sin() + side;
            w.boxed([x, 0.0, z], [0.25, 1.0, 0.25], BARK, false);
            w.boxed([x, 0.6, z], [0.12, 0.15, 3.5], BARK, false);
        }
    }
    w.boxed([-1.5, 0.0, 40.5], [3.0, 1.2, 3.0], OLD_STONE, false);
    w.boxed([-1.0, 1.0, 41.0], [2.0, 0.15, 2.0], WATER, false);
    for dx in [-1.5, 1.2] {
        w.boxed([dx, 1.2, 40.5], [0.3, 2.0, 0.3], BARK, false);
    }
    w.boxed([-1.9, 3.2, 40.1], [3.8, 0.5, 3.8], ROOFS[s], false);
    // (Lanterns along the path, lit by night.)
    for k in 0..5 {
        let at = [4.0, 0.0, 14.0 + 14.0 * k as f32];
        w.boxed(at, [0.3, 2.6, 0.3], BARK, false);
        w.boxed(add(at, [-0.1, 2.6, -0.1]), [0.5, 0.5, 0.5], LANTERN, false);
        w.glows.push((add(at, [0.1, 2.8, 0.1]), 11.0, [255, 196, 110], 0.5 * night));
    }
    w.floor([-100.0, 100.0], [-24.0, 160.0], 0.0, eye, &|x, z| {
        let (xf, zf) = (x as f32 + 0.5, z as f32 + 0.5);
        let on_path = (xf - 3.0 * (zf * 0.07).sin()).abs() < 1.8 || (xf * xf + (zf - 42.0) * (zf - 42.0)).sqrt() < 6.5;
        Some(if on_path { PATH } else { GROUNDS[s] })
    });
    // (Trees of the season's leaf: the near ones in blocks of the grid, the far ones in boxes, each
    // turning into the next season a little before or after the rest.)
    for (x, z, n) in scatter([-100.0, 100.0], [-10.0, 160.0], 21.0, 200) {
        let inside = x.abs() < 46.0 && (14.0..84.0).contains(&z);
        if inside || rnd(n, 331) < 0.25 {
            continue;
        }
        let leaf = LEAVES[((season - 0.5 * rnd(n, 332)).max(0.0) as usize).min(3)];
        if far([x, 0.0, z], eye) < 70.0 {
            w.tree([x as i32, 0, z as i32], 4 + (rnd(n, 333) * 3.0) as i32, BARK, leaf, n);
        } else {
            let high = 7.0 + 4.0 * rnd(n, 333);
            w.boxed([x, 0.0, z], [1.0, high, 1.0], BARK, false);
            w.boxed([x - 3.0, high, z - 3.0], [7.0, 3.5, 7.0], leaf, false);
            w.boxed([x - 2.0, high + 3.5, z - 2.0], [5.0, 1.5, 5.0], leaf, false);
        }
    }
    // (Hills far off, in the ground's own colour.)
    for k in 0..16 {
        let x = -190.0 + 26.0 * k as f32;
        w.boxed([x, 0.0, 215.0 + 14.0 * rnd(k, 334)], [26.0, 8.0 + 14.0 * rnd(k, 335), 40.0], GROUNDS[s], false);
    }
    if s < 2 {
        flowers(w, [0.0, 0.0, 30.0], eye, [&FLOWER, &TULIP, &TUFT]);
    }
    match s {
        0 => petals(w, [0.0, 12.0, 36.0], t, FALLING),
        1 => butterflies(w, eye, t, &|_, _| Some(0.0)),
        // (Autumn leaves tumble down on the wind; the winter's snow falls slow and straight.)
        2 => falling(w, eye, t, 1.7, 1.6, 0.4, &[[228, 132, 40], [196, 84, 28], [236, 178, 60]]),
        _ => falling(w, eye, t, 0.9, 0.35, 0.3, &[[255, 255, 255], [226, 236, 252]]),
    }
    // (Smoke from each chimney.)
    for (k, ([x, z], [wide, deep, high])) in houses.into_iter().enumerate() {
        for j in 0..5 {
            let age = (t * 0.7 + 0.2 * j as f32 + rnd(k, 336)).fract();
            let top = [(x + wide - 2) as f32 + 0.5, (high + deep / 2 + 3) as f32 + 6.0 * age, (z + deep - 2) as f32 + 0.5];
            w.speck(add(top, [age * 2.0, 0.0, 0.0]), 0.5 + age, [214, 214, 220], 0.5 * (1.0 - age), false);
        }
    }
}

/// Leaves or flakes falling through the air about `eye`, each in a cell of the world's grid (so
/// that they stay where they are while the eye moves through them): `speed` blocks a second down,
/// `sway` blocks to either side, `size` blocks wide, one of `colours` each, fading at the edge of
/// the area.
fn falling(w: &mut World, eye: V3, t: f32, speed: f32, sway: f32, size: f32, colours: &[[u8; 3]]) {
    const FALL: f32 = 22.0;
    for (x, z, n) in scatter([eye[0] - 42.0, eye[0] + 42.0], [eye[2] - 12.0, eye[2] + 60.0], 4.4, 440) {
        let s = t * speed + FALL * rnd(n, 441);
        let fall = s % FALL;
        let at = [x + sway * (s * 0.7 + n as f32).sin() + 0.4 * fall * sway, FALL - fall, z + sway * (s * 0.5 + 2.0 * n as f32).cos()];
        let edge = 1.0 - smooth((far([at[0], 0.0, at[2]], [eye[0], 0.0, eye[2]]) - 34.0) / 12.0);
        w.speck(at, size * (0.7 + 0.6 * rnd(n, 442)), colours[n % colours.len()], 0.95 * edge * smooth((FALL - fall) / 2.0).min(1.0) * smooth(fall / 1.5), true);
    }
}

/// Years going by over the village: the sun and the moon racing over it, the light turning
/// from day to dusk to night and day again, the trees through blossom, green, orange and snow; the
/// word, sung last, stands before it in old stone.
pub(super) fn years(cx: &mut Cx, now: &Now) {
    let t0 = now.words.first().map_or(now.t, |w| w.from);
    let p = ((now.t - t0) / (now.end() - t0).max(1.0)).clamp(0.0, 1.0);
    let turn = 0.06 + p * 2.3;
    let h = (turn * TAU).sin();
    let night = 1.0 - smooth((h + 0.15) / 0.4);
    let eye = Eye::new(cx, lerp([-36.0, 20.0, -10.0], [-12.0, 9.0, -2.0], smooth(p)), lerp([0.0, 7.0, 40.0], [0.0, 5.0, 40.0], p), 0.0);
    let mut w = World::default();
    village(&mut w, eye.at, now.t, p * 3.999, night);
    // (The light comes from the sun by day and the moon by night, from where each stands.)
    let s = if h >= 0.0 { 1.0 } else { -1.0 };
    w.sun = Some([-(turn * TAU).cos() * s, (h * s * 0.3).max(0.1), 1.0]);
    w.clouds = 0.3 + 0.3 * p;
    heavens(&mut w, eye.at, turn, night);
    let from = now.word(5, 6).map_or(1e4, |word| word.from);
    build_words(&mut w, &[Said { cut: cut(now.text(5, 6)), from, foot: [0.0, 0.0, 14.0], block: OLD_STONE }], now.t, false);
    draw(cx, &w, &eye, &clock(h), &STILL_WORLD);
}

/// A tree of boxes with a full, uneven crown: a trunk with a bough, a broad low tier of leaves, a
/// narrower tier over it, lobes about both and a cap; `n` gives each its own height and shape.
fn crown_tree(w: &mut World, x: f32, z: f32, n: usize, leaf: Block, near: bool) {
    let high = 5.0 + 4.0 * rnd(n, 401);
    let r = 3.0 + 2.0 * rnd(n, 402);
    w.boxed([x - 0.6, 0.0, z - 0.6], [1.2, high + 1.0, 1.2], BARK, false);
    w.boxed([x - r * 0.9, high * 0.7, z - 0.3], [r * 0.9, 0.5, 0.6], BARK, false);
    w.boxed([x - r, high - 1.0, z - r], [2.0 * r, 2.6, 2.0 * r], leaf, false);
    w.boxed([x - 0.65 * r, high + 1.6, z - 0.65 * r], [1.3 * r, 2.0, 1.3 * r], leaf, false);
    if near {
        for m in 0..5usize {
            let s = r * (0.8 + 0.5 * rnd(n + m, 403));
            let (ox, oz) = ((rnd(n + m, 404) - 0.5) * r * 1.5, (rnd(n + m, 405) - 0.5) * r * 1.5);
            w.boxed([x + ox - s / 2.0, high - 0.6 + 1.6 * rnd(n + m, 406), z + oz - s / 2.0], [s, 2.0 + rnd(n + m, 407), s], leaf, false);
        }
        w.boxed([x - 0.35 * r, high + 3.5, z - 0.35 * r], [0.7 * r, 1.2, 0.7 * r], leaf, false);
    }
}

/// Rolling hills in two rows far off, the near row lower and greener, the far one higher and
/// bluer in the haze, a line of small crowns along the top of each.
fn rolling(w: &mut World, eye: V3, z0: f32, ground: Block, leaf: Block) {
    for (row, (dz, top)) in [(0.0, 6.0), (70.0, 16.0)].into_iter().enumerate() {
        for k in 0..22 {
            let x = eye[0] - 210.0 + 19.0 * k as f32;
            let h = top * (0.55 + 0.25 * (x * 0.021 + row as f32 * 2.0).sin() + 0.2 * (x * 0.057).cos() + 0.15 * rnd(k + 40 * row, 411));
            w.boxed([x, 0.0, z0 + dz], [19.0, h, 60.0], ground, false);
            w.boxed([x + 1.0, h, z0 + dz + 10.0], [17.0, 1.0, 40.0], ground, false);
            if rnd(k + 40 * row, 412) < 0.8 {
                crown_tree(w, x + 7.0, z0 + dz + 6.0, k + 99 * row, leaf, false);
                w.boxed([x + 5.5, h, z0 + dz + 4.0], [3.0, 0.1, 3.0], ground, false);
            }
        }
    }
}

/// Tall grass, tufts and flowers standing in the ground about `eye` (within `reach` blocks of it
/// and `ahead` blocks in front of it) where `keep` (x, z) allows.
fn undergrowth(w: &mut World, eye: V3, reach: f32, ahead: f32, keep: &dyn Fn(f32, f32) -> bool) {
    for (x, z, n) in scatter([eye[0] - reach, eye[0] + reach], [eye[2] - 6.0, eye[2] + ahead], 2.7, 421) {
        if !keep(x, z) || rnd(n, 422) < 0.15 || far([x, 0.0, z], eye) < 5.0 {
            continue;
        }
        match n % 7 {
            0 | 1 | 2 => w.sprite([x, 0.0, z], 0.32 + 0.1 * rnd(n, 423), &TUFT, &BLOOMS),
            3 => w.sprite([x, 0.0, z], 0.3, &FERN, &BLOOMS),
            4 | 5 => w.sprite([x, 0.0, z], 0.24, &FLOWER, &BLOOMS),
            _ => w.sprite([x, 0.0, z], 0.24, &TULIP, &BLOOMS),
        }
    }
}

/// A meadow of blossom and grass about the origin, a river winding across it, many trees of
/// several kinds near and far, flowers and tall grass, hills rolling beyond.
fn meadow(w: &mut World, eye: V3) {
    let river = |x: f32| 50.0 + 4.0 * (x * 0.05).sin();
    w.floor([-80.0, 80.0], [-14.0, 120.0], 0.0, eye, &|x, z| {
        let r = (z as f32 + 0.5 - river(x as f32 + 0.5)).abs();
        Some(if r < 2.5 {
            WATER
        } else if r < 3.6 {
            SAND
        } else if hash(x, z) % 23 == 0 {
            BLOSSOM
        } else if ((x as f32 * 0.19).sin() + (z as f32 * 0.23).cos()) > 0.9 {
            GRASS_DRY
        } else {
            GRASS
        })
    });
    for (x, z, n) in scatter([-85.0, 85.0], [6.0, 112.0], 9.0, 250) {
        if rnd(n, 341) < 0.2 || far([x, 0.0, z], eye) < 24.0 || (z - river(x)).abs() < 6.0 || (x.abs() < 14.0 && z < 40.0) {
            continue;
        }
        let leaf = [BLOSSOM, LEAF, LILAC, BLOSSOM, AUTUMN][n % 5];
        if n % 6 == 1 {
            pine_boxes(w, x, z, 9.0 + 5.0 * rnd(n, 343), 0.02);
        } else {
            crown_tree(w, x, z, n, leaf, far([x, 0.0, z], eye) < 70.0);
        }
    }
    undergrowth(w, eye, 40.0, 40.0, &|x, z| (z - river(x)).abs() > 4.0 && !(z < 7.0 && (x + 2.5).abs() < 3.5));
    rolling(w, eye, 118.0, GRASS, LEAF);
}

/// Her going: she hovers in the dusk before him, her light fading, and comes apart into drifting
/// pixels of her pink, gold and white; the word, sung last, stands in the sky in glowing blocks and
/// comes away block by block.
pub(super) fn gone(cx: &mut Cx, now: &Now) {
    let (t, t0) = (now.t, now.words.first().map_or(now.t, |w| w.from));
    let span = (now.end() - t0).max(1.0);
    let u = ((t - t0) / span).clamp(0.0, 1.0);
    let d = smooth((u - 0.2) / 0.6);
    let air = Air {
        sky: [blend([84, 92, 120], [48, 54, 76], d), blend([164, 170, 188], [104, 112, 134], d)],
        haze: blend([158, 164, 182], [100, 108, 130], d),
        fades: [30.0, 200.0],
        light: [mix(0.78, 0.44, d), mix(0.84, 0.5, d), mix(0.94, 0.64, d)],
        stars: false,
        moon: false,
    };
    let big = 3.0;
    let (her, boy) = ([1.0, 5.6 + 0.3 * (t * 1.6).sin(), 15.0], [-2.4, 0.0, 5.5]);
    let eye = Eye::new(cx, lerp([-5.5, 3.8, -4.5], [-4.0, 4.0, -2.5], smooth(u)), [-1.5, 3.2, 14.0], 0.0);
    let mut w = World::default();
    meadow(&mut w, eye.at);
    // (An overcast evening: a high, hidden sun, thick clouds and cool light, a few petals left drifting.)
    w.sun = Some([0.2, 0.55, 0.8]);
    w.clouds = 0.7;
    petals(&mut w, [0.0, 4.0, 12.0], t, [214, 204, 222]);
    sparks(&mut w, her, t, 30, 8.0);
    let mut pose = Pose::reach(t);
    pose.arms[0] = [mix(1.45, 0.1, d), 0.0];
    pose.head = [0.0, 0.35 * (1.0 - d)];
    figure(&mut w, Who::Boy, boy, [yaw_to(sub(her, boy)), 0.0, 0.0], 1.5, &pose, 1.0);
    w.blobs.push((add(boy, [0.0, 0.02, 0.0]), 1.4));
    let (first, sprites) = (w.cubes.len(), w.sprites.len());
    winged(&mut w, her, yaw_to(sub(boy, her)), t, big);
    for cube in &mut w.cubes[first..] {
        cube.alpha = 1.0 - d;
    }
    // (Her wings go first, in a burst of sparkles; the rest of her comes away in pixels.)
    if d >= 0.5 {
        w.sprites.truncate(sprites);
    }
    w.glows.push((add(her, [0.0, 1.6 * big, 0.0]), 26.0, [255, 196, 236], 0.3 * (1.0 - d)));
    w.glows.push((add(her, [0.0, 1.6 * big, 0.0]), 56.0, [255, 160, 210], 0.12 * (1.0 - d)));
    let pixels = [[255, 162, 206], [252, 214, 104], [255, 240, 248], [250, 214, 188]];
    for k in 0..170 {
        let wing = k >= 110;
        let age = t - t0 - span * if wing { 0.5 + 0.05 * rnd(k, 342) } else { 0.22 + 0.6 * rnd(k, 341) };
        if age <= 0.0 {
            continue;
        }
        let home = if wing {
            [(rnd(k, 343) - 0.5) * 2.0 * (1.0 + 6.0 * rnd(k, 344)) * PX * big, (16.0 + 14.0 * rnd(k, 345)) * PX * big, 0.4]
        } else {
            [(rnd(k, 343) - 0.5) * 0.9 * big, 1.8 * big * rnd(k, 345), (rnd(k, 346) - 0.5) * 0.5 * big]
        };
        let drift = [0.5 * (age * 1.3 + k as f32).sin() + 0.4 * age * (rnd(k, 347) - 0.5), 0.9 * age + 0.35 * age * age, 0.4 * (age * 1.1 + k as f32).cos()];
        w.speck(add(add(her, home), drift), 0.25 + 0.25 * rnd(k, 348), pixels[k % 4], (1.0 - age / 2.4).max(0.0), k % 3 == 0);
    }
    // (The word, in the sky: its blocks arrive from the left, then each comes away at its own time.)
    let since = now.since(3, 4);
    if since >= 0.0 {
        let c = cut(now.text(3, 4));
        let lay = |[x, y]: [i32; 2]| {
            let r = rnd((x + 60) as usize * 9 + y as usize, 349);
            let gone = smooth((since - 0.3 - 0.45 * r) / 0.5);
            let arrive = smooth((since - 0.1 * (x as f32 / c.wide + 0.5)) / 0.08);
            ([(r - 0.5) * 3.0 * gone, 4.0 * gone * gone + gone, 2.0 * gone * r], arrive * (1.0 - gone))
        };
        // (As big as fits: about two thirds of the width the eye sees there.)
        let size = 1.7f32.min(1.3 * 0.97 * (34.0 - eye.at[2]) / c.wide);
        let mid = eye.at[0] + (-1.5 - eye.at[0]) / (12.0 - eye.at[2]) * (34.0 - eye.at[2]);
        w.cells(&c.cells, [mid, 9.5, 34.0], [[size, 0.0, 0.0], [0.0, size, 0.0], [0.0, 0.0, size]], 1.0, &|_| MOTE, &lay);
        w.glows.push(([mid, 9.5 + 3.0 * size, 33.0], c.wide * size * 0.6, [255, 190, 230], 0.12 * (1.0 - smooth((since - 0.5) / 0.8))));
    }
    draw(cx, &w, &eye, &air, &STILL_WORLD);
}

/// How far the road lies across the world at `z`: it winds.
fn bend(z: f32) -> f32 {
    9.0 * (z * 0.022).sin() + 4.0 * (z * 0.057 + 1.0).sin()
}

/// The long dirt road under a dusk sky about `zb`, as `eye` sees it: patchy grass either side
/// with tall grass and flowers, a fence, lanterns, many kinds of tree near and far, hills rolling
/// beyond.
fn road_land(w: &mut World, eye: V3, zb: f32) {
    w.floor([-80.0, 80.0], [zb - 70.0, zb + 190.0], 0.0, eye, &|x, z| {
        let r = (x as f32 + 0.5 - bend(z as f32 + 0.5)).abs();
        Some(if r < 2.6 {
            PATH
        } else if r < 3.4 {
            DIRT
        } else if hash(x, z) % 19 == 0 || ((x as f32 * 0.17).sin() + (z as f32 * 0.21).cos()) > 1.0 {
            GRASS_DRY
        } else {
            GRASS
        })
    });
    for (x, z, n) in scatter([-90.0, 90.0], [zb - 70.0, zb + 170.0], 13.0, 210) {
        if (x - bend(z)).abs() < 8.0 || rnd(n, 351) < 0.15 || ((-6.0..44.0).contains(&z) && (-40.0..-5.0).contains(&(x - bend(z)))) {
            continue;
        }
        let near = far([x, 0.0, z], eye) < 75.0;
        match n % 5 {
            0 if near => w.pine([x as i32, 0, z as i32], 6 + (rnd(n, 352) * 4.0) as i32, BARK, PINE),
            1 if near => w.tree([x as i32, 0, z as i32], 4 + (rnd(n, 352) * 3.0) as i32, BARK, AUTUMN, n),
            _ => crown_tree(w, x, z, n, [LEAF, AUTUMN, LEAF, BLOSSOM, LEAF][n % 5], near),
        }
    }
    undergrowth(w, eye, 34.0, 45.0, &|x, z| (x - bend(z)).abs() > 3.6);
    let first = ((zb - 50.0) / 5.0).floor() * 5.0;
    for k in 0..24 {
        let z = first + 5.0 * k as f32;
        let x = bend(z) - 4.6;
        w.boxed([x, 0.0, z], [0.3, 1.3, 0.3], BARK, false);
        w.boxed([x - 0.05, 0.8, z], [0.2, 0.2, 5.0], BARK, false);
    }
    for k in 0..8 {
        let z = ((zb - 40.0) / 20.0).floor() * 20.0 + 20.0 * k as f32;
        let at = [bend(z) + if (z / 20.0).round() as i32 % 2 == 0 { 4.4 } else { -4.8 }, 0.0, z];
        w.boxed(at, [0.3, 2.8, 0.3], BARK, false);
        w.boxed(add(at, [-0.1, 2.8, -0.1]), [0.5, 0.5, 0.5], LANTERN, false);
        w.glows.push((add(at, [0.1, 3.0, 0.1]), 10.0, [255, 190, 100], 0.5));
    }
    rolling(w, [bend(zb), 0.0, zb], zb + 150.0, GRASS, LEAF);
    rolling(w, [bend(zb), 0.0, zb], zb - 330.0, GRASS, LEAF);
}

/// The sun low over the horizon in the direction `dir` (as seen from `eye`), with its light about it.
fn low_sun(w: &mut World, eye: V3, dir: V3) {
    let at = add(eye, times(unit(dir), 430.0));
    w.speck(at, 44.0, [255, 220, 150], 1.0, true);
    w.glows.push((at, 190.0, [255, 160, 84], 0.45));
    w.glows.push((at, 60.0, [255, 230, 170], 0.3));
}

/// Him walking alone down a long dirt road at dusk, the road lost in haze: first from high behind,
/// then low from the side as he crosses, then close from ahead as he comes; the two words stand
/// one over the other by the road, in chunky blocks of its own earth on a bank, facing the eye,
/// and autumn leaves blow across.
pub(super) fn road(cx: &mut Cx, now: &Now) {
    let t0 = now.words.first().map_or(now.t, |w| w.from);
    let (t, (shot, secs)) = (now.t, now.shot(&[0, 2, 6], 9));
    let zb = 8.0 + 2.8 * (t - t0);
    let boy = [bend(zb), 0.0, zb];
    let way = unit([bend(zb + 1.0) - bend(zb), 0.0, 1.0]);
    let air = Air { sky: [[52, 42, 108], [255, 152, 96]], haze: [244, 156, 108], fades: [40.0, 250.0], light: [1.0, 0.7, 0.58], stars: false, moon: false };
    let (from, ahead) = match shot {
        0 => (add(boy, [-3.0 + secs, 10.0 - 0.6 * secs, -18.0]), add(boy, [0.0, 3.0, 40.0])),
        1 => ([boy[0] + 8.5 - 0.3 * secs, 3.2, zb + 3.5], [boy[0] - 10.0, 4.0, zb + 3.5]),
        _ => (add(boy, [bend(zb + 9.0) - bend(zb) + 0.8, 1.3 + 0.1 * secs, 9.0 - 0.3 * secs]), add(boy, [0.0, 2.0, -8.0])),
    };
    let eye = Eye::new(cx, from, ahead, 0.0);
    let mut w = World::default();
    road_land(&mut w, eye.at, zb);
    let level = unit([ahead[0] - from[0], 0.0, ahead[2] - from[2]]);
    w.sun = Some(SETTING);
    w.clouds = 0.35;
    if shot < 2 {
        low_sun(&mut w, eye.at, SETTING);
    }
    figure(&mut w, Who::Boy, boy, [yaw_to(way), 0.0, 0.0], 1.0, &Pose::walk(t, 3.0, 0.6), 1.0);
    w.blobs.push((add(boy, [0.0, 0.02, 0.0]), 1.2));
    // (The words: a bank of earth stands by the road, the first word on it, the second above; both
    // face the eye, sized to the width it sees there, so that each is whole.)
    let (dist, side) = [(24.0, 0.42), (17.0, 0.0), (13.0, 0.4)][shot];
    let across = [level[2], 0.0, -level[0]];
    let cuts = [(2usize, now.text(2, 9), cut(now.text(2, 9))), (3, now.text(3, 9), cut(now.text(3, 9)))];
    let pitch = ((ahead[1] - from[1]) / (ahead[0] - from[0]).hypot(ahead[2] - from[2]).max(1.0)).atan();
    let (half, wide) = (0.97 * dist, cuts.iter().map(|(_, _, c)| c.wide).fold(1.0, f32::max));
    let size = 1.0f32.min(1.3 * half * (1.0 - side) / wide).min((from[1] + dist * (pitch + 0.34).tan() - 1.0) / 16.5);
    let mid = add(from, add(times(level, dist), times(across, side * half)));
    let bank = (wide * size + 3.0).max(6.0);
    w.boxed([mid[0] - bank / 2.0 * across[0].abs() - bank / 2.0 * level[0].abs(), 0.0, mid[2] - bank / 2.0 * across[2].abs() - bank / 2.0 * level[2].abs()], [bank * across[0].abs() + 2.4 * level[0].abs(), 1.0, bank * across[2].abs() + 1.6 * level[2].abs()], DIRT, false);
    for (k, text, c) in &cuts {
        let since = now.since(*k, 9);
        if since < 0.0 {
            continue;
        }
        let lay = |[x, _]: [i32; 2]| {
            let drop = since - 0.16 * (x as f32 / c.wide + 0.5);
            ([0.0, 5.0 * (1.0 - spring(drop, 0.3, 0.7)), 0.0], smooth(drop / 0.06))
        };
        let tails = if text.contains(['g', 'j', 'p', 'q', 'y']) { 2.0 } else { 0.0 };
        let foot = add(mid, [0.0, 1.0 + (tails + if *k == 3 { 8.5 } else { 0.0 }) * size, 0.0]);
        w.cells(&c.cells, foot, [times(across, size), [0.0, size, 0.0], times(level, size)], 1.0, &|[x, y]| if (x + y) % 5 == 0 { WARM_EARTH.0 } else { WARM_EARTH.1 }, &lay);
    }
    // (Leaves blowing across the road on the wind: each in a cell of the world, crossing it and fading.)
    for (x, z, n) in scatter([eye.at[0] - 34.0, eye.at[0] + 34.0], [eye.at[2] - 6.0, eye.at[2] + 46.0], 5.0, 436) {
        let life = 6.0 + 3.0 * rnd(n, 437);
        let age = (t / life + rnd(n, 438)).fract();
        let s = age * life;
        let at = [x - 9.0 + 3.0 * s + 0.5 * (s * 2.0 + n as f32).sin(), 0.5 + 4.0 * rnd(n, 439) + 0.8 * (s * 3.0 + n as f32).cos(), z + 0.6 * (s * 1.3).sin()];
        let edge = 1.0 - smooth((far([at[0], 0.0, at[2]], [eye.at[0], 0.0, eye.at[2]]) - 30.0) / 12.0);
        w.speck(at, 0.16 + 0.1 * rnd(n, 435), [[226, 118, 34], [196, 84, 28], [236, 178, 60]][n % 3], 0.95 * edge * (age * PI).sin(), false);
    }
    // (Her light, far ahead on the road: it keeps its distance, motes dropping behind it.)
    let her = |ts: f32| {
        let z = 8.0 + 2.8 * (ts - t0) + 34.0;
        [bend(z), 1.3 + 0.2 * (ts * 1.1).sin(), z]
    };
    let at = her(t);
    w.speck(at, 0.45, [255, 230, 246], 1.0, true);
    w.glows.push((at, 7.0, [255, 196, 238], 0.5));
    w.glows.push((at, 40.0, [255, 170, 220], 0.1));
    trail(&mut w, &her, t, [255, 214, 240], 0.2);
    draw(cx, &w, &eye, &air, &STILL_WORLD);
    rays(cx, t, holo::a(Color32::from_rgb(255, 190, 120), 0.5));
}

/// A pine of boxes: a trunk and five tiers of needles, each wider than the one above, lit on the
/// side of the fire by `warm` (0-1).
fn pine_boxes(w: &mut World, x: f32, z: f32, high: f32, warm: f32) {
    let needles = warmed(PINE, warm, [2.6, 1.0, 0.2]);
    w.boxed([x - 0.5, 0.0, z - 0.5], [1.0, high, 1.0], warmed(BARK, warm, [2.6, 1.0, 0.2]), false);
    for (k, size) in [8.0, 6.6, 5.2, 3.8, 2.4].into_iter().enumerate().filter(|(k, _)| warm > 0.01 || k % 2 == 0) {
        let size = size * high / 12.0;
        w.boxed([x - size / 2.0, high * 0.22 + k as f32 * high * 0.17, z - size / 2.0], [size, high * 0.19, size], needles, false);
    }
}

/// The night about a camp: the ground warmed by the fire at its middle (tinted by `tint`, reaching
/// `reach` blocks), pines of all heights from near it to far off in the dark, lit by the fire on
/// their near sides, and fireflies.
fn camp_land(w: &mut World, eye: V3, t: f32, tint: [f32; 3], reach: f32) {
    w.floor([-70.0, 70.0], [-40.0, 90.0], 0.0, eye, &|x, z| {
        let d = ((x as f32 + 0.5).powi(2) + (z as f32 + 0.5).powi(2)).sqrt();
        Some(warmed(if hash(x, z) % 13 == 0 { MOSSY } else { GRASS }, (1.0 - d / reach).clamp(0.0, 1.0).powi(2), tint))
    });
    for (x, z, n) in scatter([-60.0, 60.0], [-30.0, 80.0], 8.0, 230) {
        let d = (x * x + z * z).sqrt();
        if d >= 9.0 && rnd(n, 361) >= 0.3 && !(x.abs() < 13.0 && z < 3.0) {
            pine_boxes(w, x, z, 8.0 + 9.0 * rnd(n, 362), (1.0 - d / 26.0).clamp(0.0, 1.0).powi(2));
        }
    }
    for k in 0..26 {
        let s = t * (0.2 + 0.2 * rnd(k, 363)) + 9.0 * rnd(k, 364);
        let at = [(rnd(k, 365) - 0.5) * 30.0 + 2.0 * s.sin(), 0.8 + 3.0 * rnd(k, 366) + 0.5 * (s * 1.7).sin(), (rnd(k, 367) - 0.4) * 24.0 + 2.0 * s.cos()];
        let on = (0.5 + 0.5 * (t * (1.0 + rnd(k, 368)) + k as f32 * 2.0).sin()).powi(2);
        if far(at, eye) > 5.0 {
            w.speck(at, 0.16, [200, 255, 110], on, true);
        }
        w.glows.push((at, 1.6, [190, 255, 100], 0.12 * on));
    }
}

/// The campfire at `[0, 0, 0]`: four logs crossed in a star over coals, layered flames of three
/// blocks of light that flicker each on its own, now and then a tongue flying off the top (`size`
/// 1 a fire, 0.4 its last flames), a few low stones, sparks climbing from it, its light about it.
fn campfire(w: &mut World, t: f32, size: f32) {
    for k in 0..9 {
        if k % 3 == 2 {
            continue;
        }
        let a = k as f32 / 9.0 * TAU;
        w.boxed([a.cos() * 2.1 - 0.3, 0.0, a.sin() * 2.1 - 0.3], [0.6, 0.3 + 0.15 * rnd(k, 371), 0.6], warmed(if k % 2 == 0 { MOSSY } else { STONE }, 1.0, [2.2, 1.2, 0.4]), false);
    }
    w.boxed([-1.0, 0.0, -1.0], [2.0, 0.2, 2.0], COALS, false);
    let log = warmed(BARK, 0.6, [2.0, 0.8, 0.2]);
    w.boxed([-1.5, 0.2, -0.25], [3.0, 0.5, 0.5], log, false);
    w.boxed([-0.25, 0.2, -1.5], [0.5, 0.5, 3.0], log, false);
    for i in -2..=2_i32 {
        let o = 0.5 * i as f32;
        w.boxed([o - 0.25, 0.25 + 0.04 * i.abs() as f32, o - 0.25], [0.5, 0.5, 0.5], log, false);
        w.boxed([o - 0.25, 0.25 + 0.04 * i.abs() as f32, -o - 0.25], [0.5, 0.5, 0.5], log, false);
    }
    w.boxed([-0.8, 0.7, -0.2], [1.6, 0.4, 0.4], log, false);
    w.boxed([-0.2, 0.7, -0.8], [0.4, 0.4, 1.6], log, false);
    for (i, j) in (-2..=2_i32).flat_map(|i| (-2..=2_i32).map(move |j| (i, j))) {
        let d = ((i * i + j * j) as f32).sqrt();
        if d > 2.3 {
            continue;
        }
        let flicker = 0.7 + 0.3 * (t * 11.0 + 5.0 * i as f32 + 7.0 * j as f32).sin() * (t * 4.3 + 3.0 * i as f32).cos();
        let high = size * (2.9 - 0.95 * d) * flicker;
        let (x, z) = (i as f32 * 0.42 - 0.23, j as f32 * 0.42 - 0.23);
        let (base, wob) = (0.45, 0.04 * (t * 13.0 + i as f32 * 3.0 + j as f32).sin());
        w.boxed([x, base, z], [0.46, high * 0.4, 0.46], FLAME_RED, false);
        w.boxed([x + 0.04 + wob, base + high * 0.4, z + 0.04], [0.3, high * 0.35, 0.3], FLAME_ORANGE, false);
        if d < 1.9 {
            w.boxed([x + 0.09 - wob, base + high * 0.75, z + 0.09], [0.2, high * 0.3, 0.2], FLAME_YELLOW, false);
        }
    }
    for k in 0..5 {
        let age = (t * (0.9 + 0.5 * rnd(k, 378)) + rnd(k, 379)).fract();
        let at = [(rnd(k, 380) - 0.5) * 0.8, 2.2 * size + age * 1.4 * size, (rnd(k, 381) - 0.5) * 0.8];
        w.boxed(at, [0.2 * (1.0 - age), 0.3 * (1.0 - age), 0.2 * (1.0 - age)], FLAME_YELLOW, false);
    }
    let flare = 0.8 + 0.12 * (t * 7.3).sin() + 0.08 * (t * 17.0 + 1.0).sin() + 0.05 * (t * 3.1).sin();
    w.glows.push(([0.0, 1.6, 0.0], 11.0 * size.max(0.5), [255, 160, 70], 0.3 * flare));
    w.glows.push(([0.0, 1.8, 0.0], 24.0 * size.max(0.5), [255, 110, 40], 0.04 * flare));
    for k in 0..48 {
        let age = (t * (0.5 + 0.9 * rnd(k, 372)) + rnd(k, 373)).fract();
        let at = [(rnd(k, 374) - 0.5) * 1.2 + 0.5 * age * (t * 2.0 + k as f32).sin(), 1.2 + age * (4.0 + 5.0 * rnd(k, 375)) * size.max(0.6), (rnd(k, 376) - 0.5) * 1.2 + 0.5 * age * (t * 1.7 + k as f32).cos()];
        w.speck(at, 0.1 + 0.12 * rnd(k, 377), [255, (190.0 - 100.0 * age) as u8, 60], (1.0 - age).powf(1.3), true);
    }
    // (Smoke climbing on the wind, thin and grey, lit red from below near the flames.)
    for k in 0..18 {
        let age = (t * 0.16 + rnd(k, 382)).fract();
        let at = [0.4 * (age * 5.0 + k as f32).sin() + 2.6 * age * age, 2.4 * size + 9.0 * age, 0.3 * (age * 4.0 + k as f32).cos() + 1.2 * age];
        w.speck(at, 0.5 + 1.2 * age, [150, 112, 100], 0.2 * (1.0 - age) * smooth(age / 0.1), true);
    }
}

/// He sits on a log by the fire, turned three quarters to the eye, the fire warming him; `reach`
/// (0-1) holds his hand out toward the flames, the log and he drawn nearer as he does.
fn seated(w: &mut World, t: f32, reach: f32) {
    let x = -3.4 + 0.9 * reach;
    w.boxed([x, 0.0, -1.5], [1.0, 0.7, 3.0], warmed(BARK, 0.5, [2.0, 0.8, 0.2]), false);
    let boy = [x + 0.5, 0.1, -0.2];
    let mut pose = Pose::sit(t);
    pose.arms[0] = [mix(0.5, 1.35, reach), 0.0];
    figure(w, Who::Boy, boy, [yaw_to([1.0, 0.0, -0.75 * (1.0 - reach)]), 0.0, 0.0], 1.8, &pose, 1.5);
    w.glows.push(([x + 1.2, 1.6, -0.4], 4.0, [255, 150, 70], 0.2));
}

/// A night camp: he sits by a fire among the pines, sparks rising; the word, sung last, rises
/// above the fire in blocks of flame.
pub(super) fn fire(cx: &mut Cx, now: &Now) {
    let (t, (shot, secs)) = (now.t, now.shot(&[0, 5], 7));
    let air = Air { sky: [[3, 6, 16], [16, 22, 44]], haze: [14, 20, 36], fades: [24.0, 130.0], light: [0.36, 0.42, 0.6], stars: true, moon: false };
    let (eye, ahead) = if shot == 0 {
        let a = 0.1 + 0.06 * (t - now.words.first().map_or(t, |w| w.from));
        ([-1.4 + 6.6 * a.sin(), 1.9, -0.2 - 6.6 * a.cos()], [-1.5, 1.3, 0.2])
    } else {
        ([0.8, 2.0, -11.0 + 1.2 * secs], [0.0, 4.2, 4.0])
    };
    let eye = Eye::new(cx, eye, ahead, 0.0);
    let mut w = World::default();
    camp_land(&mut w, eye.at, t, [2.0, 0.9, 0.2], 7.0);
    campfire(&mut w, t, 1.0);
    seated(&mut w, t, 0.0);
    // (The word: its blocks light up in the fire's colours, red at their feet and yellow at their
    // tops, rising out of the fire as it is sung.)
    let since = now.since(6, 7);
    if since >= 0.0 {
        let c = cut(now.text(6, 7));
        let rise = 1.0 - spring(since, 0.5, 0.6);
        let lay = |[x, y]: [i32; 2]| ([0.0, -3.0 * rise + 0.12 * (t * 9.0 + x as f32 * 1.7 + y as f32).sin(), 0.0], smooth(since / 0.1));
        let block = |[_, y]: [i32; 2]| if y < 2 { FLAME_RED } else if y < 5 { FLAME_ORANGE } else { FLAME_YELLOW };
        w.cells(&c.cells, [0.0, 3.6, 6.0], UNIT, 1.0, &block, &lay);
        w.glows.push(([0.0, 7.0, 5.0], c.wide * 0.8, [255, 140, 50], 0.18 * smooth(since / 0.3)));
    }
    draw(cx, &w, &eye, &air, &STILL_WORLD);
}

/// The embers rising into the stars from the dying fire, the camera tilting up after them; at its
/// end, night over a hilltop where a round shaft glows green: the cave the chorus begins in.
pub(super) fn embers(cx: &mut Cx, now: &Now) {
    let (t, (shot, secs)) = (now.t, now.shot(&[0, 4], 6));
    let t0 = now.words.first().map_or(t, |w| w.from);
    let air = Air { sky: [[2, 5, 15], [14, 22, 40]], haze: [12, 20, 34], fades: [30.0, 170.0], light: [0.38, 0.46, 0.64], stars: true, moon: false };
    let mut w = World::default();
    if shot == 0 {
        let u = ((t - t0) / now.words.get(3).map_or(3.0, |x| x.to - t0).max(1.0)).clamp(0.0, 1.0);
        let pitch = mix(0.05, 1.25, smooth(u));
        let at = [0.6, 1.0, -5.5];
        let eye = Eye::new(cx, at, add(at, times([0.0, pitch.sin(), pitch.cos()], 10.0)), 0.0);
        camp_land(&mut w, eye.at, t, [2.0, 0.9, 0.2], 8.0);
        campfire(&mut w, t, 0.4);
        // (His hand held out to the dying flames; far off in the dark the hill falls away into ridges.)
        seated(&mut w, t, 1.0);
        for k in 0..14 {
            let x = -150.0 + 24.0 * k as f32;
            w.boxed([x, -6.0, 120.0 + 20.0 * rnd(k, 387)], [26.0, 12.0 + 8.0 * rnd(k, 388), 30.0], DEEPSLATE, false);
        }
        for k in 0..130 {
            let high = 14.0 + 50.0 * rnd(k, 381);
            let age = (t * (0.07 + 0.1 * rnd(k, 382)) + rnd(k, 383)).fract();
            let sway = age * 6.0 * (t * 0.8 + k as f32).sin();
            let at = [(rnd(k, 384) - 0.5) * 1.5 + sway, 1.0 + age * high, (rnd(k, 385) - 0.5) * 1.5 + 0.7 * sway];
            w.speck(at, 0.1 + 0.1 * rnd(k, 386), [255, (200.0 - 120.0 * age) as u8, (80.0 - 40.0 * age) as u8], (1.0 - age).powf(0.6), k % 2 == 0);
        }
        draw(cx, &w, &eye, &air, &STILL_WORLD);
        return;
    }
    // (The embers rise into the roof of a cave; the eye tips down over the lush rim of its shaft,
    // ending where the next act begins.)
    let u = smooth((secs / (now.end() - now.word(4, 6).map_or(t, |x| x.from) + 0.4).max(1.0)).clamp(0.0, 1.0));
    let eye = Eye::new(cx, lerp([0.0, 2.5, -50.0], [0.0, 9.0, -(SHAFT + 13.0)], u), lerp([0.0, 36.0, -22.0], [0.0, -4.5, -(SHAFT + 1.2) + 40.0], u), 0.0);
    cave_rim(&mut w, eye.at, t);
    let stand = [0.0, 0.0, -(SHAFT + 1.2)];
    figure(&mut w, Who::Boy, stand, [PI, 0.0, 0.0], 1.5, &Pose { head: [0.0, -0.5], ..Pose::walk(t, 3.0, 0.0) }, 1.0);
    w.blobs.push((stand, 1.4));
    for k in 0..40 {
        let age = (t * (0.1 + 0.12 * rnd(k, 395)) + rnd(k, 396)).fract();
        w.speck([(rnd(k, 397) - 0.5) * 16.0 + 2.0 * (t + k as f32).sin(), 1.0 + age * 40.0, -20.0 + (rnd(k, 398) - 0.5) * 16.0], 0.2, [255, 190, 90], (1.0 - age).powf(0.7), true);
    }
    sparks(&mut w, [0.0, 6.0, 4.0], t, 26, 30.0);
    draw(cx, &w, &eye, &CAVE, &STILL_WORLD);
    rays(cx, t, holo::a(Color32::from_rgb(230, 220, 160), 0.5));
    vignette(cx, 0.7);
}

/// The rim of the cave's shaft as the next act first shows it: a floor of moss with a round hole in
/// it, ferns and flowers on the moss, the shaft's wall of dark rock going down with vines and
/// glow berries, the far wall of the cave about it and its roof with hanging vines and drips.
fn cave_rim(w: &mut World, eye: V3, t: f32) {
    w.floor([-68.0, 68.0], [-48.0, 68.0], 0.0, eye, &|x, z| {
        let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
        (fx * fx + fz * fz > SHAFT * SHAFT).then(|| match hash(x, z) % 9 {
            0 => MOSSY,
            1 => FLOOR_STONE,
            2 | 3 => LUSH_DARK,
            _ => LUSH,
        })
    });
    undergrowth(w, eye, 40.0, 60.0, &|x, z| x * x + z * z > (SHAFT + 1.5) * (SHAFT + 1.5));
    let ring = |r: f32, a: f32| [r * a.cos(), r * a.sin()];
    for (j, k) in (0..4).flat_map(|j| (0..46).map(move |k| (j, k))) {
        let n = hash(j, k);
        let a = (k as f32 + 0.5) * TAU / 46.0;
        let block = [SLATE, SLATE, MOSS_ROCK, MOSS_ROCK, DEEPSLATE][n % 5];
        let [x, z] = ring(SHAFT + 2.6 + 3.2 * rnd(n, 11), a);
        w.boxed([x - 2.5, -6.0 * (j + 1) as f32, z - 2.5], [5.0, 6.0, 5.0], block, false);
        for m in 0..2usize {
            let q = n ^ (m * 977);
            if rnd(q, 21) < 0.45 {
                let (len, top, [vx, vz]) = (3.0 + 7.0 * rnd(q, 22), -6.0 * j as f32, ring(SHAFT + 0.9, a));
                if m == 0 {
                    w.boxed([vx - 0.35, top - len, vz - 0.35], [0.7, len, 0.7], VINES, false);
                    w.speck([vx * 0.97, top - len + 0.4, vz * 0.97], 0.26, [255, 176, 70], 0.95, true);
                } else {
                    w.boxed([vx - 0.4, top - len * 0.6, vz - 0.4], [0.8, len * 0.6, 0.8], DRIP, false);
                }
            }
        }
    }
    for a in [0.7f32, 2.1, 4.0, 5.2] {
        let [x, z] = ring(SHAFT + 0.5, a);
        w.boxed([x - 0.6, -24.0, z - 0.6], [1.2, 24.0, 1.2], FALLS, false);
    }
    for (j, k) in (0..5).flat_map(|j| (0..32).map(move |k| (j, k))) {
        let n = hash(j, k + 400);
        let [x, z] = ring(66.0 + 6.0 * rnd(n, 12), (k as f32 + 0.5) * TAU / 32.0);
        w.boxed([x - 6.0, j as f32 * 9.0, z - 6.0], [12.0, 9.0, 12.0], if n % 6 == 0 { MOSS_ROCK } else { DEEPSLATE }, false);
    }
    w.boxed([-80.0, 45.0, -80.0], [160.0, 8.0, 160.0], DEEPSLATE, true);
    for (x, z, n) in scatter([-64.0, 64.0], [-30.0, 62.0], 9.0, 67) {
        let len = 5.0 + 14.0 * rnd(n, 26);
        if n % 3 == 0 {
            w.boxed([x - 1.0, 45.0 - len, z - 1.0], [2.0, len, 2.0], DRIP, false);
        } else {
            w.boxed([x - 0.4, 45.0 - len, z - 0.4], [0.8, len, 0.8], VINES, false);
            w.speck([x, 45.0 - len + 0.6, z - 0.5], 0.36, [255, 176, 70], 0.95, true);
        }
    }
    w.glows.push(([0.0, -4.0, 0.0], 30.0, [120, 255, 190], 0.18 + 0.03 * (t * 1.3).sin()));
}
