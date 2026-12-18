//! Fairy's film: the meadow, her wings, her love, a heart in a garden.

use super::*;
use std::f32::consts::FRAC_PI_2;
use std::sync::OnceLock;

/// The line has eight words, as the video's had.
const N: usize = 8;

const PETAL: Block = one([250, 238, 244], 0.14);
const PETAL_DEEP: Block = one([222, 214, 230], 0.14);
const RUIN: Block = Block { top: [214, 216, 206], side: [214, 216, 206], low: [170, 172, 164], rim: Some([100, 158, 72]), grain: 0.16, pattern: Pattern::Stone, lit: false };
const SLATE: Block = made([44, 38, 58], 0.1, Pattern::Cut);
const GOLD: Block = Block { lit: true, ..made([252, 224, 134], 0.08, Pattern::Cut) };
const PAVING: Block = made([150, 152, 150], 0.16, Pattern::Stone);
const PAVING_MOSS: Block = Block { rim: Some([96, 150, 70]), ..made([132, 136, 134], 0.18, Pattern::Stone) };
const PAVING_DARK: Block = made([112, 114, 116], 0.2, Pattern::Stone);
const ROSE_STEM: Block = made([72, 142, 62], 0.2, Pattern::Leaves);
const GLOWCAP: Block = Block { lit: true, ..made([255, 156, 206], 0.1, Pattern::Fine) };
const RED_CAP: Block = made([222, 52, 58], 0.14, Pattern::Cut);
const ROOF: Block = made([138, 70, 58], 0.16, Pattern::Planks);
const WHITE_BIRCH: Block = made([236, 230, 214], 0.1, Pattern::Planks);
const RING: [&str; 4] = ["oooo", "o..o", "o..o", "oooo"];
const RING_WHITE: [(u8, [u8; 4]); 1] = [(b'o', [255, 255, 255, 255])];
const FLAT_PETAL: [&str; 3] = [".p.", "pwp", ".p."];
const FLAT_PETALS: [(u8, [u8; 4]); 2] = [(b'p', [250, 186, 212, 255]), (b'w', [255, 248, 252, 255])];
const WHITE_WING: [(u8, [u8; 4]); 3] = [(b'o', [255, 255, 255, 255]), (b'y', [210, 235, 255, 255]), (b'b', [150, 170, 220, 255])];

/// Where she flies in: the woods about a meadow of petals in the warm light of a morning.
const MEADOW: Air = Air { sky: [[104, 164, 232], [255, 228, 184]], haze: [250, 226, 190], fades: [30.0, 130.0], light: [1.0, 0.9, 0.74], stars: false, moon: false };
/// The low morning sun, behind and to the side of the eye: long shadows fall across the meadow.
const MORNING_SUN: V3 = [0.55, 0.3, -0.75];
/// The sun of the garden, low in the west: its shadows lean across the path.
const GOLDEN_SUN: V3 = [-0.55, 0.33, -0.5];
/// The golden hour of the village garden.
const GOLDEN: Air = Air { sky: [[255, 214, 150], [255, 238, 196]], haze: [252, 220, 168], fades: [34.0, 130.0], light: [1.0, 0.92, 0.76], stars: false, moon: false };

// ------------------------------------------------------------------------------- the film ----

/// Her coming, her wings, her love and the heart in the garden: five shots on the line's words.
pub(super) fn fairy(cx: &mut Cx, now: &Now) {
    let from = |k: usize| now.word(k, N).map_or(now.t, |w| w.from);
    let garden_at = from(7) + 1.0;
    if now.t >= garden_at {
        garden(cx, now, now.t - garden_at, (now.end() - garden_at).max(2.0));
    } else if now.shot(&[0, 3, 4, 7], N).0 == 0 {
        arrival(cx, now, &from);
    } else {
        wings(cx, now, &from);
    }
}

// ------------------------------------------------------------------------------- pictures ----

/// A block with its colours drawn `k` (0-1) of the way to grey, then as bright as `dim` leaves it.
fn drained(b: Block, k: f32, dim: f32) -> Block {
    let g = |c: [u8; 3]| {
        let l = 0.3 * f32::from(c[0]) + 0.59 * f32::from(c[1]) + 0.11 * f32::from(c[2]);
        c.map(|v| (mix(f32::from(v), l, k) * dim) as u8)
    };
    Block { top: g(b.top), side: g(b.side), low: g(b.low), rim: b.rim.map(g), ..b }
}

/// A colour of the wings' ramp: sky blue at 0, lilac, pink at 1.
fn ramp(t: f32) -> [f32; 3] {
    let stops = [[140.0, 196.0, 255.0], [200.0, 178.0, 250.0], [252.0, 170.0, 222.0]];
    let x = t.clamp(0.0, 1.0) * 2.0;
    let i = (x as usize).min(1);
    std::array::from_fn(|k| mix(stops[i][k], stops[i + 1][k], x - i as f32))
}

/// How many pixels the wings' pictures have per old pixel: finer, so the veins are thin.
const FINE: f32 = 1.3;

/// The rows of one wing of pixels, the root at its left: an upper wing, tall and rounded, or a
/// lower one, shorter and swept down. A pale rim, white veins (rays from the root, arcs across
/// them) on a ground dithered from sky blue to pink, and round eyes in rings.
fn wing_rows(upper: bool) -> Vec<String> {
    let (w, h) = if upper { (44.0f32 * FINE, 56.0f32 * FINE) } else { (34.0 * FINE, 30.0 * FINE) };
    let (mx, my, rx, ry, tilt) = if upper { (0.5f32, 0.48f32, 0.42f32, 0.5f32, -0.3f32) } else { (0.52, 0.5, 0.52, 0.36, -0.62) };
    let root = if upper { (0.0, h - 6.0 * FINE) } else { (0.0, 4.0 * FINE) };
    let eyes: &[(f32, f32, f32)] = if upper { &[(0.5, 0.22, 1.0), (0.2, 0.52, 0.7)] } else { &[(0.5, 0.5, 1.0), (0.78, 0.62, 0.5)] };
    let (sin, cos) = tilt.sin_cos();
    (0..h as usize)
        .map(|j| {
            (0..w as usize)
                .map(|i| {
                    let (px, py) = (i as f32 + 0.5, j as f32 + 0.5);
                    let (dx, dy) = (px - mx * w, py - my * h);
                    let (u, v) = (dx * cos - dy * sin, dx * sin + dy * cos);
                    let e = (u / (rx * w)).powi(2) + (v / (ry * h)).powi(2);
                    if e > 1.0 {
                        return '.';
                    }
                    if e > 0.9 {
                        return '@';
                    }
                    for &(ex, ey, big) in eyes {
                        let (ex, ey) = ((px - ex * w) / if upper { 1.0 } else { 1.25 }, py - ey * h);
                        let d = (ex * ex + ey * ey).sqrt() / (big * FINE);
                        if d < 1.6 {
                            return '1';
                        }
                        if d < 3.0 {
                            return '2';
                        }
                        if d < 4.0 {
                            return '4';
                        }
                        if d < 5.4 {
                            return '3';
                        }
                    }
                    let ang = (py - root.1).atan2(px - root.0);
                    let far = ((px - root.0).powi(2) + (py - root.1).powi(2)).sqrt();
                    // (A ray's distance in pixels: the sector's angle times how far out we are.)
                    let sector = ang * 9.0 / std::f32::consts::PI;
                    let ray = (sector - sector.round()).abs() * std::f32::consts::PI / 9.0 * far < 0.62;
                    let arc = (far / (7.5 * FINE)).fract() < 0.1 * 1.3 / FINE.sqrt() && far > 8.0;
                    let t = if upper { 0.02 + 0.98 * (py / h).powf(1.1) } else { 0.5 + 0.45 * (1.0 - e) };
                    // (Ordered dither: a 2x2 pattern leans the shade up or down a step.)
                    let dither = [0.0, 0.5, 0.75, 0.25][(i % 2) + 2 * (j % 2)] - 0.375;
                    let k = (t * 15.0 + dither * 1.6).round().clamp(0.0, 15.0) as u8;
                    (if ray || arc { b'A' } else { b'a' } + k) as char
                })
                .collect()
        })
        .collect()
}

