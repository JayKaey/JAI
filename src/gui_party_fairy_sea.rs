//! Fairy's film: the path drawn as a heart, the heart of glass, the chain and the hook, the sea.

use super::*;
use std::sync::OnceLock;

/// How many words the video's line had.
const N: usize = 11;

/// The letters laid on the path: pink blocks with a darker edge.
const LETTER: Block = made([255, 196, 224], 0.04, Pattern::Cut);
/// Red flowers in the forest's floor, and its leaves.
const BUSH_RED: Block = made([204, 30, 42], 0.3, Pattern::Leaves);
const FOREST: Block = made([60, 128, 44], 0.22, Pattern::Leaves);
const FOREST_DARK: Block = made([48, 108, 40], 0.22, Pattern::Leaves);
const GROUND: Block = made([52, 112, 40], 0.2, Pattern::Fine);
/// The two squares of the path.
const CHECK: [Block; 2] = [one([238, 238, 234], 0.03), one([32, 32, 38], 0.03)];
/// The wall of the heart drawn in the forest: its red edge and its pink top.
const WALL_RED: Block = one([220, 52, 70], 0.06);
const WALL_PINK: Block = one([252, 152, 180], 0.05);
/// The sea of the night, and gold.
const NIGHT_SEA: Block = one([96, 48, 146], 0.0);
const GOLD: Block = light([255, 206, 128]);
const BEAD: Block = light([238, 160, 120]);
/// The sea floor and its roses.
const SEA_SAND: Block = one([226, 210, 154], 0.1);
/// The height of the water's face over the sea floor, and the line of the hook, and a stone.
const SURFACE: f32 = 40.0;
const SILK: Block = light([232, 238, 252]);
const ROCK: Block = made([104, 112, 120], 0.22, Pattern::Fine);
const SEA_SAND_PALE: Block = one([238, 224, 172], 0.1);
/// A rose seen from above: petals curling in to its heart, in four colourings.
const ROSE: [&str; 7] = [".aaaaa.", "abbbbca", "abddcba", "abdcdba", "abcddba", "acbbbba", ".aaaaa."];
const ROSE_COLOURS: [[(u8, [u8; 4]); 4]; 4] = [
    [(b'a', [150, 14, 44, 255]), (b'b', [214, 34, 70, 255]), (b'c', [246, 84, 108, 255]), (b'd', [186, 20, 56, 255])],
    [(b'a', [214, 96, 130, 255]), (b'b', [255, 150, 178, 255]), (b'c', [255, 210, 224, 255]), (b'd', [236, 120, 154, 255])],
    [(b'a', [200, 190, 190, 255]), (b'b', [248, 238, 236, 255]), (b'c', [255, 255, 255, 255]), (b'd', [226, 206, 206, 255])],
    [(b'a', [170, 22, 60, 255]), (b'b', [232, 56, 92, 255]), (b'c', [255, 120, 140, 255]), (b'd', [200, 36, 74, 255])],
];

/// The moment the video's `k`th word begins (s).
fn start(now: &Now, k: usize) -> f32 {
    now.word(k, N).map_or(now.t, |w| w.from)
}

/// How far the song has gone from word `a` to word `b` (0-1).
fn between_words(now: &Now, a: usize, b: usize) -> f32 {
    ((now.t - start(now, a)) / (start(now, b) - start(now, a)).max(0.3)).clamp(0.0, 1.0)
}

/// The line's acts: the path in the forest, the heart in the sky, the chain about it by night, the
/// sea.
pub(super) fn hooked(cx: &mut Cx, now: &Now) {
    match now.shot(&[0, 6, 7, 10], N).0 {
        0 => path(cx, now),
        1 => sky_heart(cx, now),
        2 => chain(cx, now),
        _ => under(cx, now),
    }
}

// ----------------------------------------------------------------------------- the heart ----

/// Whether the point (across, up, thick; about -1.2..1.2 wide) is in an inflated heart.
fn in_heart([x, z, y]: V3) -> bool {
    let a = x * x + 2.25 * y * y + z * z - 1.0;
    a * a * a - x * x * z * z * z - 0.1125 * y * y * z * z * z <= 0.0
}

