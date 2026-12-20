//! Block World's film (`Kind::World`): the song told in a world of blocks, drawn by `mc_render`.
//! Each sung line is a scene (`Place`), as the song's show (`party_shows`) has it; a scene is a
//! pure function of the song's clock, so a seek or a pause shows the same picture. The scenes'
//! worlds are built ahead on a worker thread as the song begins (`Plan`), and their words are the
//! song's own, read from the score at run time: no line of any song is written here.
//!
//! The scenes: the tale (`mc_film_tale`: the first verse and the opening), the fall (`mc_film_fall`:
//! the climb, then the chorus to the book), the spell (`mc_film_spell`: the chorus from the spell to
//! the end) and what came later (`mc_film_later`: the hums and the second verse).

use crate::mc_actors::{self as actors, Player, Pose, Wings};
use crate::mc_assets::Pack;
use crate::mc_render::{id_of, Camera, Draw, Frame, Lamp, Mesh, Post, Sky, Sprite, Word3, SPOT};
use crate::mc_text::{self, Face, Mask, MineFont};
use crate::mc_world::{add, cross, norm, scale, sub, Affine, Block, MeshData, Textures, Vertex, World, LIT, NONE, V3};
use crate::party_styles::{Place, Score};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

// ----------------------------------------------------------------------------------- song ----

/// A word as it is sung: its text and from when to when (s into the song).
#[derive(Clone, Debug, PartialEq)]
pub struct Sung {
    pub text: String,
    pub from: f32,
    pub to: f32,
}

/// A sung line as the film tells it: its place among the song's lines, its scene, how many lines
/// of that scene came before it (0: its first time), from when until the next line begins, and
/// its words.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub index: usize,
    pub place: Place,
    pub nth: usize,
    pub from: f32,
    pub until: f32,
    pub words: Vec<Sung>,
}

/// The song as the film tells it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: String,
    pub lines: Vec<Line>,
}

/// The scenes of a song that has no show of its own, in turn.
const ANY: [Place; 8] = [Place::Wander, Place::Sight, Place::Design, Place::Dream, Place::Charm, Place::Magic, Place::Hum, Place::Road];

impl Song {
    /// The lines of `score`, each in the scene its show gave it; a verse sung after the chorus
    /// tells what came later (`Place::later`).
    pub fn of(score: &Score, title: &str) -> Song {
        let mut lines: Vec<Line> = Vec::new();
        let mut fallen = false;
        for p in &score.phrases {
            let words = score.words[p.first..p.first + p.n].iter().map(|w| Sung { text: w.text.clone(), from: w.from, to: w.to });
            if let Some(line) = lines.last_mut().filter(|l| l.index == p.line) {
                line.words.extend(words);
                continue;
            }
            let place = p.place.unwrap_or(ANY[p.line % ANY.len()]);
            let place = if fallen { place.later() } else { place };
            fallen |= place == Place::Fall;
            lines.push(Line { index: p.line, place, nth: 0, from: p.from, until: 0.0, words: words.collect() });
        }
        for i in 0..lines.len() {
            let end = lines[i].words.last().map_or(lines[i].from + 3.0, |w| w.to);
            lines[i].until = lines.get(i + 1).map_or(end + 4.0, |n| n.from).max(lines[i].from + 0.5);
            lines[i].nth = lines[..i].iter().filter(|l| l.place == lines[i].place).count();
        }
        Song { title: title.to_string(), lines }
    }

    /// The line shown at `t`: the last one begun.
    pub fn at(&self, t: f32) -> Option<usize> {
        self.lines.iter().rposition(|l| l.from <= t)
    }
}

// ------------------------------------------------------------------------------------ kit ----

/// The faces words are written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    Serif,
    Didone,
    Script,
    Book,
    Heavy,
    Blocky,
    /// Minecraft's own pixel font (drawn crisp).
    Mine,
}

impl Font {
    fn data(self) -> &'static [u8] {
        match self {
            Font::Serif => mc_text::SERIF,
            Font::Didone => mc_text::DIDONE,
            Font::Script => mc_text::SCRIPT,
            Font::Book => mc_text::BOOK,
            Font::Heavy | Font::Mine => mc_text::HEAVY,
            Font::Blocky => mc_text::BLOCKY,
        }
    }
}

/// A world a scene asks for, built on the worker: its name, when the last line that shows it
/// ends (s), and how it is built.
type Job = (String, f32, Box<dyn FnOnce(&Kit) -> World + Send>);

/// What the scenes will need, gathered before the song begins.
#[derive(Default)]
pub struct Plan {
    jobs: Vec<Job>,
    /// When the line being planned ends (s).
    until: f32,
}

impl Plan {
    /// A world named `name` (once, however often it is asked for), built by `build`.
    pub fn world(&mut self, name: &str, build: impl FnOnce(&Kit) -> World + Send + 'static) {
        match self.jobs.iter_mut().find(|j| j.0 == name) {
            Some(job) => job.1 = job.1.max(self.until),
            None => self.jobs.push((name.to_string(), self.until, Box::new(build))),
        }
    }
}

/// What every scene draws with: the game's textures, its font, the skins' arms, the worlds built
/// so far and the words written so far.
pub struct Kit {
    pub pack: Arc<Pack>,
    pub mine: Option<MineFont>,
    /// Slim arms: the hero's, the fairy's.
    pub slim: [bool; 2],
    salt: String,
    worlds: Mutex<HashMap<String, Arc<Mesh>>>,
    masks: Mutex<HashMap<(Font, String), Arc<Mask>>>,
    /// Where the song was last drawn (s, as bits): the worker works on from there.
    clock: AtomicU32,
}

