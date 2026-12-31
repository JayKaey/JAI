//! Whisper speed and accuracy on fixed command clips, measured on this machine.
//!
//! `cargo test --release --bin jai stt::bench -- --ignored --nocapture`
//!
//! The clips are synthesised offline with JAI's own Kokoro path (only voices already cached
//! under `models/voices/`, so nothing is written into the models folder), resampled to 16 kHz,
//! put into room noise (and a noisier copy with mains hum) with the VAD's 500 ms pre-roll and its
//! hangover, then transcribed through `transcribe` exactly as the microphone's clips are. Every
//! variant hears every clip in the same round, interleaved, so a CPU that other programs load
//! slows all of them alike: compare the numbers within one run.
//!
//! `JAI_MODELS` (default: `models` in the project folder), `JAI_ESPEAK` (the eSpeak-NG folder,
//! default `runtime/espeak-ng` there),
//! `JAI_BENCH_ROUNDS` (default 2) and `JAI_BENCH_ONLY` (comma list of variant labels).
//!
//! 2026-11-09, ggml-small (q8_0), 8 threads, other builds running: v22 844 ms median (783 ms for
//! 1.5-3 s clips), 6.1 % English word errors; one pass 559 ms (509 ms), 4.7 %. The voices are
//! English ones, so the German phrases measure nothing but the language check.

use super::*;
use crate::tts::{self, Kokoro};
use std::path::PathBuf;

const PHRASES: &[&str] = &[
    "JAI, show me the world.",
    "JAI, close the Earth.",
    "Close it.",
    "Switch to satellite view.",
    "JAI, open my stats.",
    "Close yourself.",
    "Move it to the middle of my screen.",
    "JAI, what's playing?",
    "Hide your core.",
    "Open Spotify and play some music.",
    "JAI, schließ die Erde.",
    "Wie spät ist es?",
];
/// An American, a British and a Spanish voice (accented English) for Sir's voice.
const VOICES: &[&str] = &["am_adam", "bm_george", "em_alex"];

pub(super) struct Clip {
    pub text: &'static str,
    pub label: String,
    pub pcm: Vec<f32>,
    pub voiced_ms: u32,
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty()).unwrap_or_else(|| default.to_string())
}

pub(super) fn models_dir() -> PathBuf {
    PathBuf::from(env_or("JAI_MODELS", concat!(env!("CARGO_MANIFEST_DIR"), "/models")))
}

fn espeak_dir() -> String {
    env_or("JAI_ESPEAK", concat!(env!("CARGO_MANIFEST_DIR"), "/runtime/espeak-ng"))
}

