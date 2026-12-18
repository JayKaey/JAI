//! Fairy's film: the ledge over the chasm, the moon, the leap, the warp.

use super::*;

/// How many words the video's line had.
const N: usize = 10;

/// Night over the chasm: deep blue, the moon's pale light, stars.
const NIGHT: Air = Air { sky: [[3, 5, 22], [24, 30, 74]], haze: [20, 26, 64], fades: [80.0, 520.0], light: [0.6, 0.7, 1.0], stars: true, moon: false };
/// The way to the moon (it stands low and far ahead), whose light the ledge catches.
const MOON_WAY: V3 = [0.0, 0.22, 1.0];
/// Where the ledge ends, and where the island across the chasm begins (blocks along the ledge).
const GAP: [f32; 2] = [18.0, 33.0];

const MOON_PALE: Block = Block { lit: true, ..one([252, 252, 255], 0.02) };
const MOON_CRATER: Block = Block { lit: true, ..one([196, 206, 232], 0.02) };
const MOON_HAZY: Block = Block { lit: true, ..one([226, 232, 248], 0.02) };
const SLATE: Block = made([62, 62, 76], 0.2, Pattern::Stone);
const CRAG: [Block; 2] = [made([60, 68, 98], 0.2, Pattern::Stone), made([78, 86, 118], 0.2, Pattern::Stone)];
const CAP: Block = made([206, 38, 48], 0.14, Pattern::Fine);
const STEM: Block = one([236, 226, 206], 0.06);
const ISLAND: Block = Block { top: [98, 150, 66], side: [104, 76, 56], low: [78, 56, 42], rim: Some([98, 150, 66]), grain: 0.22, pattern: Pattern::Fine, lit: false };
/// The glowing colours of the floating words: red, pink, lavender.
const RED_WORD: [u8; 3] = [255, 70, 84];
const PINK_WORD: [u8; 3] = [255, 130, 222];
const LAVENDER_WORD: [u8; 3] = [184, 136, 255];

/// The little pictures that float over the chasm: a heart, a star, a potion, a gem; the flames of a brazier.
const HEART_ITEM: [&str; 6] = [".rr.rr.", "rwrrrrr", "rrrrrrr", ".rrrrr.", "..rrr..", "...r..."];
const STAR_ITEM: [&str; 7] = ["...y...", "...y...", "yyyyyyy", ".yyyyy.", "..yyy..", ".yy.yy.", ".y...y."];
const POTION_ITEM: [&str; 8] = ["..kk...", "...b...", "..bbb..", ".bwbbb.", ".bbbbb.", ".bbbbb.", "..bbb..", "......."];
const GEM_ITEM: [&str; 5] = [".ccc.", "cwcsc", "csccs", ".csc.", "..c.."];
const FIRE_HIGH: [&str; 9] = ["...o....", "...oo.o.", "..ooo.oo", ".oooooo.", ".ooyyoo.", "oooyyooo", "ooyyyyoo", "ooyyyyoo", ".oyyyyo."];
const FIRE_LOW: [&str; 9] = ["........", ".o..o...", ".oo.oo..", ".oooooo.", "oooooooo", "ooyyyooo", "ooyyyyoo", "ooyyyyoo", ".oyyyyo."];
const ITEMS: [(u8, [u8; 4]); 9] = [
    (b'o', [255, 128, 30, 255]),
    (b'r', [236, 40, 60, 255]),
    (b'w', [252, 248, 240, 255]),
    (b'y', [255, 220, 70, 255]),
    (b'k', [150, 110, 70, 255]),
    (b'b', [196, 70, 230, 255]),
    (b'c', [90, 230, 220, 255]),
    (b's', [30, 160, 170, 255]),
    (b'x', [255, 255, 255, 255]),
];


