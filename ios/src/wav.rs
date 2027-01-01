//! The WAV of his voice (RIFF/WAVE, PCM 16-bit mono, 24 kHz).

#[derive(Debug, PartialEq)]
pub struct Info {
    pub rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub data_len: usize,
    /// Where they begin.
    pub at: usize,
}

impl Info {
    pub fn seconds(&self) -> f32 {
        let per = self.rate as usize * self.channels as usize * (self.bits as usize / 8);
        if per == 0 { 0.0 } else { self.data_len as f32 / per as f32 }
    }
}

/// Reads the header; refuses anything that is not PCM WAV, so a broken reply is never handed to the player.
pub fn parse(b: &[u8]) -> Result<Info, String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a WAV".into());
    }
    let (mut at, mut fmt, mut data_len) = (12usize, None, None);
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let len = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        let body = at + 8;
        if id == b"fmt " && body + 16 <= b.len() {
            let tag = u16::from_le_bytes([b[body], b[body + 1]]);
            if tag != 1 {
                return Err("not PCM".into());
            }
            fmt = Some((
                u16::from_le_bytes([b[body + 2], b[body + 3]]),
                u32::from_le_bytes([b[body + 4], b[body + 5], b[body + 6], b[body + 7]]),
                u16::from_le_bytes([b[body + 14], b[body + 15]]),
            ));
        } else if id == b"data" {
            // A streamed WAV may carry 0 or 0xFFFFFFFF here: take what is there.
            let have = b.len() - body;
            data_len = Some((if len == 0 || len > have { have } else { len }, body));
            break;
        }
        at = body + len + (len & 1);
    }
    match (fmt, data_len) {
        (Some((channels, rate, bits)), Some((data_len, at))) if channels > 0 && rate > 0 && bits == 16 => {
            Ok(Info { rate, channels, bits, data_len, at })
        }
        _ => Err("incomplete WAV".into()),
    }
}

/// The samples of a WAV, as one channel, and how many a second they are.
pub fn samples(b: &[u8]) -> Result<(u32, Vec<i16>), String> {
    let of = parse(b)?;
    let all: Vec<i16> = b[of.at..of.at + of.data_len].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]])).collect();
    let sides = of.channels as usize;
    Ok((of.rate, if sides == 1 { all } else { all.chunks_exact(sides).map(|s| (s.iter().map(|s| i32::from(*s)).sum::<i32>() / sides as i32) as i16).collect() }))
}

/// Find my phone: two bright tones twice and a rest (1.2 s at 24 kHz, soft-edged so a loop never
/// clicks).
pub fn ring_tone() -> Vec<u8> {
    const RATE: u32 = 24_000;
    let mut s: Vec<i16> = Vec::with_capacity(RATE as usize * 6 / 5);
    for (hz, ms) in [(1318.5f32, 160u32), (0.0, 60), (1568.0, 160), (0.0, 60), (1318.5, 160), (0.0, 60), (1568.0, 160), (0.0, 380)] {
        let n = (RATE * ms / 1000) as usize;
        let edge = (RATE as usize * 8 / 1000) as f32;
        for i in 0..n {
            let t = i as f32 / RATE as f32;
            let env = if hz == 0.0 { 0.0 } else { (i.min(n - 1 - i) as f32 / edge).min(1.0) };
            let v = 0.8 * env * (0.8 * (std::f32::consts::TAU * hz * t).sin() + 0.2 * (std::f32::consts::TAU * 2.0 * hz * t).sin());
            s.push((v * i16::MAX as f32) as i16);
        }
    }
    make(RATE, &s)
}

pub fn make(rate: u32, samples: &[i16]) -> Vec<u8> {
    let data = samples.len() * 2;
    let mut v = Vec::new();
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data as u32).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&(data as u32).to_le_bytes());
    for s in samples {
        v.extend_from_slice(&s.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_kokoro_format() {
        let w = make(24_000, &vec![0; 24_000]);
        let i = parse(&w).unwrap();
        assert_eq!((i.rate, i.channels, i.bits, i.data_len), (24_000, 1, 16, 48_000));
        assert!((i.seconds() - 1.0).abs() < 1e-3);
    }

    #[test]
    fn a_streamed_header_with_a_zero_length_reads_to_the_end() {
        let mut w = make(24_000, &[1, 2, 3, 4]);
        let n = w.len();
        w[n - 12..n - 8].copy_from_slice(&0u32.to_le_bytes());
        assert_eq!(parse(&w).unwrap().data_len, 8);
    }

    #[test]
    fn refuses_garbage_and_truncation() {
        assert!(parse(b"").is_err());
        assert!(parse(b"hello world, not a wav").is_err());
        assert!(parse(&make(24_000, &[1, 2])[..30]).is_err());
        let mut float = make(24_000, &[1, 2]);
        float[20] = 3;
        assert!(parse(&float).is_err());
    }

    #[test]
    fn the_ring_is_a_clean_loop() {
        let w = ring_tone();
        let i = parse(&w).unwrap();
        assert_eq!((i.rate, i.channels), (24_000, 1));
        assert!((i.seconds() - 1.2).abs() < 1e-3);
        let pcm: Vec<i16> = w[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        assert!(pcm[0].abs() < 300 && pcm[pcm.len() - 1] == 0, "it starts and ends at rest, so a loop never clicks");
        let peak = pcm.iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!((20_000..=i16::MAX as u16).contains(&peak), "loud, never clipped: {peak}");
    }
}