fn noise(n: usize, level: f32, hum: f32, seed: &mut u32) -> Vec<f32> {
    (0..n)
        .map(|i| {
            *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let white = ((*seed >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0) * level;
            white + hum * (std::f32::consts::TAU * 100.0 * i as f32 / SAMPLE_RATE as f32).sin()
        })
        .collect()
}

/// Every phrase in every voice, in room noise; the Spanish voice once more in a noisy room.
pub(super) fn synth_clips() -> Vec<Clip> {
    let models = models_dir();
    let mut cfg = JaiConfig::default();
    cfg.kokoro_model_path = models.join("kokoro-v1.0.onnx").to_string_lossy().into_owned();
    cfg.kokoro_voices_archive_path = models.join("voices-v1.0.bin").to_string_lossy().into_owned();
    cfg.espeak_path = Some(espeak_dir());
    cfg.tts_gpu = false;
    let cache = models.join("voices").join("voices-v1.0");
    let phonemizer = crate::phonemizer::Phonemizer::new(cfg.espeak_path.as_deref());
    let mut kokoro = Kokoro::load(&cfg).expect("Kokoro loads from the models folder");
    let mut seed = 0x0bad_5eedu32;
    let mut clips = Vec::new();
    for voice in VOICES {
        // Only cached voice tables: extracting one would write into the shared models folder.
        assert!(cache.join(format!("{voice}.bin")).exists(), "voice {voice} is not cached in {}", cache.display());
        for (k, text) in PHRASES.iter().enumerate() {
            let ipa = phonemizer.phonemize(&tts::normalize_for_speech(text));
            let audio24 = kokoro.synthesize(&ipa, voice, 1.0).expect("synthesis");
            let mut speech = dsp::resample(&audio24, tts::KOKORO_RATE, SAMPLE_RATE as u32);
            let level = dsp::rms(&speech).max(1e-6);
            speech.iter_mut().for_each(|s| *s *= 0.05 / level);
            let voiced_ms = speech.chunks(SAMPLE_RATE / 50).filter(|w| dsp::rms(w) > 0.012).count() as u32 * 20;
            let tail_ms = if voiced_ms > 1200 { 450 } else { 220 };
            let rooms: &[(&str, f32, f32)] = if *voice == "em_alex" && k % 2 == 0 { &[("quiet", 0.003, 0.0), ("noisy", 0.012, 0.006)] } else { &[("quiet", 0.003, 0.0)] };
            for (room, level, hum) in rooms {
                let mut pcm = noise(SAMPLE_RATE / 2, *level, *hum, &mut seed);
                let bed = noise(speech.len(), *level, *hum, &mut seed);
                pcm.extend(speech.iter().zip(bed).map(|(s, n)| s + n));
                pcm.extend(noise(SAMPLE_RATE * tail_ms / 1000, *level, *hum, &mut seed));
                clips.push(Clip { text, label: format!("{voice}/{room}"), pcm, voiced_ms });
            }
        }
    }
    clips
}

fn words(s: &str) -> Vec<String> {
    normalize(s).split_whitespace().map(str::to_string).collect()
}

/// Word-level edit distance.
pub(super) fn word_errors(heard: &str, said: &str) -> (usize, usize) {
    let (h, r) = (words(heard), words(said));
    let mut prev: Vec<usize> = (0..=h.len()).collect();
    for (i, rw) in r.iter().enumerate() {
        let mut cur = vec![i + 1; h.len() + 1];
        for (j, hw) in h.iter().enumerate() {
            cur[j + 1] = (prev[j] + usize::from(rw != hw)).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        prev = cur;
    }
    (prev[h.len()], r.len())
}

/// The same command for JAI: what the fast path makes of both is the same.
pub(super) fn routes_alike(heard: &str, said: &str) -> bool {
    let route = |t: &str| {
        let t = normalize_stt_transcript(t);
        let wake = crate::wake::WakeWordMatcher::new(&["jai".to_string()], 0.72).evaluate(&t);
        let command = if wake.matched && !wake.command.trim().is_empty() { wake.command } else { t };
        format!("{:?}", crate::intents::parse(&crate::typos::normalize_user_input_typos(&command)))
    };
    normalize(heard) == normalize(said) || route(heard) == route(said) && route(said) != "None"
}

pub(super) struct Variant {
    pub label: &'static str,
    pub flash: bool,
    pub tweak: fn(&mut Settings),
    /// The views that are up while the clips are heard (they go into Whisper's prompt).
    pub scene: &'static [&'static str],
}

#[derive(Default)]
struct Tally {
    ms: Vec<u64>,
    typical_ms: Vec<u64>,
    errors: usize,
    reference: usize,
    exact: usize,
    routed: usize,
    /// English phrases only (the clips' voices are English ones; their German is no measure).
    en_errors: usize,
    en_reference: usize,
    en_routed: usize,
    en_clips: usize,
    second_pass: usize,
    misheard: Vec<String>,
}

fn is_german(text: &str) -> bool {
    text.contains("Erde") || text.starts_with("Wie ")
}

fn median(v: &[u64]) -> u64 {
    let mut s = v.to_vec();
    s.sort_unstable();
    s.get(s.len() / 2).copied().unwrap_or(0)
}

fn pct(v: &[u64], p: usize) -> u64 {
    let mut s = v.to_vec();
    s.sort_unstable();
    s.get((s.len() * p / 100).min(s.len().saturating_sub(1))).copied().unwrap_or(0)
}

fn base_settings(threads: i32) -> Settings {
    Settings {
        threads,
        beam_size: 2,
        prompt: crate::config::WHISPER_DOMAIN_PROMPT.to_string(),
        languages: vec!["de".into(), "en".into()],
        dynamic_ctx: true,
        min_ctx: 128,
        whole_window: false,
        fast: false,
        ear: "",
        sot: 0,
        no_speech: 0,
        eot: 0,
    }
}

fn variants() -> Vec<Variant> {
    vec![
        Variant { label: "v22 (beam 2, detect, prompt)", flash: false, tweak: |_| {}, scene: &[] },
        Variant { label: "one pass", flash: false, tweak: |s| s.fast = true, scene: &[] },
        Variant { label: "one pass, Earth up", flash: false, tweak: |s| s.fast = true, scene: &["earth"] },
        Variant { label: "one pass, no beam retry", flash: false, tweak: |s| (s.fast, s.beam_size) = (true, 1), scene: &[] },
        Variant { label: "one pass + flash_attn", flash: true, tweak: |s| s.fast = true, scene: &[] },
        Variant { label: "v22, greedy", flash: false, tweak: |s| s.beam_size = 1, scene: &[] },
        Variant { label: "v22, English only (no detect)", flash: false, tweak: |s| s.languages = vec!["en".into()], scene: &[] },
        Variant { label: "v22, 12 threads", flash: false, tweak: |s| s.threads = 12, scene: &[] },
    ]
}

/// The settings `SttEngine::start` takes from the configuration.
fn the_apps_settings(cfg: &JaiConfig) -> Settings {
    Settings {
        threads: cfg.whisper_thread_count(),
        beam_size: cfg.whisper_beam_size,
        prompt: String::new(),
        languages: cfg.whisper_languages.clone(),
        dynamic_ctx: cfg.whisper_dynamic_audio_ctx,
        min_ctx: cfg.whisper_min_audio_ctx.clamp(64, 1500),
        whole_window: false,
        fast: cfg.whisper_fast_decode,
        ear: "",
        sot: 0,
        no_speech: 0,
        eot: 0,
    }
}

/// Orders in the middle of other talk: every kept clip in the folder `JAI_CLIPS` is said between
/// two pieces of the talk in `JAI_TALK` (16 kHz WAVs of other people) and heard as the app hears
/// it while that goes on (`mid_talk`). What he makes of the clip alone is what he should do.
/// Then that talk alone, `JAI_MINUTES` of it: what he does there is wrong. The clips are Sir's own:
/// numbers only. `JAI_WHISPER` names the model's file, `JAI_PART=<n>/<of>` a share of the work.
///
/// `cargo test --release --lib his_orders_in_the_middle -- --ignored --nocapture`
#[test]
#[ignore]
fn his_orders_in_the_middle_of_talk() {
    use crate::mid_talk::{Look, Moment, Talk, LEADS};
    let (part, of) = env_or("JAI_PART", "0/1").split_once('/').map(|(n, of)| (n.parse::<usize>().unwrap(), of.parse::<usize>().unwrap())).unwrap();
    let mut cfg = JaiConfig::default();
    cfg.whisper_threads = env_or("JAI_THREADS", "4").parse().unwrap();
    let mut s = the_apps_settings(&cfg);
    let model = models_dir().join(env_or("JAI_WHISPER", "ggml-small.bin")).to_string_lossy().replace('\\', "/");
    let mut engine = WhisperEngine::load(&[model], cfg.whisper_flash_attn.unwrap_or(false), false, &mut s).expect("Whisper loads");
    let wake = crate::wake::WakeWordMatcher::new(&cfg.wake_words, cfg.wake_word_similarity_threshold);
    let mut hear = |clip: Vec<f32>| {
        let ms = (clip.len() / 16) as u32;
        transcribe(&mut engine, clip, ms, &s, crate::config::WHISPER_DOMAIN_PROMPT, None).expect("transcribed")
    };
    let mut looks = 0;
    let mut looked_at = |moment: &Moment, hear: &mut dyn FnMut(Vec<f32>) -> Transcript| -> Look {
        looks += 1;
        let mut look = Look::Nothing;
        for lead in LEADS {
            let clip = moment.clip(lead);
            let whole = clip.len() == moment.clip(usize::MAX).len();
            let t = hear(clip);
            let found = moment.judge(if moment.sure && t.text.is_empty() { &t.unsure } else { &t.text }, &wake, whole);
            if matches!(found, Look::Waits | Look::Order(_)) {
                return found;
            }
            if look == Look::Nothing {
                look = found;
            }
            if look == Look::Nothing && !moment.sure {
                break;
            }
        }
        look
    };
    // When (samples) he does what, and how he knew.
    let mut listen = |pcm: &[f32]| -> Option<(usize, String, &'static str)> {
        let mut talk = Talk::default();
        talk.begins(1, true, false, false);
        for to in (4800..=pcm.len()).step_by(4800) {
            let Some(moment) = talk.goes_on(1, &pcm[..to]) else { continue };
            let look = looked_at(&moment, &mut hear);
            if let (true, Look::Order(called)) = (talk.looked(&moment, &look), look) {
                return Some((to, called.order, if moment.last { "by the last look" } else { "by an earlier look" }));
            }
        }
        talk.ends(1, pcm);
        let whole = hear(pcm.to_vec()).text;
        if let Some(order) = wake.out_of_talk(&whole) {
            return Some((pcm.len(), order, "from the whole"));
        }
        if wake.is_his(&whole) {
            return Some((pcm.len(), wake.evaluate(&whole).command, "all of it is his"));
        }
        while let Some(moment) = talk.open(1, 1) {
            if let Look::Order(called) = looked_at(&moment, &mut hear) {
                return Some((pcm.len(), called.order, "by a look at the end"));
            }
            talk.judged(&moment, false);
        }
        None
    };
    let call = |order: &str| crate::brain::asked_of(order).map(|asked| asked.call);
    let talk: Vec<f32> = recordings("JAI_TALK").iter().flat_map(|clip| voiced(clip)).collect();
    let about = level(&talk);
    let (mut asked, mut right, mut other, mut missed, mut waits) = (0, 0, 0, 0, Vec::new());
    let mut ways: std::collections::BTreeMap<&str, Vec<u64>> = Default::default();
    for (i, clip) in recordings("JAI_CLIPS").iter().enumerate().filter(|(i, _)| i % of == part) {
        let clip = voiced(clip);
        // (Alone he takes it for an order, and his name was in it.)
        let Some((_, said, _)) = listen(&[&[0.0; 8000][..], &clip, &[0.0; 8000]].concat()) else { continue };
        let Some(wanted) = call(&said) else { continue };
        const AROUND: usize = 72_000;
        let from = (i * 2 * AROUND) % (talk.len() - 2 * AROUND);
        let loud = level(&clip) / about;
        let around: Vec<f32> = talk[from..from + 2 * AROUND].iter().map(|x| (x * loud).clamp(-1.0, 1.0)).collect();
        let heard = listen(&[&around[..AROUND], &[0.0; 1600], &clip, &[0.0; 1600], &around[AROUND..]].concat());
        asked += 1;
        match heard {
            None => missed += 1,
            Some((at, order, how)) if call(&order).as_ref() == Some(&wanted) => {
                right += 1;
                waits.push((at.saturating_sub(AROUND + 1600 + clip.len()) / 16) as u64);
                ways.entry(how).or_default().extend(waits.last());
            }
            Some(_) => other += 1,
        }
    }
    println!("CLIPS {asked} orders with his name: {right} right ({} while the talk went on), {other} other, {missed} missed; after the order's end: median {} ms, 9 of 10 within {} ms", ways.iter().filter(|(how, _)| how.ends_with("er look") || how.ends_with("last look")).map(|(_, all)| all.len()).sum::<usize>(), median(&waits), pct(&waits, 90));
    for (how, all) in &ways {
        println!("CLIPS {} {how}, median {} ms", all.len(), median(all));
    }
    let minutes: usize = env_or("JAI_MINUTES", "0").parse().unwrap();
    let (mut wrong, mut heard) = (0, 0);
    for pcm in talk[..talk.len().min(minutes * 60 * 16_000)].chunks(12 * 16_000).enumerate().filter(|(i, _)| i % of == part).map(|(_, pcm)| pcm) {
        heard += pcm.len();
        if let Some((_, order, _)) = listen(pcm) {
            wrong += 1;
            println!("WRONG '{order}'");
        }
    }
    println!("TALK {:.1} minutes without a call: {wrong} orders taken out of it; {looks} looks in all", heard as f32 / 960_000.0);
}

/// What he would do at hearings that were written down before: `JAI_HEARD` holds files of lines "<clip>__<bed>|<language>|<words>",
/// separated by `;`, the first of them the clean clips' ("<clip>|…"). The words are Sir's own: numbers only.
///
/// `cargo test --release --lib orders_of_written_hearings -- --ignored --nocapture`
#[test]
#[ignore]
fn orders_of_written_hearings() {
    let cfg = JaiConfig::default();
    let wake = crate::wake::WakeWordMatcher::new(&cfg.wake_words, cfg.wake_word_similarity_threshold);
    let read = |file: &str| -> std::collections::BTreeMap<String, String> {
        std::fs::read_to_string(file).unwrap_or_default().lines().filter_map(|l| { let mut p = l.splitn(3, '|'); Some((p.next()?.to_string(), p.nth(1)?.to_string())) }).collect()
    };
    let order = |text: &str| wake.out_of_talk(text).or_else(|| wake.is_his(text).then(|| wake.evaluate(text).command));
    let call = |text: &str| order(text).and_then(|order| crate::brain::asked_of(&order)).map(|asked| asked.call);
    let files: Vec<String> = env_or("JAI_HEARD", "").split(';').map(str::to_string).collect();
    let clean = read(&files[0]);
    let heard: Vec<_> = files[1..].iter().map(|f| read(f)).collect();
    let mut ways: Vec<(String, Vec<usize>)> = (0..heard.len()).map(|n| (format!("{}", n + 1), vec![n])).collect();
    for a in 0..heard.len() {
        for b in (0..heard.len()).filter(|b| *b != a) {
            ways.push((format!("{} else {}", a + 1, b + 1), vec![a, b]));
            ways.extend((0..heard.len()).filter(|c| *c != a && *c != b).map(|c| (format!("{} else {} else {}", a + 1, b + 1, c + 1), vec![a, b, c])));
        }
    }
    for kind in ["talk", "music"] {
        for (name, way) in &ways {
            let (mut asked, mut right, mut other, mut named) = (0, 0, 0, 0);
            for (clip, first) in &heard[0] {
                let (id, bed) = clip.split_once("__").unwrap();
                let Some(wanted) = clean.get(id).and_then(|t| call(t)) else { continue };
                if bed.contains("talk") != (kind == "talk") {
                    continue;
                }
                asked += 1;
                let texts: Vec<&str> = way.iter().filter_map(|n| heard[*n].get(clip)).map(String::as_str).collect();
                let _ = first;
                match texts.iter().find_map(|t| call(t)) {
                    Some(got) if got == wanted => right += 1,
                    Some(_) => other += 1,
                    None => named += usize::from(texts.iter().any(|t| order(t).is_some())),
                }
            }
            println!("ORDERS {kind:<6} {name:<18} {right:>2} right, {other:>2} other, {named:>2} named only, of {asked}");
        }
    }
}

/// Sir's orders in a loud room, through all of how he hears: every kept clip in `JAI_CLIPS` is said in the middle of the
/// music or the talk in `JAI_BEDS` (files whose names begin with "talk" are talk), `JAI_DB` louder than that, and what finds
/// speech, goes along with it for his name and writes it down does so as in the app. What he makes of the clip alone is what
/// he should do. `JAI_SAMPLE`: a clip of Sir's voice (`loud_room::alone`); `JAI_WITHOUT`: what he is to do without
/// ("clear alone gate end"); `JAI_PART=<n>/<of>` a share of the work. The clips are Sir's own: numbers only.
///
/// `cargo test --release --lib his_orders_in_a_loud_room -- --ignored --nocapture`
#[test]
#[ignore]
fn his_orders_in_a_loud_room() {
    use crate::crash_guard::lock;
    use crate::mid_talk::{Look, LoneEar, Moment, Talk, LEADS};
    use crate::vad::{EndReason, FrameContext, SileroVad, VadEvent, VadParams, FRAME};
    let (part, of) = env_or("JAI_PART", "0/1").split_once('/').map(|(n, of)| (n.parse::<usize>().unwrap(), of.parse::<usize>().unwrap())).unwrap();
    let mut cfg = JaiConfig::default();
    cfg.whisper_threads = env_or("JAI_THREADS", "4").parse().unwrap();
    cfg.vad_noise_multiplier = env_or("JAI_GATE", "4").parse().unwrap();
    let mut s = the_apps_settings(&cfg);
    let models = models_dir();
    let model = models.join(env_or("JAI_WHISPER", "ggml-small.bin")).to_string_lossy().replace('\\', "/");
    let mut engine = WhisperEngine::load(&[model], cfg.whisper_flash_attn.unwrap_or(false), std::env::var("JAI_CARD").is_ok(), &mut s).expect("Whisper loads");
    let speech = models.join("silero_vad.onnx");
    crate::loud_room::set_models_dir(&PathBuf::from(env_or("JAI_LONE", "")));
    crate::speaker_id::set_models_dir(&models);
    let prints: Vec<Vec<f32>> = recordings("JAI_CLIPS").iter().filter(|c| c.len() >= 40_000).step_by(3).filter_map(|c| crate::speaker_id::print_of(c).ok()).collect();
    let mut print = crate::speaker_id::enrol(&prints).expect("his voice print");
    // (Grown as Sir's own has: with what he said since.)
    for clip in prints.iter().chain(&prints) {
        let judged = print.judge(clip, 2000, false);
        print.learn(clip, 2000, judged);
    }
    // (`Jai::others_speak`)
    let others = |clip: &[f32]| !crate::loud_room::loud(clip) && crate::speaker_id::print_of(clip).is_ok_and(|p| print.likeness_of(&p) < print.bar() + 0.12);
    let sample = std::fs::read(env_or("JAI_SAMPLE", "")).ok().and_then(|b| crate::voice_clips::unwav(&b)).unwrap_or_default();
    let sample = std::sync::Arc::new(sample);
    let without = env_or("JAI_WITHOUT", "");
    let wake = crate::wake::WakeWordMatcher::new(&cfg.wake_words, cfg.wake_word_similarity_threshold);
    let (mut heard_ms, mut hearings, mut alone_ms, mut looks) = (0u64, 0u32, 0u64, 0u32);
    // (How sure he was of the words he heard last, and of those each deed came from.)
    let (sure, sure_of) = (std::cell::Cell::new(0.0f32), std::cell::RefCell::new(Vec::<(f32, String)>::new()));
    // (The voice lock: whether an order passes for his, as it sounds or without what lies over him.)
    let lock_of = |(sound, his): (&[f32], Option<&[f32]>), order: &str| {
        let of = |pcm: &[f32]| crate::speaker_id::print_of(pcm).ok();
        let Some(heard) = of(sound) else { return "too short".to_string() };
        if print.likeness_of(&heard) >= print.bar() {
            return format!("as it sounds {:.2}", print.likeness_of(&heard));
        }
        let beneath = if let Some(his) = his { of(his) } else { crate::loud_room::again(sound).ok().flatten().and_then(|clear| of(&clear)) };
        let Some(beneath) = beneath else { return format!("REFUSED {:.2}", print.likeness_of(&heard)) };
        let judged = print.judge_overlaid([&heard, &beneath]);
        let how = if judged.his { "beneath" } else if judged.score >= crate::speaker_id::HALF_HEARD && crate::brain::stands_alone(order) { "enough" } else { "REFUSED" };
        format!("{how} {:.2} ({:.2})", judged.score, print.likeness_of(&heard))
    };
    let mut hear = |clip: Vec<f32>| {
        let (ms, began) = ((clip.len() / 16) as u32, Instant::now());
        let t = transcribe(&mut engine, clip, ms, &s, crate::config::WHISPER_DOMAIN_PROMPT, None).expect("transcribed");
        (heard_ms, hearings) = (heard_ms + began.elapsed().as_millis() as u64, hearings + 1);
        sure.set(t.avg_logprob);
        t
    };
    let mut looked_at = |moment: &Moment, beside: bool, hear: &mut dyn FnMut(Vec<f32>) -> Transcript| -> Look {
        looks += 1;
        let judged = |t: Transcript, whole: bool| moment.judge(if t.text.is_empty() && moment.trusts(&t.unsure, &wake) { &t.unsure } else { &t.text }, &wake, whole);
        let mut look = Look::Nothing;
        for lead in LEADS {
            let clip = moment.clip(lead);
            let whole = clip.len() == moment.clip(usize::MAX).len();
            let mut found = judged(hear(clip.clone()), whole);
            if whole && !matches!(found, Look::Waits | Look::Order(_)) && !sample.is_empty() && !beside && (moment.sure || crate::loud_room::loud(&clip)) && !without.contains("alone") {
                let began = Instant::now();
                let clear = crate::loud_room::again(&clip).expect("heard once more");
                alone_ms += began.elapsed().as_millis() as u64;
                let again = clear.map(|clear| judged(hear(clear), whole)).unwrap_or(Look::Nothing);
                if matches!(again, Look::Waits | Look::Order(_)) || found == Look::Nothing {
                    found = again;
                }
            }
            if matches!(found, Look::Waits | Look::Order(_)) {
                return found;
            }
            if look == Look::Nothing {
                look = found;
            }
            if whole || look == Look::Nothing && !moment.sure {
                break;
            }
        }
        look
    };
    let call = |order: &str| crate::brain::asked_of(order).map(|asked| asked.call);
    // (`Jai::hear_among_others`)
    let by_itself = |said: &crate::mid_talk::Sentence, hear: &mut dyn FnMut(Vec<f32>) -> Transcript| -> (String, bool) {
        let leads = |order: &str| crate::ear::leads_somewhere(&crate::wake::canon(order), &crate::ear::is_read);
        let first = hear(said.pcm.clone()).text;
        let his = wake.among_others(&first);
        if his.as_deref().is_some_and(leads) || crate::name_ear::hear(&said.pcm) == crate::name_ear::Verdict::No {
            return (first, false);
        }
        let (mut best, mut his) = ((first, false), his);
        for clip in [&said.wide, &said.raw].into_iter().take(if without.contains("raw") { 1 } else { 2 }) {
            let again = hear(clip.clone()).text;
            if let Some(better) = wake.among_others(&again).filter(|order| his.is_none() || leads(order)) {
                (best, his) = ((again, true), Some(better));
            }
            if his.as_deref().is_some_and(leads) {
                break;
            }
        }
        best
    };
    // All he does while this is to be heard: when (samples), what, and how he knew.
    // (And in which frames somebody was speaking for him, and when he looked at a moment with his name in it.)
    let (mut alone_heard, mut alone_took) = (0u32, Duration::ZERO);
    let sentences = std::cell::RefCell::new(Vec::<(usize, usize, String)>::new());
    let mut listen = |pcm: &[f32]| -> (Vec<(usize, String, &'static str)>, Vec<bool>, Vec<usize>) {
        let mut here = crate::microphones::Aside::new(VadParams::from_config(&cfg), Some(SileroVad::load(&speech).expect("the ear for speech loads")), speech.clone());
        let (talk, mut lone) = (std::sync::Mutex::new(Talk::default()), LoneEar::default());
        let (mut epoch, mut next, mut done) = (0u64, 0usize, Vec::new());
        let (mut spoken, mut called_at) = (Vec::new(), Vec::new());
        // Speeches that are over, joined while he speaks on: from which one, all of it, and when it ended.
        let mut held: Option<(u64, Vec<f32>, usize)> = None;
        let count = pcm.len() / FRAME;
        for (i, frame) in pcm.chunks_exact(FRAME).enumerate() {
            let now = (i + 1) * FRAME;
            let (prob, rms) = here.hears(frame, false);
            let prob = prob.unwrap_or(0.0);
            match here.machine.process(frame, prob, rms, FrameContext::default()) {
                Some(VadEvent::SpeechStarted { .. }) => {
                    epoch += 1;
                    lock(&talk).begins(epoch, true, false, false);
                    next = now + 4_800;
                }
                Some(VadEvent::SpeechEnded { pcm, reason, .. }) => {
                    lock(&talk).ends(epoch, &pcm);
                    let _ = reason == EndReason::MaxLength;
                    held = Some(match held.take() {
                        Some((from, first, _)) => {
                            lock(&talk).held(from);
                            (from, crate::app::join_audio(first, pcm), now)
                        }
                        None => (epoch, pcm, now),
                    });
                }
                Some(VadEvent::Discarded { .. }) => lock(&talk).ends(epoch, &[]),
                _ => {}
            }
            spoken.push(here.machine.in_utterance());
            if here.machine.in_utterance() && now >= next {
                next = now + 4_800;
                let Some((so_far, _)) = here.machine.so_far() else { continue };
                let began = Instant::now();
                let said = if without.contains("lone") || sample.is_empty() { None } else { lone.goes_on(&talk, epoch, &so_far, &others) };
                alone_took += began.elapsed();
                let moment = lock(&talk).goes_on(epoch, &so_far);
                let moment = moment.filter(|_| said.is_none()).map(|moment| lone.alone(&talk, moment));
                if let Some(said) = said {
                    alone_heard += 1;
                    called_at.push(now);
                    let (heard, wide) = by_itself(&said, &mut hear);
                    sentences.borrow_mut().push((now, said.pcm.len(), heard.clone()));
                    let own = wake.among_others(&heard);
                    next = next.max(now + began.elapsed().as_millis() as usize * 16);
                    if let Some(own) = own.filter(|_| lock(&talk).carried(&said)) {
                        let (sound, his) = said.sound_of(&own, &heard, wide);
                        sure_of.borrow_mut().push((sure.get(), lock_of((&sound, Some(&his)), &wake.evaluate(&own).command)));
                        done.push((now, wake.evaluate(&own).command, "a sentence by itself"));
                    }
                }
                if let Some(moment) = moment {
                    called_at.push(now);
                    let began = Instant::now();
                    let look = looked_at(&moment, lone.on(), &mut hear);
                    // (One look at a time.)
                    next = next.max(now + began.elapsed().as_millis() as usize * 16);
                    let mine = lock(&talk).looked(&moment, &look);
                    if let (true, Look::Order(called)) = (mine, look) {
                        let (sound, his) = moment.call(&called.order, called.behind);
                        sure_of.borrow_mut().push((sure.get(), lock_of((&sound, his.as_deref()), &called.order)));
                        done.push((now, called.order, "by a look"));
                    }
                }
            }
            // Nobody speaks on: heard as a whole.
            if held.as_ref().is_some_and(|(_, _, at)| now >= at + 3_200 && !here.machine.in_utterance() || i + 1 == count) {
                let (from, mut pcm, _) = held.take().unwrap();
                while let Some(said) = lone.rest(&talk, epoch).filter(|_| !without.contains("lone")) {
                    alone_heard += 1;
                    called_at.push(now);
                    let (heard, wide) = by_itself(&said, &mut hear);
                    sentences.borrow_mut().push((now, said.pcm.len(), heard.clone()));
                    if let Some(own) = wake.among_others(&heard).filter(|_| lock(&talk).carried(&said)) {
                        let (sound, his) = said.sound_of(&own, &heard, wide);
                        sure_of.borrow_mut().push((sure.get(), lock_of((&sound, Some(&his)), &wake.evaluate(&own).command)));
                        done.push((now, wake.evaluate(&own).command, "his last sentence by itself"));
                    }
                }
                let since = lock(&talk).settles(from, epoch);
                if let Some(after) = since {
                    pcm.drain(..pcm.len() - after.saturating_sub(8_000).min(pcm.len()));
                    if pcm.len() < 16_000 {
                        lock(&talk).over(epoch);
                        continue;
                    }
                }
                let mut whole = hear(pcm.clone()).text;
                // (`Jai::or_clearer`)
                if wake.is_his(&whole) && !crate::ear::leads_somewhere(&crate::wake::canon(&whole), &crate::ear::is_read) && !sample.is_empty() && !without.contains("alone") && pcm.len() <= 128_000 && (crate::loud_room::loud(&pcm) || others(&pcm)) {
                    let again = crate::loud_room::again(&pcm).expect("heard once more").map(|clear| hear(clear).text).unwrap_or_default();
                    if crate::ear::leads_somewhere(&crate::wake::canon(&again), &crate::ear::is_read) || crate::loud_room::others_spoke(&whole, &again) {
                        whole = again;
                    }
                }
                let (mut called, mut his_alone) = (None, None);
                if let Some(order) = wake.out_of_talk(&whole) {
                    let behind = wake.called_in(&whole, crate::wake::Heard::Whole).is_none();
                    let share = crate::mid_talk::share_of(&order, &whole).map_or(1.0, |(begins, ends)| if behind { ends } else { begins });
                    if let Some(call) = lock(&talk).call(from, epoch, share) {
                        pcm = call.call(&order, behind).0;
                    }
                    called = Some((order, "out of the whole"));
                } else if wake.is_his(&whole) {
                    called = Some((wake.evaluate(&whole).command, "all of it is his"));
                }
                while called.is_none() {
                    let open = lock(&talk).open(from, epoch);
                    let Some(moment) = open.map(|moment| lone.alone(&talk, moment)) else { break };
                    called_at.push(now);
                    let look = looked_at(&moment, lone.on(), &mut hear);
                    lock(&talk).judged(&moment, matches!(look, Look::Order(_)));
                    if let Look::Order(order) = look {
                        (pcm, his_alone) = moment.call(&order.order, order.behind);
                        called = Some((order.order, "by a look at the end"));
                    }
                }
                lock(&talk).over(epoch);
                sure_of.borrow_mut().extend(called.as_ref().map(|(order, _)| (sure.get(), lock_of((&pcm, his_alone.as_deref()), order))));
                done.extend(called.map(|(order, how)| (now, order, how)));
            }
        }
        (done, spoken, called_at)
    };
    let words = |text: &str| -> Vec<String> { text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() };
    let alike = |a: &str, b: &str| {
        let (a, b) = (words(a), words(b));
        a.iter().filter(|w| b.contains(w)).count() * 10 >= a.len().max(b.len()) * 6
    };
    let mut beds: Vec<PathBuf> = std::fs::read_dir(env_or("JAI_BEDS", "")).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    beds.sort();
    let beds: Vec<(bool, Vec<f32>)> = beds.iter().filter_map(|p| Some((p.file_name()?.to_str()?.starts_with("talk"), crate::voice_clips::unwav(&std::fs::read(p).ok()?)?))).collect();
    let levels: Vec<f32> = env_or("JAI_DB", "5").split(',').map(|db| db.parse().unwrap()).collect();
    let nth: usize = env_or("JAI_NTH", "2").parse().unwrap();
    const LEAD: usize = 160_000;
    const AFTER: usize = 192_000;
    let quiet: Vec<f32> = (0..16_000u32).map(|i| ((i.wrapping_mul(2_654_435_761) >> 16) as f32 / 32_768.0 - 1.0) * 0.0015).collect();
    let mut table: std::collections::BTreeMap<String, [usize; 6]> = Default::default();
    let mut lost: std::collections::BTreeMap<String, [usize; 3]> = Default::default();
    let mut waits: std::collections::BTreeMap<String, Vec<u64>> = Default::default();
    let mut ways: std::collections::BTreeMap<String, usize> = Default::default();
    let mut played = 0;
    for (i, clip) in recordings("JAI_CLIPS").iter().enumerate().filter(|(i, _)| i % nth == 0 && i / nth % of == part) {
        let clip = voiced(clip);
        if clip.len() < 8_000 {
            continue;
        }
        let (alone, ..) = listen(&[&quiet, &clip[..], &quiet, &quiet].concat());
        let Some((_, said, _)) = alone.first() else { continue };
        let wanted = call(said);
        for db in &levels {
            for talks in [true, false] {
                let some: Vec<&Vec<f32>> = beds.iter().filter(|(talk, _)| *talk == talks).map(|(_, pcm)| pcm).collect();
                // (A folder with talk alone, or music alone.)
                if some.is_empty() {
                    continue;
                }
                let bed = some[(i / nth) % some.len()];
                let from = (i * 90_001) % (bed.len() - LEAD - clip.len() - AFTER);
                let around = &bed[from..from + LEAD + clip.len() + AFTER];
                let gain = spoken_level(&clip) / 10f32.powf(db / 20.0) / level(&around[LEAD..LEAD + clip.len()]).max(1e-5);
                let mut room: Vec<f32> = around.iter().map(|x| x * gain).collect();
                room[LEAD..].iter_mut().zip(&clip).for_each(|(x, y)| *x += y);
                let pcm = [&quiet[..], &room].concat();
                played += pcm.len();
                let over = quiet.len() + LEAD + clip.len();
                sentences.borrow_mut().clear();
                sure_of.borrow_mut().clear();
                let (done, spoken, called_at) = listen(&pcm);
                if talks {
                    let plain = |text: &str| words(&crate::wake::canon(text));
                    let his = plain(said);
                    let near: Vec<String> = sentences.borrow().iter().filter(|(at, ..)| *at > over - clip.len()).map(|(at, long, text)| {
                        let heard = plain(text);
                        let there = his.iter().filter(|w| heard.contains(w)).count();
                        format!("[{} ms long, {} ms after, {there} of his {} words in {}, {}]", long / 16, (*at as i64 - over as i64) / 16, his.len(), heard.len(), if wake.among_others(text).is_some() { "called" } else { "not called" })
                    }).collect();
                    println!("CASE {i:>3} {db:>2} dB {} his {} ms: {} {}", if wanted.is_some() { "order   " } else { "question" }, clip.len() / 16, if done.iter().any(|(_, order, _)| if wanted.is_some() { call(order) == wanted } else { alike(order, said) }) { "right" } else { "WRONG" }, near.join(" "));
                }
                let fits = |order: &str| if wanted.is_some() { call(order) == wanted } else { alike(order, said) };
                let key = format!("{} {db:>3} dB {}", if talks { "talk " } else { "music" }, if wanted.is_some() { "orders" } else { "questions" });
                let tool = |call: Option<String>| call.and_then(|call| call.split(' ').next().map(str::to_string)).unwrap_or("nothing he knows".into());
                for ((at, order, how), (sure, passes)) in done.iter().zip(sure_of.borrow().iter()) {
                    println!("DEED {key} {} {i:>3}: {how}, {} ms after, sure {sure:.2}, his voice {passes}, {} for {}", if fits(order) { "right" } else { "WRONG" }, (*at as i64 - over as i64) / 16, tool(call(order)), tool(wanted.clone()));
                }
                let row = table.entry(key.clone()).or_default();
                row[0] += 1;
                match done.iter().find(|(_, order, _)| fits(order)) {
                    Some((at, _, how)) => {
                        row[1] += 1;
                        let wait = at.saturating_sub(over) as u64 / 16;
                        row[2] += usize::from(wait <= 2_500);
                        waits.entry(key).or_default().push(wait);
                        *ways.entry(format!("{} {how}", if talks { "talk " } else { "music" })).or_default() += 1;
                    }
                    None => {
                        row[3] += 1;
                        // (What it hung on: no speech was found there, his name was not, or the words were others.)
                        let during = &spoken[(over - clip.len()) / FRAME..over / FRAME];
                        let heard = during.iter().filter(|on| **on).count() * 10 >= during.len() * 6;
                        lost.entry(key.clone()).or_default()[if !heard { 0 } else { 1 + usize::from(called_at.iter().any(|at| *at > over - clip.len())) }] += 1;
                    }
                }
                row[4] += done.iter().filter(|(_, order, _)| !fits(order)).count();
                row[5] += done.iter().filter(|(_, order, _)| !fits(order) && call(order).is_some()).count();
            }
        }
    }
    for (key, [asked, right, soon, missed, other, deeds]) in &table {
        println!("ROOM {key:<22} {asked} asked, {right} right, {soon} soon, {missed} missed, {other} other, {deeds} deeds, waits {:?}", waits.get(key).unwrap_or(&Vec::new()));
    }
    for (key, [speech, name, words]) in &lost {
        println!("LOST {key:<22} {speech} no speech found, {name} his name not heard, {words} other words");
    }
    println!("WAYS {ways:?}");
    println!("COST {} s of sound, {looks} looks, {hearings} hearings of {} ms, {alone_ms} ms for his voice alone", played / 16_000, heard_ms / u64::from(hearings.max(1)));
    println!("LONE {alone_heard} sentences by themselves, {} ms to follow his voice", alone_took.as_millis());
}

/// Whose voice he takes it for in a loud room: how alike the clips of each folder in `JAI_SETS` are to a print made of clean ones
/// (`JAI_CLIPS`), and how alike other people's talk is (`JAI_BEDS`), as it is and by Sir's voice alone. Numbers only.
///
/// `cargo test --release --lib whose_voice_it_is_in_a_loud_room -- --ignored --nocapture`
#[test]
#[ignore]
fn whose_voice_it_is_in_a_loud_room() {
    crate::speaker_id::set_models_dir(&models_dir());
    crate::loud_room::set_models_dir(&PathBuf::from(env_or("JAI_LONE", "")));
    let sample = std::fs::read(env_or("JAI_SAMPLE", "")).ok().and_then(|b| crate::voice_clips::unwav(&b)).unwrap_or_default();
    let sample = std::sync::Arc::new(sample);
    let print_of = |pcm: &[f32]| crate::speaker_id::print_of(pcm).ok();
    let known: Vec<Vec<f32>> = recordings("JAI_CLIPS").iter().step_by(4).filter_map(|c| print_of(c)).collect();
    let mut print = crate::speaker_id::enrol(&known).expect("a print");
    // (Grown as Sir's own has: with what he said since.)
    for clip in known.iter().chain(&known) {
        let judged = print.judge(clip, 2000, false);
        print.learn(clip, 2000, judged);
    }
    println!("BAR {:.2} of {} clips", print.bar(), known.len());
    let tell = |what: String, mut all: Vec<f32>| {
        all.sort_by(f32::total_cmp);
        let at = |share: usize| all.get(all.len().saturating_sub(1) * share / 100).copied().unwrap_or(0.0);
        let over = |bar: f32| all.iter().filter(|score| **score >= bar).count();
        println!(
            "VOICE {what:<34} {:>3} of {:>3} over the bar, {:>3} over 0.35, {:>3} over 0.30, {:>3} over 0.25, {:>3} over 0.20; likeness 10%: {:.2}, half {:.2}, 90%: {:.2}, most {:.2}",
            over(print.bar()), all.len(), over(0.35), over(0.30), over(0.25), over(0.20), at(10), at(50), at(90), at(100)
        );
    };
    for set in env_or("JAI_SETS", "").split(';').filter(|set| !set.is_empty()) {
        let mut files: Vec<PathBuf> = std::fs::read_dir(set).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
        files.sort();
        for talk in [false, true] {
            // (Not those the print is made of.)
            let some = files.iter().enumerate().filter(|(i, p)| i % 4 != 0 && p.to_string_lossy().contains("talk_") == talk).filter_map(|(_, p)| crate::voice_clips::unwav(&std::fs::read(p).ok()?));
            let all: Vec<f32> = some.filter_map(|pcm| print_of(&pcm)).map(|p| print.likeness_of(&p)).collect();
            if !all.is_empty() {
                tell(format!("{} {}", set.rsplit('/').take(2).collect::<Vec<_>>().join(" of "), if talk { "talk" } else { "music" }), all);
            }
        }
    }
    let beds: Vec<PathBuf> = std::fs::read_dir(env_or("JAI_BEDS", "")).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.to_string_lossy().contains("talk_")).collect();
    let others: Vec<Vec<f32>> = beds.iter().filter_map(|p| crate::voice_clips::unwav(&std::fs::read(p).ok()?)).flat_map(|pcm| pcm.chunks_exact(64_000).step_by(5).take(20).map(<[f32]>::to_vec).collect::<Vec<_>>()).collect();
    tell("others' talk as it is".into(), others.iter().filter_map(|pcm| print_of(pcm)).map(|p| print.likeness_of(&p)).collect());
    if !sample.is_empty() {
        let alone: Vec<Vec<f32>> = others.iter().filter_map(|pcm| crate::loud_room::alone(&sample, pcm).ok()).collect();
        let left: Vec<f32> = others.iter().zip(&alone).map(|(was, now)| 20.0 * (level(now) / level(was).max(1e-6)).max(1e-6).log10()).collect();
        println!("LEFT of others' talk by Sir's voice alone: {:.0} dB on the whole", left.iter().sum::<f32>() / left.len().max(1) as f32);
        tell("others' talk by his voice alone".into(), alone.iter().filter_map(|pcm| print_of(pcm)).map(|p| print.likeness_of(&p)).collect());
    }
}

/// The WAVs in the folder the variable names, in order.
fn recordings(key: &str) -> Vec<Vec<f32>> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(env_or(key, "")).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "wav")).collect();
    files.sort();
    files.iter().filter_map(|p| crate::voice_clips::unwav(&std::fs::read(p).ok()?)).collect()
}

