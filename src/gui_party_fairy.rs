//! Fairy's film (`Kind::World`, the show in `party_shows`): the owner's video of the song, shot by
//! shot and word by word, in the world of blocks, and the rest of the song in its style. Each line
//! is an act (`Place`), drawn in a file of its own (`gui_party_fairy_*.rs`); an act's shots begin
//! at its words, counted as the video's line had them (`Now`), so a line of other words keeps them
//! in step. The boy wears Sir's own skin; hers is drawn here. Nothing of the song's words is kept:
//! an act shows the words the song has.

use super::*;
use super::super::super::draw::rod;
use crate::party_styles::{Place, Word};
use std::f32::consts::PI;

#[path = "gui_party_fairy_book.rs"]
mod book;
#[path = "gui_party_fairy_cave.rs"]
mod cave;
#[path = "gui_party_fairy_dawn.rs"]
mod dawn;
#[path = "gui_party_fairy_dusk.rs"]
mod dusk;
#[path = "gui_party_fairy_meadow.rs"]
mod meadow;
#[path = "gui_party_fairy_moon.rs"]
mod moon;
#[path = "gui_party_fairy_pond.rs"]
mod pond;
#[path = "gui_party_fairy_sea.rs"]
mod sea;

// ------------------------------------------------------------------------------- timeline ----

/// Where the film is: the line's words (each with when it is sung), which line of the
/// song it is, and the moment (s).
pub(super) struct Now<'a> {
    pub words: &'a [Word],
    pub line: usize,
    pub t: f32,
}

impl Now<'_> {
    /// Where the `k`th of `n` words stands among the line's own.
    fn index(&self, k: usize, n: usize) -> usize {
        ((k * self.words.len() + n / 2) / n.max(1)).min(self.words.len().saturating_sub(1))
    }

    /// The line's word standing where the `k`th of `n` stood in the video's line.
    pub fn word(&self, k: usize, n: usize) -> Option<&Word> {
        self.words.get(self.index(k, n))
    }

    /// Seconds since that word began (less than 0 before it).
    pub fn since(&self, k: usize, n: usize) -> f32 {
        self.t - self.word(k, n).map_or(self.t, |w| w.from)
    }

    /// That word as it is sung.
    pub fn text(&self, k: usize, n: usize) -> &str {
        self.word(k, n).map_or("", |w| w.text.as_str())
    }

    /// The words from the `from`th to before the `to`th of `n`, as one line.
    pub fn span(&self, from: usize, to: usize, n: usize) -> String {
        let (a, b) = (self.index(from, n), if to >= n { self.words.len() } else { self.index(to, n) });
        self.words.get(a..b.max(a + 1).min(self.words.len())).unwrap_or_default().iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
    }

    /// Which of the shots beginning at the words `starts` (the `k`ths of `n`, the first 0) is on,
    /// and how long it has been.
    pub fn shot(&self, starts: &[usize], n: usize) -> (usize, f32) {
        starts.iter().enumerate().skip(1).fold((0, self.since(0, n)), |on, (i, k)| match self.since(*k, n) {
            s if s >= 0.0 => (i, s),
            _ => on,
        })
    }

    /// When the line's last word ends.
    pub fn end(&self) -> f32 {
        self.words.last().map_or(self.t, |w| w.to)
    }
}

/// The film at the moment `phrase` is sung: the act of its line.
pub(super) fn frame(cx: &mut Cx, phrase: usize) {
    let score = cx.score;
    let p = &score.phrases[phrase];
    let of_line = |q: &usize| score.phrases[*q].line == p.line;
    let first = (0..=phrase).rev().take_while(of_line).last().unwrap_or(phrase);
    let last = (phrase..score.phrases.len()).take_while(of_line).last().unwrap_or(phrase);
    let words = &score.words[score.phrases[first].first..score.phrases[last].first + score.phrases[last].n];
    let act = p.place.unwrap_or(Place::ALL[p.line % Place::ALL.len()]);
    // (A verse sung after the chorus tells what came later.)
    let act = if score.phrases[..first].iter().any(|q| q.place == Some(Place::Fall)) { act.later() } else { act };
    let now = Now { words, line: p.line, t: cx.t };
    match act {
        Place::Dawn => dawn::dawn(cx, &now),
        Place::Glint => dawn::glint(cx, &now),
        Place::Brook => dawn::brook(cx, &now),
        Place::Dream => dawn::dream(cx, &now),
        Place::Glow => dawn::glow(cx, &now),
        Place::Magic => dawn::magic(cx, &now),
        Place::Edge => cave::edge(cx, &now),
        Place::Fall => cave::fall(cx, &now),
        Place::Fairy => meadow::fairy(cx, &now),
        Place::Book => book::book(cx, &now),
        Place::Spell => book::spell(cx, &now),
        Place::Daring => moon::daring(cx, &now),
        Place::Hooked => sea::hooked(cx, &now),
        Place::Real => pond::real(cx, &now),
        Place::Echo => pond::echo(cx, &now),
        Place::Years => dusk::years(cx, &now),
        Place::Gone => dusk::gone(cx, &now),
        Place::Road => dusk::road(cx, &now),
        Place::Fire => dusk::fire(cx, &now),
        Place::Embers => dusk::embers(cx, &now),
    }
}

