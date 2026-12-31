//! What he does to understand Sir in a loud room, over music and other people's talk (Sir, 2026-12-31).
//!
//! Measured with 67 of Sir's orders under music and under talk, 5 dB fainter than he is: of what Whisper makes of the raw
//! sound every fourth word is wrong in music and two of three in talk, and the ear for his name (`name_ear`) is sure of one
//! call in three in music. No one filter helps with all of it, so there are three:
//!
//! - `Clear`, a net of half a megabyte (GTCRN, MIT) that takes music and noise away and leaves every voice. It goes along
//!   with the sound at a twenty-fifth of one core, and with it the ear is sure of two calls in three. Whisper hears no
//!   better for it: words lose their edges.
//! - `alone`, a net that leaves one voice of several by a sample of it (VoxLock, Apache-2.0, fetched): of Sir's words in
//!   other people's talk then one in four is wrong instead of two in three. In music it harms, and it costs a third of
//!   real time on two cores: only what led nowhere goes through it, heard once more beside the raw one.
//! - `without_music` (DPDFNet8, Apache-2.0, fetched) does the same for words under music, at a third of real time on one
//!   core: with the raw sound first and this one second, 19 of 31 orders come out right instead of 16, and where the music
//!   is as loud as he is, 13 of 30 instead of 8.

use ort::session::Session;
use ort::value::Tensor;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use crate::crash_guard::lock;
use tracing::{debug, info, warn};

const CLEAR: &[u8] = include_bytes!("../assets/clear_ear.onnx");
const N: usize = 512;
const HOP: usize = N / 2;
/// So much of the raw sound stays in the cleared one: without it the ear for his name misses the edges of words.
const RAW: f32 = 0.15;
/// A room whose quiet moments lie no further below the loud ones than this is loud (dB).
const LOUD: f32 = -16.0;
/// And one this far apart is quiet.
const QUIET: f32 = -24.0;
/// What the net remembers from frame to frame.
const CACHES: [&[usize]; 3] = [&[2, 1, 16, 16, 33], &[2, 3, 1, 1, 16], &[2, 1, 33, 16]];

