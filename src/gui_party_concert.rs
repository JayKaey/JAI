//! Illustrated rock sets. Everything uses the playhead, including moving parts
//! of the scenery. A seek needs no earlier frames and a pause holds the light.
use super::backdrops::ellipse;
use super::*;
use crate::holo::{a, mix as blend};
use crate::party_styles::Concert::{self, *};
use eframe::egui::{self, vec2 as v};
use std::f32::consts::{PI, TAU};

#[path = "concert_type.rs"]
mod lettering;
#[path = "concert_fire.rs"]
mod fire;
#[path = "concert_power.rs"]
mod power;
#[path = "concert_road.rs"]
mod road;
#[path = "concert_stage.rs"]
mod stage;
#[path = "concert_space.rs"]
mod space;
// (Sir's twelve of 2026-12-24: their lettering and their sets.)
#[path = "concert_words.rs"]
mod words;
#[path = "concert_steel.rs"]
mod steel;
#[path = "concert_farm.rs"]
mod farm;
#[path = "concert_tales.rs"]
mod tales;
#[path = "concert_quest.rs"]
mod quest;
#[path = "concert_ship.rs"]
mod ship;
#[path = "concert_dark.rs"]
mod dark;
#[path = "concert_chess.rs"]
mod chess;
#[path = "concert_ball.rs"]
mod ball;
#[path = "concert_guests.rs"]
mod guests;
#[path = "concert_house.rs"]
mod house;
#[path = "concert_props.rs"]
mod props;

pub(super) use lettering::{heading, hop, sing};
pub(crate) use chess::{Deep, Placed};

#[derive(Clone, Copy, Default)]
struct Cues {
    free: f32,
    peak: f32,
    /// Where in the line the sung word stands (-1 to 1): eyes follow it.
    gaze: f32,
    /// How long the line has been sung (seconds).
    line: f32,
    /// How far the song has come, from its start to its last word (0-1).
    way: f32,
    /// How wide the mouth of one who sings along is open (0-1).
    sung: f32,
}

/// How far (0-1) the title has made way for the hero of a told song: across a long instrumental,
/// once it was read.
pub(super) fn lifted(cx: &Cx, set: Concert) -> f32 {
    let done = cx.score.phrases.iter().take_while(|p| p.until <= cx.t).last().map_or(0., |p| p.until);
    let long = cx.score.next(cx.t).unwrap_or(f32::MAX) - done > 6.;
    if set.told() && long { smooth((cx.t - done - 1.4) / 1.6) } else { 0. }
}

fn cues(cx: &Cx, set: Concert) -> Cues {
    let (f, t, score) = (kit::feel(cx), cx.t, &cx.score);
    let line = score.phrases[..score.phrases.partition_point(|p| p.from <= t)].last();
    let gaze = line.map_or(0., |p| {
        let sung: f32 = score.words[p.first..p.first + p.n].iter().map(|w| smooth((t - w.from + 0.1) / 0.3)).sum();
        (2. * (sung - 0.5) / p.n.max(1) as f32 - 1.) * smooth((p.until + 0.7 - t) / 0.7)
    });
    Cues {
        free: if set.told() { f.free.min(lifted(cx, set)) } else { f.free },
        peak: 0.68 * f.parts[2] + f.parts[3] + f.parts[4],
        gaze,
        line: line.map_or(99., |p| t - p.from),
        way: (t / score.words.last().map_or(240., |w| w.to.max(60.))).clamp(0., 1.),
        sung: score.words[..score.words.partition_point(|w| w.from <= t)].last().map_or(0., |w| smooth((t - w.from) / 0.07) * smooth((w.to + 0.03 - t) / 0.12)),
    }
}

type Art<'a> = Drawing<'a, Cues>;

fn ink(code: u32) -> Color32 {
    rgb(crate::party_scenes::hex(code))
}

const WHITE: Color32 = Color32::WHITE;
const BLACK: Color32 = Color32::BLACK;