/// The wings' pictures, made once: upper and lower, right and left (mirrored), and their colours.
struct Art {
    rows: [Vec<&'static str>; 4],
    colours: Vec<(u8, [u8; 4])>,
}

fn art() -> &'static Art {
    static ART: OnceLock<Art> = OnceLock::new();
    ART.get_or_init(|| {
        let leak = |rows: Vec<String>| -> Vec<&'static str> { rows.into_iter().map(|r| &*Box::leak(r.into_boxed_str())).collect() };
        let mirrored = |rows: &[String]| rows.iter().map(|r| r.chars().rev().collect::<String>()).collect::<Vec<_>>();
        let (up, low) = (wing_rows(true), wing_rows(false));
        let (up_left, low_left) = (mirrored(&up), mirrored(&low));
        let mut colours = vec![(b'@', [255, 255, 255, 235]), (b'1', [255, 246, 214, 245]), (b'2', [110, 226, 238, 245]), (b'3', [226, 140, 214, 235]), (b'4', [255, 255, 255, 240])];
        for k in 0..16u8 {
            let c = ramp(f32::from(k) / 15.0);
            colours.push((b'a' + k, [c[0] as u8, c[1] as u8, c[2] as u8, 226]));
            colours.push((b'A' + k, [mix(c[0], 255.0, 0.78) as u8, mix(c[1], 255.0, 0.78) as u8, mix(c[2], 255.0, 0.78) as u8, 240]));
        }
        Art { rows: [leak(up), leak(up_left), leak(low), leak(low_left)], colours }
    })
}

/// Her wings in the world: four sprites about `at`, one block of the picture `s` across, laid in
/// the plane that `across` (a unit way) and the height give, the beat opening and shutting them.
fn wing_pair(w: &mut World, at: V3, across: V3, s: f32, beat: f32) {
    let a = art();
    let (up_h, low_h) = (a.rows[0].len() as f32, a.rows[2].len() as f32);
    let (up_w, low_w) = (a.rows[0][0].len() as f32, a.rows[2][0].len() as f32);
    let spread = 0.88 + 0.12 * beat;
    for (side, left) in [(1.0f32, 0usize), (-1.0, 1)] {
        let e1 = times(across, side * s * spread);
        // (The upper wing's root is six pixels over its foot, the lower's four under its head.)
        let upper = add(add(at, times(e1, up_w / 2.0)), [0.0, (up_h / 2.0 - 6.0 * FINE) * s, 0.0]);
        let lower = add(add(at, times(e1, low_w / 2.0)), [0.0, -(low_h / 2.0 - 4.0 * FINE) * s - 0.3 * s, 0.0]);
        w.sprites.push(Sprite { at: upper, across: times(across, s * spread), up: [0.0, s, 0.0], rows: &a.rows[left], colours: &a.colours, lit: true });
        w.sprites.push(Sprite { at: lower, across: times(across, s * spread), up: [0.0, s, 0.0], rows: &a.rows[2 + left], colours: &a.colours, lit: true });
    }
}

/// A four-pointed glint of light, `r` big.
fn glint(cx: &mut Cx, at: Pos2, r: f32, strong: f32) {
    let k = r * 0.14;
    let star = [vec2(0.0, -r), vec2(k, -k), vec2(r, 0.0), vec2(k, k), vec2(0.0, r), vec2(-k, k), vec2(-r, 0.0), vec2(-k, -k)].map(|v| at + v);
    cx.out.fill(&star, holo::a(Color32::WHITE, strong * cx.fade));
}

/// `words` in `face`, leant over by `lean`, in one colour.
fn leant(cx: &mut Cx, face: Face, words: &str, at: Vec2, size: f32, lean: f32, colour: Color32) {
    let (line, mid, u) = (text(face, words), cx.mid, cx.u);
    let mut pose = STILL;
    pose.lean = lean;
    cx.out.shade = Some(Box::new(move |_| colour));
    cx.out.word(&line, size * u, holo::a(Color32::WHITE, cx.fade), Blur::None, &|_, _| Some(pose), &|v| Some(mid + (at + v * size) * u));
    cx.out.shade = None;
}