/// Daring: a narrow ledge along a cliff over a starlit chasm, the huge pixel moon ahead, the boy
/// running along it with a glowing heart, leaping from its end across the moon and across the
/// chasm to a floating island, with the words floating by, and the warp.
pub(super) fn daring(cx: &mut Cx, now: &Now) {
    let (shot, s) = now.shot(&[0, 3, 4, 9], N);
    match shot {
        0 => light_path(cx, now, s.max(0.0), (now.since(0, N) - now.since(3, N)).abs().max(0.6)),
        1 => the_moon(cx, now, s, (now.since(3, N) - now.since(4, N)).abs().max(0.5)),
        _ => the_floor(cx, now, shot == 3),
    }
}

/// How far a screen point is from the line between two others.
fn near_line(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let d = b - a;
    let k = if d.length_sq() < 1e-3 { 0.0 } else { ((p - a).dot(d) / d.length_sq()).clamp(0.0, 1.0) };
    (p - (a + d * k)).length()
}

/// The boy's limbs as the eye sees them: from where to where, and how thick (points).
fn bones(eye: &Eye, at: V3, [yaw, pitch, roll]: [f32; 3], size: f32, pose: &Pose) -> Vec<(Pos2, Pos2, f32)> {
    let middle = [0.0, 16.0, 0.0];
    let place = |p: V3| add(at, times(add(about_y(about_x(about_z(sub(p, middle), roll), -pitch), yaw), middle), size * PX));
    let mut lines = vec![([0.0, 12.0, 0.0], [0.0, 24.0, 0.0], 4.5), ([0.0, 24.0, 0.0], [0.0, 32.0, 0.0], 4.2)];
    for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let leg = [side * 2.0, 12.0, 0.0];
        lines.push((leg, add(leg, about_x([0.0, -12.0, 0.0], pose.legs[k])), 2.3));
        let arm = [side * 5.5, 22.0, 0.0];
        lines.push((arm, add(arm, about_x(about_z([0.0, -12.0, 0.0], -side * pose.arms[k][1]), pose.arms[k][0])), 2.1));
    }
    lines
        .into_iter()
        .filter_map(|(a, b, r)| {
            let (a, b) = (place(a), place(b));
            let (pa, z) = eye.see(a)?;
            Some((pa, eye.see(b)?.0, r * size * PX * eye.lens / z))
        })
        .collect()
}

/// What of the screen is free of the boy: above 0 away from him (a margin round his limbs).
fn clear_of(bones: Vec<(Pos2, Pos2, f32)>) -> impl Fn(Pos2) -> f32 {
    move |p| bones.iter().map(|(a, b, r)| near_line(p, *a, *b) - r - 1.0).fold(f32::MAX, f32::min)
}

/// The giant pixel moon: a disc of blocks `size` to the cell, its middle at `at`, facing -z, with
/// a halo of light about it.
fn pixel_moon(w: &mut World, at: V3, size: f32) {
    let radius = 11.6;
    let cells: Vec<[i32; 2]> = (-12..=12).flat_map(|i| (-12..=12).map(move |j| [i, j])).filter(|[i, j]| ((i * i + j * j) as f32).sqrt() < radius + 0.5 * (rnd(hash(*i, *j), 421) - 0.5)).collect();
    let craters = |[i, j]: [i32; 2]| {
        let hit = |x: f32, y: f32, r: f32| ((i as f32 - x).powi(2) + (j as f32 - y).powi(2)).sqrt() < r;
        if hit(4.0, -4.0, 4.4) || hit(-5.0, 3.0, 2.0) || hit(2.0, 6.5, 1.6) || hit(-2.0, -7.0, 1.8) {
            MOON_CRATER
        } else if i + 2 * j < -9 || hash(i, j) % 13 == 0 {
            MOON_HAZY
        } else {
            MOON_PALE
        }
    };
    w.cells(&cells, [at[0] - 0.5 * size, at[1] - 0.5 * size, at[2]], [[size, 0.0, 0.0], [0.0, size, 0.0], [0.0, 0.0, 1.0]], 1.5, &craters, &|_| ([0.0; 3], 1.0));
    w.glows.push(([at[0], at[1], at[2] - 2.0], 22.0 * size, [210, 224, 255], 0.4));
}