/// The clear ear, twice: the thread the microphones are heard on has one of its own, so that it never waits for a long clip.
static CLEARS: [Mutex<Option<Session>>; 2] = [const { Mutex::new(None) }; 2];
static CLEARED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// A net from its file or from the program itself.
fn net(of: Result<&[u8], &std::path::Path>, threads: usize) -> Result<Session, String> {
    let builder = Session::builder(crate::config::ort_env().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut builder = crate::config::lean(builder).with_intra_threads(threads).unwrap_or_else(|e| e.recover());
    match of {
        Ok(bytes) => builder.commit_from_memory(bytes),
        Err(file) => builder.commit_from_file(file),
    }
    .map_err(|e| e.to_string())
}

/// What is in `slot`, loaded first where it is empty (ten quiet minutes empty it again).
fn loaded<T: Send + 'static>(slot: &'static Mutex<Option<T>>, asked: &'static AtomicU64, load: impl FnOnce() -> Result<T, String>) -> Result<MutexGuard<'static, Option<T>>, String> {
    let mut held = lock(slot);
    if held.is_none() {
        *held = Some(load()?);
        crate::config::unload_when_idle(slot, asked, crate::config::SESSION_IDLE);
    }
    crate::config::touched(asked);
    Ok(held)
}

/// The sound of a room without its music and noise, a frame of 16 ms at a time (16 kHz).
pub struct Clear {
    caches: [Vec<f32>; 3],
    window: Vec<f32>,
    /// The raw sound not yet worked on, with the half frame before it; the second half of the last frame's words.
    raw: Vec<f32>,
    rest: Vec<f32>,
    pub out: Vec<f32>,
    /// Which of the two nets it asks.
    of: usize,
}

impl Default for Clear {
    fn default() -> Self {
        let window = (0..N).map(|i| (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).sqrt()).collect();
        Self { caches: CACHES.map(|shape| vec![0.0; shape.iter().product()]), window, raw: vec![0.0; HOP], rest: vec![0.0; HOP], out: Vec::new(), of: 0 }
    }
}

impl Clear {
    /// For the microphones' own thread.
    pub fn of_the_ears() -> Self {
        Self { of: 1, ..Self::default() }
    }

    /// More of the sound: `out` grows by as much, but for the last 16 to 32 ms.
    pub fn hear(&mut self, pcm: &[f32]) -> Result<(), String> {
        self.raw.extend_from_slice(pcm);
        if self.raw.len() < N {
            return Ok(());
        }
        let mut held = loaded(&CLEARS[self.of], &CLEARED[self.of], || net(Ok(CLEAR), 1))?;
        let ear = held.as_mut().ok_or("the clear ear is not loaded")?;
        let mut at = 0;
        while at + N <= self.raw.len() {
            let mut re: Vec<f32> = self.raw[at..at + N].iter().zip(&self.window).map(|(x, w)| x * w).collect();
            let mut im = vec![0.0f32; N];
            crate::fft::fft(&mut re, &mut im, false);
            let flat: Vec<f32> = (0..=HOP).flat_map(|k| [re[k], im[k]]).collect();
            let frame = |shape: &[usize], data: Vec<f32>| Tensor::from_array((shape.to_vec(), data)).map_err(|e| e.to_string());
            let [a, b, c] = std::mem::take(&mut self.caches);
            let made = ear
                .run(ort::inputs![frame(&[1, HOP + 1, 1, 2], flat)?, frame(CACHES[0], a)?, frame(CACHES[1], b)?, frame(CACHES[2], c)?])
                .map_err(|e| e.to_string())?;
            let take = |n: usize| made[n].try_extract_tensor::<f32>().map(|(_, data)| data.to_vec()).map_err(|e| e.to_string());
            let bins = take(0)?;
            self.caches = [take(1)?, take(2)?, take(3)?];
            for k in 0..=HOP {
                (re[k], im[k]) = (bins[2 * k], bins[2 * k + 1]);
                if k > 0 && k < HOP {
                    (re[N - k], im[N - k]) = (re[k], -im[k]);
                }
            }
            crate::fft::fft(&mut re, &mut im, true);
            for i in 0..HOP {
                let clear = self.rest[i] + re[i] / N as f32 * self.window[i];
                self.out.push((1.0 - RAW) * clear + RAW * self.raw[at + i]);
                self.rest[i] = re[HOP + i] / N as f32 * self.window[HOP + i];
            }
            at += HOP;
        }
        self.raw.drain(..at);
        Ok(())
    }
}

/// Whether other people's words stand around Sir's in `all`: what is heard by his voice alone (`his`) stands there as well, in its
/// order, with more before or after it. (What is missing between his words was lost, not another's.)
pub fn others_spoke(all: &str, his: &str) -> bool {
    let (all, his) = (crate::ear::words(all), crate::ear::words(his));
    let mut next = 0;
    let mut at = Vec::new();
    for word in &his {
        if let Some(n) = all[next..].iter().position(|w| w == word) {
            at.push(next + n);
            next += n + 1;
        }
    }
    let around = at.first().map_or(0, |first| first + all.len() - next);
    his.len() >= 2 && at.len() * 4 >= his.len() * 3 && around >= 4
}

/// A clip without its music and noise, as long as it was.
pub fn cleared(pcm: &[f32]) -> Result<Vec<f32>, String> {
    let mut clear = Clear::default();
    clear.hear(&[pcm, &[0.0; N]].concat())?;
    // (The first half frame is the quiet before it.)
    Ok(clear.out[HOP..HOP + pcm.len()].to_vec())
}

/// (The bench tries him without one thing or another.)
pub fn without(what: &str) -> bool {
    cfg!(test) && std::env::var("JAI_WITHOUT").is_ok_and(|all| all.contains(what))
}

/// Whether music or noise stands close behind what is said: between words a quiet room falls by 20 dB and more, a loud one does
/// not. (Others who talk pause as he does: of them this tells nothing.)
pub fn loud(pcm: &[f32]) -> bool {
    din(pcm).is_some_and(|din| din > LOUD)
}

/// How far what is quiet in a clip lies below what is loud in it (dB, at most 0). None: too short to tell.
pub fn din(pcm: &[f32]) -> Option<f32> {
    let mut levels: Vec<f32> = pcm.chunks_exact(FRAME).map(|frame| frame.iter().map(|x| x * x).sum::<f32>()).collect();
    if levels.len() < 24 {
        return None;
    }
    levels.sort_by(f32::total_cmp);
    let at = |share: usize| levels[(levels.len() - 1) * share / 100].max(1e-9);
    Some(10.0 * (at(15) / at(90)).log10())
}

// ------------------------------------------------------------------------------------------------ one voice of several ----

const FRAME: usize = 512;
const STEP: usize = 128;
const PAD: usize = 256;
/// Frames a run: 0.8 s of sound.
const AT_ONCE: usize = 100;
/// The sample he knows a voice by.
const SAMPLE: usize = 3 * 16_000;

/// The nets of `alone`: one listens to the sample, the other takes that voice out of a clip.
struct Nets {
    sample: Session,
    clip: Session,
    voice: Vec<(Vec<i64>, Vec<f32>)>,
    /// Whose sample it has heard.
    of: u64,
}

static HOME: OnceLock<PathBuf> = OnceLock::new();
static NETS: Mutex<Option<Nets>> = Mutex::new(None);
static TAKEN: AtomicU64 = AtomicU64::new(0);

/// Where its nets are (once, at the start: the models folder).
pub fn set_models_dir(dir: &std::path::Path) {
    let _ = HOME.set(dir.join("lone_voice"));
}

/// VoxLock's second version by arbazsiddiqui (Apache-2.0), from Hugging Face, and DPDFNet8 by CEVA (Apache-2.0) as sherpa-onnx has it.
const FILES: [(&str, &str, u64, &str); 3] = [
    (
        "https://github.com/k2-fsa/sherpa-onnx/releases/download/speech-enhancement-models/dpdfnet8.onnx",
        "dpdfnet8.onnx",
        14_623_619,
        "2751c1f5a4e849d23a07c675b4c838158b249b42152f10cc318522dd339134f0",
    ),
    (
        "https://huggingface.co/arbazsiddiqui/voxlock/resolve/6a064f44eea3181d1e14bdf677667934f6c5714a/onnx/v2/enroll.onnx",
        "enroll.onnx",
        21_023_799,
        "81f305c9b7a32f13d1401f53bb4c6301826a607c9e807e60912f36ef1b9fae29",
    ),
    (
        "https://huggingface.co/arbazsiddiqui/voxlock/resolve/6a064f44eea3181d1e14bdf677667934f6c5714a/onnx/v2/chunk_int8.onnx",
        "chunk_int8.onnx",
        56_560_589,
        "c50ffdc8d723fd4f91cb08889f3d0143491f95967b705f35c444a0b4afe88172",
    ),
];

/// Whether they are there. (92 MB, fetched in the background when they are first asked for.)
pub fn available() -> bool {
    static ASKED: AtomicBool = AtomicBool::new(false);
    let Some(dir) = HOME.get() else { return false };
    let here = FILES.iter().all(|(_, file, size, _)| std::fs::metadata(dir.join(file)).is_ok_and(|m| m.len() == *size));
    if !here && !crate::platform::hands_off() && !ASKED.swap(true, Ordering::Relaxed) {
        if let Ok(runtime) = tokio::runtime::Handle::try_current() {
            runtime.spawn(async move {
                let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(8)).build().unwrap_or_default();
                for (from, file, size, hash) in &FILES {
                    if let Err(e) = crate::installer::fetch(&http, (from, *size, hash), &dir.join(file), "the ears for a loud room", &|line| debug!("[EAR] {line}")).await {
                        warn!("[EAR] {e}");
                        // (No network yet, say: once more in ten minutes.)
                        tokio::time::sleep(Duration::from_secs(600)).await;
                        return ASKED.store(false, Ordering::Relaxed);
                    }
                }
                info!("[EAR] I can tell Sir's voice out of music and of others' now");
            });
        }
    }
    here
}