/// Before the first line: the film's opening, the song's title in it.
pub(super) fn opening(cx: &mut Cx, title: &str) {
    dawn::opening(cx, title);
}

/// What stands in an act stands where it is: nothing rises into its place.
pub(super) const STILL_WORLD: Rising = Rising { middle: [0.0; 3], since: 1e4 };

/// A clear day.
pub(super) const DAY: Air = Air { sky: [[104, 156, 232], [255, 214, 192]], haze: [232, 214, 206], fades: [70.0, 230.0], light: [1.0, 0.97, 0.92], stars: false, moon: false };

// --------------------------------------------------------------------------------- bodies ----

/// Who wears which skin: the boy (Sir's own) or her.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Who {
    Boy,
    Girl,
}

/// One pixel of a skin, in blocks: a body is 32 of them tall, 1.8 blocks.
pub(super) const PX: f32 = 1.8 / 32.0;

/// How a body stands: its head turned and nodded up, each arm swung forward and lifted out from
/// its side, each leg swung forward (radians; the right one first).
#[derive(Clone, Copy, Default)]
pub(super) struct Pose {
    pub head: [f32; 2],
    pub arms: [[f32; 2]; 2],
    pub legs: [f32; 2],
}

impl Pose {
    /// Standing, breathing.
    pub fn stand(t: f32) -> Pose {
        Pose { arms: [[0.0, 0.05 + 0.03 * (t * 1.4).sin()]; 2], ..Pose::default() }
    }

    /// Walking `pace` steps a second, the limbs swinging `swing` (a run: about 1).
    pub fn walk(t: f32, pace: f32, swing: f32) -> Pose {
        let s = swing * (t * pace * PI).sin();
        Pose { head: [0.0, 0.0], arms: [[-s, 0.06], [s, 0.06]], legs: [s, -s] }
    }

    /// Falling: arms up and waving, legs kicking, looking up.
    pub fn fall(t: f32) -> Pose {
        let wave = |k: f32| (t * 7.0 + k).sin();
        Pose { head: [0.0, 0.35], arms: [[2.7 + 0.25 * wave(0.0), 0.5], [2.7 + 0.25 * wave(1.7), 0.5]], legs: [0.45 * wave(0.6), -0.45 * wave(0.6)] }
    }

    /// Flying: arms out a little behind, legs trailing.
    pub fn fly(t: f32) -> Pose {
        let float = 0.08 * (t * 2.0).sin();
        Pose { head: [0.0, 0.2], arms: [[-0.3, 0.9 + float], [-0.3, 0.9 - float]], legs: [-0.2 + float, -0.35 - float] }
    }

    /// Sitting on the ground, legs out before him (stand him 0.6 blocks lower).
    pub fn sit(t: f32) -> Pose {
        Pose { head: [0.1 * (t * 0.5).sin(), 0.0], arms: [[0.5, 0.1], [0.45, 0.1]], legs: [1.5, 1.4] }
    }

    /// Reaching forward with the right arm (to her hand, to a hook).
    pub fn reach(t: f32) -> Pose {
        Pose { arms: [[1.45 + 0.05 * (t * 2.0).sin(), 0.0], [0.1, 0.06]], ..Pose::stand(t) }
    }
}

/// What turns a part of a body.
#[derive(Clone, Copy)]
enum Limb {
    Head,
    Body,
    Arm(usize),
    Leg(usize),
}