/// A brazier standing on `at`: a post, a bowl of embers, flames, and the light and sparks of them.
fn brazier(w: &mut World, at: V3, t: f32) {
    w.boxed([at[0] - 0.35, at[1], at[2] - 0.35], [0.7, 0.9, 0.7], CRAG[1], false);
    w.boxed([at[0] - 0.5, at[1] + 0.9, at[2] - 0.5], [1.0, 0.35, 1.0], EMBERS, false);
    let rows: &'static [&'static str] = if (t * 8.0 + at[2]).sin() > 0.0 { &FIRE_HIGH } else { &FIRE_LOW };
    w.sprites.push(Sprite { at: add(at, [0.0, 1.7, 0.0]), across: [0.09, 0.0, 0.0], up: [0.0, 0.09, 0.0], rows, colours: &ITEMS, lit: true });
    w.glows.push((add(at, [0.0, 1.6, 0.0]), 5.0, [255, 140, 50], 0.22));
    sparks(w, add(at, [0.0, 2.5, 0.0]), t, 6, 3.0);
}

/// The ledge: a strip of mossy cut stone along a cliff over the chasm from block `zs[0]` to
/// `zs[1]`, its top at 0, a spire of rock narrowing under it, the cliff rising at its left and a
/// brazier every eight blocks.
fn ledge(w: &mut World, zs: [i32; 2], t: f32) {
    for (x, z) in (-2..2).flat_map(|x| (zs[0]..zs[1]).map(move |z| (x, z))) {
        // (Its outer edge crumbles here and there.)
        if (x == 1 || x == -2) && hash(x, z) % 5 == 0 {
            continue;
        }
        w.put([x, -1, z], [CUT_STONE, CUT_STONE, MOSSY][hash(x, z) % 3]);
    }
    let (z0, len) = (zs[0] as f32, (zs[1] - zs[0]) as f32);
    for (k, (half, from, to)) in [(3.4, -5.0, -1.0), (2.6, -12.0, -5.0), (1.8, -40.0, -12.0)].into_iter().enumerate() {
        w.boxed([-half, from, z0], [2.0 * half, to - from, len], CRAG[k % 2], false);
    }
    for z in (zs[0]..zs[1]).step_by(5) {
        let n = hash(z, 77);
        w.boxed([-16.0 + 2.0 * rnd(n, 79), -40.0, z as f32], [14.0 - 2.0 * rnd(n, 79), 52.0 + 18.0 * rnd(n, 78), 5.0], CRAG[n % 2], false);
        // (Crags standing out of its face above his head, and a patch of moss on it.)
        w.boxed([-3.6, 3.6 + 9.0 * rnd(n, 81), z as f32 + rnd(n, 82)], [1.8, 1.4 + 2.0 * rnd(n, 83), 2.2], CRAG[(n + 1) % 2], false);
        if rnd(n, 84) < 0.5 {
            w.boxed([-2.4, 0.0, z as f32 + 1.0], [0.4, 0.6 + 1.2 * rnd(n, 85), 2.0], MOSSY, false);
        }
    }
    for z in (zs[0]..zs[1]).filter(|z| z.rem_euclid(8) == 3) {
        brazier(w, [-1.4, 0.0, z as f32], t);
    }
}

/// The island across the chasm: grass over a hanging heap of earth, a tree, and the brazier that
/// waits on it.
fn far_island(w: &mut World, t: f32) {
    w.boxed([-8.0, -1.6, GAP[1]], [16.0, 1.6, 22.0], ISLAND, false);
    w.boxed([-6.0, -4.0, GAP[1] + 2.0], [12.0, 2.4, 18.0], DIRT, false);
    w.boxed([-3.5, -7.5, GAP[1] + 5.0], [7.0, 3.5, 10.0], DIRT, false);
    w.boxed([-1.5, -12.0, GAP[1] + 8.0], [3.0, 4.5, 4.0], SLATE, false);
    w.boxed([4.4, 0.0, GAP[1] + 12.0], [1.2, 5.0, 1.2], BARK, false);
    w.boxed([2.4, 4.6, GAP[1] + 10.0], [5.2, 3.0, 5.2], BLOSSOM, false);
    w.boxed([3.4, 7.4, GAP[1] + 11.0], [3.2, 2.0, 3.2], BLOSSOM, false);
    brazier(w, [-3.0, 0.0, GAP[1] + 7.0], t);
}