/// The cells of the skin of the inflated heart (across, up, thick; about 22 across) and the way
/// each faces.
fn heart_skin() -> &'static [([i32; 3], V3)] {
    static SKIN: OnceLock<Vec<([i32; 3], V3)>> = OnceLock::new();
    SKIN.get_or_init(|| {
        let step = 1.0 / 9.0;
        let inside = |c: [i32; 3]| in_heart(c.map(|v| v as f32 * step));
        let way = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];
        let mut skin = Vec::new();
        for (i, k, j) in (-12..=12).flat_map(|i| (-12..=14).flat_map(move |k| (-8..=8).map(move |j| (i, k, j)))) {
            if !inside([i, k, j]) {
                continue;
            }
            let open: Vec<V3> = way.iter().filter(|d| !inside([i + d[0], k + d[1], j + d[2]])).map(|d| d.map(|v| v as f32)).collect();
            if !open.is_empty() {
                skin.push(([i, k, j], unit(open.iter().fold([0.0; 3], |s, d| add(s, *d)))));
            }
        }
        skin
    })
}

/// How far the heart reaches from its middle (cells) in each of 120 ways round (the first
/// straight up).
fn heart_reach() -> &'static [f32; 120] {
    static REACH: OnceLock<[f32; 120]> = OnceLock::new();
    REACH.get_or_init(|| {
        let mut reach = [0.0_f32; 120];
        for &([x, y, _], _) in heart_skin() {
            let (dx, dy) = (x as f32, y as f32 - 1.0);
            let bin = ((dx.atan2(dy) / TAU).rem_euclid(1.0) * 120.0) as usize % 120;
            reach[bin] = reach[bin].max(dx.hypot(dy));
        }
        reach
    })
}

/// Where an inflated heart stands in the world: its middle, how large each of its cells is, and
/// how it is turned (tipped forward about the way across, then turned about its upright).
#[derive(Clone, Copy)]
struct Heart {
    at: V3,
    size: f32,
    yaw: f32,
    pitch: f32,
}

impl Heart {
    /// A direction of the heart (across, up, thick) as the world has it.
    fn way(&self, d: V3) -> V3 {
        about_y(about_x(times(d, self.size), self.pitch), self.yaw)
    }

    /// A point of the heart in cells (across, up, thick) as the world has it.
    fn world(&self, p: V3) -> V3 {
        add(self.at, self.way(p))
    }

    /// Builds it of blocks, each coloured by `paint` (the way its skin faces, and its height from
    /// -1 to 1).
    fn build(&self, w: &mut World, paint: &dyn Fn(V3, f32) -> Block) {
        let edges = [self.way([1.0, 0.0, 0.0]), self.way([0.0, 1.0, 0.0]), self.way([0.0, 0.0, 1.0])];
        for &(c, normal) in heart_skin() {
            let low = self.world(c.map(|v| v as f32 - 0.5));
            let block = paint(normal, c[1] as f32 / 12.0);
            w.cubes.push(Cube { at: low, edges, block, alpha: 1.0, covered: 0, cell: None, under: false, rises: false, skin: None });
        }
    }
}

/// A glossy heart's colour: `deep` low down, `base` higher up, a highlight where the skin faces
/// the light, in a few steps (the blocks of a step are one and the same).
fn glossy(deep: [u8; 3], base: [u8; 3], shine: [u8; 3]) -> impl Fn(V3, f32) -> Block {
    move |normal, up| {
        let band = ((up * 0.5 + 0.5).clamp(0.0, 1.0) * 5.0).round() / 5.0;
        let spot = (dot(normal, unit([-0.45, 0.6, -0.65])).max(0.0).powi(6) * 4.0).round() / 4.0;
        let body = |k: usize| mix(f32::from(deep[k]), f32::from(base[k]), band);
        one(std::array::from_fn(|k| mix(body(k), f32::from(shine[k]), spot) as u8), 0.0)
    }
}

/// Where a point of the world is on the screen (units), and how many units a block there takes.
fn on_screen(cx: &Cx, eye: &Eye, p: V3) -> Option<(Vec2, f32)> {
    eye.see(p).map(|(q, z)| ((q - cx.mid) / cx.u, eye.lens / z / cx.u))
}

/// `words` as `painted` sets them, but squeezed across (a word wound round a turning heart).
fn wrapped(cx: &mut Cx, face: Face, words: &str, at: Vec2, size: f32, squeeze: f32, turn: f32, colour: Color32) {
    let (line, mid, u, rot) = (text(face, words), cx.mid, cx.u, Rot2::from_angle(turn));
    cx.out.shade = Some(Box::new(move |_| colour));
    cx.out.word(&line, size * u, holo::a(Color32::WHITE, cx.fade), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + rot * vec2(v.x * size * squeeze, v.y * size)) * u));
    cx.out.shade = None;
}

