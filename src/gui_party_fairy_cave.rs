//! Fairy's film: at the rim of the shaft, and down it (the video's first shots).

use super::*;

/// How wide the round shaft is (blocks from its middle to its wall), and where its floor lies.
const R: f32 = 28.0;
const FLOOR: f32 = -114.0;

const DEEPSLATE: Block = made([64, 68, 80], 0.2, Pattern::Stone);
const SLATE: Block = made([78, 76, 86], 0.2, Pattern::Stone);
const COPPER_ROCK: Block = made([104, 78, 66], 0.22, Pattern::Stone);
const MOSS_ROCK: Block = Block { rim: Some([76, 126, 56]), ..made([58, 64, 58], 0.2, Pattern::Stone) };
const DRIP: Block = made([214, 208, 196], 0.14, Pattern::Stone);
const VINES: Block = made([48, 104, 50], 0.3, Pattern::Leaves);
const FALLS: Block = light([150, 190, 226]);
const POST: Block = made([128, 92, 56], 0.16, Pattern::Log);
const RAIL: Block = made([206, 160, 96], 0.14, Pattern::Planks);
const BERRY: Block = light([255, 172, 70]);
const CRYSTAL: Block = Block { top: [190, 140, 250], side: [150, 96, 220], ..made([150, 96, 220], 0.18, Pattern::Cut) };
const CALCITE: Block = Block { top: [250, 248, 242], ..made([240, 238, 232], 0.06, Pattern::Fine) };
const MOSS_WALL: Block = Block { rim: Some([92, 158, 64]), top: [88, 150, 60], ..made([46, 66, 50], 0.2, Pattern::Stone) };
const MOSS_LEDGE: Block = Block { rim: Some([104, 172, 70]), top: [100, 168, 68], ..made([52, 76, 52], 0.22, Pattern::Stone) };
const AZALEA: Block = made([48, 100, 46], 0.3, Pattern::Leaves);
const GLOW_AMETHYST: Block = light([208, 158, 255]);
const WHITE_AMETHYST: Block = light([238, 216, 255]);
const MOSS_WORD: Block = Block { top: [188, 238, 104], ..made([124, 200, 64], 0.2, Pattern::Cut) };
const OAK_WORD: Block = made([208, 162, 98], 0.12, Pattern::Planks);
const MOSS_STONE: Block = Block { rim: Some([126, 196, 74]), top: [126, 196, 74], ..made([206, 208, 202], 0.12, Pattern::Cut) };
const LUSH: Block = made([88, 150, 62], 0.24, Pattern::Fine);
const FLOOR_STONE: Block = made([84, 88, 86], 0.2, Pattern::Stone);
const PETAL_PINK: Block = one([250, 168, 204], 0.12);
const PETAL_WHITE: Block = one([248, 242, 242], 0.1);
/// The words of the fall, one below the other, as the video made them.
const FALL_WORDS: [Block; 5] = [CALCITE, GLOW_AMETHYST, MOSS_WORD, OAK_WORD, MOSS_STONE];

/// A lush cave: dark teal and green, the light of berries and lanterns the only warmth.
const CAVE: Air = Air { sky: [[10, 18, 20], [34, 56, 52]], haze: [34, 62, 58], fades: [22.0, 100.0], light: [1.0, 1.0, 0.9], stars: false, moon: false };

/// The morning above the clouds: a low warm sun, a deep blue sky going to gold at the horizon.
const GOLD: Air = Air { sky: [[96, 140, 214], [255, 190, 120]], haze: [255, 204, 150], fades: [60.0, 340.0], light: [1.0, 0.86, 0.66], stars: false, moon: false };
/// The way to that sun.
const SUN_LOW: V3 = [0.6, 0.5, -0.55];
/// Where the shaft begins under the clouds.
const MOUTH: f32 = -34.0;
const CLOUD: Block = Block { top: [255, 252, 244], side: [255, 226, 200], low: [238, 188, 188], rim: None, grain: 0.05, pattern: Pattern::Fine, lit: true };

const FERNS: [(u8, [u8; 4]); 2] = [(b'l', [104, 184, 64, 255]), (b's', [60, 126, 46, 255])];

/// A point of a ring `r` from the shaft's middle, at `angle` and height `y`.
fn ring(r: f32, angle: f32, y: f32) -> V3 {
    [r * angle.cos(), y, r * angle.sin()]
}