/// Night over the chasm: the ledge from block `zs[0]` to the gap, the island beyond it, and the
/// moon, huge, low and far ahead, the one light of the sky.
fn night(w: &mut World, zs: [i32; 2], t: f32) {
    w.sun = Some(MOON_WAY);
    ledge(w, zs, t);
    far_island(w, t);
    pixel_moon(w, [0.0, 30.0, 160.0], 5.0);
}

/// The love he carries: a glowing heart held out at `at` (a lamp that lights the ledge and him),
/// and sparkles left in the air where it has been.
fn heart(w: &mut World, at: V3, t: f32) {
    let size = 0.12 * (1.0 + 0.08 * (t * 6.0).sin());
    w.sprites.push(Sprite { at, across: [size, 0.0, 0.0], up: [0.0, size, 0.0], rows: &HEART_ITEM, colours: &ITEMS, lit: true });
    w.glows.push((at, 6.0, [255, 90, 130], 0.3 + 0.05 * (t * 6.0).sin()));
}

/// How he runs along the ledge with the heart before him, or, `leap`, leaps with it.
fn running(t: f32, leap: bool) -> Pose {
    let swing = (t * 9.0).sin();
    if leap {
        Pose { head: [0.0, 0.2], arms: [[2.0, 0.15], [2.0, -0.15]], legs: [0.9, -0.6] }
    } else {
        Pose { head: [0.0, 0.0], arms: [[2.6, 0.1], [2.6, -0.1]], legs: [0.8 * swing, -0.8 * swing] }
    }
}

/// The ledge: he runs along it toward the moon with the heart before him, the eye swinging round
/// to his side, the words standing behind him.
fn light_path(cx: &mut Cx, now: &Now, s: f32, span: f32) {
    let t = cx.t;
    let (turn, low) = (smooth(s / span * 1.3), smooth(s / span * 1.25));
    let boy = [0.0, 0.0, -16.0 + 3.5 * s];
    let a = 1.1 * turn;
    let (d, h) = (mix(8.5, 3.6, low), mix(7.0, 1.4, low));
    let eye = Eye::new(cx, add(boy, [d * a.sin(), h, -d * a.cos()]), add(boy, [0.0, mix(-0.4, 1.0, low), 0.0]), 0.1 * (1.0 - low));
    let mut w = World::default();
    night(&mut w, [-44, GAP[0] as i32], t);
    let pose = running(t, false);
    figure(&mut w, Who::Boy, boy, [PI, 0.0, 0.0], 1.0, &pose, 1.0);
    heart(&mut w, add(boy, [0.0, 2.7, 0.6]), t);
    trail(&mut w, &|at| add(boy, [0.0, 2.7, 0.6 - 3.5 * (t - at)]), t, [255, 110, 150], 0.15);
    petals(&mut w, boy, t, [255, 160, 200]);
    draw(cx, &w, &eye, &NIGHT, &STILL_WORLD);
    // (The words: capitals in a row standing behind him, each as it is sung.)
    let parts: Vec<(usize, String)> = (0..3).map(|k| (k, now.span(k, k + 1, N).to_uppercase())).collect();
    let ems: Vec<f32> = parts.iter().map(|(_, p)| text(Face::Serif, p).width).collect();
    let size = (1500.0 / (ems.iter().sum::<f32>() + 0.6)).min(150.0);
    let wides: Vec<f32> = ems.iter().map(|e| e * size).collect();
    let gap = 0.3 * size;
    let mut x = -(wides.iter().sum::<f32>() + gap * 2.0) / 2.0 - 60.0 * turn + 40.0;
    let free = clear_of(bones(&eye, boy, [PI, 0.0, 0.0], 1.0, &pose));
    for ((k, p), wide) in parts.iter().zip(&wides) {
        let since = now.since(*k, N);
        let on = smooth(since / 0.12);
        if on > 0.0 {
            let m = cx.out.mark();
            let pop = 1.0 + 0.12 * (1.0 - spring(since, 0.3, 0.6)).max(0.0);
            painted(cx, Face::Serif, p, vec2(x + wide / 2.0, 40.0 + 18.0 * (1.0 - on)), size * pop, 0.0, move |_| holo::a(Color32::from_rgb(238, 234, 228), on));
            cx.out.keep(m, &free);
        }
        x += wide + gap;
    }
    vignette(cx, 0.4);
}

