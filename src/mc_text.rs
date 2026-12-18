//! The film's words: pictures of words for glowing letters, and words made of blocks.

use ab_glyph::{point, Font, FontRef, GlyphId, PxScale, ScaleFont};

/// The party lyrics' serif face.
pub static SERIF: &[u8] = include_bytes!("../assets/fonts/party/JAI-PartySerif.ttf");
/// The party lyrics' high-contrast face.
pub static DIDONE: &[u8] = include_bytes!("../assets/fonts/party/JAI-PartyDidone.ttf");
/// The party lyrics' brush script.
pub static SCRIPT: &[u8] = include_bytes!("../assets/fonts/party/KaushanScript-Regular.ttf");
/// The party lyrics' book face.
pub static BOOK: &[u8] = include_bytes!("../assets/fonts/party/JAI-PartyBook.ttf");
/// The party lyrics' heavy face.
pub static HEAVY: &[u8] = include_bytes!("../assets/fonts/party/JAI-PartyHeavy.ttf");
/// A blocky display face.
pub static BLOCKY: &[u8] = include_bytes!("../assets/fonts/party/Bungee-Regular.ttf");
/// A marker handwriting face.

/// The widest a word's picture may be, in pixels.
const MAX_W: u32 = 4096;
/// Rows of a Minecraft glyph, and how many of them lie above the baseline.
const ROWS: i32 = 8;
const ASCENT: i32 = 7;

/// One glyph as lit font pixels (x, row from the top) and its advance (its width and a pixel).
struct Glyph {
    px: Vec<[i32; 2]>,
    advance: i32,
}

/// Minecraft's own pixel font, read from its `ascii.png`.
pub struct MineFont {
    /// Per character code: the lit pixels of its 8x8 cell, as one bit per column in each row.
    rows: Vec<[u8; 8]>,
}

impl MineFont {
    /// Reads the 16x16 grid of glyph cells from a picture of `w` by `h` RGBA bytes.
    /// shortcut: cells are sampled on an 8x8 grid (a larger cell is sampled sparsely), fine for the real 128x128 picture.
    pub fn new(rgba: &[u8], w: u32, h: u32) -> MineFont {
        let cell = (w / 16).max(1);
        let step = (cell / 8).max(1);
        let lit = |x: u32, y: u32| x < w && y < h && rgba.get(((y * w + x) * 4 + 3) as usize).is_some_and(|&a| a > 127);
        let rows = (0..256u32)
            .map(|code| {
                let (cx, cy) = ((code % 16) * cell, (code / 16) * cell);
                let mut g = [0u8; 8];
                for (gy, row) in g.iter_mut().enumerate() {
                    for gx in 0..8u32 {
                        if lit(cx + gx * step, cy + gy as u32 * step) {
                            *row |= 1 << gx;
                        }
                    }
                }
                g
            })
            .collect();
        MineFont { rows }
    }

    /// The glyph for a character: from the picture, else drawn from the heavy font at the same height.
    fn glyph(&self, ch: char) -> Option<Glyph> {
        let ch = match ch {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            c => c,
        };
        if ch == ' ' {
            return Some(Glyph { px: vec![], advance: 4 });
        }
        if ch.is_control() {
            return None;
        }
        if let Some(g) = self.rows.get(ch as usize).filter(|g| g.iter().any(|&r| r != 0)) {
            let px: Vec<[i32; 2]> = (0..8).flat_map(|y| (0..8).filter(move |x| g[y] >> x & 1 == 1).map(move |x| [x, y as i32])).collect();
            let width = px.iter().map(|p| p[0]).max().unwrap_or(-1) + 1;
            return Some(Glyph { px, advance: width + 1 });
        }
        Some(fallback(ch))
    }

    /// Every lit pixel of a word (x, row from the top) and the caret after the last glyph.
    fn layout(&self, text: &str) -> (Vec<[i32; 2]>, i32) {
        let mut caret = 0;
        let mut px = vec![];
        for g in text.chars().filter_map(|c| self.glyph(c)) {
            px.extend(g.px.iter().map(|p| [p[0] + caret, p[1]]));
            caret += g.advance;
        }
        (px, caret)
    }
}