/// A word on a heart: white at its edge, `ink` in it, `wide` units across, `show` as strong.
fn lettered(cx: &mut Cx, face: Face, word: &str, at: Vec2, wide: f32, squeeze: f32, turn: f32, ink: Color32, show: f32) {
    let size = (wide / text(face, word).width.max(0.5)).min(400.0);
    for (dx, dy) in [(-2.4, 0.0), (2.4, 0.0), (0.0, -2.4), (0.0, 2.4)] {
        wrapped(cx, face, word, at + vec2(dx * squeeze, dy), size, squeeze, turn, holo::a(Color32::from_rgb(244, 248, 255), 0.85 * show));
    }
    wrapped(cx, face, word, at, size, squeeze, turn, holo::a(ink, show));
}

// ------------------------------------------------------------------------------- the path ----

/// The wall of the heart drawn in the forest, cell by cell (its place, whether it is its outer
/// rim, how far round the heart from its tip), and its inside in squares of two (their place and
/// how deep in the heart they stand).
type Wall = (Vec<([i32; 2], bool, f32)>, Vec<([i32; 2], f32)>);

fn heart_wall() -> &'static Wall {
    static WALL: OnceLock<Wall> = OnceLock::new();
    WALL.get_or_init(|| {
        let g = |x: f32, z: f32| {
            let (u, v) = (x / 22.0, z / 22.0);
            let a = u * u + v * v - 1.0;
            a * a * a - u * u * v * v * v
        };
        let (mut wall, mut inner) = (Vec::new(), Vec::new());
        for (x, z) in (-30..=30).flat_map(|x| (-26..=30).map(move |z| (x, z))) {
            let at = |dx: i32, dz: i32| g((x + dx) as f32 + 0.5, (z + dz) as f32 + 0.5) <= 0.0;
            if !at(0, 0) {
                continue;
            }
            let near = |r: i32| at(r, 0) && at(-r, 0) && at(0, r) && at(0, -r) && at(r, r) && at(-r, -r) && at(r, -r) && at(-r, r);
            if !near(3) {
                let turn = ((x as f32).atan2(-(z as f32 - 2.0)) / TAU + 0.5).fract();
                wall.push(([x, z], !near(1), turn));
            } else if x % 2 == 0 && z % 2 == 0 {
                inner.push(([x, z], (-g(x as f32 + 1.0, z as f32 + 1.0)).max(0.0).cbrt().min(1.0)));
            }
        }
        (wall, inner)
    })
}

/// The forest floor, whose top is at `y`, over `xs` and `zs`: grass, hedges and crowns of leaves,
/// red flowers in patches, and the path of squares through it.
fn forest(w: &mut World, xs: [f32; 2], zs: [f32; 2], y: i32) {
    let yf = y as f32;
    w.boxed([xs[0], yf - 2.0, zs[0]], [xs[1] - xs[0], 2.0, zs[1] - zs[0]], GROUND, true);
    for (x, z) in (-2..=1_i32).flat_map(|x| (zs[0] as i32..=zs[1] as i32).map(move |z| (x, z))) {
        w.tiles.push(([x as f32, yf + 0.02, z as f32], 1.0, CHECK[(x + z).rem_euclid(2) as usize]));
    }
    for (x, z, n) in scatter(xs, zs, 3.0, 201) {
        let r = rnd(n, 202);
        if x.abs() < 4.5 || r > 0.86 {
            continue;
        }
        // (A hedge is one box, a patch of flowers a few cells: the blocks of a hedge would be six
        // times as many faces; tufts and single flowers on it keep it from looking cut.)
        let (cell, wide, deep) = ([x.floor() as i32, z.floor() as i32], 2.0 + (rnd(n, 205) * 2.0).floor(), 2.0 + (rnd(n, 206) * 2.0).floor());
        if r < 0.15 {
            for (k, (dx, dz)) in [(0, 0), (1, 0), (0, 1), (-1, 1), (1, 1), (2, 0), (2, 1), (-1, 0)].into_iter().enumerate() {
                if k < 5 || rnd(n + k, 203) < 0.5 {
                    w.put([cell[0] + dx, y, cell[1] + dz], BUSH_RED);
                    if k % 2 == 0 {
                        w.put([cell[0] + dx, y + 1, cell[1] + dz], BUSH_RED);
                    }
                }
            }
        } else {
            let high = 1.0 + (rnd(n, 204) * 3.4).floor();
            w.boxed([x.floor(), yf, z.floor()], [wide, high, deep], if high > 1.0 { FOREST } else { FOREST_DARK }, false);
            if rnd(n, 207) < 0.5 {
                w.put([cell[0] + (rnd(n, 208) * wide) as i32, y + high as i32, cell[1] + (rnd(n, 209) * deep) as i32], FOREST);
            }
            
        }
    }
}

