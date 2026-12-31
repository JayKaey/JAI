//! What a word of the party lyrics does while it is sung (`party_styles::Act`): it burns, freezes,
//! cracks, beats like a heart; held long it stretches and echoes, said again it leans the other
//! way. Every style gets this for its words from `Cx::stamp`. Lengths are ems of the word's own
//! type from the middle of its capitals, so all of it bends and turns with the word.

use super::super::draw::{circle, haze_ring, mix, rnd, rod, smooth, sparkle, spring, Blur, Canvas, Letter, Pose, STILL};
use super::super::type_::{drawn, text, Face, Text};
use super::rgb;
use crate::holo;
use crate::party_styles::{Act, Look, Score};
use eframe::egui::{ecolor::Hsva, emath::Rot2, vec2, Color32, Pos2, Rect, Rgba, Vec2};
use std::f32::consts::{PI, TAU};

#[path = "gui_party_beings.rs"]
mod beings;
#[path = "gui_party_nature.rs"]
mod nature;
#[path = "gui_party_vices.rs"]
mod vices;

/// The word that does it, at one moment.
#[derive(Clone, Copy)]
pub(super) struct Doing {
    act: Option<Act>,
    /// Its number in the song (for chance), how many letters it has and how wide it is.
    j: usize,
    n: usize,
    wide: f32,
    /// How long it has been sung and how long it is (s), how strongly it acts (0-1), and how far
    /// it has been held by now (0-1).
    s: f32,
    long: f32,
    on: f32,
    held: f32,
    again: usize,
    t: f32,
    /// Its own colour, another of the song's, and whether it stands on paper.
    ink: Color32,
    other: Color32,
    paper: bool,
    /// Where it is written on something light: the least contrast its letters need to white (else 0).
    light: f32,
    /// How much smaller it is, so that what stands at its sides is on the screen too.
    fit: f32,
}

const WHITE: Color32 = Color32::WHITE;

/// Where it is in a round of `t` (0-1), the `i`th of many that are not in step.
fn round(t: f32, i: usize, salt: u32) -> f32 {
    (t + rnd(i, salt)).fract()
}

/// Comes up fast and goes slowly, over a round of 0-1.
fn puff(p: f32) -> f32 {
    smooth(p / 0.15) * (1.0 - smooth((p - 0.4) / 0.6))
}

/// What a thing that lies on a word is fixed to: one letter of it, those it lies on, or the word as a whole.
#[derive(Clone, Copy, Debug)]
pub(super) enum To {
    Letter(usize),
    Letters,
    Word,
}

/// How what lies on a word goes along with it while its letters move (`Doing`).
pub(super) struct Carried {
    /// From where to where each letter reaches across (ems), its middle, and how it stands. None where the word rests.
    letters: Vec<([f32; 2], Vec2, Pose)>,
    whole: Box<dyn Fn(Vec2) -> Vec2>,
}

impl Carried {
    pub fn by(doing: Option<Doing>, word: &Text) -> Self {
        let Some(doing) = doing else { return Self { letters: Vec::new(), whole: Box::new(|p| p) } };
        let n = word.letters.len();
        let stands = |(i, ((shape, at), across)): (usize, (&(_, Vec2), [f32; 2]))| {
            let shape: &std::rc::Rc<super::super::type_::Shape> = shape;
            let mid = *at + shape.mid;
            (across, mid, doing.pose(Letter { i, n }, mid.x).unwrap_or(STILL))
        };
        Self { letters: word.letters.iter().zip(word.across()).enumerate().map(stands).collect(), whole: Box::new(doing.whole()) }
    }

    pub fn rests(&self) -> bool {
        self.letters.is_empty()
    }

    /// How letter `i` stands.
    pub fn pose(&self, i: usize) -> Pose {
        self.letters.get(i).map_or(STILL, |(.., pose)| *pose)
    }

    /// Where the word itself carries a point of it.
    pub fn whole(&self, p: Vec2) -> Vec2 {
        (self.whole)(p)
    }

    /// Where a point of the word (ems from its middle) that is fixed `to` it is now, and how strongly it shows.
    pub fn at(&self, p: Vec2, to: To) -> (Vec2, f32) {
        let Some(last) = self.letters.len().checked_sub(1) else { return (p, 1.0) };
        let with = |i: usize| {
            let (_, mid, pose) = self.letters[i];
            (pose.place(mid, mid)(p), pose.alpha)
        };
        // (The two letters it lies between: the same one twice beyond the ends.)
        let right = self.letters.partition_point(|(_, mid, _)| mid.x <= p.x);
        let (a, b) = (right.saturating_sub(1), right.min(last));
        let share = |from: f32, till: f32| if till - from > 1e-3 { ((p.x - from) / (till - from)).clamp(0.0, 1.0) } else if 2.0 * p.x < from + till { 0.0 } else { 1.0 };
        let (moved, strong) = match to {
            To::Letter(i) => with(i.min(last)),
            // (Within a letter's reach fixed to that one, in the gap to both.)
            To::Letters => {
                let (share, (from, strong), (till, other)) = (share(self.letters[a].0[1], self.letters[b].0[0]), with(a), with(b));
                (from + (till - from) * share, mix(strong, other, share))
            }
            // (What lies along the whole word opens evenly with it, and has no wave of its own.)
            To::Word => {
                let ((_, from, one), (_, till, other)) = (self.letters[a], self.letters[b]);
                let share = share(from.x, till.x);
                (vec2(p.x + mix(one.by.x, other.by.x, share), p.y), mix(one.alpha, other.alpha, share))
            }
        };
        (self.whole(moved), strong)
    }
}

impl Doing {
    /// What word `j` does at `t`: None where it only stands there.
    pub fn of(score: &Score, look: &Look, j: usize, t: f32, word: &Text, ink: Color32) -> Option<Self> {
        let w = &score.words[j];
        let (s, long) = (t - w.from, (w.to - w.from).max(0.6));
        // (Until the next one is sung, so that what stays behind it is read in peace.)
        let end = score.words.get(j + 1).map_or(f32::MAX, |n| n.from).clamp(w.from + 0.3, w.from + long.max(1.5));
        let on = smooth(s / 0.1) * (1.0 - smooth((t - end) / 0.3));
        if on <= 0.0 || s < 0.0 {
            return None;
        }
        let held = if long > 0.85 { smooth((s - 0.3) / (long - 0.3)) * on } else { 0.0 };
        if w.act.is_none() && held <= 0.0 && w.again == 0 {
            return None;
        }
        let paper = look.ground.iter().map(|c| u32::from(*c)).sum::<u32>() > 380;
        let light = if paper { 2.6 } else { 0.0 };
        let other = rgb(if rgb(look.past) == ink { look.sung } else { look.past });
        Some(Self { act: w.act, j, n: word.letters.len(), wide: word.width, s, long, on, held, again: w.again, t, ink, other, paper, light, fit: 1.0 })
    }