/// A clip to be heard once more, without what lies over Sir's words: its music where there is much of that, else everybody who is
/// not he. None: he is not in it, or no sample of his voice is there to know it by.
pub fn again(pcm: &[f32]) -> Result<Option<Vec<f32>>, String> {
    Ok(without_others(pcm)?.map(|(clear, _)| clear))
}

/// `again`, and whether it was other people who were taken away.
pub fn without_others(pcm: &[f32]) -> Result<Option<(Vec<f32>, bool)>, String> {
    let power = |x: &[f32]| x.iter().map(|x| x * x).sum::<f32>();
    // (The clear ear takes music and leaves every voice: where more than half of the sound goes, that was music. Measured: 5 dB
    // fainter than Sir music lost 3.6 dB and more of itself, talk 2.7 dB at the most.)
    if power(&cleared(pcm)?) < 0.5 * power(pcm) {
        return without_music(pcm).map(|clear| Some((clear, false)));
    }
    let Some(sample) = sample() else { return Ok(None) };
    let alone = alone(&sample, pcm)?;
    Ok(is_in(&alone, pcm).then_some((alone, true)))
}

/// A clip without its music, the words in it with their edges.
fn without_music(pcm: &[f32]) -> Result<Vec<f32>, String> {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};
    /// Its frames (20 ms) and how far one lies from the next; what comes out is two frames late.
    const WIDE: usize = 320;
    const HALF: usize = WIDE / 2;
    static NET: Mutex<Option<Session>> = Mutex::new(None);
    static ASKED: AtomicU64 = AtomicU64::new(0);
    let dir = HOME.get().ok_or("no place for its nets")?;
    let mut held = loaded(&NET, &ASKED, || net(Err(&dir.join("dpdfnet8.onnx")), 2))?;
    let ear = held.as_mut().ok_or("its net is not loaded")?;
    // What it remembers from frame to frame begins with what its file says of the sounds it was taught on.
    let told = |key: &str| -> Vec<f32> { ear.metadata().ok().and_then(|m| m.custom(key)).unwrap_or_default().split(',').filter_map(|x| x.trim().parse().ok()).collect() };
    let (bands, bins, from) = (told("erb_norm_init"), told("spec_norm_init"), told("erb_norm_state_size").first().map_or(0, |n| *n as usize));
    let size = ear.inputs()[1].dtype().tensor_shape().map_or(0, |shape| shape[0]) as usize;
    if bands.is_empty() || bins.is_empty() || size < bands.len().max(from + bins.len()) {
        return Err("its net is another one".into());
    }
    let mut state = vec![0.0f32; size];
    state[..bands.len()].copy_from_slice(&bands);
    state[from..from + bins.len()].copy_from_slice(&bins);
    let window: Vec<f32> = (0..WIDE).map(|i| (FRAC_PI_2 * (PI * (i as f32 + 0.5) / WIDE as f32).sin().powi(2)).sin()).collect();
    // (`fft` takes powers of two only. Written out, a second of sound takes 30 ms.)
    let turn: Vec<(f32, f32)> = (0..WIDE).map(|i| (TAU * i as f32 / WIDE as f32).sin_cos()).collect();
    let x = [&[0.0; HALF][..], pcm, &[0.0; 6 * HALF][..]].concat();
    let mut out = vec![0.0f32; x.len()];
    for from in (0..=x.len() - WIDE).step_by(HALF) {
        let part: Vec<f32> = x[from..from + WIDE].iter().zip(&window).map(|(x, w)| x * w).collect();
        let flat = (0..=HALF).flat_map(|k| part.iter().enumerate().fold([0.0; 2], |[re, im], (i, x)| [re + x * turn[k * i % WIDE].1, im - x * turn[k * i % WIDE].0])).collect::<Vec<f32>>();
        let made = ear.run(ort::inputs![tensor(&[1, 1, HALF as i64 + 1, 2], &flat)?, tensor(&[size as i64], &state)?]).map_err(|e| e.to_string())?;
        let take = |n: usize| made[n].try_extract_tensor::<f32>().map(|(_, data)| data.to_vec()).map_err(|e| e.to_string());
        let bins = take(0)?;
        state = take(1)?;
        for i in 0..WIDE {
            let ends = bins[0] + if i % 2 == 0 { bins[2 * HALF] } else { -bins[2 * HALF] };
            let sum: f32 = (1..HALF).map(|k| bins[2 * k] * turn[k * i % WIDE].1 - bins[2 * k + 1] * turn[k * i % WIDE].0).sum();
            out[from + i] += (ends + 2.0 * sum) / WIDE as f32 * window[i];
        }
    }
    Ok(pcm.iter().zip(&out[HALF + 2 * WIDE..]).map(|(x, clear)| RAW * x + (1.0 - RAW) * clear).collect())
}

