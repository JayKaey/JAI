//! The light behind the party lyrics: three of the song's colours following one another round the
//! screen's edges, soft bands that start in two corners and run along both edges from there,
//! reaching inward as far as they are bright, on black; in film grain, as haze, clear, or as no
//! more than a bright line (`Air`). Drawn as one mesh whose lines stand closer near the edges.

use crate::holo;
use crate::party_styles::{Air, Look};
use eframe::egui::{self, epaint::{Mesh, Vertex, WHITE_UV}, pos2, Color32, Painter, Pos2, Rect};
use std::f32::consts::TAU;

/// How an `Air` is drawn.
struct Draws {
    /// The hairline at the edge, how far it reaches (thousandths of the height) and how much of
    /// it stands where no band passes.
    line: f32,
    line_reach: f32,
    line_rest: f32,
    /// The light behind it, and how far the brightest of it reaches.
    body: f32,
    reach: f32,
    /// A faint light far in, as a share of the band's.
    tail: f32,
    /// How narrow a band is against the dark between two (1: as wide as it).
    narrow: f32,
    /// From one band to the next (s).
    period: f32,
    /// How strong the grain is (0: none but a breath, so that no steps show).
    grain: f32,
}

fn draws(air: Air) -> Option<Draws> {
    Some(match air {
        Air::Grain => Draws { line: 0.66, line_reach: 6.0, line_rest: 0.26, body: 0.72, reach: 221.0, tail: 0.06, narrow: 1.15, period: 5.7, grain: 0.3 },
        Air::Haze => Draws { line: 0.0, line_reach: 1.0, line_rest: 0.0, body: 0.48, reach: 220.0, tail: 0.14, narrow: 1.3, period: 2.9, grain: 0.2 },
        Air::Clear => Draws { line: 0.45, line_reach: 2.5, line_rest: 0.08, body: 0.74, reach: 180.0, tail: 0.1, narrow: 1.1, period: 4.9, grain: 0.0 },
        Air::Edge => Draws { line: 1.2, line_reach: 5.0, line_rest: 0.26, body: 0.43, reach: 180.0, tail: 0.1, narrow: 1.6, period: 3.05, grain: 0.0 },
        Air::Plain => return None,
    })
}

/// The edges (top, right, bottom, left): how long a band takes against the top's, how many
/// stand on it, and where it starts.
const EDGES: [(f32, f32, f32); 4] = [(1.0, 0.84, 0.0), (0.93, 1.12, 0.42), (0.81, 1.08, 0.9), (0.73, 0.96, 0.35)];

/// All points in a column share the same position along the top and bottom bands,
/// and the same distance from each side. Do their trigonometry once per column or row.
struct Band {
    phase: f32,
    sway: f32,
    reach: f32,
}

struct Depth {
    deep: f32,
    sway: f32,
    tail: f32,
    line: f32,
}

fn band(d: &Draws, k: usize, along: f32, t: f32) -> Band {
    let (pace, many, start) = EDGES[k];
    Band {
        phase: t / (d.period * pace) - along * many + start,
        sway: 0.04 * (TAU * (along * 1.7 - t * 0.07 + k as f32 * 0.55)).sin(),
        reach: d.reach * (0.82 + 0.18 * (TAU * (along * 0.9 + t * 0.053 + k as f32 * 0.37)).sin()),
    }
}

fn depth(d: &Draws, k: usize, deep: f32, t: f32) -> Depth {
    Depth {
        deep,
        sway: 0.07 * (TAU * (deep / 460.0 + t * 0.11 + k as f32 * 0.3)).sin(),
        tail: (-deep / (d.reach * 1.6)).exp(),
        line: d.line * (-deep / d.line_reach).exp(),
    }
}

fn light(d: &Draws, glow: &[[f32; 3]; 3], ground: [f32; 3], edges: [(&Band, &Depth); 4]) -> [f32; 3] {
    let mut left = [1.0f32; 3];
    for (along, inside) in edges {
        if inside.deep > d.reach * 4.0 {
            continue;
        }
        // (The bands lean and breathe as they go in, so no edge of one is straight.)
        let phase = along.phase + (inside.sway + along.sway);
        let band = phase.round();
        let off = phase - band;
        let wave = (0.5 + 0.5 * (TAU * off).cos()).powf(d.narrow);
        let full = 0.1 + 0.9 * wave;
        let body = d.body * full * (-(inside.deep / (along.reach * (0.2 + 0.8 * full.powf(1.3)))).powf(1.3)).exp();
        let tail = d.tail * full * inside.tail;
        let line = inside.line * (d.line_rest + (1.0 - d.line_rest) * wave);
        // (A band's colour leans to the next one's towards its tail.)
        let (a, b) = (glow[(band as i32).rem_euclid(3) as usize], glow[(band as i32 + 1).rem_euclid(3) as usize]);
        let lean = (off + 0.35).clamp(0.0, 0.85) * 0.6;
        for c in 0..3 {
            let colour = a[c] + (b[c] - a[c]) * lean;
            let soft = colour * (body + tail).min(1.0);
            // (The line is the same light burnt towards white.)
            let hot = (colour * 1.25 + 0.16) * line;
            left[c] *= (1.0 - soft).max(0.0) * (1.0 - hot).max(0.0);
        }
    }
    std::array::from_fn(|c| 1.0 - (1.0 - ground[c]) * left[c])
}