/// The first shot: the path in the forest seen from above, the words laid on it one after another
/// with her flying on before them, the pink wall of a heart rising round it all and closing in.
fn path(cx: &mut Cx, now: &Now) {
    let t = cx.t;
    let a = between_words(now, 0, 6);
    let go = smooth(a);
    // (She flies down the path before her words; the eye goes with her, rising and looking
    // straighter down.)
    let fairy_z = 27.0 - 28.0 * go;
    let look = mix(fairy_z - 10.0, 2.0, smooth((a - 0.35) / 0.5));
    let eye = Eye::new(cx, [1.5 * (t * 0.6).sin(), 26.0 + 36.0 * go, look - 6.0 - 12.0 * (1.0 - go)], [0.0, 0.0, look], 0.0);
    let mut w = World::default();
    forest(&mut w, [-66.0, 66.0], [look - 44.0, look + 58.0], 0);
    // (The words, laid flat on the path, each dropping in as it is sung.)
    for k in 0..6 {
        let since = now.since(k, N);
        if since < 0.0 {
            continue;
        }
        let cut = cut(now.text(k, N));
        let drop = |x: i32| since - 0.12 * (x as f32 / cut.wide + 0.5);
        let lay = |[x, _]: [i32; 2]| ([0.0, 6.0 * (1.0 - spring(drop(x), 0.3, 0.7)), 0.0], smooth(drop(x) / 0.06));
        let wide = (20.0 / cut.wide).min(1.5);
        w.cells(&cut.cells, [0.0, 0.05, 23.0 - 9.0 * k as f32 + 5.0 * wide], [[wide, 0.0, 0.0], [0.0, 0.0, wide], [0.0, 1.0, 0.0]], 1.3, &|_| LETTER, &lay);
    }
    // (The wall of the heart rises in a turn round, from its tip, and its inside fills.)
    let (wall, inner) = heart_wall();
    let rise = smooth((a - 0.3) / 0.3);
    for &([x, z], rim, turn) in wall {
        let p = ((rise * 1.3 - turn) * 4.0).clamp(0.0, 1.0);
        if p > 0.0 {
            w.cubes.push(Cube { at: [x as f32, -3.0 * (1.0 - p), z as f32], edges: [[1.0, 0.0, 0.0], [0.0, 2.6, 0.0], [0.0, 0.0, 1.0]], block: if rim { WALL_RED } else { WALL_PINK }, alpha: p, covered: 0, cell: None, under: false, rises: false, skin: None });
        }
    }
    let fill = smooth((a - 0.84) / 0.16);
    if fill > 0.0 {
        for &([x, z], deep) in inner {
            let high = (2.6 + 6.0 * deep) * fill;
            w.cubes.push(Cube { at: [x as f32, 0.0, z as f32], edges: [[2.04, 0.0, 0.0], [0.0, high, 0.0], [0.0, 0.0, 2.04]], block: WALL_PINK, alpha: 1.0, covered: 0, cell: None, under: false, rises: false, skin: None });
        }
    }
    // (Her: flying head down, her wings flat above her back, her glow on the forest.)
    let hide = smooth((a - 0.86) / 0.12);
    let at = [0.0, 6.0 - 4.0 * hide + 0.4 * (t * 2.0).sin(), fairy_z];
    let size = 4.2 * (1.0 - 0.6 * hide);
    figure(&mut w, Who::Girl, at, [0.0, 1.25, 0.0], size, &Pose::fly(t), 1.0);
    let span = 0.09 * size * (0.85 + 0.15 * (t * 9.0).sin());
    // (Her wings, laid flat above her shoulders and sweeping back over her; the picture's top is
    // toward her head, which points down the path.)
    for side in [1.0, -1.0] {
        for (rows, by) in [(&WING_HIGH[..], -1.5), (&WING_LOW[..], -9.0)] {
            let across = [side * span, 0.0, 0.0];
            let middle = add(add(at, [0.0, 1.6 * size, -0.2 * size - by * 1.2 * span]), times(across, rows[0].len() as f32 / 2.0 + 0.5));
            w.sprites.push(Sprite { at: middle, across, up: [0.0, 0.0, -1.2 * span], rows, colours: &WING, lit: true });
        }
    }
    w.glows.push((add(at, [0.0, 2.0, 0.0]), 6.0 * size, [255, 196, 236], 0.14));
    draw(cx, &w, &eye, &DAY, &STILL_WORLD);
    vignette(cx, 0.5);
}

