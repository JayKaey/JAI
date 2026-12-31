//! The ear that knows one word: his name. To learn whether a sentence beside a game was meant for
//! him, Whisper's small model had to write it down: 3.2 s of processor time each, 26 of the 44
//! minutes he took in an hour of play on 2026-12-25. This one only hears how a clip sounds. A net
//! of 1.3 MB (Google's speech embedding, Apache-2.0) puts 96 numbers to every 80 ms, and a few
//! small heads taught here say how much they are like his name: made-up voices calling him, and
//! others talking without him. A second of sound takes a thirtieth of a second of one core.
//!
//! It spares work and decides nothing. What surely holds no name is not written down
//! (`Verdict::No`); everything else is heard as ever. How low a call of Sir's may come out it
//! learns from his own calls, on this PC, and it keeps their scores alone.

use ort::session::Session;
use ort::value::Tensor;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};

const NET: &[u8] = include_bytes!("../assets/name_ear.onnx");
/// How many heads; then for each how wide it is, over how many windows it looks, the windows'
/// means, their deviations and its weights (little-endian f32).
const HEADS: &[u8] = include_bytes!("../assets/name_ear.bin");

const RATE: usize = 16_000;
const BANDS: usize = 32;
/// The numbers the net puts to a window of 760 ms.
const W: usize = 96;
/// Heard as his name beyond doubt from here on.
pub const SURE: f32 = 3.0;
/// However well Sir's calls come out: what scores this or more may always hold his name.
const MOST: f32 = -5.0;
/// So many calls tell how low one may come out; the newest `KEPT` count.
const ENOUGH: usize = 30;
const KEPT: usize = 400;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Somebody calls him.
    Yes,
    /// His name is surely not in it.
    No,
    /// Nothing speaks for it; one in twenty of Sir's calls sounds like this.
    Hardly,
    Unsure,
}

static HEARD: AtomicU32 = AtomicU32::new(0);
static SPARED: AtomicU32 = AtomicU32::new(0);

/// Whether his name is in a clip (16 kHz).
pub fn hear(pcm: &[f32]) -> Verdict {
    let Some(limit) = limit() else { return Verdict::Unsure };
    HEARD.fetch_add(1, Ordering::Relaxed);
    // (In a loud room by the ear that hears without its music and noise, too: whichever is surer.)
    let clear = crate::loud_room::loud(pcm).then(|| crate::loud_room::cleared(pcm).ok()).flatten().and_then(|clear| score(&clear));
    let raw = score(pcm);
    let verdict = match raw.map(|s| s.max(clear.unwrap_or(s))) {
        Some(s) if s >= SURE => Verdict::Yes,
        // (A voice that is there from the first moment may have lost the beginning of his name.)
        Some(s) if s < limit && !starts_at_once(pcm) => Verdict::No,
        Some(s) if s < MAYBE => Verdict::Hardly,
        _ => Verdict::Unsure,
    };
    if verdict == Verdict::No {
        SPARED.fetch_add(1, Ordering::Relaxed);
    }
    verdict
}

/// How many clips it has heard since this was last asked, and how many of them nobody had to
/// write down.
pub fn tally() -> (u32, u32) {
    (HEARD.swap(0, Ordering::Relaxed), SPARED.swap(0, Ordering::Relaxed))
}

/// Whether every name Sir calls him by is the one this ear knows.
pub fn knows(names: &[String]) -> bool {
    names.iter().all(|name| crate::wake::sounds_like_jay(name))
}

// ------------------------------------------------------------------------- Sir's own calls ----

/// The scores of Sir's calls, the oldest first (None: not read yet).
static CALLS: Mutex<Option<Vec<f32>>> = Mutex::new(None);
const KIND: &str = "name_ear";

/// Where they are kept: the scores of one set of heads say nothing about another's.
static KEY: LazyLock<String> = LazyLock::new(|| format!("calls-{:08x}", HEADS.iter().fold(0u32, |sum, b| (sum.rotate_left(5) ^ u32::from(*b)).wrapping_mul(0x0100_0193))));

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A clip in which Sir called him by his name: one more that shows how low a call may come out.
pub fn called(pcm: &[f32]) {
    if starts_at_once(pcm) {
        return;
    }
    let Some(s) = score(pcm) else { return };
    let mut calls = lock(&CALLS);
    let calls = known(&mut calls);
    calls.push(s);
    let over = calls.len().saturating_sub(KEPT);
    calls.drain(..over);
    keep(calls);
}

