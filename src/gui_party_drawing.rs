//! A local coordinate system for the illustrated sets. A smaller part inherits
//! its parent's clock and cues, from a moving wheel to a puppet's beak.

use super::backdrops::ellipse;
use super::*;
use crate::holo::mix as blend;

pub(super) struct Drawing<'a, T> {
    pub(super) out: &'a mut Canvas,
    pub(super) mid: Pos2,
    pub(super) u: f32,
    pub(super) t: f32,
    pub(super) cues: T,
}

impl<T: Copy> Drawing<'_, T> {
    pub(super) fn at(&self, v: Vec2) -> Pos2 {
        self.mid + self.u * v
    }

    pub(super) fn local(&mut self, pivot: Vec2, scale: f32) -> Drawing<'_, T> {
        Drawing { mid: self.at(pivot), out: self.out, u: self.u * scale, ..*self }
    }

    pub(super) fn shape<const N: usize>(&mut self, points: [Vec2; N], c: Color32) {
        self.out.fill(&points.map(|v| self.at(v)), c);
    }

    pub(super) fn line<const N: usize>(&mut self, points: [Vec2; N], width: f32, c: Color32) {
        self.out.stroke(&points.map(|v| self.at(v)), false, width * self.u, c);
    }

    pub(super) fn oval(&mut self, centre: Vec2, r: Vec2, c: Color32) {
        let n = if r.max_elem() * self.u < 12.0 { 12 } else { 40 };
        self.out.fill(&ellipse(self.at(centre), r * self.u, n), c);
    }

    pub(super) fn dot(&mut self, centre: Vec2, r: f32, c: Color32) {
        self.oval(centre, Vec2::splat(r), c);
    }

    pub(super) fn rim(&mut self, centre: Vec2, r: Vec2, width: f32, c: Color32) {
        self.out.stroke(&ellipse(self.at(centre), r * self.u, 48), true, self.u * width, c);
    }

    pub(super) fn box_at(&mut self, centre: Vec2, size: Vec2, radius: f32, c: Color32) {
        self.out.fill(&rounded(self.at(centre), self.u * size, self.u * radius), c);
    }

    pub(super) fn halo(&mut self, centre: Vec2, r: Vec2, c: Color32) {
        let (p, r) = (self.at(centre), r * self.u);
        self.out.haze(c, &|x| ellipse(p, r * (0.03 + x), 16));
    }

    pub(super) fn wash(&mut self, centre: Vec2, size: Vec2, top: Color32, bottom: Color32) {
        let (p, r) = (self.at(centre), size * self.u);
        self.out.net(2, 2, &|x, y| (p + r * vec2(x - 0.5, y - 0.5), blend(top, bottom, y)));
    }
}
