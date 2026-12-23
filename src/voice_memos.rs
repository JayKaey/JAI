//! Voice memos (2026-12-03): "record a memo" takes what Sir says next (never as an order: the
//! microphone goes to the memo, `ears::vad_thread`) until he pauses for two and a half seconds,
//! ten minutes at most. Each is a 16-bit WAV named by its date and time in `voice_memos/` beside
//! the memory database (untracked), and Whisper writes its words into a text file beside it.
//! "Play my last memo", "the memo from yesterday", "how many memos do I have?", "what did I say
//! in my last memo?".

use crate::kit::say;
use chrono::{Local, NaiveDate, NaiveDateTime};
use regex::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock};

pub const TOOL: &str = "voice_memos";

const RATE: usize = 16_000;
/// A frame of the voice detector (32 ms).
const FRAME_MS: u32 = 32;
/// The pause that ends a memo, and how long he may take to begin one.
const PAUSE_MS: u32 = 2_500;
const NOTHING_SAID_MS: u32 = 8_000;
/// Ten minutes at most.
const LONGEST: usize = RATE * 600;
/// Speech, by the detector's probability, and how much of it makes a memo begin.
const SPEECH: f32 = 0.5;
const BEGUN_MS: u32 = 250;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where the memos are kept (none in a test or a scripted session).
static HOME: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_home(db: &str) {
    *lock(&HOME) = Some(Path::new(db).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).join("voice_memos"));
}

/// Whisper, and the runtime its words are awaited on.
static HANDLES: OnceLock<(crate::stt::SttEngine, tokio::runtime::Handle)> = OnceLock::new();

pub fn install(stt: crate::stt::SttEngine) {
    let _ = HANDLES.set((stt, tokio::runtime::Handle::current()));
}

// ------------------------------------------------------------------------ recording ----

/// A memo being taken: the microphone since it began, and what the detector made of it.
#[derive(Default)]
struct Recording {
    pcm: Vec<f32>,
    /// Where his first word began and his last one ended (samples).
    first: Option<usize>,
    last: usize,
    voiced_ms: u32,
    quiet_ms: u32,
    /// Where "Memo kept" is said.
    events: Option<tokio::sync::broadcast::Sender<crate::stark::StarkEvent>>,
}

impl Recording {
    /// Takes a frame of the microphone and the probability that it is speech. Some when the
    /// memo is over: whether he said anything.
    fn step(&mut self, frame: &[f32], prob: f32) -> Option<bool> {
        self.pcm.extend_from_slice(frame);
        if prob >= SPEECH {
            self.first.get_or_insert(self.pcm.len() - frame.len());
            self.last = self.pcm.len();
            self.voiced_ms += FRAME_MS;
            self.quiet_ms = 0;
        } else {
            self.quiet_ms += FRAME_MS;
        }
        let begun = self.voiced_ms >= BEGUN_MS;
        if (begun && self.quiet_ms >= PAUSE_MS) || self.pcm.len() >= LONGEST {
            Some(begun)
        } else if !begun && self.pcm.len() >= RATE * NOTHING_SAID_MS as usize / 1000 {
            Some(false)
        } else {
            None
        }
    }

    /// The memo: from a breath before his first word to half a second after his last.
    fn kept(&self) -> Option<&[f32]> {
        let from = self.first?.saturating_sub(RATE * 3 / 10);
        Some(&self.pcm[from..(self.last + RATE / 2).min(self.pcm.len())])
    }
}

static RECORDING: Mutex<Option<Recording>> = Mutex::new(None);
/// When the memo under way must be over at the latest (ms since 1970; 0: none). A microphone
/// that goes deaf meanwhile sends nothing, and the memo must not wait for it for ever.
static UNTIL: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64)
}

/// Whether the microphone is the memo's now (the voice detector asks every frame).
pub fn recording() -> bool {
    let until = UNTIL.load(Ordering::Acquire);
    until != 0 && now_ms() < until
}

/// A frame of the microphone (16 kHz) while a memo is taken, with the detector's speech
/// probability; the memo is kept once he has finished.
pub fn hear(frame: &[f32], prob: f32) {
    let done = {
        let mut slot = lock(&RECORDING);
        match slot.as_mut().and_then(|r| r.step(frame, prob)) {
            Some(said) => slot.take().map(|r| (r, said)),
            None => None,
        }
    };
    if let Some((memo, said)) = done {
        UNTIL.store(0, Ordering::Release);
        let _ = std::thread::Builder::new().name("jai-voice-memo".into()).spawn(move || finish(memo, said));
    }
}