fn keep(calls: &[f32]) {
    if let Err(e) = crate::kit::put(KIND, &KEY, &serde_json::json!(calls)) {
        tracing::warn!("[NAME] The scores of his calls were not kept: {e}");
    }
}

/// The scores as they are kept. There are none yet: the clips he has kept (`voice_clips`) are
/// heard once, on a thread of their own.
fn known(calls: &mut Option<Vec<f32>>) -> &mut Vec<f32> {
    calls.get_or_insert_with(|| {
        let kept = crate::kit::get(KIND, &KEY).and_then(|v| serde_json::from_value(v).ok());
        kept.unwrap_or_else(|| {
            let _ = std::thread::Builder::new().name("jai-name-ear".into()).spawn(hear_kept_calls);
            Vec::new()
        })
    })
}

/// Below this a clip surely holds no call of Sir's. None until enough of them are known.
fn limit() -> Option<f32> {
    lowest(known(&mut lock(&CALLS)))
}

/// The lowest call but one in two hundred, with room below it.
fn lowest(calls: &[f32]) -> Option<f32> {
    let mut sorted = calls.to_vec();
    sorted.sort_by(f32::total_cmp);
    (sorted.len() >= ENOUGH).then(|| (sorted[sorted.len() / 200] - 2.0).min(MOST))
}

fn hear_kept_calls() {
    crate::platform::lower_thread_priority();
    let clips = crate::voice_clips::list(crate::voice_clips::KEPT);
    // (The newest come first; the list goes from the oldest to the newest.)
    let scores: Vec<f32> = clips.iter().rev().filter(|clip| holds_his_name(&clip.heard)).filter_map(crate::voice_clips::audio).filter(|pcm| !starts_at_once(pcm)).filter_map(|pcm| score(&pcm)).collect();
    let mut calls = lock(&CALLS);
    let all: Vec<f32> = scores.into_iter().chain(calls.take().unwrap_or_default()).collect();
    tracing::info!("[NAME] {} of Sir's own calls tell the name ear how low one may come out: {}", all.len(), lowest(&all).map_or("too few yet".into(), |l| format!("{l:.1}")));
    keep(&all);
    *calls = Some(all);
}

/// Whether the words of a clip, as he wrote them, hold his name.
pub fn holds_his_name(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(crate::wake::sounds_like_jay)
}

// --------------------------------------------------------------------------------- the ear ----

/// Whether the voice is there within the first 200 ms: the clip was cut out of running speech.
fn starts_at_once(pcm: &[f32]) -> bool {
    let levels: Vec<f32> = pcm.chunks_exact(RATE / 50).map(|c| c.iter().map(|x| x * x).sum::<f32>()).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    // (12 dB below the voice at its loudest is the room.)
    let Some(loud) = sorted.get(sorted.len() * 9 / 10) else { return true };
    levels.iter().take(10).any(|l| *l >= loud / 16.0)
}

/// How much a clip sounds as though his name stood in it: about 8 for a clear call, −8 for
/// people talking of something else. Takes some 35 ms for a second of sound: never on the GUI
/// thread. None: too short to say, or the net could not be opened.
fn score(pcm: &[f32]) -> Option<f32> {
    let windows = windows(pcm)?;
    // (Too short for one of them to say anything.)
    if TAUGHT.iter().any(|h| h.span > windows.len()) {
        return None;
    }
    let sum: f32 = TAUGHT.iter().map(|h| h.best(&windows)).sum();
    Some(sum / TAUGHT.len() as f32).filter(|s| s.is_finite())
}

struct Head {
    /// How many windows it looks at together.
    span: usize,
    mean: [f32; W],
    deviation: [f32; W],
    /// For each of its cells: what it makes of the windows, where it starts, what it says.
    cells: Vec<(Vec<f32>, f32, f32)>,
    start: f32,
}

impl Head {
    /// What it makes of as many windows as it looks at together.
    fn says(&self, windows: &[[f32; W]]) -> f32 {
        let seen: Vec<f32> = windows.iter().flat_map(|w| (0..W).map(|i| (w[i] - self.mean[i]) / self.deviation[i])).collect();
        self.start + self.cells.iter().map(|(weights, bias, says)| (weights.iter().zip(&seen).map(|(a, b)| a * b).sum::<f32>() + bias).max(0.0) * says).sum::<f32>()
    }

    /// The place that sounds most like it.
    fn best(&self, windows: &[[f32; W]]) -> f32 {
        windows.windows(self.span).map(|w| self.says(w)).fold(-20.0, f32::max)
    }
}