/// An azalea bush: a mound of dark leaves with pink flowers on it, `s` blocks wide, standing at `at`.
fn azalea(w: &mut World, at: V3, s: f32, n: usize) {
    w.boxed([at[0] - s, at[1], at[2] - s], [2.0 * s, 0.8 * s, 2.0 * s], AZALEA, false);
    w.boxed([at[0] - 0.6 * s, at[1] + 0.8 * s, at[2] - 0.6 * s], [1.2 * s, 0.5 * s, 1.2 * s], AZALEA, false);
    for q in 0..5usize {
        let o = [(rnd(n + q, 91) - 0.5) * 1.6 * s, 0.9 * s + 0.4 * s * rnd(n + q, 92), (rnd(n + q, 93) - 0.5) * 1.6 * s];
        w.boxed(add([at[0] - 0.2 * s, at[1], at[2] - 0.2 * s], o), [0.4 * s; 3], PINK, false);
    }
}

/// A curtain of hanging vines `count` wide from `top` along `across`, with glow berries on the ends.
fn curtain(w: &mut World, top: V3, across: V3, count: usize, n: usize) {
    for q in 0..count {
        let len = 3.0 + 10.0 * rnd(n + q, 22);
        let p = add(top, times(across, q as f32 * 0.9 + rnd(n + q, 23)));
        w.boxed([p[0] - 0.25, p[1] - len, p[2] - 0.25], [0.5, len, 0.5], VINES, false);
        if rnd(n + q, 24) < 0.7 {
            w.speck([p[0], p[1] - len + 0.5, p[2] - 0.3], 0.26, [255, 176, 70], 0.95, true);
            w.speck([p[0], p[1] - len * 0.55, p[2] - 0.3], 0.22, [255, 160, 60], 0.9, true);
        }
    }
}

/// A cluster of pointed dripstone hanging from `top`.
fn dripstone(w: &mut World, top: V3, n: usize) {
    for q in 0..3usize {
        let len = 2.0 + 3.0 * rnd(n + q, 25);
        let [x, y, z] = add(top, [(q as f32 - 1.0) * 1.1, 0.0, rnd(n + q, 26) - 0.5]);
        w.boxed([x - 0.5, y - len, z - 0.5], [1.0, len, 1.0], DRIP, false);
        w.boxed([x - 0.3, y - len - 1.3, z - 0.3], [0.6, 1.3, 0.6], DRIP, false);
        w.boxed([x - 0.15, y - len - 2.0, z - 0.15], [0.3, 0.7, 0.3], DRIP, false);
    }
}