// --------------------------------------------------------------------------- in the sky ----

/// The second shot: the glossy pink heart in a bright sky, over a wall of cloud, the word on it.
fn sky_heart(cx: &mut Cx, now: &Now) {
    let t = cx.t;
    let b = between_words(now, 6, 7);
    let tilt = 1.35 - 0.45 * smooth(b);
    let heart = Heart { at: [0.0, 0.0, 0.0], size: 1.7, yaw: 0.0, pitch: tilt * 0.9 };
    let eye = Eye::new(cx, [0.0, 50.0 * tilt.sin() + 2.0, -50.0 * tilt.cos()], [0.0, 0.0, 0.0], 0.5 * (1.0 - smooth(b)));
    let mut w = World::default();
    heart.build(&mut w, &glossy([206, 30, 84], [244, 70, 134], [255, 190, 220]));
    // (The forest far below, and the white cloud between it and the heart.)
    // (Both lie along the eye's line through the heart, so the forest rings it as the eye comes down.)
    let slant = tilt.tan().max(0.5);
    let zc = 14.0 / slant;
    forest(&mut w, [-34.0, 34.0], [zc - 34.0, zc + 34.0], -14);
    for k in 0..3000 {
        let a = rnd(k, 226) * TAU;
        let r = 20.0 + 55.0 * rnd(k, 227).powf(1.5);
        let low = -11.0 + 8.0 * rnd(k, 228) + 3.0 * (t * 0.6 + k as f32).sin();
        w.speck([a.cos() * r, low, a.sin() * r + (-low) / slant], 0.4 + 0.9 * rnd(k, 229), [250, 252, 255], 1.0, false);
    }
    w.glows.push(([0.0, 0.0, -12.0], 22.0, [255, 190, 210], 0.18));
    let air = Air { sky: [[36, 104, 226], [112, 170, 240]], haze: [120, 176, 240], fades: [260.0, 800.0], light: [1.0, 1.0, 1.0], stars: false, moon: false };
    draw(cx, &w, &eye, &air, &STILL_WORLD);
    // (The word, in light blue with a white edge, on its face.)
    if let Some((at, per)) = on_screen(cx, &eye, heart.world([0.0, 1.5, -7.0])) {
        lettered(cx, Face::Light, &now.text(6, N).to_uppercase(), at, 11.0 * heart.size * per, 1.0, -0.2, Color32::from_rgb(128, 168, 250), 1.0);
    }
    wash(cx, holo::a(Color32::WHITE, 0.5 * (1.0 - smooth(now.since(6, N) / 0.3))));
}

// ----------------------------------------------------------------------------- the chain ----