/// A window covers so many bands (10 ms each), the next begins eight later.
const LONG: usize = 76;
const FFT: usize = 512;
/// What scores this or more in running speech may be his name. (In talk without it that is
/// said some 1.3 times a minute; two of 36 calls came out lower, and one in twenty of Sir's.)
const MAYBE: f32 = -2.0;

/// The ear going along with speech that is still being said: every part of it is heard once.
#[derive(Default)]
pub struct Follower {
    /// The last windows, and what each head makes of the ones that end with them.
    windows: Vec<[f32; W]>,
    said: Vec<Vec<f32>>,
    /// Which window the first of them is; up to which one its score has been told.
    first: usize,
    told: usize,
    loudest: Option<f32>,
}

impl Follower {
    /// Where his name may have been said since it was last asked: the sample it ends at, near
    /// enough, and the score. `pcm`: the speech up to now, but for the first `gone` samples of it.
    pub fn go_on(&mut self, pcm: &[f32], gone: usize) -> Vec<(usize, f32)> {
        // (The heads need not agree on the very same window.)
        const NEAR: usize = 2;
        let next = self.first + self.windows.len();
        let there = (gone + pcm.len() + RATE / 2).checked_sub((LONG - 1) * 160 + FFT).map_or(0, |n| n / 1280 + 1);
        if there <= next {
            return Vec::new();
        }
        let mut loudest = self.loudest.unwrap_or(f32::MIN);
        let bands = bands(pcm, RATE / 2 + gone, next * 8..(there - 1) * 8 + LONG, &mut loudest);
        self.loudest = Some(loudest);
        let Some(new) = heard(&bands) else { return Vec::new() };
        for window in new {
            self.windows.push(window);
            let upto = self.windows.len();
            self.said.push(TAUGHT.iter().map(|h| upto.checked_sub(h.span).map_or(-20.0, |from| h.says(&self.windows[from..upto]))).collect());
        }
        let ends = self.told..there.saturating_sub(NEAR).max(self.told);
        self.told = ends.end;
        let found = ends
            .filter_map(|end| {
                let near = &self.said[end.saturating_sub(NEAR).max(self.first) - self.first..=end + NEAR - self.first];
                let sum: f32 = (0..TAUGHT.len()).map(|h| near.iter().map(|s| s[h]).fold(-20.0, f32::max)).sum();
                let score = sum / TAUGHT.len() as f32;
                (score >= MAYBE).then_some(((end * 8 + LONG) * 160 - RATE / 2, score))
            })
            .collect();
        // (No head looks further back than this.)
        let old = self.windows.len().saturating_sub(16);
        self.windows.drain(..old);
        self.said.drain(..old);
        self.first += old;
        found
    }
}

static TAUGHT: LazyLock<Vec<Head>> = LazyLock::new(|| {
    let mut numbers = HEADS.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let mut take = |n: usize| -> Vec<f32> { numbers.by_ref().take(n).collect() };
    let count = take(1)[0] as usize;
    (0..count)
        .map(|_| {
            let shape = take(2);
            let (wide, span) = (shape[0] as usize, shape[1] as usize);
            let (mean, deviation) = (take(W), take(W));
            let weights = take(wide * span * W);
            let (bias, says, start) = (take(wide), take(wide), take(1)[0]);
            let cells = weights.chunks_exact(span * W).zip(bias.iter().zip(&says)).map(|(w, (b, s))| (w.to_vec(), *b, *s)).collect();
            Head { span, mean: std::array::from_fn(|i| mean[i]), deviation: std::array::from_fn(|i| deviation[i]), cells, start }
        })
        .collect()
});

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static LAST_ASKED: AtomicU64 = AtomicU64::new(0);

/// What the net makes of a clip: 96 numbers for the 760 ms from every 80 ms on, half a second of
/// silence before and after it.
fn windows(pcm: &[f32]) -> Option<Vec<[f32; W]>> {
    if pcm.len() < RATE * 2 / 5 {
        return None;
    }
    heard(&bands(pcm, RATE / 2, 0..(pcm.len() + RATE - FFT) / 160 + 1, &mut f32::MIN.clone()))
}

