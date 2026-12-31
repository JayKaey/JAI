//! What the party lyrics are drawn with: words at any size, angle and bend (`gui_party_type` has
//! their letters as shapes), soft-edged shapes, and how things move. The styles
//! (`gui_party_styles`) place them; nothing here knows a song. Everything ends in one mesh.

use super::type_::{Shape, Text};
use eframe::egui::{emath::Rot2, epaint::{Mesh, Vertex, WHITE_UV}, vec2, Color32, Painter, Pos2, Rect, Vec2};
use std::f32::consts::TAU;

/// A letter of a word: the `i`th of `n`.
#[derive(Clone, Copy)]
pub(super) struct Letter {
    pub i: usize,
    pub n: usize,
}

/// How a letter stands otherwise than its word: how far it has grown, how wide it is seen (as it
/// turns), how it is moved (ems), turned and leant, and how strongly it shows.
#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub grown: f32,
    pub wide: f32,
    pub by: Vec2,
    pub turn: f32,
    pub lean: f32,
    pub alpha: f32,
}

impl Pose {
    /// Carry a letter and its outline through the same movement.
    pub fn place(self, middle: Vec2, pivot: Vec2) -> impl Fn(Vec2) -> Vec2 {
        let turn = Rot2::from_angle(self.turn);
        move |point| {
            let v = (point - pivot) * self.grown;
            middle + self.by + turn * vec2((v.x - v.y * self.lean) * self.wide, v.y)
        }
    }
}

/// As its word stands.
pub(super) const STILL: Pose = Pose { grown: 1.0, wide: 1.0, by: Vec2::ZERO, turn: 0.0, lean: 0.0, alpha: 1.0 };

/// What a style has drawn so far.
pub(super) struct Canvas {
    mesh: Mesh,
    /// What was drawn before the part of the screen that may be drawn on changed (`clip`).
    done: Vec<(Rect, Mesh)>,
    within: Rect,
    /// A pixel of the monitor, in points: how wide an edge is.
    pixel: f32,
    /// What may be seen of it, with as much round it as the picture sways: no letter beyond is drawn.
    pub seen: Rect,
    /// While it is set, letters take their colour from where they stand, or from where in their
    /// word a point lies (ems).
    pub tint: Option<Box<dyn Fn(Pos2) -> Color32>>,
    pub shade: Option<Box<dyn Fn(Vec2) -> Color32>>,
    /// Letters are drawn without soft edges (many copies of them make a blur).
    raw: bool,
    /// How wide the edges of shapes are (points) while something out of focus is drawn.
    pub soft: f32,
    /// While it is set, letters are drawn as a screen of lamps shows them: how far apart the lamps
    /// are (points), and the colours laid over their rows and their columns.
    pub lamps: Option<(f32, Color32, Color32)>,
    /// What lies under everything it draws (the world of blocks, drawn by the card).
    pub under: Vec<eframe::egui::Shape>,
}

/// Whether a word is drawn once, or as one copy of a few or of many that make a blur.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Blur {
    None,
    Few,
    Many,
}

impl Canvas {
    /// A pixel of the monitor, in points.
    pub fn pixel(&self) -> f32 {
        self.pixel
    }

    pub fn new(p: &Painter) -> Self {
        Self { mesh: Mesh::default(), done: Vec::new(), within: Rect::EVERYTHING, seen: p.clip_rect().expand(0.12 * p.clip_rect().height()), tint: None, shade: None, raw: false, pixel: 1.0 / p.ctx().pixels_per_point(), soft: 0.0, lamps: None, under: Vec::new() }
    }

    /// A word whose type shows `size` points large: `onto` carries each point of it (ems from the
    /// middle of its capitals) onto the screen (a curve, a lens, 3D; None: behind the eye),
    /// `each` says how every letter stands in it, told where its middle is (None: not there yet).
    /// One copy of several that make a blur is drawn coarser (`blur`).
    pub fn word(&mut self, text: &Text, size: f32, colour: Color32, blur: Blur, each: &dyn Fn(Letter, Vec2) -> Option<Pose>, onto: &dyn Fn(Vec2) -> Option<Pos2>) {
        let stray = self.stray(if blur == Blur::None { 0.3 } else { 1.0 }, size);
        let n = text.letters.len();
        self.raw = blur == Blur::Many || self.soft > 3.0 * self.pixel;
        for (i, (shape, at)) in text.letters.iter().enumerate() {
            let mid = *at + shape.mid;
            if let Some(p) = each(Letter { i, n }, mid) {
                let place = p.place(mid, shape.mid);
                self.letter(shape, stray, colour.gamma_multiply(p.alpha), *at, &|v| onto(place(v)));
            }
        }
        self.raw = false;
    }