/// The third shot: by night over a purple sea the red heart turns, a chain of gold winds round it
/// and a hook comes down on its line; the words go round the heart.
fn chain(cx: &mut Cx, now: &Now) {
    let t = cx.t;
    let c = between_words(now, 7, 10);
    let since = now.since(7, N).max(0.0);
    let m = 1.5;
    let heart = Heart { at: [0.0, 0.0, 0.0], size: m, yaw: -0.3 + 0.9 * since, pitch: 0.0 };
    let eye = Eye::new(cx, [3.0 * (t * 0.5).sin(), 6.0 + 3.0 * c, -62.0 + 5.0 * c], [0.0, -1.0, 0.0], 0.03 * (t * 0.7).sin());
    let mut w = World::default();
    let warm = smooth(since / 0.25);
    let tint = |a: f32, b: f32| mix(a, b, warm) as u8;
    heart.build(&mut w, &glossy([tint(214.0, 176.0), tint(70.0, 24.0), tint(106.0, 48.0)], [tint(250.0, 244.0), tint(126.0, 48.0), tint(160.0, 70.0)], [255, 190, 200]));
    // (The sea: purple tiles to the haze of the sky, and the glitter of its waves.)
    for (x, z) in (-8..8).flat_map(|x| (-1..10).map(move |z| (x, z))) {
        w.tiles.push(([x as f32 * 16.0, -26.0, z as f32 * 16.0], 16.0, NIGHT_SEA));
    }
    for k in 0..360 {
        let (x, z) = (-120.0 + 240.0 * rnd(k, 231), -20.0 + 150.0 * rnd(k, 232).powf(1.6));
        let glint = 0.35 + 0.65 * (t * (1.0 + 2.0 * rnd(k, 233)) + 9.0 * rnd(k, 234)).sin().abs();
        w.speck([x, -25.8, z], 0.3 + 0.2 * rnd(k, 235), [255, 214, 232], 0.7 * glint, true);
    }
    // (The chain: gold links winding up from below the heart, wider low down; at its top its end
    // loops and a thread goes up to the hook.)
    let grow = smooth(since / 0.4);
    let links = 520;
    let wind = |s: f32| {
        let a = TAU * 3.2 * s + 1.3 * t;
        let r = (14.0 - 5.0 * s + (a * 3.0).sin()) * m;
        [r * a.cos(), (-11.0 + 24.0 * s) * m, r * a.sin()]
    };
    for k in (0..links).filter(|k| *k as f32 / links as f32 <= grow) {
        let at = wind(k as f32 / links as f32);
        let long = if k % 2 == 0 { [2.2, 1.3, 1.3] } else { [1.3, 2.2, 1.3] };
        w.boxed(sub(at, times(long, 0.5)), long, if k % 4 < 2 { GOLD } else { BEAD }, false);
        if k % 4 == 0 {
            w.speck(at, 1.5, [255, 250, 226], 1.0, true);
            w.glows.push((at, 5.0, [255, 214, 150], 0.1));
        }
    }
    let top = wind(1.0);
    for k in 0..20 {
        let a = TAU * k as f32 / 20.0;
        let at = add(top, [3.0 * a.cos(), 3.0 + 3.0 * a.sin(), 0.0]);
        w.boxed(sub(at, [0.7; 3]), [1.4; 3], GOLD, false);
    }
    // (The hook: its line from the sky, its curve and its barb; it comes down to the heart.)
    let down = smooth((c - 0.15) / 0.7);
    let (hx, hy) = (mix(22.0, 7.0, down), mix(50.0, 24.0, down));
    w.boxed([hx - 0.3, hy, 0.0], [0.6, 70.0, 0.6], GOLD, false);
    for k in 0..=26 {
        let a = PI + PI * 1.18 * k as f32 / 26.0;
        w.boxed([hx + 6.0 + 6.0 * a.cos() - 0.7, hy + 6.0 * a.sin() - 0.7, -0.7], [1.4; 3], GOLD, false);
    }
    w.glows.push(([hx + 6.0, hy - 4.0, 0.0], 10.0, [255, 210, 140], 0.25 * down));
    w.glows.push(([0.0, 0.0, 6.0], 34.0, [255, 70, 90], 0.16));
    let air = Air { sky: [[5, 7, 34], [48, 30, 96]], haze: [52, 32, 100], fades: [70.0, 280.0], light: [0.9, 0.85, 1.0], stars: true, moon: false };
    draw(cx, &w, &eye, &air, &STILL_WORLD);
    // (The words wound round the heart as it turns: the first two in front, the third behind.)
    for (k, (turn, y)) in [(0.15, 1.0), (0.45, -6.0), (-1.6, 4.0)].into_iter().enumerate() {
        let ang = heart.yaw + turn;
        let (word, facing) = (now.since(7 + k, N), ang.cos());
        if word < 0.0 || facing < 0.1 {
            continue;
        }
        if let Some((at, per)) = on_screen(cx, &eye, add(heart.at, [10.0 * m * ang.sin(), y * m, -10.0 * m * facing])) {
            lettered(cx, Face::Brush, now.text(7 + k, N), at, 9.5 * m * per * facing.max(0.2), 1.0, -0.12, Color32::from_rgb(70, 130, 255), smooth(facing * 3.0) * smooth(word / 0.2));
        }
    }
}

// ------------------------------------------------------------------------------- the sea ----

