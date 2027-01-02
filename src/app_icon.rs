//! The application icon: J.A.I.'s simple core as his board shows it, his name written in its
//! middle, as light on a black disc: the one picture that is him, from 256 px down to the tray.
//!
//! From the outside in: a bezel and a rim of ink crossed by the four compass marks, two orbit arcs
//! in the deep tone with white-hot ends and a fine yellow arc beside the upper one, the 60-tick
//! scale (the core's clock ring) with two solid yellow blocks, the band of four glass segments
//! with a white-hot filament on their inner edge, a dashed ring, the voice ring, a dotted ring and
//! "J.A.I." in white-hot wide capitals in his glow. Under 96 px the fine parts go and the name
//! becomes a bold "J"; under 40 px (taskbar, tray) the band is four solid arcs of his yellow
//! round that "J".
//!
//! Pure `std` on purpose: `build.rs` includes this file (`#[path]`) to write `assets/jai_icon.ico`
//! (taskbar, Alt-Tab, Explorer and the tray load it from the executable's resources), and the HUD
//! window takes the same pixels at runtime (`window_icon`). Every pixel is anti-aliased
//! analytically (coverage from signed distances) and 8 × 8 supersampled.

// The `.ico` encoders serve `build.rs` and the tests; the application itself only renders pixels.
#![cfg_attr(not(test), allow(dead_code))]

use std::f32::consts::{PI, TAU};

/// The largest frame (also the window icon).
pub const ICON_SIZE: u32 = 256;
/// The frames of the `.ico` (Windows picks the one closest to what it draws).
pub const ICO_SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
/// Samples per pixel along each axis (8 × 8 = 64).
pub const SUPERSAMPLE: usize = 8;

/// The disc's radius in unit space (the canvas spans −1 … 1).
pub const DISC: f32 = 0.97;
/// A ring: (centre-line radius, half stroke width, arc count, arc span in radians, phase of the
/// first arc's centre in radians, y down).
pub struct Ring {
    pub radius: f32,
    pub half: f32,
    pub arcs: usize,
    pub span: f32,
    pub phase: f32,
}
const fn deg(d: f32) -> f32 {
    d * PI / 180.0
}
/// The band: four segments of 62°, centred on the diagonals (three yellow arcs on black would
/// read as a radiation sign at taskbar size).
pub const BAND: Ring = Ring { radius: 0.575, half: 0.07, arcs: 4, span: deg(62.0), phase: deg(-45.0) };
/// The band of the taskbar frames: wider and broader, round a larger "J".
const BOLD_BAND: Ring = Ring { radius: 0.64, half: 0.1, ..BAND };
/// The orbit: two arcs in the deep tone, opposite each other (upper right, lower left).
pub const ORBIT: Ring = Ring { radius: 0.83, half: 0.017, arcs: 2, span: deg(112.0), phase: deg(-40.0) };
/// The fine yellow arc beside the upper orbit (the core's double arc).
const OUTER: Ring = Ring { radius: 0.872, half: 0.006, arcs: 1, span: deg(64.0), phase: deg(-52.0) };
/// Two solid yellow blocks on the scale.
const BLOCKS: Ring = Ring { radius: 0.725, half: 0.034, arcs: 2, span: deg(4.0), phase: deg(-152.0) };
const DASHES: Ring = Ring { radius: 0.455, half: 0.0045, arcs: 60, span: deg(3.0), phase: 0.0 };
/// The voice ring and the dotted ring inside it, round his name.
pub const VOICE: Ring = Ring { radius: 0.405, half: 0.01, arcs: 1, span: TAU, phase: 0.0 };
const DOTS: Ring = Ring { radius: 0.37, half: 0.0055, arcs: 90, span: deg(1.5), phase: 0.0 };
/// Cap heights: his name in the middle, the lone "J" of the smaller frames, the taskbar's "J".
pub const NAME_CAP: f32 = 0.16;
pub const J_CAP: f32 = 0.5;
pub const BOLD_J_CAP: f32 = 0.6;

/// A stroke of a letter, in cap heights from the letter's top left (y down).
#[derive(Clone, Copy)]
enum Stroke {
    Line([f32; 2], [f32; 2]),
    /// Centre, radius, from and to angle (radians, y down).
    Arc([f32; 2], f32, f32, f32),
}
use Stroke::{Arc, Line};

