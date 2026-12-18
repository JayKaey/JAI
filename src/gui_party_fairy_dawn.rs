//! Fairy's film: the opening and the first verse: dawn, the glint, the brook, the dream, her glow, her magic.

use super::*;

/// The sun just up: a gold horizon, a warm haze, a low amber light.
const SUNRISE: Air = Air { sky: [[104, 146, 232], [255, 190, 132]], haze: [255, 204, 160], fades: [46.0, 190.0], light: [1.0, 0.88, 0.72], stars: false, moon: false };
/// The hour after sunset: a violet sky, a rose horizon, blue shade.
const DUSK: Air = Air { sky: [[46, 48, 118], [248, 144, 136]], haze: [170, 124, 150], fades: [34.0, 150.0], light: [0.8, 0.72, 0.88], stars: false, moon: false };
/// Heights: a deep blue-violet above, rose and peach at the horizon, no ground in sight.
const HEIGHTS: Air = Air { sky: [[30, 46, 176], [166, 120, 232]], haze: [168, 134, 232], fades: [60.0, 240.0], light: [1.0, 0.94, 0.98], stars: false, moon: false };
/// Dusk close to her: a deep violet above, rose below, a thin haze, so that her light stands out.
const EVENING: Air = Air { sky: [[30, 30, 104], [226, 112, 148]], haze: [120, 84, 140], fades: [40.0, 180.0], light: [0.8, 0.7, 0.9], stars: false, moon: false };
/// A birch wood in the early light: green shade, pale gold haze.
const WOOD: Air = Air { sky: [[132, 178, 214], [240, 226, 168]], haze: [214, 226, 182], fades: [24.0, 120.0], light: [0.94, 0.98, 0.8], stars: false, moon: false };

/// Pale birch trunks with black marks.
const BIRCH_LOG: Block = made([226, 222, 210], 0.12, Pattern::Birch);
/// Cloud letters: white on top, lilac in the shade, so they read against a deep sky.
const CLOUD_WORD: Block = Block { top: [255, 255, 255], side: [216, 200, 252], low: [176, 154, 234], rim: None, grain: 0.04, pattern: Pattern::Fine, lit: true };
/// Letters in gold and in rose, each with a darker edge to the block, so that they read
/// against leaves.
const GOLD_WORD: Block = Block { top: [255, 214, 98], side: [226, 158, 50], low: [170, 112, 40], rim: None, grain: 0.0, pattern: Pattern::Cut, lit: false };
const ROSE_WORD: Block = Block { top: [255, 176, 210], side: [226, 120, 170], low: [170, 84, 130], rim: None, grain: 0.0, pattern: Pattern::Cut, lit: false };
/// Clouds drifting between the islands: pale lilac, so that the white letters stand out from them.
const CLOUD_SLAB: Block = Block { top: [240, 226, 255], side: [206, 190, 242], low: [176, 156, 228], rim: None, grain: 0.0, pattern: Pattern::Fine, lit: false };
/// A lily pad.
const PAD: Block = made([58, 148, 70], 0.16, Pattern::Fine);
/// Grass in the full light, in the common light and in shade; clover white with petals.
const SUNNY: Block = made([150, 188, 72], 0.2, Pattern::Fine);
const LUSH: Block = made([102, 176, 62], 0.2, Pattern::Fine);
const SHADED: Block = made([64, 138, 56], 0.2, Pattern::Fine);
const CLOVER: Block = made([226, 196, 208], 0.22, Pattern::Fine);
/// Leaves of the wood's birches and of a tree in spring green.
const SPRING: Block = made([112, 176, 64], 0.24, Pattern::Leaves);
/// A firefly's yellow.
const FIREFLY: [u8; 3] = [255, 236, 130];
/// The fairy's own pink-white light.
const HER: [u8; 3] = [255, 214, 246];

/// Tall grass, wild flowers and the light in them: blade tips gold, greens, whites, violets.
const MEADOW: [(u8, [u8; 4]); 14] = [
    (b'y', [196, 216, 96, 255]),
    (b'g', [104, 184, 64, 255]),
    (b'G', [66, 142, 52, 255]),
    (b'd', [38, 100, 44, 255]),
    (b'w', [252, 248, 240, 255]),
    (b'c', [255, 214, 70, 255]),
    (b'v', [170, 120, 236, 255]),
    (b'b', [110, 150, 255, 255]),
    (b'p', [255, 150, 196, 255]),
    (b'r', [236, 56, 70, 255]),
    (b'o', [255, 160, 60, 255]),
    (b'l', [186, 226, 120, 255]),
    (b'e', [60, 40, 40, 255]),
    (b'm', [238, 206, 226, 255]),
];
const BLADES: [&str; 7] = ["y..y.", "g..g.", "gy.gy", "gg.gg", "GgGgG", "GGdGG", "dGdGd"];
const BLADES_LOW: [&str; 5] = [".y.y.", "g.g.g", "gGgGg", "GGdGG", "dGdGd"];
const SEEDS: [&str; 8] = ["..y..", "..y.y", ".gl.g", "..g.g", ".gGgG", "gGGgG", "GGdGG", "dGdGd"];
const DAISY: [&str; 6] = [".w.w.", "wwcww", ".w.w.", "..G..", ".gG..", "..Gg."];
const BELLS: [&str; 7] = ["..v..", ".vvv.", "..v.v", "..G.v", ".gG..", "..Gg.", "..G.."];
const LUPIN: [&str; 8] = ["..b..", "..v..", ".bbb.", ".vbv.", "..G..", ".gG..", "..Gg.", "..G.."];
const BLOOM_KINDS: [&[&str]; 6] = [&DAISY, &BELLS, &LUPIN, &FLOWER, &TULIP, &DAISY];