/// A character the pixel font lacks, rasterized from the heavy font at 8 px.
fn fallback(ch: char) -> Glyph {
    let font = FontRef::try_from_slice(HEAVY).expect("bundled font");
    let scale = em_scale(&font, ROWS as f32);
    let glyph = font.glyph_id(ch).with_scale_and_position(scale, point(0.0, ASCENT as f32));
    let mut px = vec![];
    if let Some(o) = font.outline_glyph(glyph) {
        let b = o.px_bounds();
        o.draw(|x, y, c| {
            if c > 0.5 {
                px.push([b.min.x.floor() as i32 + x as i32, b.min.y.floor() as i32 + y as i32]);
            }
        });
    }
    let shift = -px.iter().map(|p| p[0]).min().unwrap_or(0).min(0);
    px.iter_mut().for_each(|p| p[0] += shift);
    let width = px.iter().map(|p| p[0]).max().unwrap_or(2) + 1;
    Glyph { px, advance: width + 1 }
}

/// A scale at which one em is `px` pixels tall.
fn em_scale(font: &FontRef, px: f32) -> PxScale {
    PxScale::from(px * font.height_unscaled() / font.units_per_em().unwrap_or(font.height_unscaled()))
}

/// A picture of a word: coverage and a distance field side by side, per pixel.
pub struct Mask {
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// Two bytes per pixel: coverage 0..255, then distance (128 at the edge, more inside, 0 at `spread` outside).
    pub data: Vec<u8>,
    /// Pixels from the top of the picture to the baseline.
    pub baseline: f32,
    /// Height of a capital letter in pixels.
    pub cap: f32,
}

/// What a word is written in.
pub enum Face<'a> {
    /// Minecraft's pixel font, drawn crisp.
    Mine(&'a MineFont),
    /// A bundled TrueType font.
    Font(&'static [u8]),
}

/// A real font's word as plain coverage: width, height, coverage, baseline and cap.
struct Raster {
    w: u32,
    h: u32,
    cov: Vec<u8>,
    baseline: f32,
    cap: f32,
}

/// Rasterizes a word with kerning, `pad` pixels free on every side, shrinking `px` until it fits `MAX_W`.
fn raster(data: &[u8], text: &str, mut px: f32, pad: u32) -> Raster {
    let font = FontRef::try_from_slice(data).expect("bundled font");
    let place = |px: f32| {
        let scaled = font.as_scaled(em_scale(&font, px));
        let (mut caret, mut prev, mut at) = (0.0f32, None, vec![]);
        for id in text.chars().map(|c| font.glyph_id(c)) {
            if let Some(p) = prev {
                caret += scaled.kern(p, id);
            }
            at.push((id, caret));
            caret += scaled.h_advance(id);
            prev = Some(id);
        }
        (at, caret)
    };
    let (mut at, mut total) = place(px);
    if total.ceil() as u32 + 2 * pad > MAX_W {
        px *= (MAX_W - 2 * pad - 1) as f32 / total;
        (at, total) = place(px);
    }
    let scale = em_scale(&font, px);
    let scaled = font.as_scaled(scale);
    let (asc, desc) = (scaled.ascent(), scaled.descent());
    let (w, h) = ((total.ceil() as u32 + 2 * pad).clamp(1, MAX_W), ((asc - desc).ceil() as u32 + 2 * pad).max(1));
    let baseline = pad as f32 + asc;
    let mut cov = vec![0u8; (w * h) as usize];
    for (id, x) in at {
        let g = id.with_scale_and_position(scale, point(pad as f32 + x, baseline));
        if let Some(o) = font.outline_glyph(g) {
            let b = o.px_bounds();
            o.draw(|gx, gy, c| {
                let (x, y) = (b.min.x as i32 + gx as i32, b.min.y as i32 + gy as i32);
                if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                    let i = (y as u32 * w + x as u32) as usize;
                    cov[i] = cov[i].max((c * 255.0).round() as u8);
                }
            });
        }
    }
    let cap = font.outline_glyph(GlyphId(font.glyph_id('H').0).with_scale(scale)).map_or(asc * 0.7, |o| o.px_bounds().height());
    Raster { w, h, cov, baseline, cap }
}

