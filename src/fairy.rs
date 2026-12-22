//! A single tracking shot. The player supplies one position, including on a seek.
//! The sets are immutable. Only the actors, moving props and light change per frame.
use crate::mc_assets::Pack;
use crate::mc_render::{id_of, Camera, Draw, Frame, Lamp, Mesh, Post, Sky, Sprite, Word3};
use crate::mc_text::{self as text, Mask, MineFont};
use crate::mc_world::{self as voxel, add, cross, flag, len, lerp, norm, scale, sub, Affine, Built, FaceTex, MeshData, Textures, Vertex, NONE, V3};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2 as HALF, PI, TAU};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

#[path = "fairy_cast.rs"]
mod cast;
#[path = "fairy_flight.rs"]
mod flight;
#[path = "fairy_lake.rs"]
mod lake;
#[path = "fairy_letters.rs"]
mod letters;
#[path = "fairy_props.rs"]
mod props;
#[path = "fairy_race.rs"]
mod race;
#[path = "fairy_score.rs"]
mod score;
#[path = "fairy_seasons.rs"]
mod seasons;
#[path = "fairy_sets.rs"]
mod sets;
#[path = "fairy_story.rs"]
mod story;

use cast::{Actor, Pose};
use letters::{Ink, Type};
pub use score::Song;
use score::{beat, END};
use sets::Set;

const UP: V3 = [0., 1., 0.];
const FRONT: V3 = [0., 0., 1.];
const WHITE: V3 = [1., 1., 1.];
const GOLD: V3 = [1., 0.52, 0.12];
const ROSE: V3 = [1., 0.22, 0.48];
const LILAC: V3 = [0.61, 0.35, 1.];
const ICE: V3 = [0.26, 0.83, 1.];