    /// Written on a plate of this colour: as far from a light one as from paper.
    pub fn on(self, plate: Color32) -> Self {
        let bright = holo::contrast(plate, Color32::BLACK);
        Self { light: if bright > 8.0 { 54.6 / bright } else { 0.0 }, ..self }
    }

    /// Made smaller where its wings or ears would not go on the screen, half of which is `screen`:
    /// `place` gives where a point of it stands.
    pub fn fitted(mut self, place: impl Fn(Vec2) -> Option<Vec2>, screen: Vec2) -> Self {
        let out = self.wide / 2.0 + self.act.map_or(0.0, beings::beside) * self.size();
        if let (Some(a), Some(b)) = (place(vec2(-out, 0.0)), place(vec2(out, 0.0))) {
            let long = (b - a).abs().max(Vec2::splat(1.0));
            if out > self.wide / 2.0 {
                self.fit = (screen * 1.96 / long).min_elem().clamp(0.6, 1.0);
            }
        }
        self
    }

    /// How large what stands about it is.
    fn size(&self) -> f32 {
        (self.wide / 2.6).clamp(0.62, 1.05)
    }

    /// How the whole word is carried: larger, turned, moved.
    pub fn whole(&self) -> impl Fn(Vec2) -> Vec2 {
        let (e, s, t) = (self.on, self.s, self.t);
        let part = smooth(s / self.long);
        let (mut grown, mut turn, mut by) = (1.0 + 0.05 * self.held, 0.0, Vec2::ZERO);
        match self.act {
            // (One soft swell as it begins, then still.)
            Some(Act::Love) => grown += e * 0.08 * (PI * (s / 0.9).clamp(0.0, 1.0)).sin(),
            Some(Act::Shake) => by = e * vec2(0.03 * (PI * (s / 0.7).clamp(0.0, 1.0)).sin(), 0.0),
            Some(Act::Burst) => grown += 0.2 * (-s * 3.0).exp() * smooth(s / 0.15),
            Some(Act::Grow) => (grown, by) = (grown + 0.17 * part * e, vec2(0.0, -0.07 * part * e)),
            Some(Act::Shrink) => grown -= 0.34 * part * e,
            Some(Act::Drunk) => (turn, by) = (0.07 * e * (t * 2.1).sin(), e * vec2(0.07 * (t * 1.7).sin(), 0.05 * (t * 2.9).sin())),
            Some(Act::Sleep) => (turn, by) = (0.13 * part * e, vec2(0.0, 0.16 * part * e)),
            Some(Act::Dark) => grown += 0.04 * part,
            // (It bursts out of its shirt.)
            Some(Act::Hulk) => grown = mix(0.85, 1.15, smooth(s / 0.5)) * e + 1.0 - e,
            // (Under the crown, and between the jaws.)
            Some(Act::King | Act::Mogul) => grown -= 0.07 * e * (-((s - 0.2) / 0.06).powi(2)).exp(),
            Some(Act::Pride) => (grown, by) = (grown + 0.1 * e * spring(s, 0.5, 0.6), vec2(0.0, -0.05 * e)),
            Some(Act::Greed) => grown += 0.1 * part * e,
            Some(Act::Wrath) => grown += e * 0.08 * smooth(s / 0.4),
            Some(Act::Ghost | Act::Cloud) => by = e * vec2(0.05 * (t * 1.9).sin(), 0.05 * (t * 2.3).cos()),
            // (Its heart beats twice.)
            Some(Act::Dead) => grown += 0.07 * e * beings::BEATS.iter().map(|b| (-((s - b - 0.02) / 0.05).powi(2)).exp()).sum::<f32>(),
            _ => {}
        }
        if self.again > 0 {
            let side = if self.again % 2 == 1 { 1.0 } else { -1.0 };
            turn += 0.07 * side * self.on;
            grown += 0.05 * self.again.min(4) as f32 * self.on;
        }
        let (turn, grown) = (Rot2::from_angle(turn), grown * mix(1.0, self.fit, self.on));
        move |v| turn * (v * grown) + by
    }

    /// How a letter of it stands, whose middle is `x` from the word's.
    pub fn pose(&self, l: Letter, x: f32) -> Option<Pose> {
        let (e, s, t, i) = (self.on, self.s, self.t, l.i as f32);
        let mut p = STILL;
        // (Held, it opens like a breath and a wave goes through it.)
        if self.held > 0.0 {
            p.by = vec2(x * 0.14 * self.held * (3.0 / self.wide.max(3.0)), 0.04 * self.held * (i * 0.9 - t * 3.0).sin());
        }
        match self.act {
            Some(Act::Fire) => { p.by.y -= 0.015 * e * (t * 3.0 + i * 2.1).sin(); p.turn = 0.012 * e * (t * 2.0 + i * 1.3).sin(); }
            Some(Act::Blood | Act::Tears) => p.by.y += 0.07 * e * smooth(s / 0.9) * rnd(self.j + l.i, 71),
            Some(Act::Wave | Act::Shark) => { let a = i * 0.75 - t * 3.0; (p.by.y, p.turn) = (p.by.y + 0.08 * e * a.sin(), 0.1 * e * a.cos()); }
            Some(Act::Fall) => {
                let q = (s - 0.03 * i) / 0.16;
                if q <= 0.0 && s < 0.6 {
                    return None;
                }
                // (It drops, jumps up a little, and hangs loose.)
                p.by.y -= if q < 1.0 { 0.9 * (1.0 - q * q) } else { 0.16 * (PI * ((q - 1.0) / 0.8).min(1.0)).sin() };
                p.alpha = smooth(q * 3.0);
                p.turn = (rnd(self.j * 7 + l.i, 72) - 0.5) * 0.5 * e * smooth((s - 0.3) / 0.25);
            }
            Some(Act::Rise) => {
                let q = s - 0.025 * i;
                if q <= 0.0 && s < 0.6 {
                    return None;
                }
                p.by.y += 0.75 * (1.0 - spring(q, 0.36, 0.75)) - e * (0.05 + 0.05 * (t * 3.4 + i * 0.7).sin());
                p.alpha = smooth(q / 0.1);
            }
            Some(Act::Spin) => { let q = (s - 0.04 * i).max(0.0); p.wide = mix(1.0, (TAU * smooth((q % 1.5) / 0.6)).cos(), e); }
            Some(Act::Speed) => { p.lean = 0.32 * e * smooth(s / 0.4); }
            Some(Act::Dance) => { let a = PI * (t + if l.i % 2 == 0 { 0.0 } else { 0.5 }); (p.by.y, p.turn) = (p.by.y - e * 0.05 * a.sin(), 0.05 * e * a.cos()); }
            Some(Act::Fade) => {
                // (From its end on it blows away, but not so far that it is no longer read.)
                let gone = smooth((s - 0.3 - 0.07 * (l.n - l.i) as f32) / 0.7) * e;
                p.by += gone * vec2(0.1 + 0.16 * rnd(l.i, 73), -0.16 - 0.2 * rnd(l.i, 74));
                (p.alpha, p.turn) = (1.0 - 0.62 * gone, 0.3 * gone * (rnd(l.i, 75) - 0.3));
            }
            Some(Act::Music | Act::Rich) => { let a = t * 3.0 - i * 0.9; (p.by.y, p.turn) = (p.by.y + 0.035 * e * a.sin(), 0.035 * e * a.cos()); }
            Some(Act::Shrink) => p.by.x += x * 0.12 * e * smooth(s / self.long),
            Some(Act::Drunk) => { p.by.y += 0.06 * e * (t * 2.6 + i * 0.6).sin(); p.turn = 0.09 * e * (t * 2.2 + i * 0.5).sin(); }
            _ => self.carry(l, &mut p),
        }
        Some(p)
    }