fn level(pcm: &[f32]) -> f32 {
    (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len().max(1) as f32).sqrt()
}

/// How loud the voice in a clip is: its frames within 15 dB of the loudest.
fn spoken_level(pcm: &[f32]) -> f32 {
    let levels: Vec<f32> = pcm.chunks(320).map(level).collect();
    let loud = levels.iter().copied().fold(0.0, f32::max) * 0.178;
    let some: Vec<f32> = levels.into_iter().filter(|l| *l > loud).map(|l| l * l).collect();
    (some.iter().sum::<f32>() / some.len().max(1) as f32).sqrt()
}

/// A clip without the quiet before and after it.
fn voiced(pcm: &[f32]) -> Vec<f32> {
    let levels: Vec<f32> = pcm.chunks(320).map(level).collect();
    let loud = levels.iter().copied().fold(0.0, f32::max) / 12.0;
    let (Some(from), Some(to)) = (levels.iter().position(|l| *l > loud), levels.iter().rposition(|l| *l > loud)) else { return Vec::new() };
    pcm[from * 320..((to + 1) * 320).min(pcm.len())].to_vec()
}

/// The verifier's spoken commands (its matrix F: `SPOKEN` said by its stand-ins) through the
/// recogniser and the wake word alone, decoded as the app decodes them, without the app: what
/// was heard, whether his name was, and whether the order survived. Minutes instead of a
/// whole verifier run, for work on the vocabulary prompt (`JAI_BENCH_PROMPT`: one or several,
/// separated by `|`) and on the wake word; `JAI_BENCH_ADDRESS` has the stand-ins open with
/// something else than "JAI," ("Hey JAI,"). The verifier's run stays the verdict: only it
/// sends what was heard through the dispatcher.
///
/// `cargo test --release --bin jai spoken_commands -- --ignored --nocapture`
#[test]
#[ignore]
fn spoken_commands_keep_his_name() {
    use crate::exhaustive_scenario_verifier as verifier;
    let models = models_dir();
    let mut cfg = JaiConfig::default();
    cfg.kokoro_model_path = models.join("kokoro-v1.0.onnx").to_string_lossy().into_owned();
    cfg.kokoro_voices_archive_path = models.join("voices-v1.0.bin").to_string_lossy().into_owned();
    cfg.espeak_path = Some(espeak_dir());
    cfg.tts_gpu = false;
    let t = Instant::now();
    let address = env_or("JAI_BENCH_ADDRESS", "");
    let audio = verifier::spoken_audio(&cfg, &address).expect("the stand-ins say the commands");
    println!("{} sentences by {} stand-ins synthesised in {} ms (opening: \"{}\")", verifier::SPOKEN.len(), verifier::STAND_INS.len(), t.elapsed().as_millis(), if address.is_empty() { "JAI," } else { &address });

    let mut s = the_apps_settings(&cfg);
    let model = models.join("ggml-small.bin").to_string_lossy().replace('\\', "/");
    let mut engine = WhisperEngine::load(&[model], cfg.whisper_flash_attn.unwrap_or(false), false, &mut s).expect("Whisper loads");
    let wake = crate::wake::WakeWordMatcher::new(&cfg.wake_words, cfg.wake_word_similarity_threshold);
    let same_order = |heard: &str, said: &str| {
        let plain = |t: &str| normalize(&crate::typos::normalize_user_input_typos(&crate::typos::imperative_after_name(t)));
        plain(heard) == plain(said) || routes_alike(heard, said)
    };
    for prompt in env_or("JAI_BENCH_PROMPT", crate::config::WHISPER_DOMAIN_PROMPT).split('|').map(str::trim) {
        println!("\nprompt \"{prompt}\"");
        let (mut named, mut kept, mut total, mut ms) = (0, 0, 0, Vec::new());
        for ((who, ..), clips) in verifier::STAND_INS.iter().zip(&audio) {
            for (case, clip) in verifier::SPOKEN.iter().zip(clips) {
                let voiced_ms = (clip.len() * 1000 / SAMPLE_RATE) as u32;
                let heard = transcribe(&mut engine, clip.clone(), voiced_ms, &s, prompt, None).expect("transcribed");
                let m = wake.evaluate(&heard.text);
                let said = case.say.trim_start_matches("JAI,").trim();
                let same = m.matched && same_order(&m.command, said);
                total += 1;
                named += usize::from(m.matched);
                kept += usize::from(same);
                ms.push(heard.stt_ms);
                if !same {
                    let what = if m.matched { "other words" } else { "NAME NOT HEARD" };
                    println!("  {what}: {who} '{}' → '{}' [lp {:.2}, {} pass]", case.say, heard.text, heard.avg_logprob, heard.passes);
                }
            }
        }
        println!("  name heard {named}/{total}, same order {kept}/{total}, median {} ms, p90 {} ms", median(&ms), pct(&ms, 90));
    }
}