/// Sir's voice, to be known by: the longest of his kept orders (`voice_clips`) that was clear, surely his and said in a quiet
/// room. None: he keeps no clips, or none is good enough yet. (Reads files: never on the runtime's threads.)
pub fn sample() -> Option<Arc<Vec<f32>>> {
    #[cfg(test)]
    if let Some(pcm) = std::env::var("JAI_SAMPLE").ok().and_then(|f| std::fs::read(f).ok()).and_then(|b| crate::voice_clips::unwav(&b)) {
        return Some(Arc::new(pcm));
    }
    /// When it was last looked for, and what was found.
    static FOUND: Mutex<Option<(Instant, Option<Arc<Vec<f32>>>)>> = Mutex::new(None);
    let mut found = lock(&FOUND);
    if let Some((_, sample)) = found.as_ref().filter(|(at, sample)| at.elapsed() < Duration::from_secs(if sample.is_some() { 24 * 3600 } else { 60 })) {
        return sample.clone();
    }
    let mut clips: Vec<_> = crate::voice_clips::list(crate::voice_clips::KEPT).into_iter().filter(|c| c.led && c.ms >= 2_500 && c.logprob > -0.35 && c.likeness >= 0.6).collect();
    clips.sort_by_key(|c| std::cmp::Reverse(c.ms));
    let sample = clips.iter().filter_map(crate::voice_clips::audio).find(|pcm| din(pcm).is_some_and(|din| din < QUIET)).map(Arc::new);
    *found = Some((Instant::now(), sample.clone()));
    sample
}

