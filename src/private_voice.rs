//! Optional private voice for J.A.I.'s own replies. Only an explicit local import
//! can fetch weights. Inference never reads the original recordings or uses a network.
//! This has no connection to enrolling the owner or recognising who spoke.
use crate::{config::JaiConfig, dsp, installer, jai_voice_dsp::{Mood, PrivateMix}, tts::KOKORO_RATE, voice_reference};
use ort::session::Session;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tracing::{info, warn};

#[path = "voice_colour.rs"]
mod colour;
#[path = "voice_nano.rs"]
mod nano;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const PROFILE: &str = "profile.json";
const NANO: &str = "https://huggingface.co/Masterx/chatterbox-nano-ONNX/resolve/dd54e272a5706eebebcd781d69cfb47463441218";
const COLOUR: &str = "https://huggingface.co/moonbox-dev/OpenVoiceV2-ONNX/resolve/1be2e319a10a88ff2d268eb1ec2977740df729f2";
const MODELS: &[(&str, u64, &str)] = &[
    ("tokenizer.json", 3_562_272, "3f04e34bea22f9144d1a19151154095bc9ce0430bf421304f5797e716288a906"),
    ("onnx/conditional_decoder_q4.onnx", 2179022, "dccb7a6cea3472dc7f7d070eeb70ade18e6327fb4ec61a3d62cf211bfed90ea2"),
    ("onnx/conditional_decoder_q4.onnx_data", 246397384, "b5c5317e0b79a1a19dd3d5e2b2091ea06b15716716ab801a54eaeb906c6971ec"),
    ("onnx/embed_tokens_q4.onnx", 3197, "c506a66346fdd64cd43c15bb1ce3815a21839017a6bc37a76578e7d1fc44ab3a"),
    ("onnx/embed_tokens_q4.onnx_data", 27964788, "0e872b16aa420b3113767e1520535b3959063584bc3499a2a4bcf2d5359b193f"),
    ("onnx/language_model_q4.onnx", 108402, "1949cc7ffbd240f6d2aada650655e628bbdc49adb786c8c7a6fcceffa463f059"),
    ("onnx/language_model_q4.onnx_data", 83330000, "22cb15777c54596b4676a84036ddf20cf0d1bdb3ad66b2527b4817ec011851f7"),
    ("onnx/speech_encoder_q4.onnx", 1105930, "6baedcdbab54c07bcad345a343b8dceecfeb5893c955096ceb7e2024513ea283"),
    ("onnx/speech_encoder_q4.onnx_data", 130857924, "15f4e52b0bd202275c5d70e922b8f9eeb9fec3ce1f7a3410144e68c45b6a2900"),
    ("fp16/converter.onnx", 64313099, "22a79ab872d1fd3b9da5853f7725b97fddac1a6eee18f8478ea5d010973fa4c3"),
    ("fp16/ref_encoder.onnx", 1635922, "50742432520f98aabe70148674109fbe66a33f3a73fa5cd014edd600830b6321"),
];

fn directory(cfg: &JaiConfig) -> PathBuf {
    Path::new(&cfg.kokoro_model_path).with_file_name("private_voice")
}

/// One of `MODELS` as it was downloaded, its weights too: a swapped file must never be executed.
fn checked(dir: &Path, name: &str) -> Result<PathBuf> {
    let mut known = false;
    for &(file, size, hash) in MODELS.iter().filter(|m| m.0.trim_end_matches("_data") == name) {
        let path = dir.join(file);
        if path.metadata()?.len() != size || installer::sha256(&path)? != hash {
            return Err(format!("{file} failed its integrity check").into());
        }
        known = true;
    }
    known.then(|| dir.join(name)).ok_or_else(|| format!("{name} is none of the voice's files").into())
}

