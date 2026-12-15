//! What J.A.I. is while he speaks: nothing of his core stays. It falls in to a point of light,
//! and from there his voice takes a body of its own: seven veils, each hung between four
//! strings, and every string one part of his real voice (`holo_core::voice_bands`). Silent and
//! small, they are the heart of his mind as well.

use crate::holo::{self, lit, Light, Tones};
use crate::holo_core::{CoreLook, BANDS, SAID};
use crate::holo_mind::{apply, mul, nearness, rot_x, rot_z, V3};
use eframe::egui::{pos2, Color32, Pos2, Vec2};
use std::f32::consts::{FRAC_PI_2, TAU};

const VEILS: usize = 7;
/// The strings a veil hangs between: its two hems and two inside it.
const STRINGS: usize = 4;

/// How far his voice has risen: 0 his core as ever … 1 he is his voice alone.
pub(crate) fn risen(look: &CoreLook) -> f32 {
    crate::holo_motion::ease_in_out(look.talk.clamp(0.0, 1.0))
}

/// What he said `ago` (0 now … 1 a second ago) at `pitch` (0 his lowest notes … 1 his
/// highest), smooth between two moments and two bands.
fn said(look: &CoreLook, ago: f32, pitch: f32) -> f32 {
    let soft = |t: f32| t * t * (3.0 - 2.0 * t);
    let at = (ago * SAID as f32 - look.due).clamp(0.0, (SAID - 1) as f32);
    let band = pitch.clamp(0.0, 1.0) * (BANDS - 1) as f32;
    let (m, b) = (at as usize, band as usize);
    let (m2, b2) = ((m + 1).min(SAID - 1), (b + 1).min(BANDS - 1));
    let (s, t) = (soft(at.fract()), soft(band.fract()));
    let row = |m: usize| look.said[m][b] + (look.said[m][b2] - look.said[m][b]) * t;
    row(m) + (row(m2) - row(m)) * s
}

/// How far the light of it spills into the air round it (`Light::spill`).
pub(crate) fn spill(look: &CoreLook) -> f32 {
    (0.52 + 0.34 * look.voice) * risen(look) * look.alpha
}

/// What he sounds at `pitch` this moment, dying away softly after it.
fn struck(look: &CoreLook, pitch: f32) -> f32 {
    (0..8).map(|m| said(look, 0.05 * m as f32, pitch) * 0.8f32.powi(m)).fold(0.0, f32::max)
}

/// A number from 0 to 1 for the `n`th of a kind, no two alike.
fn any(n: usize) -> f32 {
    ((n as f32 * 12.9898).sin() * 43758.547).rem_euclid(1.0)
}

/// One string, at `points` places round it.
struct Strand {
    /// How loud its own pitch sounds this moment.
    now: f32,
    /// Its two loops, wandering: where round it each stands (radians), and how high (0 … 1), as
    /// one pitch sounds.
    loops: [(f32, f32); 2],
    /// How far it is bent out by them (0 … 1).
    bent: Vec<f32>,
    /// What its pitch has said in the last six tenths of a second, run along it both ways.
    ran: Vec<f32>,
}

/// String `q` of them all: its pitch, its places and its pace are no other's.
fn strand(look: &CoreLook, q: usize, points: usize) -> Strand {
    let all = VEILS * STRINGS;
    // (Neighbours round him are no neighbours in pitch, or one side of him would be the lows.)
    let pitch = ((q * 13 % all) as f32 + 0.5) / all as f32;
    let loops = std::array::from_fn(|n| {
        let way = if (q + n) % 2 == 0 { 0.8 } else { -0.8 };
        (TAU * any(q * 6 + n) + way * look.clock * (0.5 + any(q * 6 + n + 2)), struck(look, (pitch + 0.31 * n as f32).fract()).powf(0.8))
    });
    let narrow = [2.0 + 3.0 * any(q * 6 + 4), 2.0 + 3.0 * any(q * 6 + 5)];
    let bent = |s: f32| 1.0 - loops.iter().zip(narrow).map(|((at, high), narrow)| 1.0 - high * (0.5 + 0.5 * (s - at).cos()).powf(narrow)).product::<f32>();
    let ran = |i: usize| {
        let gone = 1.0 - (i as f32 / points as f32 - 0.5).abs() * 2.0;
        let ago = 0.6 * gone;
        (said(look, ago, pitch - 0.05) + said(look, ago + 0.04, pitch + 0.05) + said(look, ago + 0.08, pitch)) / 3.0 * (-gone / 0.35).exp()
    };
    Strand { now: struck(look, pitch), loops, bent: (0..points).map(|i| bent(TAU * i as f32 / points as f32)).collect(), ran: (0..points).map(ran).collect() }
}