/// The ground and the wood about the meadow where he landed: a clearing of cherry petals in the
/// grass, a wall of white mossy ruins behind it, cherry trees and great dark ones about it.
/// `drain` (0-1) takes the colour out of it.
fn glade(w: &mut World, eye: V3, drain: f32, dim: f32) {
    let d = |b: Block| drained(b, drain, dim);
    let (petal, deep, grass, blossom) = (d(PETAL), d(PETAL_DEEP), d(GRASS), d(BLOSSOM));
    w.floor([-40.0, 40.0], [-24.0, 70.0], 0.0, eye, &|x, z| {
        let (xf, zf) = (x as f32, z as f32);
        let reach = 1.0 - (xf * xf * 0.7 + (zf - 1.0) * (zf - 1.0)).sqrt() / 7.5 + 0.3 * (xf * 0.37).sin() * (zf * 0.29).cos();
        let n = rnd(hash(x, z), 21);
        Some(if n < reach.clamp(0.0, 0.92) {
            if rnd(hash(x, z), 22) < 0.35 {
                deep
            } else {
                petal
            }
        } else if n > 0.985 {
            blossom
        } else {
            grass
        })
    });
    // (The ruins: pillars and lintels of white stone, moss over their tops, two blocks thick.)
    let (ruin, moss) = (d(RUIN), d(MOSSY));
    for x in -36..36i32 {
        let (k, col) = (x.div_euclid(9), x.rem_euclid(9));
        let pillar = 7 + (rnd(hash(k, 3), 51) * 5.0) as i32;
        let height = match col {
            0 | 1 | 7 | 8 => pillar,
            _ if rnd(hash(k, 4), 52) < 0.7 => 8,
            _ => 3,
        };
        for y in 0..height {
            if (2..=6).contains(&col) && height == 8 && y < 6 {
                continue;
            }
            let b = if rnd(hash(x, y), 53) < 0.16 { moss } else { ruin };
            w.put([x, y, 22], b);
            w.put([x, y, 23], b);
        }
    }
    let log = d(BARK);
    for (x, z, n) in [(-15, 12, 1usize), (16, 10, 2), (-26, 26, 3), (25, 22, 4), (-7, 32, 5), (9, 36, 6), (-33, 14, 7), (32, 12, 8)] {
        w.tree([x, 0, z], 5 + (n % 3) as i32, log, blossom, n);
    }
    if drain < 0.5 {
        oak(w, [-24, 0, 16], 9);
        oak(w, [22, 0, 18], 14);
        flowers(w, [0.0, 0.0, 10.0], eye, [&FLOWER, &TULIP, &TUFT]);
        for (x, z, n) in scatter([-24.0, 24.0], [-8.0, 30.0], 1.9, 91) {
            if (x * x + z * z).sqrt() > 4.0 && far([x, 0.0, z], eye) > 6.0 && far([x, 0.0, z], eye) < 34.0 {
                w.sprite([x, 0.0, z], 0.16 + 0.1 * rnd(n, 92), [&TUFT[..], &FERN[..], &FLOWER[..]][n % 3], &BLOOMS);
            }
        }
    }
}

/// Pixel specks of light drifting up about `at`, `n` of them.
fn motes(w: &mut World, at: V3, t: f32, n: usize, reach: f32, colour: [u8; 3]) {
    for k in 0..n {
        let rise = (t * (0.25 + 0.3 * rnd(k, 331)) + rnd(k, 332)).fract();
        let p = add(at, [(rnd(k, 333) - 0.5) * 2.0 * reach, (rise - 0.4) * reach, (rnd(k, 334) - 0.5) * reach]);
        w.speck(p, 0.12 + 0.12 * rnd(k, 335), colour, 0.9 * (1.0 - (2.0 * rise - 1.0).abs()), true);
    }
}

// ------------------------------------------------------------------------------ shot A ----

/// She flies in over the meadow of petals where he lies, dark letters of the words standing in
/// front of the ruins behind, light rays and sparkles, from a white that fades out.
fn arrival(cx: &mut Cx, now: &Now, from: &dyn Fn(usize) -> f32) {
    let t = cx.t;
    let p = ((t - from(0)) / (from(3) - from(0)).max(0.5)).clamp(0.0, 1.0);
    let e = smooth(p / 0.5);
    let eye = Eye::new(cx, [mix(-2.4, 1.0, p), mix(2.0, 3.0, smooth(p * 1.4)), mix(-4.6, -6.2, e)], [0.0, mix(0.9, 2.4, e), mix(3.0, 2.0, p)], 0.09 * (1.0 - e));
    let mut w = World::default();
    glade(&mut w, eye.at, 0.0, 1.0);
    w.sun = Some(MORNING_SUN);
    w.clouds = 0.4;
    butterflies(&mut w, eye.at, t, &|x, z| (x.abs() < 26.0 && z < 30.0).then_some(0.0));
    // (The words, in dark blocks, a row each, standing before the ruins as they are sung.)
    let s = 0.5;
    for (row, k) in (0..3).enumerate() {
        let (word, since) = (now.text(k, N), t - from(k));
        if since < 0.0 || word.is_empty() {
            continue;
        }
        let c = cut(word);
        let wide = c.wide;
        let lay = |[x, _]: [i32; 2]| {
            let d = since - 0.12 * (x as f32 / wide + 0.5);
            ([0.0, 5.0 * (1.0 - spring(d, 0.3, 0.7)), 0.0], smooth(d / 0.06))
        };
        w.cells(&c.cells, [[-9.0, 4.0, -6.0][row], 2.0 + 4.2 * row as f32, 19.0], [[s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]], 2.5, &|_| SLATE, &lay);
    }
    figure(&mut w, Who::Boy, [0.0, -0.8, 0.0], [0.45, -FRAC_PI_2, 0.0], 1.25, &Pose { head: [0.3, 0.0], arms: [[0.0, 1.2], [0.0, 1.1]], legs: [0.0, 0.06] }, 1.0);
    for k in 0..150 {
        let (x, z) = ((rnd(k, 321) - 0.5) * 16.0, (rnd(k, 322) - 0.5) * 16.0 + 1.0);
        if rnd(k, 323) < 1.1 - (x * x + z * z).sqrt() / 9.0 {
            w.sprites.push(Sprite { at: [x, 0.04, z], across: [0.26, 0.0, 0.0], up: [0.0, 0.0, 0.26], rows: &FLAT_PETAL, colours: &FLAT_PETALS, lit: false });
        }
    }
    // (She comes from far up behind the ruins, down to hover over him.)
    let q = smooth((p - 0.04) / 0.5);
    let she = [mix(9.0, 0.4, q) + 0.3 * (t * 2.0).sin(), mix(13.0, 3.3, q) + 0.2 * (t * 3.0).sin(), mix(26.0, 1.6, q)];
    winged(&mut w, she, 0.0, t, mix(0.6, 1.5, q));
    sparks(&mut w, she, t, 60, 3.5);
    petals(&mut w, [0.0, 3.0, 4.0], t, [255, 224, 236]);
    w.glows.push(([0.0, 0.8, 0.0], 5.0, [255, 150, 170], 0.25 * (1.0 - e)));
    w.glows.push((she, 10.0, [255, 236, 244], 0.7 * q.max(0.25)));
    draw(cx, &w, &eye, &MEADOW, &STILL_WORLD);
    rays(cx, t, Color32::from_rgb(255, 244, 214));
    vignette(cx, 0.8);
    // (Her light blooms about her, and long soft rays leave it.)
    if let Some((at, _)) = eye.see(she) {
        let r = (50.0 + 150.0 * q) * cx.u;
        cx.out.haze(holo::a(Color32::from_rgb(255, 238, 246), (0.15 + 0.2 * q) * cx.fade), &|x| haze_ring(at, r * x));
        for k in 0..8 {
            let way = Vec2::angled(TAU * (k as f32 / 8.0 + 0.04 * t));
            let len = (140.0 + 260.0 * q) * (0.6 + 0.4 * rnd(k, 344)) * cx.u;
            cx.out.fill(&rod(at + way * 20.0 * cx.u, at + way * len, 3.0 * cx.u), holo::a(Color32::from_rgb(255, 244, 236), 0.22 * q * cx.fade));
        }
    }
    for k in 0..7 {
        let at = screen(cx, vec2((rnd(k, 341) - 0.5) * 1100.0, (rnd(k, 342) - 0.5) * 600.0 + 40.0));
        glint(cx, at, (10.0 + 20.0 * rnd(k, 343)) * cx.u, ((t * 3.0 + k as f32 * 1.7).sin() * 0.5 + 0.5) * q);
    }
    // (The act before ended on white and this one on a burst of light as her wings open.)
    wash(cx, holo::a(Color32::WHITE, 1.0 - smooth((t - from(0)) / 0.45)));
    wash(cx, holo::a(Color32::from_rgb(255, 236, 248), 0.8 * smooth((p - 0.9) / 0.1)));
}

