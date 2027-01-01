//! The PC's sound as it comes over the line: an endless MP3, cut into its frames and made into samples.

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CodecParameters, Decoder, DecoderOptions, CODEC_TYPE_MP3};
use symphonia::core::formats::Packet;

pub struct Mp3 {
    /// What came of a frame that is not whole yet.
    bytes: Vec<u8>,
    decoder: Box<dyn Decoder>,
}

impl Mp3 {
    pub fn new() -> Option<Self> {
        let decoder = symphonia::default::get_codecs().make(CodecParameters::new().for_codec(CODEC_TYPE_MP3), &DecoderOptions::default()).ok()?;
        Some(Self { bytes: Vec::new(), decoder })
    }

    /// The next piece of it. Each frame that is whole by now goes to `each`: how many samples a second it has, and these, left and right
    /// in turn.
    pub fn takes(&mut self, piece: &[u8], mut each: impl FnMut(u32, &[f32])) {
        self.bytes.extend_from_slice(piece);
        let mut at = 0;
        while let Some(head) = self.bytes.get(at..at + 4) {
            let Some(long) = frame(head) else {
                at += 1;
                continue;
            };
            let Some(one) = self.bytes.get(at..at + long) else { break };
            at += long;
            let Ok(sound) = self.decoder.decode(&Packet::new_from_slice(0, 0, 0, one)) else { continue };
            let is = *sound.spec();
            let mut samples = SampleBuffer::<f32>::new(sound.capacity() as u64, is);
            samples.copy_interleaved_ref(sound);
            if is.channels.count() == 2 {
                each(is.rate, samples.samples());
            } else {
                each(is.rate, &samples.samples().iter().flat_map(|s| [*s, *s]).collect::<Vec<_>>());
            }
        }
        self.bytes.drain(..at);
    }
}

/// How long the frame is that begins so; None: none does. (MPEG-1, layer three: the PC makes no other.)
fn frame(head: &[u8]) -> Option<usize> {
    const KBITS: [usize; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const RATES: [usize; 3] = [44_100, 48_000, 32_000];
    if head[0] != 0xFF || head[1] & 0xFE != 0xFA {
        return None;
    }
    let kbits = KBITS.get(usize::from(head[2] >> 4)).filter(|kbits| **kbits > 0)?;
    Some(144_000 * kbits / RATES.get(usize::from(head[2] >> 2 & 3))? + usize::from(head[2] >> 1 & 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_in_any_pieces_becomes_the_same_samples() {
        // (Silence: 192 kbit/s, 48 kHz, two sides, 24 ms a frame.)
        let mut silence = [0u8; 576];
        silence[..4].copy_from_slice(&[0xFF, 0xFB, 0xB4, 0x00]);
        let all = silence.repeat(40);
        for size in [1, 100, 576, 577, 8192] {
            let (mut mp3, mut got) = (Mp3::new().unwrap(), 0);
            // (Something else before it, as where a line is taken up in the middle.)
            mp3.takes(b"\r\nxyz\xFF\xF0", |_, _| unreachable!());
            for piece in all.chunks(size) {
                mp3.takes(piece, |rate, sound| {
                    assert!(rate == 48_000 && sound.len() == 2 * 1152 && sound.iter().all(|s| s.abs() < 1e-6));
                    got += 1;
                });
            }
            assert_eq!(got, 40, "in pieces of {size}");
        }
    }

    #[test]
    fn only_what_is_a_frame_is_one() {
        assert_eq!((frame(&[0xFF, 0xFB, 0xB4, 0]), frame(&[0xFF, 0xFB, 0xB0, 0]), frame(&[0xFF, 0xFB, 0xB2, 0])), (Some(576), Some(626), Some(627)));
        for other in [[0xFF, 0xFB, 0xF4, 0], [0xFF, 0xFB, 0x04, 0], [0xFF, 0xFB, 0xBC, 0], [0xFF, 0xF3, 0xB4, 0], [0x49, 0x44, 0x33, 4]] {
            assert_eq!(frame(&other), None, "{other:x?}");
        }
    }
}