/// The moon: a great disc of pixels in the night, the word big over it, the boy a dark
/// silhouette leaping from the ledge's end across it with his heart a lamp before him; then the
/// eye slides on along the chasm.
fn the_moon(cx: &mut Cx, now: &Now, s: f32, span: f32) {
    let t = cx.t;
    let p = s / span;
    let slide = smooth((p - 0.55) / 0.45);
    let grow = 0.3 + 0.95 * spring(s.max(0.0), 0.3, 0.55);
    let eye = Eye::new(cx, [mix(0.0, 6.5, slide), mix(2.6, 1.6, slide), 0.0], [mix(0.0, 6.0, slide), mix(3.0, 2.6, slide), 28.0], 0.0);
    let mut w = World::default();
    w.sun = Some(MOON_WAY);
    pixel_moon(&mut w, [0.0, 3.0, 28.0], grow);
    ledge(&mut w, [-30, 8], t);
    let run = smooth(p);
    let foot = [mix(1.6, -1.6, run) + 3.0 * slide, mix(0.9, 1.6, (run * PI).sin()), 6.0];
    let pose = Pose { head: [0.0, 0.2], arms: [[2.1, 0.25], [-0.9, 0.5]], legs: [0.9, -1.0] };
    let angles = [1.25 + 0.2 * (t * 2.0).sin(), 0.35, 0.25];
    figure(&mut w, Who::Boy, foot, angles, 1.5, &pose, 0.45);
    heart(&mut w, add(foot, [0.0, 2.0, 0.9]), t);
    draw(cx, &w, &eye, &NIGHT, &STILL_WORLD);
    let free = clear_of(bones(&eye, foot, angles, 1.5, &pose));
    let on = smooth(s / 0.1);
    let m = cx.out.mark();
    painted(cx, Face::Serif, &now.text(3, N).to_uppercase(), vec2(-150.0 * slide, 50.0), 150.0 * (0.7 + 0.3 * grow), 0.0, move |_| holo::a(Color32::from_rgb(58, 52, 58), on));
    cx.out.keep(m, &free);
    vignette(cx, 0.35);
}

/// Where the boy is `at` a moment of the run: along the ledge, then, as the warp begins, in the
/// leap across the gap (an arc as high as the gap is wide is long, a fifth of it).
fn runner(now: &Now) -> impl Fn(f32) -> V3 {
    let (go, warp) = (now.t - now.since(4, N), now.t - now.since(9, N));
    move |at| {
        let z = 7.0 * (at - go).max(0.0) - 2.0 + 5.0 * (at - warp).max(0.0);
        let u = ((z - GAP[0]) / (GAP[1] - GAP[0])).clamp(0.0, 1.0);
        [0.0, 0.2 * (GAP[1] - GAP[0]) * (PI * u).sin(), z]
    }
}

