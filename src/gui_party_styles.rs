//! The styles of the party lyrics (`party_styles::Kind`): where each word stands at any moment of
//! the song, as a function of that moment alone, so a seek or a skip shows at once what belongs
//! there. Lengths are thousandths of the screen's height from its middle (x right, y down).

use super::draw::{circle, mix, rnd, rounded, smooth, spring, Blur, Canvas, Letter, Pose, STILL};
use super::type_::{text, Face, Text};
use crate::holo;
use crate::party_styles::{act, Act, Air, Backdrop, Exit, Kind, Look, Score, Stage, Type, Word};
use eframe::egui::{emath::Rot2, vec2, Color32, Painter, Pos2, Rect, Rgba, Vec2};
use std::f32::consts::FRAC_PI_2;

#[path = "gui_party_acts.rs"]
mod acts;
#[path = "gui_party_stack.rs"]
mod stack;
#[path = "gui_party_scenes.rs"]
mod scenes;
#[path = "gui_party_props.rs"]
mod props;
#[path = "gui_party_lines.rs"]
mod lines;
#[path = "gui_party_silver.rs"]
mod silver;
#[path = "gui_party_broad.rs"]
mod broad;
#[path = "gui_party_camera.rs"]
mod camera;
#[path = "gui_party_walls.rs"]
mod walls;
#[path = "gui_party_marker.rs"]
mod marker;
#[path = "gui_party_film.rs"]
mod film;
#[path = "gui_party_rounds.rs"]
mod rounds;
#[path = "gui_party_print.rs"]
mod print;
#[path = "gui_party_solid.rs"]
mod solid;
#[path = "gui_party_matter.rs"]
mod matter;
#[path = "gui_party_breaks.rs"]
mod breaks;
#[path = "gui_party_world.rs"]
pub(super) mod world;
pub(super) use world::{release, wear};
#[path = "gui_party_backdrops.rs"]
mod backdrops;
#[path = "gui_party_rock.rs"]
mod rock;
#[path = "gui_party_drawing.rs"]
mod drawing;
use drawing::Drawing;
pub(crate) use concert::{Deep, Placed};
#[path = "gui_party_concert.rs"]
mod concert;
// (The scene kit: the rest of the Focus playlist, each song a recipe of `party_scenes`.)
#[path = "gui_party_kit.rs"]
mod kit;
#[path = "gui_party_scenery.rs"]
mod scenery;
// (Back In Black's helmet: its visor, its verses and its chorus.)
#[path = "gui_party_iron.rs"]
mod iron;
// (The songs of Sir's Focus playlist with a show of their own, 2026-12-19: one module each.)
#[path = "gui_party_storm.rs"]
mod storm;
#[path = "gui_party_blast.rs"]
mod blast;
#[path = "gui_party_bell.rs"]
mod bell;
#[path = "gui_party_tiger.rs"]
mod tiger;
#[path = "gui_party_north.rs"]
mod north;
#[path = "gui_party_sleep.rs"]
mod sleep;
#[path = "gui_party_march.rs"]
mod march;
#[path = "gui_party_opera.rs"]
mod opera;
#[path = "party_projection.rs"]
mod projection;
#[path = "gui_party_rhapsody.rs"]
mod rhapsody;
#[path = "gui_party_verity.rs"]
mod verity;
#[path = "gui_party_jungle.rs"]
mod jungle;
#[path = "gui_party_room.rs"]
mod room;
#[path = "gui_party_pulse.rs"]
mod pulse;
#[path = "gui_party_wire.rs"]
mod wire;
#[path = "gui_party_agit.rs"]
mod agit;
#[path = "gui_party_frost.rs"]
mod frost;
#[path = "gui_party_lounge.rs"]
mod lounge;
#[path = "gui_party_disco.rs"]
mod disco;
// (Three songs made over from the scene kit, 2026-12-20: Juke Box Hero's marquee in an arena,
// Loser's comic over the rooftops, What I've Done's end credits.)
#[path = "gui_party_jukebox.rs"]
mod jukebox;
#[path = "gui_party_web.rs"]
mod web;
#[path = "gui_party_credits.rs"]
mod credits;

/// A moment of a song: its words and colours, where it is (s), how hard it kicks right now (0-1),
/// how loud each band of it is (0-1, low to high), whether words act out what they say, and what
/// stands while nothing is sung.
pub(super) struct Scene<'a> {
    pub score: &'a Score,
    pub look: &'a Look,
    pub t: f32,
    pub kick: f32,
    pub bands: &'a [f32],
    pub acts: bool,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: Option<&'a super::Sleeve>,
    pub status: &'a str,
}

/// What a style draws with, and the moment it draws.
pub(super) struct Cx<'a> {
    mid: Pos2,
    /// Half the screen (units), and how many points a unit has.
    half: Vec2,
    u: f32,
    score: &'a Score,
    look: &'a Look,
    /// Where the song is (s), and how hard it kicks right now (0-1).
    t: f32,
    kick: f32,
    bands: &'a [f32],
    acts: bool,
    /// The song's title (the world's opening shows it).
    title: &'a str,
    /// Everything fades with it (a phrase that nothing follows).
    fade: f32,
    /// How long the shutter is open (s): what moves is smeared over the way it goes meanwhile.
    shutter: f32,
    out: Canvas,
}

/// The shutter of most styles (s), and of those that turn all their words at once: they would
/// be smeared beyond reading.
const SHUTTER: f32 = 0.02;
const QUICK: f32 = 0.014;
/// The room a symbol takes beside its word (ems).
const SYMBOL: f32 = 1.0;

type Way = Box<dyn Fn(Vec2) -> Option<Vec2>>;

/// A word at one moment: the size of its type, the way its own points (in ems from the middle of
/// its capitals) go to the screen (None: behind the eye), its colour, how strongly it shows.
struct Stand {
    size: f32,
    way: Way,
    colour: Color32,
    alpha: f32,
}

/// What is drawn: the words, their face, and a symbol beside them (and whether at the right).
#[derive(Clone, Copy)]
struct Set<'a> {
    text: &'a str,
    face: Face,
    symbol: Option<(&'static str, bool)>,
    /// Never smeared by its motion.
    crisp: bool,
    /// Its letters come one after another from then on, each growing out of a dot.
    spell: Option<f32>,
    /// Its letters fall into place one after another from then on, and jump once as they land.
    falls: Option<f32>,
    /// The colour of the plate it is written on.
    on: Option<Color32>,
    /// Which word of the song it is: it does what that word says (`acts`).
    own: Option<usize>,
}

impl Set<'_> {
    /// Words that are none of the song's.
    fn plain(text: &str, face: Face) -> Set<'_> {
        Set { text, face, symbol: None, crisp: false, spell: None, falls: None, on: None, own: None }
    }
}

/// Standing flat, turned by `turn`.
fn flat(at: Vec2, size: f32, turn: f32) -> Way {
    let turn = Rot2::from_angle(turn);
    Box::new(move |v| Some(at + turn * (v * size)))
}

/// Through a lens over the whole screen (`half` of it), `strong`: the middle swells, the edges
/// draw in, and what stands above or below the middle fans out towards it.
fn lens(way: Way, half: Vec2, strong: f32) -> Way {
    if strong < 0.005 {
        return way;
    }
    Box::new(move |v| way(v).map(|q| q / (1.0 + strong * (q / half).length_sq()).sqrt()))
}

/// How many words have come by `t`, counted from word `from`: the place of the last one while it
/// rests, between two as one glides in (a spring of `response` seconds).
fn flow(words: &[Word], t: f32, from: usize, response: f32) -> f32 {
    let begun = words.partition_point(|w| w.from <= t);
    let start = from.max(begun.saturating_sub(8));
    start as f32 - 1.0 + (start..begun).map(|j| spring(t - words[j].from, response, 0.83)).sum::<f32>()
}

/// Between `keys`, one for each slot from `first` on.
fn along(s: f32, first: f32, keys: &[f32]) -> f32 {
    let x = (s - first).clamp(0.0, (keys.len() - 1) as f32);
    let k = (x as usize).min(keys.len() - 2);
    mix(keys[k], keys[k + 1], x - k as f32)
}

