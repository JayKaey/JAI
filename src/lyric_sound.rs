//! By how much a song's words are off, as its own sound tells: where a word is sung, something
//! begins in it. Moved a little at a time, the words' times and the sound's beginnings fall
//! together at one place, and that is where the words belong. It costs next to nothing and needs
//! no model. (On nineteen songs timed by hand forty words tell it to 0.03 s, nine times in ten;
//! Whisper's own times are up to 0.2 s late in some songs, Sir, 2026-12-17: "they should always be
//! perfectly synced".)

use crate::pc_audio::SPEECH_RATE;

/// How often the sound is looked at (times a second).
pub const LOOKS: f32 = 100.0;
/// A part of the song that was not heard.
pub const UNHEARD: f32 = -1.0;
/// How much of the sound one look takes in (samples).
const WINDOW: usize = 512;
/// The bands it is taken apart into, and from where to where they reach (Hz).
const BANDS: usize = 24;
const REACH: (f32, f32) = (300.0, 7900.0);

/// How strongly something begins at each hundredth of a second of `pcm` (0 to 3): by how much each
/// band grew louder in two hundredths, against what is usual about it.
pub fn begins(pcm: &[f32]) -> Vec<f32> {
    let step = SPEECH_RATE / LOOKS as usize;
    let bin = |hz: f32| (hz * WINDOW as f32 / SPEECH_RATE as f32) as usize;
    let (low, high) = (bin(REACH.0), bin(REACH.1));
    let band = |k: usize| (((k as f32 / low as f32).ln() / (high as f32 / low as f32).ln() * BANDS as f32) as usize).min(BANDS - 1);
    let mut before = [[0.0f32; BANDS]; 2];
    let grew: Vec<f32> = (0..pcm.len() / step)
        .map(|look| {
            // (The look stands for the middle of what it takes in.)
            let from = (look * step) as isize - WINDOW as isize / 2;
            let mut re: Vec<f32> = (0..WINDOW).map(|i| usize::try_from(from + i as isize).ok().and_then(|k| pcm.get(k)).copied().unwrap_or(0.0) * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WINDOW as f32).cos())).collect();
            let mut im = vec![0.0; WINDOW];
            crate::fish_zero_shot_tts::fft(&mut re, &mut im, false);
            let mut loud = [0.0f32; BANDS];
            for k in low..high {
                loud[band(k)] += re[k] * re[k] + im[k] * im[k];
            }
            loud.iter_mut().for_each(|l| *l = (1.0 + 200.0 * l.sqrt()).ln());
            let grew = loud.iter().zip(&before[1]).map(|(now, then)| (now - then).max(0.0)).sum();
            before = [loud, before[0]];
            grew
        })
        .collect();
    (0..grew.len())
        .map(|i| {
            let about = &grew[i.saturating_sub(40)..(i + 40).min(grew.len())];
            let usual = about.iter().sum::<f32>() / about.len() as f32;
            let spread = (about.iter().map(|g| (g - usual).powi(2)).sum::<f32>() / about.len() as f32).sqrt();
            if spread > 1e-3 { ((grew[i] - usual) / spread).clamp(0.0, 3.0) } else { 0.0 }
        })
        .collect()
}

/// By how much later than `words` say (s) they are sung, by what begins in the sound (`begun`, from
/// the song's start on); None while it does not tell. `usual`: how far off such words mostly are.
pub fn off(begun: &[f32], words: &[f32], usual: f32) -> Option<f32> {
    /// How far apart a word and its beginning may be (looks; words are seldom timed to one).
    const SOFT: f32 = 8.0;
    /// How much a word that falls on a beginning tells.
    const TELLS: f32 = 2.0;
    /// How far off a song may be at all (looks).
    const FARTHEST: i32 = 200;
    /// A beginning is seen this much after it (s; measured on words timed by hand).
    const SEEN: f32 = 0.02;
    let at = |word: &f32| (word * LOOKS).round() as i32;
    let reach = (SOFT * 2.5) as i32;
    let weights: Vec<f32> = (-reach..=reach).map(|k| (-(k as f32 / SOFT).powi(2)).exp()).collect();
    let all: f32 = weights.iter().sum();
    // (What a word finds at each look: the beginnings about it, the nearer the more.)
    let near = |k: i32| weights.iter().zip(k - reach..).filter_map(|(w, k)| Some(w * begun.get(usize::try_from(k).ok()?)?.max(0.0))).sum::<f32>() / all;
    let from = words.iter().map(at).min()? - FARTHEST;
    let found: Vec<f32> = (from..=words.iter().map(at).max()? + FARTHEST).map(near).collect();
    let chance: Vec<(f32, f32)> = (-FARTHEST..=FARTHEST)
        .map(|by| {
            let all: f32 = words.iter().map(|w| found[(at(w) + by - from) as usize]).sum();
            let by = by as f32 / LOOKS - SEEN;
            (by, TELLS * all - (1.0 + (by / usual).powi(2)).ln())
        })
        .collect();
    let best = *chance.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
    let share = |within: f32| chance.iter().filter(|c| (c.0 - best.0).abs() <= within).map(|c| (c.1 - best.1).exp()).sum::<f32>();
    (share(0.05) > 0.8 * share(f32::MAX)).then_some(best.0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Words at uneven places, as they sound: each a short burst over a steady hum (70 s).
    pub(crate) fn song(words: &[f32]) -> Vec<f32> {
        let mut seed = 7u32;
        (0..70 * SPEECH_RATE)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let (t, noise) = (i as f32 / SPEECH_RATE as f32, (seed >> 16) as f32 / 32768.0 - 1.0);
                let sung = words.iter().filter(|w| t >= **w && t < **w + 0.2).map(|w| 1.0 - (t - w) / 0.2).sum::<f32>();
                0.05 * (t * 440.0 * std::f32::consts::TAU).sin() + 0.4 * sung * noise
            })
            .collect()
    }

    #[test]
    fn the_sound_tells_by_how_much_the_words_are_off() {
        let words: Vec<f32> = (0..60).map(|i| 2.0 + i as f32 * 1.02 + 0.31 * (i as f32 * 2.4).sin()).collect();
        let begun = begins(&song(&words));
        for by in [0.0f32, 0.13, -0.31, 1.3] {
            let early: Vec<f32> = words.iter().map(|w| w - by).collect();
            let told = off(&begun, &early, 0.2).expect("sixty words tell it");
            assert!((told - by).abs() < 0.03, "{by} s off, told {told}");
        }
        assert_eq!(off(&begun, &words[..3], 0.2), None, "three words may fall on anything");
        assert_eq!(off(&begun, &[], 0.2), None);
        let nothing = vec![UNHEARD; begun.len()];
        assert_eq!(off(&nothing, &words, 0.2), None, "what was not heard tells nothing");
        assert!(begins(&vec![0.0; SPEECH_RATE]).iter().all(|b| *b == 0.0), "nothing begins in silence");
    }
}