/// Keeps a memo that is over, says so, and has its words written beside it.
fn finish(memo: Recording, said: bool) {
    let tell = |line: String| {
        if let Some(events) = &memo.events {
            let _ = events.send(crate::stark::StarkEvent::Say(line));
        }
    };
    let Some(pcm) = memo.kept().filter(|_| said) else {
        tell("I heard nothing, Sir. No memo kept.".to_string());
        return;
    };
    let Some(dir) = lock(&HOME).clone() else { return };
    match keep(&dir, pcm, Local::now().naive_local()) {
        Ok(wav) => {
            tell(format!("Memo kept, Sir: {}.", length(pcm.len())));
            if let Some((stt, rt)) = HANDLES.get() {
                let (stt, pcm) = (stt.clone(), pcm.to_vec());
                rt.spawn(async move {
                    let words = words_of(stt, pcm).await;
                    if let Err(e) = std::fs::write(wav.with_extension("txt"), words) {
                        tracing::warn!("[MEMO] The memo's words were not written: {e}");
                    }
                });
            }
        }
        Err(e) => {
            tracing::warn!("[MEMO] The memo was not kept: {e}");
            tell("I could not keep the memo, Sir.".to_string());
        }
    }
}

/// Writes a memo as a WAV named by when it was taken; its path.
fn keep(dir: &Path, pcm: &[f32], at: NaiveDateTime) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{}.wav", at.format("%Y-%m-%d %H-%M-%S")));
    std::fs::write(&path, crate::voice_clips::wav(pcm)).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Whisper's words for a memo, in the language he spoke, without the words that ended it.
async fn words_of(stt: crate::stt::SttEngine, pcm: Vec<f32>) -> String {
    let mut words = String::new();
    // shortcut: cut into 25-second pieces, so an order of Sir's never waits behind a long memo; a
    // word on a cut may be heard wrong. Upgrade: split at the memo's own pauses.
    for piece in pcm.chunks(RATE * 25) {
        let Some((_, heard)) = stt.subtitle(piece.to_vec(), false) else { break };
        if let Ok(Ok(t)) = heard.await {
            words.push_str(t.text.trim());
            words.push(' ');
        }
    }
    without_the_end(&words)
}

/// The words without "stop" or "end the memo" at their end: how he closed it, not what he said.
fn without_the_end(words: &str) -> String {
    static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[\s,.;!?]*\b(?:stop|stopp|end(?:\s+(?:the|of\s+the))?\s+memo|memo\s+end(?:s|e)?|that'?s\s+(?:all|it)|ende(?:\s+(?:des|vom)\s+memos?)?|memo\s+beenden)[\s.!?]*$").expect("memo end pattern"));
    END.replace(words.trim(), "").trim().to_string()
}

/// "12 seconds", "3 minutes".
fn length(samples: usize) -> String {
    match samples / RATE {
        s if s < 2 => "a second".to_string(),
        s if s < 90 => format!("{s} seconds"),
        s => format!("{} minutes", (s + 30) / 60),
    }
}

// ------------------------------------------------------------------------ playing ----

/// The memo playing on his output, and how far it is (in its own samples).
static PLAYING: Mutex<Option<(Vec<f32>, f64)>> = Mutex::new(None);

/// The next stretch of the memo that plays, for his output (`out`, mono at `rate`); false: none
/// plays. Called from the output's callback, which never waits for it.
pub fn play_into(out: &mut [f32], rate: u32) -> bool {
    let Ok(mut slot) = PLAYING.try_lock() else { return false };
    let Some((pcm, at)) = slot.as_mut() else { return false };
    let step = RATE as f64 / rate.max(8_000) as f64;
    for s in out.iter_mut() {
        let i = *at as usize;
        *s = match (pcm.get(i), pcm.get(i + 1)) {
            (Some(a), Some(b)) => a + (b - a) * at.fract() as f32,
            (Some(a), None) => *a,
            _ => 0.0,
        };
        *at += step;
    }
    if *at as usize >= pcm.len() {
        *slot = None;
    }
    true
}

/// "Stop": the memo that plays ends; whether one did.
pub fn stop_playback() -> bool {
    lock(&PLAYING).take().is_some()
}

/// Whether a memo plays now.
pub fn playing() -> bool {
    lock(&PLAYING).is_some()
}

// ------------------------------------------------------------------------ the memos ----

/// The memos kept, oldest first: when each was taken, and its WAV.
fn memos(dir: &Path) -> Vec<(NaiveDateTime, PathBuf)> {
    let mut out: Vec<(NaiveDateTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let at = NaiveDateTime::parse_from_str(path.file_stem()?.to_str()?, "%Y-%m-%d %H-%M-%S").ok()?;
            let wav = path.extension()? == "wav";
            wav.then_some((at, path))
        })
        .collect();
    out.sort();
    out
}