/// What a place is made of: three grounds (light, common, shade), the trees' bark and leaves, and
/// the colour of the pollen and of the petals in the air.
struct Plot {
    ground: [Block; 3],
    crowns: [(Block, Block); 4],
    pollen: [u8; 3],
    petal: [u8; 3],
}

/// Spring meadow: oak, birch and cherry.
const SPRING_PLOT: Plot = Plot { ground: [SUNNY, LUSH, SHADED], crowns: [(BARK, LEAF), (BIRCH_LOG, SPRING), (BARK, BLOSSOM), (BARK, SPRING)], pollen: [255, 238, 170], petal: [255, 228, 236] };
/// The wood: birches nearly all, a few cherries.
const WOOD_PLOT: Plot = Plot { ground: [LUSH, SHADED, SHADED], crowns: [(BIRCH_LOG, SPRING), (BIRCH_LOG, LEAF), (BIRCH_LOG, SPRING), (BARK, BLOSSOM)], pollen: [255, 246, 190], petal: [255, 240, 230] };
/// Dusk: dark crowns and cherries.
const DUSK_PLOT: Plot = Plot { ground: [LUSH, SHADED, SHADED], crowns: [(BARK, NIGHT_LEAF), (BARK, BLOSSOM), (BARK, NIGHT_LEAF), (BARK, LILAC)], pollen: [255, 220, 200], petal: [255, 206, 226] };


/// Two rows below its foot line a tail (g, j, p, q, y) reaches: such a word stands that much up.
fn rest(word: &str) -> f32 {
    if word.chars().any(|c| "gjpqy".contains(c)) {
        2.0
    } else {
        0.0
    }
}

/// The words `0..n` of the line as blocks along the x axis, made of what `block` says, each far
/// enough from the one before that, with the camera before the one, the other is out of view.
fn said_row(now: &Now, n: usize, block: &dyn Fn(usize) -> Block) -> Vec<Said> {
    let (mut x, mut last) = (0.0, 0.0f32);
    let mut row: Vec<Said> = Vec::new();
    for k in 0..n {
        let word = now.text(k, n);
        let cut = cut(word);
        if k > 0 && now.word(k, n).zip(now.word(k - 1, n)).is_some_and(|(a, b)| std::ptr::eq(a, b)) {
            continue;
        }
        let wide = cut.wide;
        if !row.is_empty() {
            x += (wide + last) / 2.0 + 0.62 * wide.max(last) + 8.0;
        }
        last = wide;
        row.push(Said { cut, from: now.t - now.since(k, n), foot: [x, rest(word), 0.0], block: block(k) });
    }
    row
}

/// Where the camera stands on the words: the middle of the word being sung and how far off to see it
/// wholly in half the screen's width, gliding from the word before just ahead of its being sung.
fn rig(said: &[Said], t: f32) -> (V3, f32) {
    let stand = |s: &Said| (s.middle(), (s.cut.wide * 1.1).max(17.0));
    let on = said.iter().rposition(|s| s.from - 0.3 <= t).unwrap_or(0);
    let (c, d) = stand(&said[on]);
    let (c0, d0) = if on > 0 { stand(&said[on - 1]) } else { (add(c, [-8.0, 0.0, 0.0]), d * 1.12) };
    // (The camera is on its word as it is sung: the first one's has had a second to settle.)
    let k = if on > 0 { smooth((t - said[on].from + 0.3) / 0.35) } else { smooth((t - said[on].from + 1.2) / 1.2) };
    (lerp(c0, c, k), mix(d0, d, k) * (1.0 - 0.07 * smooth((t - said[on].from) / 2.0)))
}

/// The eye for a shot on `c` from `d` blocks off, low in the grass, drifting `sway` blocks aside.
fn lens(cx: &Cx, c: V3, d: f32, sway: f32) -> Eye {
    Eye::new(cx, [c[0] + sway, 1.6 + 0.08 * d, c[2] - d], add(c, [0.0, -0.9, 0.0]), 0.015 * (sway * 0.2).sin())
}

/// How strongly the ground here is light or shaded, 0..1; drifts of colour.
fn drift(x: f32, z: f32) -> f32 {
    0.5 + 0.28 * (x * 0.045 + z * 0.03).sin() + 0.22 * (z * 0.07 - x * 0.05 + 1.3).sin()
}

/// The river's middle where it crosses the far meadow.
fn river(x: f32) -> f32 {
    40.0 + 6.0 * (x * 0.04).sin() + 3.0 * (x * 0.1 + 1.0).sin()
}

/// Whether a spot lies in the lane of a word, where nothing tall may stand before it.
fn lane(said: &[Said], x: f32, z: f32, room: f32) -> bool {
    lane_to(said, x, z, room, 6.0)
}

/// As `lane`, running back to `end` blocks behind the words.
fn lane_to(said: &[Said], x: f32, z: f32, room: f32, end: f32) -> bool {
    z < end && said.iter().any(|s| (x - s.foot[0]).abs() < s.cut.wide / 2.0 + room)
}

/// A box in one piece, however large; for what is far enough off that it cannot be drawn in the
/// wrong order against what stands near it.
fn mass(w: &mut World, at: V3, [sx, sy, sz]: V3, block: Block) {
    w.cubes.push(Cube { at, edges: [[sx, 0.0, 0.0], [0.0, sy, 0.0], [0.0, 0.0, sz]], block, alpha: 1.0, covered: 0, cell: None, under: false, rises: true, skin: None });
}

