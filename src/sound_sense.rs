//! What a sound is (Sir, 2026-11-21: "JAI should be really good in detecting what kind of noises
//! there are … if I clap or if someone knocks or if I snap my fingers"). The acoustic radar
//! notices that something sounded within milliseconds; CED-mini names it: an audio tagger trained
//! on AudioSet's 527 kinds of sound (`models/sound`, 10 MB, on the processor, offline, a few
//! milliseconds a clip). So typing or a tap on the desk is no knock, a snap is no clap, and the
//! doorbell, an alarm, the phone, a dog, breaking glass and whistling are known for what they
//! are. Whether a voice is Sir's or someone else's is his voice print's (`speaker_id`).
//!
//! The features are the ones the model was trained on (sherpa-onnx's CED front end): 16 kHz,
//! 32 ms Hann frames every 10 ms, centred (the clip mirrored at its edges), a 512-point power
//! spectrum, 64 Kaldi mel bins up to 8 kHz, in decibels, none more than 120 below the loudest.
//!
//! Sir's rules and protocols wait on a `Sound` ("whenever I clap twice, …", "when you hear
//! knocking, tell me"); the protocol window shows what was heard last and what it was taken for.

use crate::acoustic_radar::AcousticEvent;
use ort::session::Session;
use ort::value::Tensor;
use crate::pattern::Regex;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The model's file and its list of the kinds of sound (in `models/sound`).
pub const MODEL: &str = "model.int8.onnx";
pub const LABELS: &str = "class_labels_indices.csv";

const RATE: usize = 16_000;
const FRAME: usize = 512;
const SHIFT: usize = 160;
const MELS: usize = 64;
/// The kinds of sound the model knows.
pub const CLASSES: usize = 527;
/// The longest clip that is looked at (the radar keeps the last three seconds).
const LONGEST: usize = RATE * 6;

// AudioSet's kinds, by their place in the model's answer.
const CLAP: &[usize] = &[61, 63, 67, 467]; // hands, clapping, applause, slap
const SNAP: &[usize] = &[62]; // finger snapping
const KNOCK: &[usize] = &[354, 359, 360, 468]; // door, knock, tap (at a door), whack
const TYPING: &[usize] = &[384, 385, 386]; // typing, typewriter, computer keyboard
const MUSIC: &[usize] = &[137];
const TICK: &[usize] = &[404, 406, 407, 408]; // mechanisms, clock, tick, tick-tock
const SHATTER: usize = 443;
const SPEECH: usize = 0;
const COUGH: usize = 47;
const SNEEZE: usize = 49;
/// What a sound that lasts may be, and how sure the model must be of it.
const LASTING: &[(Sound, &[usize], f32)] = &[
    (Sound::Doorbell, &[355, 356], 0.2),
    (Sound::Alarm, &[388, 395, 399, 400], 0.25),
    (Sound::Phone, &[389, 390, 391], 0.25),
    (Sound::Dog, &[74, 75], 0.3),
    (Sound::Glass, &[SHATTER], 0.25),
    (Sound::Whistle, &[40], 0.3),
];

/// A sound a rule or a protocol can wait on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    /// Two or three claps.
    Claps(u8),
    Snap,
    Knock,
    Doorbell,
    Alarm,
    Phone,
    Dog,
    Glass,
    Whistle,
    /// Sir sneezed: "Bless you, Sir." (Sir, 2026-11-26).
    Sneeze,
    /// A voice that is clearly not Sir's.
    SomeoneElse,
}

impl Sound {
    /// Every one, in the order the protocol window offers them.
    pub const ALL: [Sound; 12] = [Sound::Claps(2), Sound::Claps(3), Sound::Snap, Sound::Knock, Sound::Doorbell, Sound::Phone, Sound::Alarm, Sound::Dog, Sound::Glass, Sound::Whistle, Sound::Sneeze, Sound::SomeoneElse];

    /// How a rule or a protocol's line says it ("whenever I clap twice").
    pub fn words(self) -> &'static str {
        match self {
            Sound::Claps(3) => "I clap three times",
            Sound::Claps(_) => "I clap twice",
            Sound::Snap => "I snap my fingers",
            Sound::Knock => "someone knocks",
            Sound::Doorbell => "the doorbell rings",
            Sound::Alarm => "an alarm goes off",
            Sound::Phone => "the phone rings",
            Sound::Dog => "a dog barks",
            Sound::Glass => "glass breaks",
            Sound::Whistle => "I whistle",
            Sound::Sneeze => "I sneeze",
            Sound::SomeoneElse => "someone else talks",
        }
    }

    /// What it is called among what was heard.
    pub fn name(self) -> &'static str {
        match self {
            Sound::Claps(3) => "three claps",
            Sound::Claps(_) => "two claps",
            Sound::Snap => "a finger snap",
            Sound::Knock => "knocking",
            Sound::Doorbell => "the doorbell",
            Sound::Alarm => "an alarm",
            Sound::Phone => "a phone ringing",
            Sound::Dog => "a dog barking",
            Sound::Glass => "glass breaking",
            Sound::Whistle => "whistling",
            Sound::Sneeze => "a sneeze",
            Sound::SomeoneElse => "someone else talking",
        }
    }

    /// What J.A.I. says when he was asked to tell Sir.
    pub fn news(self) -> &'static str {
        match self {
            Sound::Claps(3) => "You clapped three times, Sir.",
            Sound::Claps(_) => "You clapped twice, Sir.",
            Sound::Snap => "You snapped your fingers, Sir.",
            Sound::Knock => "Sir, someone is knocking.",
            Sound::Doorbell => "Sir, the doorbell is ringing.",
            Sound::Alarm => "Sir, an alarm is going off.",
            Sound::Phone => "Sir, your phone is ringing.",
            Sound::Dog => "Sir, a dog is barking.",
            Sound::Glass => "Sir, I heard glass breaking.",
            Sound::Whistle => "You whistled, Sir.",
            Sound::Sneeze => "Bless you, Sir.",
            Sound::SomeoneElse => "Sir, someone else is talking.",
        }
    }

    /// Its name where it is kept (a rule's JSON).
    pub fn key(self) -> &'static str {
        match self {
            Sound::Claps(3) => "clap3",
            Sound::Claps(_) => "clap2",
            Sound::Snap => "snap",
            Sound::Knock => "knock",
            Sound::Doorbell => "doorbell",
            Sound::Alarm => "alarm",
            Sound::Phone => "phone",
            Sound::Dog => "dog",
            Sound::Glass => "glass",
            Sound::Whistle => "whistle",
            Sound::Sneeze => "sneeze",
            Sound::SomeoneElse => "someone_else",
        }
    }

    pub fn of_key(key: &str) -> Option<Sound> {
        Sound::ALL.into_iter().find(|s| s.key() == key)
    }
}