/// The parts of a body: where its picture begins in the skin and that of its outer layer, its
/// size (pixels: wide, high, deep), its low corner as it stands (pixels from between its feet: x to
/// its left, y up, z behind it), the point it turns about, and what turns it.
const PARTS: [([u8; 2], [u8; 2], [u8; 3], V3, V3, Limb); 6] = [
    ([0, 0], [32, 0], [8, 8, 8], [-4.0, 24.0, -4.0], [0.0, 24.0, 0.0], Limb::Head),
    ([16, 16], [16, 32], [8, 12, 4], [-4.0, 12.0, -2.0], [0.0, 12.0, 0.0], Limb::Body),
    ([40, 16], [40, 32], [3, 12, 4], [-7.0, 12.0, -2.0], [-5.5, 22.0, 0.0], Limb::Arm(0)),
    ([32, 48], [48, 48], [3, 12, 4], [4.0, 12.0, -2.0], [5.5, 22.0, 0.0], Limb::Arm(1)),
    ([0, 16], [0, 32], [4, 12, 4], [-4.0, 0.0, -2.0], [-2.0, 12.0, 0.0], Limb::Leg(0)),
    ([16, 48], [0, 48], [4, 12, 4], [0.0, 0.0, -2.0], [2.0, 12.0, 0.0], Limb::Leg(1)),
];

/// Where each face of a part `[w, h, d]` whose picture begins at `[u, v]` stands in its skin, by
/// face as `draw` counts them: its right side, its left side, below, above, before, behind.
fn faces([u, v]: [u8; 2], [w, h, d]: [u8; 3]) -> [[u8; 4]; 6] {
    [[u, v + d, d, h], [u + d + w, v + d, d, h], [u + d + w, v, w, d], [u + d, v, w, d], [u + d, v + d, w, h], [u + 2 * d + w, v + d, w, h]]
}

/// `v` turned by `a` about the x axis (its front up), the y axis and the z axis.
pub(super) fn about_x([x, y, z]: V3, a: f32) -> V3 {
    let (s, c) = a.sin_cos();
    [x, y * c - z * s, y * s + z * c]
}

pub(super) fn about_y([x, y, z]: V3, a: f32) -> V3 {
    let (s, c) = a.sin_cos();
    [x * c + z * s, y, -x * s + z * c]
}

pub(super) fn about_z([x, y, z]: V3, a: f32) -> V3 {
    let (s, c) = a.sin_cos();
    [x * c - y * s, x * s + y * c, z]
}

/// The yaw that faces a body the way `to` points along the ground.
pub(super) fn yaw_to(to: V3) -> f32 {
    (-to[0]).atan2(-to[2])
}

/// A body of `who` standing on `at` (the point between its feet as it stands), turned `[yaw, pitch,
/// roll]` about its middle (yaw 0 faces it toward -z, the eye's usual place; pitch leans it
/// forward), `size` times its own size, in `pose`, taking `light` of the light (0: a silhouette).
pub(super) fn figure(w: &mut World, who: Who, at: V3, [yaw, pitch, roll]: [f32; 3], size: f32, pose: &Pose, light: f32) {
    let middle = [0.0, 16.0, 0.0];
    let whole = |v: V3| about_y(about_x(about_z(v, roll), -pitch), yaw);
    for (picture, outer, [pw, ph, pd], low, pivot, limb) in PARTS {
        let turn = |v: V3| match limb {
            Limb::Head => about_y(about_x(v, pose.head[1]), pose.head[0]),
            Limb::Body => v,
            Limb::Arm(k) => about_x(about_z(v, if k == 0 { -pose.arms[k][1] } else { pose.arms[k][1] }), pose.arms[k][0]),
            Limb::Leg(k) => about_x(v, pose.legs[k]),
        };
        let wide = [f32::from(pw), f32::from(ph), f32::from(pd)];
        let layers = [(0.0, picture, false), (if matches!(limb, Limb::Head) { 0.5 } else { 0.25 }, outer, true)];
        for (grow, picture, outer) in layers {
            // (Turned about its own point, then the whole about its middle, then to where it stands.)
            let place = |p: V3| add(at, times(add(whole(sub(add(turn(sub(p, pivot)), pivot), middle)), middle), size * PX));
            let edges: [V3; 3] = std::array::from_fn(|k| {
                let mut e = [0.0; 3];
                e[k] = wide[k] + 2.0 * grow;
                times(whole(turn(e)), size * PX)
            });
            let skin = Skinned { who: who as usize, faces: faces(picture, [pw, ph, pd]), outer, light };
            w.cubes.push(Cube { at: place(sub(low, [grow; 3])), edges, block: SKIN, alpha: 1.0, covered: 0, cell: None, under: false, rises: false, skin: Some(skin) });
        }
    }
}