/// Ground over `xs` and `zs` in squares as large as they are far from `eye` (one block within 22
/// blocks, two to 44, and so on up to sixteen), each of what `ground` says at its middle (given with its side).
fn lawn(w: &mut World, xs: [f32; 2], zs: [f32; 2], eye: V3, ground: &dyn Fn(i32, i32, i32) -> Block) {
    fn square(w: &mut World, [x, z]: [i32; 2], side: i32, eye: V3, ground: &dyn Fn(i32, i32, i32) -> Block) {
        let middle = [x as f32 + side as f32 / 2.0, 0.0, z as f32 + side as f32 / 2.0];
        if side > 1 && far(middle, eye) < 11.0 * side as f32 {
            let h = side / 2;
            for (dx, dz) in [(0, 0), (h, 0), (0, h), (h, h)] {
                square(w, [x + dx, z + dz], h, eye, ground);
            }
        } else {
            w.tiles.push(([x as f32, 0.0, z as f32], side as f32, ground(x + side / 2, z + side / 2, side)));
        }
    }
    for x in (xs[0] / 16.0).floor() as i32..=(xs[1] / 16.0).floor() as i32 {
        for z in (zs[0] / 16.0).floor() as i32..=(zs[1] / 16.0).floor() as i32 {
            square(w, [x * 16, z * 16], 16, eye, ground);
        }
    }
}

/// A tree of boxes: a trunk and a crown of three or four, ragged, of the kind `n` says.
fn canopy(w: &mut World, [x, z]: [f32; 2], n: usize, (bark, leaf): (Block, Block), scale: f32) {
    let birch = bark.pattern == Pattern::Birch;
    let high = (if birch { 9.0 + 7.0 * rnd(n, 811) } else { 4.0 + 3.5 * rnd(n, 811) }) * scale;
    let thick = if birch { 1.0 } else { 1.0 + (n % 2) as f32 };
    let r = (if birch { 2.8 } else { 3.6 } + 2.4 * rnd(n, 812)) * scale;
    let (cx, cz) = (x + thick / 2.0, z + thick / 2.0);
    // (Far trees are single boxes: nothing near can be drawn in the wrong order against them.)
    let put = |w: &mut World, at: V3, size: V3, block: Block| if z > 36.0 { mass(w, at, size, block) } else { w.boxed(at, size, block, false) };
    put(w, [x, 0.0, z], [thick, high, thick], bark);
    let deep = if birch { 3.0 } else { 4.4 } * scale;
    put(w, [cx - r * 0.85, high - 1.0, cz - r * 0.85], [1.7 * r, deep, 1.7 * r], leaf);
    put(w, [cx - r * 0.6, high - 1.0 + deep, cz - r * 0.6], [r * 1.2, 2.4 * scale, r * 1.2], leaf);
    for k in 0..3 {
        let a = rnd(n + k, 813) * TAU;
        let (ox, oz) = (a.cos() * r * 0.8, a.sin() * r * 0.8);
        put(w, [cx - r * 0.4 + ox, high - 2.0 + 2.2 * rnd(n + k, 815) * scale, cz - r * 0.45 + oz], [r * 0.9, deep * 0.8, r * 0.9], leaf);
    }
    w.blobs.push(([cx, 0.02, cz], r + 1.0));
}

/// A bush: a heap of leaves with a few flowers on it.
fn bush(w: &mut World, [x, z]: [f32; 2], n: usize, leaf: Block) {
    let r = 1.2 + 1.2 * rnd(n, 821);
    w.boxed([x - r, 0.0, z - r], [2.0 * r, 1.0 + 0.8 * rnd(n, 822), 2.0 * r], leaf, false);
    w.boxed([x - r * 0.6 + 0.3, 1.0, z - r * 0.6], [r * 1.2, 0.9, r * 1.2], leaf, false);
    if n % 2 == 0 {
        w.sprite([x + r * 0.3, 1.6, z - r - 0.1], 0.2, &BELLS, &MEADOW);
    }
}

/// A far hill of three tiers, `wide` blocks across, `high` blocks tall.
fn knoll(w: &mut World, [x, z]: [f32; 2], wide: f32, high: f32, block: Block) {
    for k in 0..3 {
        let side = wide * (1.0 - 0.28 * k as f32);
        mass(w, [x - side / 2.0, 0.0, z - side / 2.0], [side, high * (k as f32 + 1.0) / 3.0, side], block);
    }
}