// ------------------------------------------------------------------------------ shots B-D ----

/// Whether cell (i, j) of an `nx` by `ny` grid lies inside a heart.
fn in_heart(i: i32, j: i32, nx: i32, ny: i32) -> bool {
    let (x, y) = ((i as f32 - nx as f32 / 2.0) / (nx as f32 / 2.0) * 1.3, (j as f32 - ny as f32 / 2.0) / (ny as f32 / 2.0) * 1.25 + 0.1);
    (x * x + y * y - 1.0).powi(3) - x * x * y.powi(3) <= 0.0
}

/// The outline of a heart in cells, one wide: where each stands (across, up), and how far round
/// the heart it is (0-1, from its foot).
fn heart_cells() -> Vec<([i32; 2], f32)> {
    let (nx, ny) = (23i32, 21i32);
    let inside = |i: i32, j: i32| in_heart(i, j, nx, ny);
    (0..nx)
        .flat_map(|i| (0..ny).map(move |j| (i, j)))
        .filter(|&(i, j)| inside(i, j) && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(a, b)| !inside(i + a, j + b)))
        .map(|(i, j)| ([i - nx / 2, j - ny / 2], ((-(i as f32 - nx as f32 / 2.0)).atan2(j as f32 - ny as f32 / 2.0) / TAU).rem_euclid(1.0)))
        .collect()
}