/// One part of a body alone, in its skin and its outer layer (`k` in `PARTS`' order: head, body,
/// right arm, left arm, right leg, left leg): a box from `at` along `edges`, which are its own
/// across (toward its left), up (from the hand or foot to the shoulder or hip) and back. An arm
/// held out ahead of an eye, as a first-person game shows it, has its back facing up.
pub(super) fn part(w: &mut World, who: Who, k: usize, at: V3, edges: [V3; 3], light: f32) {
    let (picture, outer, size, ..) = PARTS[k];
    for (grow, picture, outer) in [(0.0, picture, false), (0.25, outer, true)] {
        let by: [V3; 3] = std::array::from_fn(|i| times(edges[i], grow / f32::from(size[i])));
        let low = sub(at, add(add(by[0], by[1]), by[2]));
        let edges = std::array::from_fn(|i| add(edges[i], times(by[i], 2.0)));
        let skin = Skinned { who: who as usize, faces: faces(picture, size), outer, light };
        w.cubes.push(Cube { at: low, edges, block: SKIN, alpha: 1.0, covered: 0, cell: None, under: false, rises: false, skin: Some(skin) });
    }
}

/// Her, flying on her wings: `size` times her own size, facing `yaw`, the wings beating fast, her
/// light about her.
pub(super) fn winged(w: &mut World, at: V3, yaw: f32, t: f32, size: f32) {
    figure(w, Who::Girl, at, [yaw, 0.3, 0.0], size, &Pose::fly(t), 1.0);
    let (beat, s) = (0.35 + 0.3 * (t * 9.0).sin(), size * PX);
    for side in [1.0, -1.0] {
        // (At her back between her shoulders, sweeping back as they beat; the same picture laid the
        // other way on her left.)
        let across = about_y(times([side * beat.cos(), 0.0, beat.sin()], 1.3 * s), yaw);
        let root = add(at, times(about_y([side * 1.0, 20.0, 3.0], yaw), s));
        for (rows, by) in [(&WING_HIGH[..], 5.0), (&WING_LOW[..], -3.5)] {
            let middle = add(add(root, times(across, rows[0].len() as f32 / 2.0)), [0.0, by * s, 0.0]);
            w.sprites.push(Sprite { at: middle, across, up: [0.0, 1.3 * s, 0.0], rows, colours: &WING, lit: true });
        }
    }
    w.glows.push((add(at, [0.0, 18.0 * s, 0.0]), 60.0 * s, [255, 200, 240], 0.3));
}

/// Every skin, in the order of `Who`: 64 pixels a side.
pub(super) fn skins() -> [Vec<Color32>; 2] {
    let boy = image::load_from_memory(include_bytes!("../assets/party/fairy_boy.png")).map(|i| i.to_rgba8().pixels().map(|p| Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3])).collect::<Vec<_>>());
    [boy.ok().filter(|p| p.len() == 64 * 64).unwrap_or_else(|| vec![Color32::TRANSPARENT; 64 * 64]), girl()]
}

/// The pixels `[x, y, wide, high]` of a skin in what `paint` gives each (its column and row there;
/// None leaves it).
fn fill(skin: &mut [Color32], [x, y, wide, high]: [usize; 4], paint: &dyn Fn(usize, usize) -> Option<[u8; 3]>) {
    for (j, i) in (0..high).flat_map(|j| (0..wide).map(move |i| (j, i))) {
        if let Some([r, g, b]) = paint(i, j) {
            skin[(y + j) * 64 + x + i] = Color32::from_rgb(r, g, b);
        }
    }
}