/// The world about the camera, wherever it stands on the words: ground in drifts of light and
/// shade (with a river across the far meadow, `wet` aside), the tall grass and flowers a camera
/// low in the meadow moves through, bushes, trees of several kinds near and far, hills, drifting
/// pollen and petals. It is made where it stands, so it is the same wherever the eye goes.
fn scene(w: &mut World, eye: V3, said: &[Said], t: f32, plot: &Plot, wet: bool) {
    let [ex, _, ez] = eye;
    // (However far back a long word sends the eye, the grass and bushes it looks over stay as many, each larger.)
    let thin = (-ez / 60.0).max(1.0);
    let in_water = |x: f32, z: f32| if wet { (z + 11.0 - 2.0 * (x * 0.07).sin()) > 0.0 && (z - 16.0 - 2.5 * (x * 0.08 + 1.0).sin()) < 0.0 } else { (z - river(x)).abs() < 3.2 };
    lawn(w, [ex - 160.0, ex + 160.0], [ez - 6.0, 200.0], eye, &|x, z, side| {
        let (xf, zf) = (x as f32 + 0.5, z as f32 + 0.5);
        let n = drift(xf, zf);
        if in_water(xf, zf) {
            if wet { NIGHT_WATER } else { WATER }
        } else if in_water(xf, zf + if wet { -1.6 } else { 4.0 }) || (wet && in_water(xf, zf + 1.6)) {
            SAND
        } else if side < 3 && hash(x, z) % 7 == 0 {
            CLOVER
        } else if n > 0.68 {
            plot.ground[0]
        } else if n < 0.34 {
            plot.ground[2]
        } else {
            plot.ground[1]
        }
    });
    // (Hills beyond the trees, then trees: far ones in boxes, near ones with their own crowns.)
    for (x, z, n) in scatter([ex - 220.0, ex + 220.0], [150.0, 230.0], 46.0, 831) {
        knoll(w, [x, z], 60.0 + 40.0 * rnd(n, 832), 8.0 + 10.0 * rnd(n, 833), plot.ground[n % 3]);
    }
    for (x, z, n) in scatter([ex - 150.0, ex + 150.0], [64.0, 150.0], 13.0, 841) {
        if rnd(n, 842) < 0.55 && !in_water(x, z) {
            canopy(w, [x, z], n, plot.crowns[n % 4], 1.6);
        }
    }
    for (x, z, n) in scatter([ex - 80.0, ex + 80.0], [10.0, 64.0], 8.5, 851) {
        if rnd(n, 852) < 0.5 && !in_water(x, z) && !lane_to(said, x, z, 6.0, 40.0) {
            canopy(w, [x, z], n, plot.crowns[n % 4], 1.0 + 0.3 * rnd(n, 853));
        }
    }
    for (x, z, n) in scatter([ex - 70.0, ex + 70.0], [ez + 14.0, -4.0], 11.0, 861) {
        if rnd(n, 862) < 0.35 && !in_water(x, z) && !lane(said, x, z, 7.0) {
            canopy(w, [x, z], n, plot.crowns[n % 4], 0.9);
        }
    }
    for (x, z, n) in scatter([ex - 70.0, ex + 70.0], [ez + 5.0, 60.0], 6.0 * thin, 871) {
        if rnd(n, 872) < 0.5 && z > -2.0 && !in_water(x, z) && !lane(said, x, z, 3.0) {
            bush(w, [x, z], n, plot.crowns[(n / 3) % 4].1);
        }
    }
    // (The ground cover in three bands, finer and shorter the nearer to the eye: tall grass in
    // drifts, flowers where the drifts are strong.)
    let bands: [([f32; 2], f32, f32); 3] = [([ez + 6.0, ez + 22.0], 1.2, 0.2), ([ez + 22.0, 0.0], 2.0, 0.24), ([2.0, 40.0], 3.4, 0.32)];
    for (zs, cell, size) in bands {
        let reach = 0.95 * (zs[1] - ez) + 4.0;
        for (x, z, n) in scatter([ex - reach, ex + reach], zs, cell * thin, 881) {
            if in_water(x, z) {
                continue;
            }
            // (Before a word the grass is cropped, so that nothing hides its foot.)
            let low = z < 0.0 && z > 0.45 * ez && lane(said, x, z, 3.0);
            let size = if low { 0.17 } else { size * thin };
            let bloom = drift(x * 1.9 + 9.0, z * 1.9) > 0.5;
            let pick = rnd(n, 882);
            if bloom && pick < 0.7 {
                w.sprite([x, 0.0, z], size * 0.8, BLOOM_KINDS[n % 6], &MEADOW);
            } else if pick < 0.86 {
                w.sprite([x, 0.0, z], size, [&BLADES[..], &SEEDS[..], &BLADES_LOW[..]][if low { 2 } else { n % 3 }], &MEADOW);
            }
        }
    }
    // (Pollen in the light, and petals blown across.)
    for k in 0..48 {
        let fall = (t * 0.5 + rnd(k, 896)).fract();
        let p = [ex + (rnd(k, 897) - 0.5) * 70.0 + 3.0 * (t + k as f32).sin(), 11.0 * (1.0 - fall), ez + 8.0 + 44.0 * rnd(k, 898)];
        w.speck(p, 0.2, plot.petal, 0.9, false);
    }
    for k in 0..36 {
        let s = t * (0.2 + 0.2 * rnd(k, 891)) + 9.0 * rnd(k, 892);
        let p = [ex + (rnd(k, 893) - 0.5) * 60.0 + 3.0 * s.sin(), 1.0 + 8.0 * rnd(k, 894) + (s * 1.3).sin(), ez + 6.0 + 40.0 * rnd(k, 895)];
        w.speck(p, 0.12, plot.pollen, 0.5 + 0.4 * (s * 3.0).sin().abs(), true);
    }
}

/// Butterflies fluttering about `c`, `scale` times the usual size.
fn flutter(w: &mut World, c: V3, d: f32, t: f32) {
    for k in 0..10 {
        let s = t * (0.5 + 0.3 * rnd(k, 185)) + 6.0 * rnd(k, 186);
        let at = [c[0] + (rnd(k, 187) - 0.5) * d * 1.5 + 0.12 * d * s.sin(), 1.5 + 0.08 * d * rnd(k, 188) + 0.4 * (s * 1.7).sin(), c[2] - d * (0.15 + 0.5 * rnd(k, 189))];
        let rows: &'static [&'static str] = if (t * 11.0 + 3.0 * k as f32).sin() > 0.0 { &BUTTERFLY_OPEN } else { &BUTTERFLY_SHUT };
        w.sprite(at, 0.004 * d + 0.09, rows, if k % 2 == 0 { &BUTTERFLY_ORANGE } else { &BUTTERFLY_BLUE });
    }
}

/// Her light as a flying fairy, with a glow of its own and motes falling off it.
fn her_light(w: &mut World, at: V3, yaw: f32, t: f32, size: f32, reach: f32) {
    winged(w, at, yaw, t, size);
    w.glows.push((add(at, [0.0, 0.1 * reach, 0.0]), reach, HER, 0.22));
    w.speck(at, 0.035 * reach, [255, 255, 255], 0.8, true);
    for k in 0..14 {
        let s = (t * 0.7 + rnd(k, 701)).fract();
        let a = rnd(k, 702) * TAU + t;
        w.speck(add(at, [a.cos() * reach * 0.12 * s, -reach * 0.3 * s, a.sin() * reach * 0.12 * s]), 0.0075 * reach, HER, 1.0 - s, true);
    }
}

