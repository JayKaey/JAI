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

pub(super) fn suitable(text: &str) -> bool {
    text.len() <= 176
        && text.chars().filter(char::is_ascii_alphabetic).count() >= 3
        && text.split_whitespace().count() <= 22
        && text.chars().all(|c| c.is_ascii_alphabetic() || " .!?,:;-'\"".contains(c))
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
        // Keep the momentary wake reply in one breath.
        let mut ids = self.bpe.tokenize(if text.eq_ignore_ascii_case("Yes, Sir?") { "Yes Sir?" } else { text });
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
            if chosen >= START || generated.iter().rev().take_while(|&&v| v == chosen).count() >= 16 {
                return Err("repeated sound".into());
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

    pub(super) fn speak(&mut self, p: &Prompt, text: &str, cancelled: &dyn Fn() -> bool) -> Result<Vec<f32>> {
        let mut all = p.tokens.clone();
        let tokens = self.emit(p, text, cancelled)?;
        if cancelled() {
            return Err("interrupted".into());
        }
        all.extend_from_slice(&tokens);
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
    fn private_voice_rejects_bad_or_incomplete_sentences() {
        assert!(suitable("I've found the mouse, Sir."));
        assert!(!suitable("Set it to 86."));
        assert!(!suitable("Hör zu."));
        assert!(!suitable("[laugh]"));
        assert!(!suitable(&"word ".repeat(23)));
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