/// Her skin, drawn here: golden hair to her waist under a wreath of flowers, blue eyes, a pink
/// dress with a rose sash, puffed sleeves, pink shoes.
fn girl() -> Vec<Color32> {
    const SKIN: [u8; 3] = [250, 214, 188];
    const DRESS: [u8; 3] = [246, 146, 194];
    const LIGHT: [u8; 3] = [255, 196, 222];
    const SASH: [u8; 3] = [214, 62, 116];
    const SHOE: [u8; 3] = [204, 84, 146];
    const FLOWERS: [[u8; 3]; 4] = [[255, 118, 168], [255, 255, 255], [255, 222, 92], [86, 170, 82]];
    let hair = |i: usize, j: usize| Some(if (i + 2 * j) % 5 == 0 { [222, 170, 70] } else { [250, 212, 108] });
    let face = |x: usize, y: usize| match (x, y) {
        (1 | 6, 4 | 5) => Some([255, 255, 255]),
        (2 | 5, 4) => Some([86, 140, 230]),
        (2 | 5, 5) => Some([40, 70, 160]),
        (3 | 4, 6) => Some([226, 110, 130]),
        (1 | 6, 6) => Some([255, 178, 186]),
        _ => Some(SKIN),
    };
    let mut s = vec![Color32::TRANSPARENT; 64 * 64];
    // (Her head: hair over its top, its back and the back of its sides, a fringe and locks about
    // her face; her sides' fronts are where they meet her face.)
    fill(&mut s, [8, 0, 16, 8], &|i, j| if i < 8 { hair(i, j) } else { Some(SKIN) });
    fill(&mut s, [0, 8, 32, 8], &|i, j| match i {
        0..=7 => if i < 4 || j < 3 { hair(i, j) } else { Some(SKIN) },
        8..=15 => if j == 0 || (j == 1 && !(3..=4).contains(&(i - 8))) || ((i == 8 || i == 15) && j < 6) { hair(i, j) } else { face(i - 8, j) },
        16..=23 => if i >= 20 || j < 3 { hair(i, j) } else { Some(SKIN) },
        _ => hair(i, j),
    });
    // (A wreath round the top of her head, and her hair falling down her back.)
    fill(&mut s, [40, 0, 8, 8], &|i, j| (i == 0 || j == 0 || i == 7 || j == 7).then_some(FLOWERS[(i + j) % 4]));
    fill(&mut s, [32, 8, 32, 1], &|i, _| Some(FLOWERS[i % 4]));
    fill(&mut s, [56, 9, 8, 7], &hair);
    fill(&mut s, [32, 36, 8, 8], &hair);
    // (Her dress: a light bodice, a sash, the skirt, its hem; her hair down its back.)
    fill(&mut s, [20, 16, 16, 4], &|_, _| Some(DRESS));
    fill(&mut s, [16, 20, 24, 12], &|i, j| match (i, j) {
        (16.., 0..=5) => hair(i, j),
        (7 | 8, 0) => Some(SKIN),
        (_, 0..=4) => Some(LIGHT),
        (_, 5) => Some(SASH),
        (_, 11) => Some(LIGHT),
        _ => Some(DRESS),
    });
    fill(&mut s, [16, 42, 24, 6], &|_, j| Some(if j == 5 { LIGHT } else { DRESS }));
    // (Her arms in puffed sleeves.)
    for [x, y] in [[44, 16], [36, 48]] {
        fill(&mut s, [x, y, 6, 4], &|i, _| Some(if i < 3 { LIGHT } else { SKIN }));
        fill(&mut s, [x - 4, y + 4, 14, 12], &|_, j| Some(if j < 4 { LIGHT } else { SKIN }));
    }
    // (Her legs under the skirt, and her shoes; the skirt over them a breath wider.)
    for [x, y] in [[0, 16], [16, 48]] {
        fill(&mut s, [x + 4, y, 8, 4], &|i, _| Some(if i < 4 { DRESS } else { SHOE }));
        fill(&mut s, [x, y + 4, 16, 12], &|_, j| Some(match j {
            0..=4 => DRESS,
            5 => LIGHT,
            10 | 11 => SHOE,
            _ => SKIN,
        }));
    }
    fill(&mut s, [0, 36, 16, 5], &|_, j| Some(if j == 4 { LIGHT } else { DRESS }));
    fill(&mut s, [0, 52, 16, 5], &|_, j| Some(if j == 4 { LIGHT } else { DRESS }));
    s
}

// ----------------------------------------------------------------------------------- type ----

/// Where a point `v` (units from the middle of the screen, y down) is on it.
pub(super) fn screen(cx: &Cx, v: Vec2) -> Pos2 {
    cx.mid + v * cx.u
}

/// `words` in `face`, `size` units to an em, their middle at `at` (units from the middle of the
/// screen), turned `turn`, each point coloured by `paint` from where it stands in them (ems from
/// their middle; capitals reach from -0.37 to 0.37), as strong as the film is.
pub(super) fn painted(cx: &mut Cx, face: Face, words: &str, at: Vec2, size: f32, turn: f32, paint: impl Fn(Vec2) -> Color32 + 'static) {
    let (line, mid, u, turn) = (text(face, words), cx.mid, cx.u, Rot2::from_angle(turn));
    cx.out.shade = Some(Box::new(paint));
    cx.out.word(&line, size * u, holo::a(Color32::WHITE, cx.fade), Blur::None, &|_, _| Some(STILL), &|v| Some(mid + (at + turn * (v * size)) * u));
    cx.out.shade = None;
}

