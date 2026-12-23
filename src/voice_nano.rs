//! English synthesis with Chatterbox Nano (Resemble AI, MIT), using the
//! Masterx Q4 export. Each sentence owns its attention cache and its stop condition.
use super::{session, Result};
use ort::{
    session::Session,
    value::{DynValue, Tensor},
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

const WIDTH: usize = 768;
const START: i64 = 6561;
const STOP: i64 = 6562;
const SILENCE: i64 = 4299;

#[derive(Serialize, Deserialize)]
pub(super) struct Prompt {
    audio: Vec<f32>,
    tokens: Vec<i64>,
    speaker: Vec<f32>,
    features: Vec<f32>,
}

impl Prompt {
    pub(super) fn make(dir: &Path, sound: &[f32]) -> Result<Self> {
        let mut net = session(&dir.join("onnx/speech_encoder_q4.onnx"), 4)?;
        let input = Tensor::from_array(([1usize, sound.len()], sound.to_vec()))?;
        let out = net.run(ort::inputs!["audio_values"=>input])?;
        let read = |k: &str| -> Result<Vec<f32>> { Ok(out[k].try_extract_tensor::<f32>()?.1.to_vec()) };
        let tokens = out["audio_tokens"].try_extract_tensor::<i64>()?.1;
        let features = read("speaker_features")?;
        // The text model uses the full reference. The acoustic decoder only
        // needs its last 2.64 seconds (25 tokens and 50 feature frames per second).
        let skip = tokens.len().saturating_sub(66);
        Ok(Self {
            audio: read("audio_features")?,
            speaker: read("speaker_embeddings")?,
            tokens: tokens[skip..].to_vec(),
            features: features.get(skip * 160..).ok_or("short reference")?.to_vec(),
        })
    }

    pub(super) fn valid(&self) -> bool {
        self.audio.len() % WIDTH == 0
            && (96..=256).contains(&(self.audio.len() / WIDTH))
            && self.speaker.len() == 192
            && self.tokens.len() == 66
            && self.tokens.iter().all(|&x| (0..START).contains(&x))
            && self.features.len() % 80 == 0
            && (130..=132).contains(&(self.features.len() / 80))
            && self.audio.iter().chain(&self.features).chain(&self.speaker).all(|x| x.is_finite() && x.abs() < 1e6)
    }
}

/// GPT-2 byte-level BPE. The text is already normalised by the pronunciation
/// lexicon. No special strings in a spoken request can inject control tokens.
struct Tokens {
    merges: HashMap<(i64, i64), (usize, i64)>,
    chunk: regex::Regex,
    bytes: [i64; 256],
}

impl Tokens {
    fn new(path: &Path) -> Result<Self> {
        #[derive(Deserialize)]
        struct Model {
            vocab: HashMap<String, i64>,
            merges: Vec<[String; 2]>,
        }
        #[derive(Deserialize)]
        struct File {
            model: Model,
        }
        let File { model: Model { vocab, merges } } = serde_json::from_slice(&std::fs::read(path)?)?;
        let id = |s: &str| vocab.get(s).copied().ok_or("incomplete voice tokenizer");
        let mut pairs = HashMap::with_capacity(merges.len());
        for (i, [a, b]) in merges.into_iter().enumerate() {
            pairs.insert((id(&a)?, id(&b)?), (i, id(&(a + &b))?));
        }
        let mut next = 256;
        let mut bytes = [0; 256];
        for (i, n) in bytes.iter_mut().enumerate() {
            let cp = match i {
                33..=126 | 161..=172 | 174..=255 => i,
                _ => {
                    next += 1;
                    next - 1
                }
            };
            *n = id(&char::from_u32(cp as u32).unwrap().to_string())?;
        }
        let chunk = regex::Regex::new(r"'(?:s|t|re|ve|m|ll|d)| ?\p{L}+| ?\p{N}+| ?[^\s\p{L}\p{N}]+|\s+")?;
        Ok(Self { merges: pairs, chunk, bytes })
    }

    fn tokenize(&self, text: &str) -> Vec<i64> {
        let mut tokens = Vec::new();
        for word in self.chunk.find_iter(&text.split_whitespace().collect::<Vec<_>>().join(" ")) {
            let mut ids: Vec<i64> = word.as_str().bytes().map(|b| self.bytes[b as usize]).collect();
            while let Some((j, (_, m))) = ids.windows(2).enumerate().filter_map(|(j, w)| Some((j, self.merges.get(&(w[0], w[1]))?))).min_by_key(|(_, p)| p.0) {
                ids[j] = *m;
                ids.remove(j + 1);
            }
            tokens.extend(ids);
        }
        tokens.extend([50256, 50256]);
        tokens
    }
}

// Nano expects words. Expand numbers only in its input, after the shared lexicon
// has handled times, units and model names. Leave the display and eSpeak text alone.
fn cardinal(n: u64) -> String {
    for (unit, scale) in [(1_000_000_000, "billion"), (1_000_000, "million"), (1000, "thousand"), (100, "hundred")] {
        if n >= unit {
            let mut s = format!("{} {scale}", cardinal(n / unit));
            let rest = n % unit;
            if rest != 0 {
                s.push_str(if rest < 100 { " and " } else { " " });
                s.push_str(&cardinal(rest));
            }
            return s;
        }
    }
    crate::pronunciation_lexicon::two_digits(n as u32)
}

fn number(text: &str) -> String {
    // Stress isolated zeroes so "point zero five" cannot run together as "point five".
    let digits = |s: &str| s.bytes().map(|b| match b {
        b'0' => "Zero".into(),
        _ => crate::pronunciation_lexicon::two_digits((b - b'0') as u32),
    }).collect::<Vec<_>>().join(" ");
    let clean = text.replace(',', "");
    let value = clean.trim_end_matches(char::is_alphabetic);
    let mut pieces = value.split('.');
    let whole = pieces.next().unwrap();
    // Keep every digit of a code or a fractional part, including zeroes.
    let mut words = if whole.len() > 12 || whole.len() > 1 && whole.starts_with('0') {
        digits(whole)
    } else {
        cardinal(whole.parse().unwrap())
    };
    if value != clean {
        let last = words.rsplit(['-', ' ']).next().unwrap();
        let ordinal = match last {
            "one" => "first",
            "two" => "second",
            "three" => "third",
            "five" => "fifth",
            "eight" => "eighth",
            "nine" => "ninth",
            "twelve" => "twelfth",
            _ if last.ends_with('y') => return format!("{}ieth", words.trim_end_matches('y')),
            _ => return format!("{words}th"),
        };
        words.replace_range(words.len() - last.len().., ordinal);
    }
    let separator = if pieces.clone().count() > 1 { " dot " } else { " point " };
    for part in pieces {
        words.push_str(separator);
        words.push_str(&digits(part));
    }
    words
}

pub(super) fn script(text: &str) -> String {
    static NUMBER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)(?:(^|\s)-)?\b(?:[0-9]{1,3}(?:,[0-9]{3})+|[0-9]+)(?:(?:\.[0-9]+)+|st|nd|rd|th)?\b").unwrap()
    });
    let text = text.replace(['’', '‘'], "'").replace(['“', '”'], "\"").replace(['—', '–', '…'], ", ")
        .replace(['‑', '−'], "-");
    let text = NUMBER.replace_all(&text, |m: &regex::Captures| {
        if m.get(1).is_some() {
            format!(" minus {}", number(m[0].trim_start().trim_start_matches('-')))
        } else {
            number(&m[0])
        }
    });
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",");
    // On these short replies a vocative pause can swallow the last word or blur a consonant.
    match line.to_ascii_lowercase().as_str() {
        "yes, sir?" => "Yes Sir?".into(),
        "at your service, sir." | "at your service, sir!" => "At your service sir.".into(),
        "i'm back online, sir." => "I'm back online Sir.".into(),
        "reply sent, sir." => "Re-pli sent, Sir.".into(),
        s if s.ends_with(", and") || s.ends_with(", but") => format!("{line},"),
        _ => line,
    }
}