/// Draws a word as a mask with a distance field of the given `spread` in pixels.
pub fn word(face: Face, text: &str, px: f32, spread: f32) -> Mask {
    let pad = spread.max(0.0).ceil() as u32;
    let r = match face {
        Face::Font(data) => raster(data, text, px, pad),
        Face::Mine(font) => {
            let (lit, total) = font.layout(text);
            let s = px.min((MAX_W - 2 * pad - 1) as f32 * ROWS as f32 / total.max(1) as f32) / ROWS as f32;
            let w = ((total as f32 * s).ceil() as u32 + 2 * pad).clamp(1, MAX_W);
            let h = (ROWS as f32 * s).ceil() as u32 + 2 * pad;
            let mut cov = vec![0u8; (w * h) as usize];
            for [x, y] in lit {
                let edge = |v: i32| (v as f32 * s).round() as u32 + pad;
                for py in edge(y)..edge(y + 1).min(h) {
                    for px in edge(x)..edge(x + 1).min(w) {
                        cov[(py * w + px) as usize] = 255;
                    }
                }
            }
            Raster { w, h, cov, baseline: pad as f32 + ASCENT as f32 * s, cap: ASCENT as f32 * s }
        }
    };
    let dist = sdf(&r.cov, r.w, r.h, spread);
    let data = r.cov.iter().zip(dist).flat_map(|(&c, d)| [c, d]).collect();
    Mask { w: r.w, h: r.h, data, baseline: r.baseline, cap: r.cap }
}

/// Distance from every pixel to the nearest pixel of `set` (8SSEDT, linear time).
fn nearest(set: &[bool], w: usize, h: usize) -> Vec<f32> {
    const FAR: i32 = 10_000;
    let mut g: Vec<(i32, i32)> = set.iter().map(|&s| if s { (0, 0) } else { (FAR, FAR) }).collect();
    let pull = |g: &mut Vec<(i32, i32)>, x: usize, y: usize, ox: i32, oy: i32| {
        let (nx, ny) = (x as i32 + ox, y as i32 + oy);
        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
            return;
        }
        let o = g[ny as usize * w + nx as usize];
        let c = (o.0 + ox.abs(), o.1 + oy.abs());
        let me = &mut g[y * w + x];
        if c.0 * c.0 + c.1 * c.1 < me.0 * me.0 + me.1 * me.1 {
            *me = c;
        }
    };
    for y in 0..h {
        for x in 0..w {
            for (ox, oy) in [(-1, 0), (0, -1), (-1, -1), (1, -1)] {
                pull(&mut g, x, y, ox, oy);
            }
        }
        for x in (0..w).rev() {
            pull(&mut g, x, y, 1, 0);
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            for (ox, oy) in [(1, 0), (0, 1), (1, 1), (-1, 1)] {
                pull(&mut g, x, y, ox, oy);
            }
        }
        for x in 0..w {
            pull(&mut g, x, y, -1, 0);
        }
    }
    g.iter().map(|&(a, b)| ((a * a + b * b) as f32).sqrt()).collect()
}

/// A signed distance field of a coverage picture (lit above 127): 128 at the edge, 255 `spread` pixels inside, 0 `spread` outside.
pub fn sdf(coverage: &[u8], w: u32, h: u32, spread: f32) -> Vec<u8> {
    let (w, h) = (w as usize, h as usize);
    let inside: Vec<bool> = coverage.iter().take(w * h).map(|&c| c > 127).collect();
    let outside: Vec<bool> = inside.iter().map(|&b| !b).collect();
    let (to_in, to_out) = (nearest(&inside, w, h), nearest(&outside, w, h));
    inside
        .iter()
        .enumerate()
        .map(|(i, &b)| {
            // Distance from the pixel's edge: half a pixel nearer than its centre.
            let d = if b { to_out[i] - 0.5 } else { 0.5 - to_in[i] };
            (128.0 + d / spread.max(0.5) * 127.0).round().clamp(0.0, 255.0) as u8
        })
        .collect()
}