/// The ledge with the boy running up it, a heart before him, the words floating by, and the
/// chasm of stars either side; with `warp` he leaps the gap to the island as the stars rush out
/// and the last word burns.
fn the_floor(cx: &mut Cx, now: &Now, warp: bool) {
    let t = cx.t;
    let run = runner(now);
    let boy = run(t);
    let eye = Eye::new(cx, add(boy, [0.5 * (t * 1.3).sin(), 2.5, -4.2]), add(boy, [0.0, 1.3, 9.0]), 0.06 * (t * 0.9).sin());
    let mut w = World::default();
    night(&mut w, [(boy[2] / 8.0).floor() as i32 * 8 - 16, GAP[0] as i32], t);
    islands(&mut w, boy[2], t);
    items(&mut w, boy[2], t);
    figure(&mut w, Who::Boy, boy, [PI, 0.0, 0.0], 1.0, &running(t, boy[1] > 0.0), 1.0);
    heart(&mut w, add(boy, [0.0, 2.7, 0.6]), t);
    // (Motes of the heart left in the air along his way, and petals on the wind.)
    trail(&mut w, &|at| add(run(at), [0.0, 2.7, 0.6]), t, [255, 110, 150], 0.15);
    petals(&mut w, boy, t, [255, 160, 200]);
    draw(cx, &w, &eye, &NIGHT, &STILL_WORLD);
    if warp {
        streaks(cx, Color32::from_rgb(236, 232, 255), 0.9 * smooth(now.since(9, N) / 0.2));
        burning(cx, now);
    }
    floating_words(cx, now);
    vignette(cx, 0.45);
}

/// A mushroom of blocks standing on `foot`.
fn mushroom(w: &mut World, foot: V3, size: f32) {
    w.boxed(add(foot, [-0.2 * size, 0.0, -0.2 * size]), [0.4 * size, 0.9 * size, 0.4 * size], STEM, false);
    w.boxed(add(foot, [-0.9 * size, 0.9 * size, -0.9 * size]), [1.8 * size, 0.4 * size, 1.8 * size], CAP, false);
    w.boxed(add(foot, [-0.55 * size, 1.3 * size, -0.55 * size]), [1.1 * size, 0.3 * size, 1.1 * size], CAP, false);
    w.glows.push((add(foot, [0.0, 1.0 * size, 0.0]), 3.0 * size, [255, 90, 90], 0.08));
}

/// The sung words of the floor as glowing pixel letters (red, pink, lavender) floating in from
/// the middle to a place of their own on either side of the path; each stands clear of the others
/// and fades two words later.
fn floating_words(cx: &mut Cx, now: &Now) {
    let half = cx.half.x;
    let places: [(usize, Vec2, [u8; 3]); 5] = [
        (4, vec2(-1.0, -300.0), RED_WORD),
        (5, vec2(-1.0, -120.0), RED_WORD),
        (6, vec2(1.0, -290.0), PINK_WORD),
        (7, vec2(-1.0, -300.0), LAVENDER_WORD),
        (8, vec2(1.0, -120.0), LAVENDER_WORD),
    ];
    for (k, to, rgb) in places {
        let since = now.since(k, N);
        let gone = if k < 8 { smooth(now.since(k + 2, N) / 0.2) } else { smooth((since - 1.5) / 0.3) };
        let a = smooth(since / 0.1) * (1.0 - gone);
        if a <= 0.0 {
            continue;
        }
        let word = now.text(k, N).to_uppercase();
        let cell = (21.0f32).min(0.4 * half / cut(&word).wide.max(1.0) * 2.0);
        let come = spring(since, 0.35, 0.7);
        // (Against its side of the screen, the whole word inside it.)
        let to = vec2(to.x * (0.96 * half - 0.52 * cut(&word).wide * cell), to.y);
        let (at, cell) = (vec2(0.0, -60.0) * (1.0 - come) + to * come, cell * (0.5 + 0.5 * come));
        let colour = |m: f32, row: i32| holo::a(holo::mix(Color32::from_rgb(rgb[0], rgb[1], rgb[2]), Color32::WHITE, m * (0.25 + 0.45 * row as f32 / (ROWS - 1.0))), a);
        let m = cx.out.mark();
        pixel_word(cx, &word, at, cell * 1.12, &|_, _| holo::a(Color32::from_rgb(rgb[0], rgb[1], rgb[2]), 0.55 * a));
        cx.out.soften(m, 1.6 * cell * cx.u);
        pixel_word(cx, &word, at, cell, &|_, row| colour(1.0, row));
    }
}