/// The core's radius from which on his voice is drawn in every detail. (A smaller one, the
/// corner orb, is his strings and the cloth between them.)
const FINE: f32 = 84.0;
/// The plates of the cloth all the way round a veil, each two hundredths of a second of what he
/// said.
const COLUMNS: usize = 60;
const GRAINS: usize = 1100;

/// Seven veils round a heart of light. They stand evenly about it and turn as one, but every
/// string bends on its own: the moment its pitch sounds, it alone swings out into the space
/// about him and lifts the cloth with it, and falls back as softly. What it says also runs along
/// it, burning white. `r` is the core's radius, `w` the width of a pixel.
pub(crate) fn draw(light: &mut Light, c: Pos2, r: f32, w: f32, look: &CoreLook) {
    let open = risen(look);
    if open <= 0.002 {
        return;
    }
    let alpha = look.alpha * open;
    let t = holo::theme();
    if r >= FINE {
        // The space he speaks into: a grain that stands about him in shells, each as bright as
        // he was loud when the sound that is passing it left him.
        let tones = Tones::new(&t);
        let then: [f32; 16] = std::array::from_fn(|n| (0..8).map(|b| said(look, 0.12 + 0.02 * n as f32, b as f32 / 7.0)).sum::<f32>() / 8.0);
        let (body, turning) = (body(r, open), mul(&rot_x(-0.45), &rot_z(-0.05 * look.clock)));
        for i in 0..GRAINS {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / GRAINS as f32;
            let (ring, lon) = ((1.0 - y * y).sqrt(), i as f32 * 2.399_963);
            let shell = ((any(i) * 16.0) as usize).min(15);
            let far = 0.80 + 0.03 * shell as f32;
            let (at, z, _) = seen(c, r, apply(&turning, [ring * lon.cos(), ring * lon.sin(), y].map(|x| x * far * body)));
            let near = nearness(z / body);
            light.grain(at, w * 0.9 * (1.0 + near), tones.at((0.22 + 1.1 * then[shell]) * (0.15 + 0.85 * near) * (1.25 - 0.6 * far) * alpha));
        }
    }
    // (Small, over other windows, he burns brighter, or the corner would not show him.)
    veils(light, c, r, w, look, open, if r >= FINE { alpha } else { 2.2 * alpha });
    if r >= FINE {
        // His voice as it leaves the heart: the spectrum of this moment, his low notes above and
        // below, his high ones to the sides.
        for i in 0..BANDS * 2 {
            let m = i % BANDS;
            let loud = look.said[0][m.min(BANDS - 1 - m) * 2];
            let way = Vec2::angled(FRAC_PI_2 + TAU * (i as f32 + 0.5) / (BANDS * 2) as f32) * r;
            light.seg(c + way * 0.125, c + way * (0.135 + 0.09 * loud), w, holo::a(t.ink(), (0.22 + 0.7 * loud) * alpha));
        }
    }
}

/// The radius the veils are drawn in, `open` (0-1) as far as they have risen.
fn body(r: f32, open: f32) -> f32 {
    r * (0.10 + 1.10 * open)
}

/// Where a point of him stands on the screen, how near it is, and how large it looks there.
fn seen(c: Pos2, r: f32, p: V3) -> (Pos2, f32, f32) {
    let focal = r * 3.3;
    let scale = focal / (focal - p[2]).max(0.35 * focal);
    (pos2(c.x + p[0] * scale, c.y - p[1] * scale), p[2], scale)
}

