//! While he speaks, a bright line and fine threads follow the sound at his speaker.
//! The veils at the heart of his resting mind stay there.

use crate::holo::{self, lit, Light, Tones};
use crate::holo_core::{CoreLook, BANDS, SAID};
use crate::holo_mind::{apply, mul, nearness, rot_x, rot_z};
use eframe::egui::{pos2, vec2, Color32, Id, Painter, Pos2, Rect};
use std::f32::consts::TAU;

const VEILS: usize = 7;
/// The strings a veil hangs between: its two hems and four inside it.
const STRINGS: usize = 6;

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

/// What he sounds at `pitch` this moment, dying away softly after it.
fn struck(look: &CoreLook, pitch: f32) -> f32 {
    (0..8).map(|m| said(look, 0.05 * m as f32, pitch) * 0.8f32.powi(m)).fold(0.0, f32::max)
}

/// One string, at `points` places round it.
struct Strand {
    /// How loud its own pitch sounds this moment.
    now: f32,
    /// How far it is bent out (0 … 1): two loops, wandering, each as high as one pitch sounds.
    bent: Vec<f32>,
    /// What its pitch has said in the last six tenths of a second, run along it both ways.
    ran: Vec<f32>,
    /// Its sound wave: how far each place of it stands off its line (a share of the veils'
    /// radius), what it said carried outward on crests of its own that run with the sound.
    wave: Vec<f32>,
}

/// String `q` of them all: its pitch, its places and its pace are no other's.
fn strand(look: &CoreLook, q: usize, points: usize) -> Strand {
    let all = VEILS * STRINGS;
    // (Neighbours round him are no neighbours in pitch, or one side of him would be the lows.)
    let pitch = ((q * 13 % all) as f32 + 0.5) / all as f32;
    let any = |n: usize| (((q * 6 + n) as f32 * 12.9898).sin() * 43758.547).rem_euclid(1.0);
    let loops: [(f32, f32, f32); 2] = std::array::from_fn(|n| {
        let way = if (q + n) % 2 == 0 { 0.8 } else { -0.8 };
        let at = TAU * any(n) + way * look.clock * (0.5 + any(n + 2));
        (at, struck(look, (pitch + 0.31 * n as f32).fract()).powf(0.8), 2.0 + 3.0 * any(n + 4))
    });
    let bent = |s: f32| 1.0 - loops.iter().map(|(at, high, narrow)| 1.0 - high * (0.5 + 0.5 * (s - at).cos()).powf(*narrow)).product::<f32>();
    // (How far the sound at place `i` has come from where the string starts: 0 … 1 where its two
    // ways meet, six tenths of a second later.)
    let gone = |i: usize| 1.0 - (i as f32 / points as f32 - 0.5).abs() * 2.0;
    let ran = |i: usize| {
        let (gone, ago) = (gone(i), 0.6 * gone(i));
        (said(look, ago, pitch - 0.05) + said(look, ago + 0.04, pitch + 0.05) + said(look, ago + 0.08, pitch)) / 3.0 * (-gone / 0.35).exp()
    };
    // Its crests: how many on each way, and where they stand; at most one for every six places.
    let own = |n: usize| (((all * 6 + q * 2 + n) as f32 * 12.9898).sin() * 43758.547).rem_euclid(1.0);
    let (crests, shift) = ((4.0 + 2.0 * own(0)).min(points as f32 / 12.0), own(1));
    // (Flat where it starts and where its two ways meet, or the string would have a corner there.)
    let ends = |x: f32| (x / 0.1).clamp(0.0, 1.0).powi(2) * (3.0 - 2.0 * (x / 0.1).clamp(0.0, 1.0));
    let wave = |i: usize| {
        let gone = gone(i);
        0.06 * said(look, 0.6 * gone, pitch) * ends(gone) * ends(1.0 - gone) * (TAU * (crests * (gone - look.clock / 0.6) + shift)).sin()
    };
    Strand {
        now: struck(look, pitch),
        bent: (0..points).map(|i| bent(TAU * i as f32 / points as f32)).collect(),
        ran: (0..points).map(ran).collect(),
        wave: (0..points).map(wave).collect(),
    }
}

/// Six traces around the bright one. On the board two finer threads run between
/// each pair. A small orb keeps the same seven main curves at the same pitches.
const TRACES: usize = 7;
const SAMPLES: usize = 240;