/// The net's numbers for every window that fits into these bands.
fn heard(bands: &[f32]) -> Option<Vec<[f32; W]>> {
    let count = (bands.len() / BANDS).checked_sub(LONG)? / 8 + 1;
    let input: Vec<f32> = (0..count).flat_map(|i| &bands[i * 8 * BANDS..(i * 8 + LONG) * BANDS]).copied().collect();
    let mut slot = lock(&SESSION);
    if slot.is_none() {
        match crate::config::built_in_net(NET) {
            Ok(session) => *slot = Some(session),
            Err(e) => {
                static TOLD: OnceLock<()> = OnceLock::new();
                TOLD.get_or_init(|| tracing::warn!("[NAME] The net could not be opened: {e}"));
                return None;
            }
        }
        crate::config::unload_when_idle(&SESSION, &LAST_ASKED, crate::config::SESSION_IDLE);
    }
    crate::config::touched(&LAST_ASKED);
    let outputs = slot.as_mut()?.run(ort::inputs![Tensor::from_array(([count, LONG, BANDS, 1], input)).ok()?]).inspect_err(|e| tracing::warn!("[NAME] {e}")).ok()?;
    let (_, all) = outputs[0].try_extract_tensor::<f32>().ok()?;
    Some(all.chunks_exact(W).map(|w| std::array::from_fn(|i| w[i])).collect())
}