/// The wall of the shaft about the heights `fy` +- `reach`: soft columns of dark rock mostly under
/// moss, ledges carpeted in moss with azalea bushes, ferns, curtains of vines with glow berries and
/// a few clusters of dripstone under them; thin waterfalls and clusters of amethyst. `rough` adds
/// chunks on the face of the rock (for a near look).
fn wall(w: &mut World, fy: f32, reach: f32) {
    const N: usize = 40;
    const BAND: f32 = 8.0;
    // (Only below the clouds: above them is the sky, not the shaft.)
    // (And above the floor: the floor is drawn first, so a wall under it would show through.)
    let (low, high) = ((fy - reach).clamp(FLOOR, MOUTH - 6.0), (fy + reach).clamp(FLOOR + 6.0, MOUTH));
    let (fy, reach) = ((low + high) / 2.0, (high - low) / 2.0);
    let (lo, hi) = (((fy - reach) / BAND).floor() as i32, ((fy + reach) / BAND).ceil() as i32);
    for (j, k) in (lo..hi).flat_map(|j| (0..N).map(move |k| (j, k))) {
        let n = hash(j, k as i32);
        let a = (k as f32 + 0.5) * TAU / N as f32;
        // (Moss grows in patches three columns wide, not block by block.)
        let block = match (rnd(hash(j, k as i32 / 3), 17), n % 16) {
            (m, _) if m < 0.5 || j == (MOUTH / BAND) as i32 - 1 => MOSS_WALL,
            (m, 0..=1) if m > 0.7 => COPPER_ROCK,
            (_, 2..=4) => SLATE,
            _ => DEEPSLATE,
        };
        let [x, _, z] = ring(R + 2.6 + 3.2 * rnd(n, 11), a, 0.0);
        // (A block under the rim, so that the moss floor of the cave is the one thing at its height.)
        w.boxed([x - 2.6, j as f32 * BAND - 1.0, z - 2.6], [5.2, BAND, 5.2], block, false);
        // (Rough chunks on its face, so that the wall is not a smooth drum of big plates.)
        for m in 0..3 {
            let q = n + m * 31;
            let (s, y) = (1.4 + 1.6 * rnd(q, 51), j as f32 * BAND + (BAND - 2.0) * rnd(q, 52));
            let [px, _, pz] = ring(R + 0.2 + 1.2 * rnd(q, 53), a + (rnd(q, 54) - 0.5) * 0.12, 0.0);
            w.boxed([px - s / 2.0, y, pz - s / 2.0], [s, s * 1.2, s], if rnd(q, 55) < 0.4 { block } else { DEEPSLATE }, false);
        }
    }
    for (j, s) in (lo..hi).flat_map(|j| (0..3usize).map(move |s| (j, s))) {
        let n = hash(j, 900 + s as i32);
        if rnd(n, 41) > 0.85 {
            continue;
        }
        let (a, y) = (rnd(n, 42) * TAU, j as f32 * BAND + BAND * rnd(n, 43));
        for m in 0..3usize {
            let am = a + 0.09 * m as f32;
            let [x, _, z] = ring(R - 0.4, am, 0.0);
            w.boxed([x - 2.6, y, z - 2.6], [5.2, 1.5, 5.2], MOSS_LEDGE, false);
            if m == 1 && rnd(n, 44) < 0.7 {
                azalea(w, [x, y + 1.5, z], 1.0 + 0.5 * rnd(n, 45), n);
            } else if rnd(n + m, 46) < 0.6 {
                w.sprite([x, y + 1.5, z], 0.42, &FERN, &FERNS);
            }
        }
        let [px, _, pz] = ring(R - 2.6, a, 0.0);
        let along = [-a.sin(), 0.0, a.cos()];
        curtain(w, [px, y + 0.2, pz], along, 7, n);
        if rnd(n, 47) < 0.3 {
            dripstone(w, add([px, y, pz], times(along, 4.0)), n);
        }
    }
    for (i, a) in [0.7f32, 2.1, 4.0, 5.2].into_iter().enumerate() {
        let [x, _, z] = ring(R + 0.5, a, 0.0);
        w.boxed([x - 0.6, fy - reach, z - 0.6], [1.2, 2.0 * reach, 1.2], FALLS, false);
        w.glows.push((ring(R - 2.0, a, fy), 10.0, [150, 190, 230], 0.06 + 0.01 * i as f32));
    }
    // (Clusters of amethyst on the wall: blocks heaped round a middle, a glow about them.)
    let (c_lo, c_hi) = (((fy - reach) / 14.0).floor() as i32, ((fy + reach) / 14.0).ceil() as i32);
    for c in c_lo..c_hi {
        let n = hash(c, 7);
        let [x, _, z] = ring(R - 0.5, rnd(n, 31) * TAU, 0.0);
        let y = c as f32 * 14.0 + 14.0 * rnd(n, 32);
        for q in 0..7usize {
            let o = [(rnd(n + q, 33) - 0.5) * 2.4, (rnd(n + q, 34) - 0.5) * 2.4, (rnd(n + q, 35) - 0.5) * 2.4];
            let s = 0.8 + 0.9 * rnd(n + q, 36);
            w.boxed(add([x * 0.96 - s / 2.0, y - s / 2.0, z * 0.96 - s / 2.0], o), [s, s * 1.4, s], CRYSTAL, false);
        }
        w.glows.push(([x * 0.9, y, z * 0.9], 6.0, [170, 110, 240], 0.12));
    }
}

/// A word of blocks `size` to the block, `deep` long, its foot line's middle at `foot`, laid along
/// `ways`, dropping into place `since` seconds after it was sung (from `fall` blocks above).
fn word_of(w: &mut World, c: &Cut, foot: V3, ways: [V3; 3], deep: f32, fall: f32, since: f32, block: &dyn Fn([i32; 2]) -> Block) {
    let lay = |[x, _]: [i32; 2]| {
        let d = since - 0.1 * (x as f32 / c.wide + 0.5);
        (times(ways[1], -fall * (1.0 - spring(d, 0.3, 0.7))), smooth(d / 0.05))
    };
    w.cells(&c.cells, foot, ways, deep, block, &lay);
}

/// The wooden rail of fence posts winding down the shaft, a lantern on every ninth block, and the
/// tall dark posts that carry it; `fy` +- `reach` of it is built.
fn rail(w: &mut World, fy: f32, reach: f32) {
    const SLOPE: f32 = 0.37;
    const AT: f32 = R - 4.5;
    let (lo, hi) = ((-(fy + reach).min(MOUTH) / SLOPE).floor() as i32, (-(fy - reach).clamp(FLOOR + 16.0, MOUTH) / SLOPE).ceil() as i32);
    for m in lo..hi {
        let (a, y) = (0.4 + m as f32 / AT, -(m as f32) * SLOPE);
        let [x, _, z] = ring(AT, a, y);
        w.boxed([x - 0.7, y - 0.25, z - 0.7], [1.4, 0.5, 1.4], RAIL, false);
        if m % 3 == 0 {
            w.boxed([x - 0.3, y + 0.25, z - 0.3], [0.6, 1.5, 0.6], RAIL, false);
        }
        if m % 9 == 0 {
            w.boxed([x - 0.4, y + 1.75, z - 0.4], [0.8, 0.8, 0.8], BERRY, false);
            w.glows.push(([x, y + 2.0, z], 9.0, [255, 190, 100], 0.22));
        }
        if m % 31 == 0 {
            w.boxed([x - 0.6, y - 14.0, z - 0.6], [1.2, 14.0, 1.2], POST, false);
        }
    }
}

