//! Fairy's film: the village, the book, the page and the spell.

use super::*;

// ---------------------------------------------------------------------------------- blocks ----

const DESK: Block = one([108, 60, 36], 0.2);
const DESK_DARK: Block = made([72, 40, 26], 0.16, Pattern::Planks);
const GOLD: Block = one([240, 188, 64], 0.12);
const LEATHER: Block = made([150, 92, 40], 0.16, Pattern::Planks);
const SHEETS: Block = made([238, 230, 208], 0.07, Pattern::Planks);
const LEAF_PAGE: Block = one([246, 240, 222], 0.04);
const LINE: Block = one([186, 170, 146], 0.0);
const RED_WAX: Block = one([226, 72, 62], 0.06);
const INKWELL: Block = one([30, 36, 92], 0.1);
const RIBBON: Block = one([206, 40, 52], 0.06);
/// Green of the pop-up's trees.
const MISTY_LEAF: Block = made([132, 172, 136], 0.2, Pattern::Leaves);
const MISTY_LEAF_LIGHT: Block = made([166, 198, 164], 0.2, Pattern::Leaves);
const MIST_WALL: Block = made([240, 236, 226], 0.1, Pattern::Fine);
const MISTY_BARK: Block = made([150, 146, 130], 0.2, Pattern::Log);
const MIST: Block = Block { top: [244, 248, 246], side: [226, 234, 232], low: [196, 208, 210], rim: None, grain: 0.04, pattern: Pattern::Fine, lit: true };
const TERRA: Block = made([214, 108, 52], 0.18, Pattern::Planks);
const THATCH_LILAC: Block = made([176, 140, 204], 0.18, Pattern::Planks);
const WINDOW: Block = light([255, 214, 128]);
const TIMBER: Block = made([88, 56, 36], 0.2, Pattern::Log);
const COBBLE: Block = made([150, 150, 154], 0.24, Pattern::Stone);
const COBBLE_DARK: Block = made([112, 114, 122], 0.24, Pattern::Stone);
const MOSS_COBBLE: Block = Block { rim: Some([96, 150, 70]), ..made([132, 136, 134], 0.2, Pattern::Stone) };
const PLASTER: Block = made([238, 228, 204], 0.12, Pattern::Fine);
const SLATE_TEAL: Block = made([44, 140, 136], 0.16, Pattern::Planks);
const MUSH_RED: Block = made([214, 46, 44], 0.14, Pattern::Fine);
const MUSH_DOT: Block = one([252, 246, 238], 0.04);
const GOLD_VINE: Block = one([226, 196, 74], 0.16);
const MEADOW: Block = Block { top: [104, 184, 70], side: [134, 96, 64], low: [134, 96, 64], rim: Some([104, 184, 70]), grain: 0.22, pattern: Pattern::Fine, lit: false };
const SHEETS_TOP: Block = one([240, 234, 214], 0.04);
const PAGE_LOW: Block = one([214, 204, 180], 0.05);
const PAGE_DEEP: Block = one([184, 172, 148], 0.05);
const SHELL_DARK: Block = made([88, 70, 128], 0.2, Pattern::Stone);
const VIOLET_ROCK: Block = made([60, 44, 96], 0.22, Pattern::Stone);
const SHELL_LIGHT: Block = made([128, 104, 176], 0.22, Pattern::Stone);
const VIOLET_GLOW: Block = light([196, 150, 255]);
const BLUE_PANEL: Block = made([62, 92, 190], 0.2, Pattern::Cut);
const LETTER_STONE: Block = made([220, 220, 228], 0.05, Pattern::Cut);
const GREY_BLOCK: Block = Block { lit: true, ..made([176, 178, 188], 0.08, Pattern::Cut) };

/// The library by candlelight.
const LIBRARY: Air = Air { sky: [[120, 170, 232], [255, 232, 188]], haze: [60, 38, 24], fades: [110.0, 300.0], light: [1.0, 0.9, 0.74], stars: false, moon: false };

/// A village in the morning under a great tree: green and gold haze.
const VILLAGE: Air = Air { sky: [[120, 176, 104], [238, 236, 170]], haze: [206, 222, 164], fades: [30.0, 150.0], light: [1.0, 0.96, 0.82], stars: false, moon: false };

/// The space under the page: violet dusk.
const VIOLET: Air = Air { sky: [[26, 14, 56], [92, 52, 150]], haze: [58, 32, 104], fades: [70.0, 190.0], light: [1.0, 0.92, 0.8], stars: true, moon: false };

/// Where a point stands on the screen (units from its middle) and how many units a block is
/// there.
fn onscreen(cx: &Cx, eye: &Eye, p: V3) -> Option<(Vec2, f32)> {
    let (at, z) = eye.see(p)?;
    Some(((at - cx.mid) / cx.u, eye.lens / z / cx.u))
}

/// `words` in gold with a lit top and a dark foot, standing out of the page: its sides drawn back
/// along `back`, then its face.
fn gold_serif(cx: &mut Cx, words: &str, at: Vec2, size: f32, back: Vec2) {
    let paint = |v: Vec2| holo::mix(Color32::from_rgb(255, 242, 170), Color32::from_rgb(204, 132, 34), smooth(v.y + 0.4) * 0.9 + 0.1 * (v.x * 9.0).sin());
    let steps = (back.length() * cx.u / 1.5).clamp(2.0, 20.0) as usize;
    for k in (1..=steps).rev() {
        let x = k as f32 / steps as f32;
        let c = holo::mix(Color32::from_rgb(150, 90, 24), Color32::from_rgb(70, 40, 12), x);
        painted(cx, Face::Serif, words, at + back * x, size, 0.0, move |_| c);
    }
    painted(cx, Face::Serif, words, at, size, 0.0, paint);
}

// ------------------------------------------------------------------------------- library ----

/// One candle: wax `high` blocks tall with a flame and its glow.
fn candle(w: &mut World, at: V3, high: f32, t: f32, n: usize) {
    let flicker = 0.25 * (t * (9.0 + n as f32) + n as f32).sin() * (t * 5.3).cos();
    w.boxed(at, [2.0, high, 2.0], RED_WAX, false);
    w.boxed(add(at, [0.0, high, 0.0]), [2.0, 0.3, 2.0], WAX, false);
    w.boxed(add(at, [0.5, high + 0.3, 0.5]), [1.0, 2.0 + flicker, 1.0], FLAME, false);
    w.glows.push((add(at, [1.0, high + 1.8, 1.0]), 26.0, [255, 190, 110], 0.34 + 0.08 * flicker));
}