/// The memo Sir means: the last one, or the last of a day ("yesterday", "today").
fn pick(memos: &[(NaiveDateTime, PathBuf)], which: &str, today: NaiveDate) -> Option<(NaiveDateTime, PathBuf)> {
    let day = match which {
        "today" => Some(today),
        "yesterday" => today.pred_opt(),
        _ => None,
    };
    memos.iter().rev().find(|(at, _)| day.is_none_or(|d| at.date() == d)).cloned()
}

/// "today at 14:05", "yesterday at 09:12", "on 1 December at 18:30".
fn when(at: NaiveDateTime, today: NaiveDate) -> String {
    let day = if at.date() == today {
        "today".to_string()
    } else if Some(at.date()) == today.pred_opt() {
        "yesterday".to_string()
    } else {
        format!("on {}", at.format("%-d %B"))
    };
    format!("{day} at {}", at.format("%H:%M"))
}

/// Carries out an order of the voice memos.
pub fn run(ctx: &crate::tools::ToolContext, args: &Value) -> Result<String, String> {
    let action = args["action"].as_str().unwrap_or("record");
    let Some(dir) = lock(&HOME).clone() else {
        return Err("Voice memos are not kept in a test or a scripted session, Sir.".to_string());
    };
    let today = Local::now().date_naive();
    let kept = memos(&dir);
    let which = args["which"].as_str().unwrap_or("last");
    let none = || match which {
        "last" => "You have no voice memos, Sir. Say \"record a memo\" to take one.".to_string(),
        day => format!("You have no memo from {day}, Sir."),
    };
    match action {
        "record" => {
            if recording() {
                return Err("I am recording a memo already, Sir.".to_string());
            }
            stop_playback();
            *lock(&RECORDING) = Some(Recording { events: Some(ctx.stark.events.clone()), ..Recording::default() });
            UNTIL.store(now_ms() + 660_000, Ordering::Release);
            Ok(say("Recording: speak, and the memo ends when you pause (ten minutes at most). \"End the memo\" closes it too.", "Recording, Sir."))
        }
        "play" => {
            let (at, wav) = pick(&kept, which, today).ok_or_else(none)?;
            let mut pcm = std::fs::read(&wav).ok().and_then(|bytes| crate::voice_clips::unwav(&bytes)).ok_or("That memo could not be read, Sir.")?;
            // (As loud as his voice, however far he stood from the microphone.)
            let peak = pcm.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            if peak > 0.01 {
                let gain = (0.8 / peak).min(8.0);
                pcm.iter_mut().for_each(|v| *v *= gain);
            }
            let samples = pcm.len();
            *lock(&PLAYING) = Some((pcm, 0.0));
            crate::tts::wake_speaker();
            Ok(say(format!("Your memo of {} ({}). \"Stop\" ends it.", when(at, today), length(samples)), ""))
        }
        "count" => Ok(match kept.last() {
            None => say(none(), none()),
            Some((at, _)) => {
                let count = if kept.len() == 1 { "one memo".to_string() } else { format!("{} memos", kept.len()) };
                let line = format!("You have {count}, Sir: the newest {}.", when(*at, today));
                say(&line, &line)
            }
        }),
        "words" => {
            let (at, wav) = pick(&kept, which, today).ok_or_else(none)?;
            let words = std::fs::read_to_string(wav.with_extension("txt")).unwrap_or_default();
            if words.trim().is_empty() {
                return Err(format!("I have no words for your memo of {} yet, Sir.", when(at, today)));
            }
            Ok(say(format!("Your memo of {}: {}", when(at, today), words.trim()), format!("In your memo of {}, you said: {}", when(at, today), words.trim())))
        }
        other => Err(format!("voice_memos has no action '{other}' (record, play, count, words).")),
    }
}

