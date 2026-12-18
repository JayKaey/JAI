//! Fairy's film: the path of light, the moon, the floor of squares, the warp.

use super::*;

/// How many words the video's line had.
const N: usize = 10;

/// Violet space: the sky, the haze and the light of the first shot.
const VIOLET: Air = Air { sky: [[26, 14, 70], [74, 48, 156]], haze: [66, 42, 142], fades: [14.0, 80.0], light: [0.86, 0.8, 1.0], stars: true, moon: false };
/// Black space with stars: the floor of squares floats in it.
const VOID: Air = Air { sky: [[0, 0, 2], [3, 2, 7]], haze: [4, 3, 9], fades: [40.0, 150.0], light: [1.0, 0.97, 0.99], stars: true, moon: false };

const MASS: [Block; 3] = [made([92, 62, 188], 0.34, Pattern::Stone), made([118, 88, 214], 0.3, Pattern::Stone), made([44, 28, 104], 0.3, Pattern::Stone)];
const LIGHT_PATH: Block = made([232, 230, 238], 0.05, Pattern::Cut);
const FLECK: Block = one([214, 204, 236], 0.2);
const MOON_PALE: Block = Block { lit: true, ..one([252, 252, 255], 0.02) };
const MOON_CRATER: Block = Block { lit: true, ..one([196, 206, 232], 0.02) };
const MOON_HAZY: Block = Block { lit: true, ..one([226, 232, 248], 0.02) };
const BLACK_SQ: Block = made([22, 22, 28], 0.04, Pattern::Cut);
const WHITE_SQ: Block = made([238, 238, 242], 0.04, Pattern::Cut);
const ORANGE_PATCH: Block = one([218, 106, 38], 0.16);
const NETHER: Block = made([112, 38, 52], 0.3, Pattern::Stone);
const GREEN_PATCH: Block = Block { top: [76, 150, 58], side: [76, 150, 58], low: [60, 120, 44], rim: None, grain: 0.22, pattern: Pattern::Leaves, lit: false };
const SLATE: Block = made([62, 62, 76], 0.2, Pattern::Stone);
const CAP: Block = made([206, 38, 48], 0.14, Pattern::Fine);
const STEM: Block = one([236, 226, 206], 0.06);
const ISLAND: Block = Block { top: [98, 150, 66], side: [104, 76, 56], low: [78, 56, 42], rim: Some([98, 150, 66]), grain: 0.22, pattern: Pattern::Fine, lit: false };
/// The glowing colours of the floating words: red, pink, lavender.
const RED_WORD: [u8; 3] = [255, 70, 84];
const PINK_WORD: [u8; 3] = [255, 130, 222];
const LAVENDER_WORD: [u8; 3] = [184, 136, 255];

/// The little pictures that float over the path: a heart, a star, a potion, a gem; a cobweb.
const HEART_ITEM: [&str; 6] = [".rr.rr.", "rwrrrrr", "rrrrrrr", ".rrrrr.", "..rrr..", "...r..."];
const STAR_ITEM: [&str; 7] = ["...y...", "...y...", "yyyyyyy", ".yyyyy.", "..yyy..", ".yy.yy.", ".y...y."];
const POTION_ITEM: [&str; 8] = ["..kk...", "...b...", "..bbb..", ".bwbbb.", ".bbbbb.", ".bbbbb.", "..bbb..", "......."];
const GEM_ITEM: [&str; 5] = [".ccc.", "cwcsc", "csccs", ".csc.", "..c.."];
const FIRE_HIGH: [&str; 9] = ["...o....", "...oo.o.", "..ooo.oo", ".oooooo.", ".ooyyoo.", "oooyyooo", "ooyyyyoo", "ooyyyyoo", ".oyyyyo."];
const FIRE_LOW: [&str; 9] = ["........", ".o..o...", ".oo.oo..", ".oooooo.", "oooooooo", "ooyyyooo", "ooyyyyoo", "ooyyyyoo", ".oyyyyo."];
const WEB: [&str; 7] = ["w..w..w", ".w.w.w.", "..www..", "wwwwwww", "..www..", ".w.w.w.", "w..w..w"];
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

/// Daring: a path of light into violet space, the huge pixel moon with the boy leaping over it, the
/// floor of squares with the words floating by, and the warp.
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

/// A shaft of light falling from the top right across the screen, `strong` (0-1).
fn spotlight(cx: &mut Cx, strong: f32) {
    let (mid, u, fade) = (cx.mid, cx.u, cx.fade);
    let (apex, dir) = (vec2(520.0, -620.0), vec2(-0.72, 0.69));
    let side = vec2(-dir.y, dir.x);
    let m = cx.out.mark();
    cx.out.net(9, 10, &|x, y| {
        let wide = 90.0 + 760.0 * y;
        let edge = (PI * x).sin();
        let a = (strong * 0.8 * edge * (1.0 - 0.4 * y) * fade).clamp(0.0, 1.0);
        (mid + (apex + dir * y * 1250.0 + side * (x - 0.5) * wide * 2.0) * u, colour([255.0, 244.0, 224.0, a]))
    });
    cx.out.soften(m, 45.0 * u);
}