/// Where a point of a room (right, down, away) is seen by an eye `far` before its middle, the
/// room turned about its upright and its far side tipped up (`[turn, tip]`), and how many times
/// as large it looks there. None: behind the eye, or right before it.
fn seen([x, y, z]: [f32; 3], [turn, tip]: [f32; 2], far: f32) -> Option<(Vec2, f32)> {
    let (sin, cos) = turn.sin_cos();
    let (x, z) = (x * cos - z * sin, x * sin + z * cos);
    let (sin, cos) = tip.sin_cos();
    let (y, z) = (y * cos - z * sin, y * sin + z * cos);
    let near = far / (far + z);
    (z > -0.82 * far).then(|| (vec2(x, y) * near, near))
}

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// What gives each letter of a line the colour its word names, the others that of the line.
fn dyes(hues: Vec<(f32, f32, Color32)>, ink: Color32) -> Option<Box<dyn Fn(Vec2) -> Color32>> {
    let ink = Color32::from(Rgba::from(ink) * (1.0 / Rgba::from(ink).a().max(0.004)));
    (!hues.is_empty()).then(|| Box::new(move |v: Vec2| hues.iter().find(|(from, to, _)| (*from..*to).contains(&v.x)).map_or(ink, |hue| hue.2)) as _)
}

impl<'a> Cx<'a> {
    fn face(&self) -> Face {
        match self.look.letters {
            Type::Heavy => Face::Heavy,
            Type::Bold => Face::Bold,
            Type::Serif => Face::Serif,
            Type::Wide => Face::Wide,
            Type::Narrow => Face::Narrow,
            Type::Retro => Face::Retro,
            Type::Marker => Face::Marker,
            Type::Brush => Face::Brush,
            Type::Sign => Face::Sign,
        }
    }