/// The water's surface seen from below: a bright band along the top whose lower edge ripples, and
/// thin lines of light running across it.
fn surface(cx: &mut Cx, t: f32) {
    let (mid, half, u, fade) = (cx.mid, cx.half, cx.u, cx.fade);
    let edge = |x: f32| -half.y + 150.0 + 26.0 * (x * 5.0 + t * 1.6).sin() + 14.0 * (x * 11.0 - t * 2.3).sin();
    cx.out.net(40, 2, &|a, b| {
        let x = a * 2.0 - 1.0;
        let y = mix(-half.y - 20.0, edge(x), b);
        (mid + vec2(x * half.x, y) * u, holo::a(Color32::from_rgb(214, 244, 255), fade * 0.62 * (1.0 - b).powi(2)))
    });
    for k in 0..5 {
        let (lift, phase) = (30.0 + 22.0 * k as f32, 1.7 * k as f32);
        let line: Vec<Pos2> = (0..=40).map(|i| {
            let x = i as f32 / 20.0 - 1.0;
            mid + vec2(x * half.x, -half.y + lift + 12.0 * (x * 7.0 + t * 1.2 + phase).sin()) * u
        }).collect();
        cx.out.stroke(&line, false, 2.0 * u, holo::a(Color32::WHITE, fade * 0.22));
    }
}