/// The desk, its shelves behind, candles, books, the inkwell and quill, a lantern, an apple: all
/// about a book that lies at the origin, its top at height 2.6.
fn library(w: &mut World, t: f32, hollow: bool) {
    if hollow {
        // (A hollow under the book, so that what lies under its page can be seen through it.)
        for (at, size) in [([-190.0, -4.0, -120.0], [150.0, 4.0, 200.0]), ([40.0, -4.0, -120.0], [150.0, 4.0, 200.0]), ([-40.0, -4.0, -120.0], [80.0, 4.0, 90.0]), ([-40.0, -4.0, 30.0], [80.0, 4.0, 50.0])] {
            w.boxed(at, size, DESK, true);
        }
    } else {
        w.boxed([-190.0, -4.0, -120.0], [380.0, 4.0, 200.0], DESK, true);
    }
    // (Planks of the desk, a darker seam between the boards.)
    for k in 0..16 {
        w.boxed([-190.0, -0.02, -120.0 + 12.5 * k as f32], [380.0, 0.04, 0.3], DESK_DARK, true);
    }
    // (Shelves along the back: boards, and rows of spines of every colour and height; the window's recess is left bare above the lowest row.)
    for row in 0..5 {
        let y = -0.5 + 14.0 * row as f32;
        let mut x: f32 = -146.0;
        let gap = WINDOW_HALF + 3.0;
        for side in [-1.0f32, 1.0] {
            w.boxed([if side < 0.0 { -150.0 } else { gap }, y, 42.0], [150.0 - gap, 1.0, 8.0], DESK_DARK, false);
        }
        while x < 146.0 {
            let n = hash(x as i32, row);
            if x.abs() < gap {
                x += 2.6;
                continue;
            }
            let (wide, tall) = (2.4 + 2.0 * rnd(n, 104), 8.5 + 3.5 * rnd(n, 105));
            w.boxed([x, y + 0.5, 42.5], [wide, tall, 6.5], SPINES[n % SPINES.len()], false);
            if rnd(n, 106) < 0.5 {
                w.boxed([x + 0.2, y + 0.5 + tall * 0.55, 42.4], [wide - 0.4, 0.6, 0.2], GOLD, false);
            }
            x += wide + 0.2;
        }
    }
    // (Candles in a bunch at the left, the flames dancing; books stacked beside them.)
    for (k, (at, high)) in [([-60.0, 0.0, 20.0], 10.0), ([-56.0, 0.0, 17.0], 6.5), ([-63.0, 0.0, 15.0], 8.0)].into_iter().enumerate() {
        candle(w, at, high, t, k);
    }
    for (k, (at, size)) in [([-70.0, 0.0, -2.0], [16.0, 3.0, 11.0]), ([-69.0, 3.0, -1.5], [14.0, 2.6, 10.0]), ([-71.0, 5.6, -2.0], [15.0, 2.2, 10.0])].into_iter().enumerate() {
        w.boxed(at, size, SPINES[k * 2 % 5], false);
        w.boxed(add(at, [0.3, 0.3, size[2] - 0.2]), [size[0] - 0.6, size[1] - 0.6, 0.4], SHEETS, false);
    }
    // (At the right: an inkwell with a great white feather, and a lantern lit.)
    w.boxed([56.0, 0.0, 12.0], [6.0, 5.0, 6.0], INKWELL, false);
    w.sprite([59.0, 4.0, 14.5], 1.0, &QUILL_FEATHER, &QUILL);
    w.boxed([66.0, 0.0, 26.0], [5.0, 1.0, 5.0], DESK_DARK, false);
    w.boxed([66.8, 1.0, 26.8], [3.4, 5.0, 3.4], WINDOW, false);
    for (dx, dz) in [(66.5, 26.5), (69.5, 26.5), (66.5, 29.5), (69.5, 29.5)] {
        w.boxed([dx, 1.0, dz], [1.0, 5.0, 1.0], TIMBER, false);
    }
    w.glows.push(([68.5, 4.0, 28.5], 30.0, [255, 206, 130], 0.3));
    // (An apple and a love letter in front.)
    w.boxed([-56.0, 0.0, -34.0], [3.0, 3.0, 3.0], HEART, false);
    w.boxed([-55.0, 3.0, -33.0], [1.0, 0.8, 1.0], BARK, false);
    w.boxed([-72.0, 0.0, -30.0], [12.0, 0.1, 16.0], PAGE, false);
    w.sprite([-66.0, 0.2, -23.0], 0.5, &LITTLE_HEART, &BLOOMS);
    // (Two more candles by the window's light, at the far right and far left of the desk.)
    candle(w, [40.0, 0.0, 34.0], 7.0, t, 3);
    candle(w, [-100.0, 0.0, 30.0], 9.0, t, 4);
    window(w, !hollow);
    dust(w, t);
}

/// The book itself: its covers, the two stacks of leaves with their edges, the pages with their
/// printed lines, gold corners, its spine and the red ribbon.
fn open_book(w: &mut World) {
    w.boxed([-35.0, 0.0, -23.0], [70.0, 1.2, 46.0], LEATHER, true);
    w.boxed([-35.0, 0.0, -23.0], [70.0, 0.3, 46.0], GOLD, true);
    for x in [-32.0, 0.0] {
        w.boxed([x, 1.2, -20.0], [32.0, 1.2, 40.0], SHEETS, true);
        w.boxed([x, 2.4, -20.0], [32.0, 0.2, 40.0], LEAF_PAGE, true);
    }
    for (right, x) in [(false, -32.0), (true, 0.0)] {
        for (z, from, to) in print_lines(right) {
            w.boxed([x + from, 2.6, z], [to - from, 0.05, 0.35], LINE, true);
        }
    }
    for x in [-37.0, 33.0] {
        w.boxed([x, 0.0, -25.0], [4.0, 2.4, 4.0], GOLD, false);
    }
    w.boxed([-4.0, 1.2, -23.6], [8.0, 1.4, 0.6], GOLD, false);
    w.boxed([-0.6, 0.0, -34.0], [1.4, 0.3, 11.0], RIBBON, false);
}

/// The printed lines of a page: where each lies across (blocks from the page's left edge) and
/// where it begins and ends along it, rows three blocks apart, broken in words, with a margin.
fn print_lines(right: bool) -> Vec<(f32, f32, f32)> {
    let mut lines = Vec::new();
    for row in 0..12 {
        let z = -17.0 + 3.0 * row as f32;
        let mut x = if right { 3.0 } else { 2.0 };
        while x < 28.0 {
            let n = hash(row + 20 * i32::from(right), x as i32);
            let wide = 2.0 + 4.0 * rnd(n, 87);
            if rnd(n, 88) > 0.15 {
                lines.push((z, x, (x + wide).min(if right { 29.0 } else { 28.0 })));
            }
            x += wide + 1.0;
        }
    }
    lines
}

// ------------------------------------------------------------------------------------ book ----

/// A puff of cloud: tiers narrowing as they rise, `r` wide at its foot, its tiers shifted a little
/// off each other so it is lumpy.
fn puff(w: &mut World, [x, y, z]: V3, r: f32, tiers: usize, n: usize) {
    for k in 0..tiers {
        let side = 2.0 * r * (1.0 - 0.16 * k as f32) - 1.5 * rnd(n + k, 324);
        let (dx, dz) = (3.0 * (rnd(n + k, 325) - 0.5), 3.0 * (rnd(n + k, 326) - 0.5));
        w.boxed([x - side / 2.0 + dx, y + 1.8 * k as f32, z - side / 2.0 * 0.8 + dz], [side, 1.9, side * 0.8], MIST, false);
    }
}

/// A pop-up of a village of cloud rising out of the pages in white mist: banks of cloud puffs,
/// round green trees on them at either side, small houses between, a tiny pink heart over it all.
fn pop_up_village(w: &mut World, t: f32) {
    let first = w.cubes.len();
    for k in 0..44 {
        let (x, z) = (-28.0 + 56.0 * rnd(k, 320), -10.0 + 30.0 * rnd(k, 321));
        puff(w, [x, 2.6, z], 3.5 + 3.5 * rnd(k, 322), 1 + ((1.0 + 2.0 * (1.0 - x.abs() / 30.0)) * rnd(k, 323)) as usize, k);
    }
    for (x, z, high, r, n) in [(-19.0, 3.0, 17.0, 10.5, 1), (20.0, 2.0, 18.0, 11.0, 2), (-8.0, 10.0, 15.0, 8.5, 3), (9.0, 11.0, 14.0, 8.0, 4), (-27.0, 9.0, 12.0, 7.5, 5), (27.0, 8.0, 13.0, 8.0, 6), (0.0, 15.0, 17.0, 9.0, 7), (-13.0, -3.0, 9.0, 6.5, 8), (14.0, -3.0, 9.0, 6.5, 9)] {
        w.boxed([x - 1.0, 2.6, z - 1.0], [2.0, high, 2.0], MISTY_BARK, false);
        // (A crown in tiers, round as a cloud: wide in the middle, narrow at the top and foot.)
        for (k, shrink) in [4.0, 1.5, 0.0, 0.5, 2.0, 4.5].into_iter().enumerate() {
            let side = 2.0 * (r - shrink) - 2.0 * rnd(n + k, 324);
            w.boxed([x - side / 2.0, 2.6 + high - 3.0 + 2.2 * k as f32, z - side / 2.0], [side, 2.2, side], if k % 3 == 1 { MISTY_LEAF_LIGHT } else { MISTY_LEAF }, false);
        }
    }
    for (x, z, n) in [(-9.0, -3.0, 0), (-2.0, -5.0, 1), (6.0, -3.0, 2), (-4.0, 4.0, 3), (3.0, 5.0, 1)] {
        w.boxed([x - 2.0, 4.6, z - 2.0], [4.0, 3.0, 4.0], MIST_WALL, false);
        w.boxed([x - 2.6, 7.6, z - 2.6], [5.2, 1.0, 5.2], if n % 2 == 0 { TERRA } else { THATCH_LILAC }, false);
        w.boxed([x - 1.8, 8.6, z - 1.8], [3.6, 1.0, 3.6], if n % 2 == 0 { TERRA } else { THATCH_LILAC }, false);
    }
    for cube in &mut w.cubes[first..] {
        cube.alpha = 0.92;
        cube.rises = false;
    }
    w.sprite([0.0, 13.0 + 0.4 * (t * 2.0).sin(), 2.0], 0.5, &LITTLE_HEART, &BLOOMS);
    w.glows.push(([0.0, 14.0, 1.0], 14.0, [255, 150, 190], 0.3));
}