    /// A word's symbol: none where its effect draws the thing itself.
    fn symbol(&self, w: &Word) -> Option<&'static str> {
        w.symbol.filter(|_| !(self.acts && w.act.is_some_and(|act| act > Act::Sleep)))
    }

    /// A word of the song, with its symbol where the style shows them.
    fn word(&self, j: usize, symbols: bool) -> Set<'a> {
        let w = &self.score.words[j];
        Set { symbol: self.symbol(w).filter(|_| symbols).map(|s| (s, rnd(j, 3) < 0.5)), own: Some(j), ..Set::plain(&w.text, self.face()) }
    }

    /// Word `j` as what does what it says (`Set::own`), where its letters are fixed to something
    /// and may not come from elsewhere.
    fn fixed(&self, j: usize) -> Option<usize> {
        Some(j).filter(|j| !matches!(self.score.words[*j].act, Some(Act::Fall | Act::Rise | Act::Spin)))
    }

    /// The same where a picture about the word would be half a one: under water, in dust.
    fn bare(&self, j: usize) -> Option<usize> {
        self.fixed(j).filter(|j| self.score.words[*j].act.is_none_or(|act| act <= Act::Sleep || matches!(act, Act::Colour(..))))
    }

    /// The words about the one being sung: none from before this style came or before a break.
    fn near(&self, before: usize, after: usize) -> std::ops::Range<usize> {
        let (words, phrases) = (&self.score.words, &self.score.phrases);
        let word = words.partition_point(|w| w.from <= self.t).saturating_sub(1);
        // (Where they come faster than the eye goes on, those before them are still on their way out.)
        let then = words.partition_point(|w| w.from <= self.t - 0.45).saturating_sub(1).max(word.saturating_sub(6));
        let mut start = if before > 0 { then.saturating_sub(before) } else { word };
        for phrase in (1..=words.get(word).map_or(0, |w| w.phrase)).rev() {
            let (last, now) = (&phrases[phrase - 1], &phrases[phrase]);
            if now.first <= start {
                break;
            }
            if last.kind != now.kind || now.from - last.until > 0.01 {
                start = now.first;
                break;
            }
        }
        start..(word + after + 1).min(words.len())
    }

    /// How loud the music is at `x` of its bands (0 the lowest, 1 the highest); never quite still.
    fn loud(&self, x: f32) -> f32 {
        let rest = 0.05 + 0.04 * (self.t * 2.3 + x * 21.0).sin();
        let Some(last) = self.bands.len().checked_sub(1).filter(|n| *n > 0) else { return rest };
        let x = x.clamp(0.0, 1.0) * last as f32;
        let k = (x as usize).min(last - 1);
        mix(self.bands[k], self.bands[k + 1], smooth(x - k as f32)).max(rest)
    }

    /// The sung word of a phrase and the `before` ones before it there.
    fn own(&self, phrase: usize, before: usize) -> std::ops::Range<usize> {
        let near = self.near(before, 0);
        near.start.max(self.score.phrases[phrase].first)..near.end
    }

    fn on(&self, v: Vec2) -> Pos2 {
        self.mid + v * self.u
    }

    /// A symbol by itself.
    fn sign(&self, symbol: &'static str) -> Set<'static> {
        Set { crisp: true, ..Set::plain(symbol, Face::Symbols) }
    }

    /// Draws a word letter by letter (`Canvas::spell`, in units): where each stands, its size, how
    /// it is turned, its colour and how strongly it shows. `own`: which word of the song it is.
    fn spell(&mut self, own: Option<usize>, text: &Text, place: &dyn Fn(Letter, Vec2) -> Option<(Vec2, f32, f32, Color32, f32)>) {
        let (mid, u, fade, paper) = (self.mid, self.u, self.fade, self.bright());
        let n = text.letters.len();
        let middle = Letter { i: n / 2, n };
        let doing = own.filter(|_| self.acts).and_then(|j| Some((place(middle, Vec2::ZERO)?, j))).and_then(|((_, size, _, colour, alpha), j)| acts::Doing::of(self.score, self.look, j, self.t, text, colour).map(|d| (d.fitted(|v| Some(place(middle, v)?.0), self.half), size * u, alpha.clamp(0.0, 1.0) * fade)));
        let Some((d, em, alpha)) = doing else {
            return self.out.spell(text, &|l, at| place(l, at).map(|(to, size, turn, colour, alpha)| (mid + to * u, size * u, Pose { turn, ..STILL }, holo::a(colour, alpha.clamp(0.0, 1.0) * fade))));
        };
        let whole = d.whole();
        let grown = (whole(vec2(1.0, 0.0)) - whole(Vec2::ZERO)).length();
        let on = |v: Vec2| place(middle, whole(v)).map(|p| mid + p.0 * u);
        let each = |l: Letter, at: Vec2| d.pose(l, at.x);
        d.about(&mut acts::Pen { out: &mut self.out, on: &on, em, alpha, paper, each: &each }, text, true);
        let mark = self.out.mark();
        self.out.shade = d.shade(text);
        self.out.spell(text, &|l, at| {
            let p = d.pose(l, at.x)?;
            let (to, size, turn, colour, alpha) = place(l, whole(at + p.by))?;
            Some((mid + to * u, size * u * p.grown * grown, Pose { turn: turn + p.turn, ..p }, holo::a(colour, (alpha * p.alpha).clamp(0.0, 1.0) * fade)))
        });
        self.out.shade = None;
        d.cut(&mut self.out, mark, em, &on);
        d.about(&mut acts::Pen { out: &mut self.out, on: &on, em, alpha, paper, each: &each }, text, false);
    }

    /// The colours of a sheet of paper (or of a dark screen at night) and of what is written on it.
    fn sheet(&self) -> (Color32, Color32) {
        let ground = rgb(self.look.ground);
        if self.bright() { (Color32::WHITE, Color32::BLACK) } else { (holo::mix(ground, Color32::WHITE, 0.13), Color32::from_gray(238)) }
    }

    fn bright(&self) -> bool {
        self.look.ground.iter().map(|c| u32::from(*c)).sum::<u32>() > 380
    }

    /// A line of type: its left end, middle or right end (`align` 0, 0.5, 1) at `at`, `size` large,
    /// stretched sideways and turned. Says how wide it is.
    fn line(&mut self, face: Face, words: &str, at: Vec2, [size, stretch, turn, align]: [f32; 4], colour: Color32) -> f32 {
        let (wide, turn, mid, u) = (text(face, words).width, Rot2::from_angle(turn), self.mid, self.u);
        self.hued(face, words, size * u, holo::a(colour, self.fade), &|v| Some(mid + (at + turn * vec2((v.x + (0.5 - align) * wide) * size * stretch, v.y * size)) * u));
        wide * size * stretch
    }

    /// Words no effect belongs to: where one names a colour, it glows in it.
    fn hued(&mut self, face: Face, words: &str, size: f32, colour: Color32, onto: &dyn Fn(Vec2) -> Option<Pos2>) {
        if colour.a() == 0 {
            return;
        }
        let (line, hues) = (text(face, words), self.hues(face, words, colour));
        // (What is out of focus is drawn coarser.)
        let blur = if self.out.soft > 0.0 { Blur::Few } else { Blur::None };
        for (from, to, own) in hues.iter().filter(|_| blur == Blur::None) {
            let mark = self.out.mark();
            // (A soft glow of its colour, not a patch of light that reads as a box.)
            self.out.word(&line, size, holo::a(*own, 0.45 * colour.a() as f32 / 255.0), blur, &|_, at| (*from..*to).contains(&at.x).then_some(STILL), onto);
            self.out.soften(mark, 0.3 * size);
        }
        self.out.shade = dyes(hues, colour);
        self.out.word(&line, size, colour, blur, &|_, _| Some(STILL), onto);
        self.out.shade = None;
    }

    /// The colours that are named in a line, and from where to where in it (ems from its middle).
    fn hues(&self, face: Face, words: &str, ink: Color32) -> Vec<(f32, f32, Color32)> {
        words.split(' ').filter_map(|word| {
            let own = self.named(word, ink)?;
            let from = word.as_ptr() as usize - words.as_ptr() as usize;
            let x = |to: usize| text(face, &words[..to]).width - text(face, words).width / 2.0;
            // (With half the blank at each side, for what a letter sticks out.)
            Some((x(from) - 0.1, x(from + word.len()) + 0.1, own))
        }).collect()
    }

    /// The colour a word names, as it is read where others are written in `ink`.
    fn named(&self, word: &str, ink: Color32) -> Option<Color32> {
        let Some(Act::Colour(r, g, b)) = act(word).filter(|_| self.acts) else { return None };
        let (own, ink) = (Color32::from_rgb(r, g, b), Rgba::from(ink));
        // (How bright the ink is says what it stands on: on a dark ground only nearly black ink
        // stands on paper; a deep red there is still light, and "black" in it must not go black.)
        if ink.intensity() > if self.bright() { 0.6 } else { 0.1 } * ink.a() {
            return Some(own).filter(|own| holo::contrast(*own, Color32::BLACK) > 2.5);
        }
        (0..8).map(|k| holo::mix(own, Color32::BLACK, 0.1 * k as f32)).find(|own| holo::contrast(*own, Color32::WHITE) > 2.8)
    }

    /// As `line`, for word `j` of the song, which does what it says.
    fn said_line(&mut self, j: usize, face: Face, at: Vec2, [size, stretch, turn, align]: [f32; 4], colour: Color32, alpha: f32) {
        let words = &self.score.words[j].text;
        let (turn, wide) = (Rot2::from_angle(turn), text(face, words).width);
        let way = Box::new(move |v: Vec2| Some(at + turn * vec2((v.x + (0.5 - align) * wide) * size * stretch, v.y * size)));
        self.stamp(&Set { own: Some(j), ..Set::plain(words, face) }, Stand { size, way, colour, alpha }, 1.0, Blur::None);
    }

    /// Draws something out of focus by `radius`.
    fn blurred(&mut self, radius: f32, draw: impl FnOnce(&mut Self)) {
        let mark = self.out.mark();
        self.out.soft = radius * self.u * 0.6;
        draw(self);
        self.out.soft = 0.0;
        self.out.soften(mark, radius * self.u);
    }

    /// What is typed of the words `from..to` by now.
    fn typed(&self, words: std::ops::Range<usize>) -> String {
        let mut line = String::new();
        for w in self.score.words[words].iter().take_while(|w| w.from <= self.t) {
            let n = w.text.chars().count() as f32;
            let come = (self.t - w.from) / (w.to - w.from).clamp(0.04, 0.045 * n + 0.02);
            line.push_str(if line.is_empty() { "" } else { " " });
            line.extend(w.text.chars().take((n * come).ceil() as usize));
        }
        line
    }

    /// Draws a whole picture as an eye sees it that went along `eye` while the shutter was open.
    fn swept(&mut self, eye: &dyn Fn(f32) -> Vec2, draw: &dyn Fn(&mut Self, Vec2)) {
        let (now, mark) = (eye(self.t), self.out.mark());
        let moved = (now - eye(self.t - self.shutter)).length();
        // (What has just left the screen still has its trail on it.)
        let seen = self.out.seen;
        self.out.seen = seen.expand(moved * self.u);
        draw(self, now);
        self.out.seen = seen;
        if moved >= 5.0 {
            let n = (moved * self.u / self.out.pixel() / 3.0).clamp(4.0, 60.0) as usize;
            let way: Vec<Vec2> = (0..n).rev().map(|k| (now - eye(self.t - self.shutter * k as f32 / (n - 1) as f32)) * self.u).collect();
            self.out.smear(mark, &way);
        }
    }

    /// The words `from..to` with blanks between.
    fn said(&self, words: std::ops::Range<usize>) -> String {
        self.score.words[words].iter().map(|w| &*w.text).collect::<Vec<_>>().join(" ")
    }

    /// Fills the whole screen.
    fn ground(&mut self, colour: Color32) {
        let (mid, half, u) = (self.mid, self.half, self.u);
        self.out.net(2, 2, &|x, y| (mid + vec2((x * 2.0 - 1.0) * half.x, (y * 2.0 - 1.0) * half.y) * u, colour));
    }

    /// How far word `j` is held right now (0-1): while it is, the others step back.
    fn held(&self, j: usize) -> f32 {
        let w = &self.score.words[j];
        smooth((self.t - w.from - 0.1) / 0.12) * (1.0 - smooth((self.t - w.to + 0.06) / 0.12))
    }

    /// A box with round corners, turned about its middle.
    fn slab(&mut self, at: Vec2, size: Vec2, [radius, turn]: [f32; 2], colour: Color32) {
        let turned = Rot2::from_angle(turn);
        let ring: Vec<Pos2> = rounded(Pos2::ZERO, size, radius).iter().map(|v| self.on(at + turned * v.to_vec2())).collect();
        self.out.fill(&ring, holo::a(colour, self.fade));
    }

    /// How wide it stands, in ems.
    fn wide(&self, set: &Set) -> f32 {
        text(set.face, set.text).width + set.symbol.map_or(0.0, |_| 1.25)
    }

    /// `size`, or less where it would be wider than `limit`.
    fn fit(&self, set: &Set, size: f32, limit: f32) -> f32 {
        size.min(limit / self.wide(set).max(0.1))
    }

    /// Draws it where `place` says it stands; where it moves, at each place it was while the
    /// shutter was open.
    fn show(&mut self, set: &Set, place: impl Fn(f32) -> Option<Stand>) {
        let Some(now) = place(self.t) else { return };
        let half = self.wide(set) / 2.0;
        let moved = place(self.t - self.shutter).map_or(0.0, |before| {
            [vec2(-half, 0.0), vec2(half, 0.3), vec2(0.0, -0.3)].into_iter().filter_map(|v| Some(((now.way)(v)? - (before.way)(v)?).length())).fold(0.0, f32::max)
        });
        if moved < 3.0 || set.crisp {
            return self.stamp(set, now, 1.0, Blur::None);
        }
        // (So close that nobody sees them one by one, each strong enough to be drawn evenly.)
        let n = (moved * self.u / self.out.pixel() / 2.6).clamp(4.0, 60.0) as usize;
        let (share, blur) = (1.0 - 0.03f32.powf(1.0 / n as f32), if n > 12 { Blur::Many } else { Blur::Few });
        for k in (0..n).rev() {
            if let Some(s) = place(self.t - self.shutter * k as f32 / (n - 1) as f32) {
                self.stamp(set, s, share, if k > 0 { blur } else { Blur::None });
            }
        }
    }

    /// (`share`: how much of it this one of several copies gives; only the last of them, which is
    /// not `blur`red, has about it what its word does.)
    fn stamp(&mut self, set: &Set, s: Stand, share: f32, blur: Blur) {
        self.stamp_with(set, s, share, blur, |_, _, _| {});
    }

    /// What word `own` of the song does while it is sung (`acts`), written in these letters and standing `way`.
    fn doing(&self, own: Option<usize>, words: &Text, ink: Color32, way: &dyn Fn(Vec2) -> Option<Vec2>) -> Option<acts::Doing> {
        let doing = own.filter(|_| self.acts).and_then(|j| acts::Doing::of(self.score, self.look, j, self.t, words, ink));
        doing.map(|d| d.fitted(way, self.half))
    }

    /// The backing shares the letters' movement, including a held note or a repeated word.
    fn stamp_with(&mut self, set: &Set, s: Stand, share: f32, blur: Blur,
        behind: impl FnOnce(&mut Canvas, &dyn Fn(Letter, Vec2) -> Option<Pose>, &dyn Fn(Vec2) -> Option<Pos2>)) {
        let alpha = s.alpha * share * self.fade;
        if alpha < 0.004 || s.size < 1.0 {
            return;
        }
        let (mid, u, size, colour, paper) = (self.mid, self.u, s.size * self.u, holo::a(s.colour, alpha), self.bright());
        let words = text(set.face, set.text);
        let side = set.symbol.map_or(0.0, |(_, right)| if right { -SYMBOL / 2.0 } else { SYMBOL / 2.0 });
        let doing = self.doing(set.own, &words, s.colour, &s.way).map(|d| set.on.map_or(d, |plate| d.on(plate)));
        let whole = doing.map(|d| d.whole());
        let on = |v: Vec2| (s.way)(whole.as_ref().map_or(v, |whole| whole(v)) + vec2(side, 0.0)).map(|q| mid + q * u);

        // (Spelled, the letters come one after another, and what is there stays in the middle.)
        let since = set.spell.map_or(f32::MAX, |from| (self.t - from) / 0.028);
        let each = |l: Letter, at: Vec2| {
            let missing = (1.0 - since / l.n as f32).clamp(0.0, 1.0);
            let own = doing.map_or(Some(STILL), |d| d.pose(l, at.x)).filter(|_| since > l.i as f32)?;
            let own = match set.falls.map(|from| (self.t - from + 0.05) / 0.11 - 0.08 * l.i as f32) {
                Some(q) if q <= 0.0 => return None,
                Some(q) => Pose { by: own.by - vec2(0.0, if q < 1.0 { 2.4 * (1.0 - q * q) } else { 0.2 * (std::f32::consts::PI * ((q - 1.0) / 0.9).min(1.0)).sin() }), turn: own.turn + 0.5 * (rnd(l.i + l.n * 7, 60) - 0.5) * (1.0 - q).max(0.0), ..own },
                None => own,
            };
            Some(Pose { grown: own.grown * mix(0.2, 1.0, smooth((since - l.i as f32) / 2.2)), by: own.by + vec2(words.width * missing / 2.0, 0.0), ..own })
        };
        behind(&mut self.out, &each, &on);
        let acting = doing.filter(|_| blur == Blur::None);
        if let Some(d) = acting {
            d.about(&mut acts::Pen { out: &mut self.out, on: &on, em: size, alpha: s.alpha * self.fade, paper, each: &each }, &words, true);
        }
        let mark = self.out.mark();
        // (Two words that are one picture, as in Warp, are nobody's own.)
        self.out.shade = if set.own.is_none() && set.crisp { dyes(self.hues(set.face, set.text, colour), colour) } else { doing.and_then(|d| d.shade(&words)) };
        self.out.word(&words, size, colour, blur, &each, &on);
        self.out.shade = None;
        if let Some(d) = acting {
            d.cut(&mut self.out, mark, size, &on);
            d.about(&mut acts::Pen { out: &mut self.out, on: &on, em: size, alpha: s.alpha * self.fade, paper, each: &each }, &words, false);
        }
        if let Some((symbol, right)) = set.symbol {
            let off = (words.width / 2.0 + SYMBOL / 2.0 + 0.06) * if right { 1.0 } else { -1.0 };
            self.out.word(&text(Face::Symbols, symbol), size * 0.7, colour, blur, &|_, _| Some(STILL), &|v| on(v * 0.7 + vec2(off, 0.0)));
        }
    }
}