/// How Sir says each sound, in English and German, after "when": the words of `ear::words`.
static SAID: LazyLock<Vec<(Sound, Regex)>> = LazyLock::new(|| {
    const HEAR: &str = r"(?:you\s+hear\s+|u\s+hear\s+|i\s+hear\s+|there\s+is\s+|theres\s+|there\s+s\s+)?";
    let twice = r"(?:twice|two\s+times|2\s+times|double)";
    let thrice = r"(?:three\s+times|3\s+times|thrice|triple)";
    let claps = |n: &str, de: &str, adj: &str| {
        format!(
            r"(?:i\s+|we\s+|someone\s+|somebody\s+)?claps?\s+(?:my\s+hands\s+|our\s+hands\s+)?{n}|(?:a\s+)?{adj}\s+clap(?:s|ping)?|i\s+{adj}\s+clap|(?:ich\s+)?(?:in\s+die\s+hände\s+)?{de}\s+(?:in\s+die\s+hände\s+)?klatsche|{de}\s+geklatscht\s+wird"
        )
    };
    let door = r"(?:\s+(?:on|at)\s+(?:the|my)\s+door)?";
    let table: Vec<(Sound, String)> = vec![
        (Sound::Claps(2), claps(twice, r"(?:zweimal|zwei\s+mal|2\s+mal|doppelt)", r"(?:double|two)")),
        (Sound::Claps(3), claps(thrice, r"(?:dreimal|drei\s+mal|3\s+mal)", r"(?:triple|three)")),
        (Sound::Snap, r"(?:i\s+)?(?:snap|click)\s+(?:my\s+)?fingers?|i\s+snap|(?:a\s+)?(?:finger\s*snap(?:ping)?|snap\s+of\s+(?:my\s+)?fingers?)|(?:ich\s+)?(?:mit\s+den\s+fingern\s+)?(?:schnipse|schnippe)|(?:ein\s+)?(?:finger)?(?:schnippen|schnipsen)".into()),
        (Sound::Knock, format!(r"(?:someone|somebody|anyone|anybody)\s+(?:knocks|is\s+knocking){door}|(?:a\s+|the\s+)?knock(?:ing|s)?{door}|(?:es|jemand)\s+(?:an\s+der\s+tür\s+|an\s+die\s+tür\s+)?klopft|du\s+(?:ein\s+|jemanden\s+)?klopfen\s+hörst|(?:ein\s+)?klopfen")),
        (Sound::Phone, r"(?:the\s+|my\s+)?(?:phone|telephone|cell\s*phone|mobile|handy)\s+(?:rings|is\s+ringing|ringing)|(?:das|mein)\s+(?:telefon|handy)\s+klingelt".into()),
        (Sound::Doorbell, r"(?:the\s+|my\s+)?(?:door\s*bell|bell)\s+(?:rings|is\s+ringing|ringing)|(?:someone|somebody)\s+rings(?:\s+(?:at\s+)?(?:the\s+|my\s+)?(?:door\s*bell|door|bell))?|(?:the\s+|my\s+)?door\s*bell|(?:(?:es|jemand|wer)\s+)?(?:an\s+der\s+tür\s+)?klingelt(?:\s+an\s+der\s+tür)?|(?:die\s+)?(?:tür)?klingel\s+(?:geht|läutet|klingelt)|du\s+(?:die\s+)?(?:tür)?klingel\s+hörst".into()),
        (Sound::Alarm, r"(?:an?\s+|the\s+|my\s+)?(?:smoke\s+|fire\s+)?alarm(?:\s+clock)?(?:\s+(?:goes\s+off|rings|sounds|beeps|is\s+ringing))?|(?:ein|der|mein)\s+(?:rauchmelder|alarm|wecker|feueralarm)\s+(?:losgeht|piept|klingelt|angeht)|du\s+(?:einen\s+)?(?:alarm|rauchmelder|wecker)\s+hörst".into()),
        (Sound::Dog, r"(?:a\s+|the\s+|my\s+)?dogs?\s+(?:barks|bark|is\s+barking|barking)|barking|(?:ein|der|mein)\s+hund\s+bellt|du\s+(?:einen\s+)?hund\s+(?:bellen\s+)?hörst".into()),
        (Sound::Glass, r"(?:some\s+|a\s+)?glass\s+(?:breaks|shatters|breaking|shattering)|(?:breaking|shattering)\s+glass|(?:ein\s+)?glas\s+(?:zerbricht|zerspringt|kaputt\s+geht)".into()),
        (Sound::Whistle, r"i\s+whistle|(?:me\s+|someone\s+)?whistl(?:e|es|ing)|ich\s+pfeife".into()),
        (Sound::Sneeze, r"(?:i\s+|someone\s+|somebody\s+|a\s+)?sneez(?:e|es|ing)|(?:ich\s+|jemand\s+)?nies(?:e|t)".into()),
        (Sound::SomeoneElse, r"(?:someone|somebody|anyone|anybody)\s+(?:else|other\s+than\s+me)\s+(?:talks|speaks|is\s+talking|is\s+speaking)|(?:another\s+(?:person|voice)|someone\s+else|somebody\s+else|a\s+stranger)(?:\s+(?:talking|speaking|talks|speaks))?|(?:a\s+)?stranger\s+(?:talks|speaks)|jemand\s+(?:anderes|anders|fremdes)\s+(?:spricht|redet)|du\s+(?:eine\s+)?(?:fremde|andere)\s+stimme\s+hörst".into()),
    ];
    table.into_iter().map(|(sound, pattern)| (sound, Regex::new(&format!(r"^{HEAR}(?:{pattern})(?:\s+(?:then|dann|so))?(?:\s+(?P<rest>.+))?$")).expect("sound pattern"))).collect()
});

/// The sound said at the start of `s` (words as `ear::words` gives them: "i clap twice turn on
/// the lights", "you hear knocking tell me", "ich zweimal klatsche"), and what follows it.
pub fn said(s: &str) -> Option<(Sound, String)> {
    SAID.iter().find_map(|(sound, re)| re.captures(s).map(|c| (*sound, c.name("rest").map_or("", |m| m.as_str()).trim().to_string())))
}

// ------------------------------------------------------------------------------ the model ----

static DIR: OnceLock<PathBuf> = OnceLock::new();
/// The model, and whether it wants its input with the mel bins before the frames.
static SESSION: Mutex<Option<(Session, bool)>> = Mutex::new(None);
/// When it was last asked (`config::unload_when_idle` drops it after ten quiet minutes).
static LAST_ASKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Where the model is (set once at start from the models folder).
pub fn set_models_dir(dir: &Path) {
    let _ = DIR.set(dir.join("sound"));
}

/// Whether the model is there (without it the radar's own word holds for claps and knocks).
pub fn available() -> bool {
    DIR.get().is_some_and(|d| d.join(MODEL).is_file())
}

fn mel(hz: f32) -> f32 {
    1127.0 * (1.0 + hz / 700.0).ln()
}

/// Kaldi's mel filters from 0 to 8 kHz: for each bin, its weight on each FFT bin.
fn filters() -> &'static Vec<Vec<(usize, f32)>> {
    static FILTERS: OnceLock<Vec<Vec<(usize, f32)>>> = OnceLock::new();
    FILTERS.get_or_init(|| {
        let (low, high) = (mel(0.0), mel(RATE as f32 / 2.0));
        let step = (high - low) / (MELS + 1) as f32;
        (0..MELS)
            .map(|b| {
                let (left, centre, right) = (low + b as f32 * step, low + (b + 1) as f32 * step, low + (b + 2) as f32 * step);
                (0..FRAME / 2)
                    .filter_map(|k| {
                        let m = mel(k as f32 * RATE as f32 / FRAME as f32);
                        let w = if m <= left || m >= right {
                            0.0
                        } else if m <= centre {
                            (m - left) / (centre - left)
                        } else {
                            (right - m) / (right - centre)
                        };
                        (w > 0.0).then_some((k, w))
                    })
                    .collect()
            })
            .collect()
    })
}

/// The model's features of a clip (16 kHz, -1 … 1): a row of `MELS` decibels every 10 ms.
pub fn features(pcm: &[f32]) -> Vec<[f32; MELS]> {
    let n = pcm.len() as i64;
    if n == 0 {
        return Vec::new();
    }
    let window: Vec<f32> = (0..FRAME).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (FRAME - 1) as f32).cos()).collect();
    // (Kaldi's frames with unsnipped edges: one every 10 ms, centred on it, the clip mirrored at
    // its ends.)
    let frames = (pcm.len() + SHIFT / 2) / SHIFT;
    let sample = |mut i: i64| {
        while i < 0 || i >= n {
            i = if i < 0 { -i - 1 } else { 2 * n - 1 - i };
        }
        pcm[i as usize]
    };
    let (mut re, mut im) = (vec![0.0f32; FRAME], vec![0.0f32; FRAME]);
    let mut rows = Vec::with_capacity(frames);
    for f in 0..frames {
        let start = (f * SHIFT + SHIFT / 2) as i64 - (FRAME / 2) as i64;
        for (i, (r, w)) in re.iter_mut().zip(&window).enumerate() {
            *r = sample(start + i as i64) * w;
        }
        im.iter_mut().for_each(|v| *v = 0.0);
        crate::fft::fft(&mut re, &mut im, false);
        let mut row = [0.0f32; MELS];
        for (b, taps) in filters().iter().enumerate() {
            row[b] = taps.iter().map(|(k, w)| w * (re[*k] * re[*k] + im[*k] * im[*k])).sum();
        }
        rows.push(row);
    }
    let db = |x: f32| 10.0 * x.max(1e-10).log10();
    let top = rows.iter().flatten().map(|x| db(*x)).fold(f32::MIN, f32::max);
    for x in rows.iter_mut().flatten() {
        *x = db(*x).max(top - 120.0);
    }
    rows
}