fn linear(x: f32, a: f32, b: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0., 1.)
}
fn ease(t: f32) -> f32 {
    t * t * (3. - 2. * t)
}
fn s(x: f32, a: f32, b: f32) -> f32 {
    ease(linear(x, a, b))
}
fn span(x: f32, a: f32, b: f32, c: f32, d: f32) -> f32 {
    s(x, a, b) * s(x, d, c)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn rgba([r, g, b]: V3, a: f32) -> [f32; 4] {
    [r, g, b, a]
}
fn place(p: V3, rot: V3, size: f32) -> Affine {
    let mut m = Affine::euler(rot).then_inner(&Affine::scale(size));
    m.t = p;
    m
}
fn offset(m: Affine, p: V3) -> Affine {
    m.then_inner(&Affine::at(p))
}
fn rand(i: i32, j: i32) -> f32 {
    let mut v = (i as u32).wrapping_mul(0x9e3779b9) ^ (j as u32).wrapping_mul(0x85ebca6b);
    v ^= v >> 16;
    v = v.wrapping_mul(0x7feb352d);
    v ^= v >> 15;
    v = v.wrapping_mul(0x846ca68b);
    ((v ^ (v >> 16)) >> 8) as f32 / 16777216.
}

/// A time-weighted cubic with limited tangents. A pause at two equal keys holds exactly,
/// and an eye cannot overshoot through a bridge, page or actor on a short segment.
fn curve<const N: usize>(t: f32, keys: &[(f32, [f32; N])]) -> [f32; N] {
    let k = keys.partition_point(|(at, _)| *at <= t);
    if k == 0 {
        return keys[0].1;
    }
    if k == keys.len() {
        return keys[k - 1].1;
    }
    let (a, b) = (keys[k - 1], keys[k]);
    let dt = b.0 - a.0;
    let u = (t - a.0) / dt;
    std::array::from_fn(|axis| {
        let v = |i: usize| (keys[i + 1].1[axis] - keys[i].1[axis]) / (keys[i + 1].0 - keys[i].0);
        let tangent = |i: usize| {
            if i == 0 || i + 1 == keys.len() {
                return 0.;
            }
            let (left, right) = (v(i - 1), v(i));
            if left * right <= 0. {
                0.
            } else {
                2. * left * right / (left + right)
            }
        };
        mix(a.1[axis], b.1[axis], ease(u)) + dt * u * (1. - u) * ((1. - u) * tangent(k - 1) - u * tangent(k))
    })
}

/// The two refrains have different phrasing, even within individual lines.
/// Keep the blocking on the first one's clock, meeting every attack of the reprise.
fn refrain(time: f32) -> (f32, bool) {
    if time < 112.39 {
        return (time, false);
    }
    static KEYS: std::sync::LazyLock<Vec<(f32, [f32; 1])>> = std::sync::LazyLock::new(|| {
        let mut keys = Vec::new();
        for line in 21..=28 {
            for w in 0..score::count(line) {
                keys.push((beat(line, w), [beat(line - 15, w)]));
            }
        }
        // Carry the last syllable into the hum without bringing the camera to a stop.
        keys.push((153.36, [82.792]));
        keys.push((156.91, [86.23]));
        keys
    });
    (curve(time, &KEYS)[0], true)
}

#[derive(Default)]
struct Cache {
    sets: HashMap<Set, Arc<Mesh>>,
    typefaces: HashMap<u64, Arc<Mask>>,
    models: HashMap<u64, Arc<Mesh>>,
}

pub struct Film {
    pack: Arc<Pack>,
    slim: [bool; 2],
    font: MineFont,
    song: Song,
    cache: Mutex<Cache>,
    ready: OnceLock<()>,
}

impl Film {
    pub fn new(pack: Arc<Pack>, slim: [bool; 2], song: Song) -> Self {
        let font = pack.font.as_ref().map_or_else(|| MineFont::new(&[], 0, 0), |i| MineFont::new(&i.rgba, i.w, i.h));
        Self { pack, slim, font, song, cache: Mutex::default(), ready: OnceLock::new() }
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, Cache> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Build in playing order on a worker. In the first half second the shot at the
    /// requested position takes priority, also when the window opens in mid-song.
    pub fn prepare(&self, start: f32, keep: impl Fn() -> bool) {
        let _ = self.compose(start, true);
        self.ready.get_or_init(|| ());
        if self.song.studio {
            for i in 0..=(END * 6.) as u32 {
                if !keep() {
                    break;
                }
                let t = (start + (i + 1) as f32 / 6.).rem_euclid(END);
                let _ = self.compose(t, true);
            }
        } else {
            for &(t, _, _) in &self.song.other {
                if !keep() {
                    break;
                }
                let _ = self.compose(t + 0.1, true);
            }
        }
    }

    pub fn meshes(&self) -> Vec<Arc<Mesh>> {
        let c = self.cache();
        c.sets.values().chain(c.models.values()).cloned().collect()
    }

    pub fn frame(&self, time: f32) -> Option<Frame> {
        self.ready.get()?;
        Some(self.compose(time, false))
    }

    fn compose(&self, time: f32, warming: bool) -> Frame {
        let time = time.max(0.);
        let f = Frame {
            pack: self.pack.clone(),
            time,
            camera: Camera { eye: [0., 3., 9.], at: [0., 2., 0.], up: UP, fov: 0.9, near: 0.035, far: 270. },
            sky: Sky::default(),
            post: Post { grain: 0.32, ..Post::default() },
            draws: Vec::with_capacity(12),
            live: Default::default(),
            sprites: Vec::with_capacity(420),
            words: Vec::with_capacity(8),
            lamps: Vec::with_capacity(8),
            water: None,
            shadow: ([0.; 3], 24.),
        };
        let (t, again) = refrain(time);
        let mut shot = Shot { film: self, f, t, again, warming };
        if !self.song.studio {
            shot.other();
        } else if time < 41.11 {
            shot.opening();
        } else if (82.62..112.39).contains(&time) {
            shot.seasons();
        } else if time >= 153.36 {
            shot.finale();
        } else if t < 55.65 {
            shot.flight();
        } else if t < 65.85 {
            shot.story();
        } else if t < 75.58 {
            shot.race();
        } else {
            shot.lake();
        }
        let f = &mut shot.f;
        f.sky.sun = norm(f.sky.sun);
        f.shadow.0 = f.camera.at;
        f.post.focus = len(sub(f.camera.at, f.camera.eye)).max(0.1);
        shot.f
    }
}

struct Shot<'a> {
    film: &'a Film,
    f: Frame,
    t: f32,
    again: bool,
    warming: bool,
}

impl Shot<'_> {
    fn set(&mut self, set: Set, at: Affine, alpha: f32) {
        if alpha <= 0.001 {
            return;
        }
        let ready = self.film.cache().sets.get(&set).cloned();
        let mesh = match ready {
            Some(m) => m,
            None if self.warming => {
                let mesh = Arc::new(sets::build(set, &self.film.pack));
                self.film.cache().sets.insert(set, mesh.clone());
                mesh
            }
            None => return,
        };
        self.draw(&mesh, at, alpha);
    }

    fn draw(&mut self, mesh: &Arc<Mesh>, at: Affine, alpha: f32) {
        if alpha > 0.001 && !self.warming {
            self.f.draws.push(Draw { at, alpha, shadow: alpha > 0.35, ..Draw::new(mesh) });
        }
    }

    fn lens(&mut self, [x, y, z, ax, ay, az, fov, roll]: [f32; 8]) {
        let c = &mut self.f.camera;
        c.eye = [x, y, z];
        c.at = [ax, ay, az];
        c.fov = fov.to_radians();
        let forward = norm(sub(c.at, c.eye));
        // A pitch through the vertical is allowed. The tracking axis stays horizontal.
        let right = norm(cross(forward, if forward[1].abs() > 0.99999 { [0., 0., -1.] } else { UP }));
        c.up = add(scale(cross(right, forward), roll.to_radians().cos()), scale(right, roll.to_radians().sin()));
    }

    fn facing(&self, at: V3) -> Affine {
        let c = self.f.camera;
        let z = norm(sub(c.eye, c.at));
        let x = norm(cross(c.up, z));
        Affine { m: [x, cross(z, x), z], t: at }
    }

    fn sun(&mut self, hour: f32) {
        self.f.sky = Sky {
            top: [0.09, 0.42, 0.96],
            horizon: [1.32, 0.79, 0.56],
            sun: [-0.48, hour, -0.46],
            sun_light: [4.1, 3.05, 2.14],
            sun_disc: 1.25,
            ambient: [0.52, 0.60, 0.78],
            least: [0.05, 0.035, 0.05],
            fog: [0.84, 0.68, 0.54],
            fog_density: 0.009,
            beams: 0.85,
            clouds: 0.62,
            ..Sky::default()
        };
        self.f.post.aperture = 0.34;
        self.f.post.bloom = 0.62;
        self.f.post.vignette = 0.44;
    }

    fn night(&mut self, amount: f32) {
        let sky = &mut self.f.sky;
        sky.top = lerp(sky.top, [0.004, 0.002, 0.018], amount);
        sky.horizon = lerp(sky.horizon, [0.05, 0.026, 0.12], amount);
        sky.fog = lerp(sky.fog, [0.035, 0.02, 0.1], amount);
        sky.sun_light = lerp(sky.sun_light, [0.57, 0.71, 1.26], amount);
        sky.ambient = lerp(sky.ambient, [0.28, 0.29, 0.47], amount);
        sky.sun_disc *= 1. - amount;
        sky.clouds *= 1. - amount;
        sky.stars = amount;
        sky.beams *= 1. - amount * 0.82;
    }

    fn lamp(&mut self, at: V3, colour: V3, reach: f32) {
        if !self.warming && reach > 0. && self.f.lamps.len() < 16 {
            self.f.lamps.push(Lamp { at, colour, reach });
        }
    }

    fn sprite(&mut self, file: &str, at: V3, size: f32, spin: f32, col: V3, alpha: f32, add: bool) {
        if self.warming || alpha < 0.002 || size <= 0. {
            return;
        }
        if let Some(&layer) = self.film.pack.names.get(file) {
            self.f.sprites.push(Sprite { at, spin, size, colour: rgba(col, alpha.min(1.)), add, layer });
        }
    }

    fn other(&mut self) {
        let time = self.f.time;
        self.sun(0.82);
        self.lens([4. * (time * 0.12).sin(), 3.4, 10., 0., 2.8, 0., 49., 0.]);
        self.set(Set::Pier, Affine::ID, 1.);
        self.f.water = Some(-0.125);
        self.petals([0., 3., 1.], 10., 1.);
        if let Some((from, until, text)) = self.film.song.other.iter().find(|(a, b, _)| time >= *a && time < *b) {
            let a = span(time, from - 0.05, from + 0.12, until - 0.12, *until);
            self.print(text, Type::Mine, self.facing([0., 3., 2.]), 6.7, Ink::lit(WHITE, a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyric_source::{Line, Lyrics};
    use crate::party_styles::{score as compose, Kind};

    #[test]
    fn fairy_reprise_meets_each_attack_and_never_reverses() {
        let mut last = 0.;
        let mut total = 0;
        for i in 0..34 {
            for j in 0..score::count(i) {
                let at = beat(i, j);
                assert!(at > last && at < END);
                total += 1;
                last = at;
                if (21..=28).contains(&i) {
                    let (t, again) = refrain(at);
                    assert!(again && (t - beat(i - 15, j)).abs() < 0.00005);
                }
            }
        }
        assert_eq!(total, 242);
        let mut prev = 41.11;
        for f in 1..=7374 {
            let (time, again) = refrain(112.39 + f as f32 / 180.);
            assert!(again && time >= prev && time - prev < 0.042);
            prev = time;
        }
    }

    #[test]
    fn fairy_whole_song_seeks_are_repeatable_and_the_lens_is_continuous() {
        let lines = (0..34)
            .map(|i| {
                let text = if matches!(i, 14 | 15 | 29..=31) { "mmm mm-mmm mm".into() } else { vec!["word"; score::count(i)].join(" ") };
                Line { at: beat(i, 0), text, words: Vec::new() }
            })
            .collect();
        let mut sheet = compose(&Lyrics { lines, source: String::new(), placed: false }, &[Kind::World], 1);
        sheet.film = true;
        let song = Song::of(&sheet);
        for i in 0..34 {
            assert_eq!(song.phrase(i, 0, usize::MAX).split_whitespace().count(), score::count(i), "line {i}");
        }
        // No client or network access in this test. The atlas indices distinguish the actors.
        let pack = Pack {
            small: Vec::new(),
            layers: 1,
            names: HashMap::new(),
            anims: Vec::new(),
            big: Vec::new(),
            big_layers: 3,
            big_names: HashMap::from([("skin:hero".into(), 1), ("skin:fairy".into(), 2)]),
            missing: 0,
            clouds: None,
            font: None,
            plains: None,
        };
        let film = Film::new(Arc::new(pack), [true, false], song);
        assert!(film.frame(45.).is_none());
        film.prepare(79., || true);
        let at = |t| film.frame(t).unwrap();
        let fixed = at(81.93);
        assert!(fixed.live[1].verts.iter().filter(|v| v.layer == 1).count() >= 48);
        assert!(at(52.4).live[1].verts.iter().any(|v| v.layer == 2));
        for i in 0..=(END * 4.) as i32 {
            let f = at(i as f32 / 4.);
            let c = f.camera;
            assert!(len(sub(c.eye, c.at)) > 0.1 && (len(c.up) - 1.).abs() < 0.001 && c.fov > 0.1);
            assert!(!f.draws.is_empty() || !f.words.is_empty() || !f.live[1].is_empty(), "empty at {}", f.time);
            assert!(f.live.iter().flat_map(|m| &m.verts).all(|v| v.pos.iter().all(|p| p.is_finite())));
        }
        for t in [41.11, 55.65, 65.85, 75.58, 82.62, 86.23, 112.39, 153.36, 156.91] {
            let (a, b) = (at(t - 0.0001).camera, at(t + 0.0001).camera);
            assert!(len(sub(a.eye, b.eye)) < 0.01 && len(sub(a.at, b.at)) < 0.01 && len(sub(a.up, b.up)) < 0.01, "jump at {t}");
        }
        let again = at(81.93);
        assert_eq!(again.camera, fixed.camera);
        assert_eq!(again.live[1].verts, fixed.live[1].verts);
        assert_eq!(again.words.iter().map(|w| w.id).collect::<Vec<_>>(), fixed.words.iter().map(|w| w.id).collect::<Vec<_>>());
        assert_eq!(at(END).post.fade, 1.);
    }
}