/// The second half of the line: the village's mist clears from a pop-up book on a desk, and its
/// last words rise out of it in gold.
fn on_the_desk(cx: &mut Cx, now: &Now) {
    let (t, s) = (now.t, now.since(3, 6));
    let sway = (t * 0.5).sin();
    // (Low and close to the page at first, then up and back to see the whole of it.)
    let up = smooth(s / 1.4);
    let eye = Eye::new(cx, [3.0 * sway, mix(22.0, 52.0, up), mix(-48.0, -54.0, up)], [0.0, mix(6.0, 2.0, up), 6.0], 0.03 * sway);
    let mut w = World::default();
    library(&mut w, t, false);
    open_book(&mut w);
    pop_up_village(&mut w, t);
    for k in 0..28 {
        let a = t * 0.3 + rnd(k, 330) * TAU;
        w.speck([30.0 * rnd(k, 331) * a.cos(), 6.0 + 24.0 * rnd(k, 332) + 2.0 * (t + k as f32).sin(), 20.0 * rnd(k, 333) * a.sin()], 0.2, [255, 226, 160], 0.7, true);
    }
    // (The word `of`: letters of stone standing in the mist at first.)
    let of = cut(now.text(3, 6));
    let ways = [[0.5, 0.0, 0.0], [0.0, 0.42, -0.2], [0.0, 0.2, 0.42]];
    w.cells(&of.cells, [0.0, 12.0, -2.0], ways, 1.0, &|_| LETTER_STONE, &|[x, _]| ([0.0, 3.0 * (1.0 - spring(s - 0.016 * x.abs() as f32, 0.3, 0.7)), 0.0], smooth(s / 0.1) * (1.0 - smooth((s - 0.7) / 0.3))));
    draw(cx, &w, &eye, &LIBRARY, &STILL_WORLD);
    // (The mist of the village clearing.)
    wash(cx, holo::a(Color32::from_rgb(236, 244, 238), 0.8 * (1.0 - smooth(s / 0.45))));
    // (`a` and `book`: gold serif rising out of the pages, side by side above the book.)
    let widths: [f32; 2] = [4, 5].map(|k| text(Face::Serif, now.text(k, 6)).width);
    let gap = 0.6;
    let em = (40.0 / (widths[0] + widths[1] + gap)).clamp(4.0, 11.0);
    for (i, k) in [4, 5].into_iter().enumerate() {
        let since = now.since(k, 6);
        if since < 0.0 {
            continue;
        }
        let word = now.text(k, 6);
        let rise = spring(since, 0.5, 0.55);
        let x = (if i == 0 { -widths[1] - gap } else { widths[0] + gap }) * em * 0.5;
        if let Some((at, per)) = onscreen(cx, &eye, [x - 6.0, 3.0 * rise + 1.0, -13.0]) {
            gold_serif(cx, word, at, em * per, vec2(0.8, -1.4) * per * 0.6);
            if since < 0.9 {
                glowing(cx, Face::Serif, word, at, em * per, holo::a(Color32::from_rgb(255, 250, 220), 0.5 * (1.0 - since / 0.9)), holo::a(Color32::from_rgb(255, 220, 120), 0.5));
            }
        }
    }
    vignette(cx, 0.6);
}

// ----------------------------------------------------------------------------------- village ----

/// A house: its low corner `at`, its size `[wide, high, long]` (long along the street), plastered
/// and timbered, a stepped roof of `roof` along its length, windows lit and a flower box under
/// each on the wall that faces the street (`door_on_high`: the wall of its high x side), a chimney.
fn house(w: &mut World, at: V3, [wx, wy, wz]: V3, roof: Block, door_on_high: bool, n: usize) {
    let [x, y, z] = at;
    w.boxed(at, [wx, wy, wz], PLASTER, false);
    w.boxed([x - 0.2, y, z - 0.2], [wx + 0.4, 1.0, wz + 0.4], COBBLE, false);
    for dz in [0.0, wz / 2.0, wz - 0.8] {
        w.boxed([x - 0.1, y, z + dz], [wx + 0.2, wy, 0.8], TIMBER, false);
    }
    w.boxed([x - 0.1, y + wy / 2.0, z - 0.1], [wx + 0.2, 0.7, wz + 0.2], TIMBER, false);
    // (The roof: layers narrowing to a ridge, with an eave over the walls.)
    let layers = (wx / 2.0).ceil() as usize + 1;
    for j in 0..layers {
        let width = wx + 2.0 - 2.0 * j as f32;
        if width > 0.5 {
            w.boxed([x - 1.0 + j as f32, y + wy + j as f32, z - 1.0], [width, 1.0, wz + 2.0], roof, false);
        }
    }
    w.boxed([x + wx * 0.7, y + wy + 1.0, z + wz * 0.25], [1.2, layers as f32 + 2.0, 1.2], COBBLE_DARK, false);
    // (Windows with a lit pane, shutters of timber and flower boxes, on the street's wall.)
    let face = if door_on_high { x + wx } else { x - 0.5 };
    for (k, dz) in [wz * 0.2, wz * 0.62].into_iter().enumerate() {
        w.boxed([face - 0.2, y + wy * 0.45, z + dz - 0.3], [0.7, 2.4, 2.0], TIMBER, false);
        w.boxed([face - 0.05, y + wy * 0.45 + 0.5, z + dz + 0.1], [0.6, 1.5, 1.2], WINDOW, false);
        w.boxed([face - 0.3, y + wy * 0.45 - 0.7, z + dz - 0.3], [1.0, 0.7, 2.0], TIMBER, false);
        w.boxed([face - 0.3, y + wy * 0.45 - 0.2, z + dz - 0.3], [0.9, 0.5, 2.0], VINE, false);
        w.speck([face + 0.6, y + wy * 0.45 + 0.3, z + dz + 0.7], 0.4, [[255, 110, 160], [255, 220, 90], [250, 250, 255]][(n + k) % 3], 1.0, false);
        w.glows.push(([face + 1.0, y + wy * 0.45 + 1.2, z + dz + 0.7], 5.0, [255, 210, 130], 0.12));
    }
    w.boxed([face - 0.2, y, z + wz * 0.42 - 0.2], [0.6, 3.4, 1.6], TIMBER, false);
}

/// A mushroom house: a pale stalk and a round red cap spotted white, a lit window in its stalk.
fn mushroom(w: &mut World, [x, y, z]: V3, r: f32) {
    w.boxed([x - 1.5, y, z - 1.5], [3.0, r * 0.9, 3.0], PLASTER, false);
    w.boxed([x - 1.0, y + 1.0, z - 1.6], [1.2, 1.8, 0.3], WINDOW, false);
    for (k, (shrink, up)) in [(1.2, 0.0), (0.0, 1.0), (0.0, 2.0), (1.0, 3.0), (2.4, 4.0)].into_iter().enumerate() {
        let side = 2.0 * (r - shrink);
        w.boxed([x - side / 2.0, y + r * 0.9 + up, z - side / 2.0], [side, 1.0, side], MUSH_RED, false);
        if k % 2 == 1 {
            for d in 0..4 {
                let a = d as f32 * 1.57 + k as f32;
                w.boxed([x + (r - shrink) * a.cos() * 0.8 - 0.6, y + r * 0.9 + up + 0.9, z + (r - shrink) * a.sin() * 0.8 - 0.6], [1.2, 0.2, 1.2], MUSH_DOT, false);
            }
        }
    }
}

/// A tall tower of stone, its windows lit, under a conical roof of teal.
fn tower(w: &mut World, [x, y, z]: V3) {
    w.boxed([x, y, z], [6.0, 22.0, 6.0], COBBLE, false);
    for k in 0..4 {
        w.boxed([x + 5.8, y + 5.0 + 4.5 * k as f32, z + 2.2], [0.5, 1.8, 1.6], WINDOW, false);
        w.boxed([x + 5.7, y + 4.8 + 4.5 * k as f32, z + 1.9], [0.4, 0.4, 2.2], TIMBER, false);
    }
    w.boxed([x - 0.8, y + 22.0, z - 0.8], [7.6, 1.0, 7.6], TIMBER, false);
    for k in 0..5 {
        let side = 8.0 - 1.7 * k as f32;
        w.boxed([x + 3.0 - side / 2.0, y + 23.0 + k as f32, z + 3.0 - side / 2.0], [side, 1.0, side], SLATE_TEAL, false);
    }
}

/// A lamp post with a lit lantern.
fn lamp(w: &mut World, [x, y, z]: V3) {
    w.boxed([x, y, z], [0.6, 3.2, 0.6], TIMBER, false);
    w.boxed([x - 0.5, y + 3.2, z - 0.5], [1.6, 1.8, 1.6], WINDOW, false);
    w.boxed([x - 0.6, y + 5.0, z - 0.6], [1.8, 0.4, 1.8], TIMBER, false);
    w.glows.push(([x + 0.3, y + 4.0, z + 0.3], 8.0, [255, 210, 130], 0.2));
}