/// Where the mesh's lines stand along a side `len` long: close near both ends.
fn lines(len: f32) -> Vec<f32> {
    const NEAR: [f32; 12] = [0.0, 1.5, 3.5, 6.0, 10.0, 16.0, 26.0, 42.0, 66.0, 100.0, 145.0, 200.0];
    let inner = len - 400.0;
    let n = (inner / 55.0).ceil().max(1.0) as usize;
    NEAR.into_iter().chain((1..n).map(|k| 200.0 + inner * k as f32 / n as f32)).chain(NEAR.into_iter().rev().map(|v| len - v)).collect()
}

/// Fills `r` with it, over what stands there as strongly as `come` (0-1). Of the two clocks `t`
/// moves the light, slowly and evenly (never with the music), `now` is the grain's.
pub(super) fn paint(p: &Painter, r: Rect, look: &Look, (t, now): (f32, f32), come: f32) {
    let Some(d) = draws(look.air) else {
        p.rect_filled(r, 0.0, holo::a(Color32::from_rgb(look.ground[0], look.ground[1], look.ground[2]), come));
        return;
    };
    let unit = r.height().max(1.0) / 1000.0;
    let (w, h) = (r.width() / unit, 1000.0);
    let part = |c: [u8; 3]| c.map(|v| f32::from(v) / 255.0);
    let (glow, ground) = (look.glow.map(part), part(look.ground));
    let xs: Vec<_> = lines(w).into_iter().map(|pos| {
        let x = pos / w;
        (pos, band(&d, 0, 1.0 - x, t), depth(&d, 1, (1.0 - x) * w, t), band(&d, 2, x, t), depth(&d, 3, x * w, t))
    }).collect();
    let ys = lines(h);
    // (Grain takes light away: the light under it is that much brighter.)
    let whole = 1.0 / (1.0 - d.grain * 0.5);
    let mut mesh = Mesh::default();
    mesh.vertices.reserve(xs.len() * ys.len());
    mesh.indices.reserve((xs.len() - 1) * (ys.len() - 1) * 6);
    for y in &ys {
        let v = y / h;
        let (top, right, bottom, left) = (depth(&d, 0, v * h, t), band(&d, 1, v, t), depth(&d, 2, (1.0 - v) * h, t), band(&d, 3, 1.0 - v, t));
        for (x, north, east, south, west) in &xs {
            let edges = [(north, &top), (&right, east), (south, &bottom), (&left, west)];
            let [red, green, blue] = light(&d, &glow, ground, edges).map(|v| (v * whole * 255.0).round().min(255.0) as u8);
            let color = Color32::from_rgb(red, green, blue);
            mesh.vertices.push(Vertex { pos: r.min + egui::vec2(*x, *y) * unit, uv: WHITE_UV, color: if come == 1.0 { color } else { holo::a(color, come) } });
        }
    }
    let row = xs.len() as u32;
    for j in 0..ys.len() as u32 - 1 {
        for i in 0..row - 1 {
            let a = j * row + i;
            mesh.indices.extend([a, a + 1, a + row, a + row, a + 1, a + row + 1]);
        }
    }
    p.add(mesh);
    grain(p, r, d.grain.max(0.03) * come, now);
}

/// Film grain: specks of black of every strength, soft by a pixel, jumping two dozen times a
/// second. They darken what is lit and leave black alone; a breath of it always, or a dark
/// gradient on a screen of 256 steps shows its steps as bands.
fn grain(p: &Painter, r: Rect, strength: f32, now: f32) {
    const SIDE: usize = 256;
    let ctx = p.ctx();
    let id = egui::Id::new("party-grain");
    // (Read first, set outside: the context's lock is not re-entrant.)
    let kept: Option<egui::TextureHandle> = ctx.data_mut(|d| d.get_temp(id));
    let handle = kept.unwrap_or_else(|| {
        let raw: Vec<f32> = (0..SIDE * SIDE).map(|i| super::draw::rnd(i, 91)).collect();
        let at = |x: usize, y: usize| raw[(y % SIDE) * SIDE + x % SIDE];
        let pixels = (0..SIDE * SIDE)
            .map(|i| {
                let (x, y) = (i % SIDE, i / SIDE);
                let soft = at(x, y) * 0.5 + (at(x + 1, y) + at(x, y + 1)) * 0.25;
                Color32::from_black_alpha(((soft - 0.5) * 1.5 + 0.5).clamp(0.0, 1.0).mul_add(255.0, 0.5) as u8)
            })
            .collect();
        let handle = ctx.load_texture("party-grain", egui::ColorImage { size: [SIDE, SIDE], pixels }, egui::TextureOptions::LINEAR_REPEAT);
        ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
        handle
    });
    let jump = (now * 24.0).floor() as i64 as usize;
    // (A speck is a pixel and a half of a screen 1440 high, whatever the screen.)
    let speck = (r.height() * ctx.pixels_per_point() / 1440.0 * 1.5).max(1.0) / ctx.pixels_per_point();
    let mut mesh = Mesh::with_texture(handle.id());
    let from: Pos2 = pos2(super::draw::rnd(jump, 93), super::draw::rnd(jump, 94));
    mesh.add_rect_with_uv(r, Rect::from_min_size(from, r.size() / (SIDE as f32 * speck)), holo::a(Color32::WHITE, strength));
    p.add(mesh);
}
