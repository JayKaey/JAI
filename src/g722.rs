//! HD voice on the telephone (ITU-T G.722 at 64 kbit/s). Two of the 16,000 samples a second go into one byte, six
//! bits for what lies under 4 kHz and two for what lies above, so a packet is as long as one of the old laws.
//! Each band holds only what its predictor did not foresee; the predictor learns the same on both ends.

/// Half of the symmetric filter that splits the sound in its two bands and joins them again.
const SPLIT: [i32; 12] = [3, -11, 12, 32, -210, 951, 3876, -805, 362, -156, 53, -11];
/// Where each of the lower band's steps ends.
const EDGES: [i32; 29] = [
    35, 72, 110, 150, 190, 233, 276, 323, 370, 422, 473, 530, 587, 650, 714, 786, 858, 940, 1023, 1121, 1219, 1339, 1458, 1612, 1765, 1980, 2195, 2557, 2919,
];
/// Where the upper band's one step ends.
const EDGE: i32 = 564;
/// What a code stands for: the lower band's by all its six bits and by the first four, the upper band's by two.
const SIX: [i32; 64] = [
    -136, -136, -136, -136, -24808, -21904, -19008, -16704, -14984, -13512, -12280, -11192, -10232, -9360, -8576, -7856, -7192, -6576, -6000, -5456, -4944, -4464, -4008, -3576, -3168, -2776, -2400, -2032, -1688, -1360,
    -1040, -728, 24808, 21904, 19008, 16704, 14984, 13512, 12280, 11192, 10232, 9360, 8576, 7856, 7192, 6576, 6000, 5456, 4944, 4464, 4008, 3576, 3168, 2776, 2400, 2032, 1688, 1360, 1040, 728, 432, 136, -432, -136,
];
const FOUR: [i32; 16] = [0, -20456, -12896, -8968, -6288, -4240, -2584, -1200, 20456, 12896, 8968, 6288, 4240, 2584, 1200, 0];
const TWO: [i32; 4] = [-7408, -1616, 7408, 1616];
/// How far a code moves the step's size: small codes shrink it, large ones let it grow.
const MOVES_LOW: [i32; 16] = [-60, 3042, 1198, 538, 334, 172, 58, -30, 3042, 1198, 538, 334, 172, 58, -30, -60];
const MOVES_HIGH: [i32; 4] = [798, -214, 798, -214];
/// The step's size by its logarithm.
const SIZES: [i32; 32] = [
    2048, 2093, 2139, 2186, 2233, 2282, 2332, 2383, 2435, 2489, 2543, 2599, 2656, 2714, 2774, 2834, 2896, 2960, 3025, 3091, 3158, 3228, 3298, 3371, 3444, 3520, 3597, 3676, 3756, 3838, 3922, 4008,
];

fn clip(x: i32) -> i32 {
    x.clamp(-32_768, 32_767)
}

/// What one band's predictor knows.
#[derive(Default)]
struct Band {
    /// What it foresees next, and the part of it that comes from the last differences.
    next: i32,
    zeros: i32,
    /// The last sound, the last two sums, the last six differences, and what each of them counts.
    sound: i32,
    sums: [i32; 2],
    poles: [i32; 2],
    differences: [i32; 6],
    weights: [i32; 6],
    log: i32,
    step: i32,
}

impl Band {
    fn new(step: i32) -> Self {
        Self { step, ..Self::default() }
    }

    fn low(&mut self, code: u8) {
        let code = (code >> 2 & 15) as usize;
        self.learn(self.step * FOUR[code] >> 15, MOVES_LOW[code], 18_432, 8);
    }

    fn high(&mut self, code: u8) {
        self.learn(self.step * TWO[code as usize] >> 15, MOVES_HIGH[code as usize], 22_528, 10);
    }

