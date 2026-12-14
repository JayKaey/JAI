//! How a clause is said. Kokoro runs in three stages (`tts::Kokoro`, cut by `onnx_cut`): how long
//! each sound lasts, then the pitch and the energy over those lengths, then the sound itself. This
//! is what happens between them: a speaker's timing, melody and stress are set on the model's own
//! numbers before it makes the sound, so nothing is stretched or shifted afterwards (a mood's
//! pitch used to be a resampling, which moved his formants with it, and nothing reached a single
//! word at all).
//!
//! A token is one phoneme symbol and its length counts frames of 25 ms. The pitch track (Hz,
//! near 0 where unvoiced) and the energy track carry two values per frame.

/// Samples of 24 kHz sound in one frame.
pub const FRAME: usize = 600;
/// Below this the pitch track is unvoiced.
const VOICED_HZ: f32 = 40.0;
const VOWELS: &str = "AIOQWYaeiouyɑɐɒæɔəɚɛɜɪʊʌᵻøœ";

/// What a word he leans on gets, as a speaker gives it (the research's figures for emphasis:
/// 15-30 % longer, 1-3 semitones higher, 2-3 dB louder): every sound of it this much longer,
const STRESS_LENGTH: f32 = 1.15;
/// its stressed vowel this much,
const STRESS_VOWEL: f32 = 1.35;
/// its pitch a rise and fall of this many semitones in a calm line,
const STRESS_ST: f32 = 1.6;
/// the model's energy this much higher (which costs the voice effort, not only level),
const STRESS_ENERGY: f32 = 1.0;
/// and the finished sound this much louder (`swell`, after the mastering's compressor).
pub const STRESS_DB: f32 = 2.5;

/// His rhythm (`rhythm`), in the model's frames of 25 ms. Between two words of one phrase this much
/// at most,
const LINK: f32 = 1.0;
/// after this many syllables a phrase may end,
const PHRASE: usize = 6;
/// with this gap,
const PHRASE_GAP: f32 = 3.5;
/// the last word before it this much longer from its stressed vowel on;
const PHRASE_END: f32 = 1.25;
/// the light words take this share of their time,
const LIGHT: f32 = 0.86;
/// but no word less than this,
const LEAST: f32 = 2.5;
/// the last sound of all lasts this much at most (the model gives it half a second more, in which
/// nothing is heard any longer: a hole behind every sentence),
const LAST: f32 = 8.0;
/// and a clause is this much slower when it is short, or faster when it is long.
const PACE_SPREAD: f32 = 0.04;

/// The words of a clause a speaker leans on: the ones that carry its force ("absolutely",
/// "never", "sofort"), two at most, and none in a short line ("Very good, Sir." stays level).
pub fn stressed_words(text: &str) -> Vec<String> {
    const WORDS: &[&str] = &[
        "absolutely", "certainly", "definitely", "extremely", "really", "very", "never", "always", "entirely", "completely", "exactly", "precisely",
        "only", "must", "immediately", "highly", "strongly", "nothing", "everything",
        "absolut", "wirklich", "sehr", "niemals", "nie", "immer", "sofort", "unbedingt", "völlig", "genau", "nur", "extrem", "äußerst", "definitiv",
    ];
    let words: Vec<String> = text.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphabetic()).to_lowercase()).collect();
    if words.len() <= 3 {
        return Vec::new();
    }
    words.into_iter().filter(|w| WORDS.contains(&w.as_str())).take(2).collect()
}

fn mark(c: char) -> bool {
    matches!(c, 'ˈ' | 'ˌ')
}

/// Where a word (its phonemes as said alone) stands in a clause's, from `from` on: a whole word
/// of the clause, stress marks aside (a sentence moves them) and with one linking sound allowed
/// after it ("never‿again"). The range holds the clause's word with its marks.
pub fn find(clause: &[char], word: &[char], from: usize) -> Option<(usize, usize)> {
    let edge = |c: char| c == ' ' || c.is_ascii_punctuation() || "—…“”".contains(c);
    let word: Vec<char> = word.iter().copied().filter(|c| !mark(*c) && !edge(*c)).collect();
    if word.is_empty() {
        return None;
    }
    let mut start = from;
    while start < clause.len() {
        let end = clause[start..].iter().position(|c| edge(*c)).map_or(clause.len(), |p| start + p);
        let said: Vec<char> = clause[start..end].iter().copied().filter(|c| !mark(*c)).collect();
        if said.starts_with(&word) && said.len() <= word.len() + 1 {
            return Some((start, end));
        }
        start = end + 1;
    }
    None
}