/// How sure the model is of each of its 527 kinds of sound in a clip (16 kHz). Loads the model
/// on first use; never on the GUI thread.
pub fn scores(pcm: &[f32]) -> Result<Vec<f32>, String> {
    // (A microphone behind a noise gate is dead silent beside the sound, and the model then hears no snap at
    // all: none of eight public ones, and seven with a room's faint hiss under them, Sir, 2026-12-28.)
    let mut seed = 7u32;
    let room: Vec<f32> = pcm[pcm.len().saturating_sub(LONGEST)..]
        .iter()
        .map(|v| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            v + ((seed >> 16) as f32 / 32_768.0 - 1.0) * 0.0006
        })
        .collect();
    let rows = features(&room);
    if rows.len() < 16 {
        return Err("too short to tell a sound by".to_string());
    }
    let path = DIR.get().map(|d| d.join(MODEL)).filter(|p| p.is_file()).ok_or("the sound model is not installed")?;
    let mut guard = lock(&SESSION);
    if guard.is_none() {
        let env = crate::config::ort_env().map_err(|e| e.to_string())?;
        let session = crate::config::lean(Session::builder(env).map_err(|e| e.to_string())?)
            .with_intra_threads(1)
            .unwrap_or_else(|e| e.recover())
            .commit_from_file(&path)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        // (sherpa-onnx hands it [1, bins, frames]: only an input that says otherwise gets frames first.)
        let bins_first = session.inputs().first().and_then(|i| i.dtype().tensor_shape()).is_none_or(|shape| shape.get(2) != Some(&(MELS as i64)));
        tracing::info!("[SOUND] Sound model loaded from {}", path.display());
        *guard = Some((session, bins_first));
        crate::config::unload_when_idle(&SESSION, &LAST_ASKED, crate::config::SESSION_IDLE);
    }
    crate::config::touched(&LAST_ASKED);
    let (session, bins_first) = guard.as_mut().ok_or("the sound model is not loaded")?;
    let frames = rows.len();
    let input = if *bins_first {
        let flat: Vec<f32> = (0..MELS).flat_map(|b| rows.iter().map(move |r| r[b])).collect();
        Tensor::from_array(([1usize, MELS, frames], flat))
    } else {
        Tensor::from_array(([1usize, frames, MELS], rows.iter().flatten().copied().collect::<Vec<f32>>()))
    }
    .map_err(|e| e.to_string())?;
    let outputs = session.run(ort::inputs![input]).map_err(|e| e.to_string())?;
    let (_, p) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
    if p.len() < CLASSES || p.iter().any(|x| !x.is_finite()) {
        return Err("the sound model returned nothing usable".to_string());
    }
    // (Probabilities; should a model give raw scores, they are made so.)
    let raw = p.iter().any(|x| !(0.0..=1.0).contains(x));
    Ok(p[..CLASSES].iter().map(|&x| if raw { 1.0 / (1.0 + (-x).exp()) } else { x }).collect())
}

/// What each of the model's kinds of sound is called ("Knock", "Finger snapping").
pub fn label(index: usize) -> String {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let text = DIR.get().and_then(|d| std::fs::read_to_string(d.join(LABELS)).ok()).unwrap_or_default();
        text.lines().skip(1).filter_map(|line| line.splitn(3, ',').nth(2)).map(|name| name.trim().trim_matches('"').to_string()).collect()
    });
    names.get(index).cloned().unwrap_or_else(|| format!("sound {index}"))
}

/// The `n` kinds the model is surest of, surest first.
pub fn top(scores: &[f32], n: usize) -> Vec<(usize, f32)> {
    let mut all: Vec<(usize, f32)> = scores.iter().copied().enumerate().collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    all.truncate(n);
    all
}

/// A sound in his log, to tune the judge by: the model's three likeliest, how much snapping it
/// heard and how dull the sound was.
pub fn detail(scores: Option<&[f32]>, prints: &[Print]) -> String {
    let likeliest = scores.map(|p| top(p, 3).iter().map(|(i, s)| format!("{} {:.0} %", label(*i), s * 100.0)).collect::<Vec<_>>().join(", ")).unwrap_or_default();
    let snapping = scores.and_then(|p| p.get(SNAP[0])).copied().unwrap_or(0.0) * 100.0;
    format!("{likeliest}; snapping {snapping:.0} %, dull {:.0} %", prints.first().map_or(0.0, dull) * 100.0)
}

/// What an event of the radar was, by the model's scores for its clip (None: no model): a sound
/// a rule or a protocol can wait on, or nothing worth one (typing, music, a tap on the desk).
pub fn judge(event: AcousticEvent, scores: Option<&[f32]>, prints: &[Print]) -> Option<Sound> {
    let sound = with_taught(|taught| judge_by(event, scores, prints, taught));
    if sound == Some(Sound::Snap) {
        *lock(&LAST_SNAP) = Some((Instant::now(), prints.to_vec()));
    }
    sound
}

/// The same for a clip of another microphone, a phone's: what Sir taught him of his own claps and snaps was heard by the
/// PC's, so here they are anyone's.
pub fn judge_elsewhere(event: AcousticEvent, scores: Option<&[f32]>, prints: &[Print]) -> Option<Sound> {
    judge_by(event, scores, prints, &[])
}

/// Whether the model is sure that hands clap in a clip: more than of a snap, a knock, keys or a clock.
pub fn sure_of_claps(scores: &[f32]) -> bool {
    let of = |ids: &[usize]| ids.iter().filter_map(|&i| scores.get(i).copied()).fold(0.0f32, f32::max);
    let hands = &CLAP[1..]; // (Without its word "hands", which it has for writing and scissors too.)
    let surest = top(scores, 1).first().is_some_and(|(i, _)| hands.contains(i));
    of(hands) >= if surest { 0.15 } else { 0.2 } && [SNAP, KNOCK, TYPING, TICK].iter().all(|other| of(other) < of(hands))
}

fn judge_by(event: AcousticEvent, scores: Option<&[f32]>, prints: &[Print], taught: &[Sample]) -> Option<Sound> {
    // Sir's own clap or snap, as he taught it, comes before the rules for anyone's: each impulse
    // the radar counted must lie among his own (typing, talk or music heard with it: none).
    let impulses = match event {
        AcousticEvent::Claps { count } => count,
        AcousticEvent::Single => 1,
        _ => 0,
    };
    let scores = scores.filter(|p| p.len() >= CLASSES);
    let heard = |ids: &[usize]| scores.map_or(0.0, |p| ids.iter().map(|&i| p[i]).fold(0.0f32, f32::max));
    // (The model must hear it too: a key, a click of the mouse and a clock lie as near to his snaps
    // as those lie to each other: some thirty in five days, and ten of them put his music on.)
    let hears = |ids: &[usize]| scores.is_none() || heard(ids) >= FAINTLY;
    if impulses > 0 && !drowned(scores) {
        match (by_ear(prints, impulses, taught), event) {
            (Some(Own::Snap), _) if hears(SNAP) => return Some(Sound::Snap),
            // (Two joints cracking lie near a soft clap: the model tells them from clapping.)
            (Some(Own::Clap), AcousticEvent::Claps { count }) if hears(CLAP) && heard(SNAP) <= heard(CLAP).max(0.15) => return Some(Sound::Claps(count as u8)),
            (Some(Own::Clap | Own::Crack), _) => return None,
            _ => {}
        }
    }
    // (Once taught, the radar lets softer impulses through: a run that is not his counts only
    // when the model is sure of clapping, so two clicks of the mouse are no double clap.)
    let knows_his_claps = taught.iter().filter(|s| s.own != Own::Crack).count() >= LEAST_TAUGHT;
    let Some(p) = scores else {
        // Without the model the radar's own word holds for what it can tell.
        return match event {
            AcousticEvent::Claps { count } if !knows_his_claps => Some(Sound::Claps(count as u8)),
            AcousticEvent::Knock { .. } => Some(Sound::Knock),
            _ => None,
        };
    };
    let of = |ids: &[usize]| ids.iter().map(|&i| p[i]).fold(0.0f32, f32::max);
    let (clap, snap, knock, typing, music) = (of(CLAP), of(SNAP), of(KNOCK), of(TYPING), of(MUSIC));
    // "Finger snapping" is the model's word for a cracking joint too (73 %, Sir's log of
    // 2026-12-14): it holds for what rings as a snap does, and where he knows Sir's own snaps
    // only when the model is rather sure (his own of 2026-12-27: 37, 43 and 73 %).
    let rings = prints.iter().take(impulses).all(|p| dull(p) <= most_dull(taught));
    let snapped = rings && snap >= if reach(Own::Snap, taught).is_some() { 0.3 } else { 0.08 };
    match event {
        // (When the model is unsure of everything, the radar's even run of claps holds.)
        AcousticEvent::Claps { count } => {
            if snap > clap.max(0.08) {
                snapped.then_some(Sound::Snap)
            } else if typing > clap.max(0.15) || (music > 0.5 && clap < 0.1) {
                None
            } else if knock > clap.max(0.2) {
                Some(Sound::Knock)
            } else {
                // A run counts only when the model hears clapping in it, more than ticking: while it
                // was unsure the radar's run held, and two ticks of a clock, a keyboard or a mouse
                // made a double clap (Sir, 2026-11-26; his real claps score 24-58 %, those ticks 0-5 %).
                // Clapping as the model's surest word counts too: his double clap of 2026-12-03 was
                // "Clapping 22 %, Slap 21 %" and let go.
                let surest = top(p, 1).first().is_some_and(|&(i, s)| CLAP.contains(&i) && s >= 0.15);
                ((surest || clap >= if knows_his_claps { 0.3 } else { 0.2 }) && clap > of(TICK)).then_some(Sound::Claps(count as u8))
            }
        }
        // (57 of 58 "knocks" in five days of his log were breath, music, a pen: the model heard none.)
        AcousticEvent::Knock { .. } => (knock >= FAINTLY && typing <= knock).then_some(Sound::Knock),
        AcousticEvent::Single | AcousticEvent::Sound if sneezed(p) => Some(Sound::Sneeze),
        AcousticEvent::Single => {
            if snap >= 0.15 && snap > clap {
                snapped.then_some(Sound::Snap)
            } else {
                (p[SHATTER] >= 0.2).then_some(Sound::Glass)
            }
        }
        AcousticEvent::Sound => LASTING.iter().map(|(sound, ids, bar)| (*sound, of(ids), *bar)).filter(|(_, score, bar)| score >= bar).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(sound, ..)| sound),
    }
}