/// Her wings fill the screen with the word that names her in gold pixels, one half on each upper
/// wing; the world drains grey and falls to black; her love in serif words; a heart of white blocks
/// drawn about them; and the long last word in chrome script laid on it, over the stars.
fn wings(cx: &mut Cx, now: &Now, from: &dyn Fn(usize) -> f32) {
    let t = cx.t;
    let (s3, s4, s7) = (from(3), from(4), from(7));
    let shot = now.shot(&[0, 3, 4, 7], N).0;
    let b = ((t - s3) / (s4 - s3).max(0.3)).clamp(0.0, 1.0);
    let c = ((t - s4) / (s7 - s4).max(0.3)).clamp(0.0, 1.0);
    let d = ((t - s7) / 1.0).clamp(0.0, 1.0);
    let dist = match shot {
        1 => mix(mix(12.0, 21.0, smooth(b / 0.55)), 18.0, smooth((b - 0.55) / 0.45)),
        2 => mix(18.0, 8.5, smooth(c.powf(0.8))),
        _ => mix(8.0, 6.8, smooth(d)),
    };
    let angle = match shot {
        1 => 0.45 - 0.4 * b,
        2 => 0.05 - 0.3 * c,
        _ => -0.25 - 0.12 * d,
    };
    let shift = if shot == 1 { 0.0 } else { 3.4 * smooth(c) };
    let f = [0.0, 4.0, 0.0];
    let back = [angle.sin(), 0.0, -angle.cos()];
    let e1 = about_y([1.0, 0.0, 0.0], yaw_to(back));
    let at = add(add(f, times(back, dist)), [0.0, 0.8 + 0.4 * (t * 0.9).sin(), 0.0]);
    let eye = Eye::new(cx, at, add(add(f, times(e1, -shift)), [0.0, if shot == 1 { 2.8 } else { 1.4 }, 0.0]), 0.1 * (t * 0.8).sin());
    let mut w = World::default();
    let drain = if shot == 1 { smooth(b * 2.0) } else { 1.0 };
    let br = match shot {
        1 => 1.0 - 0.3 * smooth(b * 1.2),
        2 => 0.7 - 0.5 * smooth(c * 1.6),
        _ => 0.0,
    };
    if br > 0.03 {
        glade(&mut w, eye.at, drain, br.max(0.06));
        w.sun = Some(MORNING_SUN);
    }
    wing_pair(&mut w, add(add(f, [0.0, 0.5, 0.0]), times(back, -0.9)), e1, 0.16 / FINE, (t * 5.0).sin());
    // (The word's two halves, in gold, one on each upper wing; the first half on the left one.)
    let word = now.text(3, N).to_lowercase();
    let cut_at = (word.chars().count() + 1) / 2;
    let halves = [(word.chars().take(cut_at).collect::<String>(), -1.0f32), (word.chars().skip(cut_at).collect::<String>(), 1.0)];
    let (q, away) = (0.27, [back[0], 0.0, back[2]]);
    for (half, side) in halves {
        if half.is_empty() {
            continue;
        }
        let cut = cut(&half);
        let origin = add(add(f, times(e1, side * 3.3)), [0.0, 4.2 - 3.5 * q, 0.0]);
        // (Fat letters: every cell twice, one across to the right.)
        let mut fat: Vec<[i32; 2]> = cut.cells.iter().flat_map(|c| [*c, [c[0] + 1, c[1]]]).collect();
        fat.sort_unstable();
        fat.dedup();
        w.cells(&fat, origin, [times(e1, q), [0.0, q, 0.0], times(away, -q)], 0.4, &|_| GOLD, &|_| ([0.0; 3], 1.0));
    }
    figure(&mut w, Who::Girl, add(f, [0.0, -1.7, 0.0]), [yaw_to(back), 0.25, 0.0], 1.5, &Pose::fly(t), 1.0);
    figure(&mut w, Who::Boy, add(f, add(times(e1, -2.6), [0.0, -3.0, -0.3])), [yaw_to(back) + 0.5, 0.5, 0.0], 1.0, &Pose::fly(t + 1.0), 1.0);
    w.glows.push((add(f, [0.0, 0.5, -0.5]), 8.0, [255, 210, 250], 0.3));
    motes(&mut w, f, t, 80, 12.0, [255, 255, 255]);
    for k in 0..10 {
        let s = t * 0.6 + 7.0 * rnd(k, 351);
        let p = add(f, [(rnd(k, 352) - 0.5) * 16.0 + 2.0 * s.sin(), (rnd(k, 353) - 0.5) * 8.0 + (s * 1.3).cos(), -2.0 + 3.0 * rnd(k, 354)]);
        let rows: &'static [&'static str] = if (t * 9.0 + k as f32).sin() > 0.0 { &BUTTERFLY_OPEN } else { &BUTTERFLY_SHUT };
        w.sprite(p, 0.1, rows, &WHITE_WING);
    }
    // (The heart of white blocks, in the plane of the wings, drawn round to its foot.)
    let rv = if shot >= 2 { smooth(c * 1.15 + d) } else { 0.0 };
    if rv > 0.0 {
        let cells = heart_cells();
        let pitch = 0.46;
        let centre = add(add(f, times(e1, -3.6)), [0.0, -0.4, 2.2]);
        for (cell, order) in cells {
            if rv * 1.15 > order {
                let at = add(centre, add(times(e1, pitch * cell[0] as f32), [0.0, pitch * cell[1] as f32, 0.0]));
                w.sprites.push(Sprite { at, across: times(e1, pitch / 4.0), up: [0.0, pitch / 4.0, 0.0], rows: &RING, colours: &RING_WHITE, lit: true });
            }
        }
    }
    // (Shot B starts in the morning of shot A and drains with the world, then falls to black.)
    let grey = |c: [u8; 3], m: [u8; 3]| std::array::from_fn(|i| mix(f32::from(m[i]), f32::from(c[i]) * br, drain) as u8);
    let air = Air { sky: [grey([60, 64, 76], MEADOW.sky[0]), grey([130, 134, 146], MEADOW.sky[1])], haze: grey([96, 98, 108], MEADOW.haze), fades: [14.0, 70.0], light: [0.95; 3], stars: shot >= 2, moon: false };
    draw(cx, &w, &eye, &air, &STILL_WORLD);
    // (Dust dropping as the picture falls to black.)
    if shot == 1 {
        for k in 0..60 {
            let y = ((t * 0.7 * (0.5 + rnd(k, 361)) + rnd(k, 362)).fract() - 0.5) * 1000.0;
            let at = screen(cx, vec2((rnd(k, 363) - 0.5) * 1700.0, y));
            let r = (2.0 + 3.0 * rnd(k, 364)) * cx.u;
            cx.out.quad(square(at, r), holo::a(Color32::from_gray(200), 0.7 * smooth((b - 0.5) * 2.0) * cx.fade));
        }
        wash(cx, holo::a(Color32::WHITE, 0.85 * (1.0 - smooth((t - s3) / 0.22))));
    }
    // (Her love in serif: the small capitals first, the large leaning word, the small capitals again.)
    if shot >= 2 {
        let out = if shot == 3 { 1.0 - smooth(d / 0.35) } else { 1.0 };
        let ivory = |a: f32| holo::a(Color32::from_rgb(250, 248, 244), a * out);
        let a0 = smooth((t - s4) / 0.12);
        let a1 = smooth((t - from(5)) / 0.15);
        let a2 = smooth((t - from(6)) / 0.12);
        let left = -560.0;
        leant(cx, Face::Book, &now.text(4, N).to_uppercase(), vec2(left - 20.0, -120.0 + 10.0 * (1.0 - a0)), 58.0, 0.0, ivory(a0));
        cx.out.quad(bar(screen(cx, vec2(left + 150.0, -118.0)), 70.0 * cx.u * a0, 1.2 * cx.u), ivory(a0 * 0.8));
        leant(cx, Face::Book, &now.text(5, N).to_lowercase(), vec2(left + 40.0, -20.0 + 10.0 * (1.0 - a1)), 190.0, 0.22, ivory(a1));
        leant(cx, Face::Book, &now.text(6, N).to_uppercase(), vec2(left + 170.0, 95.0 + 10.0 * (1.0 - a2)), 54.0, 0.0, ivory(a2));
    }
    if shot == 3 {
        chrome_script(cx, now.text(7, N), vec2(0.0, -90.0), d);
    }
    for k in 0..16 {
        let at = screen(cx, vec2((rnd(k, 371) - 0.5) * 1700.0, (rnd(k, 372) - 0.5) * 950.0));
        glint(cx, at, (5.0 + 9.0 * rnd(k, 373)) * cx.u, (0.4 + 0.6 * ((t * 2.0 + k as f32).sin() * 0.5 + 0.5)) * if shot >= 2 { 1.0 } else { 0.3 });
    }
}

/// A flat bar `r` to each side of `p` and `w` high.
fn bar(p: Pos2, r: f32, w: f32) -> [Pos2; 4] {
    [p + vec2(-r, -w), p + vec2(r, -w), p + vec2(r, w), p + vec2(-r, w)]
}

/// The paint of chrome: sky above a dark horizon, a bright line at it, the ground reflected below.
fn chrome(v: f32) -> Color32 {
    let y = ((v + 0.34) / 0.7).clamp(0.0, 1.0);
    // (Bands from the top: bright sky, a fall to a dark horizon, a thin white specular line, then the dim ground and a bright lip.)
    let stops: [(f32, [f32; 3]); 7] = [(0.0, [255.0, 255.0, 255.0]), (0.3, [222.0, 228.0, 240.0]), (0.45, [58.0, 64.0, 82.0]), (0.5, [255.0, 255.0, 255.0]), (0.58, [168.0, 176.0, 196.0]), (0.8, [110.0, 118.0, 142.0]), (1.0, [240.0, 244.0, 255.0])];
    let i = (0..6).find(|&i| y <= stops[i + 1].0).unwrap_or(5);
    let x = ((y - stops[i].0) / (stops[i + 1].0 - stops[i].0)).clamp(0.0, 1.0);
    let c = std::array::from_fn::<f32, 3, _>(|k| mix(stops[i].1[k], stops[i + 1].1[k], x));
    Color32::from_rgb(c[0] as u8, c[1] as u8, c[2] as u8)
}

