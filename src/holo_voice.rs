//! What J.A.I. is while he speaks: nothing of his core stays. It falls in to a point of light,
//! and from there his voice takes a body of its own: seven veils woven of fine threads, one for
//! each octave or so of his real voice (`holo_core::voice_bands`), the last three quarters of a
//! second of it running along them. Silent and small, they are the heart of his mind as well.

use crate::holo::{self, lit, mix, Light};
use crate::holo_core::{CoreLook, BANDS, SAID};
use crate::holo_mind::{apply, mul, nearness, rot_x, rot_y, rot_z, V3};
use eframe::egui::{pos2, Pos2};
use std::f32::consts::TAU;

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
    (0.34 + 0.22 * look.voice) * risen(look) * look.alpha
}

/// Seven veils round a heart of light, each woven of fine threads, each one octave or so of his
/// voice: the lowest nearest the heart. What he says runs along them from the fold where they
/// are drawn out: where that octave sounds, the veil opens, swells and burns white, and as the
/// sound dies it folds up again. `r` is the core's radius, `w` the width of a pixel.
pub(crate) fn draw(light: &mut Light, c: Pos2, r: f32, w: f32, look: &CoreLook) {
    let open = risen(look);
    if open > 0.002 {
        veils(light, c, r, w, look, open, look.alpha * open);
    }
}

/// The veils, `open` (0-1) as far as they have risen from the heart.
pub(crate) fn veils(light: &mut Light, c: Pos2, r: f32, w: f32, look: &CoreLook, open: f32, alpha: f32) {
    let t = holo::theme();
    let tones = holo::Tones::new(&t);
    let clock = look.clock;
    let loud = look.voice.sqrt();
    let body = r * (0.10 + 1.10 * open);
    let focal = r * 4.2;
    let (threads, points) = ((r / 18.0).clamp(5.0, 14.0) as usize, (r * 0.7).clamp(44.0, 112.0) as usize);
    let line = w.max(r / 210.0);
    let mut veil: Vec<(Vec<Pos2>, Vec<f32>)> = Vec::with_capacity(threads);
    for k in 0..VEILS {
        let kf = k as f32;
        let way = if k % 2 == 0 { 1.0 } else { -1.0 };
        let turn = mul(&rot_y(way * clock * (0.30 + 0.05 * kf) + kf * 2.4), &mul(&rot_x(kf * 1.9 + 0.5 * (clock * 0.3 + kf).sin()), &rot_z(way * clock * 0.2)));
        // The sound along the veil: the fold where it enters runs round, the past on both sides.
        let sound: Vec<f32> = (0..points)
            .map(|i| {
                let along = ((i as f32 / points as f32 + clock * 0.21 + kf * 0.16).rem_euclid(1.0) - 0.5).abs() * 2.0;
                let pitch = (kf + 0.5) / VEILS as f32;
                (said(look, 0.75 * along, pitch - 0.05) + said(look, 0.75 * along + 0.04, pitch + 0.05) + said(look, 0.75 * along + 0.08, pitch)) / 3.0
            })
            .collect();
        veil.clear();
        for j in 0..threads {
            let v = j as f32 / (threads - 1) as f32 * 2.0 - 1.0;
            let (mut at, mut shines) = (Vec::with_capacity(points + 1), Vec::with_capacity(points + 1));
            for (i, e) in sound.iter().enumerate() {
                let s = TAU * i as f32 / points as f32;
                let fold = v * (0.07 + 0.62 * e) * (1.0 + 0.55 * (2.0 * s + clock * way + kf).sin());
                let swell = 0.40 + 0.028 * kf + 0.09 * (3.0 * s + kf * 1.3 + clock * 1.1).sin() + e * (0.31 + 0.17 * v) + 0.05 * loud;
                let dir = [s.cos() * fold.cos(), s.sin() * fold.cos(), fold.sin()];
                let p: V3 = apply(&turn, dir.map(|x| x * body * swell));
                let scale = focal / (focal - p[2]);
                at.push(pos2(c.x + p[0] * scale, c.y - p[1] * scale));
                // (A veil is brightest along its hem, and where it stands in front.)
                let near = 0.22 + 0.78 * nearness(p[2] / (body * swell));
                shines.push((0.07 + 1.05 * e.powf(1.3)) * (0.40 + 0.60 * v.abs().powi(3)) * near * alpha);
            }
            at.push(at[0]);
            shines.push(shines[0]);
            veil.push((at, shines));
        }
        for pair in veil.windows(2) {
            let cloth = |s: &[f32]| s.iter().map(|s| lit(mix(t.deep(), t.accent(), *s), 0.16 * s)).collect::<Vec<_>>();
            light.sheet(&pair[0].0, &pair[1].0, &cloth(&pair[0].1), &cloth(&pair[1].1));
        }
        for (at, shines) in &veil {
            light.ribbon(at, &shines.iter().map(|s| tones.at(*s)).collect::<Vec<_>>(), false, line);
        }
        // Where the veil sounds loudest, its two hems glint.
        let peak = (0..points).max_by(|a, b| sound[*a].total_cmp(&sound[*b])).unwrap_or(0);
        for (at, shines) in [&veil[0], &veil[threads - 1]] {
            light.spark(at[peak], line * (2.0 + 5.0 * sound[peak]), lit(t.hot(), (1.6 * shines[peak] * sound[peak]).min(1.0)));
        }
    }
    // The heart: small and white-hot, the air round it lit as loud as he is.
    light.haze(c, (3.0 + 16.0 * loud) * alpha * (r / 150.0).max(0.4));
    light.spark(c, r * (0.07 + 0.05 * loud), lit(t.hot(), 0.95 * alpha));
    light.spark(c, r * 0.03, lit(t.hot(), alpha));
}

const VEILS: usize = 7;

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
}