/// The canopy over the street: clumps of leaf blocks of every size, gaps between them that let
/// the light through, a lower, sparser tier, great trunks at the sides and vines hanging from it,
/// some with a lantern at their foot.
fn canopy(w: &mut World) {
    for (i, j) in (0..16).flat_map(|i| (0..18).map(move |j| (i, j))) {
        let n = hash(i, j);
        let (x, z) = (-44.0 + 5.6 * i as f32 + 2.0 * rnd(n, 350), -34.0 + 5.6 * j as f32 + 2.0 * rnd(n, 351));
        let gap = if x.abs() < 9.0 { 0.42 } else { 0.22 };
        if rnd(n, 352) < gap {
            continue;
        }
        let (side, tall) = (3.6 + 3.4 * rnd(n, 353), 2.0 + 2.4 * rnd(n, 354));
        let y = 21.0 + 5.0 * rnd(n, 355) + if x.abs() < 9.0 { 1.5 } else { 0.0 };
        let block = if rnd(n, 356) < 0.07 { BLOSSOM } else if n % 3 == 0 { LEAF } else { HEDGE };
        w.boxed([x, y, z], [side, tall, side], block, false);
        if rnd(n, 357) < 0.4 {
            // (A smaller clump riding on it, so the crown is lumpy and not a slab.)
            w.boxed([x + 0.8, y + tall, z + 0.7], [side * 0.55, 1.6, side * 0.6], if n % 2 == 0 { LEAF } else { HEDGE }, false);
        }
        if rnd(n, 358) < 0.55 {
            // (And a tuft hanging under it, with a vine or two that reach for the ground.)
            let drop = 3.0 + 9.0 * rnd(n, 359);
            w.boxed([x + side * 0.4, y - 1.2, z + side * 0.3], [side * 0.4, 1.4, side * 0.4], VINE, false);
            w.boxed([x + side * 0.5, y - drop, z + side * 0.4], [0.22, drop, 0.22], if n % 4 == 0 { GOLD_VINE } else { VINE }, false);
            for leaf in 0..(drop / 3.0) as usize {
                w.boxed([x + side * 0.5 - 0.4, y - 1.8 - 3.0 * leaf as f32, z + side * 0.4 - 0.4], [1.0, 0.5, 1.0], LEAF, false);
            }
            if n % 7 == 0 {
                w.boxed([x + side * 0.5 - 0.4, y - drop - 1.2, z + side * 0.4 - 0.4], [0.9, 1.2, 0.9], WINDOW, false);
                w.glows.push(([x + side * 0.5, y - drop - 0.6, z + side * 0.4], 7.0, [255, 210, 130], 0.22));
            }
        }
    }
    for (x, z) in [(-27.0, -22.0), (28.0, -14.0), (-30.0, 24.0), (30.0, 28.0), (-24.0, 50.0), (26.0, 56.0)] {
        w.boxed([x, 0.0, z], [3.4, 25.0, 3.4], BARK, false);
        w.boxed([x - 0.8, 0.0, z - 0.8], [5.0, 2.0, 5.0], BARK, false);
    }
}

/// A bush of leaf with a few blossoms in it.
fn bush(w: &mut World, [x, z]: [f32; 2], n: usize) {
    let (side, high) = (1.6 + 1.6 * rnd(n, 360), 1.2 + 1.2 * rnd(n, 361));
    w.boxed([x - side / 2.0, 0.0, z - side / 2.0], [side, high, side], HEDGE, false);
    w.boxed([x - side / 3.0, high, z - side / 3.0], [side * 0.66, 0.5, side * 0.66], LEAF, false);
    w.speck([x + side * 0.3, high + 0.3, z - side * 0.55], 0.3, [[255, 110, 160], [255, 220, 90], [250, 250, 255]][n % 3], 1.0, false);
}

/// The village: a cobbled street with moss between the stones running away to the heart at its
/// end, timber houses and mushroom houses at every distance, a tower, lamps, beds of flowers and
/// bushes, a great canopy overhead with vines, and light motes.
fn village(w: &mut World, eye: V3, t: f32) {
    let bend = |z: f32| 1.2 * (z * 0.07).sin();
    w.floor([-70.0, 70.0], [eye[2] - 12.0, 130.0], 0.0, eye, &|x, z| {
        let (xf, zf) = (x as f32 + 0.5, z as f32 + 0.5);
        let d = (xf - bend(zf)).abs();
        let plaza = (14.0..27.0).contains(&zf) && xf.abs() < 11.0;
        Some(if d < 4.6 || plaza {
            // (Cobbles, a darker one now and then, and moss over a third of them.)
            match hash(x, z) % 6 {
                0 => COBBLE_DARK,
                1 | 2 => MOSS_COBBLE,
                _ => COBBLE,
            }
        } else if d < 5.8 && hash(x, z) % 3 == 0 {
            MOSS_COBBLE
        } else if hash(x, z) % 17 == 0 {
            BLOSSOM
        } else {
            MEADOW
        })
    });
    // (Houses either side at different distances, the near ones big and timbered, far ones lost in haze.)
    for (k, (x, z, wy, roof, high_side)) in [(-30.0, 3.0, 8.0, TERRA, true), (-25.0, -12.0, 6.0, THATCH_LILAC, true), (-28.0, -28.0, 7.5, SLATE_TEAL, true), (-24.0, 38.0, 7.0, TERRA, true), (-27.0, 56.0, 8.0, THATCH_LILAC, true), (24.0, 3.0, 7.0, THATCH_LILAC, false), (20.0, -11.0, 6.0, TERRA, false), (22.0, -27.0, 8.0, SLATE_TEAL, false), (19.0, 40.0, 6.5, THATCH_LILAC, false), (23.0, 58.0, 7.5, TERRA, false)].into_iter().enumerate() {
        house(w, [x - 4.0 * f32::from(u8::from(high_side)), 0.0, z], [9.0 - f32::from(u8::from(high_side)) * 0.0, wy, 11.0], roof, high_side, k);
    }
    tower(w, [-17.0, 0.0, 24.0]);
    for (x, z, r) in [(-11.5, -4.0, 4.5), (12.0, -17.0, 3.5), (-13.0, 12.0, 5.5), (11.5, 9.0, 3.8), (-12.0, -24.0, 6.0), (13.0, 30.0, 4.5), (-14.0, 34.0, 4.0)] {
        mushroom(w, [x, 0.0, z], r);
    }
    for z in [-24.0, -15.0, -6.0, 4.0, 14.0] {
        lamp(w, [-5.8 + bend(z), 0.0, z]);
        lamp(w, [5.4 + bend(z), 0.0, z + 2.0]);


    }
    canopy(w);
    // (The two small figures at the heart, as the act before left them.)
    figure(w, Who::Boy, [-1.8, 0.0, 9.0], [0.0, 0.0, 0.0], 1.25, &Pose::stand(t), 1.0);
    figure(w, Who::Girl, [1.8, 0.0, 9.0], [0.0, 0.0, 0.0], 1.25, &Pose::stand(t + 0.7), 1.0);
    heart(w, [0.0, 9.0, 22.0], 1.45, 3.0);
    w.glows.push(([0.0, 9.0, 18.0], 30.0, [255, 120, 150], 0.3));
    // (Bushes along the street and the house fronts, and beds of flowers in patches, not a band.)
    for (k, (x, z, _)) in scatter([-38.0, 38.0], [eye[2], 60.0], 7.5, 352).enumerate() {
        if (x - bend(z)).abs() > 6.2 && far([x, 0.0, z], eye) < 80.0 && rnd(k, 362) < 0.8 && !(-9.0..9.0).contains(&x) | (z < 12.0 || z > 28.0) {
            bush(w, [x, z], k);
        }
    }
    for (x, z, n) in scatter([-40.0, 40.0], [eye[2], 50.0], 1.5, 351) {
        let patch = rnd(hash((x / 6.0).floor() as i32, (z / 6.0).floor() as i32), 365);
        if (x - bend(z)).abs() > 5.6 && patch > 0.5 && far([x, 0.0, z], eye) < 62.0 {
            w.sprite([x, 0.0, z], 0.22, [&FLOWER[..], &TULIP[..], &TUFT[..], &FLOWER[..]][n % 4], &BLOOMS);
        } else if (x - bend(z)).abs() > 5.6 && n % 5 == 0 && far([x, 0.0, z], eye) < 40.0 {
            w.sprite([x, 0.0, z], 0.24, &TUFT, &BLOOMS);
        }
    }
    petals(w, [0.0, 6.0, 12.0], t, [255, 196, 220]);
    sparks(w, [0.0, 7.0, 16.0], t, 60, 20.0);
}