impl Kit {
    pub fn new(pack: Arc<Pack>, slim: [bool; 2], salt: &str) -> Kit {
        let mine = pack.font.as_ref().map(|f| MineFont::new(&f.rgba, f.w, f.h));
        Kit { pack, mine, slim, salt: salt.to_string(), worlds: Mutex::default(), masks: Mutex::default(), clock: AtomicU32::new(0) }
    }

    /// Where the song was last drawn (s).
    fn clock(&self) -> f32 {
        f32::from_bits(self.clock.load(Ordering::Relaxed))
    }

    /// A world a scene planned, once it is built.
    pub fn world(&self, name: &str) -> Option<Arc<Mesh>> {
        self.worlds.lock().unwrap_or_else(PoisonError::into_inner).get(name).cloned()
    }

    /// Every world built so far (for the card to take up ahead: `Renderer::warm`).
    pub fn meshes(&self) -> Vec<Arc<Mesh>> {
        self.worlds.lock().unwrap_or_else(PoisonError::into_inner).values().cloned().collect()
    }

    fn put(&self, name: &str, world: &World) {
        let mesh = Arc::new(Mesh { id: id_of(&["world", &self.salt, name]), chunks: world.build(self.pack.as_ref()) });
        self.worlds.lock().unwrap_or_else(PoisonError::into_inner).insert(name.to_string(), mesh);
    }

    /// Builds `plan` on a worker thread, the worlds of the lines still to come first, then writes
    /// every word `song`'s film shows, from where it is drawn on: nothing is built or written on
    /// the screen's own time (a word written there cost a frame or two).
    pub fn start(self: &Arc<Self>, plan: Plan, song: Song) {
        let kit = Arc::downgrade(self);
        let work = move || {
            let mut jobs = plan.jobs;
            while !jobs.is_empty() {
                let Some(k) = kit.upgrade() else { return };
                let now = k.clock();
                let (name, _, build) = jobs.remove(jobs.iter().position(|j| j.1 >= now).unwrap_or(0));
                let world = build(&k);
                k.put(&name, &world);
            }
            // (The film a tenth of a second apart, from 3 s before the song: no word shows shorter.)
            let slots = ((song.lines.last().map_or(0.0, |l| l.until) + 4.0) * 10.0) as usize;
            let mut done = vec![false; slots];
            while let Some(k) = kit.upgrade() {
                let now = ((k.clock() + 3.0) * 10.0).clamp(0.0, slots as f32) as usize;
                let Some(i) = (now..slots).chain(0..now).find(|&i| !done[i]) else { return };
                done[i] = true;
                frame_of(&song, &k, i as f32 / 10.0 - 3.0, 0.0);
            }
        };
        // (Without a thread of their own the worlds stay unbuilt: the film shows its skies and players.)
        let _ = std::thread::Builder::new().name("jai-film".into()).spawn(work);
    }

    /// Builds a planned world now, on this thread (the lab, and tests).
    pub fn build_now(&self, plan: Plan) {
        for (name, _, build) in plan.jobs {
            let world = build(self);
            self.put(&name, &world);
        }
    }

    /// A word's picture in `font`, written once and kept.
    pub fn mask(&self, font: Font, text: &str) -> Arc<Mask> {
        let key = (font, text.to_string());
        if let Some(m) = self.masks.lock().unwrap_or_else(PoisonError::into_inner).get(&key) {
            return m.clone();
        }
        let face = match (font, self.mine.as_ref()) {
            (Font::Mine, Some(mine)) => Face::Mine(mine),
            _ => Face::Font(font.data()),
        };
        let px = if font == Font::Mine { 64.0 } else { 112.0 };
        let mask = Arc::new(mc_text::word(face, text, px, 14.0));
        self.masks.lock().unwrap_or_else(PoisonError::into_inner).insert(key, mask.clone());
        mask
    }

    /// A small texture's layer (`block/stone`, `item/fishing_rod`, `particle/cherry_3`).
    pub fn layer(&self, name: &str) -> u16 {
        self.pack.small(name)
    }

    /// A big picture's layer (`skin:hero`, `skin:fairy`, `environment/moon_0`, `painting/…`).
    pub fn big(&self, name: &str) -> u16 {
        self.pack.big(name)
    }

    /// A small layer's alpha (16 x 16), as an item is cut out by it.
    pub fn alpha(&self, layer: u16) -> [u8; 256] {
        let at = usize::from(layer) * 1024;
        let px = self.pack.small.get(at..at + 1024).unwrap_or(&[]);
        std::array::from_fn(|i| px.get(i * 4 + 3).copied().unwrap_or(0))
    }

    /// The lit cells of `text` as blocks: Minecraft's font 8 cells high, or another face about
    /// `rows` cells to a capital; and its width in cells. x goes right from 0, y up from the
    /// baseline.
    pub fn cells(&self, font: Font, text: &str, rows: u32) -> (Vec<[i32; 2]>, i32) {
        match (font, self.mine.as_ref()) {
            (Font::Mine, Some(mine)) => mc_text::cells(mine, text),
            _ => mc_text::raster_cells(font.data(), text, rows),
        }
    }
}

// ----------------------------------------------------------------------------------- shot ----

/// One moment of a scene: the song's clock, the line on, the one after it, the beat (0-1), the
/// screen's width over its height, and what is drawn with.
pub struct Shot<'a> {
    pub t: f32,
    pub line: &'a Line,
    pub kit: &'a Kit,
}