/// Wide capitals of the Eurostile kind, as the core's label writes them.
const J: &[Stroke] = &[Line([0.84, 0.0], [0.84, 0.66]), Arc([0.5, 0.66], 0.34, 0.0, PI / 2.0), Line([0.5, 1.0], [0.2, 1.0]), Arc([0.2, 0.8], 0.2, PI / 2.0, PI)];
const A: &[Stroke] = &[Line([0.0, 1.0], [0.5, 0.0]), Line([0.5, 0.0], [1.0, 1.0]), Line([0.22, 0.6], [0.78, 0.6])];
const I: &[Stroke] = &[Line([0.0, 0.0], [0.0, 1.0])];
const DOT: &[Stroke] = &[Line([0.0, 1.0], [0.0, 1.0])];
/// His name as the core writes it: (x offset in cap heights, letter), `NAME_WIDTH` wide.
const NAME: [(f32, &[Stroke]); 6] = [(0.0, J), (1.14, DOT), (1.44, A), (2.74, DOT), (3.04, I), (3.34, DOT)];
const NAME_WIDTH: f32 = 3.34;
const J_WIDTH: f32 = 0.84;

/// What the icon is drawn in (each colour 0–1): a theme's light, that light nearly white, the
/// light further back, its structure and its black.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colours {
    accent: [f32; 3],
    hot: [f32; 3],
    deep: [f32; 3],
    ink: [f32; 3],
    void: [f32; 3],
}

/// His own yellow: the program's file and the phone's app, whose picture is built in.
pub const HIS: Colours = Colours::new([0xFF, 0xD4, 0x00], [0xFF, 0x8A, 0x00], [0xEE, 0xF3, 0xF7], [0x02, 0x03, 0x04]);
const WHITE: [f32; 3] = [1.0; 3];