/// Plan the entire clause before synthesis. A long reply can take several
/// breaths, but a word we cannot pronounce needs the phonemizer for the whole line.
pub(super) fn parts(text: &str) -> Option<Vec<&str>> {
    if !text.chars().all(|c| c.is_ascii_alphabetic() || " .!?,:;-'\"".contains(c)) {
        return None;
    }
    let mut parts = Vec::new();
    let mut pending = vec![text.trim()];
    while let Some(line) = pending.pop() {
        if line.len() <= 176 && line.split_whitespace().count() <= 22 {
            if line.bytes().filter(u8::is_ascii_alphabetic).count() < 2 {
                return None;
            }
            parts.push(line);
            continue;
        }
        if parts.len() + pending.len() >= 3 {
            return None;
        }
        // Prefer a natural pause near the middle to cutting at the word limit.
        let cut = line.match_indices(' ').map(|(i, _)| i)
            .filter(|&i| i.min(line.len() - i) >= line.len() / 3)
            .max_by_key(|&i| {
                let pause = line[..i].ends_with(['.', '?', '!', ',', ':', ';']);
                let conjunction = line[i..].starts_with(" and ") || line[i..].starts_with(" but ");
                (pause, conjunction, std::cmp::Reverse(i.abs_diff(line.len() / 2)))
            })?;
        pending.push(&line[cut + 1..]);
        pending.push(&line[..cut]);
    }
    Some(parts)
}