impl Shot<'_> {
    /// Seconds since the line began (below 0 before it: the opening).
    pub fn since(&self) -> f32 {
        self.t - self.line.from
    }

    /// The line's length (s), to the next one.
    pub fn length(&self) -> f32 {
        self.line.until - self.line.from
    }

    /// How far through its line the song is (0-1).
    pub fn k(&self) -> f32 {
        clamp01(self.since() / self.length().max(0.01))
    }

    /// How many words the line has.
    pub fn count(&self) -> usize {
        self.line.words.len()
    }

    /// Where the `i`-th of `n` words (of the line as the film was made for it) falls among the
    /// line's own words.
    fn index(&self, i: usize, n: usize) -> usize {
        let m = self.line.words.len();
        ((i * m + n / 2) / n.max(1)).min(m.saturating_sub(1))
    }

    /// The `i`-th of `n` words, as this line has it.
    pub fn word(&self, i: usize, n: usize) -> Option<&Sung> {
        self.line.words.get(self.index(i, n))
    }

    /// Its text ("" where the line has none).
    pub fn text(&self, i: usize, n: usize) -> &str {
        self.word(i, n).map_or("", |w| w.text.as_str())
    }

    /// Seconds since the `i`-th of `n` words began (below 0 before; the line's start where it
    /// has no words).
    pub fn at(&self, i: usize, n: usize) -> f32 {
        self.t - self.word(i, n).map_or(self.line.from, |w| w.from)
    }

    /// How far the `i`-th of `n` words has come in (0 before it is sung, 1 a quarter second on).
    pub fn sung(&self, i: usize, n: usize) -> f32 {
        smooth(self.at(i, n) / 0.25)
    }
}

// ---------------------------------------------------------------------------------- moves ----

pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// Smoothstep of `x` clamped to 0-1.
pub fn smooth(x: f32) -> f32 {
    let x = clamp01(x);
    x * x * (3.0 - 2.0 * x)
}

pub fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - clamp01(x)).powi(3)
}

pub fn ease_in(x: f32) -> f32 {
    clamp01(x).powi(3)
}

pub fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

pub fn mix3(a: V3, b: V3, k: f32) -> V3 {
    std::array::from_fn(|i| mix(a[i], b[i], k))
}

/// Up over `rise` seconds after 0, then down again over `fall`.
pub fn pulse(since: f32, rise: f32, fall: f32) -> f32 {
    if since < 0.0 {
        0.0
    } else if since < rise {
        smooth(since / rise.max(1e-3))
    } else {
        1.0 - smooth((since - rise) / fall.max(1e-3))
    }
}