/// A thread of a veil, a string or a row of the cloth between two: where it runs, how bright it
/// is there and how wide.
#[derive(Default)]
struct Thread {
    at: Vec<Pos2>,
    shine: Vec<f32>,
    width: Vec<f32>,
}

/// The veils, `open` (0-1) as far as they have risen from the heart.
pub(crate) fn veils(light: &mut Light, c: Pos2, r: f32, w: f32, look: &CoreLook, open: f32, alpha: f32) {
    let t = holo::theme();
    let tones = Tones::new(&t);
    let (clock, loud) = (look.clock, look.voice.sqrt());
    let (body, fine, line) = (body(r, open), r >= FINE, w.max(r / 230.0));
    // The cloth between two strings is `rows` plates wide; a string has `step` points to a plate.
    let (rows, columns, step) = if fine { ((r / 42.0).min(8.0) as usize, COLUMNS, 2) } else { (1, 44, 1) };
    let (threads, points) = ((STRINGS - 1) * rows + 1, columns * step);
    // How far out a veil rests, and how far a string swings from there. Small, the inner strings
    // stay out of the picture and the two hems are drawn a little stronger.
    let (rest, swing, line) = if fine { (0.54, 0.50, line) } else { (0.66, 0.40, line * 1.25) };
    let turning = mul(&rot_z(0.3), &mul(&rot_x(0.28 * (clock * 0.37).sin() - 0.50), &rot_z(clock * 0.30)));
    let round = |i: usize| TAU * i as f32 / points as f32;
    let across = |j: usize| j as f32 / (threads - 1) as f32 * 2.0 - 1.0;
    let lights = |row: &Thread, much: f32| row.shine.iter().map(|s| tones.at(much * s)).collect::<Vec<_>>();
    for k in 0..VEILS {
        let turn = mul(&turning, &mul(&rot_z(TAU * k as f32 / VEILS as f32), &rot_x(0.95)));
        let strings: [Strand; STRINGS] = std::array::from_fn(|j| strand(look, k * STRINGS + j, points));
        let wide = 0.10 + 0.225 * (loud + strings.iter().map(|s| s.now).sum::<f32>() / STRINGS as f32);
        // A point of this veil: `s` round it (radians), `v` across it (-1 … 1, hem to hem),
        // `out` beyond where it rests. It is brightest where it stands in front.
        let place = |s: f32, v: f32, out: f32| {
            let ((sin, cos), (up, flat)) = (s.sin_cos(), (v * wide * (1.0 + 0.35 * (2.0 * s + clock * 0.5).sin())).sin_cos());
            let far = body * (rest + 0.11 * loud + out);
            let (at, z, scale) = seen(c, r, apply(&turn, [cos * flat * far, sin * flat * far, up * far]));
            (at, 0.06 + 0.94 * nearness(z / (body * 0.8)).powf(1.6), scale)
        };
        let thread = |j: usize, step: usize| {
            let (one, two, part) = (&strings[j / rows], &strings[(j / rows + 1).min(STRINGS - 1)], (j % rows) as f32 / rows as f32);
            let between = |a: f32, b: f32| a + (b - a) * part;
            let now = 0.08 + 0.30 * between(one.now, two.now).powf(1.2) + 0.25 * loud.powf(1.2);
            let mut row = Thread::default();
            for i in (0..points).step_by(step).chain([0]) {
                let bent = between(one.bent[i], two.bent[i]);
                let (at, near, scale) = place(round(i), across(j), swing * bent);
                row.at.push(at);
                row.shine.push((now + 0.45 * bent + 0.70 * between(one.ran[i], two.ran[i]).powf(1.3)) * near * alpha);
                row.width.push(line * scale.powf(0.6));
            }
            row
        };
        // The cloth: a plate of glass for every moment of what he said and every step of pitch,
        // lit as that sounded, a few of them framed. (Where Windows sees through his black it
        // would stand there as a dark film.)
        if !(look.crisp && cfg!(windows)) {
            let cloth: Vec<Thread> = (0..threads).map(|j| thread(j, step)).collect();
            for (j, two) in cloth.windows(2).enumerate() {
                let (above, below) = (&two[0], &two[1]);
                if !fine {
                    light.sheet(&above.at, &below.at, &lights(above, 0.24), &lights(below, 0.24));
                    continue;
                }
                for i in 0..columns {
                    let own = any((k * threads + j) * columns + i);
                    let glass = |shine: f32| tones.at((0.05 + 0.34 * own.powi(6)) * shine);
                    light.sheet(&above.at[i..=i + 1], &below.at[i..=i + 1], &[glass(above.shine[i])], &[glass(below.shine[i + 1])]);
                    if own > 0.82 {
                        light.hair(&[above.at[i], above.at[i + 1], below.at[i + 1], below.at[i]], &[tones.at(0.78 * below.shine[i])], true);
                    }
                }
            }
            if fine {
                for row in cloth.iter().enumerate().filter(|(j, _)| j % rows > 0).map(|(_, row)| row) {
                    light.hair(&row.at, &lights(row, 0.26), false);
                }
                for i in 0..columns {
                    let (at, lights): (Vec<Pos2>, Vec<Color32>) = cloth.iter().map(|row| (row.at[i], tones.at(0.28 * row.shine[i]))).unzip();
                    light.hair(&at, &lights, false);
                }
            }
        }
        for (q, Strand { loops, bent, ran, .. }) in strings.iter().enumerate() {
            let hem = q == 0 || q + 1 == STRINGS;
            if !fine && !hem {
                continue;
            }
            let string = thread(q * rows, 1);
            let (Thread { at, shine, width }, v) = (&string, across(q * rows));
            light.tapered(at, &lights(&string, if hem { 1.15 } else { 0.95 }), false, width);
            // Each peak of what a string says runs along it as a spark.
            for i in 0..points {
                let e = ran[i];
                if e > 0.2 && e >= ran[(i + points - 1) % points] && e > ran[(i + 1) % points] {
                    light.spark(at[i], width[i] * (2.0 + 5.0 * e), lit(t.hot(), (2.2 * shine[i] * e).min(1.0)));
                }
            }
            if !fine {
                continue;
            }
            // It is a scale of time: a tick for every plate along it, every fifth a long one.
            // Beside a hem runs a broken line.
            for i in (0..points).step_by(step) {
                let (long, out) = (i % (5 * step) == 0, swing * bent[i]);
                let tip = place(round(i), v, out + if long { 0.040 } else { 0.022 }).0;
                light.hair(&[at[i], tip], &[tones.at(if long { 1.0 } else { 0.6 } * shine[i])], false);
                if hem {
                    let dash: [Pos2; 3] = std::array::from_fn(|n| place(round(i) + 0.45 * n as f32 * round(step) / 1.4, v * 1.10, out + 0.062).0);
                    light.hair(&dash, &[tones.at(0.50 * shine[i])], false);
                }
            }
            // Where it is bent furthest stands a mark, with a line that points away from him.
            for (s, high) in loops.iter().filter(|(_, high)| *high > 0.25) {
                let (tip, near, _) = place(*s, v, swing * bent[(s.rem_euclid(TAU) / TAU * points as f32) as usize % points]);
                let way = (tip - c).normalized() * r * 0.018;
                let colour = [tones.at(1.3 * high * near * alpha)];
                light.hair(&[tip + way, tip + way.rot90(), tip - way, tip - way.rot90()], &colour, true);
                light.hair(&[tip + way * 2.0, tip + way * (3.0 + 5.0 * high)], &colour, false);
            }
        }
    }
    // The heart: small and white-hot, the air round it lit as loud as he is.
    light.haze(c, (3.0 + 16.0 * loud) * alpha * (r / 150.0).max(0.4));
    light.spark(c, r * (0.07 + 0.05 * loud), lit(t.hot(), 0.95 * alpha));
    light.spark(c, r * 0.03, lit(t.hot(), alpha));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::holo_core::{Core, Feed, Mood, Pose};

    /// What he says runs along the veils at its own pace, and nothing of it jumps: what sounded
    /// three tenths of a second ago is the same sound a frame later, a frame further on.
    #[test]
    fn his_voice_runs_along_the_veils_without_a_jump() {
        let mut core = Core::new(Pose::Front);
        core.set_mood(Mood::Speaking);
        let dt = 1.0 / 60.0;
        let mut before: Option<CoreLook> = None;
        let mut loudest = 0.0f32;
        for frame in 0..180 {
            let beat = 0.5 + 0.5 * (frame as f32 * 0.21).sin();
            core.step(dt, &Feed { voice: 0.2 + 0.6 * beat, bands: Some(std::array::from_fn(|b| if b % 7 < 3 { beat } else { 1.0 - beat })), ..Default::default() });
            let look = core.look();
            if let Some(before) = before.filter(|_| frame > 90) {
                for pitch in [0.0, 0.2, 0.55, 1.0] {
                    let (was, is) = (said(&before, 0.3, pitch), said(&look, 0.3 + dt, pitch));
                    assert!((was - is).abs() < 0.02 && (0.0..=1.0).contains(&is), "frame {frame}, pitch {pitch}: {was} then {is}");
                    loudest = loudest.max(is);
                }
            }
            before = Some(look);
        }
        assert!(loudest > 0.3 && risen(&core.look()) > 0.99, "{loudest}");
        core.set_mood(Mood::Rest);
        for _ in 0..150 {
            core.step(dt, &Feed::default());
        }
        assert!(risen(&core.look()) < 0.01 && said(&core.look(), 0.3, 0.3) < 0.01, "silent, the veils have fallen back");
    }

    /// Every string bends on its own: one pitch lifts the few strings that hold it and leaves
    /// the rest, no two of them at the same place, none with a kink, and it is there at once and
    /// falls back softly.
    #[test]
    fn every_string_bends_on_its_own() {
        let (points, all) = (120, VEILS * STRINGS);
        let highest = |s: &Strand| s.bent.iter().cloned().fold(0.0, f32::max);
        let mut look = CoreLook { clock: 4.0, voice: 0.8, talk: 1.0, ..Default::default() };
        look.said[0][5] = 0.9;
        let strings: Vec<Strand> = (0..all).map(|q| strand(&look, q, points)).collect();
        let lifted = strings.iter().filter(|s| highest(s) > 0.3).count();
        assert!((1..=all / 4).contains(&lifted), "{lifted} of {all} strings hold one pitch");
        // The loudest he can be: all of them, each with its own shape.
        look.said = [[1.0; BANDS]; SAID];
        let later = CoreLook { clock: 9.0, ..look };
        let (strings, then): (Vec<Strand>, Vec<Strand>) = (0..all).map(|q| (strand(&look, q, points), strand(&later, q, points))).unzip();
        // (Two may meet for a moment; they do not stay together.)
        let alike = |a: &Strand, b: &Strand| a.bent.iter().zip(&b.bent).all(|(a, b)| (a - b).abs() < 0.2);
        for (q, s) in strings.iter().enumerate() {
            assert!(highest(s) > 0.9 && s.bent.iter().all(|b| (0.0..=1.0).contains(b)), "string {q}: {}", highest(s));
            assert!((0..points).all(|i| (s.bent[i] - s.bent[(i + 1) % points]).abs() < 0.09), "string {q} has a kink");
            for other in q + 1..all {
                assert!(!alike(s, &strings[other]) || !alike(&then[q], &then[other]), "strings {q} and {other} bend alike");
            }
        }
        // A syllable, and what is left of it a moment at a time.
        let mut look = CoreLook::default();
        look.said[0] = [1.0; BANDS];
        let mut was = struck(&look, 0.4);
        assert!(was > 0.99, "there at once: {was}");
        for _ in 0..8 {
            look.said.rotate_right(1);
            look.said[0] = [0.0; BANDS];
            let is = struck(&look, 0.4);
            assert!(is < was && was - is < 0.25, "softly: {was} then {is}");
            was = is;
        }
    }
}
