//! Letterpress, signs, carved letters and light. The type can lie on any moving surface.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Type {
    Mine,
    Book,
    Script,
    Serif,
    Didone,
    Heavy,
}

impl Type {
    fn font(self) -> (&'static str, &'static [u8]) {
        match self {
            Self::Mine => ("pixels", text::BLOCKY),
            Self::Book => ("book", text::BOOK),
            Self::Script => ("script", text::SCRIPT),
            Self::Serif => ("serif", text::SERIF),
            Self::Didone => ("didone", text::DIDONE),
            Self::Heavy => ("poster", text::HEAVY),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Ink {
    pub fill: V3,
    pub alpha: f32,
    pub bloom: f32,
    pub reveal: f32,
    iridescence: f32,
}

impl Ink {
    pub fn lit(col: V3, a: f32) -> Self {
        Self { fill: scale(col, 1.48), alpha: a, bloom: 0.028, reveal: 1., iridescence: 0. }
    }
    pub fn dye(col: V3, a: f32) -> Self {
        Self { fill: col, alpha: a, bloom: 0., reveal: 1., iridescence: 0. }
    }
    pub fn pen(mut self, amount: f32) -> Self {
        self.reveal = amount;
        self
    }
    pub fn rainbow(mut self, amount: f32) -> Self {
        self.iridescence = amount;
        self
    }
}

impl Shot<'_> {
    fn measured(&self, value: &str, face: Type) -> (u64, Arc<Mask>) {
        let (key, data) = face.font();
        let id = id_of(&[key, value]);
        let mask = self.film.cache().typefaces.get(&id).cloned();
        let mask = match mask {
            Some(m) => m,
            None => {
                let font = if face == Type::Mine { text::Face::Mine(&self.film.font) } else { text::Face::Font(data) };
                let mask = Arc::new(text::word(font, value, if face == Type::Mine { 48. } else { 112. }, 14.));
                self.film.cache().typefaces.insert(id, mask.clone());
                mask
            }
        };
        (id, mask)
    }

    pub(super) fn print(&mut self, value: &str, face: Type, m: Affine, width: f32, ink: Ink) {
        if ink.alpha <= 0.001 || value.is_empty() || width <= 0.001 {
            return;
        }
        let (id, mask) = self.measured(value, face);
        let unit = width / (mask.w as f32 - 28.).max(1.);
        self.imprint(id, mask, face, m, unit, ink);
    }

    fn imprint(&mut self, id: u64, mask: Arc<Mask>, face: Type, m: Affine, unit: f32, ink: Ink) {
        if self.warming || ink.alpha <= 0.001 {
            return;
        }
        let half = 0.5 * unit;
        let right = scale(m.m[0], half * mask.w as f32);
        let up = scale(m.m[1], half * mask.h as f32);
        let alpha = ink.alpha.clamp(0., 1.);
        self.f.words.push(Word3 {
            mask,
            id,
            at: m.t,
            right,
            up,
            fill: rgba(ink.fill, alpha),
            halo: rgba(ink.fill, ink.bloom * alpha),
            reveal: ink.reveal,
            crisp: face == Type::Mine,
            hidden: true,
            iridescence: ink.iridescence,
        });
    }

    /// The line and word index are into the local sheet. Every letter is a solid, UV-mapped
    /// relief. Front and back use the original material, with the sides in shade.
    pub(super) fn relief(&mut self, value: &str, face: Type, material: &str, m: Affine, width: f32, glow: f32, alpha: f32) {
        if value.is_empty() || width < 0.0001 || alpha <= 0.001 {
            return;
        }
        let (key, font) = face.font();
        let id = id_of(&["relief", key, material, value]);
        let mesh = self.film.cache().models.get(&id).cloned();
        let mesh = mesh.unwrap_or_else(|| {
            let (mut cells, w) = if face == Type::Mine { text::cells(&self.film.font, value) } else { text::raster_cells(font, value, 15) };
            cells.sort_unstable();
            let top = cells.iter().map(|p| p[1] + 1).max().unwrap_or(1);
            let bottom = cells.iter().map(|p| p[1]).min().unwrap_or(0);
            let mid = [(w as f32) * 0.5, (top + bottom) as f32 * 0.5, 0.5];
            let matrix = Affine::scale(1. / (w.max(1) as f32)).then_inner(&Affine::at(scale(mid, -1.)));
            let mut chunk = Built { lo: [-0.7, -1.5, -0.5], hi: [0.7, 1.5, 0.5], ..Built::default() };
            let leaves = material.ends_with("leaves");
            let layer = self.film.pack.small(material);
            let tint = if leaves {
                let [r, g, b] = self.film.pack.plains.unwrap_or_default().foliage;
                [r, g, b, 255]
            } else {
                [255; 4]
            };
            let stripe = match material {
                "block/deepslate_bricks" => Some(self.film.pack.small("block/polished_andesite")),
                "block/mossy_stone_bricks" => Some(self.film.pack.small("block/stone_bricks")),
                _ => None,
            };
            let base = Vertex {
                layer,
                overlay: NONE,
                tint,
                flags: flag::RELIEF | if leaves { 0 } else { flag::GLOSS },
                light: [255, 244, 30, 44],
                ..Vertex::default()
            };
            for &[x, y] in &cells {
                let face = if (y - bottom) % 4 == 2 { stripe.unwrap_or(layer) } else { layer };
                let mut faces = [Some(FaceTex { layer: face, uv: [0., 0., 1., 1.] }); 6];
                for (i, [u, v]) in [[1, 0], [-1, 0], [0, 1], [0, -1]].into_iter().enumerate() {
                    if cells.binary_search(&[x + u, y + v]).is_ok() {
                        faces[i] = None;
                    }
                }
                let (x, y) = (x as f32, y as f32);
                let out = if leaves { &mut chunk.cutout } else { &mut chunk.solid };
                out.cuboid([x, y, 0.], [x + 1., y + 1., 1.], &faces, base, &matrix);
            }
            let mesh = Arc::new(Mesh { id, chunks: vec![chunk] });
            self.film.cache().models.insert(id, mesh.clone());
            mesh
        });
        if !self.warming {
            self.f.draws.push(Draw { at: m.then_inner(&Affine::scale(width)), glow, alpha, shadow: alpha > 0.5, ..Draw::new(&mesh) });
        }
    }

    /// Fit the whole line before revealing it. A shared cap height and baseline
    /// let the words move without making narrow letters jump in size.
    pub(super) fn sign(&mut self, i: usize, words: std::ops::Range<usize>, m: Affine, width: f32, face: Type, colour: V3, opacity: f32) {
        if words.is_empty() || opacity < 0.002 || self.f.time < beat(i, words.start) - 0.25 {
            return;
        }
        let glyphs: Vec<_> = words
            .filter_map(|j| {
                let value = self.film.song.word(i, j);
                (!value.is_empty()).then(|| (j, self.measured(value, face)))
            })
            .collect();
        let Some((_, (_, first))) = glyphs.first() else { return };
        let gap = first.cap * 0.46;
        let advance = |mask: &Mask| (mask.w as f32 - 28.).max(1.);
        let total = glyphs.iter().map(|(_, (_, mask))| advance(mask) + gap).sum::<f32>() - gap;
        let unit = (width / total).min(1.34 / first.cap.max(1.));
        let mut x = -total * 0.5;
        for (j, (id, mask)) in glyphs {
            let w = advance(&mask);
            let age = self.f.time - beat(i, j);
            let began = s(age, -0.23, 0.04);
            let y = mask.baseline - mask.h as f32 * 0.5 - mask.cap * (0.5 + 0.29 * (1. - began));
            let at = offset(m, [(x + w * 0.5) * unit, y * unit, 0.05 * began]);
            let ink = Ink::lit(lerp(colour, WHITE, 0.86 * span(age, -0.16, 0., 0.06, 0.43)), opacity * began);
            self.imprint(id, mask, face, at, unit, ink);
            x += w + gap;
        }
    }
}