    /// A page of type in one size and ink. Set each distinct letter with its usual smooth
    /// outline once, then translate that geometry for all its other impressions on the page.
    pub fn print(&mut self, words: &[(&Text, Pos2)], size: f32, turn: Rot2, shear: f32, colour: Color32) {
        let stray = self.stray(0.3, size);
        let visible = self.seen.expand(size);
        let mut stamps = std::collections::HashMap::new();
        let place = |v: Vec2| turn * vec2(v.x - shear * v.y, v.y) * size;
        for &(word, origin) in words {
            for (shape, at) in &word.letters {
                let here = origin + place(*at);
                if !visible.contains(here) {
                    continue;
                }
                let (v, i) = self.mark();
                let key = std::rc::Rc::as_ptr(shape);
                if let Some(&(base, start, end, first, last)) = stamps.get(&key) {
                    let delta = here - base;
                    self.mesh.vertices.extend_from_within(start..end);
                    self.mesh.vertices[v..].iter_mut().for_each(|p| p.pos += delta);
                    self.mesh.indices.extend_from_within(first..last);
                    self.mesh.indices[i..].iter_mut().for_each(|j| *j += (v - start) as u32);
                } else {
                    self.letter(shape, stray, colour, *at, &|p| Some(here + place(p)));
                    if self.mesh.vertices.len() > v {
                        stamps.insert(key, (here, v, self.mesh.vertices.len(), i, self.mesh.indices.len()));
                    }
                }
            }
        }
    }

    /// A word letter by letter: `place` says where the middle of each stands, how large it is, how
    /// it is turned, leant and how wide seen (`Pose`) and its colour, told which letter it is and
    /// where its middle is in the word (in ems from the word's own middle).
    pub fn spell(&mut self, text: &Text, place: &dyn Fn(Letter, Vec2) -> Option<(Pos2, f32, Pose, Color32)>) {
        let n = text.letters.len();
        for (i, (shape, at)) in text.letters.iter().enumerate() {
            if let Some((to, size, p, colour)) = place(Letter { i, n }, *at + shape.mid).filter(|p| p.3.a() > 0) {
                let turn = Rot2::from_angle(p.turn);
                self.letter(shape, self.stray(0.3, size), colour, *at, &|v| { let v = (v - shape.mid) * size; Some(to + turn * vec2((v.x - v.y * p.lean) * p.wide, v.y)) });
            }
        }
    }

    /// How far a letter `size` points large may stray from its true outline (ems): `pixels`, and
    /// more where it is drawn out of focus.
    fn stray(&self, pixels: f32, size: f32) -> f32 {
        (pixels * self.pixel).max(self.soft * 0.25) / size.max(1.0)
    }

    /// (`at`: where its origin stands in its word.)
    fn letter(&mut self, shape: &Shape, stray: f32, colour: Color32, at: Vec2, onto: &dyn Fn(Vec2) -> Option<Pos2>) {
        let cut = shape.cut(stray);
        let first = self.mesh.vertices.len();
        let mut bounds = Rect::NOTHING;
        for v in &cut.points {
            // (A letter partly behind the eye is not drawn.)
            let Some(pos) = onto(*v) else { return self.mesh.vertices.truncate(first) };
            bounds.extend_with(pos);
            let own = self.shade.as_ref().map(|shade| shade(at + *v)).or_else(|| self.tint.as_ref().map(|tint| tint(pos)));
            let color = own.map_or(colour, |own| own.gamma_multiply(colour.a() as f32 / 255.0));
            self.mesh.vertices.push(Vertex { pos, uv: WHITE_UV, color });
        }
        if !bounds.intersects(self.seen) {
            return self.mesh.vertices.truncate(first);
        }
        self.mesh.indices.extend(cut.fill.iter().map(|i| first as u32 + i));
        if self.raw {
            return;
        }
        if self.lamps.is_some() {
            let points: Vec<Pos2> = self.mesh.vertices[first..first + cut.ends.last().copied().unwrap_or(0)].iter().map(|v| v.pos).collect();
            let mut start = 0;
            let lines: Vec<&[Pos2]> = cut.ends.iter().map(|end| &points[std::mem::replace(&mut start, *end)..*end]).collect();
            self.edges(first, &cut.ends);
            return self.grid(&lines);
        }
        self.edges(first, &cut.ends);
    }

    /// Where the next thing drawn begins (for `soften`).
    pub fn mark(&self) -> (usize, usize) {
        (self.mesh.vertices.len(), self.mesh.indices.len())
    }

    /// Blurs what was drawn since `mark` over `radius` points: many faint copies of it.
    pub fn soften(&mut self, (v, i): (usize, usize), radius: f32) {
        if radius > 7.0 * self.pixel {
            return self.mist((v, i), radius);
        }
        let strong = self.mesh.vertices[v..].iter().map(|v| v.color.a()).max().unwrap_or(0) as f32 / 255.0 * 0.97;
        // (As many as leave each one strong enough to be drawn evenly.)
        let n = (6.0 + radius / self.pixel * 1.3).min(30.0).min((1.0 - strong).ln() / (1.0f32 - 7.0 / 255.0).ln()).floor();
        if radius < 0.6 * self.pixel || n < 2.0 {
            return;
        }
        let share = (1.0 - (1.0 - strong).powf(1.0 / n)) / strong;
        let offsets = (0..n as usize).map(|k| Vec2::angled(k as f32 * 2.399_963) * radius * ((k as f32 + 0.5) / n).powf(0.7));
        self.copies((v, i), offsets, share);
    }