// -------------------------------------------------------------- Sir's own clap and snap ----

/// A sound Sir teaches him by ear ("learn my claps", Sir, 2026-11-22). Each impulse he makes
/// while taught is kept as a print (`Print`: the shape of its spectrum, how far over the room it
/// stood, how fast it died); afterwards an impulse is his when it lies as close to one of his as
/// his own lie to each other (`reach`), and the radar opens for impulses as soft and as echoing
/// as his (`personal`). Averaging the model's scores for his sounds (the first try) told little:
/// for his snaps the model said "Silence", "Spray", "Tick".
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Own {
    Clap,
    Snap,
    /// No gesture: his joints cracking, which he must not take for a snap.
    Crack,
}

impl Own {
    fn plural(self) -> &'static str {
        match self {
            Own::Clap => "claps",
            Own::Snap => "snaps",
            Own::Crack => "cracking fingers",
        }
    }
}

/// How many he hears while taught; how long he listens for them.
const SAMPLES: usize = 5;
const TEACHING_FOR: Duration = Duration::from_secs(60);
/// The prints kept of each (the newest; he keeps up with Sir), and how many before they count.
const MOST_KEPT: usize = 40;
const LEAST_TAUGHT: usize = 3;
/// How far from the nearest of his an impulse may lie (decibels over the 16 bands), at least
/// and at most, whatever his own spread is.
const REACH_LEAST: f32 = 7.0;
const REACH_MOST: f32 = 16.0;
/// How much of a snap or a clap the model must hear where the prints say it is his, and of a knock
/// where the radar does. (On some 1,560 public recordings, Sir, 2026-12-28: snaps 46 of the 90 the
/// prints knew, of the 27 keys, clicks, ticks and scissors the prints took for his none; knocks all
/// 48, of the 156 other sounds the radar took for one 21, most of them taps on wood.)
const FAINTLY: f32 = 0.1;
const BANDS: usize = 16;
const OWN_FILE: &str = "own_sounds.json";

static TEACHING: Mutex<Option<(Own, Instant, usize)>> = Mutex::new(None);
static TAUGHT: Mutex<Option<Vec<Sample>>> = Mutex::new(None);
/// What he took for a snap last, should Sir say that it was none.
static LAST_SNAP: Mutex<Option<(Instant, Vec<Print>)>> = Mutex::new(None);

/// How far under its strongest band the shape of an impulse goes: below that a soft one's bands
/// are the room's, a loud one's are its own, and both read the same.
const DEPTH: f32 = 20.0;

/// One impulse of a clip: its spectrum's shape in `BANDS` bands (what it added to the room, in
/// decibels under its strongest band, down to `DEPTH`: how loud it was does not count), how far
/// over the clip's quiet it stood (dB), and how much of its power was left 40 ms on.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Print {
    pub shape: Vec<f32>,
    pub over_db: f32,
    pub tail: f32,
}

/// A print of Sir's own.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Sample {
    own: Own,
    print: Print,
}

/// The impulses of a clip (16 kHz), the loudest first, at most three: frames that stand 6 dB
/// over the clip's quiet and are the loudest for 80 ms around. (At 9 dB a soft snap of his, one
/// the radar had let through, left no print at all; the room's own frames stay within a dB.)
pub fn prints(pcm: &[f32]) -> Vec<Print> {
    let rows = features(pcm);
    if rows.len() < 8 {
        return Vec::new();
    }
    let lin: Vec<Vec<f32>> = rows.iter().map(|r| r.iter().map(|db| 10f32.powf(db / 10.0)).collect()).collect();
    let power: Vec<f32> = lin.iter().map(|r| r.iter().sum()).collect();
    let median = |mut v: Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    };
    let quiet = median(power.clone()).max(1e-10);
    // The room in each mel band: what the impulses add is laid over it.
    let room: Vec<f32> = (0..MELS).map(|m| median(lin.iter().map(|r| r.get(m).copied().unwrap_or(0.0)).collect())).collect();
    let mut peaks: Vec<usize> = (1..power.len() - 1).filter(|&i| power[i] >= power[i - 1] && power[i] > power[i + 1] && power[i] > quiet * 4.0).collect();
    peaks.sort_by(|a, b| power[*b].total_cmp(&power[*a]));
    let mut kept: Vec<usize> = Vec::new();
    for at in peaks {
        if kept.iter().all(|k| k.abs_diff(at) >= 8) {
            kept.push(at);
        }
    }
    kept.truncate(3);
    kept.into_iter()
        .map(|i| {
            let added: Vec<f32> = lin[i].chunks(MELS / BANDS).zip(room.chunks(MELS / BANDS)).map(|(p, q)| p.iter().zip(q).map(|(p, q)| (p - q).max(0.0)).sum()).collect();
            let top = added.iter().copied().fold(0.0f32, f32::max).max(1e-12);
            let shape = added.iter().map(|a| (10.0 * (a / top).max(1e-12).log10()).max(-DEPTH)).collect();
            Print { shape, over_db: 10.0 * (power[i] / quiet).log10(), tail: power.get(i + 4).map_or(0.0, |p| p / power[i]) }
        })
        .collect()
}

/// Typing, talk or music in the clip: whatever its impulses look like, they are not his gesture.
fn drowned(scores: Option<&[f32]>) -> bool {
    scores.filter(|p| p.len() >= CLASSES).is_some_and(|p| {
        let of = |ids: &[usize]| ids.iter().map(|&i| p[i]).fold(0.0f32, f32::max);
        of(TYPING) > 0.35 || of(TICK) > 0.3 || p[SPEECH] > 0.5 || of(MUSIC) > 0.7
    })
}

/// A sneeze, by the model's scores: sure enough of it, and surer than of a cough or of speech
/// (what such models take a sneeze for most; they are weakest on these sounds).
pub fn sneezed(p: &[f32]) -> bool {
    p.len() >= CLASSES && p[SNEEZE] >= 0.3 && p[SNEEZE] > p[COUGH] && p[SNEEZE] > p[SPEECH]
}

/// Whisper's spelling of a sneeze ("Achoo!", "Hatschi!", "ah-choo"): the whole of what it heard.
pub fn sneeze_word(text: &str) -> bool {
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?:a|ha|ah)+h?(?:t?ch|tsch|tsh)(?:o+|u+|i+|ie)+)+$").expect("sneeze word"));
    let squashed: String = text.to_lowercase().chars().filter(|c| c.is_alphabetic()).collect();
    WORD.is_match(&squashed)
}

fn distance(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt()
}

/// How much of an impulse's power lies in the lower half of its bands (under 1.7 kHz). A snap
/// rings above that (Sir's own five: 3 % at most); what cracked lay among his claps, which have a
/// quarter of it and more down there.
fn dull(print: &Print) -> f32 {
    let power = |bands: &[f32]| bands.iter().map(|db| (10f32.powf(db / 10.0) - 10f32.powf(-DEPTH / 10.0)).max(0.0)).sum::<f32>();
    power(&print.shape[..print.shape.len() / 2]) / power(&print.shape).max(1e-6)
}

/// The most of it a snap may have: three times his dullest taught one, or anyone's.
fn most_dull(taught: &[Sample]) -> f32 {
    if reach(Own::Snap, taught).is_none() {
        return 0.35;
    }
    taught.iter().filter(|s| s.own == Own::Snap).map(|s| dull(&s.print) * 3.0).fold(0.12, f32::max).min(0.35)
}

/// How far one of his own may lie from the nearest he taught: twice the widest gap between his
/// own and their nearest (half again missed one in forty of his; a click or a knock lies three
/// times further off). None until he taught at least `LEAST_TAUGHT`.
fn reach(own: Own, taught: &[Sample]) -> Option<f32> {
    let his: Vec<&[f32]> = taught.iter().filter(|s| s.own == own).map(|s| s.print.shape.as_slice()).collect();
    if own == Own::Crack {
        // (One correction is enough: what lies nearer to it than to any snap of his is no snap.)
        return (!his.is_empty()).then_some(REACH_MOST);
    }
    if his.len() < LEAST_TAUGHT {
        return None;
    }
    let widest = his.iter().enumerate().map(|(i, a)| his.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, b)| distance(a, b)).fold(f32::MAX, f32::min)).fold(0.0f32, f32::max);
    Some((widest * 2.0).clamp(REACH_LEAST, REACH_MOST))
}