fn session(dir: &Path, name: &str, threads: usize) -> Result<Session> {
    let plain = Session::builder(crate::config::ort_env()?)?;
    // The decoder takes hundreds of MB of scratch memory for a line: it keeps them from one step
    // to the next, and `Engine::speak` has them given back once the line is done.
    let builder = if name.contains("decoder") { plain.with_memory_pattern(false).unwrap_or_else(|e| e.recover()) } else { crate::config::lean(plain) };
    Ok(builder
        .with_intra_threads(threads)
        .unwrap_or_else(|e| e.recover())
        .with_config_entry("session.force_spinning_stop", "1")
        .unwrap_or_else(|e| e.recover())
        // (Nothing runs side by side for this: the processor is one stream of work. It spares the
        // decoder's thousands of steps being compared with each other for memory to share, four
        // of the five seconds its opening took.)
        .with_parallel_execution(true)
        .unwrap_or_else(|e| e.recover())
        .with_inter_threads(2)
        .unwrap_or_else(|e| e.recover())
        .with_config_entry("session.inter_op.allow_spinning", "0")
        .unwrap_or_else(|e| e.recover())
        .commit_from_file(checked(dir, name)?)?)
}

/// `a` and `b` at the same time: each opens a model of its own.
fn both<A: Send, B>(a: impl FnOnce() -> Result<A> + Send, b: impl FnOnce() -> Result<B>) -> Result<(A, B)> {
    std::thread::scope(|scope| {
        let a = scope.spawn(|| a().map_err(|e| e.to_string()));
        let b = b();
        Ok((a.join().map_err(|_| "a model could not be opened")??, b?))
    })
}

#[derive(Serialize, Deserialize)]
struct Profile {
    prompt: nano::Prompt,
    colour: Vec<f32>,
    #[serde(default)]
    mix: PrivateMix,
}

fn clip(path: &Path, min: f32, max: f32) -> Result<Vec<f32>> {
    if !path.is_file() || path.metadata()?.len() > 12_000_000 {
        return Err("Pick a short, local speech recording.".into());
    }
    let (mut samples, rate) = voice_reference::decode(path)?;
    if !(8000..=192000).contains(&rate)
        || !(min..=max).contains(&(samples.len() as f32 / rate as f32))
        || !samples.iter().all(|v| v.is_finite())
        || voice_reference::speech_rms_db(&samples, rate).is_none()
    {
        return Err(format!("Use {min} to {max} seconds of clear speech from one speaker.").into());
    }
    if rate != KOKORO_RATE {
        samples = dsp::resample(&samples, rate, KOKORO_RATE);
    }
    Ok(samples)
}

/// First clip supplies the English delivery. More examples refine the tone
/// of the phoneme-based voice used for other languages and custom accents.
pub(crate) async fn import(cfg: &JaiConfig, paths: &[PathBuf]) -> std::result::Result<(), String> {
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Err("Voice import is disabled in scripted sessions.".into());
    }
    if !(1..=24).contains(&paths.len()) {
        return Err("Give one reference clip and up to 23 additional examples.".into());
    }
    let mut samples = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        samples.push(clip(p, if i == 0 { 4. } else { 1. }, 10.).map_err(|e| e.to_string())?);
    }
    let dir = directory(cfg);
    let http = reqwest::Client::new();
    for &(name, size, hash) in MODELS {
        let repo = if name.starts_with("fp16/") { COLOUR } else { NANO };
        let url = format!("{repo}/{name}");
        installer::fetch(&http, (&url, size, hash), &dir.join(name), name, &|line| info!("[VOICE] {line}")).await?;
    }
    write_profile(&dir, &samples).map_err(|e| e.to_string())
}

fn write_profile(dir: &Path, samples: &[Vec<f32>]) -> Result<()> {
    let prompt = nano::Prompt::make(dir, &samples[0])?;
    let colour = colour::reference(dir, samples)?;
    let profile = Profile { prompt, colour, mix: PrivateMix::default() };
    if !profile.valid() {
        return Err("Could not measure a usable voice.".into());
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, &profile)?;
    tmp.as_file().sync_all()?;
    tmp.persist(dir.join(PROFILE))?;
    Ok(())
}