/// The lit pixels of a word in Minecraft's font as block cells (x right from 0, y up, 0 on the baseline), and its width in cells.
pub fn cells(font: &MineFont, text: &str) -> (Vec<[i32; 2]>, i32) {
    let (lit, caret) = font.layout(text);
    (lit.into_iter().map(|[x, row]| [x, ASCENT - 1 - row]).collect(), (caret - 1).max(0))
}

/// A real font's word as chunky block cells, capitals about `rows` cells tall (a cell where coverage is over half), same coordinates as `cells`.
pub fn raster_cells(font: &'static [u8], text: &str, rows: u32) -> (Vec<[i32; 2]>, i32) {
    const PAD: u32 = 2;
    let cap_per_em = raster(font, "H", 100.0, 0).cap / 100.0;
    let r = raster(font, text, rows as f32 / cap_per_em.max(0.1), PAD);
    let base = r.baseline.round() as i32;
    let lit = (0..r.h as i32).flat_map(|y| (0..r.w as i32).map(move |x| (x, y)));
    let cells = lit.filter(|&(x, y)| r.cov[(y as u32 * r.w + x as u32) as usize] > 127).map(|(x, y)| [x - PAD as i32, base - 1 - y]);
    (cells.collect(), r.w as i32 - 2 * PAD as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 128x128 picture with 'A' (5 wide), 'B' (3 wide) and '.' (1 wide) drawn in.
    fn synthetic() -> MineFont {
        let mut img = vec![0u8; 128 * 128 * 4];
        let mut draw = |code: usize, w: usize| {
            for y in 1..8 {
                for x in 0..w {
                    let (px, py) = ((code % 16) * 8 + x, (code / 16) * 8 + y);
                    img[(py * 128 + px) * 4 + 3] = 255;
                }
            }
        };
        draw(b'A' as usize, 5);
        draw(b'B' as usize, 3);
        draw(b'.' as usize, 1);
        MineFont::new(&img, 128, 128)
    }

    #[test]
    fn glyph_widths_come_from_the_rightmost_lit_column() {
        let f = synthetic();
        assert_eq!(f.glyph('A').unwrap().advance, 6);
        assert_eq!(f.glyph('B').unwrap().advance, 4);
        assert_eq!(f.glyph('.').unwrap().advance, 2);
    }

    #[test]
    fn a_space_moves_on_four_pixels() {
        let f = synthetic();
        assert_eq!(f.glyph(' ').unwrap().advance, 4);
        assert_eq!(cells(&f, "A B").0.iter().map(|c| c[0]).max(), Some(6 + 4 + 2));
    }

    #[test]
    fn two_letters_sit_side_by_side_with_one_empty_column() {
        let (c, w) = cells(&synthetic(), "AB");
        assert_eq!(w, 9);
        assert!(c.iter().all(|c| c[0] != 5));
        assert_eq!(c.iter().filter(|c| c[0] >= 6).map(|c| c[0]).min(), Some(6));
        assert!(c.iter().any(|c| c[1] == 0) && c.iter().all(|c| c[1] <= 6));
    }

    #[test]
    fn typographic_quotes_become_plain_ones() {
        let mut img = vec![0u8; 128 * 128 * 4];
        img[((2 * 8 + 1) * 128 + 7 * 8) * 4 + 3] = 255; // a lit pixel in the apostrophe's cell
        let f = MineFont::new(&img, 128, 128);
        let a = f.glyph('\u{2019}').unwrap();
        let b = f.glyph('\'').unwrap();
        assert_eq!(a.px, b.px);
    }

    #[test]
    fn a_letter_the_pixel_font_lacks_is_still_drawn() {
        let (c, w) = cells(&synthetic(), "\u{00e9}");
        assert!(!c.is_empty() && w > 0);
    }

    #[test]
    fn the_distance_of_a_disk_is_high_inside_low_outside_and_128_at_the_edge() {
        let n = 64u32;
        let cov: Vec<u8> = (0..n * n)
            .map(|i| {
                let (x, y) = ((i % n) as f32 - 31.5, (i / n) as f32 - 31.5);
                if x * x + y * y <= 400.0 { 255 } else { 0 }
            })
            .collect();
        let d = sdf(&cov, n, n, 8.0);
        assert!(d[(32 * n + 32) as usize] > 250);
        assert!(d[(2 * n + 2) as usize] == 0);
        let edge = d[(32 * n + 32 + 20) as usize] as i32;
        assert!((edge - 128).abs() < 24, "edge {edge}");
        assert!(d[(32 * n + 32 + 12) as usize] > 128 && d[(32 * n + 32 + 27) as usize] < 128);
    }

    #[test]
    fn a_serif_word_has_coverage_and_a_baseline_inside_the_picture() {
        let m = word(Face::Font(SERIF), "Ab", 64.0, 8.0);
        assert!(m.data.chunks(2).any(|p| p[0] > 200 && p[1] > 128));
        assert!(m.baseline > 0.0 && m.baseline < m.h as f32);
        assert!(m.cap > 20.0 && m.cap < 64.0);
        assert_eq!(m.data.len(), (m.w * m.h * 2) as usize);
    }

    #[test]
    fn pixel_font_masks_are_crisp() {
        let m = word(Face::Mine(&synthetic()), "AB.", 16.0, 4.0);
        assert!(m.data.chunks(2).all(|p| p[0] == 0 || p[0] == 255));
        assert!(m.data.chunks(2).any(|p| p[0] == 255));
        assert_eq!(m.h, 16 + 2 * 4, "two pixels to a font pixel, and the spread on both sides");
    }

    #[test]
    fn a_big_o_made_of_blocks_has_a_hole() {
        let (c, w) = raster_cells(SERIF, "O", 12);
        let has = |x: i32, y: i32| c.contains(&[x, y]);
        let mid = w / 2;
        assert!(c.len() > 30);
        assert!(!has(mid, 5) && !has(mid, 6));
        assert!((0..mid).any(|x| has(x, 5) || has(x, 6)));
        assert!(c.iter().map(|c| c[1]).max().unwrap() >= 10);
    }

    #[test]
    fn a_two_hundred_letter_word_is_no_wider_than_4096() {
        let long = "W".repeat(200);
        let m = word(Face::Font(HEAVY), &long, 100.0, 6.0);
        assert!(m.w <= 4096 && m.w > 3000);
        let m = word(Face::Mine(&synthetic()), &"A".repeat(400), 64.0, 6.0);
        assert!(m.w <= 4096);
    }

    /// Writes masks of the real game font for a look: JAI_ASCII=<ascii.png> (JAI_OUT=<folder>).
    #[test]
    #[ignore]
    fn masks_of_the_real_font_for_a_look() {
        let png = image::open(std::env::var("JAI_ASCII").unwrap()).unwrap().to_rgba8();
        let font = MineFont::new(png.as_raw(), png.width(), png.height());
        let out = std::env::var("JAI_OUT").unwrap_or("/tmp/claude-1000/s/400162407774/scratchpad/text_check".into());
        std::fs::create_dir_all(&out).unwrap();
        let save = |name: &str, m: &Mask, ch: usize| {
            let g: Vec<u8> = m.data.chunks(2).map(|p| p[ch]).collect();
            image::GrayImage::from_raw(m.w, m.h, g).unwrap().save(format!("{out}/{name}.png")).unwrap();
        };
        let mine = word(Face::Mine(&font), "Block World, \u{201C}it\u{2019}s\u{201D} \u{00e9}\u{20ac}", 48.0, 10.0);
        save("mine_cov", &mine, 0);
        save("mine_sdf", &mine, 1);
        let serif = word(Face::Font(SCRIPT), "Fairy Tale", 96.0, 16.0);
        save("script_cov", &serif, 0);
        save("script_sdf", &serif, 1);
        let (c, w) = cells(&font, "Hello");
        let (rc, rw) = raster_cells(BLOCKY, "Hello", 9);
        for (c, w) in [(c, w), (rc, rw)] {
            for y in (-3..10).rev() {
                println!("{}", (0..w).map(|x| if c.contains(&[x, y]) { '#' } else { '.' }).collect::<String>());
            }
            println!();
        }
    }
}