/// Which of his own the clip's `impulses` loudest impulses are: each must lie within reach of
/// his of one kind, all of the same kind.
fn by_ear(prints: &[Print], impulses: usize, taught: &[Sample]) -> Option<Own> {
    let own_of = |print: &Print| {
        let (nearest, d) = taught.iter().map(|s| (s, distance(&print.shape, &s.print.shape))).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let own = (d <= reach(nearest.own, taught)?).then_some(nearest.own)?;
        Some(if own == Own::Snap && dull(print) > most_dull(taught) { Own::Crack } else { own })
    };
    let kinds: Vec<Option<Own>> = prints.iter().take(impulses).map(own_of).collect();
    let first = *kinds.first()?;
    kinds.iter().all(|k| *k == first).then_some(first).flatten()
}

/// How the radar opens for his own (`acoustic_radar::Personal`): wide while he teaches, then as
/// soft as his softest (half of it) and as echoing as his most echoing (half again).
pub fn personal() -> Option<crate::acoustic_radar::Personal> {
    if teaching() {
        return Some(crate::acoustic_radar::Personal { gate: 4.0, tail: 0.6 });
    }
    with_taught(|taught| opening(taught))
}

fn opening(taught: &[Sample]) -> Option<crate::acoustic_radar::Personal> {
    let gestures = || taught.iter().filter(|s| s.own != Own::Crack);
    if gestures().count() < LEAST_TAUGHT {
        return None;
    }
    let softest = gestures().map(|s| s.print.over_db).fold(f32::MAX, f32::min);
    let echo = gestures().map(|s| s.print.tail).fold(0.0f32, f32::max);
    Some(crate::acoustic_radar::Personal { gate: (10f32.powf(softest / 10.0) * 0.5).clamp(4.0, 12.0), tail: (echo * 1.5).clamp(0.25, 0.6) })
}

/// "Learn my claps", "lern mein Schnipsen", "learn how I crack my fingers": which of his sounds
/// he is to learn.
pub fn teach_order(text: &str) -> Option<Own> {
    static ORDER: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:jai\s+)?(?:please\s+|bitte\s+)?(?:learn|teach\s+(?:you|yourself)|lerne?|lern\s+dir)\s+(?:the\s+sound\s+of\s+)?(?:how\s+i\s+|my\s+|mein(?:e|en)?\s+|wie\s+ich\s+)(?:mit\s+(?:den|meinen)\s+)?(?:(?:finger|knuckle|knöchel)[sn]?\s*)?(clap|snap|crack|klatsch|schnip|knack)").expect("valid regex")
    });
    let words = crate::ear::words(text).join(" ");
    ORDER.captures(&words).map(|c| match &c[1] {
        "clap" | "klatsch" => Own::Clap,
        "snap" | "schnip" => Own::Snap,
        _ => Own::Crack,
    })
}

/// "That wasn't a snap", "I only cracked my fingers", "das war kein Schnipsen", soon after he
/// took a sound for one.
pub fn no_snap(text: &str) -> bool {
    static SAID: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:jai\s+|no\s+|hey\s+|nein\s+|nee\s+)*(?:(?:that|it|this)\s+(?:wasn\s*t|was\s+not|was\s+no|isn\s*t)\s+(?:a\s+|me\s+|my\s+)?(?:finger\s*)?snap\w*|i\s+(?:didn\s*t|did\s+not|wasn\s*t|haven\s*t)\s+snap\w*(?:\s+my\s+fingers?)?|(?:i|that)\s+(?:was\s+)?(?:only\s+|just\s+)*(?:crack\w*\s+my\s+(?:fingers?|knuckles?|joints?)|me\s+cracking\s+my\s+(?:fingers?|knuckles?)|my\s+(?:fingers?|knuckles?|joints?)(?:\s+cracking)?)|das\s+war(?:en)?\s+(?:kein\s+(?:finger\s*)?schnip\w*|(?:nur\s+)?(?:meine\s+(?:finger|knöchel|gelenke)|(?:mein\s+)?fingerknacken))|ich\s+hab\w*\s+(?:nicht\s+geschnip\w*|(?:nur\s+)?(?:mit\s+(?:den|meinen)\s+fingern|meine\s+finger)\s+geknackt))$").expect("valid regex")
    });
    lock(&LAST_SNAP).as_ref().is_some_and(|(at, _)| at.elapsed() < Duration::from_secs(120)) && SAID.is_match(&crate::ear::words(text).join(" "))
}

/// The sound he took for a snap is none: he keeps its print as Sir's fingers cracking. His line.
pub fn take_back_snap() -> String {
    if let Some((_, prints)) = lock(&LAST_SNAP).take() {
        with_taught(|taught| {
            keep_prints(taught, Own::Crack, prints.into_iter());
            save(taught);
        });
    }
    "My mistake, Sir. I'll know that sound for your fingers cracking from now on.".into()
}

/// He listens for Sir's own sound now; his line for it.
pub fn teach(own: Own) -> String {
    if !available() {
        return "I need the sound model for that, Sir, and it isn't installed.".into();
    }
    *lock(&TEACHING) = Some((own, Instant::now(), 0));
    match own {
        Own::Clap => format!("Clap twice, {SAMPLES} times over, Sir. I'm listening."),
        Own::Snap => format!("Snap your fingers {SAMPLES} times, Sir, a moment apart. I'm listening."),
        Own::Crack => format!("Crack your fingers {SAMPLES} times, Sir, a moment apart, and I'll leave that sound alone from then on."),
    }
}

fn teaching() -> bool {
    lock(&TEACHING).is_some_and(|(_, at, _)| at.elapsed() < TEACHING_FOR)
}

/// A gesture heard while he is taught, its impulses kept as Sir's own: which, how many so far,
/// and his line once he has them all. (Typing, talk or music heard with it: not his.)
pub fn learn(event: AcousticEvent, scores: Option<&[f32]>, prints: &[Print]) -> Option<(Own, usize, Option<String>)> {
    let impulses = match event {
        AcousticEvent::Claps { count } => count,
        AcousticEvent::Single => 1,
        _ => return None,
    };
    if prints.is_empty() || drowned(scores) || !teaching() {
        return None;
    }
    let (own, n) = {
        let mut teaching = lock(&TEACHING);
        let (own, _, n) = teaching.as_mut().filter(|(_, at, _)| at.elapsed() < TEACHING_FOR)?;
        *n += 1;
        let out = (*own, *n);
        if out.1 >= SAMPLES {
            *teaching = None;
        }
        out
    };
    with_taught(|taught| {
        keep_prints(taught, own, prints.iter().take(impulses).cloned());
        save(taught);
    });
    let done = (n >= SAMPLES).then(|| format!("Got it, Sir: I know your {} now.", own.plural()));
    Some((own, n, done))
}

fn save(taught: &[Sample]) {
    if let Some(dir) = DIR.get().filter(|_| !cfg!(test) && !crate::platform::in_test_session()) {
        let _ = std::fs::write(dir.join(OWN_FILE), serde_json::to_string(taught).unwrap_or_default());
    }
}

/// His new prints of one kind, the oldest of that kind dropped past `MOST_KEPT`.
fn keep_prints(taught: &mut Vec<Sample>, own: Own, prints: impl Iterator<Item = Print>) {
    taught.extend(prints.map(|print| Sample { own, print }));
    while taught.iter().filter(|s| s.own == own).count() > MOST_KEPT {
        let oldest = taught.iter().position(|s| s.own == own).expect("one of that kind");
        taught.remove(oldest);
    }
}

/// What Sir taught him, read once from `models/sound/own_sounds.json`.
fn with_taught<R>(f: impl FnOnce(&mut Vec<Sample>) -> R) -> R {
    let mut taught = lock(&TAUGHT);
    let taught = taught.get_or_insert_with(|| {
        let dir = DIR.get();
        // (What the first try kept, the model's averaged scores, is of no use to the prints.)
        if let Some(d) = dir.filter(|_| !cfg!(test)) {
            let _ = std::fs::remove_file(d.join("taught.json"));
        }
        dir.and_then(|d| std::fs::read_to_string(d.join(OWN_FILE)).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    });
    f(taught)
}

// ------------------------------------------------------------------ what he heard lately ----

/// One thing heard, for the protocol window.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    /// When ("18:02:11").
    pub at: String,
    /// What it was taken for ("knocking"), or what was heard and let be ("two knocks: typing").
    pub what: String,
    /// A sound a rule or a protocol can wait on.
    pub sound: bool,
    /// What the model was surest of ("Knock 54 % · Door 31 %").
    pub detail: String,
}

static HEARD: Mutex<VecDeque<Heard>> = Mutex::new(VecDeque::new());
const KEPT: usize = 6;

fn keep(what: String, sound: bool, detail: String) {
    let mut heard = lock(&HEARD);
    heard.push_front(Heard { at: chrono::Local::now().format("%H:%M:%S").to_string(), what, sound, detail });
    heard.truncate(KEPT);
}

/// What was heard lately, the newest first.
pub fn recent() -> Vec<Heard> {
    lock(&HEARD).iter().cloned().collect()
}

/// One test at a time with what was heard (it is the whole process's).
#[cfg(test)]
pub fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    lock(&ONE)
}