/// The token of a word's stressed vowel: the first vowel after its main stress mark, else its
/// first vowel, else its middle.
fn nucleus(symbols: &[char], (a, b): (usize, usize)) -> usize {
    let from = symbols[a..b].iter().position(|c| *c == 'ˈ').map_or(a, |p| a + p);
    let vowel = |mut range: std::ops::Range<usize>| range.find(|i| VOWELS.contains(symbols[*i]));
    vowel(from..b).or_else(|| vowel(a..b)).unwrap_or((a + b) / 2)
}

/// The stress ranges that lie within `len` tokens.
fn within(stress: &[(usize, usize)], len: usize) -> impl Iterator<Item = (usize, usize)> + '_ {
    stress.iter().copied().filter(move |(a, b)| a < b && *b <= len)
}

/// The words of a clause, marks and all: the runs of tokens between its gaps and its punctuation.
fn words(symbols: &[char]) -> Vec<(usize, usize)> {
    let sound = |c: &char| c.is_alphabetic() || mark(*c) || *c == 'ː';
    let (mut words, mut i) = (Vec::new(), 0);
    while i < symbols.len() {
        let end = symbols[i..].iter().position(|c| !sound(c)).map_or(symbols.len(), |p| i + p);
        if end > i {
            words.push((i, end));
        }
        i = end + 1;
    }
    words
}

fn syllables(word: &[char]) -> usize {
    word.iter().enumerate().filter(|(i, c)| VOWELS.contains(**c) && (*i == 0 || !VOWELS.contains(word[i - 1]))).count().max(1)
}

/// Rhythm: how much longer or shorter than the model has it each token of the clause is said, as
/// people time their words. The model leaves the same 50 ms after every word, which is what makes
/// a voice sound read out (Sir, 2026-12-14: "humans dont have the same pause after each word").
/// People run the words of a phrase into one another and take their time where a phrase ends:
/// - between two words of one phrase there is no pause, only the step from one to the next;
/// - a phrase ends before a light word ("the", "and", "with") once enough has been said: there
///   he lingers on the last word and leaves a short gap;
/// - the light words, which carry the grammar, go by quickly, and the news gets the time;
/// - a short line is said more calmly, a long one faster.
///
/// Nothing is left out, repeated or put in.
fn rhythm(dur: &mut [f32], symbols: &[char]) {
    let words = words(symbols);
    let spoken: usize = words.iter().map(|(a, b)| syllables(&symbols[*a..*b])).sum();
    let pace = 1.0 - PACE_SPREAD * ((spoken as f32 - 12.0) / 10.0).clamp(-1.0, 1.0);
    let light = |(a, b): (usize, usize)| !symbols[a..b].contains(&'ˈ');
    let mut since = 0;
    for (k, &(a, b)) in words.iter().enumerate() {
        since += syllables(&symbols[a..b]);
        let share = if light((a, b)) { LIGHT } else { 1.0 };
        dur[a..b].iter_mut().for_each(|d| *d *= share * pace);
        // (An "I" of one 25 ms frame was lost to the ear once the gap behind it was gone.)
        let whole: f32 = dur[a..b].iter().sum();
        if whole < LEAST {
            dur[nucleus(symbols, (a, b))] += LEAST - whole;
        }
        let Some(&next) = words.get(k + 1) else {
            dur[b - 1] = dur[b - 1].min(LAST);
            break;
        };
        if next.0 != b + 1 || symbols[b] != ' ' {
            since = 0; // (Punctuation between them: that pause is `timing`'s.)
        } else if since >= PHRASE && !light((a, b)) && light(next) {
            // The end of a phrase: the last word from its stressed vowel on takes longer.
            let from = nucleus(symbols, (a, b));
            dur[from..b].iter_mut().for_each(|d| *d *= PHRASE_END);
            dur[b] = PHRASE_GAP + 0.5 * ((since - PHRASE) as f32 / 2.0).min(3.0);
            since = 0;
        } else {
            dur[b] = dur[b].min(LINK);
        }
    }
}