/// `words` as `painted` sets them, standing out of the screen: their sides drawn back along `back`
/// (units) in `side`, darker the further back, then their face.
pub(super) fn deep(cx: &mut Cx, face: Face, words: &str, at: Vec2, size: f32, back: Vec2, side: Color32, paint: impl Fn(Vec2) -> Color32 + 'static) {
    let steps = (back.length() * cx.u / 1.5).clamp(2.0, 28.0) as usize;
    for k in (1..=steps).rev() {
        let x = k as f32 / steps as f32;
        let c = holo::mix(side, Color32::BLACK, 0.45 * x);
        painted(cx, face, words, at + back * x, size, 0.0, move |_| c);
    }
    painted(cx, face, words, at, size, 0.0, paint);
}

/// `words` with a glow about them: drawn soft and wide in `glow`, then crisp in `colour`.
pub(super) fn glowing(cx: &mut Cx, face: Face, words: &str, at: Vec2, size: f32, colour: Color32, glow: Color32) {
    let mark = cx.out.mark();
    painted(cx, face, words, at, size, 0.0, move |_| glow);
    let reach = 0.35 * size * cx.u;
    cx.out.soften(mark, reach);
    painted(cx, face, words, at, size, 0.0, move |_| colour);
}

/// `word` in capitals of pixels (the blocks' own letters, seven high), its middle at `at`, `cell`
/// units to a pixel, each coloured by `paint` (its column from the word's middle, its row up from
/// its foot). Says how wide it is (units).
pub(super) fn pixel_word(cx: &mut Cx, word: &str, at: Vec2, cell: f32, paint: &dyn Fn(i32, i32) -> Color32) -> f32 {
    let cut = cut(word);
    for &[x, y] in &cut.cells {
        let corner = screen(cx, at + vec2(x as f32, ROWS / 2.0 - 1.0 - y as f32) * cell);
        let r = Rect::from_min_size(corner, Vec2::splat(cell * cx.u));
        cx.out.quad([r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], holo::a(paint(x, y), cx.fade));
    }
    cut.wide * cell
}

// --------------------------------------------------------------------------------- screen ----

/// The whole screen and a breath round it.
fn whole(cx: &Cx) -> Rect {
    Rect::from_center_size(cx.mid, cx.half * 2.0 * cx.u).expand(40.0 * cx.u)
}

/// A square about `p`, `r` from its middle to its sides.
pub(super) fn square(p: Pos2, r: f32) -> [Pos2; 4] {
    [p + vec2(-r, -r), p + vec2(r, -r), p + vec2(r, r), p + vec2(-r, r)]
}

/// The whole screen laid over with `colour`, as strong as its alpha: a flash, a fade.
pub(super) fn wash(cx: &mut Cx, colour: Color32) {
    let r = whole(cx);
    cx.out.quad([r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], colour);
}

/// Streaks rushing out from the middle as through a warp, `strong` (0-1).
pub(super) fn streaks(cx: &mut Cx, colour: Color32, strong: f32) {
    let (mid, t, u, reach) = (cx.mid, cx.t, cx.u, cx.half.length());
    for k in 0..90 {
        let d = (t * (0.8 + 1.6 * rnd(k, 312)) + rnd(k, 313)).fract();
        let way = Vec2::angled(rnd(k, 311) * TAU);
        let (from, to) = (d * d * reach, (d * d + 0.08 + 0.25 * d) * reach);
        cx.out.fill(&rod(mid + way * from * u, mid + way * to * u, (1.0 + 3.0 * d) * u), holo::a(colour, strong * d * cx.fade));
    }
}

/// The edges of the picture darker, as through a lens, `strong` (0-1).
pub(super) fn vignette(cx: &mut Cx, strong: f32) {
    let (mid, half, u, fade) = (cx.mid, cx.half, cx.u, cx.fade);
    cx.out.net(8, 6, &|x, y| {
        let r = vec2(x * 2.0 - 1.0, y * 2.0 - 1.0).length();
        (mid + vec2((x * 2.0 - 1.0) * half.x, (y * 2.0 - 1.0) * half.y) * u, Color32::from_rgba_premultiplied(0, 0, 0, (230.0 * strong * fade * smooth((r - 0.55) / 0.85)) as u8))
    });
}