    /// The colour of each point of its letters, where they are not all of one.
    pub fn shade(&self, word: &Text) -> Option<Box<dyn Fn(Vec2) -> Color32>> {
        let (ink, e, s, t, wide, light) = (self.ink, self.on, self.s, self.t, self.wide, self.light);
        let c = Color32::from_rgb;
        // (From the top of the capitals, 0, to their foot, 1.)
        let down = |v: Vec2| (v.y / 0.74 + 0.5).clamp(0.0, 1.0);
        let three = move |x: f32, a: Color32, b: Color32, c: Color32| if x < 0.5 { holo::mix(a, b, x * 2.0) } else { holo::mix(b, c, x * 2.0 - 1.0) };
        let act = self.act?;
        // (What stands on something of its own may be bright on paper too.)
        let bright = matches!(act, Act::Hero | Act::Rainbow | Act::Bat) || vices::faint_on_paper(act);
        let dyed: Box<dyn Fn(Vec2) -> Color32> = match act {
            Act::Fire => { let foot = if self.light > 0.0 { c(255, 150, 0) } else { c(255, 236, 130) }; Box::new(move |v| holo::mix(ink, three(down(v) + 0.16 * (v.x * 7.0 + t * 2.0).sin() * (t * 1.0 + v.x * 3.0).cos(), c(222, 34, 8), c(255, 122, 14), foot), e)) }
            Act::Ice => { let top = if self.light > 0.0 { c(90, 170, 235) } else { c(240, 252, 255) }; Box::new(move |v| holo::mix(ink, holo::mix(top, c(86, 176, 255), down(v) + 0.14 * (v.x * 9.0).sin()), e)) }
            Act::Blood => Box::new(move |v| holo::mix(ink, holo::mix(c(235, 24, 30), c(150, 0, 14), down(v)), e * smooth((down(v) + 1.2 * smooth(s / 0.5) - 0.9) / 0.4))),
            Act::Tears | Act::Rain => Box::new(move |v| holo::mix(ink, c(96, 164, 255), e * down(v) * 0.9)),
            Act::Wave | Act::Shark => Box::new(move |v| holo::mix(ink, c(52, 150, 255), e * smooth((v.y - 0.06 - 0.07 * (v.x * 4.0 - t * 3.0).sin()) / 0.05) * 0.9)),
            Act::Love => Box::new(move |v| holo::mix(ink, holo::mix(c(255, 92, 140), c(240, 22, 76), down(v)), e * 0.85)),
            Act::Shine => {
                let band = -wide / 2.0 - 0.6 + (wide + 1.6) * ((t * 0.3).fract() * 1.3);
                let gold = if self.light > 0.0 { [c(226, 160, 20), c(190, 120, 0), c(140, 84, 0)] } else { [c(255, 246, 190), c(255, 200, 58), c(206, 128, 18)] };
                Box::new(move |v| { let x = v.x + v.y * 0.5 - band; holo::mix(holo::mix(ink, three(down(v), gold[0], gold[1], gold[2]), e), WHITE, e * (-(x / 0.16).powi(2)).exp()) })
            }
            Act::Dark => { let at = self.lamp(); Box::new(move |v| holo::mix(ink, holo::mix(Color32::from_gray(if ink == WHITE { 60 } else { 26 }), ink, 0.28 + 0.9 * (-((v - at).length() / 0.62).powi(2)).exp()), e)) }
            // (It eases to its electric tone and back.)
            Act::Shock => { let tone = e * smooth(s / 0.3); Box::new(move |_| holo::mix(ink, c(196, 226, 255), tone)) }
            Act::Rich => Box::new(move |v| holo::mix(ink, holo::mix(c(126, 240, 140), c(24, 150, 66), down(v)), e * 0.85)),
            Act::Rainbow => { let (own, dark) = (*self, if self.light > 0.0 { 0.18 } else { 0.0 }); Box::new(move |v| holo::mix(ink, holo::mix(own.hue(v.x), Color32::BLACK, dark), e)) }
            // (One letter in one of his colours, the next in the other.)
            Act::Joker => {
                let letters: Vec<f32> = word.letters.iter().map(|(_, at)| at.x).collect();
                Box::new(move |v| { let i = letters.iter().rposition(|x| v.x > x - 0.01).unwrap_or(0); holo::mix(ink, if i % 2 == 0 { holo::mix(c(196, 110, 255), c(120, 30, 210), down(v)) } else { holo::mix(c(160, 250, 90), c(40, 170, 50), down(v)) }, e) })
            }
            // (Its colour leaves it once its line runs flat.)
            Act::Dead => { let gone = e * smooth((s - beings::FLAT) / 0.4); Box::new(move |v| holo::mix(ink, three(down(v), c(214, 218, 224), c(150, 156, 166), c(96, 102, 114)), gone)) }
            act => {
                let mut tones = beings::tones(act)?;
                // (On something light they are richer: gold, not mustard.
                // The cape is behind a hero's.)
                if light > 0.0 && !bright {
                    if holo::contrast(tones[0], WHITE) < 1.1 {
                        tones[0] = tones[1];
                    }
                    for tone in &mut tones {
                        let mut rich = Hsva::from(*tone);
                        rich.s = if act == Act::Steel { rich.s } else { (rich.s * 2.5).min(1.0) };
                        rich.h = if (0.085..0.19).contains(&rich.h) { 0.055 } else { rich.h };
                        *tone = rich.into();
                    }
                }
                // (A gleam runs over what is of metal.)
                let gleam = if matches!(act, Act::King | Act::Armour | Act::Steel | Act::Mogul) { e } else { 0.0 };
                let band = -wide / 2.0 - 0.6 + (wide + 1.6) * ((t * 0.3).fract() * 1.3);
                Box::new(move |v| { let x = v.x + v.y * 0.5 - band; holo::mix(holo::mix(ink, three(down(v), tones[0], tones[1], tones[2]), e), WHITE, gleam * (-(x / 0.16).powi(2)).exp()) })
            }
        };
        if light == 0.0 || bright {
            return Some(dyed);
        }
        // (And as dark as it takes to be read there.)
        let most = 1.05 / light - 0.05;
        Some(Box::new(move |v| {
            let seen = Rgba::from(dyed(v));
            let bright = 0.2126 * seen.r() + 0.7152 * seen.g() + 0.0722 * seen.b();
            let k = (most / bright).min(1.0);
            Rgba::from_rgb(seen.r() * k, seen.g() * k, seen.b() * k).into()
        }))
    }