/// These frames (one every 10 ms) of a clip with `before` samples of silence in front of it, as
/// the net was taught to see them: 32 bands from 60 to 3,800 Hz over 25 ms, in decibels down to
/// 80 below the loudest so far.
fn bands(pcm: &[f32], before: usize, frames: std::ops::Range<usize>, loudest: &mut f32) -> Vec<f32> {
    use std::f32::consts::TAU;
    const FRAME: usize = 400;
    static FILTERS: OnceLock<Vec<Vec<(usize, f32)>>> = OnceLock::new();
    let filters = FILTERS.get_or_init(|| {
        // (Slaney's mel scale: even up to 1 kHz, then by the logarithm.)
        let to = |hz: f64| if hz < 1000.0 { hz * 3.0 / 200.0 } else { 15.0 + (hz / 1000.0).ln() * 27.0 / 6.4f64.ln() };
        let from = |mel: f64| if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * ((mel - 15.0) * 6.4f64.ln() / 27.0).exp() };
        let edge = |i: usize| from(to(60.0) + (to(3800.0) - to(60.0)) * i as f64 / (BANDS + 1) as f64);
        let one = |b: usize| {
            let (left, centre, right) = (edge(b), edge(b + 1), edge(b + 2));
            let weigh = |k: usize| {
                let hz = (k * RATE) as f64 / FFT as f64;
                (((hz - left) / (centre - left)).min((right - hz) / (right - centre)) * 2.0 / (right - left)) as f32
            };
            (0..=FFT / 2).map(|k| (k, weigh(k))).filter(|(_, w)| *w > 0.0).collect()
        };
        (0..BANDS).map(one).collect()
    });
    let at = |i: usize| i.checked_sub(before).and_then(|i| pcm.get(i)).map_or(0.0, |x| x * 32_767.0);
    let hann: Vec<f32> = (0..FRAME).map(|i| 0.5 - 0.5 * (TAU * i as f32 / FRAME as f32).cos()).collect();
    let mut out = Vec::with_capacity(frames.len() * BANDS);
    for frame in frames {
        let (mut re, mut im) = ([0f32; FFT], [0f32; FFT]);
        for (i, h) in hann.iter().enumerate() {
            let place = i + (FFT - FRAME) / 2;
            re[place] = at(frame * 160 + place) * h;
        }
        crate::fft::fft(&mut re, &mut im, false);
        out.extend(filters.iter().map(|f| 10.0 * f.iter().map(|(k, w)| w * (re[*k] * re[*k] + im[*k] * im[*k])).sum::<f32>().max(1e-10).log10()));
    }
    *loudest = out.iter().copied().fold(*loudest, f32::max);
    out.iter().map(|db| db.max(*loudest - 80.0) / 10.0 + 2.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up voice (Kokoro) after 400 ms of a quiet room.
    fn said(wav: &[u8]) -> Vec<f32> {
        let voice = crate::voice_clips::unwav(wav).expect("a clip");
        let hiss = |i: usize| ((i * 7919 % 1009) as f32 / 1009.0 - 0.5) * 0.002;
        (0..RATE * 2 / 5).map(hiss).chain(voice).collect()
    }

    /// Calls by voices the heads were never taught on, near and far; and a sentence with his
    /// name's own vowel in it.
    #[test]
    fn a_call_of_him_is_told_from_talk() {
        let near = |pcm: Vec<f32>, gain: f32| -> Vec<f32> { pcm.iter().map(|x| x * gain).collect() };
        for gain in [1.0, 0.1] {
            for call in [&include_bytes!("../tests/fixtures/called_stop.wav")[..], include_bytes!("../tests/fixtures/called.wav")] {
                let s = score(&near(said(call), gain)).expect("a score");
                assert!(s >= SURE, "a call at {gain} came out at {s:.1}");
            }
            let s = score(&near(said(include_bytes!("../tests/fixtures/they_say_no.wav")), gain)).expect("a score");
            assert!(s < 0.0, "talk at {gain} came out at {s:.1}");
        }
        assert!(score(&vec![0.0; RATE]).is_some_and(|s| s < MOST), "silence is no call");
        assert_eq!(score(&[0.1; 100]), None, "too short to say");
    }

    /// Going along with speech it finds his name where it finds it in the finished clip, in
    /// whatever pieces the speech comes, and also when its beginning is no longer at hand.
    #[test]
    fn his_name_is_found_while_the_speech_goes_on() {
        let talk = said(include_bytes!("../tests/fixtures/they_say_no.wav"));
        let pcm = [&talk[..], &said(include_bytes!("../tests/fixtures/called_stop.wav")), &talk, &talk].concat();
        let name = talk.len();
        let best = |places: &[(usize, f32)]| places.iter().copied().max_by(|a, b| a.1.total_cmp(&b.1)).expect("a place");
        let whole = Follower::default().go_on(&pcm, 0);
        let (at, score) = best(&whole);
        assert!(score >= SURE && at > name && at < name + RATE * 2, "{at} for a call from {name} on, {score:.1}");
        assert!(whole.iter().all(|(other, _)| other.abs_diff(at) < RATE), "and nowhere else: {whole:?}");
        for step in [4_800, 1_111] {
            let mut ear = Follower::default();
            let pieces: Vec<(usize, f32)> = (step..pcm.len())
                .step_by(step)
                .flat_map(|to| {
                    let gone = to.saturating_sub(RATE * 2);
                    ear.go_on(&pcm[gone..to], gone)
                })
                .collect();
            let (so_far, sure) = best(&pieces);
            assert!(so_far.abs_diff(at) <= 1280 && (sure - score).abs() < 0.5, "in steps of {step}: {so_far} {sure:.1}, not {at} {score:.1}");
        }
        assert!(Follower::default().go_on(&[0.0; 1000], 0).is_empty());
    }

    /// The limit lies under Sir's own calls, never above `MOST`, and one odd clip in hundreds
    /// does not drag it down.
    #[test]
    fn how_low_a_call_may_come_out_is_learnt_from_his_calls() {
        assert_eq!(lowest(&[6.0; 29]), None);
        assert_eq!(lowest(&[6.0; 30]), Some(MOST));
        let mut calls = vec![7.0; 150];
        calls[40] = -4.2;
        assert_eq!(lowest(&calls), Some(-6.2));
        calls.extend([7.0; 250]);
        calls[41] = -20.0;
        calls[42] = -19.0;
        assert_eq!(lowest(&calls), Some(-6.2));
    }

    /// A clip cut out of running speech is not judged: his name may have lost its beginning.
    #[test]
    fn a_voice_that_is_there_from_the_first_moment_is_told() {
        let clip = said(include_bytes!("../tests/fixtures/called_stop.wav"));
        assert!(!starts_at_once(&clip));
        // (The made-up clip itself begins with 360 ms of silence.)
        assert!(starts_at_once(&clip[RATE * 4 / 5..]));
        assert!(starts_at_once(&[]));
    }

    #[test]
    fn it_knows_his_name_alone() {
        let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert!(knows(&names(crate::config::DEFAULT_WAKE_WORDS)));
        assert!(!knows(&names(&["jay", "computer"])));
        assert!(holds_his_name("Open the mixer, JAI."));
        assert!(!holds_his_name("They say it stays that way."));
    }

    /// `JAI_NAME=<folder of 16 kHz clips>`: what the ear makes of each of them.
    #[test]
    #[ignore = "reads the folder named in JAI_NAME"]
    fn what_the_name_ear_makes_of_these() {
        let mut files: Vec<_> = std::fs::read_dir(std::env::var("JAI_NAME").expect("JAI_NAME")).expect("a folder").flatten().map(|f| f.path()).collect();
        files.sort();
        for file in files {
            let Some(pcm) = std::fs::read(&file).ok().and_then(|bytes| crate::voice_clips::unwav(&bytes)) else { continue };
            // (What it passes over is asked for a sneeze by its sound alone.)
            let sneeze = crate::sound_sense::scores(&pcm).is_ok_and(|p| crate::sound_sense::sneezed(&p));
            println!("{}\t{:.2}\t{}\t{sneeze}", file.file_name().unwrap_or_default().to_string_lossy(), score(&pcm).unwrap_or(f32::NAN), starts_at_once(&pcm));
        }
    }
}