    fn learn(&mut self, d: i32, moves: i32, most: i32, shift: i32) {
        self.log = ((self.log * 127 >> 7) + moves).clamp(0, most);
        let (size, by) = (SIZES[(self.log >> 6 & 31) as usize], shift - (self.log >> 11));
        self.step = if by < 0 { size << -by } else { size >> by } << 2;

        let (sound, sum) = (clip(self.next + d), clip(self.zeros + d));
        let toward = |alike: bool, by: i32| if alike { by } else { -by };
        let alike = |before: i32| (before < 0) == (sum < 0);
        let first = clip(self.poles[0] << 2);
        let turned = toward(!alike(self.sums[0]), first).min(32_767);
        let second = (toward(alike(self.sums[1]), 128) + (turned >> 7) + (self.poles[1] * 32_512 >> 15)).clamp(-12_288, 12_288);
        let limit = clip(15_360 - second);
        let first = clip(toward(alike(self.sums[0]), 192) + (self.poles[0] * 32_640 >> 15)).clamp(-limit, limit);
        let by = if d == 0 { 0 } else { 128 };
        for (weight, before) in self.weights.iter_mut().zip(self.differences) {
            *weight = clip(toward((before < 0) == (d < 0), by) + (*weight * 32_640 >> 15));
        }
        self.differences.rotate_right(1);
        self.differences[0] = d;
        let from_sound = clip((first * clip(2 * sound) >> 15) + (second * clip(2 * self.sound) >> 15));
        self.zeros = clip(self.weights.iter().zip(self.differences).map(|(weight, d)| *weight * clip(2 * d) >> 15).sum());
        self.next = clip(from_sound + self.zeros);
        (self.sound, self.sums, self.poles) = (sound, [sum, self.sums[0]], [first, second]);
    }
}

/// The filter's two sums over the last 24 samples.
fn sums(past: &[i32; 24]) -> (i32, i32) {
    (0..12).fold((0, 0), |(a, b), i| (a + past[2 * i] * SPLIT[i], b + past[2 * i + 1] * SPLIT[11 - i]))
}

struct Codec {
    low: Band,
    high: Band,
    past: [i32; 24],
}

impl Codec {
    fn new() -> Self {
        Self { low: Band::new(32), high: Band::new(8), past: [0; 24] }
    }

    fn push(&mut self, two: [i32; 2]) -> (i32, i32) {
        self.past.copy_within(2.., 0);
        self.past[22..].copy_from_slice(&two);
        sums(&self.past)
    }
}

pub struct Encoder(Codec);

impl Encoder {
    pub fn new() -> Self {
        Self(Codec::new())
    }

    /// Sound at 16 kHz into half as many bytes.
    pub fn pack(&mut self, pcm: &[f32]) -> Vec<u8> {
        pcm.chunks_exact(2).map(|two| self.byte([0, 1].map(|i| (two[i].clamp(-1.0, 1.0) * 32_767.0) as i32))).collect()
    }

    fn byte(&mut self, two: [i32; 2]) -> u8 {
        let (a, b) = self.0.push(two);
        let Codec { low, high, .. } = &mut self.0;
        let off = clip((b + a >> 14) - low.next);
        let size = if off < 0 { -(off + 1) } else { off };
        let at = 1 + EDGES.iter().position(|edge| size < edge * low.step >> 12).unwrap_or(EDGES.len()) as u8;
        let code_low = match (off < 0, at) {
            (false, at) => 62 - at,
            (true, 1 | 2) => 64 - at,
            (true, at) => 34 - at,
        };
        low.low(code_low);
        let off = clip((b - a >> 14) - high.next);
        let size = if off < 0 { -(off + 1) } else { off };
        let code_high = u8::from(size < EDGE * high.step >> 12) | u8::from(off >= 0) << 1;
        high.high(code_high);
        code_high << 6 | code_low
    }
}

pub struct Decoder(Codec);

impl Decoder {
    pub fn new() -> Self {
        Self(Codec::new())
    }

    /// Each byte is two samples at 16 kHz.
    pub fn unpack(&mut self, held: &[u8]) -> Vec<f32> {
        held.iter().flat_map(|byte| self.two(*byte)).map(|s| s as f32 / 32_768.0).collect()
    }