#[test]
#[ignore]
fn bench_command_clips() {
    let model = models_dir().join("ggml-small.bin").to_string_lossy().replace('\\', "/");
    let rounds: usize = env_or("JAI_BENCH_ROUNDS", "2").parse().unwrap_or(2);
    let only: Vec<String> = env_or("JAI_BENCH_ONLY", "").split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
    let t = Instant::now();
    let clips = synth_clips();
    println!("{} clips synthesised in {} ms", clips.len(), t.elapsed().as_millis());

    let variants: Vec<Variant> = variants().into_iter().filter(|v| only.is_empty() || only.iter().any(|o| v.label.to_lowercase().contains(o))).collect();
    let threads = JaiConfig::default().whisper_thread_count();
    // One engine (model + states) per flash setting; each variant has its own settings.
    let mut engines: Vec<(bool, WhisperEngine)> = Vec::new();
    let mut settings: Vec<Settings> = Vec::new();
    let mut tokens = None;
    for v in &variants {
        let mut s = base_settings(threads);
        if !engines.iter().any(|(f, _)| *f == v.flash) {
            let e = WhisperEngine::load(&[model.clone()], v.flash, false, &mut s).expect("Whisper loads");
            engines.push((v.flash, e));
            tokens = Some((s.sot, s.no_speech, s.eot));
        }
        // The token ids come from the model: the first load filled them in.
        (s.sot, s.no_speech, s.eot) = tokens.expect("a model was loaded");
        (v.tweak)(&mut s);
        settings.push(s);
    }

    let prompts: Vec<String> = variants
        .iter()
        .zip(&settings)
        .map(|(v, s)| crate::command_corrector::whisper_prompt(&s.prompt, &crate::command_corrector::Scene { open: v.scene.to_vec() }))
        .collect();
    let mut tallies: Vec<Tally> = variants.iter().map(|_| Tally::default()).collect();
    for round in 0..rounds {
        for clip in &clips {
            for (i, v) in variants.iter().enumerate() {
                let engine = &mut engines.iter_mut().find(|(f, _)| *f == v.flash).expect("engine").1;
                let heard = transcribe(engine, clip.pcm.clone(), clip.voiced_ms, &settings[i], &prompts[i], None).expect("transcribed");
                let tally = &mut tallies[i];
                tally.ms.push(heard.stt_ms);
                if (1500..=3000).contains(&heard.audio_ms) {
                    tally.typical_ms.push(heard.stt_ms);
                }
                if round == 0 {
                    let (errors, n) = word_errors(&heard.text, clip.text);
                    tally.errors += errors;
                    tally.reference += n;
                    tally.exact += usize::from(errors == 0);
                    let alike = routes_alike(&heard.text, clip.text);
                    tally.routed += usize::from(alike);
                    tally.second_pass += usize::from(heard.passes > 1);
                    if !is_german(clip.text) {
                        tally.en_errors += errors;
                        tally.en_reference += n;
                        tally.en_routed += usize::from(alike);
                        tally.en_clips += 1;
                    }
                    if errors > 0 {
                        tally.misheard.push(format!("{} '{}' → '{}' [{} {:.2}, lp {:.2}, {} pass]{}", clip.label, clip.text, heard.text, heard.language, heard.language_prob, heard.avg_logprob, heard.passes, if alike { " (routes alike)" } else { "" }));
                    }
                }
            }
        }
    }
    println!(
        "\n{:<32} {:>7} {:>9} {:>7} {:>6} {:>7} {:>8} {:>7} {:>9} {:>7}",
        "variant", "median", "1.5-3 s", "p90", "WER", "exact", "routes", "EN WER", "EN routes", "2 pass"
    );
    for (v, t) in variants.iter().zip(&tallies) {
        println!(
            "{:<32} {:>4} ms {:>6} ms {:>4} ms {:>5.1}% {:>3}/{:<3} {:>3}/{:<3} {:>6.1}% {:>4}/{:<4} {:>3}/{:<3}",
            v.label,
            median(&t.ms),
            median(&t.typical_ms),
            pct(&t.ms, 90),
            100.0 * t.errors as f32 / t.reference.max(1) as f32,
            t.exact,
            clips.len(),
            t.routed,
            clips.len(),
            100.0 * t.en_errors as f32 / t.en_reference.max(1) as f32,
            t.en_routed,
            t.en_clips,
            t.second_pass,
            clips.len()
        );
    }
    for (v, t) in variants.iter().zip(&tallies) {
        println!("\n-- {} misheard:", v.label);
        for m in &t.misheard {
            println!("   {m}");
        }
    }
}