/// Timing: the clause's own rhythm (`rhythm`), the pauses at its punctuation as long as the mood
/// takes them (`pause`, 1.0 as the model set them), and a word he leans on longer, its stressed
/// vowel most. `symbols[i]` is what token `i` says. The lengths come out whole, what rounding
/// takes from one sound given to the next: the model rounds each by itself, which swallowed 15 %
/// of a two-frame consonant and half of every change of tempo.
pub fn timing(dur: &mut [f32], symbols: &[char], stress: &[(usize, usize)], pause: f32) {
    let len = dur.len().min(symbols.len());
    rhythm(&mut dur[..len], &symbols[..len]);
    for (a, b) in within(stress, len) {
        let peak = nucleus(symbols, (a, b));
        for (i, d) in dur.iter_mut().enumerate().take(b).skip(a) {
            *d *= if i == peak { STRESS_VOWEL } else { STRESS_LENGTH };
        }
    }
    let mut carry = 0.0f32;
    for (d, c) in dur.iter_mut().zip(symbols) {
        if matches!(*c, ',' | ';' | ':' | '—' | '…') {
            *d *= pause;
        }
        let want = *d + if *c == ' ' { 0.0 } else { carry };
        *d = want.round().max(1.0);
        if *c != ' ' {
            carry = (want - *d).clamp(-0.6, 0.6);
        }
    }
}

/// Whole frames per token, as the model itself rounds them.
pub fn frames(dur: &[f32]) -> Vec<i64> {
    dur.iter().map(|d| d.round().max(1.0) as i64).collect()
}

/// Where a token range lies in a track with `per_frame` values to the frame (2 for pitch and
/// energy, `FRAME` for the sound).
pub fn span(frames: &[i64], (a, b): (usize, usize), per_frame: usize) -> (usize, usize) {
    let at = |token: usize| frames[..token.min(frames.len())].iter().sum::<i64>().max(0) as usize * per_frame;
    (at(a), at(b))
}

/// Melody: the pitch track moved by `st` semitones, and its movement about its median made
/// `range` times as wide (1.0 as the model drew it). His formants are the decoder's and stay
/// where they are. A dip of more than three quarters of an octave (a creak, a glide into a
/// consonant) is widened no further than that.
pub fn melody(f0: &mut [f32], st: f32, range: f32) {
    let mut voiced: Vec<f32> = f0.iter().copied().filter(|v| *v > VOICED_HZ).collect();
    if voiced.is_empty() {
        return;
    }
    voiced.sort_by(f32::total_cmp);
    let median = voiced[voiced.len() / 2];
    for v in f0.iter_mut().filter(|v| **v > VOICED_HZ) {
        let octaves = (*v / median).log2();
        *v = median * 2f32.powf(octaves + (range - 1.0) * octaves.clamp(-0.75, 1.0) + st / 12.0);
    }
}

/// Stress: over each word he leans on, the pitch rises to its stressed vowel and falls again
/// (`STRESS_ST` semitones times the mood's `range`: a grave line stresses by weight, a bright one
/// by melody), and the energy with it.
pub fn lean(f0: &mut [f32], energy: &mut [f32], frames: &[i64], symbols: &[char], stress: &[(usize, usize)], range: f32) {
    for (a, b) in within(stress, frames.len().min(symbols.len())) {
        let peak = nucleus(symbols, (a, b));
        let ((start, end), (from, to)) = (span(frames, (a, b), 2), span(frames, (peak, peak + 1), 2));
        let top = (from + to) / 2;
        for i in start..end.min(f0.len()).min(energy.len()) {
            let part = if i < top { (i - start) as f32 / (top - start).max(1) as f32 } else { (end - i) as f32 / (end - top).max(1) as f32 };
            let weight = 0.5 - 0.5 * (std::f32::consts::PI * part).cos();
            f0[i] *= 2f32.powf(STRESS_ST * range * weight / 12.0);
            energy[i] += STRESS_ENERGY * weight;
        }
    }
}

