//! The sounds of his games (2026-12-24). Of the chess board: a piece of wood set down on wood,
//! two of them where one is taken, a note over a check, each made here from the few short tones a
//! struck piece of wood rings in. Of target practice: a shot, and what it hits. They are played
//! on his own output beside his voice, as `tones` is.

use std::f32::consts::TAU;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sound {
    Moves,
    Takes,
    Castles,
    Check,
    /// A pawn that arrives becomes something.
    Becomes,
    Ends,
    /// That would leave his king in check.
    Wrong,
    /// A shot at target practice, and one that hit.
    Shot,
    Hit,
}

/// What sounds now, and how far it is, in samples of `RATE`.
static PLAYING: Mutex<(Vec<f32>, f32)> = Mutex::new((Vec::new(), 0.0));
const RATE: f32 = 48_000.0;

/// Plays it, unless he has his sound cues off; a new one ends the one before.
pub fn play(sound: Sound) {
    if crate::tts::cues_on() {
        *PLAYING.lock().unwrap_or_else(|e| e.into_inner()) = (made(sound), 0.0);
        crate::tts::wake_speaker();
    }
}

/// Adds what sounds now to `out` (mono, at `rate`), cleared first where nothing wrote it yet
/// (`clear`); whether there was anything. Called from the output's own callback: it never waits.
pub fn mix(out: &mut [f32], rate: u32, clear: bool) -> bool {
    let Ok(mut playing) = PLAYING.try_lock() else { return false };
    let (samples, at) = &mut *playing;
    if *at as usize + 1 >= samples.len() {
        return false;
    }
    if clear {
        out.fill(0.0);
    }
    for s in out {
        let i = *at as usize;
        let Some([one, next]) = samples.get(i..i + 2) else { break };
        *s += one + (next - one) * at.fract();
        *at += RATE / rate.max(8_000) as f32;
    }
    true
}

/// `(when, hz, how loud)`: the knocks and the notes of each.
fn made(sound: Sound) -> Vec<f32> {
    let (knocks, notes): (&[(f32, f32, f32)], &[(f32, f32, f32)]) = match sound {
        // (`(when, from hz, to hz, how long, how loud)`: light let go falls, what it hits rumbles.)
        Sound::Shot => return falling(&[(0.0, 1500.0, 240.0, 0.16, 0.12)]),
        Sound::Hit => return falling(&[(0.0, 1500.0, 240.0, 0.14, 0.09), (0.03, 160.0, 46.0, 0.34, 0.26)]),
        Sound::Moves => (&[(0.0, 290.0, 0.22)], &[]),
        Sound::Takes => (&[(0.0, 470.0, 0.2), (0.035, 250.0, 0.26)], &[]),
        Sound::Castles => (&[(0.0, 290.0, 0.2), (0.11, 255.0, 0.22)], &[]),
        Sound::Check => (&[(0.0, 290.0, 0.2)], &[(0.02, 784.0, 0.05), (0.1, 1047.0, 0.05)]),
        Sound::Becomes => (&[(0.0, 290.0, 0.2)], &[(0.03, 659.3, 0.05), (0.11, 880.0, 0.05), (0.19, 1174.7, 0.05)]),
        Sound::Ends => (&[(0.0, 250.0, 0.22)], &[(0.06, 523.3, 0.05), (0.06, 659.3, 0.04), (0.06, 784.0, 0.04)]),
        Sound::Wrong => (&[(0.0, 130.0, 0.24), (0.1, 118.0, 0.2)], &[]),
    };
    let mut out = vec![0.0; (RATE * if notes.is_empty() { 0.3 } else { 1.2 }) as usize];
    // A struck block of wood: a few tones that are no harmony and die within a few hundredths of
    // a second, the high ones first, under the click of the blow.
    const WOOD: [(f32, f32, f32); 4] = [(1.0, 1.0, 0.03), (2.37, 0.55, 0.016), (4.21, 0.28, 0.008), (6.9, 0.14, 0.004)];
    const BELL: [(f32, f32, f32); 3] = [(1.0, 1.0, 0.18), (2.0, 0.3, 0.1), (3.01, 0.1, 0.05)];
    let mut noise = 0x9E37_79B9u32;
    for (struck, tones, click) in [(knocks, &WOOD[..], 0.35), (notes, &BELL[..], 0.0)] {
        for (when, hz, loud) in struck {
            for (i, s) in out.iter_mut().skip((when * RATE) as usize).enumerate() {
                let t = i as f32 / RATE;
                noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hiss = (noise >> 16) as f32 / 32_768.0 - 1.0;
                let rings: f32 = tones.iter().map(|(by, much, lasts)| (TAU * hz * by * t).sin() * much * (-t / lasts).exp()).sum();
                *s += (rings + hiss * click * (-t / 0.0012).exp()) * loud * (t / 0.0004).min(1.0);
            }
        }
    }
    out
}

/// Tones that fall and die away as they do.
fn falling(tones: &[(f32, f32, f32, f32, f32)]) -> Vec<f32> {
    let mut out = vec![0.0; (RATE * 0.9) as usize];
    for (when, from, to, lasts, loud) in tones {
        let mut turn = 0.0;
        for (i, s) in out.iter_mut().skip((when * RATE) as usize).enumerate() {
            let t = i as f32 / RATE;
            turn = (turn + (to + (from - to) * (-4.0 * t / lasts).exp()) / RATE).fract();
            *s += ((TAU * turn).sin() + 0.25 * (2.0 * TAU * turn).sin()) * loud * (-2.6 * t / lasts).exp() * (t / 0.002).min(1.0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_short_soft_and_ends_in_silence() {
        for sound in [Sound::Moves, Sound::Takes, Sound::Castles, Sound::Check, Sound::Becomes, Sound::Ends, Sound::Wrong, Sound::Shot, Sound::Hit] {
            let samples = made(sound);
            let peak = samples.iter().fold(0f32, |most, s| most.max(s.abs()));
            assert!((0.1..0.5).contains(&peak), "{sound:?}: {peak}");
            assert!(samples[samples.len() - 200..].iter().all(|s| s.abs() < 0.002), "{sound:?} is cut off");
        }
    }

    #[test]
    fn it_is_mixed_into_what_sounds_already() {
        *PLAYING.lock().unwrap() = (vec![0.5; 100], 0.0);
        let mut out = [0.25f32; 40];
        assert!(mix(&mut out, 48_000, false) && out.iter().all(|s| (s - 0.75).abs() < 1e-6));
        // (At half the rate the rest of it, 60 samples, is over after 30.)
        assert!(mix(&mut out, 24_000, true) && out[28] == 0.5 && out[35] == 0.0, "{out:?}");
        assert!(!mix(&mut out, 48_000, true) && out[28] == 0.5, "nothing sounds: nothing is touched");
    }
}