/// The first shot: the camera pulls back through the village, the first word breaking up out of
/// the air in blocks of stone, the second in gold script, the third in blocks again, the mist of
/// the book rising to take it all.
fn through_the_village(cx: &mut Cx, now: &Now) {
    let (t, s) = (now.t, now.since(0, 6));
    let pull = smooth(s / 2.6);
    let eye_at = [mix(0.5, 3.0 * (t * 0.7).sin(), pull), mix(3.0, 8.0, pull), mix(-5.5, -30.0, pull)];
    let eye = Eye::new(cx, eye_at, [0.0, mix(9.5, 11.0, pull), 22.0], 0.06 * (t * 0.9).sin() * pull);
    let mut w = World::default();
    village(&mut w, eye_at, t);
    // (The block words stand a little ahead of the eye as it goes back, so they keep their size.)
    for k in [0, 2] {
        let since = now.since(k, 6);
        if since < 0.0 {
            continue;
        }
        let word = cut(now.text(k, 6));
        let scale = (19.0 / word.wide as f32).min(0.9);
        let gone = if k == 0 { smooth((now.since(1, 6) - 0.3) / 0.3) } else { 0.0 };
        let foot = [0.0, eye_at[1] - 1.0 + if k == 0 { 0.0 } else { 1.0 }, eye_at[2] + 14.0];
        let fly = |[x, y]: [i32; 2]| {
            let n = hash(x, y);
            let home = 1.0 - smooth((since - 0.1 * rnd(n, 361)) / 0.18);
            ([(rnd(n, 362) - 0.5) * 16.0 * home, (rnd(n, 363) - 0.2) * 12.0 * home + 3.0 * gone, -6.0 * home * rnd(n, 364) - 4.0 * gone], smooth(since / 0.1) * (1.0 - gone))
        };
        w.cells(&word.cells, foot, [[scale, 0.0, 0.0], [0.0, scale, 0.0], [0.0, 0.0, scale]], 1.4, &|_| GREY_BLOCK, &fly);
    }
    draw(cx, &w, &eye, &VILLAGE, &STILL_WORLD);
    rays(cx, t, Color32::from_rgb(255, 250, 220));
    // (The second word, in gold script, written from its left as it is sung.)
    let since = now.since(1, 6);
    if since >= 0.0 {
        let word = now.text(1, 6);
        let reveal = smooth(since / 0.3);
        let leave = smooth((now.since(2, 6) - 0.05) / 0.15);
        let mark = cx.out.mark();
        gold_script(cx, word, vec2(-120.0, 80.0 - 12.0 * since), 120.0, 1.0 - leave);
        let edge = screen(cx, vec2(-120.0 + (reveal * 1.1 - 0.55) * text(Face::Brush, word).width * 120.0, 0.0)).x;
        cx.out.keep(mark, &|q| edge - q.x);
    }
    // (The mist of the book rising before the next shot.)
    let rise = smooth((now.since(3, 6) + 0.2) / 0.3);
    wash(cx, holo::a(Color32::from_rgb(236, 244, 238), 0.9 * rise));
    vignette(cx, 0.4);
}

/// `word` in gold script with a bloom.
fn gold_script(cx: &mut Cx, word: &str, at: Vec2, size: f32, strong: f32) {
    glowing(cx, Face::Brush, word, at, size, Color32::TRANSPARENT, holo::a(Color32::from_rgb(255, 230, 140), 0.9 * strong));
    painted(cx, Face::Brush, word, at + vec2(2.0, 3.0), size, 0.0, move |_| holo::a(Color32::from_rgb(110, 60, 14), strong));
    painted(cx, Face::Brush, word, at, size, 0.0, move |v| holo::a(holo::mix(Color32::from_rgb(255, 244, 176), Color32::from_rgb(214, 140, 40), smooth(v.y + 0.4)), strong));
}

pub(super) fn book(cx: &mut Cx, now: &Now) {
    let (shot, _) = now.shot(&[0, 3], 6);
    if shot == 0 {
        through_the_village(cx, now);
    } else {
        on_the_desk(cx, now);
    }
}

// ----------------------------------------------------------------------------------- spell ----

/// `word` written in dark ink on the page, a letter at a time as a hand would: each letter a little
/// off the line, leaning and sized its own way, the ink darker where it pools, and a long flourish
/// drawn under it. Its middle at the page point `at`, `em` blocks to an em, the ink reaching
/// `reveal` (0-1) of its length, turned as the page's way across looks from the eye.
fn ink(cx: &mut Cx, eye: &Eye, word: &str, at: V3, em: f32, reveal: f32, strong: f32) {
    let (Some((p, per)), Some((q, _))) = (onscreen(cx, eye, at), onscreen(cx, eye, add(at, [1.0, 0.0, 0.0]))) else { return };
    let turn = (q.y - p.y).atan2(q.x - p.x);
    let (dir, size) = (Vec2::angled(turn), em * per);
    let down = vec2(-dir.y, dir.x);
    let total = text(Face::Brush, word).width;
    let mark = cx.out.mark();
    let mut prefix = String::new();
    for (i, ch) in word.chars().enumerate() {
        let one = ch.to_string();
        let before = text(Face::Brush, &prefix).width;
        let mid = before + text(Face::Brush, &one).width / 2.0 - total / 2.0;
        let (jitter, lean, pool) = (rnd(i, 410) - 0.5, rnd(i, 411) - 0.5, rnd(i, 412));
        let ink = holo::a(Color32::from_rgb(24, 26, 44), strong * (0.82 + 0.18 * pool));
        painted(cx, Face::Brush, &one, p + dir * mid * size + down * jitter * 0.05 * size, size * (0.94 + 0.1 * rnd(i, 413)), turn + 0.14 * lean - 0.05, move |_| ink);
        prefix.push(ch);
    }
    // (The flourish under the word: a long curve, thick in the middle and thin at its ends.)
    let curve: Vec<Vec2> = (0..=16).map(|k| {
        let x = k as f32 / 16.0;
        p + dir * (x - 0.5) * total * size * 1.15 + down * (0.34 + 0.07 * (x * PI).sin() - 0.12 * x) * size
    }).collect();
    for (k, pair) in curve.windows(2).enumerate() {
        let x = (k as f32 + 0.5) / 16.0;
        let (a, b) = (screen(cx, pair[0]), screen(cx, pair[1]));
        cx.out.stroke(&[a, b], false, (0.5 + 3.0 * (x * PI).sin()) * cx.u, holo::a(Color32::from_rgb(24, 26, 44), strong * 0.85));
    }
    let edge = screen(cx, p + dir * ((reveal.clamp(0.0, 1.0) * 1.2 - 0.6) * total * size));
    cx.out.keep(mark, &|q| (edge - q).dot(dir));
    // (The pen's tip, a dot of wet ink where the writing has got to.)
    if reveal > 0.0 && reveal < 1.0 {
        let dot: Vec<Pos2> = (0..8).map(|k| edge + Vec2::angled(k as f32 * TAU / 8.0) * 2.2 * cx.u).collect();
        cx.out.fill(&dot, holo::a(Color32::from_rgb(24, 26, 44), strong));
    }
}

/// A leaf turning over the spine from the right page (`turn` 0) to the left (1), its outer edge
/// lagging so that it curls: in strips, each a thin slab.
fn turning_leaf(w: &mut World, turn: f32) {
    const STRIPS: usize = 16;
    let (base, lag) = (turn * PI, (turn * PI).sin());
    let dr = 32.0 / STRIPS as f32;
    let mut p = [0.0, 2.8];
    for i in 0..STRIPS {
        let phi = base - 0.9 * lag * (i as f32 / STRIPS as f32).powf(1.4);
        let (s, c) = phi.sin_cos();
        let block = if phi > FRAC_PI_2 { LEAF_PAGE } else { SHEETS_TOP };
        w.cubes.push(Cube { at: [p[0], p[1], -20.0], edges: [[c * dr * 1.05, s * dr * 1.05, 0.0], [-s * 0.18, c * 0.18, 0.0], [0.0, 0.0, 40.0]], block, alpha: 1.0, covered: 0, cell: None, under: false, rises: false, skin: None });
        p = [p[0] + c * dr, p[1] + s * dr];
    }
}