/// Islands floating in the chasm beside the ledge: stone and grass with a mushroom, a pink tree, a
/// dark spire.
fn islands(w: &mut World, zb: f32, t: f32) {
    let first = (zb / 18.0).floor() as i32 - 1;
    for n in first..first + 5 {
        let k = (n + 40) as usize;
        let side = if n % 2 == 0 && n * 18 > GAP[0] as i32 { -1.0 } else { 1.0 };
        let at = [side * (8.5 + 3.0 * rnd(k, 461)), -1.4 + 2.5 * rnd(k, 462) + 0.25 * (t * 0.8 + n as f32).sin(), n as f32 * 18.0 + 5.0 * rnd(k, 463)];
        w.boxed(at, [3.0, 1.0, 3.0], ISLAND, false);
        w.boxed(add(at, [0.7, -1.0, 0.7]), [1.6, 1.0, 1.6], DIRT, false);
        match n.rem_euclid(3) {
            0 => mushroom(w, add(at, [1.5, 1.0, 1.5]), 1.0),
            1 => {
                w.boxed(add(at, [1.2, 1.0, 1.2]), [0.6, 1.6, 0.6], BARK, false);
                w.boxed(add(at, [0.2, 2.6, 0.2]), [2.6, 1.4, 2.6], BLOSSOM, false);
            }
            _ => {
                w.boxed(add(at, [1.0, 1.0, 1.0]), [1.0, 2.8, 1.0], SLATE, false);
                w.boxed(add(at, [1.2, 3.8, 1.2]), [0.6, 1.0, 0.6], SLATE, false);
            }
        }
    }
}

/// Hearts, stars, potions and gems floating over the chasm, bobbing.
fn items(w: &mut World, zb: f32, t: f32) {
    let kinds: [(&'static [&'static str], f32); 4] = [(&HEART_ITEM, 0.12), (&STAR_ITEM, 0.1), (&POTION_ITEM, 0.1), (&GEM_ITEM, 0.12)];
    let first = (zb / 3.0).floor() as i32;
    for n in first..first + 22 {
        let k = (n + 100) as usize;
        let (rows, size) = kinds[k % 4];
        if rnd(k, 471) < 0.25 {
            continue;
        }
        let at = [3.0 + 7.0 * rnd(k, 473), 1.0 + 4.6 * rnd(k, 474) + 0.3 * (t * 1.6 + k as f32).sin(), n as f32 * 3.0 + 3.0 * rnd(k, 475)];
        w.sprite(at, size, rows, &ITEMS);
    }
}

/// The last word: great letters of pixels in flame, a dark edge round them, and a glow.
fn burning(cx: &mut Cx, now: &Now) {
    let since = now.since(9, N);
    let rise = spring(since, 0.35, 0.55);
    let word = now.text(9, N).to_uppercase();
    let at = vec2(0.0, 300.0 + 150.0 * (1.0 - rise));
    let cell = (1500.0 / cut(&word).wide.max(10.0)).min(30.0);
    let a = smooth(since / 0.06);
    let flame = move |_: i32, row: i32| {
        let k = row as f32 / (ROWS - 1.0);
        holo::a(Color32::from_rgb(255, (110.0 + 130.0 * k) as u8, (30.0 + 70.0 * k * k) as u8), a)
    };
    let m = cx.out.mark();
    pixel_word(cx, &word, at, cell * 1.12, &|_, _| holo::a(Color32::from_rgb(255, 110, 20), 0.9 * a));
    cx.out.soften(m, 0.7 * cell * cx.u);
    for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (0.0, 1.4)] {
        pixel_word(cx, &word, at + vec2(dx, dy) * 0.16 * cell, cell, &|_, _| holo::a(Color32::from_rgb(58, 26, 64), a));
    }
    pixel_word(cx, &word, at, cell, &flame);
}