impl Profile {
    fn valid(&self) -> bool {
        self.prompt.valid() && self.colour.len() == 256 && self.colour.iter().all(|x| x.is_finite()) && self.colour.iter().any(|x| x.abs() > 1e-5)
    }
}

/// A filename can stand for a short recorded response. Never select one by substring,
/// drop a negation, or answer a question with the declarative recording.
fn words(text: &str) -> Option<String> {
    let line = text.trim().trim_end_matches('.');
    if line.is_empty() || line.len() > 100 || !line.chars().all(|c| c.is_ascii_alphanumeric() || " ,'-".contains(c)) {
        return None;
    }
    Some(line.replace(',', " ").split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase())
}

/// A clause as the English model reads it; None: another voice must say it.
fn own_words(text: &str) -> Option<String> {
    crate::phonemizer::plain_english(text).map(|line| nano::script(&line)).filter(|line| nano::parts(line).is_some())
}

pub(crate) struct Voice {
    /// None where its models are not (a phone, for which they are too large): then Kokoro speaks, in this voice's colour.
    direct: Option<nano::Engine>,
    colour: colour::Converter,
    profile: Profile,
    lines: BTreeMap<String, Vec<f32>>,
    pub(crate) stamp: String,
}

impl Voice {
    pub(crate) fn mix(&self) -> PrivateMix {
        self.profile.mix
    }

    pub(crate) fn load(cfg: &JaiConfig) -> Option<Box<Self>> {
        let dir = directory(cfg);
        if !dir.join(PROFILE).is_file() {
            return None;
        }
        match Self::open(&dir, cfg.tts_thread_count()) {
            Ok(voice) => {
                info!("[VOICE] Private speech profile ready (local CPU). Mix {:?}", voice.mix());
                Some(Box::new(voice))
            }
            Err(e) => {
                warn!("[VOICE] Private voice unavailable ({e}). Using the standard voice.");
                None
            }
        }
    }

    fn open(dir: &Path, threads: usize) -> Result<Self> {
        let path = dir.join(PROFILE);
        if path.metadata()?.len() > 6_000_000 {
            return Err("invalid voice profile".into());
        }
        let profile: Profile = serde_json::from_slice(&fs::read(&path)?)?;
        if !profile.valid() {
            return Err("invalid voice profile".into());
        }
        let mut stamp = installer::sha256(&path)?;
        let mut lines = BTreeMap::new();
        let replies = dir.join("replies").join(&stamp[..16]);
        let mut files: Vec<_> = fs::read_dir(replies).into_iter().flatten().flatten().take(40).collect();
        files.sort_by_key(|e| e.file_name());
        for item in files {
            let file = item.path();
            if file.extension().is_none_or(|s| s != "wav") || !item.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let Some(name) = file.file_stem().and_then(|s| s.to_str()).and_then(words) else { continue };
            if let Ok(pcm) = clip(&file, 0.2, 5.) {
                stamp.push_str(&name);
                stamp.push_str(&installer::sha256(&file)?);
                lines.insert(name, pcm);
            }
        }
        let (colour, direct) = both(|| colour::Converter::open(dir, threads.min(9)), || dir.join("onnx").is_dir().then(|| nano::Engine::open(dir, threads, &profile.prompt)).transpose())?;
        Ok(Self { direct, colour, profile, lines, stamp })
    }

    /// The English model has its own rhythm and speaker. For whole phrases in another language,
    /// pronunciation overrides, unusual rates or inconclusive output, keep eSpeak's diction.
    pub(crate) fn speak(&mut self, text: &str, speed: f32, mood: Mood, cancelled: &dyn Fn() -> bool) -> Result<Option<Vec<f32>>> {
        let Some(direct) = self.direct.as_mut() else { return Ok(None) };
        let pitch = 2f32.powf(mood.pitch_st / 12.);
        let factor = speed / pitch;
        let Some(line) = own_words(text).filter(|_| TEMPO_RANGE.contains(&factor)) else { return Ok(None) };
        let Some(parts) = nano::parts(&line) else { return Ok(None) };
        let raw = direct.speak(&self.profile.prompt, &parts, cancelled)?;
        let shifted = if mood.pitch_st.abs() > 0.01 { crate::jai_voice_dsp::hermite_resample(&raw, pitch as f64) } else { raw };
        Ok(Some(tempo(shifted, factor)))
    }