/// The voice lock on the verifier's two stand-in voices (the real speaker model, on the clips
/// the recogniser's bench uses): a print made of six sentences of one voice passes that voice's
/// other sentences and turns every sentence of the other voice away. Prints the likenesses.
///
/// `cargo test --release --bin jai stand_in_voices -- --ignored --nocapture`
#[test]
#[ignore]
fn stand_in_voices_are_told_apart() {
    use crate::exhaustive_scenario_verifier as verifier;
    let models = models_dir();
    let mut cfg = JaiConfig::default();
    cfg.kokoro_model_path = models.join("kokoro-v1.0.onnx").to_string_lossy().into_owned();
    cfg.kokoro_voices_archive_path = models.join("voices-v1.0.bin").to_string_lossy().into_owned();
    cfg.espeak_path = Some(espeak_dir());
    cfg.tts_gpu = false;
    crate::speaker_id::set_models_dir(&models);
    assert!(crate::speaker_id::available(), "models/speaker holds {}", crate::speaker_id::MODEL);
    let audio = verifier::spoken_audio(&cfg, "").expect("the stand-ins say the commands");
    let t = Instant::now();
    let prints: Vec<Vec<Vec<f32>>> = audio.iter().map(|voice| voice.iter().map(|clip| crate::speaker_id::print_of(clip).expect("a print of the clip")).collect()).collect();
    let clips: usize = prints.iter().map(Vec::len).sum();
    println!("{clips} prints in {} ms ({} ms each, {} numbers)", t.elapsed().as_millis(), t.elapsed().as_millis() as usize / clips.max(1), prints[0][0].len());
    for (who, other) in [(0usize, 1usize), (1, 0)] {
        let print = crate::speaker_id::enrol(&prints[who][..6]).expect("six clips make a print");
        let his: Vec<f32> = prints[who][6..].iter().map(|c| print.is_his(c, 2500).1).collect();
        let strangers: Vec<f32> = prints[other].iter().map(|c| print.is_his(c, 2500).1).collect();
        let (low, high) = (his.iter().copied().fold(f32::INFINITY, f32::min), strangers.iter().copied().fold(f32::NEG_INFINITY, f32::max));
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
        println!(
            "{}: his from {:.2}; his own other sentences {:.2} … (mean {:.2}); the other voice … {:.2} (mean {:.2})",
            verifier::STAND_INS[who].0,
            print.threshold,
            low,
            mean(&his),
            high,
            mean(&strangers)
        );
        let passed = his.iter().filter(|s| **s >= print.threshold).count();
        let turned = strangers.iter().filter(|s| **s < print.threshold).count();
        assert!(passed * 10 >= his.len() * 9, "{} of {} of his own sentences pass", passed, his.len());
        assert_eq!(turned, strangers.len(), "every sentence of the other voice is turned away");
    }
}