/// Words as a block at most `wide` and `high`, each line as wide as the block but at most a quarter
/// larger than the smallest (a lone short word is no headline): which words make each line, how
/// large it is, where its middle is (down from the block's). The lines are `lead` of their size apart.
fn block(face: Face, words: &[&str], wide: f32, high: f32, lead: f32) -> Vec<(std::ops::Range<usize>, f32, f32)> {
    let mut best = (0.0, Vec::new());
    // (Every way to cut them into lines, seven words at most.)
    for cuts in 0..1usize << words.len().saturating_sub(1).min(6) {
        let mut lines: Vec<(std::ops::Range<usize>, f32, f32)> = Vec::new();
        for i in 0..words.len() {
            match lines.last_mut() {
                Some(line) if cuts >> (i - 1) & 1 == 0 => line.0.end = i + 1,
                _ => lines.push((i..i + 1, 0.0, 0.0)),
            }
        }
        let widths: Vec<f32> = lines.iter().map(|l| text(face, &words[l.0.clone()].join(" ")).width.max(0.3)).collect();
        let least = widths.iter().map(|w| wide / w).fold(f32::INFINITY, f32::min);
        let sizes: Vec<f32> = widths.iter().map(|w| (wide / w).min(1.25 * least)).collect();
        let sum: f32 = sizes.iter().map(|s| s * lead).sum();
        let scale = (high / sum).min(1.0);
        let (mut y, mut ink) = (-sum * scale / 2.0, 0.0);
        for ((line, width), size) in lines.iter_mut().zip(&widths).zip(&sizes) {
            line.1 = size * scale;
            line.2 = y + line.1 * lead / 2.0;
            y += line.1 * lead;
            ink += line.1 * line.1 * width;
        }
        if ink > best.0 {
            best = (ink, lines);
        }
    }
    best.1
}

/// An outline with points close enough to bend with what carries it.
fn dense(points: &[Pos2]) -> Vec<Pos2> {
    let next = |i: usize| points[(i + 1) % points.len()];
    points.iter().enumerate().flat_map(|(i, p)| { let n = (p.distance(next(i)) / 0.25).ceil().max(1.0) as usize; (0..n).map(move |k| *p + (next(i) - *p) * (k as f32 / n as f32)) }).collect()
}

/// How long a style takes to make way for the next one (s).
const LEAVES: f32 = 0.24;

/// The half height of a cinema's picture between its black bars, for a screen of `half` (in any
/// measure): 2.39 times as wide as it is high; a tall screen keeps thin bars (a tenth each) rather
/// than a strip of picture.
pub(super) fn picture(half: Vec2) -> f32 {
    (half.x / 2.39).max(if half.x < half.y { 0.8 * half.y } else { 0.0 }).min(half.y)
}

/// Keep each composition's wrapping and scale, centred on its monitor. Only two share the stage
/// with the words: the bell, beside them on a wide screen and below them on a tall one, and the
/// chess board under them.
fn stage(r: Rect, stage: Stage) -> Rect {
    let (w, h, tall) = (r.width(), r.height(), r.width() < r.height());
    let size = match stage {
        Stage::Whole => return r,
        Stage::Column | Stage::Belfry if tall => vec2(0.88 * w, 0.5 * h),
        Stage::Column | Stage::Belfry => vec2(0.53 * w, 0.84 * h),
        Stage::Band => vec2(0.88 * w, if tall { 0.43 } else { 0.49 } * h),
        Stage::Concert(set) => concert::stage(r.size(), set),
        Stage::Cinema => vec2(0.9 * w, 1.72 * picture(r.size() / 2.0)),
    };
    let mut at = r.center();
    if stage == Stage::Belfry {
        at += if tall { vec2(0.0, -0.19 * h) } else { vec2(-0.185 * w, 0.0) };
    }
    if stage == Stage::Concert(crate::party_styles::Concert::Gambit) {
        at.y -= 0.34 * h;
    }
    Rect::from_center_size(at, size)
}