/// Ferns, tufts and glow mushrooms standing on the ground at height `y` where `keep` (x, z) says.
fn undergrowth(w: &mut World, y: f32, xs: [f32; 2], zs: [f32; 2], cell: f32, keep: &dyn Fn(f32, f32) -> bool) {
    for (x, z, n) in scatter(xs, zs, cell, 61) {
        if keep(x, z) {
            match n % 6 {
                0 | 1 => w.sprite([x, y, z], 0.26, &FERN, &FERNS),
                2 => w.sprite([x, y, z], 0.26, &FLOWER, &BLOOMS),
                3 | 4 => w.sprite([x, y, z], 0.26, &TUFT, &BLOOMS),
                _ => w.sprite([x, y, z], 0.28, &GLOW_SHROOM, &GLOW_SHROOMS),
            }
        }
    }
}

/// The bottom of the shaft: petals, a pool, a pale pillar, tall dark posts, ferns.
fn bottom(w: &mut World, eye: V3) {
    let ground = |x: i32, z: i32| {
        let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
        if fx * fx + fz * fz > (R + 4.0) * (R + 4.0) {
            return None;
        }
        // (A carpet of petals, thickest in the middle, thinning into the moss.)
        let c = (fx - 1.6, fz + 8.0);
        let thick = 1.0 - (c.0 * c.0 + c.1 * c.1) / 150.0;
        if rnd(hash(x, z), 51) < thick * 0.5 {
            return Some(if rnd(hash(x, z), 52) < 0.6 { PETAL_WHITE } else { PETAL_PINK });
        }
        if fx < -4.0 && fz > -14.0 && fz < 6.0 {
            return Some(WATER);
        }
        Some(match hash(x, z) % 7 {
            0 => MOSSY,
            1 => FLOOR_STONE,
            _ => LUSH,
        })
    };
    w.floor([-R - 4.0, R + 4.0], [-R - 4.0, R + 4.0], FLOOR, eye, &ground);
    w.boxed([-24.0, FLOOR, -2.0], [4.0, 34.0, 4.0], BIRCH, false);
    w.boxed([-24.4, FLOOR + 34.0, -2.4], [4.8, 3.0, 4.8], MOSS_ROCK, false);
    for (x, z) in [(-14.0, -17.0), (14.0, -14.0)] {
        w.boxed([x, FLOOR, z], [1.6, 48.0, 1.6], POST, false);
    }
    undergrowth(w, FLOOR, [-22.0, 22.0], [-20.0, 16.0], 3.2, &|x, z| x * x + z * z < 600.0 && far([x, FLOOR, z], eye) > 9.0 && !(x > -4.0 && x < 12.0 && z < 4.0 && z > -18.0) && !(x < -4.0 && z > -14.0 && z < 6.0));
}

/// The boy at `at`.
fn boy(w: &mut World, at: V3, angles: [f32; 3], pose: &Pose) {
    figure(w, Who::Boy, at, angles, 1.5, pose, 1.0);
}

/// Where he is in the fall `tau` seconds in, of `d` in all: down the shaft, a little across it.
fn falling(tau: f32, d: f32) -> V3 {
    let s = (tau / d).clamp(0.0, 1.0);
    [-8.0 + 11.0 * s, FLOOR * (0.8 * s + 0.2 * s * s), -8.0 - 1.5 * (s * 5.0).sin()]
}

/// The camera `tau` seconds into the fall of `d` seconds, `since_land` seconds after the landing:
/// trailing him, looking down at first, then dropping low to see him lie.
fn fall_eye(tau: f32, d: f32, since_land: f32) -> (V3, V3) {
    let (b, lag) = (falling(tau, d), falling(tau - 0.05, d));
    let top = 1.0 - smooth(tau / 0.5);
    let follow = add(lag, [4.0 - 6.0 * smooth(tau / d), 1.8 + 9.0 * top, -13.0 + 3.0 * top]);
    let lie = smooth(since_land / 0.25);
    (lerp(follow, [2.5, FLOOR + 4.5, -15.5], lie), lerp(add(b, [0.0, 0.8 - 7.0 * top, 0.0]), add(REST, [0.0, 2.2, 0.0]), lie))
}

/// Where he lies at the bottom.
const REST: V3 = [1.6, FLOOR - 0.5, -8.0];

/// How high one step of the stair rises, and how many steps one word lifts him.
const RISE: f32 = 2.33;
const FLIGHT: f32 = 3.0;