impl Art<'_> {
    fn rect(&mut self, at: Vec2, size: Vec2, c: Color32) {
        let r = size * 0.5;
        let q = v(r.x, -r.y);
        self.shape([at - r, at + q, at + r, at - q], c);
    }

    /// The same cached paths used for word effects. Coordinates are local units.
    fn path(&mut self, path: &'static str, colour: Color32) {
        self.facing(path, colour, 1.);
    }

    fn facing(&mut self, path: &'static str, colour: Color32, side: f32) {
        let (mid, u) = (self.mid, self.u * 100.);
        self.out.word(&super::super::type_::drawn(path), u, colour, Blur::None, &|_, _| Some(STILL), &|p| Some(mid + v(p.x * side, p.y) * u));
    }

    /// A drawn part at `at`, turned and sized about its own origin, its colour falling from the
    /// first to the second between those two heights of its own.
    fn part(&mut self, path: &'static str, at: Vec2, turn: f32, size: Vec2, [from, to]: [f32; 2], [top, low]: [Color32; 2]) {
        let (mid, u, turn) = (self.at(at), self.u * 100., Rot2::from_angle(turn));
        self.out.shade = Some(Box::new(move |p: Vec2| blend(top, low, ((100. * p.y - from) / (to - from)).clamp(0., 1.))));
        self.out.word(&super::super::type_::drawn(path), u * size.abs().max_elem(), WHITE, Blur::None, &|_, _| Some(STILL), &|p| Some(mid + turn * (p * size) * u));
        self.out.shade = None;
    }

    /// The same where it was drawn.
    fn cast(&mut self, path: &'static str, heights: [f32; 2], colours: [Color32; 2]) {
        self.part(path, Vec2::ZERO, 0., Vec2::splat(1.), heights, colours);
    }

    /// A round bar along `path`: dark below, lit along its upper side.
    fn bar<const N: usize>(&mut self, path: [Vec2; N], width: f32, [dark, light]: [Color32; 2]) {
        self.line(path, width, dark);
        self.line(path.map(|p| p - v(0., 0.17 * width)), 0.5 * width, blend(dark, light, 0.6));
        self.line(path.map(|p| p - v(0., 0.25 * width)), 0.17 * width, light);
    }

    /// The same on both sides of the middle.
    fn pair(&mut self, path: &'static str, heights: [f32; 2], colours: [Color32; 2]) {
        self.cast(path, heights, colours);
        self.part(path, Vec2::ZERO, 0., v(-1., 1.), heights, colours);
    }

    /// Mist in long banks that drift past.
    fn mist(&mut self, h: Vec2, [y, high, pace]: [f32; 3], n: usize, c: Color32, seed: u32) {
        for i in 0..n {
            let x = (rnd(i, seed) + self.t * pace * (0.6 + 0.8 * rnd(i, seed + 1))).rem_euclid(1.) * 3. - 1.5;
            let r = v(0.3 + 0.35 * rnd(i, seed + 2), 0.) * h.x + v(0., high * (0.5 + 0.7 * rnd(i, seed + 3)));
            self.halo(v(x * h.x, y + high * (rnd(i, seed + 4) - 0.5)), r, c);
        }
    }

    /// A line of stitches from `a` to `b`: the seam and the threads across it.
    fn seam(&mut self, a: Vec2, b: Vec2, n: usize, long: f32, width: f32, c: Color32) {
        let (d, side) = (b - a, (b - a).normalized().rot90() * long);
        self.line([a, b], width, c);
        for i in 0..n {
            let p = a + d * ((i as f32 + 0.5) / n as f32);
            self.line([p - side, p + side * (0.8 + 0.3 * rnd(i, 3))], width * 1.2, c);
        }
    }

    fn label(&mut self, face: Face, words: &str, at: Vec2, size: f32, c: Color32) {
        let (mid, u) = (self.at(at), self.u * size);
        self.out.word(&text(face, words), u, c, Blur::None, &|_, _| Some(STILL), &|p| Some(mid + p * u));
    }

    fn tube(&mut self, path: &[Vec2], width: f32, c: Color32, alpha: f32) {
        let line: Vec<_> = path.iter().map(|&p| self.at(p)).collect();
        for (w, colour, power) in [(7., c, 0.08), (3., c, 0.28), (1.4, c, 0.95), (0.54, blend(c, WHITE, 0.82), 1.)] {
            self.out.stroke(&line, false, width * w * self.u, a(colour, power * alpha));
        }
    }

    fn gleam(&mut self, at: Vec2, r: f32, c: Color32) {
        self.halo(at, v(4., 1.4) * r, a(c, 0.45));
        self.out.fill(&super::super::draw::sparkle(self.at(at), self.u * r), c);
    }

    /// Layers slide at different rates. Sampling a fixed landscape in world
    /// coordinates makes the ridge move continuously, including across a seek.
    fn hills(&mut self, half: Vec2, y: f32, rise: f32, scroll: f32, c: Color32) {
        let (mid, u) = (self.mid, self.u);
        self.out.net(141, 2, &|x, b| {
            let px = (2. * x - 1.) * half.x;
            let phase = (px + scroll) / rise;
            let ridge = 0.55 + 0.24 * (phase * 0.83).sin() + 0.17 * (phase * 1.4).cos()
                + 0.09 * (phase * 3.8).sin() + 0.048 * (phase * 9.3).cos() + 0.03 * (phase * 19.7).sin();
            (mid + v(px, mix(y - rise * ridge, half.y, b)) * u, c)
        });
    }

    /// Smoke is hottest at its source. Roll each billow back on itself,
    /// catching a little light along its lower edge as it expands.
    fn plume(&mut self, source: Vec2, wind: Vec2, width: f32, period: f32, light: Color32) {
        for i in 0..44 {
            let f = (self.t / period + i as f32 / 44.).fract();
            let arc = Vec2::angled(2.4 * i as f32 + 5. * f);
            let r = width * (0.25 + 0.89 * f) * (0.78 + 0.38 * rnd(i, 54));
            let p = source + wind * v(f * f, f) + arc * (0.61 * r);
            let shade = blend(ink(0x161225), ink(0x5D475F), 0.12 + 0.61 * rnd(i, 52));
            let c = blend(light, shade, smooth(f * 2.7));
            let alpha = smooth(f * 18.) * smooth(2.9 * (1. - f));
            let mid = self.at(p);
            let radius = r * self.u;
            self.out.haze(a(c, 0.74 * alpha), &|x| ellipse(mid, v(1.33, 1.) * (radius * (0.59 + x * 0.53)), 16));
            self.halo(p + v(0.13, 0.56) * r, v(1.1, 0.54) * r, a(light, 0.21 * alpha * (1. - f)));
        }
    }

    fn stars(&mut self, half: Vec2, n: usize, speed: f32) {
        let t = self.t;
        for i in 0..n {
            let z = rnd(i, 2).powi(3);
            let x = (rnd(i, 45) - t * speed * (0.21 + 0.79 * z) / (2. * half.x)).rem_euclid(1.);
            let p = half * (v(x, rnd(i, 63)) * 2. - Vec2::splat(1.));
            let c = blend(ink(0x9CC8FF), ink(0xFFF9E5), rnd(i, 15));
            let strength = 0.54 + 0.2 * (1.3 * t + i as f32).sin() + 0.24 * z;
            if z > 0.94 {
                self.gleam(p, 4. + strength * 5., a(c, strength));
            } else {
                self.dot(p, 0.82 + 1.1 * z, a(c, strength));
            }
        }
    }
}

