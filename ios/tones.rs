//! J.A.I.'s own alarm sounds for the iPhone, worked out while the app is put together (`bundle.sh`: a program of one file, nothing else is
//! needed): struck and blown tones out of sines, each as long as the phone takes one, and ending where it begins.
//! Run on the Mac, usage: `rustc -O ios/tones.rs -o build/tones && build/tones <folder>`.

use std::f32::consts::TAU;
use std::io::Write;

const RATE: f32 = 32_000.0;
/// Notes by their number on the keyboard (A4 = 69).
fn hz(note: i32) -> f32 {
    440.0 * 2f32.powf((note - 69) as f32 / 12.0)
}

/// What stands in a tone: how high above the note, how strong, and how much faster it dies away.
type Body = &'static [(f32, f32, f32)];
const BELL: Body = &[(1.0, 1.0, 1.0), (2.0, 0.42, 1.6), (3.01, 0.2, 2.6), (4.2, 0.1, 4.0)];
const WOOD: Body = &[(1.0, 1.0, 1.0), (3.93, 0.3, 4.5), (9.2, 0.06, 9.0)];
const WIRE: Body = &[(1.0, 1.0, 1.0), (2.0, 0.55, 1.1), (3.0, 0.38, 1.2), (4.0, 0.24, 1.3), (5.0, 0.14, 1.5)];
const AIR: Body = &[(1.0, 1.0, 1.0), (1.004, 0.7, 1.0), (2.0, 0.16, 1.0)];

struct Sheet(Vec<f32>);

impl Sheet {
    fn new(secs: f32) -> Self {
        Self(vec![0.0; (secs * RATE) as usize])
    }

    /// A tone that begins at `at` (s), swells for `swells` and dies away by `dies` (1/s). What sounds over the end goes on at the beginning.
    fn tone(&mut self, at: f32, note: i32, loud: f32, swells: f32, dies: f32, body: Body) {
        let (from, long) = ((at * RATE) as usize, ((swells + 7.0 / dies) * RATE) as usize);
        let all = self.0.len();
        for i in 0..long.min(all) {
            let t = i as f32 / RATE;
            let swell = (t / swells.max(0.002)).min(1.0);
            let sum: f32 = body.iter().map(|(high, strong, fast)| strong * (-(t - swells).max(0.0) * dies * fast).exp() * (TAU * hz(note) * high * t).sin()).sum();
            self.0[(from + i) % all] += loud * swell * swell * (3.0 - 2.0 * swell) * sum;
        }
    }

    /// As loud as it may be, without a hard edge, growing over the first `grows` seconds.
    fn finished(mut self, grows: f32) -> Vec<i16> {
        let strong = (self.0.iter().map(|s| s * s).sum::<f32>() / self.0.len() as f32).sqrt().max(1e-6);
        for s in &mut self.0 {
            *s = (*s / strong * 0.3).tanh();
        }
        let peak = self.0.iter().fold(1e-6f32, |peak, s| peak.max(s.abs()));
        (self.0.iter().enumerate()).map(|(i, s)| (s / peak * 0.94 * if grows > 0.0 { (0.22 + 0.78 * (i as f32 / RATE / grows).min(1.0)).powi(2) } else { 1.0 } * f32::from(i16::MAX)) as i16).collect()
    }
}

/// Morning light: a soft chord that changes every three seconds, and bells climbing through it.
fn daybreak() -> Vec<i16> {
    let (beat, chords) = (0.4167, [[50, 57, 62, 66, 69, 73], [47, 54, 62, 66, 69, 74], [43, 55, 59, 66, 69, 74], [45, 57, 61, 64, 71, 76]]);
    let mut of = Sheet::new(beat * 8.0 * 8.0);
    for bar in 0..8 {
        let (chord, at) = (chords[bar % 4], bar as f32 * beat * 8.0);
        for note in &chord[..4] {
            of.tone(at, *note, 0.16, 1.2, 0.55, AIR);
        }
        for (step, which) in [2, 3, 4, 5, 4, 3, 5, 4].into_iter().enumerate() {
            of.tone(at + step as f32 * beat, chord[which] + 12, if step % 4 == 0 { 0.34 } else { 0.22 }, 0.004, 2.2, BELL);
        }
    }
    of.finished(14.0)
}

/// His alarm on the PC, for a pillow: two tones, and again, a little higher every fourth time.
fn arc() -> Vec<i16> {
    let mut of = Sheet::new(28.0);
    for n in 0..28 {
        let (at, up) = (n as f32, if n % 4 == 3 { 5 } else { 0 });
        for (k, note) in [86, 81, 86, 93].into_iter().enumerate() {
            of.tone(at + k as f32 * 0.14, note + up - 12, 0.4, 0.004, 9.0, BELL);
            of.tone(at + k as f32 * 0.14, note + up, 0.25, 0.004, 12.0, BELL);
        }
        of.tone(at, 38, 0.3, 0.02, 3.0, AIR);
    }
    of.finished(6.0)
}