/// The pop-up garden at the spine: a mound of grass, a vine winding across the right page with
/// red berries and flowers, two small figures standing on it.
fn pop_up_garden(w: &mut World, t: f32) {
    w.boxed([-7.0, 2.6, 1.0], [14.0, 1.4, 10.0], MEADOW, false);
    w.boxed([-4.0, 4.0, 3.0], [8.0, 1.2, 6.0], MEADOW, false);
    for k in 0..30 {
        let u = k as f32 / 29.0;
        let (x, z) = (2.0 + 26.0 * u, 2.0 - 18.0 * u + 3.0 * (u * 9.0).sin());
        w.boxed([x - 0.6, 2.6, z - 0.6], [1.2, 1.0 + 0.5 * (u * 12.0).sin().abs(), 1.2], VINE, false);
        if k % 4 == 1 {
            w.boxed([x - 0.5, 3.6, z - 0.5], [1.0, 1.0, 1.0], HEART, false);
        }
        if k % 5 == 3 {
            w.sprite([x + 1.0, 2.6, z + 0.5], 0.28, &FLOWER, &BLOOMS);
        }
    }
    for (x, z, n) in [(-5.0, 4.0, 0), (5.0, 5.0, 1), (-2.0, 9.0, 2), (3.0, 1.5, 3), (0.0, 6.0, 4)] {
        w.sprite([x, 4.2, z], 0.3, [&FLOWER[..], &TULIP[..], &TUFT[..]][n % 3], &BLOOMS);
    }
    // (A stalk of leaves winding up from the mound to a little lawn high over the page, the two
    // of them standing on it.)
    for k in 0..16 {
        let (x, y) = (2.0 + 3.0 * (k as f32 * 0.45).sin(), 4.0 + 0.8 * k as f32);
        w.boxed([x - 0.7, y, 5.3], [1.4, 1.0, 1.4], VINE, false);
        if k % 2 == 0 {
            w.boxed([x + 0.6, y + 0.2, 5.0], [2.6, 0.5, 2.0], LEAF, false);
            w.boxed([x - 3.2, y + 0.6, 5.0], [2.6, 0.5, 2.0], LEAF, false);
        }
    }
    w.boxed([-3.0, 16.6, 3.0], [9.0, 1.0, 6.0], MEADOW, false);
    figure(w, Who::Boy, [-0.5, 17.6, 6.0], [yaw_to([0.2, 0.0, -1.0]), 0.0, 0.0], 2.4, &Pose::stand(t), 1.0);
    figure(w, Who::Girl, [3.5, 17.6, 6.2], [yaw_to([-0.3, 0.0, -1.0]), 0.0, 0.0], 2.0, &Pose::stand(t + 1.0), 1.0);
    // (Round badges of a little world on the pages.)
    for (cx, cz, r) in [(23.0, -6.0, 3.6), (-24.0, -10.0, 3.0)] {
        for (i, j) in (-4..=4).flat_map(|i| (-4..=4).map(move |j| (i, j))).filter(|(i, j)| i * i + j * j <= (r * r) as i32) {
            let block = if (i + j) % 3 == 0 && j < 1 { MEADOW } else { WATER };
            w.boxed([cx + i as f32 - 0.5, 2.6, cz + j as f32 - 0.5], [1.0, 0.25, 1.0], block, false);
        }
        w.boxed([cx - r - 0.5, 2.6, cz - 0.5], [0.5, 0.2, 1.0], GOLD, false);
        w.boxed([cx + r + 0.1, 2.6, cz - 0.5], [0.5, 0.2, 1.0], GOLD, false);
    }
}

/// The pop-up after the page has turned: a box of coloured panels standing at the spine, a heart
/// of blocks on top of it.
fn pop_up_box(w: &mut World, t: f32, grow: f32) {
    let high = 10.0 * grow;
    for (k, (x, z, block)) in [(-4.0, -1.0, BLUE_PANEL), (0.0, -1.0, AMETHYST), (-4.0, 3.0, PINK), (0.0, 3.0, BLUE_PANEL)].into_iter().enumerate() {
        w.boxed([x - 0.5, 2.6, z], [4.0, high + 2.0 * (k % 2) as f32, 4.0], block, false);
    }
    w.boxed([-4.5, 2.6 + high, -1.0], [9.0, 0.6, 8.0], GOLD, false);
    heart(w, [-2.0, 4.4 + high, 1.0], 0.45 * grow, 1.0);
    for k in 0..6 {
        w.speck([-2.0 + 4.0 * (t * 0.8 + k as f32).sin(), 4.0 + high + 2.0 * rnd(k, 371) + (t + k as f32).cos(), 1.0 + 3.0 * (t + 1.7 * k as f32).cos()], 0.25, [255, 226, 160], 0.9, true);
    }
}

/// The first shot of the spell: a leaf of the book turns, its words written in ink as they are
/// sung: the first two on the spread that lies open, the others on the one that the turn shows.
fn the_page_turns(cx: &mut Cx, now: &Now) {
    let t = now.t;
    let (turn, reveal) = (smooth(now.since(2, 7) / 0.7), |k: usize| smooth(now.since(k, 7) / 0.6));
    let sway = (t * 0.6).sin();
    let push = smooth(now.since(0, 7) / 3.0);
    let eye = Eye::new(cx, [-5.0 + 4.0 * sway, mix(41.0, 36.0, push), mix(-35.0, -30.0, push)], [1.0, 1.0, mix(4.0, 2.0, push)], 0.04 * sway - 0.03);
    let mut w = World::default();
    library(&mut w, t, false);
    open_book(&mut w);
    if turn < 0.5 {
        pop_up_garden(&mut w, t);
    } else {
        pop_up_box(&mut w, t, smooth((turn - 0.5) / 0.5));
    }
    if turn > 0.0 && turn < 1.0 {
        turning_leaf(&mut w, turn);
    }
    enchantment(&mut w, t, [3.5, 19.5, 6.2], smooth(now.since(0, 7) / 1.2));
    for k in 0..24 {
        w.speck([34.0 * (rnd(k, 380) - 0.5) + 2.0 * (t + k as f32).sin(), 5.0 + 20.0 * rnd(k, 381), 20.0 * (rnd(k, 382) - 0.5)], 0.18, [255, 226, 160], 0.7, true);
    }
    draw(cx, &w, &eye, &LIBRARY, &STILL_WORLD);
    // (Ink: `she` and `had` on the open spread, going with the leaf as it lifts; the next two on the new one.)
    let on_first = 1.0 - smooth(turn / 0.12);
    ink(cx, &eye, now.text(0, 7), [-17.0, 2.9, 9.0], 5.2, reveal(0), on_first);
    ink(cx, &eye, now.text(1, 7), [15.0, 2.9, 9.0], 5.2, reveal(1), on_first);
    let on_next = smooth((turn - 0.9) / 0.1);
    ink(cx, &eye, now.text(2, 7), [-19.0, 2.9, 9.0], 5.2, reveal(2), on_next.max(f32::from(u8::from(now.since(2, 7) > 1.0))));
    ink(cx, &eye, now.text(3, 7), [14.0, 2.9, -3.0], 5.2, reveal(3), 1.0);
    vignette(cx, 0.6);
}

/// The page: whether the cell of it at `x`, `z` (blocks across it from its middle) lies in the
/// heart cut in it, `r` across at its widest (`r` 0: none).
fn in_heart(r: f32, x: f32, z: f32) -> bool {
    let (u, v) = (x / r * 1.14, (z / r + 0.1) * 1.14);
    r > 0.0 && (u * u + v * v - 1.0).powi(3) - u * u * v * v * v <= 0.0
}

/// The page with a heart cut in it, in three leaves one under another, each a little less cut
/// than the one over it, the print on the top one and a ring of edge about it, the cover's and
/// the leaves' edges round it; the space under it is open.
fn cut_page(w: &mut World, eye: V3, r: f32) {
    for (y, shrink, block) in [(2.6, 0.0, LEAF_PAGE), (2.2, 1.4, PAGE_LOW), (1.8, 2.8, PAGE_DEEP)] {
        w.floor([-32.0, 31.0], [-20.0, 19.0], y, eye, &|x, z| {
            (x >= -32 && x < 32 && (-20..20).contains(&z) && (shrink == 0.0 || in_heart(r + 3.0, x as f32 + 0.5, z as f32 + 0.5)) && !in_heart(r - shrink, x as f32 + 0.5, z as f32 + 0.5)).then_some(block)
        });
    }
    for (at, size) in [([-35.0, 0.0, -23.0], [3.0, 2.6, 46.0]), ([32.0, 0.0, -23.0], [3.0, 2.6, 46.0]), ([-32.0, 0.0, -23.0], [64.0, 2.6, 3.0]), ([-32.0, 0.0, 20.0], [64.0, 2.6, 3.0])] {
        w.boxed(at, size, LEATHER, false);
    }
    for (right, x0) in [(false, -32.0), (true, 0.0)] {
        for (z, from, to) in print_lines(right) {
            let ok = |x: f32| !in_heart(r + 2.0, x0 + x, z + 0.17);
            if ok(from) && ok(to) && ok((from + to) / 2.0) {
                w.boxed([x0 + from, 2.62, z], [to - from, 0.05, 0.35], LINE, true);
            }
        }
    }
    // (A castle of a pop-up standing up at the top of the spread: white towers, red roofs.)
    for (k, x) in [-9.0, -3.0, 3.0, 9.0].into_iter().enumerate() {
        let high = 8.0 + 3.0 * (k % 2) as f32;
        w.boxed([x - 1.5, 2.6, 17.0], [3.0, high, 3.0], PLASTER, false);
        w.boxed([x - 2.0, 2.6 + high, 16.5], [4.0, 2.5, 4.0], MUSH_RED, false);
        w.boxed([x - 0.5, 2.6 + high + 2.5, 18.0], [1.0, 2.0, 1.0], MUSH_RED, false);
    }
    w.boxed([-8.0, 2.6, 17.5], [16.0, 6.0, 2.0], PLASTER, false);
}