/// Keeps what the radar heard and what it was taken for.
pub fn note(event: AcousticEvent, sound: Option<Sound>, scores: Option<&[f32]>) {
    let detail = scores.map_or_else(String::new, |p|top(p, 2).into_iter().map(|(i, s)| format!("{} {:.0} %", label(i), s * 100.0)).collect::<Vec<_>>().join(" · "));
    let heard = match event {
        AcousticEvent::Claps { count } => format!("{count} claps"),
        AcousticEvent::Knock { count } => format!("{count} knocks"),
        AcousticEvent::Single => "a click".to_string(),
        AcousticEvent::Sound => "a sound".to_string(),
    };
    match sound {
        Some(sound) => keep(sound.name().to_string(), true, detail),
        None => keep(format!("{heard}, nothing to act on"), false, detail),
    }
}

/// A sentence's voice was judged against Sir's print: kept among what was heard. Whether it is
/// someone else's (clearly not his) and nobody else was told of within the minute.
pub fn voice(his: bool, score: f32, bar: f32) -> bool {
    static LAST_OTHER: Mutex<Option<Instant>> = Mutex::new(None);
    let other = !his && score < bar * 0.6;
    let what = if his { "your voice" } else if other { "someone else talking" } else { "a voice not surely yours" };
    keep(what.to_string(), other, format!("{:.0} % like yours, {:.0} % needed", score * 100.0, bar * 100.0));
    let mut last = lock(&LAST_OTHER);
    let due = other && last.is_none_or(|t| t.elapsed() >= Duration::from_secs(60));
    if due {
        *last = Some(Instant::now());
    }
    due
}

static AWAITED: AtomicBool = AtomicBool::new(false);
static WORDS_AWAITED: AtomicBool = AtomicBool::new(false);
static OTHERS_AWAITED: AtomicBool = AtomicBool::new(false);
static WATCHED: Mutex<Option<Instant>> = Mutex::new(None);

/// Whether a rule or a protocol waits on a sound, whether one waits for words right after it,
/// and whether one waits for a voice that is not Sir's (`kit_notes` looks every few seconds).
pub fn set_awaited(on: bool, words: bool, others: bool) {
    AWAITED.store(on, Ordering::Release);
    WORDS_AWAITED.store(words, Ordering::Release);
    OTHERS_AWAITED.store(others, Ordering::Release);
}

/// Whether a rule waits for somebody else to talk: then every voice is judged.
pub fn others_awaited() -> bool {
    OTHERS_AWAITED.load(Ordering::Acquire)
}

/// Whether a protocol waits for words right after a sound.
pub fn words_awaited() -> bool {
    WORDS_AWAITED.load(Ordering::Acquire)
}

/// The protocol window shows what is heard: the radar listens while it does.
pub fn watch() {
    *lock(&WATCHED) = Some(Instant::now());
}