    fn two(&mut self, byte: u8) -> [i32; 2] {
        let Codec { low, high, .. } = &mut self.0;
        let (code_low, code_high) = (byte & 63, byte >> 6);
        let below = (low.next + (low.step * SIX[code_low as usize] >> 15)).clamp(-16_384, 16_383);
        low.low(code_low);
        let above = (high.next + (high.step * TWO[code_high as usize] >> 15)).clamp(-16_384, 16_383);
        high.high(code_high);
        let (a, b) = self.0.push([below + above, below - above]);
        [clip(b >> 11), clip(a >> 11)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tones(tones: &[(f32, f32)]) -> Vec<f32> {
        (0..16_000).map(|i| tones.iter().map(|(hz, loud)| (i as f32 / 16_000.0 * hz * std::f32::consts::TAU).sin() * loud).sum()).collect()
    }

    /// How far (dB) the sound stands over what the line adds to it, at the filters' delay of 22 samples.
    fn over_noise(sent: &[f32], came: &[f32]) -> f32 {
        let pairs = || sent[800..].iter().zip(&came[822..]);
        let (sound, noise) = (pairs().map(|(s, _)| s * s).sum::<f32>(), pairs().map(|(s, c)| (s - c) * (s - c)).sum::<f32>());
        10.0 * (sound / noise).log10()
    }

    #[test]
    fn both_bands_come_through() {
        for (made, least) in [(vec![(300.0, 0.2), (1_200.0, 0.2), (2_500.0, 0.1)], 20.0), (vec![(5_500.0, 0.3)], 9.0), (vec![(700.0, 0.3), (6_000.0, 0.05)], 14.0), (vec![(440.0, 0.01)], 14.0)] {
            let sent = tones(&made);
            let bytes = Encoder::new().pack(&sent);
            assert_eq!(bytes.len(), 8_000);
            let came = Decoder::new().unpack(&bytes);
            let over = over_noise(&sent, &came);
            assert!(over > least, "{made:?}: {over:.1} dB");
        }
        // Silence stays silence, and the loudest sound does not turn over.
        assert!(Decoder::new().unpack(&Encoder::new().pack(&[0.0; 640])).iter().all(|s| s.abs() < 0.001));
        let square: Vec<f32> = (0..3_200).map(|i| if i / 40 % 2 == 0 { 1.0 } else { -1.0 }).collect();
        assert!(Decoder::new().unpack(&Encoder::new().pack(&square)).iter().all(|s| (-1.0..=1.0).contains(s)));
    }

    /// `cargo test --release g722 -- --ignored`: the same bytes and the same sound as ffmpeg's codec.
    #[test]
    #[ignore = "needs ffmpeg"]
    fn it_speaks_as_ffmpeg_does() {
        let folder = std::env::temp_dir().join(format!("jai_g722_{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (raw, coded, back) = (folder.join("in.raw"), folder.join("in.g722"), folder.join("back.raw"));
        let mut seed = 7u32;
        let sent: Vec<f32> = tones(&[(250.0, 0.2), (1_900.0, 0.15), (5_200.0, 0.1)])
            .into_iter()
            .enumerate()
            .map(|(i, s)| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                s * (i as f32 / 900.0).sin().abs() + (seed >> 16) as f32 / 65_536.0 * 0.02
            })
            .collect();
        let whole: Vec<i16> = sent.iter().map(|s| (s * 32_767.0) as i16).collect();
        std::fs::write(&raw, whole.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        let ffmpeg = |args: &[&std::ffi::OsStr]| assert!(std::process::Command::new("ffmpeg").args(["-v", "error", "-nostdin", "-y"]).args(args).status().unwrap().success());
        let word = std::ffi::OsStr::new;
        ffmpeg(&[word("-f"), word("s16le"), word("-ar"), word("16000"), word("-ac"), word("1"), word("-i"), raw.as_os_str(), word("-c:a"), word("g722"), word("-f"), word("g722"), coded.as_os_str()]);
        ffmpeg(&[word("-f"), word("g722"), word("-i"), coded.as_os_str(), word("-f"), word("s16le"), back.as_os_str()]);
        let theirs = std::fs::read(&coded).unwrap();
        let mine = Encoder::new().pack(&sent);
        let same = mine.iter().zip(&theirs).filter(|(a, b)| a == b).count();
        let heard: Vec<i16> = std::fs::read(&back).unwrap().chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let read: Vec<i16> = Decoder::new().unpack(&theirs).iter().map(|s| (s * 32_768.0) as i16).collect();
        let alike = read.iter().zip(&heard).filter(|(a, b)| a == b).count();
        std::fs::remove_dir_all(&folder).unwrap();
        println!("bytes alike {same} of {}, samples alike {alike} of {}; first bytes {:?}, first samples {:?}", theirs.len(), heard.len(), &theirs[..12], &heard[..12]);
        assert!(same == mine.len().min(theirs.len()) && alike == read.len().min(heard.len()));
    }
}