/// What lies under the page: a shaft of dark stone narrowing as it goes down, with books, frames
/// and cookies floating in it, and a sea of violet crystal at its foot.
fn the_shaft(w: &mut World, eye: V3, t: f32, glow: f32, wide: f32) {
    const FOOT: f32 = -96.0;
    for k in 0..16 {
        let (y, half) = (-4.0 - 6.0 * k as f32, (18.0 - 0.6 * k as f32) * wide);
        let block = |n: usize| if wide > 1.5 { [COBBLE, COBBLE_DARK, MOSS_COBBLE, COBBLE_DARK][n % 4] } else if n % 4 == 0 { SHELL_LIGHT } else if n % 5 == 0 { VIOLET_ROCK } else if n % 3 == 0 { COBBLE_DARK } else { SHELL_DARK };
        for (i, (at, size)) in [([-half, y, -half], [2.0 * half, 6.0, 4.0]), ([-half, y, half - 4.0], [2.0 * half, 6.0, 4.0]), ([-half, y, -half + 4.0], [4.0, 6.0, 2.0 * half - 8.0]), ([half - 4.0, y, -half + 4.0], [4.0, 6.0, 2.0 * half - 8.0])].into_iter().enumerate() {
            w.boxed(at, size, block(hash(k, i as i32)), true);
        }
    }
    // (A field of violet crystal, round and ragged, in a ring of dark stone over cobbles with moss.)
    w.floor([-30.0, 30.0], [-30.0, 30.0], FOOT, eye, &|x, z| {
        let (r, n) = (((x * x + z * z) as f32).sqrt(), hash(x, z));
        let edge = (6.0 + 1.1 * rnd(hash(x / 2, z / 2), 414)) * wide;
        Some(if r < edge {
            if n % 5 == 0 { VIOLET_GLOW } else if hash(x / 2, z / 2) % 3 == 0 { AMETHYST } else { OBSIDIAN }
        } else if r < edge + 1.4 * wide {
            if n % 3 == 0 { OBSIDIAN } else { COBBLE_DARK }
        } else if n % 4 == 0 {
            MOSS_COBBLE
        } else {
            COBBLE
        })
    });
    for k in 0..(34.0 * wide * wide) as usize {
        let (x, z) = (5.0 * wide * (rnd(k, 390) - 0.5) * 2.0, 5.0 * wide * (rnd(k, 391) - 0.5) * 2.0);
        w.boxed([x, FOOT, z], [1.4, 1.5 + 4.0 * rnd(k, 392), 1.4], if k % 3 == 0 { VIOLET_GLOW } else { AMETHYST }, true);
    }
    w.glows.push(([0.0, FOOT + 4.0, 0.0], 48.0, [190, 120, 255], 0.6 * glow));
    for k in 0..6 {
        w.glows.push(([0.0, -14.0 - 15.0 * k as f32, 0.0], 40.0, [176, 120, 255], 0.3 * glow));
    }
    for k in 0..44 {
        let a = rnd(k, 393) * TAU + t * (0.3 + 0.2 * rnd(k, 394));
        let r = 3.0 + 9.0 * rnd(k, 395);
        let y = 2.0 - 95.0 * (rnd(k, 396) + 0.04 * t).fract();
        let block = [SPINES[k % 5], GOLD, PAGE, PLANK, HEART][k % 5];
        w.boxed([r * a.cos(), y, r * a.sin()], [1.0 + 1.4 * rnd(k, 397), 0.7 + rnd(k, 398), 1.0 + rnd(k, 399)], block, true);
    }
    for k in 0..90 {
        let a = rnd(k, 400) * TAU + t * 0.4;
        let r = 2.0 + 13.0 * rnd(k, 401);
        w.speck([r * a.cos(), 2.0 - 98.0 * (rnd(k, 402) + 0.07 * t).fract(), r * a.sin()], 0.3, [226, 200, 255], 0.9, true);
    }
}

/// The second shot: a heart cut through the page, the violet space seen through it, the camera
/// falling toward it; the sixth word in gold on the page, the next in pink over the hole.
fn the_heart_in_the_page(cx: &mut Cx, now: &Now) {
    let (t, s) = (now.t, now.since(4, 7));
    let open = smooth(s / 0.25);
    let fall = smooth(s / 1.6);
    let eye = Eye::new(cx, [0.0, mix(31.0, 20.0, fall), mix(-34.0, -4.0, fall)], [0.0, mix(0.0, -14.0, fall), mix(3.0, 2.0, fall)], 0.05 * (1.0 - fall) * (t * 0.7).sin());
    let mut w = World::default();
    library(&mut w, t, true);
    cut_page(&mut w, eye.at, 15.0 * open);
    enchantment(&mut w, t, [0.0, 4.0, 0.0], 1.0);
    the_shaft(&mut w, eye.at, t, 0.08 + 0.4 * fall, 1.0);
    draw(cx, &w, &eye, &VIOLET, &STILL_WORLD);
    wash(cx, holo::a(Color32::WHITE, 0.6 * (1.0 - smooth(s / 0.25))));
    // (The fifth word: great gold serif standing out of the page above the hole, leaning back.)
    if s >= 0.0 {
        let spring = spring(s, 0.5, 0.55);
        if let Some((at, per)) = onscreen(cx, &eye, [-9.0, 2.0 + 7.0 * spring, 10.0]) {
            gold_serif(cx, now.text(4, 7), at, 11.0 * per, vec2(1.0, -1.6) * per);
        }
    }
    // (The sixth: pink, in the hole.)
    let since = now.since(5, 7);
    if since >= 0.0 {
        let up = spring(since, 0.5, 0.6);
        if let Some((at, per)) = onscreen(cx, &eye, [4.0, 2.0 - 4.0 * (1.0 - up), -3.0]) {
            deep(cx, Face::Serif, now.text(5, 7), at, 5.0 * per, vec2(0.4, 0.7) * per, Color32::from_rgb(150, 70, 140), |v| holo::mix(Color32::from_rgb(255, 232, 248), Color32::from_rgb(222, 140, 214), smooth(v.y + 0.4)));
        }
    }
    vignette(cx, 0.5);
}

/// The last shot: straight down the shaft into a whirl of violet, the last word's letters set along
/// a spiral that turns, the boy falling in the middle of it.
fn into_the_vortex(cx: &mut Cx, now: &Now) {
    let (t, s) = (now.t, now.since(6, 7));
    let fall = smooth(s / 1.3);
    let spin = 0.9 * s + 0.4 * s * s;
    let at = [0.0, mix(18.0, -72.0, fall), 0.0];
    let eye = Eye::new(cx, at, [0.0, at[1] - 10.0, 0.2], spin);
    let mut w = World::default();
    the_shaft(&mut w, at, t, 0.45, 2.0);
    figure(&mut w, Who::Boy, [0.0, at[1] - 36.0 + 18.0 * fall, 0.0], [0.0, 0.0, 0.0], 3.0, &Pose::fall(t), 1.0);
    // (Magic falls with him: comets of violet light winding round his way down the shaft.)
    let (t0, boy) = (t - s, [0.0, at[1] - 36.0 + 18.0 * fall, 0.0]);
    let boy_y = |tm: f32| mix(18.0, -72.0, smooth((tm - t0) / 1.3)) - 36.0 + 18.0 * smooth((tm - t0) / 1.3);
    for (k, colour) in [[200, 150, 255], [150, 190, 255], [255, 170, 240]].into_iter().enumerate() {
        let path = move |tm: f32| {
            let a = 4.0 * tm + TAU * k as f32 / 3.0;
            [(5.0 + 2.5 * k as f32) * a.cos(), boy_y(tm) + 2.0, (5.0 + 2.5 * k as f32) * a.sin()]
        };
        trail(&mut w, &path, t, colour, 0.6);
        w.glows.push((path(t), 10.0, colour, 0.35));
    }
    sparks(&mut w, boy, t, 70, 9.0);
    draw(cx, &w, &eye, &VIOLET, &STILL_WORLD);
    // (Light welling from the middle, and the word along three arms of a spiral, turning, each
    // letter turned to follow it.)
    cx.out.haze(holo::a(Color32::from_rgb(200, 140, 255), 0.12 * fall), &|x| haze_ring(cx.mid, cx.half.y * cx.u * (0.2 + 0.7 * x)));
    let word: Vec<char> = now.text(6, 7).chars().collect();
    let appear = smooth(s / 0.25);
    for arm in 0..3 {
        for (i, ch) in word.iter().enumerate() {
            let (a, r) = (spin * 1.3 + arm as f32 * TAU / 3.0 + 0.34 * i as f32, (70.0 + 36.0 * i as f32 + 60.0 * (arm as f32)) * (0.8 + 0.5 * fall));
            let place = vec2(a.cos(), a.sin()) * r;
            let c = ch.to_string();
            let (turn, mark) = (a + FRAC_PI_2, cx.out.mark());
            painted(cx, Face::Serif, &c, place, 62.0, turn, move |_| holo::a(Color32::from_rgb(230, 150, 255), 0.7 * appear));
            cx.out.soften(mark, 16.0 * cx.u);
            painted(cx, Face::Serif, &c, place, 62.0, turn, move |_| holo::a(Color32::from_rgb(255, 236, 250), appear));
        }
    }
    vignette(cx, 0.5);
}