/// The loudest three seconds of a sample (a shorter one is said again).
fn loudest(sample: &[f32]) -> Vec<f32> {
    let mut sample = sample.to_vec();
    while sample.len() < SAMPLE {
        sample.extend_from_within(..);
    }
    let powers: Vec<f32> = sample.chunks(160).map(|c| c.iter().map(|x| x * x).sum()).collect();
    let span = SAMPLE / 160;
    let power = |from: &usize| powers[*from..from + span].iter().sum::<f32>();
    let from = (0..=powers.len() - span).max_by(|a, b| power(a).total_cmp(&power(b))).unwrap_or(0) * 160;
    sample[from.min(sample.len() - SAMPLE)..][..SAMPLE].to_vec()
}

fn tensor(shape: &[i64], data: &[f32]) -> Result<Tensor<f32>, String> {
    Tensor::from_array((shape.to_vec(), data.to_vec())).map_err(|e| e.to_string())
}

/// Sir's voice alone, as the sound comes in (16 kHz). Some seconds of sound take one: never on the runtime's threads.
pub struct Lone {
    sample: Arc<Vec<f32>>,
    /// All that has come in, from half a frame before it began (there it is mirrored); how many frames of it are heard, and
    /// what of them was his, with its weight.
    x: Vec<f32>,
    at: usize,
    /// So much in front of it is no part of the sound.
    lead: usize,
    out: Vec<f32>,
    weight: Vec<f32>,
    memory: [Vec<f32>; 2],
    window: Vec<f32>,
    /// It is to hear Sir's sample before anything else.
    cold: bool,
}

const MEMORY: [i64; 3] = [6, 32, 256];
/// So much of the sound itself it hears after that, to begin with (and then once more).
const WARMS_UP: usize = 2 * 16_000;

/// The net goes on through `x` from its frame `at` on; `made` gets what it makes of every piece, with that piece's first frame.
/// Where it has come to.
fn go_on(nets: &mut Nets, memory: &mut [Vec<f32>; 2], x: &[f32], mut at: usize, mut made: impl FnMut(usize, &[f32])) -> Result<usize, String> {
    while x.len() >= at * STEP + FRAME {
        let many = AT_ONCE.min((x.len() - at * STEP - FRAME) / STEP + 1);
        let part = &x[at * STEP..(at + many - 1) * STEP + FRAME];
        let [n, k, v] = [0, 1, 2].map(|i| tensor(&nets.voice[i].0, &nets.voice[i].1));
        let got = nets
            .clip
            .run(ort::inputs!["wav" => tensor(&[1, part.len() as i64], part)?, "enroll_n" => n?, "k" => k?, "v" => v?, "h" => tensor(&MEMORY, &memory[0])?, "c" => tensor(&MEMORY, &memory[1])?])
            .map_err(|e| e.to_string())?;
        let take = |n: usize| got[n].try_extract_tensor::<f32>().map(|(_, data)| data.to_vec()).map_err(|e| e.to_string());
        made(at, &take(0)?);
        *memory = [take(1)?, take(2)?];
        at += many;
    }
    Ok(at)
}