/// For whoever hears nothing else: four short calls and a breath.
fn signal() -> Vec<i16> {
    let mut of = Sheet::new(28.0);
    for n in 0..28 {
        for k in 0..4 {
            of.tone(n as f32 + k as f32 * 0.13, if k == 3 { 88 } else { 84 }, 0.5, 0.004, 16.0, WIRE);
            of.tone(n as f32 + k as f32 * 0.13, 72, 0.3, 0.004, 16.0, WIRE);
        }
    }
    of.finished(0.0)
}

/// Wood and glass, light on its feet.
fn glass() -> Vec<i16> {
    let (step, bars) = (0.1459, [[76, 0, 79, 83, 0, 86, 83, 79], [74, 0, 78, 81, 0, 86, 81, 78], [72, 0, 76, 79, 0, 84, 79, 76], [71, 0, 74, 78, 0, 83, 86, 90]]);
    let mut of = Sheet::new(step * 8.0 * 24.0);
    for bar in 0..24 {
        let at = bar as f32 * step * 8.0;
        for (k, note) in bars[bar / 2 % 4].into_iter().enumerate().filter(|(_, note)| *note > 0) {
            of.tone(at + k as f32 * step, note, if k == 0 { 0.5 } else { 0.34 }, 0.003, 7.0, WOOD);
            if bar % 2 == 1 {
                of.tone(at + k as f32 * step, note + 12, 0.12, 0.003, 6.0, BELL);
            }
        }
        of.tone(at, bars[bar / 2 % 4][0] - 24, 0.3, 0.02, 1.8, AIR);
    }
    of.finished(8.0)
}

/// A machine that wakes: a pulse deep down, and sparks over it in threes.
fn reactor() -> Vec<i16> {
    let step = 0.125;
    let mut of = Sheet::new(step * 16.0 * 14.0);
    for bar in 0..14 {
        let (at, root) = (bar as f32 * step * 16.0, [38, 38, 41, 36][bar / 2 % 4]);
        for k in [0, 3, 6, 8, 11, 14] {
            of.tone(at + k as f32 * step, root + 12, 0.42, 0.006, 8.0, WIRE);
            of.tone(at + k as f32 * step, root + 24, 0.2, 0.006, 10.0, WIRE);
        }
        for (k, high) in [(0, 36), (3, 43), (6, 48), (8, 36), (11, 43), (14, 51)] {
            of.tone(at + k as f32 * step, root + high, 0.24, 0.003, 9.0, BELL);
        }
    }
    of.finished(5.0)
}

/// Far bells, each with its echoes.
fn orbit() -> Vec<i16> {
    let mut of = Sheet::new(28.0);
    for (n, note) in [78, 85, 81, 90, 76, 83, 88, 85, 78, 85, 93, 90, 74, 81, 86, 83, 78, 85, 81, 90, 76, 88, 83, 85, 78, 93, 90, 85].into_iter().enumerate() {
        for echo in 0..5 {
            of.tone(n as f32 + echo as f32 * 0.3, note, 0.36 * 0.55f32.powi(echo), 0.004, 3.0, BELL);
        }
        if n % 4 == 0 {
            for note in [54, 61, 64] {
                of.tone(n as f32, note - if n % 8 == 0 { 0 } else { 2 }, 0.16, 1.0, 0.5, AIR);
            }
        }
    }
    of.finished(10.0)
}

fn main() -> std::io::Result<()> {
    let folder = std::env::args().nth(1).expect("the folder they go to");
    for (name, sound) in [("Daybreak", daybreak()), ("Arc", arc()), ("Signal", signal()), ("Glass", glass()), ("Reactor", reactor()), ("Orbit", orbit())] {
        let (rate, size) = (RATE as u32, sound.len() as u32 * 2);
        let head = [b"RIFF".as_slice(), &(36 + size).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &[1, 0, 1, 0], &rate.to_le_bytes(), &(rate * 2).to_le_bytes(), &[2, 0, 16, 0], b"data", &size.to_le_bytes()].concat();
        let mut file = std::io::BufWriter::new(std::fs::File::create(format!("{folder}/{name}.wav"))?);
        file.write_all(&head)?;
        for sample in sound {
            file.write_all(&sample.to_le_bytes())?;
        }
    }
    Ok(())
}