/// Leave room for the props on the sides, for the answering styles as
/// well as the lead. On portrait screens some props move above or below.
pub(super) fn stage(screen: Vec2, set: Concert) -> Vec2 {
    let (w, h) = (screen.x, screen.y);
    let span = match set {
        MusicTv => return v((0.76 * w).min(1.37 * h), (0.44 * h).min(0.78 * w)),
        Cabaret if h < 1.24 * w => 0.62,
        Voltage => 0.75,
        Strike if h < 0.74 * w => 0.64,
        Scanner if h < 0.79 * w => 0.54,
        Weightless if h < 0.79 * w => 0.58,
        Cinders if h < 0.95 * w => 0.71,
        Gambit => return v(0.86 * w, if w < h { 0.2 } else { 0.27 } * h),
        Ballroom if h < 0.8 * w => 0.64,
        _ => 0.88,
    };
    v(span * w, if w < h { 0.43 } else { 0.49 } * h)
}

pub(super) fn paint(cx: &mut Cx, set: Concert) {
    let half = cx.half;
    let (cues, score) = (cues(cx, set), cx.score);
    let mut scene = Art { out: &mut cx.out, mid: cx.mid, u: cx.u, t: cx.t, cues };
    match set {
        Marionette => scene.cemetery(half),
        Cinders => scene.lake(half),
        MusicTv => stage::television(cx, cues),
        Strike => scene.chair(half),
        Voltage => scene.coils(half),
        Chalk => scene.school(half),
        Express => scene.train(half),
        Cabaret => scene.club(half),
        Scanner => scene.eye(half),
        Chrome => scene.coupe(half),
        Brimstone => scene.pentagram(half),
        Weightless => scene.orbit(half),
        Spectrum => scene.rainbow(half),
        Sawblade => scene.saw_rider(half),
        Headlight => scene.night_ride(half),
        Leather => scene.fire_road(half),
        Padded => scene.padded_cell(half),
        Hound => scene.hound(half),
        Stitches => scene.laboratory(half),
        Chainsaw => scene.dead_dusk(half),
        Katana => scene.star_samurai(half),
        Tarot => scene.fortune(half),
        Megalith => scene.megalith(half),
        Quest => scene.quest(half),
        Tavern => scene.tavern(half),
        Gambit => {
            scene.t = chess::clock(score, scene.t, &chess::NAMED);
            scene.chess(half);
        }
        Ballroom => {
            scene.t = chess::clock(score, scene.t, &ball::NAMED);
            scene.ballroom(half);
        }
    }
    // Subdue the bright parts behind the words without darkening the edges.
    if matches!(set, Brimstone | Chrome | Cinders | Scanner | Strike | Voltage) {
        let r = stage(half, set) * v(1.2, 1.4) * cx.u;
        cx.out.haze(a(ink(0x03010F), 0.52 - 0.23 * cues.free), &|x| ellipse(cx.mid, r * (0.37 + x), 32));
    }
}