#[test]
fn party_lyrics_centre_each_show_but_the_bell_and_the_board() {
    use crate::{party_genres, party_scenes, party_shows};
    for (w, h) in [(2560.0, 1440.0), (3440.0, 1440.0), (1080.0, 1920.0), (900.0, 900.0)] {
        let screen = Rect::from_min_size(Pos2::new(-1740.0, 62.0), vec2(w, h));
        let scenes = party_scenes::songs().chain(&party_genres::SONGS).map(|s| &s.show);
        for show in party_shows::SHOWS.iter().chain(scenes) {
            let words = stage(screen, show.stage);
            assert!(screen.contains_rect(words) && words.is_positive(), "{}", show.title);
            if show.title == "hellsbells" {
                assert!(if w < h { words.center().y < screen.center().y } else { words.center().x < screen.center().x });
            } else if show.title == "rookb1" {
                assert!((words.center().x - screen.center().x).abs() < 0.01 && words.bottom() < screen.center().y);
            } else {
                assert!(words.center().distance(screen.center()) < 0.01, "{} on {w}×{h}", show.title);
            }
        }
    }
}

/// A phrase stays until the next one arrives. Across a break it fades in its last quarter second.
fn opacity(score: &Score, phrase: usize, t: f32) -> f32 {
    let p = &score.phrases[phrase];
    if score.phrases.get(phrase + 1).is_some_and(|n| n.from - p.until < 0.01) || score.film {
        1.0
    } else {
        smooth((p.until - t) / 0.25)
    }
}

/// Draws a moment of a song: its words in the style of their phrase, or, between phrases, what
/// waits (`breaks::card`). As one style follows another, the words of the last go out behind the
/// first of the next: past the eye, back into the dark, aside, or down, as the song has it.
pub(super) fn paint(p: &Painter, r: Rect, s: &Scene, background: impl FnOnce()) {
    if !r.is_positive() {
        return;
    }
    // The full page is opaque right to the edges. Save the glow, grain, backdrop and
    // departing words underneath it only while none of them can show through.
    let at = s.score.at(s.t);
    if s.score.stage == Stage::Whole && at.is_some_and(|(i, _)| s.score.phrases[i].kind == Kind::Highlighter && opacity(s.score, i, s.t) == 1.0) {
        moment(p, r, s, s.t, None);
        return;
    }
    if !matches!(s.score.backdrop, Some(Backdrop::Concert(_))) {
        background();
    }
    // (What stands behind a song's whole show, under its words and between them alike.)
    if let Some(backdrop) = s.score.backdrop {
        let u = (r.height() / 1000.0).min(r.width() / 1150.0).max(1e-3);
        let mut cx = Cx { mid: r.center(), half: r.size() / 2.0 / u, u, score: s.score, look: s.look, t: s.t, kick: s.kick, bands: s.bands, acts: false, title: s.title, fade: 1.0, shutter: SHUTTER, out: Canvas::new(p) };
        if let Some(album) = s.album {
            concert::sleeve(&mut cx, album);
        } else {
            backdrops::paint(&mut cx, backdrop);
        }
        cx.out.paint(p);
    }
    if s.score.backdrop.is_some_and(Backdrop::continuous) {
        // Use the song's camera across line changes and instrumental passages.
        if at.is_some() {
            moment(p, r, s, s.t, None);
        }
        return;
    }
    if let Some((phrase, _)) = at.filter(|(phrase, _)| *phrase > 0) {
        let (last, now) = (&s.score.phrases[phrase - 1], &s.score.phrases[phrase]);
        let gone = (s.t - now.from) / LEAVES;
        if gone < 1.0 && last.kind != now.kind && now.from - last.until < 0.01 {
            let way = match s.score.exit {
                Exit::Any => rnd(phrase, 8),
                Exit::Closer => 0.1,
                Exit::Back => 0.35,
                Exit::Slide => if phrase % 2 == 0 { 0.55 } else { 0.65 },
                Exit::Drop => 0.85,
                Exit::Fade => 1.0,
            };
            moment(p, r, s, now.from - 1e-3, Some((gone, way)));
        }
    }
    // (Where a word stands alone, the one before it stays until it is seen.)
    if let Some((phrase, word)) = at {
        let (now, from) = (&s.score.phrases[phrase], s.score.words[word].from);
        let gone = (s.t - from) / 0.09;
        let alone = matches!(now.kind, Kind::Prism | Kind::Echo | Kind::Elastic | Kind::Recoil | Kind::Mosaic | Kind::Typeset | Kind::Clippings);
        if gone < 1.0 && alone && (word > now.first || phrase > 0 && s.score.phrases[phrase - 1].kind == now.kind && now.from - s.score.phrases[phrase - 1].until < 0.01) {
            moment(p, r, s, from - 1e-3, Some((gone, 1.0)));
        }
    }
    moment(p, r, s, s.t, None);
}

/// How near the eye is to a style: those whose words would be too small to read across a room.
fn nearness(kind: Kind) -> f32 {
    match kind {
        Kind::Typeset => 1.75,
        Kind::Prism | Kind::Storyboard | Kind::Clippings => 1.45,
        Kind::Echo | Kind::Iris | Kind::Script | Kind::Flex | Kind::Recoil => 1.3,
        Kind::Elastic | Kind::Scatter | Kind::Portal | Kind::Rush | Kind::Torque => 1.18,
        Kind::NeonSign | Kind::Blocks => 1.14,
        _ => 1.0,
    }
}