/// Loudness: `db` more over each span of the sound, coming and going over `edge` samples outside
/// it, so a word stands out of its line as it does in a speaker's mouth.
pub fn swell(audio: &mut [f32], spans: &[(usize, usize)], db: f32, edge: usize) {
    for &(start, end) in spans {
        let (from, to) = (start.saturating_sub(edge), (end + edge).min(audio.len()));
        for i in from..to {
            let weight = if i < start { 1.0 - (start - i) as f32 / edge as f32 } else if i >= end { 1.0 - (i - end + 1) as f32 / edge as f32 } else { 1.0 };
            audio[i] *= 10f32.powf(db * weight.max(0.0) / 20.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn he_leans_on_the_words_that_carry_the_force() {
        assert_eq!(stressed_words("That is absolutely out of the question, Sir."), ["absolutely"]);
        assert_eq!(stressed_words("You must never, ever do that again."), ["must", "never"], "two at most");
        assert_eq!(stressed_words("Das ist wirklich nicht nötig, Sir."), ["wirklich"]);
        assert_eq!(stressed_words("Ich mache das sofort, Sir."), ["sofort"]);
        // A short line stays level (and its cached rendering stays what it was).
        assert!(stressed_words("Very good, Sir.").is_empty() && stressed_words("Certainly, Sir.").is_empty());
        assert!(stressed_words("The upload finished three minutes ago.").is_empty());
    }

    #[test]
    fn a_word_is_found_among_the_clauses_phonemes() {
        let clause = chars("ðæt ɪz ˌæbsəlˈuːtli nˈɒt wɒt aɪ sˈɛd.");
        // Said alone its stress lies elsewhere: the marks are not compared.
        assert_eq!(find(&clause, &chars("ˈæbsəlˌuːtli"), 0), Some((7, 19)));
        assert_eq!(clause[7..19].iter().collect::<String>(), "ˌæbsəlˈuːtli");
        // A whole word only: "very" is not in "every", "must" not in "mustard".
        assert_eq!(find(&chars("ˈɛvɹi dˈA"), &chars("vˈɛɹi"), 0), None);
        assert_eq!(find(&chars("sˈʌm mˈʌstəd, sˈɜː"), &chars("mˈʌst"), 0), None);
        // A linking sound may follow it, and the second of two is found after the first.
        assert_eq!(find(&chars("nˈɛvəɹ ɐɡˈɛn"), &chars("nˈɛvə"), 0), Some((0, 6)));
        let twice = chars("vˈɛɹi, vˈɛɹi ɡˈʊd");
        assert_eq!((find(&twice, &chars("vˈɛɹi"), 0), find(&twice, &chars("vˈɛɹi"), 5)), (Some((0, 5)), Some((7, 12))));
        assert_eq!((find(&clause, &[], 0), find(&clause, &chars("nˈɛvə"), 0)), (None, None));
    }

    #[test]
    fn a_leant_on_word_takes_longer_and_the_pauses_follow_the_mood() {
        // Tokens: pad, "aɪ, nˈɛvə sˈɛd", pad.
        let symbols = chars(" aɪ, nˈɛvə sˈɛd ");
        let plain: Vec<f32> = symbols.iter().map(|c| if *c == ',' { 6.0 } else { 3.0 }).collect();
        let word = find(&symbols, &chars("nˈɛvə"), 0).unwrap();
        assert_eq!(symbols[word.0..word.1].iter().collect::<String>(), "nˈɛvə");
        let said = |stress: &[(usize, usize)], pause: f32| {
            let mut dur = plain.clone();
            timing(&mut dur, &symbols, stress, pause);
            assert!(dur.iter().all(|d| d.fract() == 0.0 && *d >= 1.0), "whole frames, and none left out: {dur:?}");
            dur
        };
        let sum = |d: &[f32], (a, b): (usize, usize)| d[a..b].iter().sum::<f32>();
        let (level, leant) = (said(&[], 1.0), said(&[word], 1.3));
        // The comma's pause is the mood's; the word he leans on is a fifth longer, its stressed
        // vowel ("ɛ") most of all; the next word is as it was.
        assert!((5.0..=6.0).contains(&level[3]) && (7.0..=8.0).contains(&leant[3]), "{level:?} {leant:?}");
        let more = sum(&leant, word) / sum(&level, word);
        assert!((1.1..=1.3).contains(&more), "{more} times as long");
        assert_eq!(nucleus(&symbols, word), 7);
        assert!(leant[word.0..word.1].iter().all(|d| *d <= leant[7]) && leant[7] > level[7]);
        assert!((sum(&leant, (11, 15)) - sum(&level, (11, 15))).abs() <= 1.0);
        assert_eq!(frames(&[0.2, 2.5, 3.4]), [1, 3, 3]);
        // A range past the clause (the clause was cut at the model's limit) is left alone.
        assert_eq!(said(&[(10, 40)], 1.0), level);
    }

    /// Sir, 2026-12-14: "humans dont have the same pause after each word".
    #[test]
    fn the_words_of_a_phrase_run_together_and_its_end_takes_time() {
        // "The report is on your second monitor and the file is in your documents folder."
        let symbols = chars(" ðə ɹɪpˈɔːt ɪz ɒn jɔː sˈɛkənd mˈɒnɪtə ænd ðə fˈaɪl ɪz ɪn jɔː dˈɒkjuːmənts fˈəʊldə. ");
        let plain: Vec<f32> = symbols.iter().map(|c| if *c == ' ' { 2.0 } else { 3.0 }).collect();
        let mut dur = plain.clone();
        timing(&mut dur, &symbols, &[], 1.0);
        let spans = words(&symbols);
        assert_eq!(spans.len(), 15);
        let name = |k: usize| symbols[spans[k].0..spans[k].1].iter().collect::<String>();
        let gap = |k: usize| dur[spans[k].1];
        let end = (0..14).find(|k| name(*k) == "mˈɒnɪtə").unwrap();
        for k in 0..14 {
            assert_eq!(gap(k) > 3.0, k == end, "after {}: {} frames", name(k), gap(k));
            assert!(k == end || gap(k) == 1.0);
        }
        // He lingers on the phrase's last word and passes over the light ones.
        let share = |k: usize| dur[spans[k].0..spans[k].1].iter().sum::<f32>() / plain[spans[k].0..spans[k].1].iter().sum::<f32>();
        let light = (0..15).filter(|k| !name(*k).contains('ˈ')).map(share).sum::<f32>() / 9.0;
        assert!(share(end) > 1.05 && light < 0.92, "{} and {light}", share(end));
        assert!(dur.iter().all(|d| d.fract() == 0.0 && *d >= 1.0), "nothing is left out: {dur:?}");
        let (before, after) = (plain.iter().sum::<f32>(), dur.iter().sum::<f32>());
        assert!((0.86..0.97).contains(&(after / before)), "a little quicker: {before} to {after} frames");
        // A short line is said more calmly than the model has it, a long one faster.
        let pace = |line: &str| {
            let symbols = chars(line);
            let mut dur = vec![20.0; symbols.len()];
            timing(&mut dur, &symbols, &[], 1.0);
            dur[1..6].iter().sum::<f32>()
        };
        assert!(pace(" vˈɛɹi ɡˈʊd. ") > 100.0 && pace(&format!(" vˈɛɹi ɡˈʊd{}. ", " vˈɛɹi ɡˈʊd".repeat(8))) < 100.0);
        // A word of one short sound keeps enough of it to be heard ("I have never …").
        let symbols = chars(" I hæv nˈɛvə sˈiːn ɪt. ");
        let mut dur = vec![1.0; symbols.len()];
        timing(&mut dur, &symbols, &[], 1.0);
        assert!(dur[1] >= 2.0, "{dur:?}");
        // The last sound ends with his voice: the half a second more that the model gives it was
        // a hole behind every sentence. A last sound of a natural length stays as it is.
        for (model, least, most) in [(22.0, 7.0, 9.0), (5.0, 4.0, 6.0)] {
            let symbols = chars(" vˈɛɹi ɡˈʊd. ");
            let mut dur = vec![3.0; symbols.len()];
            let last = symbols.iter().rposition(|c| *c == 'd').unwrap();
            dur[last] = model;
            timing(&mut dur, &symbols, &[], 1.0);
            assert!((least..=most).contains(&dur[last]) && dur[last + 1] >= 3.0, "{model} frames became {dur:?}");
        }
    }

    fn semitones(a: f32, b: f32) -> f32 {
        12.0 * (a / b).log2()
    }

    #[test]
    fn the_melody_moves_and_widens_about_its_median() {
        // A line swinging 3 semitones about 120 Hz, with an unvoiced stretch.
        let line: Vec<f32> = (0..200).map(|i| if i % 50 < 8 { 0.0 } else { 120.0 * 2f32.powf(3.0 * (i as f32 * 0.2).sin() / 12.0) }).collect();
        let median = |f0: &[f32]| {
            let mut v: Vec<f32> = f0.iter().copied().filter(|v| *v > VOICED_HZ).collect();
            v.sort_by(f32::total_cmp);
            v[v.len() / 2]
        };
        let swing = |f0: &[f32]| f0.iter().copied().filter(|v| *v > VOICED_HZ).fold((f32::MAX, 0f32), |(lo, hi), v| (lo.min(v), hi.max(v)));
        let (mut same, mut higher, mut wider) = (line.clone(), line.clone(), line.clone());
        melody(&mut same, 0.0, 1.0);
        melody(&mut higher, 2.0, 1.0);
        melody(&mut wider, 0.0, 1.5);
        assert!(same.iter().zip(&line).all(|(a, b)| (a - b).abs() < 0.01), "a calm line is the model's own");
        assert!(line.iter().zip(&higher).all(|(a, b)| if *a > VOICED_HZ { (semitones(*b, *a) - 2.0).abs() < 0.01 } else { a == b }), "every voiced value 2 st up, silence left alone");
        let ((lo, hi), (wide_lo, wide_hi)) = (swing(&line), swing(&wider));
        assert!((semitones(median(&wider), median(&line))).abs() < 0.05, "the median stays");
        assert!((semitones(wide_hi, wide_lo) - 1.5 * semitones(hi, lo)).abs() < 0.2, "{} st became {} st", semitones(hi, lo), semitones(wide_hi, wide_lo));
        // A deep dip is not thrown further down than the cap allows.
        let mut dip = vec![120.0, 120.0, 120.0, 45.0];
        melody(&mut dip, 0.0, 2.0);
        assert!(dip[3] > 26.0 && dip[3] < 45.0, "{dip:?}");
        melody(&mut [], 1.0, 1.0);
    }

    #[test]
    fn a_leant_on_word_rises_to_its_stressed_vowel_and_is_louder() {
        let symbols = chars(" aɪ nˈɛvə sˈɛd ");
        let frames = vec![2i64; symbols.len()];
        let word = find(&symbols, &chars("nˈɛvə"), 0).unwrap();
        let (mut f0, mut energy) = (vec![120.0f32; 4 * symbols.len()], vec![0.0f32; 4 * symbols.len()]);
        lean(&mut f0, &mut energy, &frames, &symbols, &[word], 1.0);
        let (start, end) = span(&frames, word, 2);
        let top = f0.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        let (vowel, _) = span(&frames, (6, 7), 2);
        assert!((vowel..vowel + 4).contains(&top), "the peak is on the stressed vowel: {top}");
        assert!((semitones(f0[top], 120.0) - STRESS_ST).abs() < 0.15 && (energy[top] - STRESS_ENERGY).abs() < 0.1, "{} st", semitones(f0[top], 120.0));
        assert!(f0[..start].iter().chain(&f0[end..]).all(|v| *v == 120.0) && energy[..start].iter().chain(&energy[end..]).all(|v| *v == 0.0), "the rest of the line is untouched");
        assert!((f0[start] - 120.0).abs() < 0.5, "it starts from the line");
        // The finished sound: the word is louder by the figure, the rest as it was.
        let mut audio = vec![0.5f32; 6000];
        swell(&mut audio, &[(2000, 3000)], STRESS_DB, 500);
        assert!((20.0 * (audio[2500] / 0.5).log10() - STRESS_DB).abs() < 1e-3);
        assert!(audio[..1500].iter().chain(&audio[3500..]).all(|s| *s == 0.5) && audio[1750] > 0.5 && audio[1750] < audio[2000]);
        swell(&mut audio, &[(5900, 7000)], STRESS_DB, 500);
    }
}