    /// Recorded answers can have very different acoustics. Only play one as a backup.
    pub(crate) fn recording(&self, text: &str, speed: f32) -> Option<Vec<f32>> {
        Some(tempo(self.lines.get(&words(text)?)?.clone(), speed))
    }

    pub(crate) fn convert(&mut self, source: &[f32]) -> Option<Vec<f32>> {
        match self.colour.convert(source, &self.profile.colour) {
            Ok(pcm) => Some(pcm),
            Err(e) => {
                warn!("[VOICE] Keeping the original clause ({e}).");
                None
            }
        }
    }
}

const TEMPO_RANGE: std::ops::RangeInclusive<f32> = 0.7..=1.35;

/// Waveform-similarity overlap-add. Select the most continuous join within
/// one pitch period of the next nominal hop. The source clock never accumulates drift.
fn tempo(x: Vec<f32>, factor: f32) -> Vec<f32> {
    const HOP: usize = 576;
    const FADE: usize = 288;
    const SEARCH: usize = 156;
    if (factor - 1.).abs() < 0.005 || x.len() < HOP * 3 || !TEMPO_RANGE.contains(&factor) {
        return x;
    }
    let mut out = x[..HOP + FADE].to_vec();
    loop {
        let join = out.len() - FADE;
        let wanted = ((join as f32 * factor).round() as usize).min(x.len() - FADE);
        let last = wanted + SEARCH + HOP + FADE >= x.len();
        let mut best = wanted;
        let mut score = f32::MIN;
        for at in (wanted - SEARCH..=(wanted + SEARCH).min(x.len() - FADE)).step_by(2) {
            let (mut dot, mut power) = (0., 1e-8);
            for j in (0..FADE).step_by(3) {
                let v = x[at + j];
                dot += v * out[join + j];
                power += v * v;
            }
            let quality = dot / power.sqrt() - 0.00005 * at.abs_diff(wanted) as f32;
            if quality > score {
                best = at;
                score = quality
            }
        }
        for j in 0..FADE {
            let t = 0.5 - 0.5 * (std::f32::consts::PI * j as f32 / FADE as f32).cos();
            out[join + j] += t * (x[best + j] - out[join + j]);
        }
        if last {
            out.extend_from_slice(&x[best + FADE..]);
            break;
        }
        out.extend_from_slice(&x[best + FADE..best + FADE + HOP]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_voice_keeps_older_profiles_bright_and_remembers_a_natural_mix() {
        let old = r#"{"prompt":{"audio":[],"tokens":[],"speaker":[],"features":[]},"colour":[]}"#;
        let mut profile: Profile = serde_json::from_str(old).unwrap();
        assert_eq!(profile.mix, PrivateMix::Bright);
        profile.mix = PrivateMix::Natural;
        let json = serde_json::to_string(&profile).unwrap();
        assert_eq!(serde_json::from_str::<Profile>(&json).unwrap().mix, PrivateMix::Natural);
    }

    #[test]
    fn a_german_name_or_an_accent_keeps_his_own_voice() {
        let own = |text: &str| own_words(&crate::tts::normalize_for_speech(text));
        for text in [
            "Germany news: Police probe homophobic attack at Berlin bar.", "Here's what DW reports from Germany, Sir: Germany: 2 dead, several missing after apartment building collapses.",
            "Herr Müller moved the lesson to room 204.", "Now playing Déjà Vu by Beyoncé (live).", "It's 21 °C & sunny, 40 % humidity.", "Bremen 2, Freiburg 1.", "The B2 exam, an MP3 and a 4K film.",
        ] {
            assert!(own(text).is_some(), "{text}: {:?}", crate::tts::normalize_for_speech(text));
        }
        assert_eq!(own("Police probe attack at Berlin bar.").as_deref(), Some("Police probe attack at Berlin bar."));
        for text in ["Die Bahn kommt heute nicht pünktlich an.", "Добрый вечер, Sir."] {
            assert_eq!(own(text), None, "{text}");
        }
    }

    /// Which clauses of the texts in `JAI_LINES` (one a line) another voice would say, and why. With `JAI_VOICE_DIR`
    /// (his folder `private_voice`) they are made too.
    #[test]
    #[ignore]
    fn every_clause_in_one_voice() {
        let Ok(path) = std::env::var("JAI_LINES") else { return };
        let mut voice = std::env::var("JAI_VOICE_DIR").ok().map(|dir| Voice::open(Path::new(&dir), 6).unwrap());
        let (mut all, mut other, mut before) = (0, 0, 0);
        for line in fs::read_to_string(path).unwrap().lines() {
            let mut splitter = crate::tts::ClauseSplitter::for_text();
            let mut clauses = splitter.push(line);
            clauses.extend(splitter.flush());
            for clause in clauses {
                let speech = crate::tts::normalize_for_speech(&clause);
                all += 1;
                before += usize::from(crate::phonemizer::language_runs(&speech).len() > 1 || !speech.is_ascii());
                let why = match (own_words(&speech), &mut voice) {
                    (None, _) => "another voice".to_string(),
                    (Some(line), Some(voice)) => match voice.direct.as_mut().expect("its engine").speak(&voice.profile.prompt, &nano::parts(&line).unwrap(), &|| false) {
                        Ok(_) => continue,
                        Err(e) => e.to_string(),
                    },
                    _ => continue,
                };
                other += 1;
                println!("{why}: {speech}");
            }
        }
        println!("{other} of {all} clauses in another voice ({before} hold a German word or an accent)");
    }

    #[test]
    fn private_voice_matches_only_whole_statements_and_keeps_a_fallback() {
        assert_eq!(words(" Very good, Sir. "), words("very good sir"));
        assert_ne!(words("No, Sir."), words("No, Sir?"));
        assert_ne!(words("Welcome home."), words("Welcome home, Sir."));
        assert!(words("../outside").is_none());
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(PROFILE), b"{}").unwrap();
        assert!(Voice::open(dir.path(), 1).is_err());
        let silent = dir.path().join("silent.wav");
        fs::write(&silent, crate::tts::wav_i16(&vec![0.; 5 * 24000], KOKORO_RATE)).unwrap();
        assert!(clip(&silent, 4., 10.).is_err());
        assert_eq!(MODELS.len(), 11);
        assert!(MODELS.iter().all(|(name, size, hash)| !name.contains("..") && *size > 0 && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())));
    }

    #[test]
    fn private_voice_speed_preserves_pitch_and_joins_without_clicks() {
        let tone: Vec<_> = (0..48000).map(|i| (std::f32::consts::TAU * i as f32 / 160.).sin() * 0.16).collect();
        assert_eq!(tempo(tone.clone(), 1.), tone);
        let night = 0.98 * 0.94 * Mood::GENTLE.tempo;
        for speed in [0.7, night, 0.98, 1.08, 1.18, 1.35] {
            assert!(TEMPO_RANGE.contains(&speed));
            let y = tempo(tone.clone(), speed);
            assert!((y.len() as f32 - 48000. / speed).abs() < 500.);
            let mut up = 0;
            for pair in y.windows(2) {
                if pair[0] < 0. && pair[1] >= 0. {
                    up += 1;
                }
                assert!((pair[1] - pair[0]).abs() < 0.015);
            }
            assert!((up as f32 * 24000. / y.len() as f32 - 150.).abs() < 3.);
        }
    }
}