/// `word` in the Brush script painted as chrome, written from the left as `x` goes 0 to 1.
fn chrome_script(cx: &mut Cx, word: &str, at: Vec2, x: f32) {
    let size = (1250.0 / text(Face::Brush, word).width.max(1.0)).min(240.0);
    let mark = cx.out.mark();
    painted(cx, Face::Brush, word, at, size, 0.0, |_| Color32::from_rgb(190, 200, 230));
    cx.out.soften(mark, 0.1 * size * cx.u);
    deep(cx, Face::Brush, word, at, size, vec2(2.0, 4.0), Color32::from_rgb(16, 18, 26), |v| chrome(v.y));
    let wide = text(Face::Brush, word).width * size;
    let edge = screen(cx, at + vec2((x.clamp(0.0, 1.0) * 1.1 - 0.55) * wide, 0.0)).x;
    cx.out.keep(mark, &|q| edge - q.x);
}

// ------------------------------------------------------------------------------ shot E ----

/// The great heart's blocks, from the red rim in to pale pink at its middle.
const HEART_RAMP: [Block; 5] = [
    Block { lit: true, ..one([226, 28, 52], 0.08) },
    Block { lit: true, ..one([240, 62, 88], 0.08) },
    Block { lit: true, ..one([248, 104, 134], 0.08) },
    Block { lit: true, ..one([252, 150, 176], 0.07) },
    Block { lit: true, ..one([255, 194, 212], 0.06) },
];

/// The great heart of blocks, `pitch` a cell, its middle at `mid`: a red rim, pink thickening
/// to pale at the middle in stepped bands, a glint along its upper left and little hearts on it.
fn great_heart(w: &mut World, mid: V3, pitch: f32) {
    let (nx, ny) = (25i32, 23i32);
    let cells: Vec<[i32; 2]> = (0..nx).flat_map(|i| (0..ny).map(move |j| (i, j))).filter(|&(i, j)| in_heart(i, j, nx, ny)).map(|(i, j)| [i - nx / 2, j - ny / 2]).collect();
    let inside = |c: [i32; 2]| in_heart(c[0] + nx / 2, c[1] + ny / 2, nx, ny);
    // (How deep a cell lies: the most steps to the edge that stay inside, up to four.)
    let depth = |c: [i32; 2]| (1..5).find(|&d| [(d, 0), (-d, 0), (0, d), (0, -d), (d, d), (-d, d)].iter().any(|(a, b)| !inside([c[0] + a, c[1] + b]))).unwrap_or(5) - 1;
    let block = |c: [i32; 2]| {
        let glint = c[0] < -3 && c[1] > 3 && ((c[0] + c[1]) as f32 * 0.5).fract() < 0.34 && depth(c) <= 1;
        if glint {
            HEART_SHINE
        } else {
            let band = (depth(c) as usize).min(4);
            // (A step of noise between the bands.)
            let band = if rnd(hash(c[0], c[1]), 71) < 0.22 { (band + 1).min(4) } else { band };
            HEART_RAMP[band]
        }
    };
    let origin = add(mid, [0.0; 3]);
    w.cells(&cells, origin, [[pitch, 0.0, 0.0], [0.0, pitch, 0.0], [0.0, 0.0, pitch]], 3.0, &block, &|_| ([0.0; 3], 1.0));
    w.glows.push((add(mid, [0.0, 0.0, -4.0]), 30.0, [255, 70, 110], 0.16));
    for (k, (dx, dy)) in [(-6, 5), (-2, 7), (3, 4), (-4, 1), (5, 8), (1, 2)].into_iter().enumerate() {
        w.sprite(add(mid, [dx as f32 * pitch, dy as f32 * pitch - 0.2, -pitch * 1.6]), 0.2 * pitch, &LITTLE_HEART, &BLOOMS);
        let _ = k;
    }
}