/// The moment `t` by itself; `leaving`: how far it has gone out (0-1), and by which way (under 1;
/// 1: it only fades).
fn moment(p: &Painter, r: Rect, s: &Scene, t: f32, leaving: Option<(f32, f32)>) {
    let whole = (r.height() / 1000.0).min(r.width() / 1150.0);
    let (score, at, r) = (s.score, s.score.at(t), stage(r, s.score.stage));
    let phrase = at.map(|(phrase, _)| &score.phrases[phrase]);
    // (A narrow monitor gets larger words than its height alone would give; words on a part of the
    // screen keep most of the size they have on the whole of it.)
    let u = (r.height() / 1000.0).min(r.width() / 1150.0).max(0.62 * whole).max(1e-3) * phrase.map_or(1.0, |p| nearness(p.kind));
    let mut look = *s.look;
    if let Some(p) = phrase {
        look.letters = p.letters.unwrap_or(look.letters);
        if p.swapped {
            std::mem::swap(&mut look.sung, &mut look.past);
        }
    }
    let mut cx = Cx { mid: r.center(), half: r.size() / 2.0 / u, u, score, look: &look, t, kick: s.kick, bands: s.bands, acts: s.acts, title: s.title, fade: 1.0, shutter: SHUTTER, out: Canvas::new(p) };
    match at {
        Some((phrase, _)) => {
            cx.fade = opacity(score, phrase, t);
            if let Some((gone, _)) = leaving {
                cx.fade *= (1.0 - gone).powi(2);
            }
            match score.phrases[phrase].kind {
                Kind::Aria | Kind::Constellation if score.backdrop == Some(Backdrop::Rhapsody) => rhapsody::sing(&mut cx, phrase),
                Kind::Vinyl | Kind::Hinge if score.backdrop == Some(Backdrop::Verity) => verity::sing(&mut cx, phrase),
                Kind::Reel => reel(&mut cx),
                Kind::FisheyeVisual => fisheye_visual(&mut cx),
                Kind::Ship => ship(&mut cx),
                Kind::Fisheye => fisheye(&mut cx),
                Kind::Torque => torque(&mut cx, phrase),
                Kind::Warp => warp(&mut cx, phrase),
                Kind::Visual => visual(&mut cx, phrase),
                Kind::Prism => stack::prism(&mut cx, phrase),
                Kind::Echo => stack::echo(&mut cx, phrase),
                Kind::Elastic => stack::elastic(&mut cx, phrase),
                Kind::Scatter => stack::scatter(&mut cx, phrase),
                Kind::Portal => stack::portal(&mut cx, phrase),
                Kind::Rush => stack::rush(&mut cx, phrase),
                Kind::Mosaic => scenes::mosaic(&mut cx, phrase),
                Kind::Slant => scenes::slant(&mut cx, phrase),
                Kind::Recoil => scenes::recoil(&mut cx, phrase),
                Kind::Constellation => props::constellation(&mut cx, phrase),
                Kind::Clippings => props::clippings(&mut cx, phrase),
                Kind::Storyboard => props::storyboard(&mut cx, phrase),
                Kind::Glide => lines::glide(&mut cx, phrase),
                Kind::Script => lines::script(&mut cx, phrase),
                Kind::SilverType => silver::silver_type(&mut cx, phrase),
                Kind::Iris => silver::iris(&mut cx, phrase),
                Kind::Flex => broad::flex(&mut cx, phrase),
                Kind::Broadside => broad::broadside(&mut cx, phrase),
                Kind::Stomp => camera::stomp(&mut cx, phrase),
                Kind::FollowFocus => camera::follow_focus(&mut cx, phrase),
                Kind::Hinge => walls::hinge(&mut cx, phrase),
                Kind::Typeset => walls::typeset(&mut cx, phrase),
                Kind::Highlighter => marker::highlighter(&mut cx, phrase),
                Kind::Cutscene => film::cutscene(&mut cx, phrase),
                Kind::Orbit => rounds::orbit(&mut cx, phrase),
                Kind::Tunnel => rounds::tunnel(&mut cx, phrase),
                Kind::Spiral => rounds::spiral(&mut cx, phrase),
                Kind::Kaleidoscope => rounds::kaleidoscope(&mut cx, phrase),
                Kind::Ticker => print::ticker(&mut cx, phrase),
                Kind::Ribbons => print::ribbons(&mut cx, phrase),
                Kind::Poster => print::poster(&mut cx, phrase),
                Kind::Stickers => print::stickers(&mut cx, phrase),
                Kind::Blocks => solid::blocks(&mut cx, phrase),
                Kind::Tumble => solid::tumble(&mut cx, phrase),
                Kind::Tide => matter::tide(&mut cx, phrase),
                Kind::Stardust => matter::stardust(&mut cx, phrase),
                Kind::Swing => matter::swing(&mut cx, phrase),
                Kind::NeonSign => matter::neon_sign(&mut cx, phrase),
                Kind::Equaliser => matter::equaliser(&mut cx, phrase),
                Kind::World => world::line(&mut cx, phrase),
                Kind::Forge => rock::forge(&mut cx, phrase),
                Kind::Vinyl => rock::vinyl(&mut cx, phrase),
                Kind::Brushwork => rock::brushwork(&mut cx, phrase),
                Kind::Pow => rock::pow(&mut cx, phrase),
                Kind::Deal => rock::deal(&mut cx, phrase),
                Kind::Slam => rock::slam(&mut cx, phrase),
                Kind::Visor => iron::visor(&mut cx, phrase),
                Kind::Repulsor => iron::repulsor(&mut cx, phrase),
                Kind::Bolt => storm::bolt(&mut cx, phrase),
                Kind::Fuse => blast::fuse(&mut cx, phrase),
                Kind::Toll => bell::toll(&mut cx, phrase),
                Kind::Claw => tiger::claw(&mut cx, phrase),
                Kind::Runes => north::runes(&mut cx, phrase),
                Kind::Sand => sleep::sand(&mut cx, phrase),
                Kind::March => march::march(&mut cx, phrase),
                Kind::Aria => opera::aria(&mut cx, phrase),
                Kind::Vines => jungle::vines(&mut cx, phrase),
                Kind::Floor => room::floor(&mut cx, phrase),
                Kind::Pulse => pulse::pulse(&mut cx, phrase),
                Kind::Polygon => wire::polygon(&mut cx, phrase),
                Kind::Diagonal => agit::diagonal(&mut cx, phrase),
                Kind::Frost => frost::frost(&mut cx, phrase),
                Kind::Spotlight => lounge::spotlight(&mut cx, phrase),
                Kind::Mirrorball => disco::mirrorball(&mut cx, phrase),
                Kind::Marquee => jukebox::marquee(&mut cx, phrase),
                Kind::Comic => web::comic(&mut cx, phrase),
                Kind::Credits => credits::credits(&mut cx, phrase),
                Kind::Concert(set) => concert::sing(&mut cx, phrase, set),
            }
        }
        None if score.film => world::between(&mut cx, s),
        None => breaks::card(&mut cx, s),
    }
    // (Nothing ever stands quite still: the eye floats, slowly, by the clock and never by the beat.
    // A picture that fills the screen is only come nearer to, or its edges would show.)
    let full = score.backdrop.is_some_and(Backdrop::continuous) || phrase.map_or(score.film, |p| matches!(p.kind, Kind::Highlighter | Kind::Cutscene | Kind::SilverType | Kind::Clippings | Kind::Constellation | Kind::Storyboard | Kind::Ticker | Kind::Tide | Kind::NeonSign | Kind::Equaliser | Kind::World));
    let float = |pace: f32, from: f32| if full { 0.0 } else { (t * pace + from).sin() };
    let (mut turn, mut near) = (0.011 * float(0.71, 0.0) + 0.005 * float(1.27, 1.7), 1.012 + 0.01 * float(0.83, 0.8));
    let mut by = vec2(15.0 * float(0.67, 2.1), 10.0 * float(0.91, 0.4));
    if let Some((gone, way)) = leaving.filter(|(_, way)| !full && *way < 1.0) {
        let gone = gone * gone;
        match (way * 4.0) as usize {
            0 => near *= 1.0 + 0.7 * gone,
            1 => near *= 1.0 - 0.45 * gone,
            2 => by.x += 620.0 * gone * if way > 0.6 { 1.0 } else { -1.0 },
            _ => (by.y, turn) = (by.y + 420.0 * gone, turn + 0.12 * gone),
        }
    }
    let (mid, turn) = (cx.mid, Rot2::from_angle(turn));
    cx.out.sway(&|at| mid + turn * ((at - mid) * near) + by * u);
    cx.out.paint(p);
}

// -------------------------------------------------------------------------------- styles ----

/// A column running through the middle, each word swelling as it passes and gone at the ends.
fn reel(cx: &mut Cx) {
    let (score, sung, limit) = (cx.score, rgb(cx.look.sung), cx.half.x * 1.72);
    for j in cx.near(2, 2) {
        let set = Set { crisp: true, ..cx.word(j, false) };
        let (size, turn) = (cx.fit(&set, 322.0, limit), (rnd(j, 5) - 0.5) * 0.15);
        cx.show(&set, |t| {
            let s = flow(&score.words, t, 0, 0.3) - j as f32;
            let big = 1.0 - smooth((s.abs() - 0.5) / 0.85);
            let y = -262.0 * (1.05 * s).clamp(-FRAC_PI_2, FRAC_PI_2).sin();
            (big > 0.02).then(|| Stand { size: size * big, way: flat(vec2(0.0, y), size * big, turn), colour: sung, alpha: 1.0 })
        });
    }
}

/// The sung word large and low, the two before it above, all through a lens.
fn fisheye_visual(cx: &mut Cx) {
    let (score, half, sung, past) = (cx.score, cx.half, rgb(cx.look.sung), rgb(cx.look.past));
    for j in cx.near(3, 0) {
        let set = cx.word(j, true);
        let size = cx.fit(&set, if cx.look.letters == Type::Serif { 375.0 } else { 440.0 }, half.x * 2.5);
        cx.show(&set, |t| {
            let s = flow(&score.words, t, 0, 0.21) - j as f32;
            let size = along(s, -1.0, &[size * 0.8, size, size.min(190.0), size.min(112.0), size.min(80.0)]);
            let at = vec2(0.0, along(s, -1.0, &[520.0, 112.0, -248.0, -425.0, -620.0]));
            Some(Stand { size, way: lens(flat(at, size, 0.0), half, 1.05), colour: holo::mix(sung, past, s), alpha: along(s, -1.0, &[0.0, 1.0, 1.0, 1.0, 0.0]) })
        });
    }
}