impl Lone {
    pub fn new(sample: Arc<Vec<f32>>) -> Self {
        let window = (0..FRAME).map(|n| (0.5 - 0.5 * (std::f32::consts::TAU * n as f32 / FRAME as f32).cos()).powi(2)).collect();
        let size = MEMORY.iter().product::<i64>() as usize;
        Self { sample, x: Vec::new(), at: 0, lead: PAD, out: Vec::new(), weight: Vec::new(), memory: [vec![0.0; size], vec![0.0; size]], window, cold: false }
    }

    /// One that has heard this much of him.
    #[cfg(test)]
    pub fn that_heard(voice: &[f32]) -> Self {
        Self { lead: 0, at: voice.len() / STEP, out: voice.iter().map(|x| -2.0 * x).collect(), weight: vec![1.0; voice.len()], ..Self::new(Arc::default()) }
    }

    /// For talk that goes on, where others speak long before he does. Cold, it followed one of them in three of eight such talks,
    /// and stayed with them while Sir spoke; with Sir's voice in its ear first, in none. (A clip that is his needs none of it.)
    pub fn of_talk(sample: Arc<Vec<f32>>) -> Self {
        Self { cold: true, ..Self::new(sample) }
    }

    pub fn hear(&mut self, pcm: &[f32]) -> Result<(), String> {
        if self.sample.is_empty() {
            return Err("nothing to know his voice by".into());
        }
        let began = self.x.len() > PAD;
        self.x.extend(pcm);
        if !began {
            if self.x.len() <= PAD {
                return Ok(());
            }
            self.x = self.x[1..=PAD].iter().rev().chain(&self.x).copied().collect();
        }
        let dir = HOME.get().ok_or("no place for its nets")?;
        let open = |name: &str| net(Err(&dir.join(name)), 3);
        let mut held = loaded(&NETS, &TAKEN, || Ok(Nets { sample: open("enroll.onnx")?, clip: open("chunk_int8.onnx")?, voice: Vec::new(), of: 0 }))?;
        let nets = held.as_mut().ok_or("its nets are not loaded")?;
        let of = {
            use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
            BuildHasherDefault::<DefaultHasher>::default().hash_one((self.sample.len(), self.sample.iter().step_by(97).map(|x| x.to_bits()).collect::<Vec<_>>()))
        };
        if nets.of != of || nets.voice.is_empty() {
            let input = tensor(&[1, SAMPLE as i64], &loudest(&self.sample))?;
            let made = nets.sample.run(ort::inputs!["enroll" => input]).map_err(|e| e.to_string())?;
            nets.voice = ["enroll_n", "k", "v"].iter().map(|name| made[*name].try_extract_tensor::<f32>().map(|(shape, data)| (shape.to_vec(), data.to_vec())).map_err(|e| e.to_string())).collect::<Result<_, _>>()?;
            nets.of = of;
        }
        self.out.resize(self.x.len(), 0.0);
        self.weight.resize(self.x.len(), 0.0);
        if std::mem::take(&mut self.cold) {
            let level = |x: &[f32]| (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt();
            let his = loudest(&self.sample);
            // (As loud as the room, or it takes a quiet Sir for the background.)
            let as_loud = level(&self.x) / level(&his).max(1e-6);
            let first: Vec<f32> = his.iter().map(|x| x * as_loud).chain(self.x[..WARMS_UP.min(self.x.len())].iter().copied()).collect();
            go_on(nets, &mut self.memory, &first, 0, |_, _| {})?;
        }
        let (out, weight, window) = (&mut self.out, &mut self.weight, &self.window);
        self.at = go_on(nets, &mut self.memory, &self.x, self.at, |at, made| {
            for (j, frame) in made.chunks_exact(FRAME).enumerate() {
                let from = (at + j) * STEP;
                out[from..from + FRAME].iter_mut().zip(frame).for_each(|(o, s)| *o += s);
                weight[from..from + FRAME].iter_mut().zip(window).for_each(|(o, w)| *o += w);
            }
        })?;
        Ok(())
    }

    /// What of it is his so far. (All but the last 24 ms, which the next sound decides about.)
    pub fn voice(&self) -> Vec<f32> {
        // (It comes out upside down and twice as loud.)
        (self.lead..self.at * STEP).map(|n| -0.5 * self.out[n] / self.weight[n].max(1e-9)).collect()
    }
}

impl Lone {
    /// The first of it (samples) are wanted no more. How many went.
    pub fn forget(&mut self, old: usize) -> usize {
        let old = old.min((self.at * STEP).saturating_sub(self.lead));
        if old == 0 {
            return 0;
        }
        let frames = (self.lead + old) / STEP;
        for all in [&mut self.x, &mut self.out, &mut self.weight] {
            all.drain(..frames * STEP);
        }
        (self.at, self.lead) = (self.at - frames, self.lead + old - frames * STEP);
        old
    }
}

/// Whether he is in the clip `all` at all, by what is heard of him `alone`. (Of others about an eighth is left.)
pub fn is_in(alone: &[f32], all: &[f32]) -> bool {
    let level = |x: &[f32]| x.iter().map(|x| x * x).sum::<f32>();
    level(alone) > level(all) * 0.032
}

/// The voice of `sample` alone, out of a whole clip.
pub fn alone(sample: &Arc<Vec<f32>>, pcm: &[f32]) -> Result<Vec<f32>, String> {
    if pcm.len() <= FRAME {
        return Err("nothing to go by".into());
    }
    let mut lone = Lone::new(Arc::clone(sample));
    // (Second by second: the ear that goes along with the talk waits for the same nets.)
    for part in pcm.chunks(16_000) {
        lone.hear(part)?;
        std::thread::sleep(Duration::from_millis(1));
    }
    lone.hear(&pcm[pcm.len() - FRAME - 1..pcm.len() - 1].iter().rev().copied().collect::<Vec<_>>())?;
    let mut voice = lone.voice();
    voice.truncate(pcm.len());
    Ok(voice)
}

/// So long (ms) he is silent where a sentence of his ends, and where he has said no more yet than a name.
pub const ENDS: usize = 700;
const CALLS: usize = 1500;

/// The first sentence Sir says from there on (samples): where it begins and ends, and whether it is over. `voice` is what is
/// heard of him alone, `all` what is heard of everybody.
pub fn sentence_from(voice: &[f32], all: &[f32], from: usize) -> Option<(usize, usize, bool)> {
    const BLOCK: usize = 320;
    const MS: usize = 20;
    let level = |x: &[f32]| (x.iter().map(|x| x * x).sum::<f32>() / BLOCK as f32).sqrt();
    let blocks: Vec<(f32, f32)> = voice.chunks_exact(BLOCK).zip(all.chunks_exact(BLOCK)).map(|(v, a)| (level(v), level(a))).collect();
    let mut sorted: Vec<f32> = blocks.iter().map(|(v, _)| *v).collect();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let least = (sorted.get(4)? * 0.1).max(0.0015);
    // (What is left of the others in it is a twentieth as loud as they are, and he may be fainter than they.)
    let his: Vec<bool> = blocks.iter().map(|(v, a)| *v > least && *v > a * 0.15).collect();
    let speaks: Vec<usize> = (from.div_ceil(BLOCK)..his.len()).filter(|i| his[*i] && his[i.saturating_sub(3)..(i + 4).min(his.len())].iter().filter(|h| **h).count() >= 3).collect();
    let mut at = 0;
    while at < speaks.len() {
        let first = speaks[at];
        let gap = |last: usize| (if (last - first) * MS < ENDS { CALLS } else { ENDS }) / MS;
        let last = (at..speaks.len()).find(|n| speaks.get(n + 1).is_none_or(|next| next - speaks[*n] > gap(speaks[*n])))?;
        let over = last + 1 < speaks.len() || his.len() > speaks[last] + gap(speaks[last]);
        // (A cough, a word of somebody else's that sounds like him.)
        if last + 1 - at >= 240 / MS {
            // (With room at both ends: the first sound of a name is a faint one, and nobody else is heard there.)
            let end = (speaks[last] + 1) * BLOCK;
            return Some(((first * BLOCK).saturating_sub(500 * 16).max(from), (end + 400 * 16).min(voice.len()), over));
        }
        at = last + 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone under noise comes out as long as it went in, whole or in pieces, and the noise is fainter.
    #[test]
    fn the_clear_ear_goes_along_with_the_sound() {
        let mut seed = 7u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 9) as f32 / (1u32 << 23) as f32 * 2.0 - 1.0) * 0.1
        };
        let pcm: Vec<f32> = (0..32_000).map(|_| noise()).collect();
        let whole = cleared(&pcm).unwrap();
        assert_eq!(whole.len(), pcm.len());
        let level = |x: &[f32]| (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt();
        assert!(level(&whole[16_000..]) < 0.5 * level(&pcm[16_000..]), "{} of {}", level(&whole[16_000..]), level(&pcm[16_000..]));
        let mut clear = Clear::default();
        for part in pcm.chunks(777) {
            clear.hear(part).unwrap();
        }
        let apart = clear.out[HOP..].iter().zip(&whole).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(clear.out.len() + N > pcm.len() && apart < 1e-4, "{apart}");
    }