    /// The middle of the lamp that goes over a word in the dark.
    fn lamp(&self) -> Vec2 {
        vec2(mix(-0.5, 0.5, 0.5 - 0.5 * (self.s * 2.6).cos()) * self.wide, 0.1 * (self.s * 4.1).sin())
    }

    /// Cracks it, or tears its picture: what was drawn of it since `mark`.
    pub fn cut(&self, out: &mut Canvas, mark: (usize, usize), em: f32, on: &dyn Fn(Vec2) -> Option<Pos2>) {
        let (Some(a), Some(b)) = (on(Vec2::ZERO), on(vec2(0.1, 0.0))) else { return };
        let along = (b - a).normalized();
        let turn = Rot2::from_angle(along.angle());
        match self.act {
            Some(Act::Break) if self.s > 0.1 => {
                let far = self.on * em * (0.05 * smooth((self.s - 0.1) / 0.05) + 0.16 * smooth((self.s - 0.1) / self.long.max(0.7)));
                let lines: Vec<(Pos2, Vec2)> = (0..4).map(|k| { let x = (k as f32 + 0.5 + 0.5 * (rnd(self.j + k, 81) - 0.5)) / 4.0 - 0.5; (a + turn * vec2(x * self.wide * em, 0.0), turn * Vec2::angled(PI / 2.0 + (rnd(self.j * 3 + k, 82) - 0.5) * 1.7)) }).collect();
                let spin = self.on * 0.16 * smooth((self.s - 0.1) / self.long.max(0.7));
                out.cut(mark, &lines, &|code, p| {
                    let (code, own) = (code as usize, vec2(code.count_ones() as f32 / 2.0 - 1.0, rnd(code as usize + self.j, 83) - 0.5));
                    let about = a + turn * vec2(-own.x * self.wide * em * 0.5, 0.0);
                    about + Rot2::from_angle(spin * (rnd(code + self.j, 84) - 0.5) * 2.0) * (p - about) + turn * vec2(-own.x * 1.3, own.y * 1.6 + 0.5 * spin * 6.0 * rnd(code, 85)) * far
                });
            }
            Some(Act::Glitch) => {
                let k = self.j;
                let lines: Vec<(Pos2, Vec2)> = (0..5).map(|i| (a + turn * vec2(0.0, (rnd(k * 5 + i, 86) - 0.5) * 0.9 * em), along)).collect();
                let strong = self.on * em * (0.4 + 0.3 * (self.t * 1.5).sin());
                out.cut(mark, &lines, &|code, p| p + along * (rnd(code as usize * 7 + k, 88) - 0.5) * 0.34 * strong);
            }
            // (Its halves slide along the blade's way.)
            Some(Act::Slash) => {
                let cuts: Vec<(Vec2, f32)> = beings::SLASHES.iter().filter(|(from, _)| self.s > *from).map(|(from, steep)| (turn * Vec2::angled(*steep), self.on * em * smooth((self.s - from) / 0.07))).collect();
                out.cut(mark, &cuts.iter().map(|(way, _)| (a, *way)).collect::<Vec<_>>(), &|code, p| cuts.iter().enumerate().fold(p, |p, (i, (way, open))| p + (*way * 0.075 + way.rot90() * 0.02) * *open * if code >> i & 1 == 0 { 1.0 } else { -1.0 }));
            }
            Some(Act::Claw) if self.s > 0.05 => {
                let (steep, gap) = (turn * Vec2::angled(beings::CLAWS.0), beings::CLAWS.1 * self.size());
                let open = self.on * em * 0.055 * smooth((self.s - 0.05) / 0.1);
                let lines = [-1.0, 0.0, 1.0].map(|i| (a + along * i * gap * em, steep));
                out.cut(mark, &lines, &|code, p| p + along * (1.5 - code.count_ones() as f32) * open * 2.0);
            }
            // (Bite by bite it is eaten: what lies within all eight sides of one is gone.)
            Some(Act::Gluttony) => {
                let bites: Vec<Pos2> = vices::BITES.iter().filter(|(from, _)| self.s > *from).filter_map(|(_, at)| on(vec2(at.x * self.wide / 2.0, at.y))).collect();
                let lines: Vec<(Pos2, Vec2)> = bites.iter().flat_map(|bite| (0..8).map(|i| { let out = Vec2::angled(i as f32 * TAU / 8.0 + 0.2); (*bite + out * 0.2 * self.size() * self.on * em, out.rot90()) })).collect();
                out.cut(mark, &lines, &|code, p| (0..bites.len()).find(|i| code >> (i * 8) & 0xff == 0xff).map_or(p, |i| bites[i]));
            }
            // (Plate by plate it shuts, with a clank.)
            Some(Act::Armour | Act::Steel) if self.s < 0.34 => {
                let apart = em * (1.0 - smooth(self.s / 0.16) + 0.05 * (-((self.s - 0.2) / 0.05).powi(2)).exp());
                let lines: Vec<(Pos2, Vec2)> = (0..4).map(|k| (a + turn * vec2(((k as f32 + 0.5) / 4.0 - 0.5) * self.wide * em, 0.0), turn * Vec2::angled(PI / 2.0 + (rnd(self.j * 3 + k, 89) - 0.5) * 1.2))).chain([(a, along)]).collect();
                out.cut(mark, &lines, &|code, p| p + Vec2::angled(rnd(code as usize * 5 + self.j, 90) * TAU) * apart * 0.8);
            }
            _ => {}
        }
    }