/// Her above and to the right of the word on view, as big as the camera's distance asks, wings beating.
fn fairy_at(w: &mut World, c: V3, d: f32, t: f32, side: f32) {
    let at = [c[0] + side * 0.3 * d + 0.03 * d * (t * 0.8).sin(), c[1] + 0.2 * d + 0.02 * d * (t * 1.3).sin(), c[2] - 0.32 * d];
    her_light(w, at, 0.5 * -side, t, 0.07 * d, 0.5 * d);
}

/// The boy walking in the grass at the lower left of the shot on `c`.
fn boy_at(w: &mut World, c: V3, d: f32, t: f32) {
    let at = [c[0] - 0.62 * d, 0.0, c[2] - 0.2 * d];
    figure(w, Who::Boy, at, [yaw_to([1.0, 0.0, 0.3]), 0.0, 0.0], 0.065 * d, &Pose::walk(t, 2.4, 0.6), 1.0);
    w.blobs.push((at, 0.06 * d));
}

/// The words built as they are sung, each with a breath of warm light before it so that it reads
/// against the leaves behind.
fn words(w: &mut World, said: &[Said], t: f32, shadows: bool) {
    build_words(w, said, t, false, shadows);
    for s in said.iter().filter(|s| s.from <= t && !s.block.lit) {
        w.glows.push((add(s.middle(), [0.0, 0.0, -3.0]), s.cut.wide * 0.55 + 4.0, [255, 236, 190], 0.1 * smooth((t - s.from) / 0.4)));
    }
}

/// A few seconds of light falling through the leaves.
fn shafts(cx: &mut Cx, t: f32, colour: [u8; 3], strong: f32) {
    rays(cx, t, holo::a(Color32::from_rgb(colour[0], colour[1], colour[2]), strong));
}

/// The opening: the song's title as great letters of blocks standing in a sunrise meadow while the
/// camera glides past them, the sun low behind, her light crossing above.
pub(super) fn opening(cx: &mut Cx, title: &str) {
    let t = cx.t;
    let cut = cut(title);
    let said = [Said { cut: cut.clone(), from: 0.1, foot: [0.0, rest(title), 0.0], block: GOLD_WORD }];
    let slide = smooth(t / 3.63);
    let (c, d) = (said[0].middle(), (cut.wide * 1.1).max(17.0));
    let eye = lens(cx, c, d * mix(1.25, 1.0, slide), mix(-0.25, 0.1, slide) * cut.wide);
    let mut w = World::default();
    scene(&mut w, eye.at, &said, t, &SPRING_PLOT, false);
    words(&mut w, &said, t, true);
    flutter(&mut w, c, d, t);
    petals(&mut w, c, t, [255, 214, 226]);
    fairy_at(&mut w, c, d, t, mix(-1.0, 1.0, smooth(t / 3.0)));
    w.glows.push(([cut.wide * 0.4, 14.0, 90.0], 70.0, [255, 190, 120], 0.35));
    draw(cx, &w, &eye, &SUNRISE, &STILL_WORLD);
    shafts(cx, t, [255, 224, 170], 0.7);
    vignette(cx, 0.35);
}

/// Line 0: he walks through a meadow at sunrise, each word built where he passes and seen whole as it
/// is sung; near the ninth word something glints in the bushes ahead.
pub(super) fn dawn(cx: &mut Cx, now: &Now) {
    let (t, n) = (now.t, 13);
    let said = said_row(now, n, &|k| match k {
        4 => GOLD_WORD,
        _ if k % 3 == 1 => ROSE_WORD,
        _ => GOLD_WORD,
    });
    let (c, d) = rig(&said, t);
    let eye = lens(cx, c, d, 0.1 * d * ((t - 3.63) * 0.25).sin());
    let mut w = World::default();
    scene(&mut w, eye.at, &said, t, &SPRING_PLOT, false);
    words(&mut w, &said, t, true);
    boy_at(&mut w, c, d, t);
    // (The glint: a star of light in the bushes ahead from the ninth word on.)
    let g = now.since(9, n);
    if g >= 0.0 {
        let on = smooth(g / 0.3) * (0.7 + 0.3 * (g * 14.0).sin());
        let at = [c[0] + 0.35 * d, 1.8, c[2] + 14.0];
        bush(&mut w, [at[0], at[2]], 4, LEAF);
        w.speck(at, 0.04 * d, [255, 255, 255], on, true);
        w.speck(at, 0.02 * d, [255, 240, 200], on, true);
        w.glows.push((at, 0.3 * d, [255, 230, 170], 0.5 * on));
    }
    flutter(&mut w, c, d, t);
    fairy_at(&mut w, c, d, t, 1.0);
    petals(&mut w, c, t, [255, 214, 226]);
    w.glows.push((add(c, [40.0, 22.0, 120.0]), 90.0, [255, 190, 120], 0.35));
    draw(cx, &w, &eye, &SUNRISE, &STILL_WORLD);
    shafts(cx, t, [255, 224, 170], 0.8);
    vignette(cx, 0.3);
}