pub(crate) fn paint(p: &Painter, id: Id, c: Pos2, r: f32, look: &CoreLook, open: f32) {
    let alpha = look.alpha * open;
    if alpha <= 0.002 || r < 4.0 {
        return;
    }
    let tones = Tones::new(&holo::theme());
    let mut light = if look.crisp {
        crate::holo_core::glow(p, id, c, r, true)
    } else {
        Light::glowing(p, id, Rect::from_center_size(c, vec2(3.0 * r, 1.65 * r)), (r as usize).clamp(44, 176))
    };
    let small = r < 84.0;
    let stride = if small { 1 } else { 3 };
    let last = (TRACES - 1) * stride;
    let steps = ((r * 0.67) as usize).clamp(56, SAMPLES);
    let radius = r * (0.12 + 0.88 * open);
    let width = holo::px(p).max(r / 405.0);
    let (t, loud) = (look.clock, look.voice.sqrt());
    light.spill = if small { 0.26 } else { 0.17 };
    let mut points = [Pos2::ZERO; SAMPLES + 1];
    let mut colours = [Color32::TRANSPARENT; SAMPLES + 1];
    // Carry the last few syllables out towards both ends. All threads share the
    // low and middle registers. The other part of each wave is its own pitch.
    let mut body = [0.0; SAMPLES + 1];
    let x_at = |i| 2.0 * i as f32 / steps as f32 - 1.0;
    for (i, b) in body[..=steps].iter_mut().enumerate() {
        let delay = 0.36 * x_at(i).abs();
        *b = 0.45 * loud + 0.29 * said(look, delay, 0.26) + 0.26 * said(look, delay, 0.54);
    }
    // On a transparent desktop the front line must cover its fainter neighbours.
    let mid = last / 2;
    for j in (0..mid).chain((mid..=last).rev()) {
        let (lead, trace) = (j * 2 == last, j % stride == 0);
        let q = j as f32 / last as f32;
        let z = 2.0 * q - 1.0;
        let pitch = 0.06 + 0.86 * q;
        let now = look.bands[(pitch * (BANDS - 1) as f32).round() as usize] * loud;
        let hit = said(look, 0.05 + q * 0.11, pitch);
        let phase = q * 10.0;
        for i in 0..=steps {
            let x = x_at(i);
            let edge = 1.0 - x * x;
            let a = said(look, 0.36 * x.abs() + 0.07 * q, pitch);
            let b = body[i];
            let fold = (0.28 * b + 0.008) * (8.1 * x - 4.9 * t + 2.2 * z + 1.35 * b).sin()
                + (0.075 * b + 0.018 * a) * ((16.0 + 2.6 * z) * x + 5.4 * t + 0.8 * z + 0.7 * hit).sin();
            let peak = 0.70 * ((12.0 + 2.7 * z) * x - 5.8 * t + phase + 0.2 * hit).sin()
                + 0.28 * (23.5 * x + 8.9 * t - 2.0 * phase + 0.7 * now).sin()
                + (0.06 + 0.12 * now) * (42.7 * x - 10.0 * t + phase).sin();
            let wave = peak * (0.19 * b + 0.18 * a + 0.13 * now);
            let height = if lead { wave } else { 0.72 * fold + 0.43 * wave + z * 0.013 };
            let shine = if lead { 0.92 + 0.1 * a } else if trace { 0.34 + 0.28 * b + 0.15 * a + 0.15 * now } else { 0.16 + 0.12 * b + 0.04 * now };
            points[i] = c + vec2(1.29 * x, height * edge * edge * if small { 1.6 } else { 1.0 }) * radius;
            colours[i] = tones.at(shine * (0.43 + 0.57 * edge)).gamma_multiply(alpha * (5.2 * edge).min(1.0));
        }
        let weight = if lead { if small { 1.38 } else { 2.15 } } else if trace { 1.10 } else { 0.83 };
        light.ribbon(&points[..=steps], &colours[..=steps], false, width * weight);
    }
    light.paint(p);
}