    /// What is about it: behind it, or before it.
    pub fn about(&self, pen: &mut Pen, word: &Text, behind: bool) {
        let (e, s, t, j, half) = (self.on, self.s, self.t, self.j, self.wide / 2.0);
        let c = Color32::from_rgb;
        // (As many as its width has room for.)
        let many = |each: f32| ((self.wide / each) as usize).clamp(3, 26);
        let across = |i: usize, n: usize| (i as f32 + 0.5) / n as f32 * 2.0 - 1.0;
        if behind && self.held > 0.0 && self.long > 1.1 {
            for k in 0..3 {
                let p = ((s - 0.4) * 0.8 + k as f32 / 3.0).fract();
                pen.echo(word, 1.0 + 0.4 * p, holo::a(self.ink, 0.5 * (1.0 - p) * smooth(p * 6.0) * self.held.min(0.6)));
            }
        }
        match (self.act, behind) {
            (Some(Act::Fire), true) => {
                let n = many(0.13);
                for (high, wide, colour, strong) in [(1.0, 0.17, c(232, 48, 10), 0.75), (0.72, 0.12, c(255, 132, 18), 0.8), (0.42, 0.07, c(255, 226, 120), 0.85)] {
                    for i in 0..n {
                        let x = across(i, n) * (half - 0.06);
                        let lick = 0.5 + 0.5 * (t * (1.2 + 0.8 * rnd(i, 91)) + i as f32 * 2.4).sin();
                        let h = e * high * (0.3 + 0.55 * lick * rnd(i + j, 92)) * (1.0 - 0.5 * across(i, n).powi(4));
                        let sway = 0.06 * (t * 1.5 + i as f32 * 1.7).sin();
                        // (Round at its foot, which the letters hide, and drawn out to a point.)
                        let side = |k: usize, side: f32| {
                            let a = k as f32 / 14.0;
                            let foot = (1.0 - (1.0 - a / 0.3).max(0.0).powi(2)).sqrt();
                            vec2(x + sway * a * a + side * wide * foot * (1.0 - a).powf(0.8) * (1.0 + 0.6 * a), 0.02 - (h + 0.38) * a).to_pos2()
                        };
                        let tongue: Vec<Pos2> = (0..=14).map(|k| side(k, 1.0)).chain((1..14).rev().map(|k| side(k, -1.0))).collect();
                        pen.shape(&tongue, colour, strong);
                    }
                }
                for i in 0..many(0.25) {
                    let p = round(t * (0.7 + 0.5 * rnd(i, 93)), i, 94);
                    let at = vec2((rnd(i + j, 95) * 2.0 - 1.0) * (half + 0.1) + 0.12 * (t * 3.0 + i as f32).sin(), 0.1 - 1.5 * p);
                    pen.shape(&haze_ring(at.to_pos2(), 0.035 * (1.0 - 0.6 * p)), c(255, 178, 60), puff(p) * e);
                }
            }
            (Some(Act::Ice), true) => for i in 0..many(0.3) {
                let p = round(t * 0.33, i, 101);
                pen.sign("\u{2744}", vec2((rnd(i + j, 102) * 2.0 - 1.0) * (half + 0.4) + 0.08 * (t * 1.5 + i as f32).sin(), -1.0 + 2.0 * p), 0.12 + 0.16 * rnd(i, 103), t * 0.6 + i as f32, c(206, 234, 255), 0.75 * puff(p * 0.8) * e);
            },
            (Some(Act::Ice), false) => {
                let n = many(0.15);
                for i in 0..n {
                    let (x, long) = (across(i, n) * (half - 0.08), smooth((s - 0.1) / 0.8) * e * (0.06 + 0.26 * rnd(i + j, 104).powi(2)));
                    pen.shape(&[vec2(x - 0.035, 0.335), vec2(x + 0.035, 0.335), vec2(x, 0.335 + long)].map(Vec2::to_pos2), c(176, 220, 255), 0.95 * e);
                }
            }
            (Some(act @ (Act::Blood | Act::Tears)), false) => {
                let (colour, n) = (if act == Act::Blood { c(170, 4, 18) } else { c(96, 164, 255) }, many(if act == Act::Blood { 0.2 } else { 0.34 }));
                for i in 0..n {
                    let x = across(i, n) * (half - 0.1) + 0.05 * (rnd(i + j, 105) - 0.5);
                    if act == Act::Blood {
                        let long = 0.85 * rnd(i + j, 106).powf(1.6) * smooth((s - 0.15) / self.long.max(1.1)) + 0.05;
                        pen.shape(&rod(Pos2::new(x, 0.3), Pos2::new(x, 0.33 + long), 0.05), colour, e);
                        pen.shape(&circle(Pos2::new(x, 0.33 + long), 0.036), colour, e);
                    }
                    let p = round(t * 0.95, i, 107);
                    let y = 0.34 + if p < 0.35 { 0.0 } else { 2.6 * (p - 0.35).powi(2) };
                    let fat = 0.05 * smooth(p / 0.35) * if act == Act::Blood { 0.8 } else { 1.25 };
                    let drop: Vec<Pos2> = (0..24).map(|k| { let a = k as f32 / 24.0 * TAU; let up = (-a.cos()).max(0.0).powi(3); vec2(x + fat * a.sin() * (1.0 - 0.75 * up), y + fat * (a.cos() - 1.3 * up)).to_pos2() }).collect();
                    pen.shape(&drop, colour, e * (1.0 - smooth((p - 0.75) / 0.25)));
                }
            }
            (Some(Act::Rain), true) => for i in 0..many(0.09) {
                let p = round(t * (1.5 + 0.5 * rnd(i, 108)), i, 109);
                let at = vec2((rnd(i * 3 + j, 110) * 2.0 - 1.0) * (half + 0.5) - 0.2 * p, -1.15 + 2.3 * p);
                pen.line(&[at, at + vec2(-0.028, 0.3)], 0.016, c(150, 196, 255), 0.75 * e * puff(p * 0.7));
            },
            (Some(act @ (Act::Wave | Act::Shark)), false) => {
                if act == Act::Shark {
                    self.being(pen, word, behind);
                }
                let top: Vec<Vec2> = (0..=40).map(|k| { let x = (k as f32 / 20.0 - 1.0) * (half + 0.35); vec2(x, 0.06 + 0.07 * (x * 4.0 - t * 3.0).sin()) }).collect();
                let close = |v: &Vec2| 1.0 - smooth((v.x.abs() / (half + 0.35) - 0.6) / 0.4);
                pen.sheet(&top, |v| vec2(v.x, 0.62), |v, low| holo::a(c(40, 140, 255), if low { 0.0 } else { 0.42 * close(v) * e }));
                pen.line(&top[4..37], 0.022, c(190, 226, 255), 0.9 * e);
            }
            (Some(Act::Fall), true) => for i in 0..self.n.min(12) {
                let q = (s - 0.03 * i as f32) / 0.26;
                let x = across(i, self.n.min(12)) * (half - 0.1);
                let y = -1.5 * (1.0 - (q * q).min(1.0));
                pen.line(&[vec2(x, y - 1.1), vec2(x, y - 0.42)], 0.03, self.ink, 0.5 * smooth(q * 3.0) * (1.0 - smooth((q - 0.9) / 0.5)));
            },
            (Some(Act::Rise), true) => for i in 0..many(0.2) {
                let p = round(t * 0.9, i, 111);
                let at = vec2((rnd(i + j, 112) * 2.0 - 1.0) * (half + 0.2), 1.0 - 1.9 * p);
                pen.line(&[at, at + vec2(0.0, 0.24)], 0.018, self.other, 0.6 * puff(p) * e);
            },
            (Some(Act::Break), false) if s > 0.1 => for i in 0..14 {
                let (way, p) = (Vec2::angled(rnd(i + j, 113) * TAU), ((s - 0.1) / 0.8).min(1.0));
                let at = vec2((rnd(i + j, 114) - 0.5) * self.wide * 0.9, 0.0) + way * (0.2 + 0.75 * (1.0 - (1.0 - p).powi(2))) + vec2(0.0, 0.7 * p * p);
                let (turn, size) = (Rot2::from_angle(i as f32 + p * 5.0 * (rnd(i, 115) - 0.5)), 0.05 + 0.07 * rnd(i, 116));
                pen.shape(&[vec2(-0.5, 0.4), vec2(0.7, 0.2), vec2(-0.1, -0.8)].map(|v| (at + turn * (v * size)).to_pos2()), self.ink, (1.0 - smooth((p - 0.5) / 0.5)) * e);
            },
            (Some(Act::Shake), true) => {
                for (by, colour) in [(vec2(-0.05, 0.02), c(255, 40, 60)), (vec2(0.05, -0.02), c(40, 190, 255))] {
                    pen.ghost(word, by * smooth(s / 0.4), holo::a(colour, 0.5 * e));
                }
            }
            (Some(Act::Burst), true) => {
                let p = s / 1.3;
                let colours = [self.ink, self.other, WHITE, c(255, 196, 40), c(255, 70, 130), c(60, 190, 255)];
                for i in 0..if p < 1.0 { 24 } else { 0 } {
                    let (way, far) = (Vec2::angled(rnd(i + j, 117) * TAU), (0.5 + 1.6 * rnd(i + j, 118)) * (1.0 - (-s * 2.5).exp()));
                    let at = vec2(way.x * (half * 0.6 + far), way.y * far * 0.8 + 0.75 * s * s);
                    let (turn, flip) = (Rot2::from_angle(i as f32 + s * 1.5 * (rnd(i, 119) - 0.5)), (s * (1.0 + 1.5 * rnd(i, 120)) + i as f32).cos());
                    pen.shape(&[vec2(-1.0, -0.6), vec2(1.0, -0.6), vec2(1.0, 0.6), vec2(-1.0, 0.6)].map(|v| (at + turn * vec2(v.x, v.y * flip) * 0.042).to_pos2()), colours[i % colours.len()], 1.0 - smooth((p - 0.6) / 0.4));
                }            }
            (Some(Act::Love), true) => for i in 0..many(0.26) {
                let p = round(t * 0.42, i, 121);
                let at = vec2((rnd(i + j, 122) * 2.0 - 1.0) * (half + 0.15) + 0.1 * (t * 2.2 + i as f32 * 1.9).sin(), 0.2 - 1.5 * p);
                pen.sign("\u{2764}", at, (0.14 + 0.22 * rnd(i, 123)) * smooth(p / 0.2), 0.25 * (t * 1.7 + i as f32).sin(), holo::mix(c(255, 60, 110), c(255, 150, 180), rnd(i, 124)), 0.9 * puff(p) * e);
            },
            (Some(Act::Shine), true) if !self.paper => pen.glow(word, 0.4, c(255, 184, 44), 0.75 * e),
            (Some(Act::Shine), false) => for i in 0..many(0.34) {
                let (k, p) = ((t * 0.9 + rnd(i, 125)) as usize, round(t * 0.9, i, 125));
                let at = vec2((rnd(i * 5 + k + j, 126) * 2.0 - 1.0) * (half + 0.1), (rnd(i * 3 + k * 7 + j, 127) - 0.5) * 1.1);
                pen.shape(&sparkle(at.to_pos2(), 0.2 * (PI * p).sin().powi(2)), if self.paper { c(255, 190, 40) } else { c(255, 252, 232) }, e);
            },
            (Some(Act::Dark), true) => {
                let at = self.lamp().to_pos2();
                pen.haze(at, 0.2, 1.15, self.ink, 0.2 * e);
            }
            (Some(Act::Spin), true) => for k in 0..2 {
                let arc: Vec<Vec2> = (0..=26).map(|i| { let a = t * 2.0 + k as f32 * PI + i as f32 / 26.0 * 1.9; vec2(a.cos() * (half + 0.28), a.sin() * 0.62) }).collect();
                pen.line(&arc, 0.04, self.other, 0.8 * e);
            },
            (Some(Act::Speed), true) => {
                for i in 0..many(0.17) {
                    let p = round(t * (2.4 + rnd(i, 128)), i, 129);
                    let (at, long) = (vec2(mix(half + 0.9, -half - 1.0, p), (rnd(i + j, 130) - 0.5) * 1.25), 0.4 + 0.5 * rnd(i, 131));
                    pen.line(&[at, at + vec2(long, 0.0)], 0.02, self.other, 0.8 * puff(p) * e);
                }
                for k in (1..5).rev() {
                    pen.ghost(word, vec2(-0.11 * k as f32 * e, 0.0), holo::a(self.ink, 0.3 / k as f32 * e));
                }
            }
            (Some(Act::Fade), false) => for i in 0..many(0.07) {
                let x = 1.0 - (i as f32 / many(0.07) as f32);
                let p = ((s - 0.3 - 0.5 * (1.0 - x)) / 1.1).clamp(0.0, 1.0);
                let at = vec2((x * 2.0 - 1.0) * half, (rnd(i + j, 132) - 0.5) * 0.7) + p * vec2(0.5 + 0.9 * rnd(i, 133), -0.3 - 0.7 * rnd(i, 134));
                pen.shape(&haze_ring(at.to_pos2(), 0.014 + 0.02 * rnd(i, 135)), self.ink, (puff(p) * e).min(1.0));
            },
            // (Bolts stand still, seeded by the word, and ease in and out with it.)
            (Some(Act::Shock), _) => {
                let k = j;
                let ease = e * smooth(s / 0.3);
                for side in if behind { 0..2 } else { 2..3 } {
                    if rnd(k * 3 + side, 136) < 0.35 {
                        continue;
                    }
                    let y = [-0.62, 0.62, 0.0][side];
                    let bolt: Vec<Vec2> = (0..=12).map(|i| { let a = i as f32 / 6.0 - 1.0; vec2(a * (half + 0.3), y * (1.0 - 0.5 * a * a) + (rnd(k * 17 + i + side * 40, 137) - 0.5) * 0.34) }).collect();
                    pen.line(&bolt, 0.16, c(90, 150, 255), 0.18 * ease);
                    pen.line(&bolt, 0.034, c(226, 240, 255), 0.8 * ease);
                }
            }
            (Some(Act::Glitch), true) => for (by, colour) in [(-1.0, c(255, 20, 70)), (1.0, c(0, 220, 255))] {
                pen.ghost(word, vec2(by * 0.05, 0.02 * by) * smooth(s / 0.3), holo::a(colour, 0.6 * e));
            },
            (Some(Act::Glitch), false) => for i in 0..4 {
                let k = j * 4 + i;
                let (at, size) = (vec2((rnd(k, 139) - 0.5) * (self.wide + 0.6), (rnd(k, 140) - 0.5) * 0.9), vec2(0.1 + 0.4 * rnd(k, 141), 0.02 + 0.05 * rnd(k, 142)));
                pen.shape(&[vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)].map(|v| (at + v * size / 2.0).to_pos2()), if i % 2 == 0 { self.ink } else { self.other }, 0.5 * e * smooth(s / 0.3));
            },
            (Some(Act::Rich), true) => for i in 0..many(0.17) {
                let p = round(t * (0.6 + 0.25 * rnd(i, 143)), i, 144);
                let (at, flip) = (vec2((rnd(i + j, 145) * 2.0 - 1.0) * (half + 0.2), -1.15 + 2.3 * p), (t * (1.0 + 1.0 * rnd(i, 146)) + i as f32).cos());
                let coin = |r: f32| -> Vec<Pos2> { (0..28).map(|k| { let a = Vec2::angled(k as f32 * TAU / 28.0) * r; (at + vec2(a.x * flip.abs().max(0.12), a.y)).to_pos2() }).collect() };
                pen.shape(&coin(0.115), c(196, 124, 10), puff(p) * e);
                pen.shape(&coin(0.088), c(255, 208, 70), puff(p) * e);
            },
            (Some(Act::Music), true) => for i in 0..many(0.36) {
                let p = round(t * 0.5, i, 147);
                let side = if i % 2 == 0 { 1.0 } else { -1.0 };
                let at = vec2(side * (half * (0.4 + 0.6 * rnd(i + j, 148)) + 0.35 * p) + 0.09 * (t * 1.5 + i as f32).sin(), 0.1 - 1.35 * p);
                pen.sign(if i % 3 == 0 { "\u{1F3B6}" } else { "\u{1F3B5}" }, at, 0.3 + 0.16 * rnd(i, 149), 0.2 * (t * 1.5 + i as f32).sin(), self.other, 0.95 * puff(p) * e);
            },
            (Some(Act::Grow), true) => for k in 1..4 {
                pen.echo(word, 1.0 + 0.13 * k as f32 * smooth(s / self.long), holo::a(self.ink, 0.5 / k as f32 * e));
            },
            (Some(Act::Drunk), true) => for k in [-1.0, 1.0] {
                pen.ghost(word, k * e * vec2(0.14 * (t * 1.9).sin(), 0.08 * (t * 2.7).cos()), holo::a(self.ink, 0.32 * e));
            },
            (Some(Act::Sleep), false) => for i in 0..3 {
                let p = round(t * 0.42, 0, 150) + i as f32 / 3.0;
                let p = p.fract();
                pen.letter("z", vec2(half + 0.1 + 0.5 * p, -0.25 - 0.95 * p), 0.24 + 0.4 * p, 0.2 * (t * 2.0 + i as f32).sin(), self.other, puff(p) * e);
            },
            _ => {
                self.being(pen, word, behind);
                self.nature(pen, word, behind);
                self.vice(pen, word, behind);
            }
        }
    }
}