/// The fourth shot: under the water, the heart wreathed in roses hanging on its line, the word on
/// it, bubbles and fish, light falling from above, kelp and coral on the floor.
fn under(cx: &mut Cx, now: &Now) {
    let t = cx.t;
    let since = now.since(10, N).max(0.0);
    let near = smooth(since / 1.6);
    let heart = Heart { at: [0.0, 13.0, 0.0], size: 1.25, yaw: 0.22 * (t * 0.8).sin(), pitch: 0.06 };
    let eye = Eye::new(cx, [3.0 * (t * 0.35).sin(), 8.0, -44.0 + 6.0 * near], [0.0, 19.0, 0.0], 0.02 * (t * 0.5).sin());
    let mut w = World::default();
    heart.build(&mut w, &glossy([236, 88, 128], [255, 138, 170], [255, 226, 236]));
    // (A wreath of roses round its edge: blocks of red, pink and white among leaves.)
    let reach = heart_reach();
    for k in 0..84 {
        let a = TAU * k as f32 / 84.0;
        let r = reach[(k * reach.len() / 84 + reach.len() / 168) % reach.len()] + 0.8;
        let at = heart.world([r * a.sin(), 1.0 + r * a.cos(), -3.6 + 1.6 * rnd(k, 241)]);
        if k % 3 == 2 {
            w.sprite(sub(at, [0.0, 1.8, 0.0]), 0.4, &FERN, &BLOOMS);
        } else {
            let px = 0.36 + 0.1 * rnd(k, 242);
            w.sprites.push(Sprite { at, across: [px, 0.0, 0.0], up: [0.0, px, 0.0], rows: &ROSE, colours: &ROSE_COLOURS[[0, 1, 3, 0, 2, 1, 3][k % 7]], lit: false });
        }
    }
    // (The silken line from the water's face down to a silver hook, the heart hanging in its bend.)
    let top = heart.world([0.0, 10.0, 0.0]);
    let (face, bend, r) = (SURFACE, [top[0] + 1.6, top[1] + 5.0, top[2] - 1.0], 1.6);
    let sway = |y: f32| 0.25 * ((t * 0.9 + 0.12 * y).sin());
    for y in (top[1] as i32 + 12..face as i32 + 2).step_by(4) {
        w.boxed([top[0] - 0.08 + sway(y as f32), y as f32, top[2] - 1.0], [0.16, 4.0, 0.16], SILK, false);
    }
    w.boxed([top[0] - 0.3, top[1] + 5.0, top[2] - 1.3], [0.6, 7.0, 0.6], SILVER, false);
    // (A ring of silver holds the heart to the bend.)
    for (x, y, wide, high) in [(-0.5, 0.0, 0.3, 3.2), (0.4, 0.0, 0.3, 3.2), (-0.5, 0.0, 1.2, 0.3), (-0.5, 2.9, 1.2, 0.3)] {
        w.boxed([top[0] + x, top[1] + y + 0.2, top[2] - 1.3], [wide, high, 0.4], SILVER, false);
    }
    for (k, a) in (0..=14).map(|k| (k, PI + 3.5 * k as f32 / 14.0)) {
        w.boxed([bend[0] + r * a.cos() - 0.3, bend[1] + r * a.sin() - 0.3, top[2] - 1.3], [0.6; 3], SILVER, false);
        if k == 14 {
            w.boxed([bend[0] + r * a.cos() - 0.15, bend[1] + r * a.sin() - 0.9, top[2] - 1.15], [0.3, 1.0, 0.3], SILVER, false);
        }
    }
    w.boxed([top[0] - 0.7, top[1] + 12.0, top[2] - 1.3], [1.4, 0.3, 0.6], SILVER, false);
    w.glows.push(([top[0], top[1] + 6.0, top[2] - 3.0], 8.0, [230, 246, 255], 0.3));
    w.caustics = Some(SURFACE);
    w.sun = Some([0.25, 1.0, 0.2]);
    // (The floor: sand, coral in clumps, kelp swaying.)
    for (x, z) in (-14..14).flat_map(|x| (-10..18).map(move |z| (x, z))) {
        w.tiles.push(([x as f32 * 4.0, 0.0, z as f32 * 4.0], 4.0, if (x + z) % 3 == 0 { SEA_SAND_PALE } else { SEA_SAND }));
    }
    for (x, z, n) in scatter([-48.0, 48.0], [-8.0, 46.0], 3.4, 251) {
        let (cell, r) = ([x.floor() as i32, z.floor() as i32], rnd(n, 252));
        if r < 0.3 {
            for (dx, dz) in (0..2).flat_map(|dx| (0..2).map(move |dz| (dx, dz))) {
                for y in 0..1 + (rnd(n + dx as usize * 3 + dz as usize, 253) * 2.6) as i32 {
                    w.put([cell[0] + dx, y, cell[1] + dz], CORAL[(n + (dx + dz) as usize) % 4]);
                }
            }
        } else if r < 0.55 {
            // (Kelp: a stalk of fronds, taller and swaying more toward the top.)
            for y in 0..6 + (rnd(n, 256) * 9.0) as i32 {
                let sway = (t * 0.9 + y as f32 * 0.35 + n as f32).sin() * 0.09 * y as f32;
                w.boxed([x + sway, y as f32, z + 0.4 * sway], [0.6, 1.0, 0.6], KELP, false);
            }
        } else if r < 0.68 {
            // (A rock with a smaller one leaning on it.)
            let big = 1.2 + 1.6 * rnd(n, 257);
            w.boxed([x, 0.0, z], [big * 1.3, big, big], ROCK, false);
            w.boxed([x + big, 0.0, z + 0.3], [big * 0.6, big * 0.55, big * 0.6], ROCK, false);
        }
    }
    // (Fish going by, bubbles going up.)
    for k in 0..16 {
        let way = if k % 2 == 0 { 1.0 } else { -1.0 };
        let x = (t * (2.0 + 2.0 * rnd(k, 243)) + 100.0 * rnd(k, 244)).rem_euclid(110.0) - 55.0;
        let at = [-x * way, 3.0 + 16.0 * rnd(k, 245), -4.0 + 30.0 * rnd(k, 246)];
        w.sprites.push(Sprite { at, across: [0.5 * way, 0.0, 0.0], up: [0.0, 0.5, 0.0], rows: &FISH, colours: &BLOOMS, lit: false });
    }
    // (Bubbles: a stream at home in some of the world's squares, rising wobbling to the face.)
    for (x, z, n) in scatter([-40.0, 40.0], [-8.0, 36.0], 5.0, 261).filter(|(_, _, n)| n % 3 != 0) {
        for j in 0..4 {
            let life = 7.0 + 5.0 * rnd(n + j, 262);
            let y = ((t / life + rnd(n + j, 263)).fract()) * (SURFACE + 2.0);
            let edge = 1.0 - smooth((x.abs() - 32.0) / 8.0);
            w.speck([x + 0.5 * (t * 1.3 + y * 0.6 + j as f32).sin(), y, z + 0.3 * j as f32], 0.22 + 0.2 * rnd(n + j, 264), [214, 240, 255], 0.6 * edge * (1.0 - smooth((y - SURFACE + 3.0) / 3.0)), false);
        }
    }
    w.glows.push(([0.0, 13.0, -9.0], 24.0, [255, 170, 200], 0.34));
    let air = Air { sky: [[28, 96, 186], [96, 176, 232]], haze: [66, 146, 214], fades: [18.0, 96.0], light: [0.9, 1.0, 1.0], stars: false, moon: false };
    draw(cx, &w, &eye, &air, &STILL_WORLD);
    surface(cx, t);
    rays(cx, t, Color32::from_rgb(200, 240, 255));
    rays(cx, t + 7.0, Color32::from_rgb(190, 232, 255));
    if let Some((at, per)) = on_screen(cx, &eye, heart.world([0.0, 0.5, -8.0])) {
        lettered(cx, Face::Brush, now.text(10, N), at, 13.0 * heart.size * per, 1.0, -0.05, Color32::from_rgb(120, 108, 232), smooth(since / 0.2));
    }
    vignette(cx, 0.35);
}