/// The sung word in the middle, the one before it and the one to come small above and below;
/// a strong one in the song's third colour. As they move on a lens swells over them.
fn ship(cx: &mut Cx) {
    let (score, half, look) = (cx.score, cx.half, *cx.look);
    for j in cx.near(2, 2) {
        let strong = score.words[j].strong;
        let set = cx.word(j, false);
        let size = cx.fit(&set, 260.0, half.x * 1.12);
        let (off, turn) = ((rnd(j, 11) - 0.5) * 130.0, (rnd(j, 12) - 0.5) * 0.05);
        let place = |t: f32| {
            let f = flow(&score.words, t, 0, 0.19);
            let s = f - j as f32;
            let small = size.min(88.0);
            let size = along(s, -2.0, &[small * 0.5, small, size, small, small * 0.6]);
            let at = vec2(off * s.abs().min(1.0), along(s, -2.0, &[330.0, 197.0, 0.0, -218.0, -330.0]));
            let swell = ((f - flow(&score.words, t - 0.012, 0, 0.19)) * 2.6).clamp(0.0, 0.5);
            let colour = if strong { rgb(look.third()) } else if s > 0.0 { holo::mix(rgb(look.sung), holo::mix(rgb(look.past), rgb(look.ground), 0.25), s * 1.4) } else { holo::mix(rgb(look.sung), rgb(look.next), -s * 1.4) };
            Some(Stand { size, way: lens(flat(at, size, turn), half, swell), colour, alpha: along(s, -2.0, &[0.0, 1.0, 1.0, 1.0, 0.0]) })
        };
        // (The one to come is slanted.)
        let slanted = flow(&score.words, cx.t, 0, 0.19) + 0.5 < j as f32 && !strong;
        let face = match look.letters {
            Type::Heavy if slanted => Face::HeavySlanted,
            Type::Bold if slanted => Face::BoldSlanted,
            _ => set.face,
        };
        cx.show(&Set { face, ..set }, place);
    }
}

/// The words on a globe that turns to each of them: two and two, one under the other, the pairs
/// far apart; a strong one is come up to until it fills the screen.
fn fisheye(cx: &mut Cx) {
    const SIZE: f32 = 280.0;
    let (score, look) = (cx.score, *cx.look);
    let rim = vec2(cx.half.x * 0.8, 455.0);
    let spot = |j: usize| {
        // (Two on one another, to the left and to the right in turn, and never where one of the
        // last few stood.)
        let pair = j / 2;
        let (side, rows) = if pair % 2 == 0 { (-1.0, [-620.0, 620.0, 0.0]) } else { (1.0, [0.0, -620.0, 620.0]) };
        vec2(side * (610.0 + 150.0 * rnd(pair, 21)), rows[pair / 2 % 3] + 40.0 * rnd(pair, 22) + if j % 2 == 1 { 304.0 } else { 0.0 })
    };
    let near = cx.near(6, 5);
    // (How close the eye is at each: a strong word is as wide as the screen allows.)
    let close: Vec<f32> = near.clone().map(|j| if score.words[j].strong { (cx.half.x * 1.25 / (cx.wide(&cx.word(j, false)) * SIZE)).clamp(1.0, 2.6) } else { cx.fit(&cx.word(j, false), SIZE, cx.half.x * 1.3) / SIZE }).collect();
    let first = near.start;
    let eye = |t: f32| {
        let begun = score.words.partition_point(|w| w.from <= t).max(first + 1).min(first + close.len());
        let (mut at, mut zoom) = (spot(first), close[0]);
        for j in first + 1..begun {
            let k = spring(t - score.words[j].from, 0.24, 0.9);
            at += (spot(j) - spot(j - 1)) * k;
            zoom += (close[j - first] - close[j - 1 - first]) * k;
        }
        (at, zoom)
    };
    for j in near {
        let strong = score.words[j].strong;
        let (set, at) = (cx.word(j, false), spot(j));
        cx.show(&set, |t| {
            let (about, zoom) = eye(t);
            let s = (flow(&score.words, t, 0, 0.24) - j as f32).abs();
            let way: Way = Box::new(move |v| {
                let n = (at + v * SIZE - about) * zoom / rim;
                Some(n * rim / (1.0 + n.length_sq()).sqrt())
            });
            // (Turned so far away that it would be a line, it is gone.)
            let far = ((at - about) * zoom / rim).length();
            Some(Stand { size: SIZE * zoom, way, colour: rgb(if strong { look.third() } else { look.sung }), alpha: mix(1.0, if strong { 0.5 } else { 0.42 }, smooth(s)) * (1.0 - smooth((far - 1.7) / 0.8)) })
        });
    }
}

/// The words stacked on a pole that turns a step with each: the newest at the top, coming letter
/// by letter, those before it under it, turned aside, then about. A phrase begins with one large
/// word alone.
fn torque(cx: &mut Cx, phrase: usize) {
    const EYE: f32 = 1900.0;
    let (score, look) = (cx.score, *cx.look);
    let begun = score.phrases[phrase].from;
    // (The words of another style before this one stand on the pole; those of its own last phrase
    // are gone as the next begins.)
    let follows = phrase > 0 && score.phrases[phrase - 1].kind == Kind::Torque;
    let range = cx.near(4, 0);
    let start = range.start;
    let sizes: Vec<f32> = range.clone().map(|j| { let w = &score.words[j]; let (size, limit) = match (w.strong, w.place) { (true, 0) => (350.0, 900.0), (true, _) => (230.0, 720.0), (_, 0) => (258.0, 860.0), _ => (150.0, 640.0) }; cx.fit(&cx.word(j, false), size, limit) }).collect();
    let size = move |t: f32, j: usize| sizes[j - start] * if score.words[j].place == 0 { mix(0.6, 1.0, spring(t - score.words[j].from, 0.26, 1.0)) } else { 1.0 };
    let shown = |t: f32, j: usize| if follows && j < score.phrases[phrase].first { 1.0 - smooth((t - begun) / 0.3) } else { 1.0 };
    // (Where the middle of word `j` stands, and how many have come since it: the column grows at
    // its top and stays in the middle.)
    let stack = |t: f32, j: usize| {
        let f = flow(&score.words, t, 0, 0.26);
        let (mut all, mut above) = (0.0, 0.0);
        for k in start..range.end {
            let s = f - k as f32;
            let tall = size(t, k) * 0.98 * shown(t, k) * (s + 1.0).clamp(0.0, 1.0) * (1.0 - smooth((s - 2.6) / 1.0));
            all += tall;
            above += if k > j { tall } else if k == j { tall / 2.0 } else { 0.0 };
        }
        (above - all / 2.0 - 60.0, f - j as f32)
    };
    for j in range.clone() {
        let own = &score.words[j];
        let set = Set { crisp: true, spell: (!own.strong && own.place > 0).then_some(own.from), ..cx.word(j, false) };
        let aside = -0.52 + (rnd(j, 31) - 0.5) * 0.2;
        let gone = if follows && j < score.phrases[phrase].first { 0.0 } else { 1.0 };
        let angle = |t: f32| aside + stack(t, j).1.max(0.0) * 1.08 + (t - own.from).clamp(0.0, 4.0) * 0.06;
        // (`back`: how far behind the front of the letters.)
        let place = |t: f32, back: f32| {
            let (y, s) = stack(t, j);
            let (sin, cos) = angle(t).sin_cos();
            let size = size(t, j);
            let way: Way = Box::new(move |v| {
                // (Turned about the pole, seen from a little above.)
                let (x, z) = (v.x * size * cos - back * sin, v.x * size * sin + back * cos);
                let (y, z) = (y + v.y * size - z * 0.38, z * 0.93);
                (z > -EYE * 0.8).then(|| vec2(x, y) * (EYE / (EYE + z)))
            });
            let colour = if own.strong { holo::mix(rgb(look.third()), rgb(look.sung), (s - 1.6) * 1.2) } else { rgb(look.sung) };
            Some(Stand { size, way, colour: holo::mix(colour, rgb(look.ground), smooth(s - if own.strong { 1.8 } else { 0.1 }) * 0.42), alpha: gone * (1.0 - smooth((s - 2.8) / 0.8)) })
        };
        if own.strong {
            // (As many layers as leave no gap between them where the word is seen from its side.)
            let (sin, cos) = angle(cx.t).sin_cos();
            let layers = (62.0 * sin.hypot(cos * 0.38) * cx.u).clamp(7.0, 130.0) as usize;
            let side = holo::mix(rgb(look.depth), rgb(look.sung), (stack(cx.t, j).1 - 1.6) * 1.2);
            // (Seen from the side it falls off into the dark, or it would be a bare block.)
            let edge = 0.6 * smooth((sin.abs() - 0.6) / 0.35);
            for k in (1..=layers).rev() {
                let back = k as f32 / layers as f32;
                if let Some(s) = place(cx.t, 62.0 * back) {
                    let colour = holo::mix(side, rgb(look.ground), edge * back);
                    // (Only some have soft edges: they lie a pixel apart.)
                    cx.stamp(&set, Stand { colour, ..s }, 1.0, if k % 4 == 1 { Blur::Few } else { Blur::Many });
                }
            }
        }
        cx.show(&set, |t| place(t, 0.0));
    }
}