/// Where the stair's stone `k` steps below its top one lies from that one (negative: above it): the
/// stair winds across the picture as it climbs.
fn step(k: f32) -> V3 {
    let a = 0.45 * k;
    [8.5 * a.sin(), -RISE * k, 2.0 * (1.0 - a.cos())]
}

/// The stair's floating stones, those `ks` steps below the top one (which stands at `top`): each a
/// mossy block over a hanging heap of rock, now and then with a fern or a glow mushroom on it.
fn stair(w: &mut World, top: V3, ks: std::ops::Range<i32>) {
    for k in ks {
        let [x, y, z] = add(top, step(k as f32));
        w.boxed([x - 1.8, y - 0.9, z - 1.6], [3.6, 0.9, 3.2], CUT_STONE, false);
        w.boxed([x - 1.2, y - 2.0, z - 1.0], [2.4, 1.1, 2.0], DEEPSLATE, false);
        w.boxed([x - 0.6, y - 3.0, z - 0.5], [1.2, 1.0, 1.0], SLATE, false);
        match hash(k, 61) % 3 {
            0 => w.sprite([x, y, z + 0.4], 0.26, &FERN, &FERNS),
            1 => w.sprite([x + 0.6, y, z], 0.26, &GLOW_SHROOM, &GLOW_SHROOMS),
            _ => {}
        }
    }
}

/// The top stone, its edge a block beyond where he stands at `at`, rock hanging under it.
fn summit(w: &mut World, at: V3) {
    w.boxed([at[0] - 11.0, at[1] - 1.6, at[2] - 4.5], [11.8, 1.6, 9.0], CUT_STONE, false);
    w.boxed([at[0] - 9.0, at[1] - 3.6, at[2] - 3.0], [8.0, 2.0, 6.0], DEEPSLATE, false);
    w.boxed([at[0] - 6.0, at[1] - 6.0, at[2] - 2.0], [3.5, 2.4, 3.0], SLATE, false);
}

/// A shelf of stone for a word to stand on, `wide` blocks across, centred at `at`, with a lantern
/// at its end.
fn shelf(w: &mut World, at: V3, wide: f32) {
    w.boxed([at[0] - wide / 2.0, at[1] - 1.2, at[2] - 3.0], [wide, 1.2, 6.0], CUT_STONE, false);
    w.boxed([at[0] - wide / 3.0, at[1] - 3.0, at[2] - 2.0], [wide * 0.66, 1.8, 4.0], DEEPSLATE, false);
    w.boxed([at[0] - wide / 6.0, at[1] - 5.0, at[2] - 1.0], [wide / 3.0, 2.0, 2.0], SLATE, false);
    let lamp = [at[0] + wide / 2.0 - 1.0, at[1], at[2] - 2.0];
    w.boxed([lamp[0] - 0.25, lamp[1], lamp[2] - 0.25], [0.5, 2.2, 0.5], POST, false);
    w.boxed([lamp[0] - 0.4, lamp[1] + 2.2, lamp[2] - 0.4], [0.8, 0.8, 0.8], BERRY, false);
    w.glows.push((add(lamp, [0.0, 2.6, 0.0]), 10.0, [255, 190, 100], 0.3));
}

/// A puff of cloud `wide` blocks across with its flat base at `y`.
fn puff(w: &mut World, x: f32, y: f32, z: f32, wide: f32, n: usize) {
    let h = 0.3 * wide;
    w.boxed([x - wide / 2.0, y, z - 0.4 * wide], [wide, h, 0.8 * wide], CLOUD, false);
    w.boxed([x - 0.3 * wide + 0.2 * wide * (rnd(n, 74) - 0.5), y + h, z - 0.2 * wide], [0.55 * wide, 0.7 * h, 0.45 * wide], CLOUD, false);
}