/// The path of light: white blocks into violet space, the boy walking along it toward us while
/// the eye swings round to his side, a shaft of light falling, the words standing behind him.
fn light_path(cx: &mut Cx, now: &Now, s: f32, span: f32) {
    let t = cx.t;
    let (turn, low) = (smooth(s / span * 1.3), smooth(s / span * 1.25));
    let boy = [0.0, 0.0, -3.0 * s];
    let a = 1.4 * turn;
    let (d, h) = (mix(8.5, 3.6, low), mix(7.0, 1.4, low));
    let eye = Eye::new(cx, add(boy, [d * a.sin(), h, -d * a.cos()]), add(boy, [0.0, mix(-0.4, 1.0, low), 0.0]), 0.1 * (1.0 - low));
    let mut w = World::default();
    // (The path: slabs of two blocks round the boy, so that it slides under him as he walks.)
    let z0 = (boy[2] / 2.0).floor() as i32 * 2;
    for k in -14..14 {
        w.boxed([-1.2, -0.7, (z0 + 2 * k) as f32], [2.4, 0.7, 2.0], LIGHT_PATH, false);
    }
    // (Violet space: a mass of blocks all round, wider the further off, and white flecks.)
    for k in 0..520 {
        let (az, up) = (rnd(k, 401) * TAU, rnd(k, 402) - 0.45);
        let far = 5.0 + 34.0 * rnd(k, 403).powf(0.8);
        let (sx, sy) = (0.5 + 2.4 * rnd(k, 404) * far / 30.0, 0.5 + 2.2 * rnd(k, 405) * far / 30.0);
        let at = add(boy, [az.cos() * far, up * far * 0.9, az.sin() * far]);
        if at[0].abs() < 2.4 && at[1] < 1.0 {
            continue;
        }
        w.boxed(at, [sx, sy, sx], if k % 11 == 0 { FLECK } else { MASS[k % 3] }, false);
    }
    for k in 0..420 {
        let (az, up) = (rnd(k, 411) * TAU, rnd(k, 412) - 0.4);
        let far = 3.0 + 30.0 * rnd(k, 413);
        w.speck(add(boy, [az.cos() * far, up * far, az.sin() * far]), 0.1 + 0.16 * rnd(k, 414), [248, 244, 255], 0.6 + 0.4 * rnd(k, 415), false);
    }
    let swing = (t * 9.0).sin();
    let pose = Pose { arms: [[-0.9 * swing, 0.1], [0.9 * swing, 0.1]], legs: [0.8 * swing, -0.8 * swing], head: [0.0, 0.0] };
    figure(&mut w, Who::Boy, boy, [0.0; 3], 1.0, &pose, 1.0);
    w.glows.push((add(boy, [0.0, 1.0, 0.0]), 9.0, [200, 180, 255], 0.12));
    draw(cx, &w, &eye, &VIOLET, &STILL_WORLD);
    spotlight(cx, smooth((s / span - 0.15) / 0.35));
    // (The words: capitals in a row standing behind him, each as it is sung.)
    let parts: Vec<(usize, String)> = (0..3).map(|k| (k, now.span(k, k + 1, N).to_uppercase())).collect();
    let ems: Vec<f32> = parts.iter().map(|(_, p)| text(Face::Serif, p).width).collect();
    let size = (1500.0 / (ems.iter().sum::<f32>() + 0.6)).min(150.0);
    let wides: Vec<f32> = ems.iter().map(|e| e * size).collect();
    let gap = 0.3 * size;
    let mut x = -(wides.iter().sum::<f32>() + gap * 2.0) / 2.0 - 60.0 * turn + 40.0;
    let free = clear_of(bones(&eye, boy, [0.0; 3], 1.0, &pose));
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

/// The moon: a great disc of pixels in black space, the word big over it, the boy a black
/// silhouette leaping across it; then the eye slides on and the floor of squares appears under it.
fn the_moon(cx: &mut Cx, now: &Now, s: f32, span: f32) {
    let t = cx.t;
    let p = s / span;
    let slide = smooth((p - 0.55) / 0.45);
    let grow = 0.3 + 0.95 * spring(s.max(0.0), 0.3, 0.55);
    let eye = Eye::new(cx, [mix(0.0, 6.5, slide), mix(2.6, 1.6, slide), 0.0], [mix(0.0, 6.0, slide), mix(3.0, 2.6, slide), 28.0], 0.0);
    let mut w = World::default();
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
    w.cells(&cells, [-0.5 * grow, 3.0 - 0.5 * grow, 28.0], [[grow, 0.0, 0.0], [0.0, grow, 0.0], [0.0, 0.0, 1.0]], 1.5, &craters, &|_| ([0.0; 3], 1.0));
    w.glows.push(([0.0, 3.0, 26.0], 22.0, [210, 224, 255], 0.4));
    // (Black space about it keeps a few violet blocks from the shot before.)
    if p < 0.25 {
        for k in 0..40 {
            w.boxed([(rnd(k, 431) - 0.5) * 60.0, (rnd(k, 432) - 0.5) * 34.0 + 3.0, 22.0 + 10.0 * rnd(k, 433)], [1.2, 1.2, 1.2], MASS[k % 3], false);
        }
    }
    if slide > 0.0 {
        floor_of_squares(&mut w, [-2, 2], [-2, 40], -0.8 - 4.0 * (1.0 - smooth(slide * 1.4)));
        mushroom(&mut w, [-3.2, -0.8, 5.5], 1.0);
    }
    let run = smooth(p);
    let foot = [mix(1.6, -1.6, run) + 3.0 * slide, mix(0.9, 1.6, (run * PI).sin()), 6.0];
    let pose = Pose { head: [0.0, 0.2], arms: [[2.1, 0.25], [-0.9, 0.5]], legs: [0.9, -1.0] };
    let angles = [1.25 + 0.2 * (t * 2.0).sin(), 0.35, 0.25];
    figure(&mut w, Who::Boy, foot, angles, 1.5, &pose, 0.45);
    draw(cx, &w, &eye, &VOID, &STILL_WORLD);
    let free = clear_of(bones(&eye, foot, angles, 1.5, &pose));
    let on = smooth(s / 0.1);
    let m = cx.out.mark();
    painted(cx, Face::Serif, &now.text(3, N).to_uppercase(), vec2(-150.0 * slide, 50.0), 150.0 * (0.7 + 0.3 * grow), 0.0, move |_| holo::a(Color32::from_rgb(58, 52, 58), on));
    cx.out.keep(m, &free);
    vignette(cx, 0.35);
}

/// A mushroom of blocks standing on `foot`.
fn mushroom(w: &mut World, foot: V3, size: f32) {
    w.boxed(add(foot, [-0.2 * size, 0.0, -0.2 * size]), [0.4 * size, 0.9 * size, 0.4 * size], STEM, false);
    w.boxed(add(foot, [-0.9 * size, 0.9 * size, -0.9 * size]), [1.8 * size, 0.4 * size, 1.8 * size], CAP, false);
    w.boxed(add(foot, [-0.55 * size, 1.3 * size, -0.55 * size]), [1.1 * size, 0.3 * size, 1.1 * size], CAP, false);
    w.glows.push((add(foot, [0.0, 1.0 * size, 0.0]), 3.0 * size, [255, 90, 90], 0.08));
}

/// The floor of black and white squares between x in `xs` and z in `zs`, at height `y`.
fn floor_of_squares(w: &mut World, xs: [i32; 2], zs: [i32; 2], y: f32) {
    for (x, z) in (xs[0]..xs[1]).flat_map(|x| (zs[0]..zs[1]).map(move |z| (x, z))) {
        w.boxed([x as f32, y - 1.0, z as f32], [1.0, 1.0, 1.0], if (x + z) % 2 == 0 { BLACK_SQ } else { WHITE_SQ }, false);
    }
}

/// What the floor is at a square: black and white along the middle, patches of grass, sand, stone
/// and the nether either side of it where it begins and again further on; None is space.
fn ground(x: i32, z: i32) -> Option<Block> {
    if (-2..2).contains(&x) {
        return Some(if (x + z) % 2 == 0 { BLACK_SQ } else { WHITE_SQ });
    }
    let patch = (-10..70).contains(&z);
    let (cx, cz) = ((x + 40).div_euclid(3), (z + 40).div_euclid(3));
    (patch && x.abs() <= 7 && hash(cx, cz) % 5 != 0).then(|| [GREEN_PATCH, SAND, ORANGE_PATCH, NETHER, SLATE, GREEN_PATCH][hash(cz, cx) % 6])
}

/// The floor of squares floating in black space with the boy running up it, words floating by,
/// items and fire and cobwebs; with `warp` the stars rush out and the last word burns.
fn the_floor(cx: &mut Cx, now: &Now, warp: bool) {
    let t = cx.t;
    let speed = 7.0 + if warp { 5.0 } else { 0.0 };
    let zb = speed * now.since(4, N).max(0.0) - 2.0;
    let boy = [0.0, 0.0, zb];
    let eye = Eye::new(cx, add(boy, [0.5 * (t * 1.3).sin(), 2.5, -4.2]), add(boy, [0.0, 1.3, 9.0]), 0.06 * (t * 0.9).sin());
    let mut w = World::default();
    for (x, z) in (-8..8).flat_map(|x| ((zb as i32 - 8)..(zb as i32 + 62)).map(move |z| (x, z))) {
        if let Some(block) = ground(x, z) {
            w.put([x, -1, z], block);
        }
    }
    // (The moon of the shot before stands left of the start and is run past.)
    if now.since(4, N) < 1.5 {
        let cells: Vec<[i32; 2]> = (-7..=7).flat_map(|i| (-7..=7).map(move |j| [i, j])).filter(|[i, j]| ((i * i + j * j) as f32).sqrt() < 6.5 + 0.5 * (rnd(hash(*i, *j), 421) - 0.5)).collect();
        w.cells(&cells, [-12.5, 0.5, 4.0], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], 1.5, &|[i, j]| if hash(i, j) % 6 == 0 { MOON_CRATER } else { MOON_PALE }, &|_| ([0.0; 3], 1.0));
        w.glows.push(([-6.0, 7.0, 3.0], 14.0, [210, 224, 255], 0.3));
    }
    islands(&mut w, zb, t);
    items(&mut w, zb, t);
    // (Fire and cobwebs along the patches either side of the path, as the boy runs by.)
    let first = (zb / 2.0).floor() as i32 - 1;
    for n in first..first + 16 {
        let k = (n + 200) as usize;
        let side = if rnd(k, 441) < 0.5 { -1.0 } else { 1.0 };
        let at = [side * (2.3 + 3.5 * rnd(k, 442)), 0.0, n as f32 * 2.0 + 1.5 * rnd(k, 443)];
        if ground(at[0] as i32, at[2] as i32).is_none() {
            continue;
        }
        if rnd(k, 444) < 0.6 {
            let rows: &'static [&'static str] = if (t * 8.0 + 3.0 * rnd(k, 445)).sin() > 0.0 { &FIRE_HIGH } else { &FIRE_LOW };
            w.sprites.push(Sprite { at: add(at, [0.0, 0.6, 0.0]), across: [0.1, 0.0, 0.0], up: [0.0, 0.1, 0.0], rows, colours: &ITEMS, lit: true });
            w.glows.push((add(at, [0.0, 0.8, 0.0]), 3.0, [255, 130, 40], 0.1));
        } else {
            w.sprites.push(Sprite { at: add(at, [0.0, 0.05, 0.0]), across: [0.22, 0.0, 0.0], up: [0.0, 0.0, 0.22], rows: &WEB, colours: &ITEMS, lit: false });
        }
    }
    figure(&mut w, Who::Boy, boy, [PI, 0.0, 0.0], 1.0, &Pose::walk(t * 1.8, 4.2, 1.0), 1.0);
    w.glows.push((add(boy, [0.0, 1.0, 0.0]), 5.0, [255, 240, 220], 0.08));
    draw(cx, &w, &eye, &VOID, &STILL_WORLD);
    if warp {
        streaks(cx, Color32::from_rgb(236, 232, 255), 0.9 * smooth(now.since(9, N) / 0.2));
        burning(cx, now);
    }
    floating_words(cx, now);
    vignette(cx, 0.45);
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