/// A number 0-1 that is always the same for the same `k` and `salt`.
pub fn rnd(k: usize, salt: u32) -> f32 {
    let mut h = (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ u64::from(salt).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 31;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 29;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// The point at `t` on a smooth path through `keys` (time, place), held at its ends. Its speed
/// runs on through each key, measured over the key's neighbours in seconds (in steps, it rushed
/// through a short stretch and crept along a long one, and the eye lurched at every key between
/// them); it sets off from rest and comes to rest, as it is held before and after.
pub fn rail(keys: &[(f32, V3)], t: f32) -> V3 {
    match keys {
        [] => [0.0; 3],
        [(_, p)] => *p,
        _ => {
            let i = keys.iter().rposition(|(k, _)| *k <= t).unwrap_or(0).min(keys.len() - 2);
            let ((t1, p1), (t2, p2)) = (keys[i], keys[i + 1]);
            let span = (t2 - t1).max(1e-4);
            let pace = |j: usize| match (j.checked_sub(1).map(|j| keys[j]), keys.get(j + 1)) {
                (Some((ta, a)), Some(&(tb, b))) => scale(sub(b, a), span / (tb - ta).max(1e-4)),
                _ => [0.0; 3],
            };
            let (m1, m2, u) = (pace(i), pace(i + 1), clamp01((t - t1) / span));
            let (u2, u3) = (u * u, u * u * u);
            let h = [2.0 * u3 - 3.0 * u2 + 1.0, u3 - 2.0 * u2 + u, 3.0 * u2 - 2.0 * u3, u3 - u2];
            std::array::from_fn(|c| h[0] * p1[c] + h[1] * m1[c] + h[2] * p2[c] + h[3] * m2[c])
        }
    }
}

/// An eye at `eye` looking at `at`, `fov` radians from the top of the screen to its bottom.
pub fn look(eye: V3, at: V3, fov: f32) -> Camera {
    Camera { eye, at, up: [0.0, 1.0, 0.0], fov, near: 0.05, far: 400.0 }
}

/// A hand-held tremble of `amount` blocks.
pub fn shake(c: &mut Camera, amount: f32, t: f32) {
    let d = [(t * 13.1).sin() + 0.5 * (t * 29.7).sin(), (t * 11.3).cos() + 0.5 * (t * 23.9).sin(), (t * 17.9).sin()];
    c.eye = add(c.eye, scale(d, amount));
    c.at = add(c.at, scale(d, amount * 0.5));
}

/// The ways right and up of a picture at `at` facing the eye.
pub fn facing(c: &Camera, at: V3) -> (V3, V3) {
    let to_eye = norm(sub(c.eye, at));
    let right = norm(cross(c.up, to_eye));
    (right, cross(to_eye, right))
}

// ------------------------------------------------------------------------------------ sky ----

pub fn sky_noon() -> Sky {
    Sky::default()
}

pub fn sky_dawn() -> Sky {
    Sky {
        top: [0.22, 0.32, 0.72],
        horizon: [1.0, 0.62, 0.42],
        sun: norm([0.85, 0.22, -0.45]),
        sun_light: [3.0, 1.9, 1.1],
        ambient: [0.5, 0.48, 0.62],
        fog: [0.95, 0.68, 0.52],
        fog_density: 0.008,
        beams: 0.8,
        clouds: 0.6,
        ..Sky::default()
    }
}

pub fn sky_dusk() -> Sky {
    Sky {
        top: [0.12, 0.16, 0.42],
        horizon: [1.0, 0.46, 0.25],
        sun: norm([-0.8, 0.12, 0.3]),
        sun_light: [3.0, 1.5, 0.6],
        ambient: [0.35, 0.32, 0.5],
        fog: [0.9, 0.5, 0.35],
        fog_density: 0.012,
        beams: 1.0,
        clouds: 0.4,
        ..Sky::default()
    }
}

pub fn sky_night() -> Sky {
    Sky {
        top: [0.004, 0.007, 0.028],
        horizon: [0.02, 0.03, 0.08],
        sun: norm([0.3, 0.7, -0.4]),
        sun_light: [0.25, 0.3, 0.5],
        sun_disc: 0.0,
        moon: 1.0,
        stars: 1.0,
        ambient: [0.06, 0.07, 0.14],
        fog: [0.02, 0.03, 0.07],
        fog_density: 0.01,
        beams: 0.5,
        clouds: 0.15,
        ..Sky::default()
    }
}

/// Under the ground: no sky, the blocks' own light, a dark haze.
pub fn sky_cave() -> Sky {
    Sky {
        top: [0.0; 3],
        horizon: [0.0; 3],
        sun_light: [0.0; 3],
        sun_disc: 0.0,
        ambient: [0.02, 0.025, 0.035],
        least: [0.015, 0.015, 0.02],
        fog: [0.01, 0.012, 0.02],
        fog_density: 0.02,
        beams: 0.0,
        clouds: 0.0,
        ..Sky::default()
    }
}

/// Nothing but `colour` all round, lit evenly.
pub fn sky_void(colour: [f32; 3]) -> Sky {
    Sky { top: colour, horizon: colour, sun_light: [0.6, 0.6, 0.6], sun_disc: 0.0, ambient: [0.7, 0.7, 0.75], fog: colour, fog_density: 0.0, beams: 0.0, clouds: 0.0, ..Sky::default() }
}

/// Between two skies.
pub fn sky_mix(a: &Sky, b: &Sky, k: f32) -> Sky {
    let m = |x: [f32; 3], y: [f32; 3]| mix3(x, y, k);
    Sky {
        top: m(a.top, b.top),
        horizon: m(a.horizon, b.horizon),
        sun: norm(m(a.sun, b.sun)),
        sun_light: m(a.sun_light, b.sun_light),
        sun_disc: mix(a.sun_disc, b.sun_disc, k),
        moon: mix(a.moon, b.moon, k),
        stars: mix(a.stars, b.stars, k),
        ambient: m(a.ambient, b.ambient),
        torch: m(a.torch, b.torch),
        least: m(a.least, b.least),
        fog: m(a.fog, b.fog),
        fog_density: mix(a.fog_density, b.fog_density, k),
        beams: mix(a.beams, b.beams, k),
        clouds: mix(a.clouds, b.clouds, k),
        under: if k < 0.5 { a.under } else { b.under },
    }
}

// ------------------------------------------------------------------------------ particles ----

/// Cherry petals drifting down through the box about `centre` (half sizes `size`).
pub fn petals(f: &mut Frame, kit: &Kit, centre: V3, size: V3, count: usize, t: f32) {
    for k in 0..count {
        let fall = 0.5 + rnd(k, 1) * 0.6;
        let y = (rnd(k, 2) - t * fall / (2.0 * size[1].max(0.1))).rem_euclid(1.0) * 2.0 - 1.0;
        let sway = (t * (0.8 + rnd(k, 3)) + rnd(k, 4) * 6.3).sin() * 0.6;
        let at = [centre[0] + (rnd(k, 5) * 2.0 - 1.0) * size[0] + sway, centre[1] + y * size[1], centre[2] + (rnd(k, 6) * 2.0 - 1.0) * size[2] + sway * 0.5];
        let layer = kit.layer(&format!("particle/cherry_{}", k % 12));
        f.sprites.push(Sprite { at, size: 0.16 + rnd(k, 7) * 0.08, spin: t * (rnd(k, 8) * 2.0 - 1.0) * 2.0, layer, colour: [1.0, 1.0, 1.0, 1.0], add: false });
    }
}

/// Soft motes of light hovering about `centre` within `radius`, in `colour` (may be over 1).
pub fn motes(f: &mut Frame, centre: V3, radius: f32, count: usize, t: f32, colour: [f32; 3], seed: u32) {
    for k in 0..count {
        let (a, b) = (rnd(k, seed) * std::f32::consts::TAU + t * (0.2 + rnd(k, seed + 1) * 0.4), rnd(k, seed + 2) * 2.0 - 1.0);
        let r = radius * rnd(k, seed + 3).sqrt();
        let bob = (t * (0.7 + rnd(k, seed + 4)) + rnd(k, seed + 5) * 6.3).sin() * 0.3;
        let at = [centre[0] + a.cos() * r, centre[1] + b * radius * 0.5 + bob, centre[2] + a.sin() * r];
        let twinkle = 0.55 + 0.45 * (t * (2.0 + rnd(k, seed + 6) * 3.0) + rnd(k, seed + 7) * 9.0).sin();
        f.sprites.push(Sprite { at, size: 0.08 + rnd(k, seed + 8) * 0.1, spin: 0.0, layer: SPOT, colour: [colour[0], colour[1], colour[2], twinkle], add: true });
    }
}

/// A burst at `origin` begun `since` seconds ago: `count` sparks flying out at `speed` and
/// falling, of the particle `layer` (`SPOT`: light), fading in `life` seconds.
#[allow(clippy::too_many_arguments)]
pub fn burst(f: &mut Frame, origin: V3, since: f32, count: usize, speed: f32, life: f32, colour: [f32; 3], layer: u16, seed: u32) {
    if since < 0.0 || since > life {
        return;
    }
    let fade = 1.0 - since / life;
    for k in 0..count {
        let dir = norm([rnd(k, seed) * 2.0 - 1.0, rnd(k, seed + 1) * 1.6 - 0.5, rnd(k, seed + 2) * 2.0 - 1.0]);
        let v = speed * (0.4 + rnd(k, seed + 3) * 0.6);
        let at = add(add(origin, scale(dir, v * since)), [0.0, -2.0 * since * since, 0.0]);
        f.sprites.push(Sprite { at, size: 0.12 + rnd(k, seed + 4) * 0.12, spin: since * 4.0, layer, colour: [colour[0], colour[1], colour[2], fade], add: layer == SPOT });
    }
}

// --------------------------------------------------------------------------------- actors ----

/// The hero (Sir's skin) standing at `at`, facing `yaw` (0: +z).
pub fn hero(kit: &Kit, at: V3, yaw: f32, pose: Pose) -> Player {
    Player { big: kit.big("skin:hero"), slim: kit.slim[0], at, turn: [0.0, yaw, 0.0], size: 1.0, pose, light: LIT, tint: [255; 4], glow: 0 }
}

/// The fairy (her skin), faintly glowing.
pub fn fairy(kit: &Kit, at: V3, yaw: f32, pose: Pose) -> Player {
    Player { big: kit.big("skin:fairy"), slim: kit.slim[1], at, turn: [0.0, yaw, 0.0], size: 1.0, pose, light: LIT, tint: [255; 4], glow: 24 }
}

/// Puts a player into the frame.
pub fn put(f: &mut Frame, p: &Player) {
    actors::player(p, &mut f.live[1]);
}

/// Her wings on `p`'s back: `open` 0-1, beating by `flap` (radians), glowing `glow` (0-255),
/// a word written across them in the game's letters.
pub fn wings_on(kit: &Kit, f: &mut Frame, p: &Player, open: f32, flap: f32, glow: u8, label: Option<&str>) {
    let back = Affine::euler(p.turn).dir([0.0, 1.35 * p.size, -0.25 * p.size]);
    let w = Wings { at: add(p.at, back), turn: p.turn, span: 3.6 * p.size, open, flap, glow };
    let cells = label.filter(|l| !l.is_empty()).map(|l| kit.cells(Font::Mine, l, 8).0);
    actors::wings(&w, kit.pack.as_ref(), cells.as_deref(), &mut f.live[2]);
}

/// Her light: a lamp of `colour` at `at` reaching `reach` blocks, and motes about it.
pub fn aura(f: &mut Frame, at: V3, colour: [f32; 3], reach: f32, t: f32) {
    f.lamps.push(Lamp { at, colour, reach });
    motes(f, at, reach * 0.3, 24, t, scale(colour, 1.6), 71);
}

/// An item (`item/fishing_rod`) cut out of its texture, one pixel thick, placed by `m` (its 16
/// pixels make one block: the picture's middle at the origin, x right, y up).
pub fn item(kit: &Kit, f: &mut Frame, name: &str, m: &Affine, glow: u8) {
    let layer = kit.layer(name);
    let alpha = kit.alpha(layer);
    let base = Vertex { overlay: NONE, light: [255, 255, 0, glow], tint: [255; 4], ..Vertex::default() };
    actors::item(layer, &alpha, m, base, &mut f.live[1]);
}

/// A line (a fishing line, a chain of light) from `a` to `b` sagging by `droop`, `width` wide,
/// in the texture `layer` tinted `tint`.
pub fn string(f: &mut Frame, a: V3, b: V3, droop: f32, width: f32, layer: u16, tint: [u8; 4]) {
    let points = actors::sag(a, b, droop, 16);
    let base = Vertex { layer, overlay: NONE, light: LIT, tint, ..Vertex::default() };
    let eye = f.camera.eye;
    actors::ribbon(&points, width, eye, base, &mut f.live[1]);
}

/// A heart of `size` cells across as pixels (x right, y up, about 0).
pub fn heart(size: i32) -> Vec<[i32; 2]> {
    let r = size as f32 / 2.0;
    let mut out = Vec::new();
    for y in -size..=size {
        for x in -size..=size {
            // (The heart curve, (x² + y² - 1)³ - x² y³ ≤ 0, in cells of 1/r.)
            let (u, v) = (x as f32 / r * 0.75, y as f32 / r * 0.75 + 0.2);
            if (u * u + v * v - 1.0).powi(3) - u * u * v * v * v <= 0.0 {
                out.push([x, y]);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------- words ----

/// A word of light: its middle at `at`, its letters `cap` blocks tall, laid along `right` and
/// `up` (unit ways), its letters' colour and their glow's (linear light; alpha: strength),
/// written as far as `reveal` (0-1), hidden by what stands before it where `hidden`.
#[allow(clippy::too_many_arguments)]
pub fn light_word(f: &mut Frame, kit: &Kit, font: Font, text: &str, at: V3, right: V3, up: V3, cap: f32, fill: [f32; 4], halo: [f32; 4], reveal: f32, hidden: bool) {
    if text.trim().is_empty() || reveal <= 0.0 || fill[3] + halo[3] <= 0.0 {
        return;
    }
    let mask = kit.mask(font, text);
    let s = cap / mask.cap.max(1.0);
    let middle = add(at, scale(up, (mask.baseline - mask.cap / 2.0 - mask.h as f32 / 2.0) * s));
    f.words.push(Word3 {
        id: id_of(&[&format!("{font:?}"), text]),
        at: middle,
        right: scale(right, mask.w as f32 / 2.0 * s),
        up: scale(up, mask.h as f32 / 2.0 * s),
        mask,
        fill,
        halo,
        reveal,
        crisp: font == Font::Mine,
        hidden,
    });
}

/// How wide a word of light is (blocks) at `cap` blocks to a capital.
pub fn word_width(kit: &Kit, font: Font, text: &str, cap: f32) -> f32 {
    let mask = kit.mask(font, text);
    mask.w as f32 * cap / mask.cap.max(1.0)
}

/// Where the centres of words `widths` wide stand in a row with `gap` between them, the row's own
/// middle at 0.
pub fn row(widths: &[f32], gap: f32) -> Vec<f32> {
    let total: f32 = widths.iter().sum::<f32>() + gap * (widths.len().max(1) - 1) as f32;
    let mut x = -total / 2.0;
    widths
        .iter()
        .map(|w| {
            let c = x + w / 2.0;
            x += w + gap;
            c
        })
        .collect()
}

/// How wide a 16:9 picture is (blocks) as far from the eye as `at` is.
pub fn picture_width(c: &Camera, at: V3) -> f32 {
    let depth = crate::mc_world::dot(sub(at, c.eye), norm(sub(c.at, c.eye)));
    2.0 * depth * (c.fov / 2.0).tan() * 16.0 / 9.0
}

/// Builds `text` of blocks into `w`: lying in the x-y plane, its baseline's middle at `at`, x
/// right and y up, `depth` blocks deep toward -z, each block chosen by `block(x, y, z)` (cells
/// from the word's left end, its baseline and its face); Minecraft's letters 8 cells tall, other
/// faces about `rows` to a capital. Returns its width.
pub fn build_word(w: &mut World, kit: &Kit, text: &str, font: Font, rows: u32, at: [i32; 3], depth: i32, block: impl Fn(i32, i32, i32) -> Block) -> i32 {
    let (cells, width) = kit.cells(font, text, rows);
    let left = at[0] - width / 2;
    for [x, y] in cells {
        for z in 0..depth.max(1) {
            w.set([left + x, at[1] + y, at[2] - z], block(x, y, z));
        }
    }
    width
}

/// A small world built anew for this frame (blocks that change as the song goes: a few hundred
/// at most), placed by `at`.
pub fn live_world(f: &mut Frame, kit: &Kit, w: &World, at: &Affine) {
    for c in w.build(kit.pack.as_ref()) {
        for (k, m) in [(0, &c.solid), (1, &c.cutout), (2, &c.translucent), (2, &c.water)] {
            let base = f.live[k].verts.len() as u32;
            f.live[k].verts.extend(m.verts.iter().map(|v| {
                let n = norm(at.dir(v.normal.map(f32::from)));
                Vertex { pos: at.apply(v.pos), normal: n.map(|c| (c * 127.0) as i8), ..*v }
            }));
            f.live[k].idx.extend(m.idx.iter().map(|i| i + base));
        }
    }
}

/// A world a scene planned, drawn where `at` puts it (None until it is built).
pub fn draw_world<'f>(f: &'f mut Frame, kit: &Kit, name: &str, at: Affine) -> Option<&'f mut Draw> {
    let mesh = kit.world(name)?;
    f.draws.push(Draw { at, ..Draw::new(&mesh) });
    f.draws.last_mut()
}

// ----------------------------------------------------------------------------------- film ----

/// A song's film.
pub struct Film {
    pub song: Song,
    pub kit: Arc<Kit>,
}

impl Film {
    /// The film of `song`, in the textures of `pack` (skins `skin:hero` and `skin:fairy`), its
    /// worlds begun on a worker thread (`now`: built here first, for the lab and tests). `was`, an
    /// earlier film of the same song (its words newly timed), lends its worlds and words until
    /// these are built: they do not blink out.
    pub fn new(pack: Arc<Pack>, slim: [bool; 2], song: Song, now: bool, was: Option<&Film>) -> Film {
        let salt = format!("{}|{}", song.title, song.lines.iter().map(|l| l.words.len()).sum::<usize>());
        let kit = Arc::new(Kit::new(pack, slim, &salt));
        if let Some(was) = was.filter(|w| w.song.title == song.title && Arc::ptr_eq(&w.kit.pack, &kit.pack)) {
            kit.worlds.lock().unwrap_or_else(PoisonError::into_inner).clone_from(&was.kit.worlds.lock().unwrap_or_else(PoisonError::into_inner));
            kit.masks.lock().unwrap_or_else(PoisonError::into_inner).clone_from(&was.kit.masks.lock().unwrap_or_else(PoisonError::into_inner));
        }
        let mut plan = Plan { until: song.lines.first().map_or(0.0, |l| l.from), ..Plan::default() };
        crate::mc_film_tale::opening_plan(&mut plan);
        for line in &song.lines {
            plan.until = line.until;
            prepare(line, &mut plan);
        }
        if now {
            kit.build_now(plan);
        } else {
            kit.start(plan, song.clone());
        }
        Film { song, kit }
    }

    /// What the eye sees at `t` (s into the song), on the beat `kick` (0-1).
    pub fn frame(&self, t: f32, kick: f32) -> Option<Frame> {
        self.kit.clock.store(t.to_bits(), Ordering::Relaxed);
        frame_of(&self.song, &self.kit, t, kick)
    }
}

/// What the eye sees of `song` at `t`, on the beat `kick` (`Film::frame`; the worker's too).
fn frame_of(song: &Song, kit: &Kit, t: f32, kick: f32) -> Option<Frame> {
    let first = song.lines.first()?;
    let i = song.at(t);
    let line = i.map_or(first, |i| &song.lines[i]);
    let s = Shot { t, line, kit };
    let mut f = base(kit, t);
    match i {
        None => crate::mc_film_tale::opening(&s, &song.title, &mut f),
        Some(_) => draw(&s, &mut f),
    }
    // (The beat breathes in the light; after the last line the picture goes down to black.)
    f.post.bloom *= 1.0 + 0.35 * kick;
    if i == Some(song.lines.len() - 1) {
        f.post.fade = f.post.fade.max(smooth((t - line.until + 1.0) / 6.0));
    }
    // (A flash or a fade a line ends in dies away in the next one's first moments: cut off at the
    // cut, the picture jumped from white to the next scene.)
    if i.is_some_and(|i| i > 0) && t - line.from < 0.3 {
        if let Some(was) = frame_of(song, kit, line.from - 1e-3, 0.0) {
            let k = 1.0 - smooth((t - line.from) / 0.3);
            if was.post.flash[3] * k > f.post.flash[3] {
                f.post.flash = [was.post.flash[0], was.post.flash[1], was.post.flash[2], was.post.flash[3] * k];
            }
            f.post.fade = f.post.fade.max(was.post.fade * k);
        }
    }
    Some(f)
}

/// A frame with nothing in it yet: noon over nothing.
pub fn base(kit: &Kit, t: f32) -> Frame {
    Frame {
        pack: kit.pack.clone(),
        time: t,
        camera: look([0.0, 2.0, 8.0], [0.0, 1.5, 0.0], 1.0),
        sky: sky_noon(),
        post: Post::default(),
        draws: Vec::new(),
        live: [MeshData::default(), MeshData::default(), MeshData::default()],
        sprites: Vec::new(),
        words: Vec::new(),
        lamps: Vec::new(),
        water: None,
        shadow: ([0.0, 0.0, 0.0], 24.0),
    }
}

fn prepare(line: &Line, plan: &mut Plan) {
    match line.place {
        Place::Wander | Place::Sight | Place::Design | Place::Dream | Place::Charm | Place::Magic => crate::mc_film_tale::prepare(line, plan),
        Place::Higher | Place::Fall | Place::Fairy | Place::Book => crate::mc_film_fall::prepare(line, plan),
        Place::Spell | Place::Daring | Place::Took | Place::Real => crate::mc_film_spell::prepare(line, plan),
        Place::Hum | Place::Years | Place::Vanish | Place::Road | Place::Fire | Place::Lighter => crate::mc_film_later::prepare(line, plan),
    }
}

fn draw(s: &Shot, f: &mut Frame) {
    match s.line.place {
        Place::Wander | Place::Sight | Place::Design | Place::Dream | Place::Charm | Place::Magic => crate::mc_film_tale::draw(s, f),
        Place::Higher | Place::Fall | Place::Fairy | Place::Book => crate::mc_film_fall::draw(s, f),
        Place::Spell | Place::Daring | Place::Took | Place::Real => crate::mc_film_spell::draw(s, f),
        Place::Hum | Place::Years | Place::Vanish | Place::Road | Place::Fire | Place::Lighter => crate::mc_film_later::draw(s, f),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::party_styles::{Kind, Phrase, Word};

    /// The song's shape (its lines' times, its words placeholders) as the show stages it.
    pub(crate) fn fixture_song() -> Song {
        let lyrics: crate::lyric_source::Lyrics = serde_json::from_str(include_str!("../tests/fixtures/fairy_timing.json")).expect("fixture");
        let mut score = crate::party_styles::score(&lyrics, &Kind::turns(""), 1);
        crate::party_shows::stage(&mut score, &lyrics, crate::party_shows::of("Fairy", "John Michael Howell").expect("show"));
        Song::of(&score, "Fairy")
    }

    /// An empty pack: the missing texture everywhere.
    pub(crate) fn pack() -> Arc<Pack> {
        Arc::new(Pack { small: vec![255; 1024], layers: 1, names: HashMap::new(), anims: Vec::new(), big: vec![255; 64 * 64 * 4], big_layers: 1, big_names: HashMap::new(), missing: 0, clouds: None, font: None, plains: None })
    }

    fn word(text: &str, from: f32, phrase: usize, place: usize) -> Word {
        Word { text: text.into(), from, to: from + 0.3, phrase, place, symbol: None, strong: false, act: None, again: 0 }
    }

    #[test]
    fn a_line_cut_into_phrases_is_one_line_and_a_verse_after_the_fall_is_later() {
        let words = vec![word("a", 1.0, 0, 0), word("b", 1.5, 1, 0), word("c", 4.0, 2, 0), word("d", 8.0, 3, 0)];
        let phrase = |first, from, line, place| Phrase { first, n: 1, from, until: from + 1.0, kind: Kind::World, letters: None, swapped: false, line, place: Some(place), chorus: false };
        let score = Score { words, phrases: vec![phrase(0, 1.0, 0, Place::Wander), phrase(1, 1.5, 0, Place::Wander), phrase(2, 4.0, 1, Place::Fall), phrase(3, 8.0, 2, Place::Wander)], backdrop: None, between: None };
        let song = Song::of(&score, "t");
        assert_eq!(song.lines.len(), 3);
        assert_eq!(song.lines[0].words.len(), 2);
        assert_eq!((song.lines[0].until, song.lines[1].until), (4.0, 8.0));
        assert_eq!(song.lines[2].place, Place::Years, "the same verse line after the fall");
        assert_eq!(song.at(0.5), None);
        assert_eq!(song.at(5.0), Some(1));
    }

    #[test]
    fn the_songs_shape_gives_every_line_its_scene() {
        let song = fixture_song();
        assert_eq!(song.lines.len(), 34);
        let places: Vec<Place> = song.lines.iter().map(|l| l.place).collect();
        assert_eq!(&places[..7], &[Place::Wander, Place::Sight, Place::Design, Place::Dream, Place::Charm, Place::Magic, Place::Higher]);
        assert_eq!(&places[7..14], &[Place::Fall, Place::Fairy, Place::Book, Place::Spell, Place::Daring, Place::Took, Place::Real]);
        assert_eq!(&places[14..16], &[Place::Hum, Place::Hum]);
        assert_eq!(&places[16..21], &[Place::Years, Place::Vanish, Place::Road, Place::Fire, Place::Lighter]);
        assert_eq!(places[21], Place::Higher);
        assert_eq!(&places[22..29], &places[7..14]);
        assert_eq!(&places[29..32], &[Place::Hum; 3]);
        assert_eq!(&places[32..], &[Place::Took, Place::Real]);
        assert_eq!((song.lines[22].nth, song.lines[33].nth), (1, 2), "the second chorus and the tag know they come again");
    }

    #[test]
    fn a_word_of_the_film_falls_on_the_songs_own_word() {
        let line = Line { index: 0, place: Place::Fall, nth: 0, from: 1.0, until: 5.0, words: ["a", "b", "c", "d"].iter().enumerate().map(|(i, t)| Sung { text: t.to_string(), from: 1.0 + i as f32, to: 1.5 + i as f32 }).collect() };
        let kit = Kit::new(pack(), [true, true], "t");
        let s = Shot { t: 3.2, line: &line, kit: &kit };
        assert_eq!((s.text(0, 4), s.text(3, 4), s.text(4, 8)), ("a", "d", "c"));
        assert!((s.at(2, 4) - 0.2).abs() < 1e-4);
        assert_eq!(s.k(), 0.55);
    }

    #[test]
    fn a_rail_passes_its_keys_and_holds_at_its_ends() {
        let keys = [(0.0, [0.0, 0.0, 0.0]), (1.0, [1.0, 2.0, 0.0]), (3.0, [4.0, 0.0, 1.0])];
        assert_eq!(rail(&keys, -1.0), [0.0, 0.0, 0.0]);
        assert_eq!(rail(&keys, 1.0), [1.0, 2.0, 0.0]);
        assert_eq!(rail(&keys, 9.0), [4.0, 0.0, 1.0]);
        // (Its speed runs on through a key between a short stretch and a long one, and from rest.)
        let speed = |a: f32| crate::mc_world::len(sub(rail(&keys, a + 0.001), rail(&keys, a))) / 0.001;
        assert!((speed(1.0) / speed(0.999) - 1.0).abs() < 0.05, "{} then {}", speed(0.999), speed(1.0));
        assert!(speed(0.0) < 0.05 && speed(2.999) < 0.05, "{} {}", speed(0.0), speed(2.999));
        assert!((0..100).all(|k| rnd(k, 3) >= 0.0 && rnd(k, 3) < 1.0));
        assert!(heart(9).len() > 30);
    }

    #[test]
    fn every_word_stays_whole_in_the_picture_while_it_is_read() {
        let film = Film::new(pack(), [true, false], fixture_song(), true, None);
        let end = film.song.lines.last().map_or(0.0, |l| l.until);
        let mut worst = (1.0f32, 0.0f32);
        for k in -40..(end * 20.0) as i32 {
            let t = k as f32 / 20.0;
            let Some(f) = film.frame(t, 0.0) else { continue };
            // (Only a word written in the last 0.6 s: an older one may be left behind as the eye moves on.)
            let read: HashMap<u64, f32> = film.frame(t - 0.6, 0.0).map(|g| g.words.iter().map(|w| (w.id, w.reveal)).collect()).unwrap_or_default();
            let vp = crate::mc_render::view_projection(&f.camera, 16.0 / 9.0);
            for w in f.words.iter().filter(|w| w.reveal >= 0.99 && w.fill[3] >= 0.3 && read.get(&w.id).is_none_or(|r| *r < 0.99)) {
                let m = &w.mask;
                let ink: Vec<(u32, u32)> = (0..m.h).flat_map(|y| (0..m.w).map(move |x| (x, y))).filter(|&(x, y)| m.data[((y * m.w + x) * 2) as usize] > 0).collect();
                let (Some(x0), Some(x1)) = (ink.iter().map(|p| p.0).min(), ink.iter().map(|p| p.0 + 1).max()) else { continue };
                let (y0, y1) = (ink.iter().map(|p| p.1).min().unwrap_or(0), ink.iter().map(|p| p.1 + 1).max().unwrap_or(0));
                let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(px, py)| {
                    let (u, v) = (px as f32 / m.w as f32 * 2.0 - 1.0, 1.0 - py as f32 / m.h as f32 * 2.0);
                    let p: [f32; 3] = std::array::from_fn(|a| w.at[a] + w.right[a] * u + w.up[a] * v);
                    std::array::from_fn::<f32, 4, _>(|r| vp[r] * p[0] + vp[4 + r] * p[1] + vp[8 + r] * p[2] + vp[12 + r])
                });
                // (Wholly behind the eye it is not seen at all; partly, the eye flies through it.)
                if corners.iter().all(|c| c[3] <= 0.0) {
                    continue;
                }
                let out = corners.iter().map(|c| if c[3] <= 0.0 { f32::INFINITY } else { (c[0] / c[3]).abs().max((c[1] / c[3]).abs()) }).fold(0.0, f32::max);
                if out > worst.0 {
                    worst = (out, t);
                }
            }
        }
        // (A sliver past the edge for a frame as the eye flies by; a word cut in half was 1.6 and more.)
        assert!(worst.0 <= 1.25, "a word read at {:.2} s reaches {:.2} times the way to the picture's edge", worst.1, worst.0);
    }

    #[test]
    fn every_moment_of_the_song_draws_and_draws_the_same_again() {
        let film = Film::new(pack(), [true, false], fixture_song(), true, None);
        let end = film.song.lines.last().map_or(0.0, |l| l.until) + 4.0;
        let mut t = -2.0;
        while t < end {
            let a = film.frame(t, 0.3).expect("a frame");
            let b = film.frame(t, 0.3).expect("a frame");
            assert_eq!((a.camera, a.sky, a.post), (b.camera, b.sky, b.post), "at {t}");
            assert_eq!((a.sprites.len(), a.words.len(), a.live[1].verts.len()), (b.sprites.len(), b.words.len(), b.live[1].verts.len()), "at {t}");
            assert!(a.camera.eye.iter().chain(&a.camera.at).all(|v| v.is_finite()), "at {t}");
            t += 0.37;
        }
    }
}