pub(super) struct Engine {
    bpe: Tokens,
    embed: Session,
    lang: Session,
    decoder: Session,
}

impl Engine {
    pub(super) fn open(path: &Path, threads: usize) -> Result<Self> {
        let part = |n: &str, j| session(&path.join(format!("onnx/{n}_q4.onnx")), j);
        Ok(Self {
            bpe: Tokens::new(&path.join("tokenizer.json"))?,
            embed: part("embed_tokens", 1)?,
            lang: part("language_model", threads)?,
            decoder: part("conditional_decoder", threads)?,
        })
    }

    fn emit(&mut self, profile: &Prompt, text: &str, cancelled: &dyn Fn() -> bool) -> Result<Vec<i64>> {
        let mut ids = self.bpe.tokenize(text);
        let mut inputs: Vec<(String, DynValue)> = Vec::with_capacity(27);
        let names: Vec<_> = (0..12).flat_map(|i| [format!("{i}.key"), format!("{i}.value")]).collect();
        for name in &names {
            inputs.push((format!("past_key_values.{name}"), Tensor::from_array(([1usize, 12, 0, 64], Vec::<f32>::new()))?.into_dyn()));
        }
        let mut total = 0usize;
        let mut generated = Vec::new();
        let letters = text.chars().filter(char::is_ascii_alphabetic).count();
        for _ in 0..(32 + letters * 4).min(375) {
            if cancelled() {
                return Err("interrupted".into());
            }
            let embed = self.embed.run(ort::inputs!["input_ids"=>Tensor::from_array(([1usize,ids.len()],ids))?])?;
            let mut x = if total == 0 { profile.audio.clone() } else { Vec::new() };
            x.extend_from_slice(embed[0].try_extract_tensor::<f32>()?.1);
            let len = x.len() / WIDTH;
            let position = (total as i64..(total + len) as i64).collect::<Vec<i64>>();
            total += len;
            inputs.push(("inputs_embeds".into(), Tensor::from_array(([1usize, len, WIDTH], x))?.into_dyn()));
            inputs.push(("attention_mask".into(), Tensor::from_array(([1usize, total], vec![1i64; total]))?.into_dyn()));
            inputs.push(("position_ids".into(), Tensor::from_array(([1usize, len], position))?.into_dyn()));
            let mut out = self.lang.run(inputs)?;
            let logits = out["logits"].try_extract_tensor::<f32>()?.1;
            let chosen = next_token(logits, &generated)?;
            if chosen == STOP {
                if generated.len() < (letters * 3 / 4).max(5) {
                    return Err("incomplete clause".into());
                }
                return Ok(generated);
            }
            if chosen >= START {
                return Err("invalid speech token".into());
            }
            generated.push(chosen);
            ids = vec![chosen];
            inputs = Vec::with_capacity(27);
            for name in &names {
                inputs.push((format!("past_key_values.{name}"), out.remove(format!("present.{name}")).ok_or("missing attention cache")?));
            }
        }
        Err("speech did not finish".into())
    }

    pub(super) fn speak(&mut self, p: &Prompt, parts: &[&str], cancelled: &dyn Fn() -> bool) -> Result<Vec<f32>> {
        // Generate each breath with a fresh attention cache, then decode them together
        // against the same prompt. A continuation needs a pause instead of a full stop.
        let mut all = p.tokens.clone();
        for (i, &part) in parts.iter().enumerate() {
            if cancelled() {
                return Err("interrupted".into());
            }
            if i > 0 {
                all.extend([SILENCE; 2]);
            }
            let continuation;
            let text = if i + 1 < parts.len() && part.ends_with(char::is_alphabetic) {
                continuation = format!("{part},");
                &continuation
            } else {
                part
            };
            all.extend(self.emit(p, text, cancelled)?);
        }
        if cancelled() {
            return Err("interrupted".into());
        }
        all.extend([SILENCE; 3]);
        let out = self.decoder.run(ort::inputs![
            "speech_tokens"=>Tensor::from_array(([1usize,all.len()],all))?,
            "speaker_embeddings"=>Tensor::from_array(([1usize,192],p.speaker.clone()))?,
            "speaker_features"=>Tensor::from_array(([1usize,p.features.len()/80,80],p.features.clone()))?
        ])?;
        let wave = out[0].try_extract_tensor::<f32>()?.1;
        if !audible(wave) {
            return Err("silent or invalid clause".into());
        }
        Ok(wave.to_vec())
    }
}