    /// A wide blur: what was drawn since is measured on a coarse net, smoothed there, and the net
    /// drawn in its place. (Copies so far apart would be seen one by one.)
    fn mist(&mut self, (v, i): (usize, usize), radius: f32) {
        const ROWS: f32 = 4.0;
        let (points, lines) = (self.mesh.vertices.split_off(v), self.mesh.indices.split_off(i));
        let bounds = points.iter().fold(Rect::NOTHING, |r, p| r.union(Rect::from_pos(p.pos))).expand(radius * 1.4).intersect(self.seen);
        if !bounds.is_positive() {
            return;
        }
        let step = (radius / 3.0).max(bounds.width().max(bounds.height()) / 360.0);
        let (nx, ny) = ((bounds.width() / step).ceil() as usize + 1, (bounds.height() / step).ceil() as usize + 1);
        let mut net = vec![[0.0f32; 4]; nx * ny];
        for t in lines.chunks_exact(3) {
            let t = [t[0], t[1], t[2]].map(|k| &points[k as usize - v]);
            let at = t.map(|p| (p.pos - bounds.min) / step);
            let colour: [f32; 4] = std::array::from_fn(|c| (f32::from(t[0].color[c]) + f32::from(t[1].color[c]) + f32::from(t[2].color[c])) / 3.0);
            let ((left, right), (top, low)) = ((at[0].x.min(at[1].x).min(at[2].x), at[0].x.max(at[1].x).max(at[2].x)), (at[0].y.min(at[1].y).min(at[2].y), at[0].y.max(at[1].y).max(at[2].y)));
            // (One smaller than a cell is shared out to the four about its middle.)
            if right - left < 1.0 && low - top < 1.0 {
                let area = ((at[1].x - at[0].x) * (at[2].y - at[0].y) - (at[1].y - at[0].y) * (at[2].x - at[0].x)).abs() / 2.0;
                let (x, y) = ((at[0].x + at[1].x + at[2].x) / 3.0, (at[0].y + at[1].y + at[2].y) / 3.0);
                if area > 0.0 && x >= 0.0 && y >= 0.0 && x < (nx - 1) as f32 && y < (ny - 1) as f32 {
                    let (i, j) = (x as usize, y as usize);
                    let (a, b) = (x - i as f32, y - j as f32);
                    for (k, part) in [(0, (1.0 - a) * (1.0 - b)), (1, a * (1.0 - b)), (nx, (1.0 - a) * b), (nx + 1, a * b)] {
                        let cell = &mut net[j * nx + i + k];
                        (0..4).for_each(|c| cell[c] += colour[c] * area * part);
                    }
                }
                continue;
            }
            let colour = colour.map(|c| c / ROWS);
            for row in ((top + 0.5) * ROWS - 0.5).ceil() as usize..(((low + 0.5) * ROWS + 0.5).floor().max(0.0) as usize).min(ny * ROWS as usize) {
                let y = (row as f32 + 0.5) / ROWS - 0.5;
                let (mut from, mut to) = (f32::MAX, f32::MIN);
                for (a, b) in [(at[0], at[1]), (at[1], at[2]), (at[2], at[0])] {
                    if (a.y <= y) != (b.y <= y) {
                        let x = a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x);
                        (from, to) = (from.min(x), to.max(x));
                    }
                }
                if from < to {
                    for x in (from + 0.5) as usize..=((to + 0.5) as usize).min(nx - 1) {
                        let part = (to.min(x as f32 + 0.5) - from.max(x as f32 - 0.5)).max(0.0);
                        let cell = &mut net[(row as f32 / ROWS) as usize * nx + x];
                        (0..4).for_each(|c| cell[c] += colour[c] * part);
                    }
                }
            }
        }
        for (along, lanes, next, lane) in [(nx, ny, 1, nx), (ny, nx, nx, 1)] {
            let mut line = vec![[0.0f32; 4]; along + 6];
            for start in (0..lanes).map(|l| l * lane) {
                (0..along).for_each(|k| line[k + 3] = net[start + k * next]);
                if line.iter().all(|c| c[3] == 0.0) {
                    continue;
                }
                for (k, l) in line.windows(7).enumerate() {
                    net[start + k * next] = std::array::from_fn(|c| ((l[0][c] + l[6][c]) + 3.0 * (l[1][c] + l[5][c]) + 6.0 * (l[2][c] + l[4][c]) + 7.0 * l[3][c]) * (1.0 / 27.0));
                }
            }
        }
        // (A net as `net` draws it, without what is empty.)
        let first = self.mesh.vertices.len() as u32;
        self.mesh.vertices.reserve(net.len());
        for (y, row) in net.chunks_exact(nx).enumerate() {
            self.mesh.vertices.extend(row.iter().enumerate().map(|(x, c)| {
                let [r, g, b, a] = c.map(|c| (c + 0.5).min(255.0) as u8);
                Vertex { pos: bounds.min + vec2(x as f32, y as f32) * step, uv: WHITE_UV, color: Color32::from_rgba_premultiplied(r, g, b, a) }
            }));
        }
        for k in (1..ny).flat_map(|y| (1..nx).map(move |x| y * nx + x)).filter(|k| [k - nx - 1, k - nx, k - 1, *k].iter().any(|k| net[*k][3] >= 0.5)) {
            let (i, w) = (first + k as u32, nx as u32);
            self.mesh.indices.extend([i - w - 1, i - w, i - 1, i - 1, i - w, i]);
        }
    }

    /// A net of `nx` by `ny` points, each where and in which colour `at` says (0-1 across and
    /// down): a gradient, a sheet of paper, a bent panel.
    pub fn net(&mut self, nx: usize, ny: usize, at: &dyn Fn(f32, f32) -> (Pos2, Color32)) {
        let first = self.mesh.vertices.len() as u32;
        for (x, y) in (0..ny).flat_map(|y| (0..nx).map(move |x| (x, y))) {
            let (pos, color) = at(x as f32 / (nx - 1) as f32, y as f32 / (ny - 1) as f32);
            self.mesh.vertices.push(Vertex { pos, uv: WHITE_UV, color });
            if x > 0 && y > 0 {
                let (i, w) = (first + (y * nx + x) as u32, nx as u32);
                self.mesh.indices.extend([i - w - 1, i - w, i - 1, i - 1, i - w, i]);
            }
        }
    }

    /// The same as the skin of a body (`nx` round it, `ny` from its foot up): what looks away from us is left out.
    pub fn skin(&mut self, nx: usize, ny: usize, at: &dyn Fn(f32, f32) -> (Pos2, Color32)) {
        let mut kept = self.mesh.indices.len();
        let first = kept;
        self.net(nx, ny, at);
        for i in (first..self.mesh.indices.len()).step_by(3) {
            let three = [0, 1, 2].map(|k| self.mesh.indices[i + k]);
            let [a, b, c] = three.map(|k| self.mesh.vertices[k as usize].pos);
            if (b - a).x * (c - a).y < (b - a).y * (c - a).x {
                self.mesh.indices[kept..kept + 3].copy_from_slice(&three);
                kept += 3;
            }
        }
        self.mesh.indices.truncate(kept);
    }

    /// A shape whose edge is as soft as the way from its outline `ring(0.0)` to `ring(1.0)`.
    pub fn haze(&mut self, colour: Color32, ring: &dyn Fn(f32) -> Vec<Pos2>) {
        let rings: Vec<Vec<Pos2>> = (0..=6).map(|k| ring(k as f32 / 6.0)).collect();
        let n = rings[0].len();
        let middle = (rings[0].iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2()) / n as f32).to_pos2();
        self.net(n + 1, 8, &|x, y| {
            let (i, k) = ((x * n as f32).round() as usize % n, (y * 7.0).round() as usize);
            if k == 0 { (middle, colour) } else { (rings[k - 1][i], colour.gamma_multiply(1.0 - smooth((k - 1) as f32 / 6.0))) }
        });
    }

    /// What lies within the closed `lines` seen on a screen of lamps: dark rows and tinted
    /// columns on the grid of `self.lamps`.
    fn grid(&mut self, lines: &[&[Pos2]]) {
        let Some((pitch, row, column)) = self.lamps else { return };
        let mut bars = Vec::new();
        for (down, colour, wide) in [(false, column, 0.45), (true, row, 0.26)] {
            let (along, across) = (|p: Pos2| if down { p.x } else { p.y }, |p: Pos2| if down { p.y } else { p.x });
            let (low, high) = lines.iter().flat_map(|l| l.iter()).fold((f32::MAX, f32::MIN), |(low, high), p| (low.min(across(*p)), high.max(across(*p))));
            for k in (low / pitch).ceil() as i32..=(high / pitch).floor() as i32 {
                let c = k as f32 * pitch;
                let mut cuts: Vec<f32> = lines.iter().flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()]))).filter(|(a, b)| (across(*a) < c) != (across(*b) < c)).map(|(a, b)| along(a) + (c - across(a)) / (across(b) - across(a)) * (along(b) - along(a))).collect();
                cuts.sort_by(f32::total_cmp);
                bars.extend(cuts.chunks_exact(2).map(|s| {
                    let (a, b) = (vec2(s[0], c - wide * pitch / 2.0), vec2(s[1], c + wide * pitch / 2.0));
                    (if down { (a, b) } else { (vec2(a.y, a.x), vec2(b.y, b.x)) }, colour)
                }));
            }
        }
        for ((a, b), color) in bars {
            let first = self.mesh.vertices.len() as u32;
            self.mesh.vertices.extend([a, vec2(b.x, a.y), b, vec2(a.x, b.y)].map(|v| Vertex { pos: v.to_pos2(), uv: WHITE_UV, color }));
            self.mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        }
    }


    /// A shape filled from its middle (any that sees all of its edge from there).
    pub fn fill(&mut self, points: &[Pos2], colour: Color32) {
        let (first, n) = (self.mesh.vertices.len(), points.len());
        if n < 3 || colour.a() == 0 {
            return;
        }
        let middle = (points.iter().fold(Vec2::ZERO, |sum, p| sum + p.to_vec2()) / n as f32).to_pos2();
        self.mesh.vertices.extend(points.iter().chain([&middle]).map(|pos| Vertex { pos: *pos, uv: WHITE_UV, color: colour }));
        self.mesh.indices.extend((0..n).flat_map(|i| [n, i, (i + 1) % n]).map(|i| (first + i) as u32));
        let pixel = self.pixel;
        self.pixel = pixel.max(self.soft);
        self.edges(first, &[n]);
        self.pixel = pixel;
    }

    /// A line `width` points wide along `points`, back to its start if `closed`.
    pub fn stroke(&mut self, points: &[Pos2], closed: bool, width: f32, colour: Color32) {
        let n = points.len();
        if n < 2 || colour.a() == 0 {
            return;
        }
        // (Thinner than a pixel, it is a pixel wide and that much fainter.)
        let (core, soft) = (width.max(self.pixel) / 2.0, self.pixel / 2.0);
        let colour = colour.gamma_multiply((width / self.pixel).min(1.0));
        let first = self.mesh.vertices.len() as u32;
        for i in 0..n {
            let before = if i > 0 { points[i] - points[i - 1] } else if closed { points[0] - points[n - 1] } else { points[1] - points[0] }.normalized();
            let after = if i + 1 < n { points[i + 1] - points[i] } else if closed { points[0] - points[i] } else { points[i] - points[i - 1] }.normalized();
            let (a, b) = (vec2(before.y, -before.x), vec2(after.y, -after.x));
            let side = (a + b) / (1.0 + a.dot(b)).max(0.4);
            for (far, colour) in [(core + soft, Color32::TRANSPARENT), (core - soft, colour), (soft - core, colour), (-core - soft, Color32::TRANSPARENT)] {
                self.mesh.vertices.push(Vertex { pos: points[i] + side * far, uv: WHITE_UV, color: colour });
            }
        }
        for i in 0..if closed { n } else { n - 1 } as u32 {
            let (a, b) = (first + i * 4, first + (i + 1) % n as u32 * 4);
            for k in 0..3 {
                self.mesh.indices.extend([a + k, a + k + 1, b + k, b + k, a + k + 1, b + k + 1]);
            }
        }
    }

    /// The outlines of a word's letters, `width` points wide, as far as they are traced (`part`,
    /// 0-1); as `word` otherwise.
    pub fn outline(&mut self, text: &Text, size: f32, colour: Color32, width: f32, part: f32, onto: &dyn Fn(Vec2) -> Option<Pos2>) {
        self.traced(text, size, colour, width, part, &|_, _| Some(STILL), onto);
    }

    pub fn traced(&mut self, text: &Text, size: f32, colour: Color32, width: f32, part: f32, each: &dyn Fn(Letter, Vec2) -> Option<Pose>, onto: &dyn Fn(Vec2) -> Option<Pos2>) {
        for (i, (shape, at)) in text.letters.iter().enumerate() {
            let mid = *at + shape.mid;
            let Some(pose) = each(Letter { i, n: text.letters.len() }, mid) else { continue };
            let place = pose.place(mid, shape.mid);
            let colour = colour.gamma_multiply(pose.alpha);
            let cut = shape.cut(0.25 * self.pixel / size.max(1.0));
            let mut start = 0;
            for end in &cut.ends {
                let line: Option<Vec<Pos2>> = cut.points[start..*end].iter().map(|v| onto(place(*v))).collect();
                let line = line.unwrap_or_default();
                let upto = (line.len() as f32 * part).round() as usize;
                self.stroke(&line[..upto.min(line.len())], part >= 1.0, width, colour);
                start = *end;
            }
        }
    }

    /// The outlines of a word's letters so broad and round that they make a rim about it.
    pub fn rim(&mut self, text: &Text, colour: Color32, width: f32, onto: &dyn Fn(Vec2) -> Pos2) {
        for (shape, at) in &text.letters {
            let cut = shape.cut(1.0);
            let mut start = 0;
            for end in &cut.ends {
                let line: Vec<Pos2> = cut.points[start..*end].iter().map(|v| onto(*at + *v)).collect();
                (0..line.len()).for_each(|i| self.fill(&rod(line[i], line[(i + 1) % line.len()], width), colour));
                start = *end;
            }
        }
    }

    /// Smooths the edges of what was just drawn, whose closed lines are the points from `first`
    /// on, each up to one of `ends`: drawn in by half a pixel, and fading over one.
    fn edges(&mut self, first: usize, ends: &[usize]) {
        let lines = || ends.iter().scan(0, |start, end| Some(std::mem::replace(start, *end)..*end));
        let at = |i: usize| self.mesh.vertices[first + i].pos;
        let next = |i: usize, line: &std::ops::Range<usize>| if i + 1 < line.end { i + 1 } else { line.start };
        // (Seen from behind, as it may be, out is the other side.)
        let held: f32 = lines().map(|line| line.clone().map(|i| { let (o, a, b) = (at(line.start), at(i), at(next(i, &line))); (a - o).x * (b - o).y - (a - o).y * (b - o).x }).sum::<f32>()).sum();
        let half = self.pixel / 2.0 * held.signum();
        let side = |a: Pos2, b: Pos2| { let d = (b - a).normalized(); vec2(d.y, -d.x) };
        let count = ends.last().copied().unwrap_or(0);
        let outer = self.mesh.vertices.len() as u32;
        self.mesh.vertices.reserve(count);
        self.mesh.indices.reserve(6 * count);
        for line in lines() {
            // Save the closing normal so the outline can be inset in place as we go.
            let closing = side(self.mesh.vertices[first + line.end - 1].pos, self.mesh.vertices[first + line.start].pos);
            let mut before = closing;
            for i in line.clone() {
                let j = next(i, &line);
                let pos = self.mesh.vertices[first + i].pos;
                let after = if j == line.start { closing } else { side(pos, self.mesh.vertices[first + j].pos) };
                // (As far as keeps the edge's width round a corner.)
                let off = (before + after) / (1.0 + before.dot(after)).max(0.4) * half;
                self.mesh.vertices[first + i].pos -= off;
                self.mesh.vertices.push(Vertex { pos: pos + off, uv: WHITE_UV, color: Color32::TRANSPARENT });
                let (a, b, out) = ((first + i) as u32, (first + j) as u32, |k: usize| outer + k as u32);
                self.mesh.indices.extend([a, b, out(i), out(i), b, out(j)]);
                before = after;
            }
        }
    }

    /// What was drawn since `mark` shows as strongly as `share` says for each place (0-1).
    pub fn dim(&mut self, mark: (usize, usize), share: &dyn Fn(Pos2) -> f32) {
        for v in &mut self.mesh.vertices[mark.0..] {
            v.color = v.color.gamma_multiply(share(v.pos).clamp(0.0, 1.0));
        }
    }

    /// What was drawn since `mark` goes along with something: `to` says where a point of it is now, and how strongly it
    /// shows there.
    pub fn carry(&mut self, mark: (usize, usize), to: &dyn Fn(Pos2) -> (Pos2, f32)) {
        for v in &mut self.mesh.vertices[mark.0..] {
            let (at, strong) = to(v.pos);
            (v.pos, v.color) = (at, v.color.gamma_multiply(strong));
        }
    }

    /// Draws what was drawn since `mark` at each of the places it was (`way`: how far from there,
    /// the last one first), so faintly that all of them together are as strong as it was.
    pub fn smear(&mut self, (v, i): (usize, usize), way: &[Vec2]) {
        // (No more than the card draws in time.)
        let way = way.iter().copied().step_by(((self.mesh.vertices.len() - v) * way.len() / 240_000) + 1);
        let share = 1.0 - 0.04f32.powf(1.0 / way.len() as f32);
        self.copies((v, i), way, share);
    }

    /// Motion and defocus both reuse the same faded vertices at every offset.
    fn copies(&mut self, (v, i): (usize, usize), way: impl ExactSizeIterator<Item = Vec2>, share: f32) {
        let (mut points, corners) = (self.mesh.vertices.split_off(v), self.mesh.indices.split_off(i));
        for p in &mut points {
            p.color = p.color.gamma_multiply(share);
        }
        self.mesh.vertices.reserve(points.len() * way.len());
        self.mesh.indices.reserve(corners.len() * way.len());
        for by in way {
            let first = (self.mesh.vertices.len() - v) as u32;
            self.mesh.vertices.extend(points.iter().map(|p| Vertex { pos: p.pos + by, uv: WHITE_UV, color: p.color }));
            self.mesh.indices.extend(corners.iter().map(|i| first + i));
        }
    }

    /// Cuts what was drawn since `mark` along straight `lines` (a point of each and the way it
    /// runs) and moves the pieces: `to` is told on which side of every line one lies (a bit each).
    pub fn cut(&mut self, (v, i): (usize, usize), lines: &[(Pos2, Vec2)], to: &dyn Fn(u32, Pos2) -> Pos2) {
        let (points, corners) = (self.mesh.vertices.split_off(v), self.mesh.indices.split_off(i));
        let mut pieces: Vec<(u32, Vec<Vertex>)> = Vec::new();
        for t in corners.chunks_exact(3) {
            pieces.clear();
            pieces.push((0, t.iter().map(|k| points[*k as usize - v]).collect()));
            for (bit, (from, way)) in lines.iter().enumerate() {
                let side = |p: &Vertex| way.x * (p.pos.y - from.y) - way.y * (p.pos.x - from.x);
                for (code, piece) in std::mem::take(&mut pieces) {
                    let far: Vec<f32> = piece.iter().map(side).collect();
                    if far.iter().all(|d| *d >= 0.0) || far.iter().all(|d| *d <= 0.0) {
                        pieces.push((code | u32::from(far.iter().sum::<f32>() < 0.0) << bit, piece));
                        continue;
                    }
                    for below in [false, true] {
                        let mut part = Vec::with_capacity(piece.len() + 1);
                        for k in 0..piece.len() {
                            let (a, b, da, db) = (piece[k], piece[(k + 1) % piece.len()], far[k], far[(k + 1) % piece.len()]);
                            if (da < 0.0) == below {
                                part.push(a);
                            }
                            if (da < 0.0) != (db < 0.0) {
                                part.push(between(&a, &b, da / (da - db)));
                            }
                        }
                        pieces.push((code | u32::from(below) << bit, part));
                    }
                }
            }
            for (code, piece) in pieces.iter().filter(|(_, piece)| piece.len() > 2) {
                let first = self.mesh.vertices.len() as u32;
                self.mesh.vertices.extend(piece.iter().map(|p| Vertex { pos: to(*code, p.pos), ..*p }));
                self.mesh.indices.extend((1..piece.len() as u32 - 1).flat_map(|k| [first, first + k, first + k + 1]));
            }
        }
    }

    /// Of what was drawn since `mark` only what lies where `inside` is above 0 stays.
    pub fn keep(&mut self, (v, i): (usize, usize), inside: &dyn Fn(Pos2) -> f32) {
        let far: Vec<f32> = self.mesh.vertices[v..].iter().map(|p| inside(p.pos)).collect();
        for t in self.mesh.indices.split_off(i).chunks_exact(3) {
            let of = |k: usize| far[t[k % 3] as usize - v];
            if (0..3).all(|k| of(k) > 0.0) {
                self.mesh.indices.extend(t);
            } else if (0..3).any(|k| of(k) > 0.0) {
                let first = self.mesh.vertices.len() as u32;
                for k in 0..3 {
                    let (a, b) = (self.mesh.vertices[t[k] as usize], self.mesh.vertices[t[(k + 1) % 3] as usize]);
                    if of(k) > 0.0 {
                        self.mesh.vertices.push(a);
                    }
                    if (of(k) > 0.0) != (of(k + 1) > 0.0) {
                        self.mesh.vertices.push(between(&a, &b, of(k) / (of(k) - of(k + 1))));
                    }
                }
                self.mesh.indices.extend((first + 1..self.mesh.vertices.len() as u32 - 1).flat_map(|k| [first, k, k + 1]));
            }
        }
    }

    /// What was drawn since `mark` falls to grains, one to every `each` square points of it: `to`
    /// says of the `k`th, and of the place it lay at, where it is now, how large and in which
    /// colour. The same grains every time, at whatever size it is drawn.
    pub fn dust(&mut self, (v, i): (usize, usize), each: f32, to: &dyn Fn(usize, Pos2) -> Option<(Pos2, f32, Color32)>) {
        const MOST: f32 = 9000.0;
        let (points, corners) = (self.mesh.vertices.split_off(v), self.mesh.indices.split_off(i));
        let solid: Vec<([Pos2; 3], f32)> = corners.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|k| points[k as usize - v])).filter(|t| t.iter().all(|p| p.color.a() > 0)).map(|t| t.map(|p| p.pos)).map(|t| (t, ((t[1] - t[0]).x * (t[2] - t[0]).y - (t[1] - t[0]).y * (t[2] - t[0]).x).abs() / 2.0)).collect();
        let all: f32 = solid.iter().map(|t| t.1).sum();
        let step = each.max(all / MOST).max(1e-3);
        let (mut done, mut k) = (0.0, 0);
        for ([a, b, c], area) in solid {
            done += area;
            while (k as f32 + 0.5) * step < done {
                let (x, y) = (rnd(k, 81), rnd(k, 82));
                let (x, y) = if x + y > 1.0 { (1.0 - x, 1.0 - y) } else { (x, y) };
                if let Some((at, size, color)) = to(k, a + (b - a) * x + (c - a) * y) {
                    let first = self.mesh.vertices.len() as u32;
                    self.mesh.vertices.extend([vec2(0.0, -size), vec2(size, 0.0), vec2(0.0, size), vec2(-size, 0.0)].map(|by| Vertex { pos: at + by, uv: WHITE_UV, color }));
                    self.mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
                }
                k += 1;
            }
        }
    }

    /// Moves all that is drawn, as an eye that sways sees it.
    pub fn sway(&mut self, to: &dyn Fn(Pos2) -> Pos2) {
        for (part, mesh) in self.done.iter_mut().map(|(part, mesh)| (part, mesh)).chain([(&mut self.within, &mut self.mesh)]) {
            if *part != Rect::EVERYTHING {
                *part = Rect::from_two_pos(to(part.min), to(part.max));
            }
            mesh.vertices.iter_mut().for_each(|v| v.pos = to(v.pos));
        }
    }

    /// From here on only what lies within `part` shows.
    pub fn clip(&mut self, part: Rect) {
        let texture = self.mesh.texture_id;
        self.done.push((std::mem::replace(&mut self.within, part), std::mem::take(&mut self.mesh)));
        self.mesh.texture_id = texture;
    }

    /// All of it as one mesh, to be kept and laid down again.
    pub fn whole(mut self) -> Mesh {
        self.clip(Rect::EVERYTHING);
        self.done.into_iter().fold(Mesh::default(), |mut all, (_, mesh)| {
            all.append(mesh);
            all
        })
    }

    pub fn paint(mut self, p: &Painter) {
        self.clip(Rect::EVERYTHING);
        p.extend(std::mem::take(&mut self.under));
        // (An empty callback ends egui's mesh, so it takes this canvas's as it is instead of
        // copying it onto the canvas before: tens of thousands of grains a frame in Stardust.)
        p.add(eframe::egui::PaintCallback { rect: Rect::NOTHING, callback: std::sync::Arc::new(()) });
        for (part, mesh) in self.done.into_iter().filter(|(_, mesh)| !mesh.is_empty()) {
            p.with_clip_rect(part.intersect(p.clip_rect())).add(mesh);
        }
    }
}