/// The ascent: a winding stair of floating mossy stones rising out of a sea of golden clouds in
/// the low morning sun; she floats a step ahead and lifts him, a flight on each word, and each
/// word stands on a shelf of stone a flight higher than the one before. On the last he stands at
/// the edge of the topmost stone, the clouds far below.
pub(super) fn edge(cx: &mut Cx, now: &Now) {
    let t = now.t;
    let words = now.words.len().max(1);
    let top = [0.0, RISE * FLIGHT * words as f32, -4.0];
    // (How many steps under the top stone he is at a moment: each word lifts him a flight.)
    let below = |at: f32| FLIGHT * (words as f32 - now.words.iter().map(|w| smooth((at - w.from) / 0.55)).sum::<f32>());
    let boy_at = |at: f32| {
        let k = below(at);
        add(add(top, step(k)), [0.0, 0.9 * (PI * k.fract()).sin(), 0.0])
    };
    let her_at = |at: f32| add(add(top, step(below(at) - 2.3)), [0.0, 2.6 + 0.3 * (at * 3.0).sin(), 0.0]);
    let (b, her) = (boy_at(t), her_at(t));
    let lifted = (boy_at(t + 0.1)[1] - b[1]).abs() > 0.01;
    // (From the front and a little below, following him up; at the end it rises over the edge.)
    let fin = smooth((t - (now.end() - 1.6)) / 1.6);
    let from = [0.6 * b[0] + 6.0 * fin, b[1] + 9.0 + 8.0 * fin, b[2] - 38.0 + 8.0 * fin];
    let to = [0.7 * b[0] + 4.0 * fin, b[1] + 5.0 - 6.0 * fin, b[2] + 30.0];
    let eye = Eye::new(cx, from, to, 0.0);
    let mut w = World::default();
    w.sun = Some(SUN_LOW);
    // (No drifting cloud layer: it would hang at his height, a dark ceiling; the sea of puffs is
    // the clouds here.)
    stair(&mut w, top, -1..(FLIGHT as i32 * words as i32 + 5));
    summit(&mut w, top);
    // (The sea of clouds under the stair, and clouds round it, behind the words and off to the sides.)
    for (x, z, n) in scatter([-100.0, 100.0], [-30.0, 150.0], 16.0, 71) {
        puff(&mut w, x, -26.0 + 6.0 * rnd(n, 72), z, 14.0 + 10.0 * rnd(n, 73), n);
    }
    for (x, z, n) in scatter([-140.0, 140.0], [40.0, 170.0], 34.0, 75).chain(scatter([-130.0, 130.0], [-20.0, 40.0], 30.0, 76).filter(|p| p.0.abs() > 60.0)) {
        puff(&mut w, x, top[1] * rnd(n, 77) - 10.0, z, 20.0 + 14.0 * rnd(n, 73), n);
    }
    // (The words, as mossy stone and calcite, each on a shelf beside the stone he reaches with it.)
    for (k, word) in now.words.iter().enumerate() {
        let c = cut(&word.text);
        let size = (20.0 / c.wide.max(1.0)).min(1.2);
        let stone = add(top, step(FLIGHT * (words - 1 - k) as f32));
        let at = [stone[0] + if k % 2 == 0 { 16.0 } else { -16.0 }, stone[1], 6.0];
        shelf(&mut w, at, 26.0);
        let since = t - word.from;
        let foot = [at[0], at[1] + 2.0 * size, at[2] - 1.5];
        w.glows.push((add(foot, [0.0, 3.0 * size, -3.0 * size]), c.wide * size * 0.5 + 6.0, [236, 244, 210], 0.22 * smooth(since / 0.4)));
        if since >= 0.0 {
            let block = if k % 2 == 0 { MOSS_STONE } else { CALCITE };
            word_of(&mut w, &c, foot, [[size, 0.0, 0.0], [0.0, size, 0.0], [0.0, 0.0, 1.0]], 1.5 * size, 7.0 * size, since, &|_| block);
        }
    }
    // (Him, lifted by her from stone to stone, then standing at the edge looking out; her light
    // before him and a trail of it in the air behind her.)
    let pose = if lifted { Pose::fly(t) } else { Pose::walk(t, 1.0, 0.0) };
    let ahead = if lifted { sub(boy_at(t + 0.1), b) } else { [1.0, 0.0, 0.0] };
    figure(&mut w, Who::Boy, b, [yaw_to(ahead), 0.0, 0.0], 3.0, &pose, 1.0);
    winged(&mut w, her, yaw_to(sub(b, her)), t, 3.0);
    w.glows.push((her, 18.0, [255, 226, 150], 0.5));
    trail(&mut w, &her_at, t, [255, 226, 150], 0.35);
    petals(&mut w, b, t, [255, 226, 150]);
    w.blobs.push(([b[0], b[1] + 0.02, b[2]], 1.8));
    draw(cx, &w, &eye, &GOLD, &STILL_WORLD);
    rays(cx, t, holo::a(Color32::from_rgb(255, 214, 140), 0.5));
    vignette(cx, 0.5);
}

/// The air `m` of the way from `a` to `b`.
fn blended(a: &Air, b: &Air, m: f32) -> Air {
    let colour = |a: [u8; 3], b: [u8; 3]| -> [u8; 3] { std::array::from_fn(|k| mix(f32::from(a[k]), f32::from(b[k]), m) as u8) };
    Air {
        sky: [colour(a.sky[0], b.sky[0]), colour(a.sky[1], b.sky[1])],
        haze: colour(a.haze, b.haze),
        fades: [mix(a.fades[0], b.fades[0], m), mix(a.fades[1], b.fades[1], m)],
        light: std::array::from_fn(|k| mix(a.light[k], b.light[k], m)),
        ..*a
    }
}