/// Line 1: he follows the glint into a birch wood, the words built among the trunks; her light
/// shows between the trees ahead, now near, now far.
pub(super) fn glint(cx: &mut Cx, now: &Now) {
    let (t, n) = (now.t, 9);
    let said = said_row(now, n, &|k| if k % 2 == 0 { GOLD_WORD } else { ROSE_WORD });
    let (c, d) = rig(&said, t);
    let eye = lens(cx, c, d, 0.08 * d * ((t - 11.24) * 0.3).sin());
    let mut w = World::default();
    scene(&mut w, eye.at, &said, t, &WOOD_PLOT, false);
    // (Slender birches close behind and before the words, their crowns high.)
    for (x, z, k) in scatter([eye.at[0] - 60.0, eye.at[0] + 60.0], [-0.7 * d, 30.0], 7.0, 741) {
        if rnd(k, 742) < 0.45 && !lane(&said, x, z, 7.0) && z > eye.at[2] + 5.0 {
            canopy(&mut w, [x, z], k, (BIRCH_LOG, SPRING), 1.2 + 0.5 * rnd(k, 743));
        }
    }
    words(&mut w, &said, t, true);
    boy_at(&mut w, c, d, t);
    fairy_at(&mut w, c, d, t, 1.0);
    flutter(&mut w, c, d, t);
    for k in 0..40 {
        let s = (t * 0.12 + rnd(k, 750)).fract();
        w.speck([eye.at[0] - 40.0 + 80.0 * rnd(k, 751), 14.0 * (1.0 - s), eye.at[2] + 8.0 + 40.0 * rnd(k, 752)], 0.18, [255, 246, 200], 0.6, true);
    }
    w.glows.push((add(c, [10.0, 20.0, 30.0]), 50.0, [255, 232, 170], 0.3));
    draw(cx, &w, &eye, &WOOD, &STILL_WORLD);
    shafts(cx, t, [255, 244, 190], 0.9);
    vignette(cx, 0.4);
}

/// Line 2: a brook at dusk. The words float on its water between lily pads, fireflies blinking over
/// the banks, her light hovering above the water and shining in it.
pub(super) fn brook(cx: &mut Cx, now: &Now) {
    let (t, n) = (now.t, 8);
    let said = said_row(now, n, &|k| if k % 2 == 0 { GOLD_WORD } else { ROSE_WORD });
    let (c, d) = rig(&said, t);
    let eye = lens(cx, c, d, 0.1 * d * ((t - 18.95) * 0.2).sin());
    let mut w = World::default();
    scene(&mut w, eye.at, &said, t, &DUSK_PLOT, true);
    // (Lily pads and their flowers on the water; reeds on the banks.)
    for (x, z, k) in scatter([eye.at[0] - 50.0, eye.at[0] + 50.0], [-10.0, 15.0], 3.2, 765) {
        let near = -(10.0 + 2.0 * (x * 0.07).sin());
        if z > near + 1.5 && z < 15.0 + 2.5 * (x * 0.08 + 1.0).sin() - 1.5 && !lane(&said, x, z, 1.0) {
            let bob = 0.04 * (t * 1.2 + k as f32).sin();
            w.boxed([x, 0.05 + bob, z], [1.6, 0.12, 1.6], PAD, false);
            if k % 3 == 0 {
                w.sprite([x + 0.6, 0.17 + bob, z + 0.6], 0.16, &FLOWER, &MEADOW);
            }
        }
    }
    words(&mut w, &said, t, false);
    for s in said.iter().filter(|s| s.from <= t) {
        w.glows.push((add(s.foot, [0.0, 0.5, -1.0]), s.cut.wide * 0.6 + 3.0, [250, 190, 200], 0.14));
    }
    for k in 0..40 {
        let s = t * (0.3 + 0.3 * rnd(k, 711)) + 9.0 * rnd(k, 712);
        let p = [c[0] + (rnd(k, 713) - 0.5) * 70.0 + 2.0 * s.sin(), 0.8 + 3.0 * rnd(k, 714) + 0.6 * (s * 1.7).sin(), c[2] + (rnd(k, 715) - 0.6) * d * 1.2 + 2.0 * s.cos()];
        let on = (0.5 + 0.5 * (t * (1.0 + rnd(k, 716)) + 6.0 * rnd(k, 717)).sin()).powi(2);
        w.speck(p, 0.2, FIREFLY, on, true);
        w.glows.push((p, 2.2, FIREFLY, 0.2 * on));
    }
    fairy_at(&mut w, c, d, t, 1.0);
    w.glows.push(([c[0] + 0.3 * d, 0.2, c[2] - 0.32 * d], 0.3 * d, HER, 0.35));
    w.glows.push((add(c, [-30.0, 10.0, 130.0]), 100.0, [255, 150, 120], 0.35));
    draw(cx, &w, &eye, &DUSK, &STILL_WORLD);
    vignette(cx, 0.45);
}

/// One floating island of blocks, `r` across: grass on top, earth and stone tapering below, a few
/// trees and flowers; it bobs a little.
fn island(w: &mut World, at: V3, r: i32, t: f32, n: usize) {
    let at = add(at, [0.0, 0.5 * (t * 0.6 + n as f32 * 2.0).sin(), 0.0]);
    let (ax, ay, az) = (at[0].round() as i32, at[1].round() as i32, at[2].round() as i32);
    for k in 0..=r.min(5) {
        let m = r - k - (k > 1) as i32;
        for (dx, dz) in (-m..=m).flat_map(|dx| (-m..=m).map(move |dz| (dx, dz))) {
            if dx * dx + dz * dz <= m * m + m && (k < 2 || rnd(n ^ hash(dx + 40 * k, dz), 771) < 0.8) {
                w.put([ax + dx, ay - k, az + dz], match k {
                    0 => GRASS,
                    1 => DIRT,
                    _ => STONE,
                });
            }
        }
    }
    for (dx, dz) in [(-1, 1), (1, -1), (0, 0)] {
        if rnd(n + (dx + 3 * dz + 9) as usize, 772) < 0.5 {
            w.tree([ax + dx * (r / 2), ay + 1, az + dz * (r / 2)], 3, BIRCH_LOG, if n % 2 == 0 { BLOSSOM } else { LEAF }, n);
        }
    }
    for k in 0..4 {
        w.sprite([at[0] + (rnd(n + k, 773) - 0.5) * r as f32, at[1] + 1.0, at[2] + (rnd(n + k, 774) - 0.5) * r as f32], 0.16, &FLOWER, &MEADOW);
    }
}