/// A big red heart of blocks in a village garden at the golden hour, the last word in lavender
/// script before it, the boy and her hovering together in front.
fn garden(cx: &mut Cx, now: &Now, since: f32, span: f32) {
    let t = cx.t;
    let q = smooth(since / span);
    let eye = Eye::new(cx, [mix(-1.5, 0.5, q), mix(2.2, 3.0, q), mix(-14.0, -5.5, q)], [0.0, mix(8.0, 9.0, q), 22.0], 0.05 * (1.0 - q));
    let mut w = World::default();
    w.floor([-44.0, 44.0], [-30.0, 60.0], 0.0, eye.at, &|x, z| {
        let (xf, zf) = (x as f32, z as f32);
        let plaza = zf > 8.0 && zf < 24.0 && xf.abs() < 9.0;
        Some(if xf.abs() < 3.5 || plaza {
            if rnd(hash(x, z), 61) < 0.3 {
                PAVING_MOSS
            } else if rnd(hash(x, z), 63) < 0.05 {
                PETAL
            } else if rnd(hash(x, z), 64) < 0.4 {
                PAVING_DARK
            } else {
                PAVING
            }
        } else if rnd(hash(x, z), 62) < 0.05 {
            PETAL
        } else {
            GRASS
        })
    });
    // (The great heart, standing in the plaza, a glow behind it.)
    great_heart(&mut w, [0.0, 12.0, 22.0], 1.2);
    w.sun = Some(GOLDEN_SUN);
    // (Hedges and the flowers on them, lanterns on posts down the path.)
    let kinds: [&'static [&'static str]; 4] = [&FLOWER, &TULIP, &TUFT, &FERN];
    for side in [-1.0f32, 1.0] {
        w.boxed([side * 8.5 - 1.0, 0.0, -10.0], [2.0, 2.2, 30.0], HEDGE, false);
        w.boxed([side * 5.2 - 1.0, 0.0, 2.0], [2.0, 1.4, 14.0], HEDGE, false);
        for k in 0..22 {
            w.sprite([side * 8.5 + rnd(k, 78) - 0.5, 2.2, -9.0 + 1.4 * k as f32], 0.16, kinds[k % 3], &BLOOMS);
            w.sprite([side * 5.2 + rnd(k, 79) - 0.5, 1.4, 2.0 + 0.65 * k as f32], 0.15, kinds[(k + 1) % 3], &BLOOMS);
        }
        for z in [8.0f32, 14.0] {
            let x = side * 3.4;
            w.boxed([x - 0.2, 0.0, z], [0.4, 3.0, 0.4], BARK, false);
            w.boxed([x - 0.45, 3.0, z - 0.45], [0.9, 1.1, 0.9], LANTERN, false);
            w.glows.push(([x, 3.5, z], 6.0, [255, 200, 110], 0.12));
        }
        // (Blossom trees and round bushes beside the heart.)
        w.boxed([side * 17.0 - 5.0, 8.0, 24.0], [10.0, 9.0, 7.0], BLOSSOM, false);
        w.boxed([side * 17.0 - 0.6, 0.0, 25.0], [1.2, 8.0, 1.2], BARK, false);
        for (dx, dz, r) in [(11.0f32, 12.0f32, 2.2f32), (14.0, 18.0, 2.6), (7.0, 20.0, 1.8)] {
            w.boxed([side * dx - r, 0.0, dz - r], [2.0 * r, 1.6 * r, 2.0 * r], LEAF, false);
            w.boxed([side * dx - r * 0.7, 1.4 * r, dz - r * 0.7], [1.4 * r, 0.6 * r, 1.4 * r], BLOSSOM, false);
        }
    }
    for (x, z, n) in scatter([-34.0, 34.0], [-12.0, 46.0], 1.7, 79) {
        if x.abs() > 3.6 && far([x, 0.0, z], eye.at) > 9.0 && far([x, 0.0, z], eye.at) < 46.0 {
            w.sprite([x, 0.0, z], 0.15 + 0.1 * rnd(n, 80), kinds[n % 4], &BLOOMS);
        }
    }
    // (Cottages at both sides, windows lit; great oaks with their vines overhead; big mushrooms.)
    w.boxed([-30.0, 0.0, 6.0], [12.0, 8.0, 14.0], PLANK, false);
    w.boxed([-31.0, 8.0, 5.0], [14.0, 2.0, 16.0], ROOF, false);
    w.boxed([-29.0, 10.0, 7.0], [10.0, 2.0, 12.0], ROOF, false);
    w.boxed([-24.2, 2.6, 5.8], [2.4, 2.6, 0.3], LANTERN, false);
    w.boxed([28.0, 0.0, 8.0], [12.0, 7.0, 12.0], WHITE_BIRCH, false);
    w.boxed([27.0, 7.0, 7.0], [14.0, 2.0, 14.0], ROOF, false);
    w.boxed([30.0, 2.6, 7.8], [2.4, 2.6, 0.3], LANTERN, false);
    oak(&mut w, [-17, 0, 30], 4);
    oak(&mut w, [15, 0, 32], 5);
    // (The canopy: over the near path and at both sides, open over the heart so the golden sky shows.)
    w.boxed([-44.0, 19.0, -4.0], [88.0, 3.0, 12.0], LEAF, false);
    w.boxed([-44.0, 19.0, 8.0], [34.0, 3.0, 50.0], LEAF, false);
    w.boxed([10.0, 19.0, 8.0], [34.0, 3.0, 50.0], LEAF, false);
    // (A wall of hedge behind the heart, blossom in it, and roses along its foot.)
    w.boxed([-44.0, 0.0, 32.0], [88.0, 10.0, 3.0], LEAF, false);
    for k in 0..70 {
        w.boxed([-42.0 + 1.2 * k as f32 + rnd(k, 384), 1.0 + 9.0 * rnd(k, 385), 31.6], [1.0 + rnd(k, 386), 1.0, 0.6], [BLOSSOM, LILAC, PETAL, ROSE_LIGHT][k % 4], false);
    }
    w.glows.push(([0.0, 18.0, 30.0], 40.0, [255, 214, 130], 0.1));
    // (Gold vine chains hanging over the heart's top, and lanterns among the canopy's vines.)
    for k in 0..44 {
        let (x, z, long) = ((rnd(k, 381) - 0.5) * 70.0, 2.0 + rnd(k, 382) * 40.0, 1.5 + 5.0 * rnd(k, 383));
        w.boxed([x, 19.0 - long, z], [0.2, long, 0.2], VINE, false);
        if k % 7 == 0 {
            w.boxed([x - 0.3, 18.0 - long, z - 0.3], [0.8, 0.9, 0.8], LANTERN, false);
            w.glows.push(([x, 18.4 - long, z], 5.0, [255, 210, 120], 0.08));
        }
    }
    for k in 0..16 {
        let (x, z, long) = ((rnd(k, 397) - 0.5) * 26.0, 14.0 + 4.0 * rnd(k, 398), 4.0 + 6.0 * rnd(k, 399));
        for l in 0..long as i32 {
            let b = if l % 2 == 0 { LANTERN } else { VINE };
            w.boxed([x, 19.0 - l as f32 - 1.0, z], [0.35, 0.9, 0.35], b, false);
        }
    }
    for (x, z, big) in [(-10.0f32, 7.0f32, 1.3f32), (11.0, 11.0, 1.1), (-12.0, 17.0, 1.0), (9.0, 19.0, 1.3)] {
        w.boxed([x - 0.5 * big, 0.0, z - 0.5 * big], [big, 2.2 * big, big], WHITE_BIRCH, false);
        w.boxed([x - 2.0 * big, 2.2 * big, z - 2.0 * big], [4.0 * big, 1.2 * big, 4.0 * big], RED_CAP, false);
        for (dx, dz) in [(-1.0f32, -0.4f32), (0.8, 0.9), (0.3, -1.1), (-0.4, 1.2), (1.4, -0.2)] {
            w.boxed([x + dx * big - 0.3, 3.0 * big, z + dz * big - 0.3], [0.6, 0.5, 0.6], PETAL, false);
        }
    }
    rose_garden(&mut w, t);
    // (The two of them hover side by side before the heart's middle.)
    figure(&mut w, Who::Boy, [-2.2, 3.6, 10.0], [0.0, 0.1, 0.0], 2.2, &Pose::fly(t), 1.0);
    figure(&mut w, Who::Girl, [2.2, 3.6, 10.0], [0.0, 0.1, 0.0], 2.2, &Pose::fly(t + 0.7), 1.0);
    petals(&mut w, [0.0, 6.0, 12.0], t, [255, 214, 226]);
    sparks(&mut w, [0.0, 9.0, 16.0], t, 70, 12.0);
    let k = smooth(since / 0.8).powi(2);
    let toned = |c: [u8; 3]| c.map(|v| (f32::from(v) * k) as u8);
    let air = Air { sky: GOLDEN.sky.map(toned), haze: toned(GOLDEN.haze), fades: [70.0, 220.0], ..GOLDEN };
    draw(cx, &w, &eye, &air, &Rising { middle: [0.0, 12.0, 22.0], since });
    rays(cx, t, holo::a(Color32::from_rgb(255, 238, 190), k));
    // (The word again, in pastel script with a violet side, before the heart.)
    let word = now.text(7, N);
    let wide = text(Face::Brush, word).width.max(1.0);
    let size = (960.0 / wide).min(210.0);
    let lavender = move |v: Vec2| {
        let stops = [[244.0, 176.0, 222.0], [212.0, 184.0, 250.0], [176.0, 214.0, 240.0], [172.0, 196.0, 252.0], [200.0, 168.0, 246.0]];
        let x = (v.x / wide + 0.5).clamp(0.0, 1.0) * 4.0;
        let i = (x as usize).min(3);
        let c = std::array::from_fn::<f32, 3, _>(|k| mix(stops[i][k], stops[i + 1][k], x - i as f32) + 18.0 * (0.1 - v.y).max(0.0));
        Color32::from_rgb(c[0].min(255.0) as u8, c[1].min(255.0) as u8, c[2].min(255.0) as u8)
    };
    deep(cx, Face::Brush, word, vec2(0.0, -130.0), size, vec2(4.0, 8.0), Color32::from_rgb(104, 76, 168), lavender);
    for k in 0..14 {
        let at = screen(cx, vec2((rnd(k, 391) - 0.5) * 1500.0, (rnd(k, 392) - 0.5) * 850.0));
        glint(cx, at, (5.0 + 12.0 * rnd(k, 393)) * cx.u, 0.4 + 0.6 * ((t * 2.2 + k as f32).sin() * 0.5 + 0.5));
    }
    // (A burst of pink sparks as the heart appears.)
    let burst = since / 0.7;
    if burst < 1.0 {
        for k in 0..40 {
            let way = Vec2::angled(rnd(k, 395) * TAU);
            let (a, b) = (60.0 + 700.0 * burst * (0.4 + rnd(k, 396)), 80.0 + 760.0 * burst * (0.4 + rnd(k, 396)));
            let o = vec2(0.0, -130.0);
            cx.out.fill(&rod(screen(cx, o + way * a), screen(cx, o + way * b), 2.5 * cx.u), holo::a(Color32::from_rgb(255, 214, 236), (1.0 - burst) * cx.fade));
        }
    }
}