/// The fall: down the shaft past the words, each of a stone of its own, the camera following,
/// and on the last word onto the cherry petals of the floor, the word-wall behind him; then the
/// screen washes to white.
pub(super) fn fall(cx: &mut Cx, now: &Now) {
    let t = now.t;
    let (start, land) = (t - now.since(0, 5), t - now.since(4, 5) - 0.15);
    let d = (land - start).max(1.0);
    let tau = t - start;
    let since_land = t - land;
    let pos = |tau: f32| falling(tau, d);
    let b = pos(tau);
    let (from, to) = fall_eye(tau, d, since_land);
    let lie = smooth(since_land / 0.25);
    let eye = Eye::new(cx, from, to, 0.04 * (1.0 - lie) * (tau * 1.3).sin());
    let mut w = World::default();
    w.sun = Some(SUN_LOW);
    let fy = from[1] - 6.0;
    wall(&mut w, fy, 46.0);
    rail(&mut w, fy, 44.0);
    // (She dives a little ahead of him, a few blocks to the side.)
    let her_at = |at: f32| add(falling(at - start + 0.3, d), [2.8, 3.0, 1.0]);
    // (The top stone he stepped off and the stair under it, the sea of clouds he falls into
    // through a gap, and wisps of it in the gap.)
    if from[1] > MOUTH - 30.0 {
        let top = [-8.0, 0.0, -8.0];
        summit(&mut w, top);
        stair(&mut w, top, 1..9);
        for (x, z, n) in scatter([-110.0, 110.0], [-110.0, 110.0], 20.0, 71) {
            if (x + 2.0).hypot(z + 10.0) > 40.0 && far([x, MOUTH, z], eye.at) < 110.0 {
                puff(&mut w, x, MOUTH - 6.0 + 8.0 * rnd(n, 72), z, 14.0 + 10.0 * rnd(n, 73), n);
            }
        }
        for (x, z, n) in scatter([-35.0, 35.0], [-45.0, 25.0], 9.0, 78) {
            if (18.0..34.0).contains(&(x + 1.0).hypot(z + 11.0)) {
                puff(&mut w, x, -8.0 - 40.0 * rnd(n, 79), z, 4.0 + 4.0 * rnd(n, 73), n);
            }
        }
    }
    // (The first four words arrive each wholly in the picture, a third of its width, lower and
    // further right than the one before; they hang with the camera for a moment, then it passes.)
    const AT: [[f32; 2]; 4] = [[-0.3, -0.1], [0.28, 0.0], [-0.26, -0.14], [0.16, -0.2]];
    const HANG: f32 = 18.0;
    let cuts: Vec<_> = (0..4).map(|k| cut(now.text(k, 5))).collect();
    let aspect = cx.half.x / cx.half.y;
        let mut glow = None;
    for (k, c) in cuts.iter().enumerate() {
        let since = now.since(k, 5);
        if since < 0.0 {
            continue;
        }
        let tr = (tau - since) + 0.9 * (1.0 - (-since / 0.9).exp());
        let (f, g) = fall_eye(tr, d, -1.0);
        let ahead = unit(sub(g, f));
        let right = unit(cross([0.0, 1.0, 0.0], ahead));
        let up = cross(ahead, right);
        let dist = HANG + 0.8 * k as f32;
        let h = dist * (FOV / 2.0).tan();
        let middle = add(add(f, times(ahead, dist)), add(times(right, AT[k][0] * h * aspect), times(up, AT[k][1] * h)));
        // (Each as wide as a third of the screen, but not taller than a third of it.)
        let s = (0.4 * 2.0 * h * aspect / c.wide.max(1.0)).clamp(0.3, 1.0);
        let foot = sub(middle, times(up, 3.5 * s));
        let block: &dyn Fn([i32; 2]) -> Block = match k {
            1 => &|[x, y]| if hash(x, y) % 3 == 0 { WHITE_AMETHYST } else { GLOW_AMETHYST },
            _ => &|_| FALL_WORDS[k],
        };
        if k == 1 {
            glow = Some(middle);
            w.glows.push((middle, c.wide * s * 0.6 + 6.0, [170, 110, 250], 0.3 * smooth(since / 0.3)));
        }
        word_of(&mut w, c, foot, [times(right, s), times(up, s), ahead], 1.5 * s, 8.0 * s, since, block);
    }
    let said = [Said { cut: cut(now.text(4, 5)), from: t - now.since(4, 5), foot: [0.0, FLOOR, 6.0], block: FALL_WORDS[4] }];
    build_words(&mut w, &said, t, false);
    if fy < FLOOR + 70.0 {
        bottom(&mut w, eye.at);
    }
    // (Him: falling, turning onto his back, arms and legs spread; landing, a burst of petals, and
    // white sparkles coming up about him as he lies.)
    if since_land < 0.0 {
        let sprawl = 0.3 * (tau * 5.0).sin();
        let pose = Pose { head: [0.0, 0.25], arms: [[0.3 + sprawl, 1.2], [0.3 - sprawl, 1.2]], legs: [0.4 + sprawl, -0.4 - sprawl] };
        let turn = smooth(tau / d);
        boy(&mut w, b, [yaw_to([0.3, 0.0, -1.0]), -0.3 - 1.05 * turn, 0.25 * (1.0 - turn)], &pose);
    } else {
        let pose = Pose { head: [0.0, 0.1], arms: [[0.1, 1.35], [0.1, 1.35]], legs: [0.0, 0.0] };
        let settle = spring(since_land, 0.3, 0.6);
        boy(&mut w, add(REST, [0.0, 0.25 * (1.0 - settle), 0.0]), [0.0, -1.5, 0.0], &pose);
        for q in 0..30usize {
            let go = since_land - 0.02 * rnd(q, 71);
            if (0.0..1.4).contains(&go) {
                let out = [(rnd(q, 72) - 0.5) * 12.0, 7.0 + 9.0 * rnd(q, 73), (rnd(q, 74) - 0.5) * 8.0];
                let p = add(add(REST, [0.0, 0.5, 0.0]), add(times(out, go), [0.0, -9.0 * go * go, 0.0]));
                w.speck(p, 0.3, if q % 3 == 0 { [250, 244, 244] } else { [252, 170, 208] }, 1.0 - go / 1.4, false);
            }
        }
        // (Petals lying about him on the grass.)
        for q in 0..60usize {
            let a = TAU * rnd(q, 81);
            let r = 1.5 + 8.0 * rnd(q, 82);
            w.speck(add(REST, [r * a.cos() * 1.3, 0.55, r * a.sin()]), 0.3, if q % 4 == 0 { [252, 170, 208] } else { [250, 246, 246] }, 0.95, false);
        }
        let grow = smooth((since_land - 0.15) / 0.4);
        for q in 0..14usize {
            let a = TAU * rnd(q, 75) + 0.5 * t;
            let p = add(REST, [3.5 * a.cos() * (0.4 + rnd(q, 76)), 1.0 + 4.0 * rnd(q, 77), 2.2 * a.sin() * (0.4 + rnd(q, 78))]);
            let tw = (t * (3.0 + 4.0 * rnd(q, 79)) + q as f32).sin().max(0.0);
            w.speck(p, 0.3 + 0.2 * rnd(q, 80), [255, 255, 250], grow * (0.3 + 0.7 * tw), true);
        }
        w.glows.push((add(REST, [0.0, 3.0, 0.0]), 12.0, [255, 230, 240], 0.2 * grow));
    }
    w.blobs.push(([b[0], FLOOR + 0.02, b[2]], 1.6));
    sparks(&mut w, add(b, [4.0, -2.0, 8.0]), t, 22, 22.0);
    // (Her light and petals streaming past him in the air: left where she was, so that he drops
    // through them, and petals in the air all about.)
    let her = her_at(t);
    winged(&mut w, her, yaw_to(sub(b, her)), t, 1.6);
    w.glows.push((her, 16.0, [255, 226, 150], 0.5));
    trail(&mut w, &her_at, t, [255, 226, 150], 0.4);
    trail(&mut w, &|at| add(her_at(at), [-0.8, 0.4, 0.5]), t, [252, 170, 208], 0.3);
    petals(&mut w, b, t, [250, 170, 208]);
    draw(cx, &w, &eye, &blended(&GOLD, &CAVE, smooth((-from[1] - 20.0) / 50.0)), &STILL_WORLD);
    // (The amethyst word's bloom: a violet haze about it on the screen.)
    if let Some((p, z)) = glow.and_then(|m| eye.see(m)) {
        for (strong, reach) in [(0.1, 0.9), (0.28, 0.4)] {
            cx.out.haze(holo::a(Color32::from_rgb(176, 124, 255), strong * cx.fade), &|x| haze_ring(p, (0.1 + reach * x) * cx.half.y * cx.u * 18.0 / z));
        }
    }
    rays(cx, t, holo::a(Color32::from_rgb(220, 224, 150), 0.6));
    vignette(cx, 0.75);
    wash(cx, holo::a(Color32::from_rgb(255, 170, 210), 0.3 * (1.0 - smooth(since_land / 0.2)) * smooth(since_land / 0.03 + 1.0)));
    wash(cx, holo::a(Color32::WHITE, smooth((t - (now.end() - 0.3)) / 0.3).powi(2)));
}