/// The point `x` (0-1) of the way from `a` to `b`.
fn between(a: &Vertex, b: &Vertex, x: f32) -> Vertex {
    let [r, g, bl, al] = std::array::from_fn(|c| mix(f32::from(a.color[c]), f32::from(b.color[c]), x) as u8);
    Vertex { pos: a.pos + (b.pos - a.pos) * x, uv: WHITE_UV, color: Color32::from_rgba_premultiplied(r, g, bl, al) }
}

/// A rectangle about `c` with round corners.
pub(super) fn rounded(c: Pos2, size: Vec2, radius: f32) -> Vec<Pos2> {
    let half = size / 2.0;
    let radius = radius.min(half.x).min(half.y).max(0.01);
    [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)].into_iter().enumerate().flat_map(|(k, (sx, sy))| {
        let corner = c + vec2(sx * (half.x - radius), sy * (half.y - radius));
        (0..=8).map(move |j| corner + Vec2::angled((k as f32 - 1.0 + j as f32 / 8.0) * TAU / 4.0) * radius)
    }).collect()
}

pub(super) fn circle(c: Pos2, radius: f32) -> Vec<Pos2> {
    (0..48).map(|k| c + Vec2::angled(k as f32 * TAU / 48.0) * radius).collect()
}

/// The outline of a soft spot: few points, as nobody sees its edge.
pub(super) fn haze_ring(c: Pos2, radius: f32) -> Vec<Pos2> {
    (0..14).map(|k| c + Vec2::angled(k as f32 * TAU / 14.0) * radius).collect()
}