// ------------------------------------------------------------------------------ the roses ----

/// A round bush of leaves at `foot` with `n` blooms of roses over its skin, `r` blocks wide.
fn rose_bush(w: &mut World, [x, z]: [f32; 2], r: f32, n: usize) {
    w.boxed([x - r, 0.0, z - r], [2.0 * r, 1.2 * r, 2.0 * r], ROSE_STEM, false);
    w.boxed([x - 0.7 * r, 1.2 * r, z - 0.7 * r], [1.4 * r, 0.5 * r, 1.4 * r], ROSE_STEM, false);
    for k in 0..9 {
        let (a, h) = (TAU * rnd(n * 9 + k, 401), rnd(n * 9 + k, 402));
        let (reach, y) = (r * (1.0 - 0.3 * h), 0.3 * r + 1.4 * r * h);
        let bloom = [ROSES, ROSE_LIGHT, ROSES, LOVE][(n + k) % 4];
        w.boxed([x + a.cos() * reach - 0.25, y, z + a.sin() * reach - 0.25], [0.5, 0.5, 0.5], bloom, false);
    }
}

/// A trellis arch over the path at `z`, posts and beams of wood under climbing leaves and roses.
fn trellis(w: &mut World, z: f32) {
    for side in [-1.0f32, 1.0] {
        w.boxed([side * 4.0 - 0.18, 0.0, z - 0.18], [0.36, 5.0, 0.36], PLANK, false);
        w.boxed([side * 4.0 - 0.3, 0.0, z - 0.3], [0.6, 5.0, 0.6], ROSE_STEM, false);
    }
    for (x, y, wide) in [(4.4f32, 5.0f32, 8.8f32), (3.0, 5.5, 6.0), (1.5, 6.0, 3.0)] {
        w.boxed([-x, y, z - 0.25], [wide, 0.36, 0.36], PLANK, false);
        w.boxed([-x, y + 0.3, z - 0.4], [wide, 0.3, 0.6], ROSE_STEM, false);
    }
    for k in 0..30 {
        let (side, h) = (if k % 2 == 0 { -1.0f32 } else { 1.0 }, rnd(k, 411));
        let up = k as f32 / 29.0;
        let (x, y) = if up < 0.5 { (side * 4.0, 5.2 * h) } else { (side * (4.4 - 7.0 * h), 5.2 + 0.9 * h) };
        w.boxed([x - 0.3, y, z - 0.45 + 0.5 * rnd(k, 412)], [0.6, 0.6, 0.6], [ROSES, ROSE_LIGHT, LOVE][k % 3], false);
    }
}

/// Everything of the rose garden: bushes and blooms down the path, two arches, a ring of glowing
/// mushrooms on the plaza, and rose petals falling from the canopy.
fn rose_garden(w: &mut World, t: f32) {
    trellis(w, -7.0);
    for side in [-1.0f32, 1.0] {
        for j in 0..5 {
            let z = 3.0 + 3.0 * j as f32;
            for k in 0..3 {
                let bloom = [ROSES, ROSE_LIGHT, LOVE][(j + k) % 3];
                w.boxed([side * 4.2 - 0.25, 0.3 + 0.45 * k as f32, z + 0.9 * k as f32 - 0.5], [0.5, 0.5, 0.5], bloom, false);
            }
        }
        for (n, (x, z, r)) in [(4.8f32, 22.0f32, 1.5f32), (6.6, 25.5, 1.8), (3.2, 27.5, 1.3), (8.4, 23.0, 1.6)].into_iter().enumerate() {
            rose_bush(w, [side * x, z], r, n + if side > 0.0 { 5 } else { 0 });
        }
    }
    // (The fairy ring: twelve little mushrooms of pink light about the plaza's middle, each a lamp.)
    for k in 0..12 {
        let a = TAU * k as f32 / 12.0;
        let (x, z) = (5.4 * a.cos(), 15.5 + 5.4 * a.sin());
        let s = 1.4 + 0.6 * rnd(k, 413);
        w.boxed([x - 0.1 * s, 0.0, z - 0.1 * s], [0.2 * s, 0.5 * s, 0.2 * s], WHITE_BIRCH, false);
        w.boxed([x - 0.32 * s, 0.5 * s, z - 0.32 * s], [0.64 * s, 0.28 * s, 0.64 * s], GLOWCAP, false);
        w.glows.push(([x, 0.8 * s, z], 5.0, [255, 150, 206], 0.3 * (0.8 + 0.2 * (t * 1.3 + k as f32).sin())));
    }
    // (Red petals falling slowly through the whole garden, each at its own place in the world.)
    for (x, z, n) in scatter([-16.0, 16.0], [-8.0, 30.0], 2.4, 140) {
        let (life, sway) = (6.0 + 4.0 * rnd(n, 141), rnd(n, 143) * TAU);
        let age = (t / life + rnd(n, 142)).fract();
        let p = [x + 1.2 * (age * life * 0.9 + sway).sin(), 18.0 * (1.0 - age), z + 1.2 * (age * life * 0.7 + sway).cos()];
        w.speck(p, 0.3, if n % 3 == 0 { [255, 150, 186] } else { [232, 58, 90] }, 0.9 * (age * PI).sin().min(1.0), false);
    }
}