    #[test]
    fn what_he_has_heard_he_may_forget() {
        let mut lone = Lone::new(Arc::new(vec![0.1; 16]));
        (lone.x, lone.out, lone.weight, lone.at) = (vec![0.0; 4_000], (0..4_000).map(|n| n as f32).collect(), vec![1.0; 4_000], 20);
        let before = lone.voice();
        assert_eq!(lone.forget(1_000), 1_000);
        assert_eq!(lone.voice(), before[1_000..]);
        assert_eq!(lone.forget(9_999), before.len() - 1_000);
        assert!(lone.voice().is_empty() && lone.lead < STEP);
        assert_eq!(Lone::new(Arc::new(vec![0.1; 16])).forget(5), 0, "nothing was heard yet");
    }

    #[test]
    fn his_words_are_told_from_others() {
        let all = "and then she said what is the tallest building in the world well I never saw that";
        assert!(others_spoke(all, "What is the tallest building in the world?"));
        assert!(!others_spoke("what is the tallest building in the world", "what is the building"), "nothing is lost for nothing");
        assert!(!others_spoke(all, "play some music please"));
        assert!(!others_spoke(all, "what"));
    }

    #[test]
    fn his_sentences_lie_between_his_pauses() {
        let sound = |parts: &[(usize, f32)]| parts.iter().flat_map(|(ms, level)| (0..ms * 16).map(move |i| if i % 2 == 0 { *level } else { -*level })).collect::<Vec<f32>>();
        let next = |voice: &[f32], all: &[f32], from: usize| sentence_from(voice, all, from * 16).map(|(a, b, over)| (a / 16, b / 16, over));
        // Others talk all the time; he says two sentences, the second one with a name and a breath before it.
        let voice = sound(&[(900, 0.01), (1000, 0.1), (300, 0.01), (900, 0.08), (900, 0.01), (400, 0.1), (1200, 0.01), (800, 0.1), (900, 0.01)]);
        let all = sound(&[(7300, 0.12)]);
        let (from, to, over) = next(&voice, &all, 0).unwrap();
        assert!((390..=410).contains(&from) && (3490..=3520).contains(&to) && over, "{from} {to}");
        assert!(!next(&voice[..3700 * 16], &all, 0).unwrap().2, "he may go on");
        assert!(next(&voice[..3850 * 16], &all, 0).unwrap().2);
        let (from, to, over) = next(&voice, &all, to).unwrap();
        assert!((3490..=3520).contains(&from) && (6790..=6820).contains(&to) && over, "{from} {to}");
        assert_eq!(next(&voice, &all, to), None);
        assert_eq!(next(&sound(&[(500, 0.01), (100, 0.1), (900, 0.01)]), &all, 0), None, "that was a cough");
        assert_eq!(next(&sound(&[(3000, 0.012)]), &all, 0), None, "that is what is left of the others");
    }

    #[test]
    fn a_short_sample_is_said_again() {
        let sample: Vec<f32> = (0..20_000).map(|i| if i < 4_000 { 0.0 } else { 0.5 }).collect();
        assert_eq!(loudest(&sample).len(), SAMPLE);
        let long: Vec<f32> = (0..160_000).map(|i| if (64_000..112_000).contains(&i) { 0.5 } else { 0.01 }).collect();
        assert!(loudest(&long).iter().all(|x| *x == 0.5));
    }
}