/// A sparkle of four points, its sides drawn in.
pub(super) fn sparkle(c: Pos2, radius: f32) -> Vec<Pos2> {
    (0..48).map(|k| { let (s, co) = (k as f32 * TAU / 48.0).sin_cos(); c + vec2(co * co * co, s * s * s) * radius }).collect()
}

/// A straight line with round ends.
pub(super) fn rod(a: Pos2, b: Pos2, width: f32) -> Vec<Pos2> {
    let along = (b - a).angle();
    (0..18).map(|k| { let (end, k) = if k < 9 { (b, k) } else { (a, k - 1) }; end + Vec2::angled(along + (k as f32 / 8.0 - 0.5) * TAU / 2.0) * width / 2.0 }).collect()
}

// --------------------------------------------------------------------------------- motion ----

/// A spring let go `t` seconds ago, from 0 towards 1: settling in about `response` seconds,
/// overshooting a little below a `damping` of 1.
pub(super) fn spring(t: f32, response: f32, damping: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    let w = TAU / response;
    if damping >= 1.0 {
        return 1.0 - (1.0 + w * t) * (-w * t).exp();
    }
    let wd = w * (1.0 - damping * damping).sqrt();
    1.0 - (-damping * w * t).exp() * ((wd * t).cos() + damping * w / wd * (wd * t).sin())
}

/// 0 below 0, 1 above 1, smooth between.
pub(super) fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// From `a` to `b` as `x` goes from 0 to 1.
pub(super) fn mix(a: f32, b: f32, x: f32) -> f32 {
    a + (b - a) * x
}

/// Repeatable chance (0-1) for thing `i`.
pub(super) fn rnd(i: usize, salt: u32) -> f32 {
    let x = ((i as u32).wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B)).wrapping_mul(0xC2B2_AE35);
    ((x ^ (x >> 15)) >> 8) as f32 / 16_777_216.0
}