/// The veils at the centre of the quiet mind.
pub(crate) fn veils(light: &mut Light, c: Pos2, r: f32, w: f32, look: &CoreLook, alpha: f32) {
    let t = holo::theme();
    let tones = Tones::new(&t);
    let (clock, loud) = (look.clock, look.voice.sqrt());
    let (body, focal) = (r * 1.2, r * 3.3);
    // (The cloth between two strings: a row of it for every fine thread.)
    let (rows, points) = ((r / 84.0).clamp(1.0, 4.0) as usize, (r * 0.6).clamp(44.0, 132.0) as usize);
    let line = w.max(r / 230.0);
    let turning = mul(&rot_z(0.3), &mul(&rot_x(0.28 * (clock * 0.37).sin() - 0.50), &rot_z(clock * 0.30)));
    for k in 0..VEILS {
        let turn = mul(&rot_z(TAU * k as f32 / VEILS as f32), &rot_x(0.95));
        let strings: [Strand; STRINGS] = std::array::from_fn(|j| strand(look, k * STRINGS + j, points));
        let wide = 0.10 + 0.45 * 0.5 * (loud + strings.iter().map(|s| s.now).sum::<f32>() / STRINGS as f32);
        // Each thread of the veil, a string or the cloth between two of them: where it runs,
        // how bright it is there, and how wide.
        let threads = (STRINGS - 1) * rows + 1;
        let mut veil: Vec<(Vec<Pos2>, Vec<f32>, Vec<f32>)> = Vec::with_capacity(threads);
        for j in 0..threads {
            let v = j as f32 / (threads - 1) as f32 * 2.0 - 1.0;
            let (one, two, part) = (&strings[j / rows], &strings[(j / rows + 1).min(STRINGS - 1)], (j % rows) as f32 / rows as f32);
            let between = |a: f32, b: f32| a + (b - a) * part;
            let now = 0.08 + 0.30 * between(one.now, two.now).powf(1.2) + 0.25 * loud.powf(1.2);
            let mut thread = (Vec::with_capacity(points + 1), Vec::with_capacity(points + 1), Vec::with_capacity(points + 1));
            for i in (0..points).chain([0]) {
                let s = TAU * i as f32 / points as f32;
                let bent = between(one.bent[i], two.bent[i]);
                let fold = v * wide * (1.0 + 0.35 * (2.0 * s + clock * 0.5).sin());
                let d = apply(&turn, [s.cos() * fold.cos(), s.sin() * fold.cos(), fold.sin()]);
                let p = apply(&turning, d.map(|x| x * body * (0.54 + 0.11 * loud + 0.50 * bent + between(one.wave[i], two.wave[i]))));
                let scale = focal / (focal - p[2]).max(0.35 * focal);
                // (It is brightest where it stands in front.)
                let near = 0.10 + 0.90 * nearness(p[2] / (body * 0.8));
                thread.0.push(pos2(c.x + p[0] * scale, c.y - p[1] * scale));
                thread.1.push((now + 0.45 * bent + 0.70 * between(one.ran[i], two.ran[i]).powf(1.3)) * near * alpha);
                thread.2.push(line * scale.powf(0.6));
            }
            veil.push(thread);
        }
        let lit_by = |j: usize, much: f32| veil[j].1.iter().map(|s| tones.at(much * s)).collect::<Vec<_>>();
        // The cloth, the faintest light of it. (Where Windows sees through his black it would
        // stand there as a dark film.)
        if !(look.crisp && cfg!(windows)) {
            for j in 1..threads {
                light.sheet(&veil[j - 1].0, &veil[j].0, &lit_by(j - 1, 0.24), &lit_by(j, 0.24));
            }
        }
        for (j, (at, _, widths)) in veil.iter().enumerate() {
            let much = if j % rows > 0 { 0.12 } else if j == 0 || j + 1 == threads { 1.0 } else { 0.8 };
            light.tapered(at, &lit_by(j, much), false, widths);
        }
        // Each peak of what a string says runs along it as a spark.
        for (Strand { ran, .. }, (at, shine, widths)) in strings.iter().zip(veil.iter().step_by(rows)) {
            for i in 0..points {
                let e = ran[i];
                if e > 0.2 && e >= ran[(i + points - 1) % points] && e > ran[(i + 1) % points] {
                    light.spark(at[i], widths[i] * (2.0 + 5.0 * e), lit(t.hot(), (2.2 * shine[i] * e).min(1.0)));
                }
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

    #[test]
    fn speaking_lines_follow_the_voice_and_the_selected_theme_on_both_cores() {
        use crate::holo_core::{paint, CoreStyle};
        use crate::holo_theme;
        use eframe::egui::{self, Vec2};
        let _picture = holo_theme::look_for_pictures();
        let mut core = Core::new(Pose::Front);
        core.set_mood(Mood::Speaking);
        for _ in 0..100 {
            core.step(1.0 / 60.0, &Feed { voice: 0.78, bands: Some([0.6; BANDS]), ..Default::default() });
        }
        for (size, crisp) in [(112.0, true), (640.0, false)] {
            let mut snap = crate::ui_snapshot::Snapshot::new(Vec2::splat(size));
            let centre = snap.screen().center();
            for style in [CoreStyle::Simple, CoreStyle::Complex] {
                for name in ["graphite", "stark_gold", "arc_reactor", "mono"] {
                    let theme = holo_theme::preset(name).unwrap();
                    let _wear = holo_theme::wear(Some(theme));
                    let mut draw = |look: CoreLook| {
                        let image = snap.render(2, |ctx| {
                            let p = ctx.layer_painter(egui::LayerId::background());
                            let radius = size * if style == CoreStyle::Simple { 0.32 } else { 0.24 };
                            paint(&p, Id::new("speech"), style, centre, radius, &CoreLook { crisp, ..look });
                        });
                        assert_eq!(holo::theme(), theme);
                        let mut lit = Rect::NOTHING;
                        let mut warmth = 0i64;
                        for y in 0..image.height {
                            for x in 0..image.width {
                                let [r, g, b] = image.pixel(x, y);
                                if r.max(g).max(b) >= 70 {
                                    lit.extend_with(pos2(x as f32, y as f32));
                                    warmth += r as i64 - b as i64;
                                }
                            }
                        }
                        assert!(lit.width() > 0.5 * size && lit.height() < 0.5 * size);
                        assert!(snap.screen().shrink(1.0).contains_rect(lit));
                        (lit.height(), warmth)
                    };
                    let (height, warmth) = draw(core.look());
                    let (quiet, _) = draw(CoreLook { talk: 1.0, ..Default::default() });
                    assert!(height > quiet * 2.0, "{name} {style:?}: {height} vs {quiet}");
                    if name != "mono" {
                        assert_eq!(warmth > 0, name == "stark_gold", "{name} {style:?}: {warmth}");
                    }
                }
            }
        }
    }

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

    /// Each string carries what it said as a sound wave: straight while he is silent, crests only
    /// as far as the sound has come, no corner anywhere, running outward with the sound, and no
    /// two strings alike.
    #[test]
    fn every_string_waves_like_sound() {
        let (points, all) = (120, VEILS * STRINGS);
        // (Place `i` of the first way, how far the sound has come there: i / 60.)
        let mut look = CoreLook { clock: 3.0, talk: 1.0, ..Default::default() };
        assert!((0..all).all(|q| strand(&look, q, points).wave.iter().all(|w| *w == 0.0)), "silent, every string is straight");
        // The last 0.15 s of sound: crests up to a quarter of the way, none further.
        look.said[..3].fill([1.0; BANDS]);
        for q in 0..all {
            let wave = strand(&look, q, points).wave;
            let near = wave[6..12].iter().fold(0.0f32, |m, w| m.max(w.abs()));
            assert!(near > 0.02, "string {q} ripples where the sound is: {near}");
            assert!(wave[16..105].iter().all(|w| *w == 0.0), "string {q} ripples where no sound came yet");
        }
        // A steady sound: smooth everywhere, and a moment later every crest stands further out.
        look.said = [[1.0; BANDS]; SAID];
        let later = CoreLook { clock: 3.03, ..look };
        let waves: Vec<Vec<f32>> = (0..all).map(|q| strand(&look, q, points).wave).collect();
        for (q, wave) in waves.iter().enumerate() {
            assert!((0..points).all(|i| (wave[i] - wave[(i + 1) % points]).abs() < 0.05), "string {q} has a corner");
            let moved = strand(&later, q, points).wave;
            assert!((6..51).all(|i| (wave[i] - moved[i + 3]).abs() < 1e-3), "string {q}: its crests stand still");
            for (other, theirs) in waves.iter().enumerate().skip(q + 1) {
                assert!(wave.iter().zip(theirs).any(|(a, b)| (a - b).abs() > 0.01), "strings {q} and {other} wave alike");
            }
        }
    }
}