/// A waterfall falling `drop` blocks from `rim`, a thin sheet of water in short boxes with a mist
/// at its foot and a glow.
fn waterfall(w: &mut World, rim: V3, drop: f32, t: f32, n: usize) {
    for j in 0..(drop / 0.8) as usize {
        let y = rim[1] - 1.0 - j as f32 * 0.8;
        let sway = 0.25 * ((j as f32) * 0.5 - t * 8.0).sin();
        w.boxed([rim[0] + sway, y, rim[2]], [2.4, 0.9, 1.4], WATER, false);
        if j % 4 == 0 {
            w.speck([rim[0] + 3.0 * rnd(j + n, 785) - 0.5, y, rim[2] - 1.5], 0.35, [236, 246, 255], 0.6, true);
        }
    }
    for k in 0..16 {
        let s = (t * 0.5 + rnd(k + n, 791)).fract();
        let a = rnd(k + n, 792) * TAU;
        w.speck([rim[0] + a.cos() * (2.0 + 5.0 * s), rim[1] - drop + 5.0 * s, rim[2] + a.sin() * (2.0 + 5.0 * s) - 1.0], 2.4, [255, 255, 255], 0.2 * (1.0 - s), true);
    }
    w.glows.push(([rim[0], rim[1] - drop, rim[2] - 1.0], 14.0, [240, 246, 255], 0.35));
}

/// Line 3: islands of blocks floating in deep colours, waterfalls falling from them into mist;
/// the words are built of cloud, one after another, and float among them, the camera moving on.
pub(super) fn dream(cx: &mut Cx, now: &Now) {
    let (t, n) = (now.t, 9);
    let slow = t - 26.29;
    let mut said = said_row(now, n, &|_| CLOUD_WORD);
    for s in &mut said {
        s.foot[1] += 2.0 * (t * 0.7 + s.foot[0] * 0.1).sin();
    }
    let (c, d) = rig(&said, t);
    let a = 0.25 * (slow * 0.2).sin();
    let eye = Eye::new(cx, [c[0] + d * a, c[1] + 1.0 + 0.04 * d, c[2] - d * a.cos()], add(c, [0.0, 0.1 * d, 0.0]), 0.03 * (slow * 0.5).sin());
    let mut w = World::default();
    // (Islands high and low about the words; the same wherever the eye goes.)
    let mut falls = 0;
    for (x, z, k) in scatter([eye.at[0] - 90.0, eye.at[0] + 90.0], [-0.6 * d, 90.0], 22.0, 781) {
        let y = -8.0 + 26.0 * rnd(k, 783);
        let ahead = z < 6.0 && lane(&said, x, z, 20.0);
        if (z > 6.0 || y > 12.0 || y < -4.0) && !ahead && rnd(k, 782) < 0.75 {
            let r = 3 + (rnd(k, 784) * 4.0) as i32;
            island(&mut w, [x, y, z], r, t, k);
            if falls < 5 && k % 3 == 0 && z > 4.0 {
                waterfall(&mut w, [x + r as f32 * 0.7, y - 1.0, z], 20.0 + 12.0 * rnd(k, 785), t, k);
                falls += 1;
            }
        }
    }
    // (Clouds of blocks drifting between.)
    for (x, z, k) in scatter([eye.at[0] - 110.0, eye.at[0] + 110.0], [-0.5 * d, 110.0], 19.0, 786) {
        if (z < 8.0 && lane(&said, x, z, 14.0)) || rnd(k, 790) < 0.3 {
            continue;
        }
        let first = w.cubes.len();
        let y = -14.0 + 34.0 * rnd(k, 787) + 1.5 * (t * 0.3 + k as f32).sin();
        w.boxed([x + t, y, z], [9.0 + 12.0 * rnd(k, 788), 2.5, 5.0 + 8.0 * rnd(k, 789)], CLOUD_SLAB, false);
        for cube in &mut w.cubes[first..] {
            cube.alpha = 0.85;
            cube.rises = false;
        }
    }
    words(&mut w, &said, t, false);
    for s in said.iter().filter(|s| s.from <= t) {
        w.glows.push((add(s.middle(), [0.0, 0.0, -1.0]), s.cut.wide * 0.6 + 4.0, [255, 236, 246], 0.12));
    }
    fairy_at(&mut w, c, d, t, 1.0);
    sparks(&mut w, c, t, 40, 40.0);
    w.glows.push((add(c, [-30.0, 20.0, 160.0]), 110.0, [255, 190, 190], 0.4));
    draw(cx, &w, &eye, &HEIGHTS, &STILL_WORLD);
    shafts(cx, t, [255, 244, 255], 0.9);
    vignette(cx, 0.2);
}

/// Where the words of one row stand (across, units from the middle) when they are `ws` wide each,
/// the row centred on the screen.
fn row_at(ws: &[f32], gap: f32) -> Vec<f32> {
    let all: f32 = ws.iter().sum::<f32>() + gap * ws.len().saturating_sub(1) as f32;
    let mut x = -all / 2.0;
    ws.iter()
        .map(|w| {
            x += w + gap;
            x - w / 2.0 - gap
        })
        .collect()
}