impl Colours {
    pub const fn new(accent: [u8; 3], deep: [u8; 3], ink: [u8; 3], void: [u8; 3]) -> Self {
        const fn unit(c: [u8; 3]) -> [f32; 3] {
            [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
        }
        // (Three parts white.)
        let hot = [(accent[0] as u16 + 765) / 4, (accent[1] as u16 + 765) / 4, (accent[2] as u16 + 765) / 4];
        Self { accent: unit(accent), hot: unit([hot[0] as u8, hot[1] as u8, hot[2] as u8]), deep: unit(deep), ink: unit(ink), void: unit(void) }
    }
}

/// Coverage of a stroke of half-width `half` at distance `d` (`px` = one pixel in unit space).
fn cover(d: f32, half: f32, px: f32) -> f32 {
    ((half - d) / px + 0.5).clamp(0.0, 1.0)
}

fn over(dst: &mut [f32; 3], colour: [f32; 3], alpha: f32) {
    for i in 0..3 {
        dst[i] += (colour[i] - dst[i]) * alpha.clamp(0.0, 1.0);
    }
}

fn add(dst: &mut [f32; 3], colour: [f32; 3], amount: f32) {
    for i in 0..3 {
        dst[i] += colour[i] * amount.max(0.0);
    }
}

/// How far the angle `theta` lies inside the nearest of `count` arcs of angular width `span`
/// spaced evenly from `phase`, as a length along the circle of radius `r` (negative in a gap).
pub fn arc_inside(theta: f32, r: f32, phase: f32, count: usize, span: f32) -> f32 {
    (0..count)
        .map(|k| {
            let d = (theta - phase - k as f32 * TAU / count as f32 + PI).rem_euclid(TAU) - PI;
            (span / 2.0 - d.abs()) * r
        })
        .fold(f32::MIN, f32::max)
}

/// How much of a ring's stroke covers the point (r, theta): its arcs cut flat and radial.
fn on_ring(ring: &Ring, r: f32, theta: f32, px: f32) -> f32 {
    // Most samples miss the stroke entirely. Only those on it need the arc ends.
    let radial = cover((r - ring.radius).abs(), ring.half.max(px * 0.6), px);
    if radial == 0.0 || ring.span >= TAU {
        return radial;
    }
    radial * (arc_inside(theta, r, ring.phase, ring.arcs, ring.span) / px + 0.5).clamp(0.0, 1.0)
}

/// A glow round a ring's centre line: light that falls off through the deep tone (never a dim
/// yellow, which reads as olive).
fn glow(c: &mut [f32; 3], of: &Colours, ring: &Ring, r: f32, theta: f32, reach: f32, strength: f32) {
    let ends = if ring.span >= TAU { 1.0 } else { (-(arc_inside(theta, r, ring.phase, ring.arcs, ring.span).min(0.0) / 0.06).powi(2)).exp() };
    let d = (r - ring.radius).abs() / reach;
    add(c, of.accent, (-(d * 2.4).powi(2)).exp() * 0.30 * strength * ends);
    add(c, of.deep, (-d.powi(2)).exp() * 0.16 * strength * ends);
}

fn stroke_distance(stroke: &Stroke, x: f32, y: f32) -> f32 {
    match *stroke {
        Line(a, b) => {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let t = (((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
            (x - a[0] - t * dx).hypot(y - a[1] - t * dy)
        }
        Arc(c, r, from, to) if (from..=to).contains(&(y - c[1]).atan2(x - c[0])) => ((x - c[0]).hypot(y - c[1]) - r).abs(),
        Arc(c, r, from, to) => [from, to].iter().map(|a| (x - c[0] - r * a.cos()).hypot(y - c[1] - r * a.sin())).fold(f32::MAX, f32::min),
    }
}

/// Distance from (x, y) to `letters` written `cap` high, `width` wide, centred on the origin.
fn writing(letters: &[(f32, &[Stroke])], width: f32, cap: f32, x: f32, y: f32) -> f32 {
    let (u, v) = (x / cap + width / 2.0, y / cap + 0.5);
    letters.iter().flat_map(|(dx, strokes)| strokes.iter().map(move |s| stroke_distance(s, u - dx, v))).fold(f32::MAX, f32::min) * cap
}

/// Letters of light at distance `d`: a white-hot stroke in a glow that falls off through his
/// yellow into the deep tone.
fn lettering(c: &mut [f32; 3], of: &Colours, d: f32, half: f32, px: f32, strength: f32) {
    add(c, of.accent, (-(d / (half * 4.0)).powi(2)).exp() * 0.45 * strength);
    add(c, of.deep, (-(d / (half * 10.0)).powi(2)).exp() * 0.18 * strength);
    over(c, of.hot, cover(d, half.max(px * 0.55), px));
    over(c, WHITE, cover(d, (half * 0.5).max(px * 0.35), px));
}

/// Colour and alpha of one sample at unit coordinates (x, y), y down; `px` = one pixel.
fn sample(x: f32, y: f32, px: f32, of: &Colours) -> ([f32; 3], f32) {
    let (r, theta) = (x.hypot(y), y.atan2(x));
    let alpha = cover(r - DISC, 0.0, px);
    if alpha <= 0.0 {
        return ([0.0; 3], 0.0);
    }
    // What shows depends on the pixels across: every part from 96 px, the orbit, the filament and
    // a lone "J" from 40 px, bold shapes with little glow below (taskbar, tray).
    let pixels = 2.0 / px;
    let (full, bold) = (pixels >= 96.0, pixels < 40.0);
    let strength = if bold { 0.4 } else { 1.0 };
    let between = |lo: f32, hi: f32| cover((r - (lo + hi) / 2.0).abs(), (hi - lo) / 2.0, px);
    // Black glass, a breath lighter at the top.
    let mut c = of.void;
    add(&mut c, of.ink, 0.03 * (0.5 - 0.5 * y));
    if full {
        // The dot grid of the drafting table.
        let (gx, gy) = (x - (x * 10.0).round() / 10.0, y - (y * 10.0).round() / 10.0);
        over(&mut c, of.ink, cover(gx.hypot(gy), 0.006, px) * 0.14);
        // Bezel, rim and the four compass marks crossing them.
        over(&mut c, of.ink, cover((r - 0.952).abs(), 0.004, px) * 0.3);
        over(&mut c, of.ink, cover((r - 0.905).abs(), 0.005, px) * 0.45);
        let quarter = (theta / (PI / 2.0)).round() * PI / 2.0;
        over(&mut c, of.ink, cover((theta - quarter).abs() * r, 0.007, px) * between(0.855, 0.955) * 0.9);
        // The scale: 60 ticks, every fifth one longer and brighter, and two solid blocks on it.
        let step = TAU / 60.0;
        let nearest = (theta / step).round();
        let long = (nearest as i32).rem_euclid(5) == 0;
        let reach = if long { between(0.68, 0.77) } else { between(0.705, 0.77) };
        over(&mut c, of.ink, cover((theta - nearest * step).abs() * r, if long { 0.006 } else { 0.004 }, px) * reach * if long { 0.8 } else { 0.4 });
        glow(&mut c, of, &BLOCKS, r, theta, 0.05, 0.5);
        over(&mut c, of.accent, on_ring(&BLOCKS, r, theta, px));
        glow(&mut c, of, &OUTER, r, theta, 0.04, 0.5);
        over(&mut c, of.accent, on_ring(&OUTER, r, theta, px) * 0.9);
    }
    if pixels >= 22.0 {
        // The orbit in the deep tone, its ends white-hot at full size.
        let orbit = Ring { half: if full { ORBIT.half } else { 0.035 }, ..ORBIT };
        glow(&mut c, of, &orbit, r, theta, 0.07, 0.6 * strength);
        over(&mut c, of.deep, on_ring(&orbit, r, theta, px));
        for k in 0..ORBIT.arcs * usize::from(full) {
            for side in [-1.0, 1.0] {
                let a = ORBIT.phase + k as f32 * TAU / ORBIT.arcs as f32 + side * ORBIT.span / 2.0;
                let d = (x - ORBIT.radius * a.cos()).hypot(y - ORBIT.radius * a.sin());
                add(&mut c, of.accent, (-(d / 0.04).powi(2)).exp() * 0.4);
                over(&mut c, of.hot, cover(d, 0.022, px));
            }
        }
    }
    // The band: glass lit from its inner edge, and the filament there.
    let band = if bold { BOLD_BAND } else { BAND };
    glow(&mut c, of, &band, r, theta, 0.16, strength);
    if bold {
        over(&mut c, of.accent, on_ring(&band, r, theta, px));
    } else {
        let across = ((r - (band.radius - band.half)) / (2.0 * band.half)).clamp(0.0, 1.0);
        over(&mut c, of.accent, on_ring(&band, r, theta, px) * (0.24 - 0.22 * across));
        let filament = Ring { radius: band.radius - band.half, half: if full { 0.014 } else { 0.022 }, ..BAND };
        over(&mut c, of.hot, on_ring(&filament, r, theta, px));
    }
    // His light in the middle, and his name in it.
    add(&mut c, of.deep, (-(r / 0.3).powi(2)).exp() * 0.12 * strength);
    if full {
        over(&mut c, of.ink, on_ring(&DASHES, r, theta, px) * 0.5);
        glow(&mut c, of, &VOICE, r, theta, 0.05, 0.5);
        over(&mut c, of.accent, on_ring(&VOICE, r, theta, px) * 0.95);
        over(&mut c, of.accent, on_ring(&DOTS, r, theta, px) * 0.7);
        if r < 0.42 {
            lettering(&mut c, of, writing(&NAME, NAME_WIDTH, NAME_CAP, x, y), 0.0125, px, 1.0);
        }
    } else {
        let (cap, half) = if bold { (BOLD_J_CAP, 0.08) } else { (J_CAP, 0.045) };
        lettering(&mut c, of, writing(&[(0.0, J)], J_WIDTH, cap, x, y), half, px, strength);
    }
    (c, alpha)
}

/// The icon as straight (non-premultiplied) RGBA, `size` × `size`, 8 × 8 supersampled.
pub fn render_icon_rgba(size: u32, of: &Colours) -> Vec<u8> {
    let n = size.max(1) as usize;
    let px = 2.0 / n as f32;
    let k = SUPERSAMPLE;
    let mut out = vec![0u8; n * n * 4];
    for j in 0..n {
        for i in 0..n {
            let (mut c, mut a) = ([0.0f32; 3], 0.0f32);
            for sy in 0..k {
                for sx in 0..k {
                    let x = (i as f32 + (sx as f32 + 0.5) / k as f32) * px - 1.0;
                    let y = (j as f32 + (sy as f32 + 0.5) / k as f32) * px - 1.0;
                    let (sc, sa) = sample(x, y, px, of);
                    for q in 0..3 {
                        c[q] += sc[q] * sa;
                    }
                    a += sa;
                }
            }
            let o = (j * n + i) * 4;
            if a > 0.0 {
                for q in 0..3 {
                    out[o + q] = ((c[q] / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            out[o + 3] = ((a / (k * k) as f32).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    out
}

// ---------------------------------------------------------------------------- encoders ----

pub(crate) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in bytes {
        a = (a + x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// A PNG of straight RGBA pixels (zlib with stored deflate blocks: no compressor needed).
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width as usize * 4 + 1) * height as usize);
    for row in rgba.chunks_exact(width as usize * 4) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (k, block) in blocks.iter().enumerate() {
        zlib.push(u8::from(k + 1 == blocks.len()));
        let len = block.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    png_chunk(&mut png, b"IHDR", &ihdr);
    png_chunk(&mut png, b"IDAT", &zlib);
    png_chunk(&mut png, b"IEND", &[]);
    png
}

/// A 32-bit DIB for an `.ico` frame: BITMAPINFOHEADER (double height), bottom-up BGRA rows and an
/// all-zero AND mask (the alpha channel decides).
fn encode_dib(size: u32, rgba: &[u8]) -> Vec<u8> {
    let n = size as usize;
    let mask_row = n.div_ceil(32) * 4;
    let mut out = Vec::with_capacity(40 + n * n * 4 + mask_row * n);
    for v in [40u32, size, size * 2] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    for v in [0u32, (n * n * 4 + mask_row * n) as u32, 0, 0, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for row in (0..n).rev() {
        for px in rgba[row * n * 4..(row + 1) * n * 4].chunks_exact(4) {
            out.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    out.resize(out.len() + mask_row * n, 0);
    out
}

/// An `.ico` with one frame per (size, RGBA): PNG for 256 px, DIB for the small sizes.
pub fn encode_ico(frames: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let images: Vec<Vec<u8>> = frames.iter().map(|(s, px)| if *s >= 256 { encode_png(*s, *s, px) } else { encode_dib(*s, px) }).collect();
    let mut out = Vec::new();
    out.extend_from_slice(&[0, 0, 1, 0]);
    out.extend_from_slice(&(frames.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * frames.len();
    for ((size, _), image) in frames.iter().zip(&images) {
        let dim = if *size >= 256 { 0 } else { *size as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(image.len() as u32).to_le_bytes());
        out.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += image.len();
    }
    for image in images {
        out.extend_from_slice(&image);
    }
    out
}

/// The full icon file (all `ICO_SIZES`).
pub fn icon_ico(of: &Colours) -> Vec<u8> {
    let frames: Vec<(u32, Vec<u8>)> = ICO_SIZES.iter().map(|s| (*s, render_icon_rgba(*s, of))).collect();
    encode_ico(&frames)
}

/// His icon in the colours of his theme. (Sir, 2026-12-14: "make it so that JAIs app icon changes
/// acordingly to his set theme".)
#[cfg(jai_app)]
pub use worn::{colours, drawn, follow, wear, window_icon};

#[cfg(jai_app)]
mod worn {
    use super::*;
    use crate::holo_theme::Theme;
    use crate::crash_guard::lock;
    use eframe::egui::IconData;
    use std::sync::{Arc, Mutex};

    /// The colours it wears, and the picture his windows carry in them.
    static WORN: Mutex<(Colours, Option<Arc<IconData>>)> = Mutex::new((HIS, None));

    fn picture(of: Colours) -> Arc<IconData> {
        Arc::new(IconData { rgba: render_icon_rgba(ICON_SIZE, &of), width: ICON_SIZE, height: ICON_SIZE })
    }

    /// The icon of his windows and their taskbar entries: one `Arc` until the theme changes (egui
    /// tells icons apart by it, and sets a new one).
    pub fn window_icon() -> Arc<IconData> {
        let mut worn = lock(&WORN);
        let of = worn.0;
        worn.1.get_or_insert_with(|| picture(of)).clone()
    }

    /// The colours it wears now.
    pub fn colours() -> Colours {
        lock(&WORN).0
    }

    /// His icon as he wears it, `size` pixels wide (straight RGBA): drawn once for each theme.
    pub fn drawn(size: u32) -> Arc<Vec<u8>> {
        type Drawn = (u32, Colours, Arc<Vec<u8>>);
        static DRAWN: Mutex<Vec<Drawn>> = Mutex::new(Vec::new());
        let of = colours();
        if let Some((.., rgba)) = lock(&DRAWN).iter().find(|(s, c, _)| *s == size && *c == of) {
            return rgba.clone();
        }
        let rgba = Arc::new(render_icon_rgba(size, &of));
        let mut drawn = lock(&DRAWN);
        drawn.retain(|(_, c, _)| *c == of);
        drawn.push((size, of, rgba.clone()));
        rgba
    }

    /// From the board's frame: his icon takes each new theme once it stands (not every step of
    /// its fade), on a thread of its own: drawing it takes a moment.
    pub fn follow() {
        static THEME: Mutex<Option<Theme>> = Mutex::new(None);
        static ONE: Mutex<()> = Mutex::new(());
        if cfg!(test) || crate::holo_theme::fading() || crate::holo_theme::active_name() == crate::theme_song::NAME {
            return;
        }
        let theme = crate::holo_theme::current();
        if lock(&THEME).replace(theme) == Some(theme) {
            return;
        }
        std::thread::spawn(|| {
            // (One after the other, and the newest theme, whichever change started this.)
            let _one = lock(&ONE);
            let newest = *lock(&THEME);
            if let Some(theme) = newest {
                wear(theme);
            }
            if crate::platform::hands_off() || crate::live_self_tester::dry() {
                return;
            }
            match show() {
                Ok(true) => tracing::info!("[THEME] My icon wears {}", crate::holo_theme::active_name()),
                Ok(false) => {}
                Err(e) => tracing::warn!("[THEME] The desktop keeps the icon it had: {e}"),
            }
        });
    }

    /// His windows' icon in the colours of `theme`. (The first one is drawn with the lock held:
    /// a window that asks for it meanwhile waits, and does not draw its own.)
    pub fn wear(theme: Theme) {
        let of = Colours::new(theme.accent, theme.deep, theme.ink, theme.void);
        let mut worn = lock(&WORN);
        if worn.1.is_none() {
            *worn = (of, Some(picture(of)));
        } else if worn.0 != of {
            drop(worn);
            let new = picture(of);
            *lock(&WORN) = (of, Some(new));
            crate::gui::refresh();
        }
    }

    /// What the desktop shows for him (taskbar, start menu) takes the picture; whether it was
    /// another one. KDE keeps what it has loaded, so it is told: its icon loader drops the old
    /// picture, the taskbar asks anew once a menu entry changed, and a start button that shows him
    /// once its own setting did (tried on a Plasma of its own, 2026-12-15).
    #[cfg(target_os = "linux")]
    fn show() -> Result<bool, String> {
        const PLASMA: &str = "org.kde.plasmashell";
        let data = crate::installer::data_home().ok_or("no folder for programs' data")?;
        let folder = data.join("icons/hicolor/256x256/apps");
        let file = folder.join("jaios.png");
        let png = encode_png(ICON_SIZE, ICON_SIZE, &window_icon().rgba);
        if std::fs::read(&file).is_ok_and(|now| now == png) {
            return Ok(false);
        }
        std::fs::create_dir_all(&folder).and_then(|_| std::fs::write(&file, png)).map_err(|e| format!("{}: {e}", file.display()))?;
        if !crate::plasma::available() {
            return Ok(true);
        }
        crate::kde::bus()?.emit_signal(None::<&str>, "/KIconLoader", "org.kde.KIconLoader", "iconChanged", &(0i32,)).map_err(|e| e.to_string())?;
        let entry = std::fs::File::options().append(true).open(data.join("applications/jai.desktop"));
        let _ = entry.and_then(|entry| entry.set_modified(std::time::SystemTime::now()));
        let _ = std::process::Command::new("kbuildsycoca6").output();
        let button = |from: &str, to: &str| {
            let script = format!(r#"for (const p of panels()) for (const id of p.widgetIds) {{ const w = p.widgetById(id); w.currentConfigGroup = ["General"]; if (w.readConfig("icon") == {}) w.writeConfig("icon", {}); }}"#, serde_json::json!(from), serde_json::json!(to));
            crate::kde::call::<_, String>(PLASMA, "/PlasmaShell", "org.kde.PlasmaShell", "evaluateScript", &(script.as_str(),))
        };
        let path = file.to_string_lossy();
        button("jaios", &path)?;
        std::thread::sleep(std::time::Duration::from_millis(400));
        button(&path, "jaios").map(|_| true)
    }

    /// What Windows shows for him takes the picture: his open windows, and the shortcuts to him
    /// (the Start menu's, a pin in the taskbar). A file named after the colours: Explorer keeps
    /// the picture of a name it knows.
    #[cfg(windows)]
    fn show() -> Result<bool, String> {
        crate::win32::wear_icon();
        let of = colours();
        let [r, g, b] = of.accent.map(|v| (v * 255.0).round() as u8);
        let [dr, dg, db] = of.deep.map(|v| (v * 255.0).round() as u8);
        let name = format!("jai-icon-{r:02x}{g:02x}{b:02x}{dr:02x}{dg:02x}{db:02x}.ico");
        let folder = std::env::current_exe().ok().and_then(|exe| exe.parent().map(std::path::Path::to_path_buf)).ok_or("no folder of my own")?;
        let file = folder.join(&name);
        if !file.is_file() {
            std::fs::write(&file, icon_ico(&of)).map_err(|e| format!("{}: {e}", file.display()))?;
        }
        let changed = crate::installer::shortcuts_show(&file)?;
        for old in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let other = old.file_name().to_string_lossy().into_owned();
            if other.starts_with("jai-icon-") && other != name {
                let _ = std::fs::remove_file(old.path());
            }
        }
        Ok(changed)
    }

    /// (A phone's home screen keeps the app's own picture.)
    #[cfg(not(any(windows, target_os = "linux")))]
    fn show() -> Result<bool, String> {
        Ok(false)
    }
}

#[cfg(all(test, jai_app))]
mod tests {
    use super::*;

    fn pixel(rgba: &[u8], n: usize, x: usize, y: usize) -> [u8; 4] {
        let o = (y * n + x) * 4;
        [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]]
    }

    /// The 256 px pixel at `radius` (of the canvas's half) from the centre, `deg` degrees (y down).
    fn polar(rgba: &[u8], radius: f32, deg: f32) -> [u8; 4] {
        let (s, c) = deg.to_radians().sin_cos();
        pixel(rgba, 256, (128.0 + radius * 128.0 * c) as usize, (128.0 + radius * 128.0 * s) as usize)
    }

    /// His yellow, lit: red and green high, blue low.
    fn is_yellow(p: [u8; 4]) -> bool {
        p[0] > 200 && p[1] > 150 && p[2] < 150
    }

    fn is_deep(p: [u8; 4]) -> bool {
        p[0] > 200 && p[1] > 90 && p[1] < 190 && p[2] < 90
    }

    fn is_dark(p: [u8; 4]) -> bool {
        (p[0] as u32 + p[1] as u32 + p[2] as u32) < 130
    }

    #[test]
    fn the_icon_is_his_core_with_his_name_in_it() {
        let rgba = &render_icon_rgba(256, &HIS);
        // A disc: clear in the corners, opaque black inside.
        assert_eq!(pixel(rgba, 256, 3, 3)[3], 0);
        let edge = polar(rgba, 0.935, 45.0);
        assert!(edge[3] == 255 && is_dark(edge), "{edge:?}");
        // "J.A.I." in white-hot capitals: the J's stem and the I's, with dark air under the name.
        let white = |p: [u8; 4]| p[0] > 230 && p[1] > 220 && p[2] > 180;
        let (j, i) = (pixel(rgba, 256, 111, 125), pixel(rgba, 256, 156, 128));
        assert!(white(j) && white(i), "the name: J {j:?}, I {i:?}");
        assert!(is_dark(polar(rgba, 0.33, 90.0)), "{:?}", polar(rgba, 0.33, 90.0));
        // The band's four segments, with gaps between them; the filament on their inner edge.
        for k in 0..4 {
            let arc = -45.0 + 90.0 * k as f32;
            let filament = polar(rgba, BAND.radius - BAND.half, arc);
            assert!(filament[0] > 230 && filament[1] > 200, "the filament is white-hot at {arc}°: {filament:?}");
            let glass = polar(rgba, BAND.radius, arc);
            assert!(glass[0] > 110 && glass[1] > 80 && glass[2] < 60, "the glass is lit warm at {arc}°: {glass:?}");
            let gap = polar(rgba, BAND.radius, arc + 45.0);
            assert!(!is_yellow(gap), "gap at {}°: {gap:?}", arc + 45.0);
        }
        // The glass of a segment is lit from its inner edge: brighter there than at its outer.
        let lum = |p: [u8; 4]| p[0] as u32 + p[1] as u32;
        assert!(lum(polar(rgba, BAND.radius - BAND.half * 0.5, -45.0)) > lum(polar(rgba, BAND.radius + BAND.half * 0.8, -45.0)) + 30);
        // The orbit in the deep tone with a gap; the fine parts exist at full size: a long tick
        // of the scale at the top.
        assert!(is_deep(polar(rgba, ORBIT.radius, -40.0)), "{:?}", polar(rgba, ORBIT.radius, -40.0));
        assert!(is_dark(polar(rgba, ORBIT.radius, 50.0)), "{:?}", polar(rgba, ORBIT.radius, 50.0));
        let tick = polar(rgba, 0.72, -90.0);
        assert!(tick[0] > 120 && tick[2] > 120, "tick {tick:?}");
    }

    /// Sir, 2026-12-14: "make it so that JAIs app icon changes acordingly to his set theme". In
    /// every theme his voice ring is that theme's light, in the taskbar's size too, and the black
    /// stays black; `app_icon_<theme>.png` shows each.
    #[test]
    fn the_icon_wears_every_theme() {
        let near = |p: [u8; 4], c: [u8; 3], by: u8| (0..3).all(|i| p[i].abs_diff(c[i]) < by);
        for (name, _, theme) in crate::holo_theme::PRESETS {
            let of = Colours::new(theme.accent, theme.deep, theme.ink, theme.void);
            let rgba = render_icon_rgba(256, &of);
            let _ = std::fs::write(format!("target/ui-snapshots/app_icon_{name}.png"), encode_png(256, 256, &rgba));
            assert!(near(polar(&rgba, VOICE.radius, 90.0), theme.accent, 40), "{name}: {:?}", polar(&rgba, VOICE.radius, 90.0));
            assert!(is_dark(polar(&rgba, 0.935, 45.0)), "{name}: the rim is black");
            let small = render_icon_rgba(32, &of);
            assert!((0..32 * 32).filter(|i| near(pixel(&small, 32, i % 32, i / 32), theme.accent, 60)).count() > 60, "{name} in the taskbar");
        }
        assert_eq!(render_icon_rgba(48, &Colours::new([0xFF, 0xD4, 0], [0xFF, 0x8A, 0], [0xEE, 0xF3, 0xF7], [2, 3, 4])), render_icon_rgba(48, &HIS));
    }

    #[test]
    fn arcs_repeat_by_their_count() {
        assert!(arc_inside(BAND.phase, 1.0, BAND.phase, BAND.arcs, BAND.span) > 0.0);
        assert!(arc_inside(BAND.phase + PI / 4.0, 1.0, BAND.phase, BAND.arcs, BAND.span) < 0.0);
        assert!(arc_inside(BAND.phase + TAU / 4.0, 1.0, BAND.phase, BAND.arcs, BAND.span) > 0.0);
    }

    #[test]
    fn snapshot_icon_frames() {
        // The 256 px icon and the smaller frames (nearest-neighbour, enlarged) as PNGs.
        let dir = std::path::Path::new("target/ui-snapshots");
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(dir.join("app_icon_256.png"), encode_png(256, 256, &render_icon_rgba(256, &HIS)));
        for (size, zoom) in [(16u32, 8u32), (24, 6), (32, 4), (48, 3), (64, 2), (128, 1)] {
            let small = render_icon_rgba(size, &HIS);
            let big = size * zoom;
            let mut up = vec![0u8; (big * big * 4) as usize];
            for y in 0..big {
                for x in 0..big {
                    let s = (((y / zoom) * size + x / zoom) * 4) as usize;
                    let d = ((y * big + x) * 4) as usize;
                    up[d..d + 4].copy_from_slice(&small[s..s + 4]);
                }
            }
            let _ = std::fs::write(dir.join(format!("app_icon_{size}_x{zoom}.png")), encode_png(big, big, &up));
        }
    }

    #[test]
    fn the_taskbar_frames_show_his_j_in_his_yellow() {
        for size in [16usize, 24, 32] {
            let rgba = render_icon_rgba(size as u32, &HIS);
            let px = |x: usize, y: usize| pixel(&rgba, size, x, y);
            assert!(px(0, 0)[3] < 16, "clear corner at {size} px: {:?}", px(0, 0));
            let all: Vec<(usize, [u8; 4])> = (0..size * size).map(|i| (i, px(i % size, i / size))).collect();
            // His yellow survives at taskbar size, the "J" is white in the middle, the dark dominates.
            assert!(all.iter().filter(|(_, p)| p[0] > 170 && p[1] > 130 && p[2] < 120).count() >= size * 3 / 2, "yellow at {size} px");
            let white: Vec<usize> = all.iter().filter(|(_, p)| p[0] > 170 && p[1] > 170 && p[2] > 130).map(|(i, _)| *i).collect();
            assert!(white.len() >= size / 2, "a white J at {size} px: {} pixels", white.len());
            let middle = |coord: fn(usize, usize) -> usize| white.iter().map(|i| coord(*i, size) as f32 + 0.5).sum::<f32>() / white.len() as f32 / size as f32;
            let (x, y) = (middle(|i, n| i % n), middle(|i, n| i / n));
            assert!((x - 0.5).abs() < 0.2 && (y - 0.5).abs() < 0.2, "the J stands in the middle at {size} px: ({x}, {y})");
            let dark = all.iter().filter(|(_, p)| p[3] == 255 && is_dark(*p)).count();
            assert!(dark * 6 > size * size, "dark pixels at {size} px: {dark}");
        }
    }

    #[test]
    fn ico_holds_every_size_with_a_valid_png_frame() {
        let ico = icon_ico(&HIS);
        assert_eq!(&ico[0..4], &[0, 0, 1, 0]);
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        assert_eq!(count, ICO_SIZES.len());
        for k in 0..count {
            let e = &ico[6 + 16 * k..22 + 16 * k];
            let size = u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(e[12..16].try_into().unwrap()) as usize;
            assert!(offset + size <= ico.len());
            let data = &ico[offset..offset + size];
            if e[0] == 0 {
                assert!(data.starts_with(b"\x89PNG\r\n\x1a\n"));
                // The PNG decodes back to the same pixels.
                let decoded = image::load_from_memory(data).expect("valid PNG").to_rgba8();
                assert_eq!(decoded.dimensions(), (256, 256));
                assert_eq!(decoded.as_raw(), &render_icon_rgba(256, &HIS));
            } else {
                assert_eq!(u32::from_le_bytes(data[0..4].try_into().unwrap()), 40, "BITMAPINFOHEADER");
                assert_eq!(u32::from_le_bytes(data[4..8].try_into().unwrap()), e[0] as u32);
            }
        }
    }
}