/// Keep the entire sleeve in proportion. Its blurred light fills the rest of
/// the screen. Only the area behind the words dims when the singing starts.
pub(super) fn sleeve(cx: &mut Cx, album: &super::super::Sleeve) {
    let size = album.sleeve.size_vec2();
    let r = cx.half * cx.u;
    let fit = size * (r / size).min_elem();
    let uv = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.));
    let image = |texture: &egui::TextureHandle, radius: Vec2, strength| {
        egui::Shape::image(texture.id(), Rect::from_center_size(cx.mid, radius * 2.), uv, Color32::from_gray(strength))
    };
    cx.out.under.push(image(&album.light, r, 109));
    cx.out.under.push(image(&album.sleeve, fit, 255));
    let dim = 0.72 * (1. - kit::feel(cx).free);
    cx.out.haze(a(ink(0x100306), dim), &|x| ellipse(cx.mid, r * v(1.38, 0.68) * (0.32 + x), 32));
}

#[test]
fn concert_words_fit_and_a_seek_restores_the_picture() {
    use crate::lyric_source::{Line, Lyrics};
    let _look = crate::holo_theme::look_for_pictures();
    let lyrics = Lyrics {
        lines: vec![Line { at: 4., text: "Across the open meadow".into(), words: Vec::new() }],
        source: "test".into(), placed: true,
    };
    for show in crate::party_shows::SHOWS.iter().filter(|s| matches!(s.stage, Stage::Concert(_))) {
        let mut score = crate::party_styles::score(&lyrics, &[Kind::Glide], 1);
        crate::party_shows::stage(&mut score, &lyrics, show);
        for size in [v(432., 162.), v(216., 216.), v(162., 288.)] {
            let mut snap = crate::ui_snapshot::Snapshot::new(size);
            let mut frame = |t, words_only| {
                let scene = Scene { score: &score, look: show.look.as_ref().unwrap(), t, kick: 0., bands: &[], acts: false, title: show.title, artist: show.artist, album: None, status: "" };
                let image = snap.render(2, |ctx| {
                    let p = ctx.layer_painter(egui::LayerId::background());
                    let r = Rect::from_min_size(Pos2::ZERO, size);
                    if words_only {
                        super::moment(&p, r, &scene, t, None);
                    } else {
                        super::paint(&p, r, &scene, || panic!("opaque scenery"));
                    }
                });
                (0..image.width * image.height).map(|i| image.pixel(i % image.width, i / image.width)).collect::<Vec<_>>()
            };
            let at = 4.65;
            let bright = |picture: &[_]| {
                let mut bounds = Rect::NOTHING;
                for (i, c) in picture.iter().enumerate() {
                    let c: &[u8; 3] = c;
                    if c.iter().any(|v| *v > 100) {
                        bounds.extend_with(egui::pos2((i % size.x as usize) as f32, (i / size.x as usize) as f32));
                    }
                }
                bounds
            };
            if matches!(show.stage, Stage::Concert(set) if set.told()) {
                // Once it was read, the title of a told song leaves the stage to its hero.
                let title = bright(&frame(30., true));
                assert!(title.is_positive() && title.top() > 1. && title.bottom() < 0.45 * size.y, "{} on {size:?}: {title:?}", show.title);
            }
            let bounds = bright(&frame(at, true));
            assert!(bounds.width() > 0.18 * size.x && bounds.height() > 0.04 * size.y, "{} on {size:?}: {bounds:?}", show.title);
            assert!(Rect::from_min_size(Pos2::ZERO, size).shrink(2.).contains_rect(bounds), "{} on {size:?}: {bounds:?}", show.title);
            let sung = frame(at, false);
            assert!(sung != frame(1.5, false), "{}", show.title);
            assert!(sung == frame(at, false), "{} on {size:?}", show.title);
        }
    }
}