/// Line 4: she close and glowing, winged, above him; he looks up at her from below, his face lit
/// by her. The words shine over it in a glowing serif, each row centred as far as it is sung.
pub(super) fn glow(cx: &mut Cx, now: &Now) {
    let (t, n) = (now.t, 7);
    let slow = (t - 33.53).min(4.0);
    let her = [2.7, 2.7 + 0.2 * (t * 1.2).sin(), 1.0];
    let boy = [-1.3, 0.0, 0.0];
    let eye = Eye::new(cx, [0.4 - 0.25 * slow, 1.4, -5.6 + 0.3 * slow], [0.7, 2.0, 0.0], 0.02 * (slow * 0.7).sin());
    let mut w = World::default();
    let open = [Said { cut: cut("garden"), from: 0.0, foot: [0.0; 3], block: GOLD_WORD }];
    scene(&mut w, eye.at, &open, t, &DUSK_PLOT, false);
    let look = Pose { head: [-0.2, -0.28], arms: [[0.0, 0.1], [0.0, 0.1]], legs: [0.0; 2] };
    figure(&mut w, Who::Boy, boy, [yaw_to([0.5, 0.0, -1.0]), 0.0, 0.0], 1.0, &look, 1.0);
    w.glows.push((add(boy, [1.2, 1.9, -0.8]), 3.6, HER, 0.5));
    her_light(&mut w, her, yaw_to([-0.5, 0.0, -1.0]), t, 1.1, 9.0);
    sparks(&mut w, her, t, 30, 3.0);
    petals(&mut w, her, t, [255, 214, 236]);
    draw(cx, &w, &eye, &EVENING, &STILL_WORLD);
    // (The words, each as it is sung, in two rows of glowing serif across the sky.)
    let size = 108.0;
    let gap = 0.34 * size;
    let shown: Vec<usize> = (0..n).filter(|&k| k == 0 || !now.word(k, n).zip(now.word(k - 1, n)).is_some_and(|(a, b)| std::ptr::eq(a, b))).collect();
    let split = shown.len().div_ceil(2);
    for (row, ks) in [&shown[..split], &shown[split..]].into_iter().enumerate() {
        let sung: Vec<usize> = ks.iter().copied().filter(|&k| now.since(k, n) >= 0.0).collect();
        let Some(&last) = sung.last() else { continue };
        let wide: Vec<f32> = sung.iter().map(|&k| text(Face::Serif, now.text(k, n)).width * size).collect();
        // (A new word moves the others aside as it comes, so that the row stays centred.)
        let now_at = row_at(&wide, gap);
        let before = row_at(&wide[..wide.len() - 1], gap);
        let a = smooth(now.since(last, n) / 0.3);
        for (i, &k) in sung.iter().enumerate() {
            let x = if i + 1 < sung.len() { mix(before[i], now_at[i], a) } else { now_at[i] };
            let fade = if i + 1 < sung.len() { 1.0 } else { a };
            let at = vec2(x, -400.0 + row as f32 * 150.0 + 6.0 * (t * 1.3 + k as f32).sin());
            glowing(cx, Face::Serif, now.text(k, n), at + vec2(0.0, 16.0 * (1.0 - fade)), size, holo::a(Color32::from_rgb(255, 250, 236), fade), holo::a(Color32::from_rgb(255, 196, 230), 0.9 * fade));
        }
    }
    vignette(cx, 0.4);
}

/// Line 5: sparks whirl round her and flowers bloom in a wave across the meadow from where she
/// hovers; the magic word (the third) stands in glowing amethyst blocks, the rest in wood.
pub(super) fn magic(cx: &mut Cx, now: &Now) {
    let (t, n) = (now.t, 5);
    let slow = t - 37.11;
    let said = said_row(now, n, &|k| if k == 2 { SPELL } else { GOLD_WORD });
    let (c, d) = rig(&said, t);
    let eye = lens(cx, c, d, 0.1 * d * slow.sin());
    let mut w = World::default();
    scene(&mut w, eye.at, &said, t, &SPRING_PLOT, false);
    // (The bloom: a wave spreading from her; each flower grows as it passes.)
    let wave = 8.0 + 26.0 * slow.max(0.0);
    let thin = (d / 60.0).max(1.0);
    for (x, z, k) in scatter([c[0] - 0.9 * d, c[0] + 0.9 * d], [c[2] - 0.8 * d, c[2] + 40.0], 2.4 * thin, 791) {
        let r = ((x - c[0]).powi(2) + (z - c[2] + 4.0).powi(2)).sqrt();
        let grow = smooth((wave - r) / 6.0);
        if grow > 0.0 && !lane(&said, x, z, 3.0) {
            w.sprite([x, 0.0, z], 0.3 * grow * thin, BLOOM_KINDS[k % 6], &MEADOW);
            if r > wave - 6.0 {
                w.speck([x, 1.0 + 2.0 * grow, z], 0.25, [255, 232, 255], 1.0 - grow, true);
            }
        }
    }
    words(&mut w, &said, t, true);
    let spell = now.since(2, n);
    if spell >= 0.0 {
        w.glows.push((add(said[2.min(said.len() - 1)].middle(), [0.0, 0.0, -2.0]), 24.0, [200, 150, 255], 0.5 * smooth(spell / 0.3)));
    }
    let her = [c[0] + 0.28 * d, c[1] + 0.2 * d, c[2] - 0.3 * d];
    her_light(&mut w, her, 0.0, t, 0.07 * d, 0.5 * d);
    // (Sparks whirling about her in rings that widen as they rise.)
    for k in 0..48 {
        let up = (t * 0.35 + rnd(k, 801)).fract();
        let a = t * (1.5 + rnd(k, 802)) + rnd(k, 803) * TAU;
        let r = 0.05 * d + 0.3 * d * up * up + 0.04 * d * rnd(k, 804);
        let col = if k % 3 == 0 { [214, 172, 255] } else { [255, 244, 214] };
        w.speck(add(her, [a.cos() * r, -0.25 * d + 0.45 * d * up, a.sin() * r * 0.8]), 0.012 * d + 0.1, col, (1.0 - up).sqrt(), true);
    }
    flutter(&mut w, c, d, t);
    draw(cx, &w, &eye, &SUNRISE, &STILL_WORLD);
    shafts(cx, t, [255, 224, 220], 0.6);
    vignette(cx, 0.3);
}
