//! What the phone does with sound before it leaves: mono 16 kHz signed 16-bit (the protocol's
//! upload), plus a cheap energy voice detector with a hangover for hands-free listening.

pub const RATE: u32 = 16_000;
/// 20 ms of 16 kHz.
pub const FRAME: usize = 320;
/// An upload is never longer than this (a minute): the buffer is reserved once, so the tap never allocates.
pub const MAX_SAMPLES: usize = RATE as usize * 60;
/// The PC refuses less than 0.3 s.
pub const MIN_SAMPLES: usize = RATE as usize * 3 / 10;

/// Streaming resampler, any rate to 16 kHz, by averaging the input that falls in each output
/// step (a box filter: enough for speech, no allocation of its own).
pub struct Resampler {
    step: f64,
    pos: f64,
    acc: f64,
    n: u32,
}

impl Resampler {
    pub fn new(from_rate: f64) -> Self {
        // shortcut: a box filter cannot upsample; no iPhone microphone runs under 16 kHz.
        let from = if from_rate >= RATE as f64 { from_rate } else { 48_000.0 };
        Resampler { step: from / RATE as f64, pos: 0.0, acc: 0.0, n: 0 }
    }

    /// Feeds mono samples in -1..1; every finished output sample goes through `out`.
    pub fn push(&mut self, input: &[f32], mut out: impl FnMut(i16)) {
        for &s in input {
            self.acc += s as f64;
            self.n += 1;
            self.pos += 1.0;
            if self.pos >= self.step {
                self.pos -= self.step;
                let v = (self.acc / self.n as f64).clamp(-1.0, 1.0);
                out((v * 32767.0) as i16);
                self.acc = 0.0;
                self.n = 0;
            }
        }
    }
}

/// Loudness of a frame, 0..1.
pub fn rms(frame: &[i16]) -> f32 {
    if frame.is_empty() {
        return 0.0;
    }
    let sum: f64 = frame.iter().map(|&s| (s as f64) * (s as f64)).sum();
    ((sum / frame.len() as f64).sqrt() / 32768.0) as f32
}

/// The bytes of the upload body: little-endian i16.
pub fn to_bytes(samples: &[i16]) -> Vec<u8> {
    let mut v = Vec::with_capacity(samples.len() * 2);
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum VadEvent {
    None,
    SpeechStart,
    /// Silence long enough after speech: the utterance is over.
    SpeechEnd,
}

/// Energy VAD on 20 ms frames: speech is a frame well above an adaptive noise floor; the
/// utterance ends after `hangover` quiet frames. Cheap enough to run in the mic callback.
pub struct Vad {
    floor: f32,
    speaking: bool,
    quiet: u32,
    loud: u32,
    hangover: u32,
}

impl Vad {
    pub fn new() -> Self {
        // 0.9 s of quiet ends an utterance; 3 loud frames (60 ms) start one.
        Vad { floor: 0.004, speaking: false, quiet: 0, loud: 0, hangover: 45 }
    }

    pub fn speaking(&self) -> bool {
        self.speaking
    }

    pub fn frame(&mut self, level: f32) -> VadEvent {
        let gate = (self.floor * 3.0).max(0.015);
        if level > gate {
            self.quiet = 0;
            self.loud += 1;
            if !self.speaking && self.loud >= 3 {
                self.speaking = true;
                return VadEvent::SpeechStart;
            }
            return VadEvent::None;
        }
        self.loud = 0;
        if !self.speaking {
            // The floor follows the room's quiet only while nobody speaks.
            self.floor += (level - self.floor) * 0.05;
            return VadEvent::None;
        }
        self.quiet += 1;
        if self.quiet >= self.hangover {
            self.speaking = false;
            self.quiet = 0;
            return VadEvent::SpeechEnd;
        }
        VadEvent::None
    }
}

impl Default for Vad {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: f64, secs: f64, amp: f32) -> Vec<f32> {
        (0..(rate * secs) as usize).map(|i| amp * (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin()).collect()
    }

    #[test]
    fn resamples_48k_and_44k_to_16k_length() {
        for rate in [48_000.0, 44_100.0, 16_000.0] {
            let mut r = Resampler::new(rate);
            let mut out = Vec::new();
            r.push(&sine(rate, 1.0, 0.5), |s| out.push(s));
            assert!((out.len() as i64 - RATE as i64).abs() <= 2, "{rate}: {}", out.len());
        }
    }

    #[test]
    fn resampling_in_pieces_equals_in_one_go() {
        let data = sine(48_000.0, 0.5, 0.4);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        Resampler::new(48_000.0).push(&data, |s| a.push(s));
        let mut r = Resampler::new(48_000.0);
        for c in data.chunks(1000) {
            r.push(c, |s| b.push(s));
        }
        assert_eq!(a, b);
    }

    #[test]
    fn silence_stays_silent_and_loud_is_clamped() {
        let mut out = Vec::new();
        Resampler::new(48_000.0).push(&vec![0.0; 4800], |s| out.push(s));
        assert!(out.iter().all(|&s| s == 0));
        out.clear();
        Resampler::new(48_000.0).push(&vec![5.0; 4800], |s| out.push(s));
        assert!(out.iter().all(|&s| s == 32767));
    }

    #[test]
    fn a_nonsense_rate_does_not_divide_by_zero() {
        let mut out = Vec::new();
        Resampler::new(0.0).push(&sine(48_000.0, 0.1, 0.3), |s| out.push(s));
        assert!(!out.is_empty());
    }

    #[test]
    fn bytes_are_little_endian() {
        assert_eq!(to_bytes(&[1, -2]), vec![1, 0, 0xFE, 0xFF]);
    }

    #[test]
    fn vad_hears_speech_and_ends_after_the_hangover() {
        let mut v = Vad::new();
        for _ in 0..50 {
            assert_eq!(v.frame(0.003), VadEvent::None);
        }
        let mut events = Vec::new();
        for _ in 0..30 {
            events.push(v.frame(0.2));
        }
        assert_eq!(events.iter().filter(|e| **e == VadEvent::SpeechStart).count(), 1);
        // A short pause inside the sentence does not end it.
        for _ in 0..20 {
            assert_eq!(v.frame(0.002), VadEvent::None);
        }
        assert!(v.speaking());
        for _ in 0..30 {
            v.frame(0.2);
        }
        let mut end = 0;
        for _ in 0..60 {
            if v.frame(0.002) == VadEvent::SpeechEnd {
                end += 1;
            }
        }
        assert_eq!(end, 1);
        assert!(!v.speaking());
    }

    #[test]
    fn a_click_is_not_speech() {
        let mut v = Vad::new();
        assert_eq!(v.frame(0.5), VadEvent::None);
        assert_eq!(v.frame(0.001), VadEvent::None);
        assert!(!v.speaking());
    }

    #[test]
    fn rms_of_full_scale_and_empty() {
        assert!(rms(&[]) == 0.0);
        assert!((rms(&[32767, -32767, 32767]) - 1.0).abs() < 0.01);
    }
}