/// Whether the radar should listen for every kind of sound (not only J.A.I.'s own claps and
/// knocks).
pub fn wanted() -> bool {
    AWAITED.load(Ordering::Acquire) || lock(&WATCHED).is_some_and(|t| t.elapsed() < Duration::from_secs(3)) || teaching()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sound in Sir's words, English and German, with the order after it.
    #[test]
    fn sounds_are_heard_in_his_words() {
        let cases: &[(&str, Sound, &str)] = &[
            ("i clap twice turn on the lights", Sound::Claps(2), "turn on the lights"),
            ("i clap my hands twice then pause the music", Sound::Claps(2), "pause the music"),
            ("you hear a double clap open spotify", Sound::Claps(2), "open spotify"),
            ("i clap three times", Sound::Claps(3), ""),
            ("ich zweimal klatsche mach das licht an", Sound::Claps(2), "mach das licht an"),
            ("ich dreimal in die hände klatsche", Sound::Claps(3), ""),
            ("i snap my fingers next song", Sound::Snap, "next song"),
            ("i snap", Sound::Snap, ""),
            ("you hear knocking tell me", Sound::Knock, "tell me"),
            ("someone knocks on the door pause the music", Sound::Knock, "pause the music"),
            ("es klopft sag mir bescheid", Sound::Knock, "sag mir bescheid"),
            ("the doorbell rings tell me", Sound::Doorbell, "tell me"),
            ("es klingelt", Sound::Doorbell, ""),
            ("my phone rings mute the music", Sound::Phone, "mute the music"),
            ("das handy klingelt", Sound::Phone, ""),
            ("the smoke alarm goes off tell me", Sound::Alarm, "tell me"),
            ("a dog barks", Sound::Dog, ""),
            ("glass breaks warn me", Sound::Glass, "warn me"),
            ("i whistle play music", Sound::Whistle, "play music"),
            ("someone else talks pause the music", Sound::SomeoneElse, "pause the music"),
            ("jemand anderes spricht", Sound::SomeoneElse, ""),
        ];
        for (text, sound, rest) in cases {
            assert_eq!(said(text), Some((*sound, rest.to_string())), "{text}");
        }
        for text in ["i clapped", "snapshot", "minecraft starts", "max comes online", "knockout city starts", "i start a game"] {
            assert_eq!(said(text), None, "{text}");
        }
        for sound in Sound::ALL {
            assert_eq!(said(&crate::ear::words(sound.words()).join(" ")), Some((sound, String::new())), "{sound:?} is said as it is written");
            assert_eq!(Sound::of_key(sound.key()), Some(sound));
        }
    }

    fn scores_with(pairs: &[(usize, f32)]) -> Vec<f32> {
        let mut p = vec![0.01f32; CLASSES];
        for (i, s) in pairs {
            p[*i] = *s;
        }
        p
    }

    /// A burst of noise (its seed, peak, band in Hz and how fast it dies, in samples) in a quiet
    /// room, at these times (ms): a snap, a clap, a click, a knock as a microphone hears them.
    fn room_with(ms: usize, bursts: &[(usize, u32, f32, (f32, f32), f32)]) -> Vec<f32> {
        let mut seed = 99u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            ((seed >> 16) as f32 / 32768.0) - 1.0
        };
        let mut s: Vec<f32> = (0..ms * 16).map(|_| noise() * 0.0009).collect();
        for &(at, mut seed, peak, (low, high), dies) in bursts {
            let (mut hp, mut lp) = (crate::dsp::Biquad::high_pass(low, 16_000.0), crate::dsp::Biquad::low_pass(high, 16_000.0));
            for (i, y) in s.iter_mut().skip(at * 16).take(16 * 120).enumerate() {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                *y += lp.process(hp.process((((seed >> 16) as f32 / 32768.0) - 1.0) * peak * (-(i as f32) / dies).exp()));
            }
        }
        s
    }

    const SNAPPED: (f32, f32) = (1800.0, 7500.0);
    const CLAPPED: (f32, f32) = (300.0, 7500.0);

    /// Sir, 2026-11-22: "the clap and snap detection is extremely bad and barely works even with
    /// the training ... it should get my snaps and claps right 100% of the time but still only
    /// when I really clap or snap". Five of each taught, every other of his is known, at another
    /// loudness too; a click, a knock and two clicks of the mouse are not his, and nor is his own
    /// clap with typing heard over it.
    #[test]
    fn his_own_claps_and_snaps_are_known_and_nothing_else() {
        let one = |seed: u32, peak: f32, band: (f32, f32), dies: f32| prints(&room_with(1600, &[(1000, seed, peak, band, dies)]));
        // His own: the same hand makes the same sound (one body for his snap, one for his clap),
        // a share of it new each time (fresh noise at half its strength), at any loudness. (Bursts
        // of fresh noise alone are each another sound: no print could know them again.)
        let his_at = |at: usize, seed: u32, peak: f32, band: (f32, f32), dies: f32| {
            let body = if band == SNAPPED { 7 } else { 57 };
            [(at, body, peak * 0.85, band, dies), (at, seed, peak * 0.45, band, dies)]
        };
        let his = |seed: u32, peak: f32, band: (f32, f32), dies: f32| prints(&room_with(1600, &his_at(1000, seed, peak, band, dies)));
        let mut taught = Vec::new();
        for seed in 1..=5 {
            keep_prints(&mut taught, Own::Snap, his(seed, 0.05 + seed as f32 * 0.01, SNAPPED, 8.0).into_iter().take(1));
            keep_prints(&mut taught, Own::Clap, his(seed + 50, 0.2 + seed as f32 * 0.03, CLAPPED, 40.0).into_iter().take(1));
        }
        assert_eq!(taught.len(), 10, "each gave one print");
        let (snap_reach, clap_reach) = (reach(Own::Snap, &taught).unwrap(), reach(Own::Clap, &taught).unwrap());
        // (Every miss at once, with how far it lay from the nearest of his.)
        let nearest = |p: &[Print]| p.first().and_then(|p| taught.iter().map(|s| (s.own, distance(&p.shape, &s.print.shape))).min_by(|a, b| a.1.total_cmp(&b.1)));
        let mut wrong = Vec::new();
        for seed in 11..31 {
            for (peak, scale) in [(0.03, "soft"), (0.12, "loud")] {
                for (what, heard, own) in [("snap", his(seed, peak, SNAPPED, 8.0), Own::Snap), ("clap", his(seed + 100, peak * 4.0, CLAPPED, 40.0), Own::Clap)] {
                    if by_ear(&heard, 1, &taught) != Some(own) {
                        wrong.push(format!("his {scale} {what} {seed}: {:?}", nearest(&heard)));
                    }
                }
            }
            for (what, heard) in [("a dull click", one(seed, 0.1, (200.0, 1200.0), 20.0)), ("a knock", one(seed, 0.3, (100.0, 400.0), 120.0))] {
                if by_ear(&heard, 1, &taught).is_some() {
                    wrong.push(format!("{what} {seed}: {:?}", nearest(&heard)));
                }
            }
        }
        assert!(wrong.is_empty(), "reach: snaps {snap_reach:.1}, claps {clap_reach:.1}\n{}", wrong.join("\n"));
        // Two of his claps, and two clicks of the mouse the model is unsure of.
        let claps = AcousticEvent::Claps { count: 2 };
        let his_two = prints(&room_with(2400, &[his_at(1000, 7, 0.3, CLAPPED, 40.0), his_at(1400, 8, 0.25, CLAPPED, 40.0)].concat()));
        assert_eq!(judge_by(claps, Some(&scores_with(&[(63, 0.12)])), &his_two, &taught), Some(Sound::Claps(2)));
        assert_eq!(judge_by(claps, Some(&scores_with(&[(384, 0.21), (408, 0.21)])), &his_two, &taught), None, "two keys, as near as they lie (his log of 2026-12-24)");
        let snaps_two = prints(&room_with(2400, &[his_at(1000, 7, 0.08, SNAPPED, 8.0), his_at(1400, 8, 0.06, SNAPPED, 8.0)].concat()));
        assert_eq!(judge_by(claps, Some(&scores_with(&[(62, 0.12)])), &snaps_two, &taught), Some(Sound::Snap), "two of his snaps close together");
        assert_eq!(judge_by(claps, None, &snaps_two, &taught), Some(Sound::Snap), "without the model the prints alone hold");
        let clicks = prints(&room_with(2400, &[(1000, 7, 0.1, (200.0, 1200.0), 20.0), (1400, 8, 0.1, (200.0, 1200.0), 20.0)]));
        assert_eq!(judge_by(claps, Some(&scores_with(&[])), &clicks, &taught), None, "two clicks are no claps of his");
        assert_eq!(judge_by(claps, Some(&scores_with(&[])), &clicks, &[]), None, "nor anyone's: the model hears no clapping");
        assert_eq!(judge_by(claps, Some(&scores_with(&[(407, 0.5)])), &his_two, &taught), None, "a clock ticking over it");
        assert_eq!(judge_by(claps, Some(&scores_with(&[(386, 0.6)])), &his_two, &taught), None, "typing over it");
        // A run the prints do not know counts when clapping is the model's surest word (Sir's log,
        // 2026-12-03), never when it is only a little like clapping.
        assert_eq!(judge_by(claps, Some(&scores_with(&[(63, 0.22), (467, 0.21)])), &[], &taught), Some(Sound::Claps(2)), "Clapping 22 %, Slap 21 %");
        assert_eq!(judge_by(claps, Some(&scores_with(&[(63, 0.12)])), &[], &taught), None, "clapping, unsure");
        assert_eq!(judge_by(claps, Some(&scores_with(&[(504, 0.25), (63, 0.22)])), &[], &taught), None, "a sound effect first");
        assert_eq!(judge_by(AcousticEvent::Single, None, &his(3, 0.2, CLAPPED, 40.0), &taught), None, "a lone clap of his is no gesture");
        // The radar opens to the softest of his, and to his echo.
        let open = opening(&taught).unwrap();
        // (Never shut tighter than the radar's own 12; his loud taught ones need no more.)
        assert!((4.0..=12.0).contains(&open.gate) && (0.25..=0.6).contains(&open.tail), "{open:?}");
        assert_eq!(opening(&taught[..2]), None, "two prints teach nothing yet");
        for (said, own) in [("JAI, learn my claps", Own::Clap), ("learn how I clap", Own::Clap), ("teach you my finger snap", Own::Snap), ("lern mein Schnipsen", Own::Snap), ("lerne mein Klatschen", Own::Clap), ("learn how I crack my fingers", Own::Crack), ("learn the sound of my knuckles cracking", Own::Crack), ("lern mein Fingerknacken", Own::Crack)] {
            assert_eq!(teach_order(said), Some(own), "{said}");
        }
        assert_eq!(teach_order("when I clap twice open spotify"), None);
        assert_eq!(learn(AcousticEvent::Single, None, &his_two), None, "nothing is learned unless he was asked to");
    }

    /// Sir, 2026-12-14: "when i crack my fingers JAI often mishears that as snapping". The model
    /// calls both "Finger snapping" (73 % in his log); a snap rings, a joint is a dull pop, and
    /// one that rings all the same is known after a single "that wasn't a snap".
    #[test]
    fn cracking_fingers_is_no_snap() {
        let print = |low: f32, high: f32| Print { shape: (0..BANDS).map(|b| match b { 0..=4 => -DEPTH, 5..=7 => low, 9 => 0.0, _ => high }).collect(), over_db: 30.0, tail: 0.03 };
        let (snap, crack) = (print(-19.0, -9.0), print(-4.0, -9.0));
        let sure = scores_with(&[(62, 0.73)]);
        let (one, two) = (AcousticEvent::Single, AcousticEvent::Claps { count: 2 });
        assert_eq!(judge_by(one, Some(&sure), &[snap.clone()], &[]), Some(Sound::Snap), "nobody taught him: the model's word, for what rings");
        assert_eq!(judge_by(one, Some(&sure), &[crack.clone()], &[]), None, "a dull pop");
        let mut taught = Vec::new();
        keep_prints(&mut taught, Own::Snap, (0..5).map(|k| print(-19.0, -8.0 - k as f32)));
        assert_eq!(judge_by(one, Some(&scores_with(&[(500, 0.4), (62, 0.12)])), &[snap.clone()], &taught), Some(Sound::Snap), "his own: the model need only hear it faintly");
        // Sir, 2026-12-28: "JAI often randomly starts my music": his protocol for a snap, set off by
        // clicks and keys. As his log had them:
        for (what, heard) in [("a clock", [(407, 0.21), (408, 0.18)]), ("a key", [(384, 0.21), (386, 0.14)]), ("nothing it knows", [(500, 0.19), (62, 0.05)])] {
            assert_eq!(judge_by(one, Some(&scores_with(&heard)), &[snap.clone()], &taught), None, "{what}, as near to his snaps as it lies");
        }
        // One that rings, further from the taught ones than those from each other: the model's word.
        let other = Print { shape: (0..BANDS).map(|b| if b == 14 { 0.0 } else { -DEPTH }).collect(), over_db: 30.0, tail: 0.03 };
        assert_eq!(by_ear(std::slice::from_ref(&other), 1, &taught), None);
        assert_eq!(judge_by(one, Some(&scores_with(&[(62, 0.43)])), &[other.clone()], &taught), Some(Sound::Snap));
        assert_eq!(judge_by(one, Some(&scores_with(&[(62, 0.2)])), &[other], &taught), None);
        assert_eq!(judge_by(one, Some(&sure), &[crack.clone()], &taught), None);
        assert_eq!(judge_by(two, Some(&sure), &[crack.clone(), crack.clone()], &taught), None, "two joints are no double snap, nor a double clap");
        assert_eq!(judge_by(two, Some(&sure), &[snap.clone(), crack], &taught), None);
        // Like a clap of his to the ear, a snap to the model: joints again, no double clap.
        let mut claps = taught.clone();
        keep_prints(&mut claps, Own::Clap, (0..5).map(|k| print(-3.0, -8.0 - k as f32)));
        assert_eq!(judge_by(two, Some(&sure), &[print(-3.0, -9.0), print(-3.0, -9.0)], &claps), None);
        assert_eq!(judge_by(two, Some(&scores_with(&[(63, 0.3)])), &[print(-3.0, -9.0), print(-3.0, -9.0)], &claps), Some(Sound::Claps(2)));
        // One that rings as his snaps do: taken for one, until Sir says so once.
        let sly = print(-17.0, -5.0);
        assert_eq!(judge_by(one, Some(&sure), &[sly.clone()], &taught), Some(Sound::Snap));
        keep_prints(&mut taught, Own::Crack, std::iter::once(sly.clone()));
        assert_eq!(judge_by(one, Some(&sure), &[sly], &taught), None);
        assert_eq!(judge_by(one, Some(&sure), &[snap.clone()], &taught), Some(Sound::Snap), "his snaps stay his");
        // The correction counts only while a snap is fresh.
        let _one = test_lock();
        *lock(&LAST_SNAP) = None;
        assert!(!no_snap("That wasn't a snap."));
        for said in ["That wasn't a snap.", "JAI, that was not a snap", "I didn't snap my fingers", "I only cracked my fingers", "No, I just cracked my knuckles.", "that was just my fingers cracking", "Das war kein Schnipsen", "Ich hab nur mit den Fingern geknackt", "Das waren nur meine Finger"] {
            *lock(&LAST_SNAP) = Some((Instant::now(), vec![snap.clone()]));
            assert!(no_snap(said), "{said}");
        }
        for said in ["That was a snap", "I cracked the code", "that wasn't a problem"] {
            assert!(!no_snap(said), "{said}");
        }
        *lock(&LAST_SNAP) = None;
    }

    /// The model's word on what the radar heard: typing is no knock, a snap is no clap, a lasting
    /// sound is what the model is sure of; without the model the radar's claps and knocks hold.
    #[test]
    fn the_model_decides_what_the_radar_heard() {
        let claps = AcousticEvent::Claps { count: 2 };
        let knocks = AcousticEvent::Knock { count: 3 };
        assert_eq!(judge(claps, None, &[]), Some(Sound::Claps(2)));
        assert_eq!(judge(AcousticEvent::Claps { count: 3 }, None, &[]), Some(Sound::Claps(3)));
        assert_eq!(judge(knocks, None, &[]), Some(Sound::Knock));
        assert_eq!(judge(AcousticEvent::Single, None, &[]), None);
        assert_eq!(judge(AcousticEvent::Sound, None, &[]), None);
        assert_eq!(judge(claps, Some(&scores_with(&[(63, 0.6)])), &[]), Some(Sound::Claps(2)));
        assert_eq!(judge(claps, Some(&scores_with(&[(63, 0.1), (62, 0.4)])), &[]), Some(Sound::Snap));
        assert_eq!(judge(claps, Some(&scores_with(&[(386, 0.5), (63, 0.05)])), &[]), None, "typing");
        // Sir, 2026-11-26: "the clapping feature triggers very often even when i don't clap". As
        // his log had it: two ticks the model was unsure of made a double clap.
        assert_eq!(judge(claps, Some(&scores_with(&[])), &[]), None, "unsure: no clap");
        assert_eq!(judge(claps, Some(&scores_with(&[(408, 0.39), (407, 0.37), (386, 0.11)])), &[]), None, "tick-tock");
        assert_eq!(judge(claps, Some(&scores_with(&[(504, 0.3), (63, 0.12)])), &[]), None, "a sound effect, a little like clapping");
        assert_eq!(judge(claps, Some(&scores_with(&[(504, 0.37), (63, 0.26), (467, 0.25)])), &[]), Some(Sound::Claps(2)), "his real claps, as the log had them");
        assert_eq!(judge(claps, Some(&scores_with(&[(63, 0.3), (407, 0.45)])), &[]), None, "ticking louder than the clapping");
        // A sneeze: "Bless you" (the model surer of it than of a cough or of words).
        for ev in [AcousticEvent::Single, AcousticEvent::Sound] {
            assert_eq!(judge(ev, Some(&scores_with(&[(SNEEZE, 0.6), (SPEECH, 0.2)])), &[]), Some(Sound::Sneeze), "{ev:?}");
            assert_eq!(judge(ev, Some(&scores_with(&[(SNEEZE, 0.35), (COUGH, 0.5)])), &[]), None, "a cough");
            assert_eq!(judge(ev, Some(&scores_with(&[(SNEEZE, 0.3), (SPEECH, 0.7)])), &[]), None, "talk");
        }
        assert_eq!(judge(AcousticEvent::Single, Some(&scores_with(&[(SNEEZE, 0.2)])), &[]), None, "unsure");
        for word in ["Achoo!", "Ah-choo.", "Hatschi!", "Haaatschi", "atchoo", "Achoo! Achoo!"] {
            assert!(sneeze_word(word), "{word}");
        }
        for word in ["Atchison", "chill", "Hochzeit", "achieve", "", "Bless you", "Aachen"] {
            assert!(!sneeze_word(word), "{word}");
        }
        assert_eq!(judge(knocks, Some(&scores_with(&[(359, 0.5)])), &[]), Some(Sound::Knock));
        assert_eq!(judge(knocks, Some(&scores_with(&[(384, 0.6), (359, 0.1)])), &[]), None, "typing");
        assert_eq!(judge(knocks, Some(&scores_with(&[(137, 0.8)])), &[]), None, "a beat");
        assert_eq!(judge(knocks, Some(&scores_with(&[(359, 0.12)])), &[]), Some(Sound::Knock), "a faint one");
        for (what, heard) in [("breath", [(36, 0.23), (359, 0.02)]), ("a pen", [(387, 0.23), (359, 0.05)]), ("nothing it knows", [(500, 0.1), (354, 0.04)])] {
            assert_eq!(judge(knocks, Some(&scores_with(&heard)), &[]), None, "{what}, two thuds to the radar");
        }
        assert_eq!(judge(AcousticEvent::Single, Some(&scores_with(&[(62, 0.5)])), &[]), Some(Sound::Snap));
        assert_eq!(judge(AcousticEvent::Single, Some(&scores_with(&[(SHATTER, 0.5)])), &[]), Some(Sound::Glass));
        assert_eq!(judge(AcousticEvent::Single, Some(&scores_with(&[(63, 0.5)])), &[]), None, "a lone clap");
        assert_eq!(judge(AcousticEvent::Sound, Some(&scores_with(&[(355, 0.5), (0, 0.3)])), &[]), Some(Sound::Doorbell));
        assert_eq!(judge(AcousticEvent::Sound, Some(&scores_with(&[(390, 0.3), (75, 0.6)])), &[]), Some(Sound::Dog));
        assert_eq!(judge(AcousticEvent::Sound, Some(&scores_with(&[(137, 0.9), (SPEECH, 0.5)])), &[]), None, "music and talk");
    }

    /// What was heard is kept, newest first, six at most; a voice clearly not his is someone
    /// else's, told once a minute.
    #[test]
    fn what_was_heard_is_kept() {
        let _one = test_lock();
        note(AcousticEvent::Knock { count: 2 }, None, Some(&scores_with(&[(384, 0.7)])));
        note(AcousticEvent::Claps { count: 2 }, Some(Sound::Claps(2)), None);
        let heard = recent();
        assert_eq!((heard[0].what.as_str(), heard[0].sound), ("two claps", true));
        assert!(heard[1].what.starts_with("2 knocks") && !heard[1].sound, "{:?}", heard[1]);
        assert!(!voice(true, 0.6, 0.45));
        assert!(voice(false, 0.1, 0.45), "clearly another voice");
        assert!(!voice(false, 0.1, 0.45), "once a minute");
        assert!(!voice(false, 0.4, 0.45), "not surely his, not surely another's");
        for _ in 0..8 {
            note(AcousticEvent::Single, None, None);
        }
        assert_eq!(recent().len(), KEPT);
    }

    /// The model on clips whose kind is beyond doubt: a voice is speech, a pure tone a tone, hiss
    /// noise and nothing silence (the front end and the model agree). Only where the model is.
    #[test]
    fn the_model_hears_what_a_sound_is() {
        set_models_dir(Path::new("models"));
        if !available() {
            eprintln!("models/sound is not here: skipped");
            return;
        }
        let names = |p: &[f32]| top(p, 3).into_iter().map(|(i, s)| format!("{} {s:.2}", label(i))).collect::<Vec<_>>().join(", ");
        let (voice, rate) = crate::voice_reference::decode(Path::new("assets/jai_voice_reference.mp3")).unwrap();
        let voice = crate::dsp::resample(&voice, rate, RATE as u32);
        let p = scores(&voice[..voice.len().min(RATE * 4)]).unwrap();
        println!("voice: {}", names(&p));
        assert!(top(&p, 2).iter().any(|(i, _)| *i == SPEECH), "voice: {}", names(&p));
        let tone: Vec<f32> = (0..RATE * 2).map(|i| (i as f32 * std::f32::consts::TAU * 1000.0 / RATE as f32).sin() * 0.3).collect();
        let p = scores(&tone).unwrap();
        println!("tone: {}", names(&p));
        assert!(top(&p, 3).iter().any(|(i, _)| [501, 481, 393, 503, 518, 502, 496, 516].contains(i)), "tone: {}", names(&p));
        let mut seed = 7u32;
        let hiss: Vec<f32> = (0..RATE * 2)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                ((seed >> 16) as f32 / 32768.0 - 1.0) * 0.2
            })
            .collect();
        let p = scores(&hiss).unwrap();
        println!("hiss: {}", names(&p));
        assert!(top(&p, 3).iter().any(|(i, _)| [513, 514, 515, 520, 521, 84, 285, 488].contains(i)), "hiss: {}", names(&p));
        let p = scores(&vec![0.0; RATE * 2]).unwrap();
        println!("nothing: {}", names(&p));
        assert!(top(&p, 3).iter().any(|(i, _)| *i == 500), "nothing: {}", names(&p));
    }
}