/// Islands floating in space beside the floor: stone and grass with a mushroom, a pink tree, a
/// dark spire.
fn islands(w: &mut World, zb: f32, t: f32) {
    let first = (zb / 18.0).floor() as i32 - 1;
    for n in first..first + 5 {
        let k = (n + 40) as usize;
        let side = if n % 2 == 0 { -1.0 } else { 1.0 };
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

/// Hearts, stars, potions and gems floating over the floor, bobbing.
fn items(w: &mut World, zb: f32, t: f32) {
    let kinds: [(&'static [&'static str], f32); 4] = [(&HEART_ITEM, 0.12), (&STAR_ITEM, 0.1), (&POTION_ITEM, 0.1), (&GEM_ITEM, 0.12)];
    let first = (zb / 3.0).floor() as i32;
    for n in first..first + 22 {
        let k = (n + 100) as usize;
        let (rows, size) = kinds[k % 4];
        if rnd(k, 471) < 0.25 {
            continue;
        }
        let side = if rnd(k, 472) < 0.5 { -1.0 } else { 1.0 };
        let at = [side * (1.5 + 7.0 * rnd(k, 473)), 1.0 + 4.6 * rnd(k, 474) + 0.3 * (t * 1.6 + k as f32).sin(), n as f32 * 3.0 + 3.0 * rnd(k, 475)];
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