pub(super) fn spell(cx: &mut Cx, now: &Now) {
    match now.shot(&[0, 4, 6], 7).0 {
        0 => the_page_turns(cx, now),
        1 => the_heart_in_the_page(cx, now),
        _ => into_the_vortex(cx, now),
    }
}

// ------------------------------------------------------------------------------- the window ----

/// Half the width of the library's arched window.
const WINDOW_HALF: f32 = 18.0;
/// Where the window's straight part ends and its arch begins, and its sill.
const WALL_Z: f32 = 50.0;
const WINDOW_SPRING: f32 = 28.0;
const WINDOW_SILL: f32 = 4.0;
/// The way to the sun through the window: from behind it, a little to the side and well up.
const WINDOW_SUN: V3 = [0.22, 0.5, 0.85];
const WALL: Block = made([112, 74, 50], 0.14, Pattern::Planks);
const FRAME: Block = made([70, 44, 28], 0.12, Pattern::Planks);
/// A pane of the window: glass that shines with the morning behind it.
const PANE: Block = Block { lit: true, ..GLASS };

/// The window's height at `x` (blocks from its middle): the top of its arch.
fn window_top(x: f32) -> f32 {
    WINDOW_SPRING + (WINDOW_HALF * WINDOW_HALF - x * x).max(0.0).sqrt()
}

/// The back wall with its arched window of glass panes in a timber frame, a sill, and the sun
/// that comes in through it (set only when the scene is not the hollow one).
fn window(w: &mut World, sunny: bool) {
    // (The wall in slices of two blocks, bare where the window opens.)
    let mut x: f32 = -150.0;
    while x < 150.0 {
        let mid = x + 1.0;
        if mid.abs() < WINDOW_HALF {
            let top = window_top(mid);
            w.boxed([x, -4.0, WALL_Z], [2.0, WINDOW_SILL + 4.0, 3.0], WALL, false);
            w.boxed([x, top, WALL_Z], [2.0, 90.0 - top, 3.0], WALL, false);
            w.boxed([x, top, WALL_Z - 1.0], [2.0, 1.8, 1.6], FRAME, false);
            // (A pane of glass that lets the light through: not a caster of shadow.)
            let ways = [[2.0, 0.0, 0.0], [0.0, top - WINDOW_SILL, 0.0], [0.0, 0.0, 1.0]];
            w.cells(&[[0, 0]], [x, WINDOW_SILL, WALL_Z + 1.0], ways, 0.4, &|_| PANE, &|_| ([0.0; 3], 0.35));
        } else {
            w.boxed([x, -4.0, WALL_Z], [2.0, 94.0, 3.0], WALL, false);
        }
        x += 2.0;
    }
    // (The frame: two jambs, a sill and the bars that cross the panes, standing before them.)
    for side in [-1.0f32, 1.0] {
        w.boxed([if side < 0.0 { -WINDOW_HALF - 1.8 } else { WINDOW_HALF }, WINDOW_SILL, WALL_Z - 1.0], [1.8, WINDOW_SPRING - WINDOW_SILL, 2.0], FRAME, false);
    }
    w.boxed([-WINDOW_HALF - 2.0, WINDOW_SILL - 1.5, WALL_Z - 3.0], [2.0 * WINDOW_HALF + 4.0, 1.6, 5.0], FRAME, false);
    for bar in [-9.0f32, 0.0, 9.0] {
        w.boxed([bar - 0.5, WINDOW_SILL, WALL_Z - 0.5], [1.0, window_top(bar) - WINDOW_SILL, 1.2], FRAME, false);
    }
    for y in [16.0f32, WINDOW_SPRING] {
        w.boxed([-WINDOW_HALF, y - 0.5, WALL_Z - 0.5], [2.0 * WINDOW_HALF, 1.0, 1.2], FRAME, false);
    }
    if sunny {
        w.sun = Some(WINDOW_SUN);
        // (The room bright with what the sun throws back from the page and the boards.)
        w.glows.push(([0.0, 46.0, -10.0], 100.0, [255, 214, 160], 0.22));
    }
}

/// Specks of dust turning slowly in the sunlight that comes in through the window: each at its
/// own place in the world, shown only where the beam goes.
fn dust(w: &mut World, t: f32) {
    let to = unit(WINDOW_SUN);
    for (x, z, n) in scatter([-60.0, 60.0], [-60.0, 48.0], 3.4, 77) {
        let s = t * (0.12 + 0.1 * rnd(n, 78)) + TAU * rnd(n, 79);
        let p = [x + 2.0 * s.sin(), 3.0 + 50.0 * rnd(n, 80) + 1.5 * (s * 1.7).cos(), z + 2.0 * (s * 0.8).cos()];
        // (Back along the sun's way to the wall: does it pass through the window?)
        let k = (WALL_Z - p[2]) / to[2];
        let (wx, wy) = (p[0] + to[0] * k, p[1] + to[1] * k);
        if wx.abs() < WINDOW_HALF - 1.0 && wy > WINDOW_SILL && wy < window_top(wx) {
            w.speck(p, 0.22, [255, 232, 180], 0.5 + 0.4 * (s * 3.0).sin(), true);
        }
    }
}

// ------------------------------------------------------------------------------ enchantment ----

/// The spell's violet lamps, runes and crystals on the pages and the comets of light that wheel
/// about the book, `power` (0-1) as strong as the spell has grown: all of it stays in the world,
/// the comets leaving their motes behind them where they flew.
fn enchantment(w: &mut World, t: f32, her: V3, power: f32) {
    // (A ring of runes of magic crystal on the pages, each a little lamp that breathes in turn.)
    for k in 0..20 {
        let a = TAU * k as f32 / 20.0;
        let lit = power * (0.6 + 0.4 * (t * 2.0 - 0.7 * k as f32).sin());
        w.boxed([26.0 * a.cos() - 0.7, 2.6, 15.0 * a.sin() - 0.7], [1.4, 0.3 + 0.5 * lit, 1.4], MAGIC, false);
        w.glows.push(([26.0 * a.cos(), 3.4, 15.0 * a.sin()], 7.0, [176, 120, 255], 0.2 * lit));
    }
    // (Four crystals at the corners of the spread, of unequal height.)
    for (k, (x, z)) in [(-30.0f32, -15.0f32), (29.0, -15.0), (-30.0, 15.0), (29.0, 15.0)].into_iter().enumerate() {
        let high = (5.0 + 2.5 * k as f32) * power;
        w.boxed([x - 0.8, 2.6, z - 0.8], [1.6, high, 1.6], MAGIC, false);
        w.boxed([x - 0.4, 2.6 + high, z - 0.4], [0.8, 1.2 * power, 0.8], STARLIGHT, false);
        w.glows.push(([x, 2.6 + high, z], 16.0, [190, 130, 255], 0.25 * power));
    }
    w.glows.push(([0.0, 12.0, 4.0], 50.0, [160, 100, 255], 0.14 * power));
    w.glows.push((her, 14.0, [210, 160, 255], 0.5 * power));
    sparks(w, her, t, (50.0 * power) as usize, 8.0);
    // (Three comets wheeling about the book, at three heights, a trail of motes behind each.)
    for (k, colour) in [[200, 150, 255], [150, 190, 255], [255, 170, 240]].into_iter().enumerate() {
        let (turn, phase) = (0.8 + 0.25 * k as f32, TAU * k as f32 / 3.0);
        let path = move |tm: f32| {
            let a = tm * turn + phase;
            [(30.0 - 3.0 * k as f32) * a.cos(), 7.0 + 5.0 * k as f32 + 4.0 * (tm * 1.3 + phase).sin(), 0.62 * (30.0 - 3.0 * k as f32) * a.sin()]
        };
        if power > 0.01 {
            trail(w, &path, t, colour, 0.5 * power);
            let head = path(t);
            w.speck(head, 0.9, [255, 245, 255], power, true);
            w.glows.push((head, 10.0, colour, 0.4 * power));
        }
    }
}