/// "Record a memo", "nimm ein Memo auf"; "play my last memo", "the memo from yesterday"; "how
/// many memos do I have?"; "what did I say in my last memo?". `s`: the fast path's phrase.
pub fn command(s: &str) -> Option<Value> {
    const MEMO: &str = r"(?:voice\s*)?(?:memo|memos|voice\s*note|sprach\s*memo|sprach\s*notiz)";
    static RECORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"^(?:record|take|start|make|begin)\s+(?:a\s+|an\s+|one\s+|another\s+|a\s+new\s+)?{MEMO}$|^new\s+{MEMO}$|^(?:nimm|nimmt|nehm|nehme)\s+(?:ein|einen|eine|noch\s+ein|noch\s+eine)\s+{MEMO}\s+auf$|^(?:ein\s+|eine\s+)?{MEMO}\s+(?:aufnehmen|starten)$")).expect("memo record pattern")
    });
    if RECORD.is_match(s) {
        return Some(json!({ "action": "record" }));
    }
    // Which memo: the last one, or the last of a day.
    let which = |s: &str| if s.contains("yesterday") || s.contains("gestern") { "yesterday" } else if s.contains("today") || s.contains("heute") { "today" } else { "last" };
    static PLAY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"^(?:play|play\s+back|replay)\s+(?:me\s+)?(?:my\s+|the\s+)?(?:last\s+|latest\s+|newest\s+)?{MEMO}(?:\s+(?:from|of)\s+(?:yesterday|today))?$|^(?:spiel|spiele)\s+(?:mir\s+)?(?:mein|meine|das|die)\s+(?:letzte|letztes|neueste|neuestes)?\s*{MEMO}(?:\s+von\s+(?:gestern|heute))?(?:\s+ab|\s+vor)?$")).expect("memo play pattern")
    });
    if PLAY.is_match(s) {
        return Some(json!({ "action": "play", "which": which(s) }));
    }
    static COUNT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^how\s+many\s+(?:voice\s+)?memos\s+(?:do\s+i\s+have|have\s+i\s+got|are\s+there)$|^wie\s+viele\s+(?:sprach)?memos\s+(?:habe\s+ich|hab\s+ich|gibt\s+es)$").expect("memo count pattern")
    });
    if COUNT.is_match(s) {
        return Some(json!({ "action": "count" }));
    }
    static WORDS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(&format!(r"^what\s+did\s+i\s+say\s+in\s+(?:my\s+|the\s+)?(?:last\s+|latest\s+)?{MEMO}(?:\s+(?:from|of)\s+(?:yesterday|today))?$|^(?:read|tell)\s+me\s+(?:my\s+|the\s+)?(?:last\s+)?{MEMO}$|^was\s+(?:habe|hab)\s+ich\s+(?:in\s+)?(?:meinem|dem)\s+(?:letzten\s+)?{MEMO}\s+gesagt$")).expect("memo words pattern")
    });
    WORDS.is_match(s).then(|| json!({ "action": "words", "which": which(s) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sir's words for them in English and German; a note stays the notebook's.
    #[test]
    fn voice_memos_are_asked_for_in_his_words() {
        let call = |s: &str| command(&crate::intents::normalize_phrase(s)).map(|c| format!("{} {}", c["action"].as_str().unwrap_or(""), c["which"].as_str().unwrap_or("")).trim().to_string());
        for (said, wanted) in [
            ("Record a memo", "record"),
            ("Take a voice memo.", "record"),
            ("JAI, record a voice memo", "record"),
            ("Nimmt ein Memo auf", "record"),
            ("Nimm ein Memo auf", "record"),
            ("nimm eine Sprachnotiz auf", "record"),
            ("Play my last memo", "play last"),
            ("play the memo from yesterday", "play yesterday"),
            ("Spiel mein letztes Memo ab", "play last"),
            ("How many memos do I have?", "count"),
            ("wie viele Memos habe ich", "count"),
            ("What did I say in my last memo?", "words last"),
            ("Was habe ich in meinem letzten Memo gesagt?", "words last"),
        ] {
            assert_eq!(call(said).as_deref(), Some(wanted), "{said}");
        }
        for not_mine in ["take a note", "record my screen", "what is a memo", "play my playlist"] {
            assert_eq!(call(not_mine), None, "{not_mine}");
        }
    }

    /// A memo begins with his first word (a breath before it), ends after a pause of two and a
    /// half seconds or at ten minutes, and keeps nothing when nothing was said.
    #[test]
    fn a_memo_ends_at_his_pause_and_keeps_only_his_words() {
        let frame = [0.1f32; 512];
        let run = |frames: &[(usize, f32)]| {
            let mut memo = Recording::default();
            let mut end = None;
            for &(count, prob) in frames {
                for _ in 0..count {
                    if end.is_none() {
                        end = memo.step(&frame, prob);
                    }
                }
            }
            (end, memo)
        };
        // A second of quiet, three seconds of words, then quiet: over 2.5 s after his last word.
        let (end, memo) = run(&[(31, 0.1), (94, 0.9), (200, 0.1)]);
        assert_eq!(end, Some(true));
        assert_eq!(memo.pcm.len(), (31 + 94 + 79) * 512, "over at the pause");
        let kept = memo.kept().map(<[f32]>::len).unwrap_or(0);
        assert_eq!(kept, 94 * 512 + RATE * 3 / 10 + RATE / 2, "a breath before his first word, half a second after his last");
        // A cough is no memo; nothing at all ends it after eight seconds.
        let (end, memo) = run(&[(3, 0.9), (400, 0.1)]);
        assert_eq!(end, Some(false));
        assert!(memo.pcm.len() <= RATE * 8 + 512);
        // Ten minutes at most, however long he speaks.
        let (end, memo) = run(&[(20_000, 0.9)]);
        assert_eq!(end, Some(true));
        assert!(memo.pcm.len() >= LONGEST && memo.pcm.len() < LONGEST + 512);
        assert_eq!(without_the_end("Buy milk and call Max Mustermann. End the memo."), "Buy milk and call Max Mustermann");
        assert_eq!(without_the_end("Milch kaufen, stopp"), "Milch kaufen");
        assert_eq!(without_the_end("Stop at the bakery on the way"), "Stop at the bakery on the way", "a stop inside his words stays");
    }

    /// Kept as WAVs named by their time, found again by day, played back at his output's rate.
    #[test]
    fn memos_are_kept_found_by_day_and_played() {
        let dir = std::env::temp_dir().join(format!("jai-memos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let at = |d: u32, h: u32| NaiveDate::from_ymd_opt(2026, 12, d).and_then(|day| day.and_hms_opt(h, 5, 0)).expect("a date");
        let voice: Vec<f32> = (0..RATE).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        for when in [at(2, 9), at(2, 18), at(3, 14)] {
            keep(&dir, &voice, when).expect("kept");
        }
        std::fs::write(dir.join("notes.txt"), "not a memo").expect("written");
        let kept = memos(&dir);
        assert_eq!(kept.iter().map(|(t, _)| *t).collect::<Vec<_>>(), [at(2, 9), at(2, 18), at(3, 14)]);
        let today = at(3, 0).date();
        assert_eq!(pick(&kept, "last", today).map(|(t, _)| t), Some(at(3, 14)));
        assert_eq!(pick(&kept, "yesterday", today).map(|(t, _)| t), Some(at(2, 18)));
        assert_eq!(pick(&kept, "today", at(4, 0).date()), None);
        assert_eq!(when(at(2, 18), today), "yesterday at 18:05");
        let back = crate::voice_clips::unwav(&std::fs::read(&kept[0].1).expect("read")).expect("a WAV");
        assert_eq!(back.len(), RATE);
        assert!(back.iter().zip(&voice).all(|(a, b)| (a - b).abs() < 1e-3), "16-bit, as it was said");
        // Played at 48 kHz: three samples of his output for each of the memo's, then it is over.
        *lock(&PLAYING) = Some((voice.clone(), 0.0));
        let mut out = vec![0.0f32; 48_000];
        assert!(play_into(&mut out, 48_000));
        assert!((out[3_000] - voice[1_000]).abs() < 1e-4);
        assert!(lock(&PLAYING).is_none() && !play_into(&mut out, 48_000), "over at its end");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Without the model, before the music ("play my last memo" is no song); a note stays the
    /// notebook's.
    #[test]
    fn memo_orders_take_their_road() {
        let _dock = crate::hud_dock::test_lock();
        let road = |said: &str| crate::phrasings::route(&crate::wake::canon(said)).map(|(tool, args)| (tool, args["action"].as_str().unwrap_or("").to_string()));
        let feature = crate::changes::EXPLANATIONS.iter().find(|e| e.id == "voice_memos").expect("explained");
        for said in feature.say.iter().copied().chain(["Take a voice memo", "Play the memo from yesterday", "Spiel mein letztes Memo ab", "Wie viele Memos habe ich?"]) {
            assert!(road(said).is_some_and(|(tool, _)| tool == TOOL), "{said}: {:?}", road(said));
        }
        assert_eq!(road("Jay, play my last memo.").map(|(_, action)| action).as_deref(), Some("play"));
        for other in ["Take a note", "Play my playlist", "Play Memories by Maroon 5"] {
            assert!(!road(other).is_some_and(|(tool, _)| tool == TOOL), "{other}");
        }
    }
}