/// Two words from edge to edge, a composition of its own each time; within a phrase the next two
/// push them out.
fn warp(cx: &mut Cx, phrase: usize) {
    let (score, look, half) = (cx.score, *cx.look, cx.half);
    let p = &score.phrases[phrase];
    let word = score.words.partition_point(|w| w.from <= cx.t).saturating_sub(1).max(p.first);
    let now = (word - p.first) / 2;
    for pair in now.saturating_sub(1)..=now {
        let first = p.first + pair * 2;
        let words = &score.words[first..(first + 2).min(p.first + p.n)];
        let (begins, ends) = (words[0].from, score.words.get(first + 2).filter(|w| w.phrase == phrase).map(|w| w.from));
        // (Only what can be sung on and on is said again and again: no "l" or "t".)
        let again = words[0].text.char_indices().last().filter(|(_, c)| "aeiouyäöühsmrwz".contains(c.to_ascii_lowercase())).map(|(i, _)| words[0].text[i..].to_lowercase()).filter(|_| words.len() == 2);
        let kind = match (phrase * 4 + pair) % 6 { 3 if again.is_none() => 5, kind => kind };
        let since = cx.t - begins;
        let slide = move |t: f32| (half.y + if kind == 4 { 510.0 } else { 320.0 }) * (if pair > 0 { 1.0 - spring(t - begins, 0.2, 0.95) } else { 0.0 } - ends.map_or(0.0, |e| spring(t - e, 0.2, 0.95)));
        let line = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
        let face = cx.face();
        let part = |text| Set { crisp: true, ..Set::plain(text, face) };
        // (Wide as the screen, and taller than the type is by nature.)
        let (full, tall, most, colour) = match kind {
            0 => (half.x * 1.86, 0.95, 560.0, look.sung),
            1 => (half.x * 1.82, 1.16, 700.0, look.past),
            3 => (half.x * 1.78, 1.06, 560.0, look.sung),
            4 => (half.x * if half.x < half.y { 1.5 } else { 1.08 }, 1.15, 340.0, look.on_mark),
            _ => (half.x * 1.82, 1.2, 620.0, look.third()),
        };
        let y_size = (tall * full / cx.wide(&part(&line))).min(most);
        // (The last letter of the first word said again and again, each opening from nothing.)
        let parts: Vec<(&str, f32)> = match &again {
            Some(letter) if kind == 3 => std::iter::once((words[0].text.as_str(), 1.0)).chain((0..3).map(|k| (letter.as_str(), smooth((since - 0.02 - k as f32 * 0.07) / 0.08)))).chain([(words[1].text.as_str(), 1.0)]).collect(),
            _ => vec![(line.as_str(), 1.0)],
        };
        let wide: f32 = parts.iter().map(|(text, k)| (cx.wide(&part(text)) + 0.28) * k).sum::<f32>() - 0.28;
        let x_size = (full / wide).min(y_size * 1.1);
        if kind == 4 {
            // (A panel as large as the screen, its edges bowed.)
            // (On a tall one it is no higher than wide, or its words are lost on it.)
            let (mid, u, w, y) = (cx.mid, cx.u, vec2(half.x, half.y.min(half.x * 1.1)) * 0.965 * (1.0 + 0.01 * since.clamp(0.0, 3.0)), slide(cx.t));
            let points: Vec<Pos2> = dense(&rounded(Pos2::ZERO, vec2(8.0, 8.0), 0.02)).into_iter().map(|v| { let v = v.to_vec2() / 4.0; mid + (w * v * vec2(1.0 - 0.028 * v.y * v.y, 1.0 - 0.028 * v.x * v.x) + vec2(0.0, y)) * u }).collect();
            cx.out.fill(&points, holo::a(rgb(look.mark), cx.fade));
        }
        let mut x = -wide / 2.0;
        for (text, k) in &parts {
            let own = cx.wide(&part(text));
            let (mid, k) = (x + own * k / 2.0, *k);
            x += (own + 0.28) * k;
            cx.show(&part(text), |t| {
                let y = 15.0 + slide(t);
                let way: Way = Box::new(move |v| {
                    let v = vec2((mid + v.x * k) * x_size, v.y * y_size + y);
                    // (One runs through a wave.)
                    Some(if kind == 5 { v + vec2(0.0, 62.0 * (v.x / half.x * 4.2 - t * 3.4).sin()) } else { v })
                });
                (k > 0.03).then_some(Stand { size: y_size, way, colour: rgb(colour), alpha: 1.0 })
            });
        }
        if kind == 0 {
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let note = cx.sign("\u{1F3B5}");
                cx.show(&note, |t| Some(Stand { size: 125.0, way: { let at = vec2(x * half.x * 0.8, y * (y_size * 0.4 + 120.0).clamp(230.0, 300.0) + slide(t) * if y > 0.0 { 1.12 } else { 1.0 }); Box::new(move |v| Some(at + vec2(v.x * -x, v.y) * 125.0)) }, colour: rgb(look.past), alpha: 1.0 }));
            }
        }
    }
}

/// The words pile up in a column, the newest largest at the bottom; a phrase begins large and
/// alone in the middle, and the one before goes out behind it.
fn visual(cx: &mut Cx, phrase: usize) {
    let (score, look) = (cx.score, *cx.look);
    let begun = score.phrases[phrase].from;
    for shown in phrase.saturating_sub(1)..=phrase {
        let fade = if shown == phrase { 1.0 } else { (1.0 - (cx.t - begun) / 0.14).max(0.0) };
        if fade <= 0.0 || score.phrases[shown].kind != Kind::Visual {
            continue;
        }
        let (first, n) = (score.phrases[shown].first, score.phrases[shown].n);
        for j in cx.near(4 + score.phrases[phrase].n.min(2), 1).filter(|j| (first..first + n).contains(j)) {
            let set = cx.word(j, true);
            let (fits, turn) = (cx.fit(&set, 263.0, cx.half.x * 1.7), (rnd(j, 41) - 0.5) * 0.12);
            cx.show(&set, |t| {
                let f = flow(&score.words, t.min(if shown == phrase { f32::MAX } else { begun }), first, 0.21) - first as f32;
                let (s, rows) = (f - (j - first) as f32, f + 1.0);
                let sung = along(rows, 1.0, &[263.0, 258.0, 225.0, 187.0]);
                let low = along(rows, 1.0, &[30.0, 163.0, 210.0, 265.0]);
                // (A phrase's first word does not travel: it is there.)
                let s = if j == first { s.max(0.0) } else { s };
                let y = low - sung * (0.94 * s.clamp(-1.0, 1.0) + 0.7 * (s - 1.0).max(0.0));
                let size = (sung * mix(1.0, 0.69, s.clamp(0.0, 1.0))).min(fits);
                let colour = if s < 0.5 { holo::mix(rgb(look.sung), rgb(look.depth), s * 2.0) } else { holo::mix(rgb(look.depth), rgb(look.past), s * 2.0 - 1.0) };
                Some(Stand { size, way: flat(vec2(0.0, y), size, turn), colour, alpha: fade * if j == first { ((t - score.words[j].from) / 0.07).clamp(0.0, 1.0) } else { 1.0 } * along(s, -1.0, &[0.0, 1.0, 1.0, 1.0, 1.0, 0.0]) })
            });
        }
    }
}