/// Draws about a word: `on` carries a point of it (ems) to the screen, `em` is how many points an
/// em has, and everything shows as strongly as the word does (`alpha`).
pub(super) struct Pen<'a> {
    pub out: &'a mut Canvas,
    pub on: &'a dyn Fn(Vec2) -> Option<Pos2>,
    pub em: f32,
    pub alpha: f32,
    pub paper: bool,
    /// How the letters stand at this moment (for copies of the word).
    pub each: &'a dyn Fn(Letter, Vec2) -> Option<Pose>,
}

impl Pen<'_> {
    fn shape(&mut self, points: &[Pos2], colour: Color32, strong: f32) {
        if strong * self.alpha > 0.01 {
            let points = points.iter().map(|v| (self.on)(v.to_vec2())).collect::<Option<Vec<Pos2>>>().unwrap_or_default();
            self.out.fill(&points, holo::a(colour, strong.min(1.0) * self.alpha));
            if let Some(line) = self.edge(colour).filter(|_| Rect::from_points(&points).size().max_elem() > 0.08 * self.em) {
                self.out.stroke(&points, true, 0.014 * self.em, holo::a(line, strong.min(1.0) * self.alpha));
            }
        }
    }

    /// The line about what is as light as the paper it stands on.
    fn edge(&self, colour: Color32) -> Option<Color32> {
        (self.paper && holo::contrast(colour, WHITE) < 1.45).then_some(Color32::from_rgb(104, 118, 150))
    }

    fn stroke(&mut self, points: &[Vec2], closed: bool, width: f32, colour: Color32, strong: f32) {
        if strong * self.alpha > 0.01 {
            let points: Option<Vec<Pos2>> = points.iter().map(|v| (self.on)(*v)).collect();
            self.out.stroke(&points.unwrap_or_default(), closed, width * self.em, holo::a(colour, strong.min(1.0) * self.alpha));
        }
    }

    fn line(&mut self, points: &[Vec2], width: f32, colour: Color32, strong: f32) {
        self.stroke(points, false, width, colour, strong);
    }

    fn ring(&mut self, points: &[Vec2], width: f32, colour: Color32, strong: f32) {
        self.stroke(points, true, width, colour, strong);
    }

    /// A soft spot of light, from `core` to `reach` wide.
    fn haze(&mut self, at: Pos2, core: f32, reach: f32, colour: Color32, strong: f32) {
        self.halo(at.to_vec2(), Vec2::splat(core), Vec2::splat(reach), colour, strong);
    }

    /// The same, as wide and as high as they say.
    fn halo(&mut self, at: Vec2, core: Vec2, reach: Vec2, colour: Color32, strong: f32) {
        let on = self.on;
        // (Not where a part of it lies behind the eye.)
        if beings::oval(at, reach).iter().all(|p| on(p.to_vec2()).is_some()) {
            self.out.haze(holo::a(colour, strong.min(1.0) * self.alpha), &|x| beings::oval(at, core + (reach - core) * x).iter().map(|p| on(p.to_vec2()).unwrap_or_default()).collect());
        }
    }

    /// The word's own light about it, `wide` ems far.
    fn glow(&mut self, word: &Text, wide: f32, colour: Color32, strong: f32) {
        // (Out of focus nobody sees it.)
        if self.out.soft == 0.0 {
            let mark = self.out.mark();
            self.ghost(word, Vec2::ZERO, holo::a(colour, strong.min(1.0)));
            self.out.soften(mark, wide * self.em);
        }
    }

    /// What lies between the line `top` and the points `low` gives for it.
    fn sheet(&mut self, top: &[Vec2], low: impl Fn(Vec2) -> Vec2, colour: impl Fn(&Vec2, bool) -> Color32) {
        let (on, n, alpha) = (self.on, top.len(), self.alpha);
        if top.iter().any(|v| on(*v).is_none() || on(low(*v)).is_none()) {
            return;
        }
        self.out.net(n, 7, &|x, y| {
            let v = top[(x * (n - 1) as f32).round() as usize];
            (on(v + (low(v) - v) * y).unwrap_or_default(), colour(&v, false).lerp_to_gamma(colour(&v, true), y).gamma_multiply(alpha))
        });
    }

    fn letter(&mut self, letters: &str, at: Vec2, size: f32, turn: f32, colour: Color32, strong: f32) {
        self.small(Face::Bold, letters, at, size, turn, colour, strong);
    }

    fn sign(&mut self, symbol: &str, at: Vec2, size: f32, turn: f32, colour: Color32, strong: f32) {
        self.small(Face::Symbols, symbol, at, size, turn, colour, strong);
    }

    #[allow(clippy::too_many_arguments)]
    fn small(&mut self, face: Face, letters: &str, at: Vec2, size: f32, turn: f32, colour: Color32, strong: f32) {
        if strong * self.alpha > 0.01 && size > 0.01 {
            let (turn, on) = (Rot2::from_angle(turn), self.on);
            self.out.word(&text(face, letters), size * self.em, holo::a(colour, strong.min(1.0) * self.alpha), Blur::None, &|_, _| Some(STILL), &|v| on(at + turn * (v * size)));
        }
    }

    /// One of his own pictures (`type_::drawn`) with its middle at `at`, as wide as `way.0` says (a
    /// mirror image below 0) and turned by `way.1`, its colour running from its top to its foot.
    fn picture(&mut self, path: &'static str, at: Vec2, size: f32, way: (f32, f32), [top, foot]: [Color32; 2], strong: f32) {
        if strong * self.alpha > 0.01 && size > 0.01 {
            let (picture, turn, on) = (drawn(path), Rot2::from_angle(way.1), self.on);
            let [up, down] = picture.reach();
            self.out.shade = Some(Box::new(move |v| holo::mix(top, foot, (v.y + up) / (up + down).max(0.01))));
            self.out.word(&picture, size * self.em, holo::a(WHITE, strong.min(1.0) * self.alpha), Blur::None, &|_, _| Some(STILL), &|v| on(at + turn * (vec2(v.x * way.0, v.y) * size)));
            self.out.shade = None;
            if let Some(line) = self.edge(top) {
                self.frame(path, at, size, way, 0.014, line, strong);
            }
        }
    }

    /// The lines of such a picture, `width` broad.
    #[allow(clippy::too_many_arguments)]
    fn frame(&mut self, path: &'static str, at: Vec2, size: f32, way: (f32, f32), width: f32, colour: Color32, strong: f32) {
        if strong * self.alpha > 0.01 && size > 0.01 {
            let (turn, on) = (Rot2::from_angle(way.1), self.on);
            self.out.outline(&drawn(path), size * self.em, holo::a(colour, strong.min(1.0) * self.alpha), width * self.em, 1.0, &|v| on(at + turn * (vec2(v.x * way.0, v.y) * size)));
        }
    }

    /// The word itself once more, moved by `by`, in one colour.
    fn ghost(&mut self, word: &Text, by: Vec2, colour: Color32) {
        let on = self.on;
        self.out.word(word, self.em, colour.gamma_multiply(self.alpha), Blur::None, self.each, &|v| on(v + by));
    }

    /// Its outline, `grown` as large.
    fn echo(&mut self, word: &Text, grown: f32, colour: Color32) {
        // (Out of focus nobody sees a line.)
        if self.out.soft > 0.0 {
            return;
        }
        let on = self.on;
        self.out.outline(word, self.em, colour.gamma_multiply(self.alpha), 0.02 * self.em, 1.0, &|v| on(v * grown));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The balls in "Big Balls" and the stitches in "Dr. Stein" stood still while their words moved (Sir, 2026-12-31).
    #[test]
    fn what_lies_on_a_word_moves_with_it() {
        let word = text(Face::Serif, "Balls");
        // (Held for long, and sung for the second time.)
        let doing = Doing { act: None, j: 0, n: word.letters.len(), wide: word.width, s: 1.0, long: 1.5, on: 1.0, held: 1.0, again: 1, t: 4.0, ink: WHITE, other: WHITE, paper: false, light: 0.0, fit: 1.0 };
        let (rests, moves) = (Carried::by(None, &word), Carried::by(Some(doing), &word));
        assert!(rests.rests() && !moves.rests());
        for (i, (shape, at)) in word.letters.iter().enumerate() {
            let mid = *at + shape.mid;
            let by = doing.pose(Letter { i, n: doing.n }, mid.x).unwrap().by;
            let letter = doing.whole()(mid + by);
            assert!((letter - mid).length() > 0.02, "letter {i} moves");
            for to in [To::Letter(i), To::Letters] {
                assert!((moves.at(mid, to).0 - letter).length() < 1e-4, "{to:?} of letter {i}");
            }
            assert!((moves.at(mid, To::Word).0 - doing.whole()(mid + vec2(by.x, 0.0))).length() < 1e-4, "along the word at letter {i}");
            assert_eq!(rests.at(mid, To::Letters), (mid, 1.0));
        }
        // What lies along the word is neither torn nor squeezed anywhere.
        let along: Vec<_> = (-150..=150).map(|x| moves.at(vec2(x as f32 / 100.0, 0.6), To::Word).0).collect();
        for step in along.windows(2).map(|p| (p[1] - p[0]).length() / 0.01) {
            assert!((1.0..1.35).contains(&step), "{step}");
        }
    }
}