/// Greedy decoding with the release's 1.2 repetition penalty, applied once per id.
fn next_token(logits: &[f32], previous: &[i64]) -> Result<i64> {
    let scores = logits.rchunks_exact(STOP as usize + 1).next().ok_or("missing scores")?;
    let mut penalised = scores.to_vec();
    for &id in previous.iter().chain([&START]) {
        let v = scores[id as usize];
        penalised[id as usize] = if v < 0. { v * 1.2 } else { v / 1.2 };
    }
    // A held token can trap the decoder in a pause. Let it choose the next
    // best sound (including STOP) before the clause has to be discarded.
    if let Some(&last) = previous.last().filter(|&&id| previous.ends_with(&[id; 5])) {
        penalised[last as usize] = f32::NEG_INFINITY;
    }
    let (i, value) = penalised.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).ok_or("no scores")?;
    if !value.is_finite() {
        return Err("invalid score".into());
    }
    Ok(i as i64)
}

fn audible(samples: &[f32]) -> bool {
    if !samples.iter().all(|x| x.is_finite()) {
        return false;
    }
    let mut voiced = 0;
    let mut gap = 0;
    for frame in samples.chunks(480) {
        if crate::dsp::rms(frame) > 0.003 {
            voiced += 1;
            gap = 0;
        } else {
            gap += 1;
        }
        if gap > 44 {
            return false;
        }
    }
    voiced >= 6 && voiced * 480 * 4 >= samples.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_voice_reads_everyday_numbers_and_punctuation_in_the_same_voice() {
        for (text, spoken) in [
            ("I’ll check — 2 minutes.", "I'll check, two minutes."),
            ("Sir, your 10 minute timer has finished.", "Sir, your ten minute timer has finished."),
            ("It’s −3.05 degrees.", "It's minus three point Zero five degrees."),
            ("1,250 on the 23rd.", "one thousand two hundred and fifty on the twenty-third."),
            ("The 12th, 20th and 31st.", "The twelfth, twentieth and thirty-first."),
            ("Version 3.2.0, code 007.", "Version three dot two dot Zero, code Zero Zero seven."),
            ("A mouse, a keyboard, and", "A mouse, a keyboard, and,"),
            ("At your service, Sir.", "At your service sir."),
            ("Yes, Sir?", "Yes Sir?"),
            ("No.", "No."),
        ] {
            assert_eq!(script(text), spoken, "{text}");
            assert!(parts(spoken).is_some());
        }
        assert_eq!(script("No, Sir?"), "No, Sir?");
    }

    #[test]
    fn private_voice_keeps_long_replies_whole_and_bounded() {
        let line = "I can see the mouse beside your keyboard, and I can also see your headphones on the desk just behind the second monitor.";
        let split = parts(line).unwrap();
        assert_eq!(split.len(), 2);
        assert!(split[0].ends_with(','));
        assert_eq!(split.join(" "), line);
        for n in [22, 23, 45, 80] {
            let words = "word ".repeat(n);
            let split = parts(&words).unwrap();
            assert!(split.iter().all(|s| s.len() <= 176 && s.split_whitespace().count() <= 22));
            assert_eq!(split.join(" "), words.trim());
        }
        assert!(parts(&"word ".repeat(89)).is_none());
        assert!(parts(&"a".repeat(177)).is_none());
        assert!(parts(&format!("{line} Hör zu.")).is_none());
    }

    #[test]
    fn private_voice_rejects_bad_or_incomplete_sentences() {
        assert!(parts("I've found the mouse, Sir.").is_some());
        for unsupported in ["", "?", "Set it to 86.", "Hör zu.", "[laugh]"] {
            assert!(parts(unsupported).is_none());
        }
        assert!(!audible(&[]));
        assert!(!audible(&[f32::NAN; 10000]));
        assert!(!audible(&[0.; 48000]));
        let mut wave = vec![0.01; 24_000];
        assert!(audible(&wave));
        wave.resize(48_000, 0.);
        assert!(!audible(&wave));
    }

    #[test]
    fn private_voice_scores_only_the_last_frame_and_penalises_repeats_once() {
        let width = (STOP + 1) as usize;
        let mut logits = vec![-10.; width * 2];
        logits[1] = 100.;
        logits[width + 7] = 6.;
        logits[width + 9] = 4.8;
        assert_eq!(next_token(&logits, &[7, 7, 7]).unwrap(), 7);
        assert_eq!(next_token(&logits, &[7; 5]).unwrap(), 9);
        assert_eq!(next_token(&logits, &[7, 7, 7, 7, 8, 7]).unwrap(), 7);
        logits[width + 9] = 5.1;
        assert_eq!(next_token(&logits, &[7, 7]).unwrap(), 9);
        logits[width + 9] = -1.1;
        logits[width + 7] = -1.;
        assert_eq!(next_token(&logits, &[7]).unwrap(), 9);
        logits[width + STOP as usize] = 0.;
        assert_eq!(next_token(&logits, &[]).unwrap(), STOP);
        assert!(next_token(&[0.], &[]).is_err());
    }
}
