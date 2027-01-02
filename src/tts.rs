//! Streaming text-to-speech: clause splitting of LLM tokens → speech normalisation →
//! bilingual eSpeak-NG phonemes (English and German runs, one IPA string) → Kokoro-ONNX
//! (24 kHz, one voice for both languages) → the film mastering chain (`jai_voice_dsp`, 48 kHz)
//! → resample → lock-free ring → cpal output.
//!
//! Barge-in: [`TtsController::stop`] bumps a generation counter (queued and in-flight clauses
//! of older generations are dropped) and sets a flush flag the audio callback honours on its
//! next buffer (≈10 ms), so playback stops well under 50 ms.

use crate::config::JaiConfig;
use crate::dsp;
use crate::ears::AudioControls;
use crate::phonemizer::Phonemizer;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use ort::session::Session;
use ort::value::Tensor;
use crate::pattern::Regex;
use ringbuf::{HeapConsumer, HeapProducer, HeapRb};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, LazyLock, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use crate::jai_voice_dsp;
use tracing::{error, info, warn};

pub const KOKORO_RATE: u32 = 24_000;
/// J.A.I.'s own voice. When no private reference has been imported, use
/// the calibrated Kokoro blend or the stock British voice below.
pub const JAI_VOICE: &str = "bm_jai_movie_1to1";
pub const JAI_VOICE_BLEND: &str = "bm_fable:0.75+bm_george:0.25";
/// The v15 film blend (config v17 moves it back to the alias).
pub const V15_VOICE_BLEND: &str = "bm_fable:0.62+bm_george:0.28+bm_lewis:0.10";
/// The previous stock blend (config migrations move it to `JAI_VOICE`).
pub const LEGACY_VOICE_BLEND: &str = "bm_fable:0.45+bm_george:0.4+bm_lewis:0.15";
/// The speaking tempo: the film's calm, unhurried 0.98×; the synthesis runs 3 % faster to make up
/// for the pitch lock's stretch (`jai_voice_dsp::synthesis_speed`).
pub const JAI_VOICE_SPEED: f32 = 0.98;
/// The v15 tempo (config v17 moves it to `JAI_VOICE_SPEED`).
pub const V15_VOICE_SPEED: f32 = 1.04;
const STYLE_DIM: usize = 256;
const MAX_TOKENS: usize = 510;

// ---------------------------------------------------------------------------------------------
// Text → speakable clauses
// ---------------------------------------------------------------------------------------------

static MD_LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").expect("regex"));
static URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"https?://(www\.)?([A-Za-z0-9.-]+)[^\s)]*").expect("regex"));
static LIST_MARKER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*([-*+•]|\d+[.)])\s+").expect("regex"));
static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*#{1,6}\s*").expect("regex"));
static EMOJI: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[\x{1F000}-\x{1FAFF}\x{2600}-\x{27BF}\x{FE0F}\x{200D}]").expect("regex")
});

/// A list item or heading without an end of its own: it gets a full stop, so the voice pauses
/// after it as after a sentence instead of running the lines together.
static LIST_LINE_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?mR)^([ \t]*(?:[-*+•]|\d+[.)]|#{1,6})[ \t]+.*?[^.!?:;,\s])[ \t]*$").expect("regex"));

/// A link as one says it: its site with "dot", and its first path part when that is a name
/// ("https://github.com/example/repo?x=1" → "github dot com slash example").
fn spoken_link(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let site = host.split(':').next().unwrap_or(host).replace('.', " dot ");
    let first = path.split(['/', '?', '#']).next().unwrap_or("");
    match first.chars().count() {
        1..=24 if first.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') => format!("{site} slash {first}"),
        _ => site,
    }
}

/// Removes markdown and symbols that must never be read aloud.
pub fn strip_markdown(text: &str) -> String {
    let s = MD_LINK.replace_all(text, "$1");
    let s = URL.replace_all(&s, |c: &regex::Captures| {
        let core = c[0].trim_end_matches(['.', ',', ';', ':', '!', '?']);
        format!("{}{}", spoken_link(core), &c[0][core.len()..])
    });
    let s = EMOJI.replace_all(&s, "");
    let s = LIST_LINE_END.replace_all(&s, "$1.");
    let s = HEADING.replace_all(&s, "");
    let s = LIST_MARKER.replace_all(&s, "");
    let s: String = s
        .chars()
        .filter(|c| !matches!(c, '*' | '#' | '`' | '~' | '|' | '>' | '<'))
        .map(|c| if c == '_' { ' ' } else { c })
        .collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

static UNDERSCORE_BOLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"__([^_\n]+?)__").expect("regex"));
static HEADING_MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^[ \t]*#{1,6}[ \t]*").expect("regex"));
static EMPTY_PARENS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\(\s*\)").expect("regex"));
static SPACE_BEFORE_PUNCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[ \t]+([.,!?;:])").expect("regex"));
static BLANK_LINES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").expect("regex"));
static LEADING_PUNCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[.,;:]+\s+").expect("regex"));

const META_WORDS: &[&str] = &["note", "notes", "translation", "translated", "meta", "internal", "aside", "ooc", "answered", "varied"];
const META_COLON_WORDS: &[&str] = &["action", "actions", "tool", "cmd", "command", "system", "instruction", "instructions", "response", "context"];
/// What a stage direction begins with ("*clears throat*"). Anything else between stars is what is
/// said: a film's title, a foreign word ("I recommend *The Matrix*" once lost its film).
const STAGE_VERBS: &[&str] = &[
    "sighs", "sigh", "sighing", "chuckles", "chuckling", "laughs", "laughing", "coughs", "pauses", "pausing", "smiles", "smiling", "nods", "nodding", "beeps", "beep", "beeping", "whirs", "whirring", "grins", "grinning",
    "winks", "ahem", "clears", "adjusts", "raises", "tilts", "leans", "gestures", "bows", "shrugs", "rolls", "whispers", "hums", "humming", "blinks", "glances", "scoffs", "snorts", "exhales", "inhales", "breathes",
    "taps", "waves", "turns", "straightens", "ponders", "typing", "räuspert", "seufzt", "lacht", "lächelt", "nickt", "zwinkert", "schmunzelt", "grinst", "hustet", "flüstert",
];

/// A separator nobody sees is a space: a language model now and then writes a zero-width
/// space where a space belongs, and "in Berlin" was shown and spoken as "inBerlin" (silent
/// session, 2026-11-06). A soft hyphen is nothing at all.
fn visible_spaces(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains(['\u{200b}', '\u{200c}', '\u{2060}', '\u{feff}', '\u{00ad}']) {
        return std::borrow::Cow::Borrowed(text);
    }
    std::borrow::Cow::Owned(text.chars().filter(|c| *c != '\u{00ad}').map(|c| if matches!(c, '\u{200b}' | '\u{200c}' | '\u{2060}' | '\u{feff}') { ' ' } else { c }).collect())
}

/// Strips reasoning, bracketed notes, tags, meta asides, stage directions, fences, URLs and JSON.
pub fn sanitize_for_display_and_speech(text: &str) -> String {
    let spaced = visible_spaces(text);
    let text: &str = &spaced;
    let lower = text.to_ascii_lowercase();
    let start = match (lower.find("<think"), lower.find("</think")) {
        (None, Some(close)) => lower[close..].find('>').map(|q| close + q + 1).unwrap_or(text.len()),
        (Some(open), Some(close)) if close < open => lower[close..].find('>').map(|q| close + q + 1).unwrap_or(text.len()),
        _ => 0,
    };
    let (scanned, _) = scan_meta(&text[start..], true);
    let s = UNDERSCORE_BOLD.replace_all(&scanned, "$1");
    let s = HEADING_MARK.replace_all(&s, "");
    let s = EMPTY_PARENS.replace_all(&s, "").replace(']', "");
    let lines: Vec<String> = s.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    let s = lines.join("\n");
    let s = SPACE_BEFORE_PUNCT.replace_all(&s, "$1");
    let s = BLANK_LINES.replace_all(&s, "\n\n");
    let s = s.trim();
    LEADING_PUNCT.replace(s, "").trim().to_string()
}

enum MetaSpan {
    Plain,
    Open,
    Closed(usize, String),
}

fn word_start(buf: &str, i: usize) -> bool {
    i == 0 || matches!(buf.as_bytes()[i - 1], b' ' | b'\t' | b'\n' | b'\r' | b'(' | b'"' | b'\'')
}

/// Removes complete meta spans; stops at the first span that is still open unless `last`.
fn scan_meta(buf: &str, last: bool) -> (String, usize) {
    let bytes = buf.as_bytes();
    let mut out = String::with_capacity(buf.len());
    let mut plain_start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let span = match bytes[i] {
            b'[' => bracket_span(buf, i, last),
            b'<' => angle_span(buf, i, last),
            b'(' => paren_span(buf, i, last),
            b'*' => star_span(buf, i, last),
            b'`' => fence_span(buf, i, last),
            b'{' => json_span(buf, i, last),
            b'h' | b'H' | b'w' | b'W' if word_start(buf, i) => url_span(buf, i, last),
            _ => MetaSpan::Plain,
        };
        match span {
            MetaSpan::Plain => i += 1,
            MetaSpan::Open => {
                out.push_str(&buf[plain_start..i]);
                return (out, i);
            }
            MetaSpan::Closed(end, replacement) => {
                out.push_str(&buf[plain_start..i]);
                out.push_str(&replacement);
                i = end;
                plain_start = end;
            }
        }
    }
    out.push_str(&buf[plain_start..]);
    (out, buf.len())
}

fn unterminated(buf: &str, last: bool) -> MetaSpan {
    if last { MetaSpan::Closed(buf.len(), String::new()) } else { MetaSpan::Open }
}

fn bracket_span(buf: &str, i: usize, last: bool) -> MetaSpan {
    let mut depth = 0usize;
    for (k, c) in buf[i..].char_indices() {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth > 0 {
                    continue;
                }
                let end = i + k + 1;
                if end == buf.len() && !last {
                    return MetaSpan::Open;
                }
                if buf[end..].starts_with('(') {
                    let label = scan_meta(&buf[i + 1..i + k], true).0;
                    return match buf[end..].find(')') {
                        Some(close) => MetaSpan::Closed(end + close + 1, label),
                        None if last => MetaSpan::Closed(buf.len(), label),
                        None => MetaSpan::Open,
                    };
                }
                return MetaSpan::Closed(end, String::new());
            }
            _ => {}
        }
    }
    if buf.len() - i > 1500 { MetaSpan::Closed(buf.len(), String::new()) } else { unterminated(buf, last) }
}

fn angle_span(buf: &str, i: usize, last: bool) -> MetaSpan {
    let rest = &buf[i..];
    match rest[1..].chars().next() {
        None => return if last { MetaSpan::Plain } else { MetaSpan::Open },
        Some(c) if c.is_ascii_alphabetic() || c == '/' || c == '|' => {}
        Some(_) => return MetaSpan::Plain,
    }
    let lower = rest.to_ascii_lowercase();
    if lower.len() < 6 && "<think".starts_with(lower.as_str()) && !last {
        return MetaSpan::Open;
    }
    if lower.starts_with("<think") {
        return match lower.find("</think") {
            Some(close) => match lower[close..].find('>') {
                Some(q) => MetaSpan::Closed(i + close + q + 1, String::new()),
                None => unterminated(buf, last),
            },
            None => unterminated(buf, last),
        };
    }
    match rest.find('>') {
        Some(p) if p <= 200 && !rest[1..p].contains('<') => MetaSpan::Closed(i + p + 1, String::new()),
        Some(_) => MetaSpan::Plain,
        None if !last && rest.len() <= 200 => MetaSpan::Open,
        None => MetaSpan::Plain,
    }
}

fn paren_span(buf: &str, i: usize, last: bool) -> MetaSpan {
    let rest = &buf[i + 1..];
    let trimmed = rest.trim_start();
    let lower = trimmed.to_lowercase();
    let word: String = lower.chars().take_while(|c| c.is_alphabetic()).collect();
    let complete = word.len() < lower.len();
    let url = ["https://", "http://", "www."];
    let candidates = || META_WORDS.iter().chain(META_COLON_WORDS).chain(&["stage"]);
    if !complete && !last {
        let partial_url = url.iter().any(|u| u.starts_with(lower.as_str()) || lower.starts_with(u));
        return if candidates().any(|m| m.starts_with(word.as_str())) || partial_url { MetaSpan::Open } else { MetaSpan::Plain };
    }
    let after = lower[word.len()..].trim_start();
    let meta = META_WORDS.contains(&word.as_str())
        || url.iter().any(|u| lower.starts_with(u))
        || lower.starts_with("stage direction")
        || lower.starts_with("tool call") && lower["tool call".len()..].trim_start().starts_with(':')
        || META_COLON_WORDS.contains(&word.as_str()) && after.starts_with(':');
    if !meta {
        let waiting = !last && META_COLON_WORDS.contains(&word.as_str()) && after.is_empty();
        return if waiting { MetaSpan::Open } else { MetaSpan::Plain };
    }
    let mut depth = 0usize;
    for (k, c) in buf[i..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return MetaSpan::Closed(i + k + 1, String::new());
                }
            }
            _ => {}
        }
    }
    unterminated(buf, last)
}

fn star_span(buf: &str, i: usize, last: bool) -> MetaSpan {
    let rest = &buf[i..];
    if let Some(body) = rest.strip_prefix("**") {
        let line = body.find('\n');
        return match body.find("**") {
            Some(p) if line.is_none_or(|n| p < n) => MetaSpan::Closed(i + 2 + p + 2, body[..p].to_string()),
            _ if line.is_some() || body.len() > 240 || last => MetaSpan::Closed(i + 2, String::new()),
            _ => MetaSpan::Open,
        };
    }
    let body = &rest[1..];
    let prev_alnum = i > 0 && buf[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric());
    match body.chars().next() {
        None => return if last { MetaSpan::Closed(buf.len(), String::new()) } else { MetaSpan::Open },
        Some(c) if c.is_whitespace() || c == '*' => return MetaSpan::Plain,
        Some(_) if prev_alnum => return MetaSpan::Plain,
        Some(_) => {}
    }
    let line = body.find('\n');
    match body.find('*') {
        Some(p) if p <= 120 && line.is_none_or(|n| p < n) && !body[..p].ends_with(char::is_whitespace) => {
            let inner = body[..p].trim();
            let stage = inner.split_whitespace().next().is_some_and(|first| STAGE_VERBS.contains(&first.trim_end_matches(['.', ',', '…']).to_lowercase().as_str()));
            MetaSpan::Closed(i + 1 + p + 1, if stage { String::new() } else { inner.to_string() })
        }
        _ if line.is_some() || body.len() > 120 || last => MetaSpan::Closed(i + 1, String::new()),
        _ => MetaSpan::Open,
    }
}

fn fence_span(buf: &str, i: usize, last: bool) -> MetaSpan {
    let rest = &buf[i..];
    if let Some(body) = rest.strip_prefix("```") {
        return match body.find("```") {
            Some(p) => MetaSpan::Closed(i + 3 + p + 3, String::new()),
            None => unterminated(buf, last),
        };
    }
    if !last && "```".starts_with(rest) { MetaSpan::Open } else { MetaSpan::Plain }
}

fn json_span(buf: &str, i: usize, last: bool) -> MetaSpan {
    let after = buf[i + 1..].trim_start();
    match after.chars().next() {
        None => if last { MetaSpan::Plain } else { MetaSpan::Open },
        Some('}') => MetaSpan::Closed(buf.len() - after.len() + 1, String::new()),
        Some('"') => {
            let mut depth = 0usize;
            for (k, c) in buf[i..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            return MetaSpan::Closed(i + k + 1, String::new());
                        }
                    }
                    _ => {}
                }
            }
            unterminated(buf, last)
        }
        Some(_) => MetaSpan::Plain,
    }
}

fn url_span(buf: &str, i: usize, last: bool) -> MetaSpan {
    let rest = &buf[i..];
    let head: String = rest.chars().take(8).collect::<String>().to_ascii_lowercase();
    let prefixes = ["https://", "http://", "www."];
    if prefixes.iter().any(|p| head.starts_with(p)) {
        let stop = match rest.find(char::is_whitespace) {
            Some(stop) => stop,
            None if !last => return MetaSpan::Open,
            None => rest.len(),
        };
        let url = &rest[..stop];
        let core = url.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '"', '\'']);
        return MetaSpan::Closed(i + stop, url[core.len()..].to_string());
    }
    if !last && rest.len() < 8 && prefixes.iter().any(|p| p.starts_with(head.as_str())) { MetaSpan::Open } else { MetaSpan::Plain }
}

/// East Asian writing and its punctuation. The local model slips into Chinese in the middle of
/// an English sentence now and then ("Why was the math book sad?因为它没有封面"; silent session,
/// 2026-11-06): the voice cannot say it, and he answers in English.
fn east_asian(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11FF}' | '\u{2E80}'..='\u{2FDF}' | '\u{3000}'..='\u{31FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7FF}' | '\u{F900}'..='\u{FAFF}' | '\u{FE30}'..='\u{FE4F}' | '\u{FF00}'..='\u{FFEF}' | '\u{20000}'..='\u{3FFFF}')
}

/// Streaming form of [`sanitize_for_display_and_speech`] for LLM tokens split at any point.
#[derive(Default)]
pub struct MetaStreamFilter {
    held: String,
    pending_space: String,
    started: bool,
    /// The last thing that came was East Asian writing (it may go on in the next token).
    in_east_asian: bool,
    /// The reply's opening was read for a mood tag ("[warm] Good evening, Sir."), and the mood
    /// it named, until the voice takes it (`take_mood`).
    mood_read: bool,
    mood: Option<jai_voice_dsp::Mood>,
}

impl MetaStreamFilter {
    pub fn new() -> Self {
        Self::default()
    }

    /// The mood the reply opened with, once.
    pub fn take_mood(&mut self) -> Option<jai_voice_dsp::Mood> {
        self.mood.take()
    }

    pub fn push(&mut self, token: &str) -> String {
        let token = self.without_east_asian(token);
        self.held.push_str(&visible_spaces(&token));
        if !self.mood_read && !self.started {
            let head = self.held.trim_start();
            if !head.is_empty() && !head.starts_with('[') {
                // (The larger model leaves the brackets out at times: "calm You could …".)
                let word = head.split(char::is_whitespace).next().unwrap_or_default();
                let rest = head[word.len()..].trim_start();
                match jai_voice_dsp::Mood::NAMED.iter().copied().find(|(name, _)| name.starts_with(word)) {
                    Some(_) if rest.is_empty() => return String::new(),
                    Some((name, mood)) if name == word && rest.starts_with(char::is_uppercase) => {
                        self.mood = Some(mood);
                        self.held = rest.to_string();
                    }
                    _ => {}
                }
                self.mood_read = true;
            } else if let Some(end) = head.find(']') {
                (self.mood, self.mood_read) = (jai_voice_dsp::Mood::named(&head[1..end]), true);
            }
        }
        let (ready, consumed) = scan_meta(&self.held, false);
        self.held.drain(..consumed);
        self.emit(&ready)
    }

    /// One space for a run of it, however the tokens fall.
    fn without_east_asian<'a>(&mut self, token: &'a str) -> std::borrow::Cow<'a, str> {
        if !self.in_east_asian && !token.chars().any(east_asian) {
            return std::borrow::Cow::Borrowed(token);
        }
        let mut kept = String::with_capacity(token.len());
        for c in token.chars() {
            if east_asian(c) {
                if !self.in_east_asian {
                    kept.push(' ');
                }
                self.in_east_asian = true;
            } else if !(self.in_east_asian && c.is_whitespace()) {
                self.in_east_asian = false;
                kept.push(c);
            }
        }
        std::borrow::Cow::Owned(kept)
    }

    pub fn flush(&mut self) -> String {
        let held = std::mem::take(&mut self.held);
        let (ready, _) = scan_meta(&held, true);
        let out = self.emit(&ready.replace(']', ""));
        self.pending_space.clear();
        self.started = false;
        self.in_east_asian = false;
        out
    }

    fn emit(&mut self, text: &str) -> String {
        let body = text.trim();
        if body.is_empty() {
            self.pending_space.push_str(text);
            return String::new();
        }
        let lead = &text[..text.len() - text.trim_start().len()];
        let gap = format!("{}{lead}", self.pending_space);
        let mut out = String::new();
        if self.started && !body.starts_with(['.', ',', '!', '?', ';', ':']) {
            out.push_str(match gap.matches('\n').count() {
                0 if gap.is_empty() => "",
                0 => " ",
                1 => "\n",
                _ => "\n\n",
            });
        }
        out.push_str(body);
        self.pending_space = text[text.trim_end().len()..].to_string();
        self.started = true;
        out
    }
}

static UNITS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    [
        (r"\bJ\.A\.R\.V\.I\.S\.?", "JAI"),
        (r"\bJAI\b", "JAI"),
        (r"°\s?C\b", " degrees Celsius"),
        (r"°\s?F\b", " degrees Fahrenheit"),
        (r"°", " degrees"),
        (r"(\d)\s?GB\b", "$1 gigabytes"),
        (r"(\d)\s?MB\b", "$1 megabytes"),
        (r"(\d)\s?TB\b", "$1 terabytes"),
        (r"(\d)\s?GHz\b", "$1 gigahertz"),
        (r"(\d)\s?MHz\b", "$1 megahertz"),
        (r"(\d)\s?ms\b", "$1 milliseconds"),
        (r"(\d)\s?W\b", "$1 watts"),
        (r"\bVRAM\b", "V-RAM"),
        (r"\be\.g\.", "for example"),
        (r"\bi\.e\.", "that is"),
        (r"\betc\.", "et cetera"),
        (r"\bvs\b\.?", "versus"),
        (r"\bMr\.", "Mister"),
        (r"\bMrs\.", "Missus"),
        (r"\bMs\.", "Miz"),
        (r"\bDr\.", "Doctor"),
        (r"\bProf\.", "Professor"),
        (r"\bapprox\.", "approximately"),
        (r"\ba\.k\.a\.", "also known as"),
        (r"#(\d)", "number $1"),
        // The letter A on its own is read as the article: "eh".
        (r"\bA (P Is?|M)\b", "eh $1"),
        (r"\s&\s", " and "),
        (r"(\w)\s?\+\s?(\w)", "$1 plus $2"),
    ]
    .into_iter()
    .map(|(p, r)| (Regex::new(p).expect("valid unit regex"), r))
    .collect()
});

/// Units, abbreviations and acronyms → words eSpeak reads naturally. German words stay German
/// ("LK Mathematik", "Herr Müller", "Arme"): the phonemizer gives them German pronunciation in
/// the same voice, so nothing is translated or respelled here.
pub fn normalize_for_speech(text: &str) -> String {
    // Names, acronyms, times, paths and identifiers first (the pronunciation lexicon).
    let mut s = crate::pronunciation_lexicon::PronunciationLexicon::normalize_for_speech(&strip_markdown(text));
    for (re, rep) in UNITS.iter() {
        s = re.replace_all(&s, *rep).into_owned();
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn word_count(s: &str) -> usize {
    s.split_whitespace().filter(|w| w.chars().any(|c| c.is_alphanumeric())).count()
}

/// Streams LLM tokens into speakable clauses.
///
/// * The first clause leaves as soon as it is a complete short sentence ("Certainly, Sir." —
///   usually a pre-rendered phrase, so it plays with no synthesis at all) or four words ending
///   at a comma, and is cut at a natural breath (before a conjunction, else before an article
///   or preposition) once it runs to eight words without punctuation: a short first clause
///   synthesises in a fraction of the time, so speech starts while the model is still writing.
/// * The second clause needs four words at sentence punctuation (twelve at a comma, cut at
///   twenty-four); it is synthesised while the first one plays.
/// * Later clauses are whole sentences of eight words or more (short ones go with the next): a
///   comma splits only a run-on of twenty-four. Kokoro's melody spans what it is given, and a
///   sentence cut at its commas came out as a row of finished little sentences.
/// * The vocative never splits off ("Let me check, | Sir." sounds choppy).
/// * Fenced code blocks and meta spans are dropped; numbers (3.5, 12:30, 1,000), acronyms,
///   common abbreviations and open brackets never split.
#[derive(Default)]
pub struct ClauseSplitter {
    raw: String,
    buf: String,
    in_code: bool,
    emitted: usize,
    /// A complete text: cut at the ends of its sentences only.
    whole: bool,
}

impl ClauseSplitter {
    pub fn new() -> Self {
        Self::default()
    }

    /// For complete sentences (acknowledgements, fast-path replies): split at the ends of
    /// sentences only (a one-word one goes with the next), so a reply keeps its melody and a
    /// short one stays one natural (and cacheable) clause.
    pub fn for_text() -> Self {
        Self { whole: true, ..Self::default() }
    }

    pub fn push(&mut self, token: &str) -> Vec<String> {
        self.raw.push_str(token);
        let mut boundary_from_code = false;
        loop {
            if self.in_code {
                match self.raw.find("```") {
                    Some(end) => {
                        self.raw.drain(..end + 3);
                        self.in_code = false;
                    }
                    None => {
                        let keep = self.raw.chars().rev().take_while(|c| *c == '`').count().min(2);
                        let cut = self.raw.len() - keep;
                        self.raw.drain(..cut);
                        break;
                    }
                }
            } else if let Some(start) = self.raw.find("```") {
                let before: String = self.raw[..start].to_string();
                self.buf.push_str(&before);
                self.raw.drain(..start + 3);
                self.in_code = true;
                boundary_from_code = true;
            } else {
                let keep = self.raw.chars().rev().take_while(|c| *c == '`').count().min(2);
                let cut = self.raw.len() - keep;
                let moved: String = self.raw[..cut].to_string();
                self.buf.push_str(&moved);
                self.raw.drain(..cut);
                break;
            }
        }
        let mut out = self.drain_clauses();
        if boundary_from_code {
            if let Some(rest) = self.take_buffer() {
                out.push(rest);
            }
        }
        out
    }

    pub fn flush(&mut self) -> Option<String> {
        if !self.in_code {
            let rest = std::mem::take(&mut self.raw);
            self.buf.push_str(&rest);
        }
        self.raw.clear();
        self.in_code = false;
        self.take_buffer()
    }

    fn take_buffer(&mut self) -> Option<String> {
        let text = std::mem::take(&mut self.buf);
        let clean = strip_markdown(&sanitize_for_display_and_speech(&text));
        if clean.chars().any(|c| c.is_alphanumeric()) {
            self.emitted += 1;
            Some(clean)
        } else {
            None
        }
    }

    fn drain_clauses(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        while let Some(end) = self.find_boundary() {
            let clause: String = self.buf[..end].to_string();
            self.buf.drain(..end);
            let clean = strip_markdown(&sanitize_for_display_and_speech(&clause));
            if clean.chars().any(|c| c.is_alphanumeric()) {
                self.emitted += 1;
                out.push(clean);
            }
        }
        out
    }

    fn find_boundary(&self) -> Option<usize> {
        let buf = &self.buf;
        let chars: Vec<(usize, char)> = buf.char_indices().collect();
        let mut open = 0usize;
        let mut last_closed_space = None;
        for (k, &(i, c)) in chars.iter().enumerate() {
            let next_char = chars.get(k + 1).map(|&(_, n)| n);
            match c {
                '[' | '(' => open += 1,
                '<' if next_char.is_some_and(|n| n.is_ascii_alphabetic() || n == '/' || n == '|') => open += 1,
                ']' | ')' | '>' => open = open.saturating_sub(1),
                _ => {}
            }
            if open == 0 && c.is_whitespace() && i < 380 {
                last_closed_space = Some(i + 1);
            }
            let strong = matches!(c, '.' | '!' | '?' | '…') || (!self.whole && matches!(c, ';' | ':'));
            let weak = c == ',' && !self.whole;
            if (!strong && !weak) || open > 0 {
                continue;
            }
            let next = next_char;
            let prev = if k > 0 { Some(chars[k - 1].1) } else { None };
            if c != '\n' && c != '—' && c != '–' {
                match next {
                    None => return None, // need look-ahead (decimal point? abbreviation?)
                    Some(n) if !(n.is_whitespace() || matches!(n, '"' | '\'' | ')' | '”' | '’')) => continue,
                    _ => {}
                }
            }
            if matches!(c, '.' | ',' | ':') && prev.is_some_and(|p| p.is_ascii_digit()) && next.is_some_and(|n| n.is_ascii_digit()) {
                continue;
            }
            if c == '.' {
                let word: String = buf[..i]
                    .rsplit(|ch: char| ch.is_whitespace())
                    .next()
                    .unwrap_or("")
                    .to_lowercase();
                let abbreviations = ["mr", "mrs", "ms", "dr", "st", "vs", "etc", "e.g", "i.e", "approx", "no", "nr", "ca", "z.b", "bzw"];
                let is_acronym = word.len() >= 2 && word.split('.').all(|p| p.chars().count() <= 1);
                if abbreviations.contains(&word.as_str()) || is_acronym {
                    continue;
                }
                // "Am 21. November", "in der 3. Stunde": a German number in its order, no end.
                if (1..=2).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_digit()) {
                    let ordered = [
                        "januar", "jänner", "februar", "märz", "april", "mai", "juni", "juli", "august", "september", "oktober", "november", "dezember", "stunde", "klasse",
                        "platz", "jahrhundert", "geburtstag", "advent",
                    ];
                    let after = buf[i + 1..].trim_start();
                    let noun: String = after.chars().take_while(|ch| ch.is_alphabetic()).collect::<String>().to_lowercase();
                    if after.len() > noun.len() && ordered.contains(&noun.as_str()) {
                        continue;
                    }
                    if after.chars().all(char::is_alphabetic) && ordered.iter().any(|o| o.starts_with(&noun)) {
                        return None; // the word is still being written
                    }
                }
            }
            let end = i + c.len_utf8();
            if weak {
                // Never split off a trailing vocative: "Let me check, | Sir." sounds choppy.
                let after = buf[end..].trim_start().to_lowercase();
                if after.is_empty() || "sir".starts_with(after.as_str()) {
                    return None; // wait for the next token
                }
                if after.starts_with("sir") && !after[3..].starts_with(|ch: char| ch.is_alphanumeric()) {
                    continue;
                }
            }
            let words = word_count(&buf[..end]);
            let enough = match (self.emitted, strong) {
                _ if self.whole => words >= 2,
                (0, true) => words >= 2,
                (0, false) => words >= 4,
                (1, true) => words >= 4,
                (1, false) => words >= 12,
                (_, true) => words >= 8,
                (_, false) => words >= 24,
            };
            if enough {
                return Some(end);
            }
        }
        // The first clauses must not wait for a long sentence to end: cut at a word boundary.
        let cap = match self.emitted {
            _ if self.whole => None,
            0 => Some((8, 4, true)),
            1 => Some((24, 6, false)),
            _ => None,
        };
        if let Some(cut) = cap.and_then(|(cap, min, soft)| self.early_cut(cap, min, soft)) {
            return Some(cut);
        }
        // Run-on sentence without punctuation: split at a word boundary outside brackets.
        let buf = &self.buf;
        if buf.chars().count() > 420 && word_count(buf) >= 40 {
            if last_closed_space.is_some() {
                return last_closed_space;
            }
            let cut = buf.char_indices().nth(380).map(|(i, _)| i).unwrap_or(buf.len());
            return buf[..cut].rfind(char::is_whitespace).map(|i| i + 1);
        }
        None
    }

    /// A cut once `cap` complete words outside brackets are in, keeping at least `min` words:
    /// before the last conjunction (where a speaker breathes), else — with `soft` — before the
    /// last article or preposition ("… the audio devices panel | the skills panel"), else right
    /// after the cap-th word.
    fn early_cut(&self, cap: usize, min: usize, soft: bool) -> Option<usize> {
        const BREATH: &[&str] = &["and", "but", "so", "because", "which", "while", "then", "or", "when", "where", "although", "und", "aber", "weil"];
        const SOFT: &[&str] = &["the", "a", "an", "for", "to", "with", "in", "on", "at", "from", "into", "about", "der", "die", "das", "mit", "für", "auf", "im"];
        let buf = &self.buf;
        // (start, end) of every complete word: one that whitespace follows, outside brackets.
        let mut words: Vec<(usize, usize)> = Vec::new();
        let mut open = 0usize;
        let mut start: Option<usize> = None;
        for (i, c) in buf.char_indices() {
            match c {
                '[' | '(' => open += 1,
                ']' | ')' => open = open.saturating_sub(1),
                _ => {}
            }
            if c.is_whitespace() {
                if let Some(s) = start.take() {
                    if open == 0 && buf[s..i].chars().any(char::is_alphanumeric) {
                        words.push((s, i));
                    }
                }
            } else if start.is_none() {
                start = Some(i);
            }
        }
        if words.len() < cap || open > 0 {
            return None;
        }
        let word = |k: usize| buf[words[k].0..words[k].1].trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        let breath = (min..cap)
            .rev()
            .find(|&k| BREATH.contains(&word(k).as_str()))
            // "… maths | and then you have …": before the first of adjacent conjunctions.
            .map(|mut k| {
                while k > min && BREATH.contains(&word(k - 1).as_str()) {
                    k -= 1;
                }
                k
            })
            .or_else(|| if soft { (min..cap).rev().find(|&k| SOFT.contains(&word(k).as_str())) } else { None });
        Some(match breath {
            Some(k) => words[k].0,
            None => {
                let end = words[cap - 1].1;
                end + buf[end..].chars().next().map(char::len_utf8).unwrap_or(0)
            }
        })
    }
}

// ---------------------------------------------------------------------------------------------
// Kokoro-ONNX engine
// ---------------------------------------------------------------------------------------------

/// Whose manner of speaking colours his in a lively mood and in a weighty one
/// (`jai_voice_dsp::Mood::colour`): of all the model's voices, measured on his own timbre, the
/// one whose melody swings widest without leaving his pitch, and the British one that speaks
/// most level.
pub const LIVELY_VOICE: &str = "am_fenrir";
pub const LEVEL_VOICE: &str = "bm_lewis";

/// The tensors Kokoro v1.0's graph is cut at (`onnx_cut`): how many frames each token lasts (as
/// the model would round it, and rounded), the two hidden tracks that read the text for the
/// melody and for the sound, and the pitch and the energy, two values to the frame.
const DUR: &str = "/encoder/Div_output_0";
const DUR_INT: &str = "/encoder/Cast_output_0";
const D_T: &str = "/encoder/Transpose_output_0";
const T_EN: &str = "/encoder/text_encoder/Transpose_2_output_0";
const F0: &str = "/encoder/Reshape_output_0";
const ENERGY: &str = "/encoder/Reshape_1_output_0";

/// Kokoro's graph: in the three stages it is cut into where it is the export those tensors are
/// named in (the text and how long each sound lasts; the pitch and the energy over those
/// lengths; the sound), so that his delivery is set between them (`prosody`); in one piece
/// otherwise (v0.19, a quantised export), which then speaks with the model's own melody alone.
enum Model {
    Whole(Session),
    Staged { front: Session, melody: Session, decoder: Session },
}

impl Model {
    /// Kokoro cut into the three stages, None where it is another export (`onnx_cut::cut`) or a
    /// stage would not load.
    fn staged(path: &Path, cpu: bool, session: &dyn Fn(&[u8], bool) -> Result<Session, String>) -> Option<Model> {
        use crate::onnx_cut::{cut, F32, I64};
        let mut bytes = std::fs::read(path).ok()?;
        // Release each cut's weights once its session owns them. The original can go
        // before the decoder allocates its own copy.
        let load = |stage: Vec<u8>| session(&stage, false).inspect_err(|e| warn!("[TTS] Kokoro stage failed ({e}); it speaks in one piece.")).ok();
        let front = load(cut(&bytes, &[], &[(DUR, F32), (D_T, F32), (T_EN, F32)])?)?;
        let melody = load(cut(&bytes, &[(D_T, F32), (DUR_INT, I64)], &[(F0, F32), (ENERGY, F32)])?)?;
        let feed = [(T_EN, F32), (DUR_INT, I64), (F0, F32), (ENERGY, F32)];
        if cpu {
            if let Some(graph) = crate::voice_block::decoder(&bytes, &feed) {
                drop(bytes);
                match session(&graph, true) {
                    Ok(decoder) => return Some(Model::Staged { front, melody, decoder }),
                    Err(e) => tracing::debug!("[TTS] Using the ordinary decoder ({e})"),
                }
                drop(graph);
                bytes = std::fs::read(path).ok()?;
            }
        }
        let decoder = cut(&bytes, &feed, &[("audio", F32)])?;
        drop(bytes);
        Some(Model::Staged { front, melody, decoder: load(decoder)? })
    }
}

pub struct Kokoro {
    model: Model,
    vocab: HashMap<char, i64>,
    /// v0.19 learned eSpeak's two-letter spellings, not v1.0's single letters (misaki).
    legacy: bool,
    voices: HashMap<String, Arc<Vec<f32>>>,
    models_dir: PathBuf,
    archive: PathBuf,
    personal: Option<Box<crate::private_voice::Voice>>,
}

impl Kokoro {
    fn live(cfg: &JaiConfig) -> Result<Self, String> {
        std::thread::scope(|scope| {
            let profile = scope.spawn(|| crate::private_voice::Voice::load(cfg));
            let mut k = Self::load(cfg)?;
            k.personal = profile.join().unwrap_or_default();
            Ok(k)
        })
    }

    pub fn load(cfg: &JaiConfig) -> Result<Self, String> {
        let path = Path::new(&cfg.kokoro_model_path);
        let env = crate::config::ort_env().map_err(|e| e.to_string())?;
        let device = std::cell::Cell::new("CPU");
        let threads = cfg.tts_thread_count();
        let short_spin = cfg.tts_threads == 0 && threads == 12 && crate::config::physical_cores() == 8;
        // A session of the model's file, or of a stage cut from it.
        let session = |stage: Option<&[u8]>, fused: bool| -> Result<Session, String> {
            // On the 8-core/16-thread machine the fused decoder with six workers
            // finished sooner than twelve used to and left more time for the game.
            let workers = if fused && short_spin { 6 } else { threads };
            let mut builder = Session::builder(env)
                .map_err(|e| e.to_string())?
                .with_optimization_level(ort::session::builder::GraphOptimizationLevel::Level3)
                .unwrap_or_else(|e| e.recover())
                .with_intra_threads(workers)
                .unwrap_or_else(|e| e.recover())
                // Once a run finishes, a stage has no work until the next clause.
                .with_config_entry("session.force_spinning_stop", "1")
                .unwrap_or_else(|e| e.recover());
            #[cfg(windows)]
            if cfg.tts_gpu {
                use ort::ep::directml::{DirectML, PerformancePreference};
                let dml = DirectML::default()
                    .with_performance_preference(PerformancePreference::HighPerformance)
                    .build()
                    .error_on_failure();
                builder = match builder.with_execution_providers([dml]) {
                    Ok(b) => {
                        device.set("GPU (DirectML)");
                        // DirectML requires memory patterns off.
                        b.with_memory_pattern(false).unwrap_or_else(|e| e.recover())
                    }
                    Err(e) => {
                        warn!("[TTS] DirectML unavailable ({e}); Kokoro runs on the CPU.");
                        e.recover()
                    }
                };
            }
            if device.get() == "CPU" {
                if fused {
                    let domain = crate::voice_block::domain().map_err(|e| e.to_string())?;
                    builder = builder.with_operators(domain).map_err(|e| e.to_string())?;
                }
                // Keep all workers for the next operator, but let them sleep
                // after 50 us on the measured 8-core / 16-thread setup.
                if short_spin {
                    builder = builder
                        .with_config_entry("session.intra_op.spin_duration_us", "50")
                        .unwrap_or_else(|e| e.recover())
                        .with_config_entry("session.intra_op.spin_backoff_max", "4")
                        .unwrap_or_else(|e| e.recover());
                }
                builder = crate::config::lean(builder);
            }
            let loaded = match stage {
                Some(bytes) => builder.commit_from_memory(bytes),
                None => builder.commit_from_file(path),
            }
            .map_err(|e| format!("{}: {e}", path.display()))?;
            if fused {
                info!("[TTS] Fused voice decoder ({workers} CPU threads)");
            }
            Ok(loaded)
        };
        let legacy = !crate::models::is_kokoro_v1(&cfg.kokoro_model_path);
        let cpu = !cfg!(windows) || !cfg.tts_gpu;
        let staged = if legacy { None } else { Model::staged(path, cpu, &|stage, fused| session(Some(stage), fused)) };
        let model = match staged {
            Some(model) => model,
            None => Model::Whole(session(None, false)?),
        };
        let models_dir = path.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("models"));
        let vocab = load_vocab(&models_dir.join("kokoro_config.json"));
        info!(
            "[TTS] Kokoro loaded from {} on {} ({} CPU threads, vocab {} symbols, {})",
            path.display(),
            device.get(),
            threads,
            vocab.len(),
            if matches!(model, Model::Staged { .. }) { "in three stages" } else { "in one piece" }
        );
        Ok(Self {
            model,
            vocab,
            legacy,
            voices: HashMap::new(),
            models_dir,
            archive: PathBuf::from(&cfg.kokoro_voices_archive_path),
            personal: None,
        })
    }

    /// Voice style table `[rows, 256]`: `models/<voice>.bin` (raw f32) or extracted on demand
    /// from the kokoro-onnx v0.19 `voices.bin` archive (and cached as `.bin`).
    pub fn voice(&mut self, name: &str) -> Result<Arc<Vec<f32>>, String> {
        if let Some(v) = self.voices.get(name) {
            return Ok(Arc::clone(v));
        }
        if name == JAI_VOICE {
            // The blend calibrated against the reference clip (`--voice-calibrate`), else the stock one.
            let blend = crate::fish_zero_shot_tts::calibrated_blend().unwrap_or_else(|| JAI_VOICE_BLEND.to_string());
            if blend != JAI_VOICE_BLEND {
                info!("[TTS] {JAI_VOICE} uses the calibrated blend {blend}");
            }
            let mix = self.voice(&blend)?;
            self.voices.insert(name.to_string(), Arc::clone(&mix));
            return Ok(mix);
        }
        if name.contains(['+', ',', ':']) {
            let mut loaded = Vec::new();
            for (component, weight) in voice_components(name) {
                match self.voice(&component) {
                    Ok(table) => loaded.push((table, weight)),
                    Err(e) => warn!("[TTS] Voice '{component}' of the blend '{name}' unavailable: {e}"),
                }
            }
            let rows = loaded.iter().map(|(t, _)| t.len() / STYLE_DIM).min().unwrap_or(0);
            if rows == 0 {
                return Err(format!("no voice of the blend '{name}' could be loaded"));
            }
            let total: f32 = loaded.iter().map(|(_, w)| w).sum();
            let mut mix = vec![0.0f32; rows * STYLE_DIM];
            for (table, weight) in &loaded {
                let share = weight / total;
                mix.iter_mut().zip(table.iter()).for_each(|(m, v)| *m += v * share);
            }
            let mix = Arc::new(mix);
            self.voices.insert(name.to_string(), Arc::clone(&mix));
            return Ok(mix);
        }
        let raw_path = crate::models::voice_cache_path(&self.models_dir, &self.archive, name);
        if let Some(dir) = raw_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let table = match std::fs::read(&raw_path) {
            Ok(bytes) if bytes.len() >= STYLE_DIM * 4 && bytes.len() % (STYLE_DIM * 4) == 0 => bytes_to_f32(&bytes),
            _ => {
                let table = crate::models::extract_voice(&self.archive, name)?;
                let bytes: Vec<u8> = table.iter().flat_map(|f| f.to_le_bytes()).collect();
                if let Err(e) = std::fs::write(&raw_path, bytes) {
                    warn!("[TTS] Could not cache voice {name}: {e}");
                }
                table
            }
        };
        let table = Arc::new(table);
        self.voices.insert(name.to_string(), Arc::clone(&table));
        Ok(table)
    }

    pub fn available_voices(&self) -> Vec<String> {
        let mut voices = crate::models::list_voices(&self.archive).unwrap_or_default();
        // Cached tables of this model version only (another version's tables would not fit).
        let cache_dir = crate::models::voice_cache_path(&self.models_dir, &self.archive, "x").parent().map(Path::to_path_buf).unwrap_or_else(|| self.models_dir.clone());
        if let Ok(entries) = std::fs::read_dir(&cache_dir) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if let Some(stem) = name.strip_suffix(".bin") {
                    let stem = stem.to_string();
                    let looks_like_voice = stem.len() > 3 && stem.as_bytes().get(2) == Some(&b'_');
                    if looks_like_voice && !voices.contains(&stem) {
                        voices.push(stem);
                    }
                }
            }
        }
        voices.sort();
        voices.insert(0, JAI_VOICE.to_string());
        voices
    }

    /// A line said plainly: 24 kHz sound.
    pub fn synthesize(&mut self, ipa: &str, voice: &str, speed: f32) -> Result<Vec<f32>, String> {
        self.speak(ipa, voice, speed, jai_voice_dsp::Mood::PLAIN, &[]).map(|(audio, ..)| audio)
    }

    /// A line of his song on its notes (`sing`): 24 kHz sound, as long as the line is.
    pub fn sing(&mut self, ipa: &str, voice: &str, line: &crate::sing::Line) -> Result<Vec<f32>, String> {
        if !matches!(self.model, Model::Staged { .. }) {
            return Err("a voice in one piece can only speak".into());
        }
        self.utter(ipa, voice, 1.0, jai_voice_dsp::Mood::PLAIN, &[], Some(line)).map(|(audio, ..)| audio)
    }

    /// A clause said in its mood, leaning on the words of `lean` (each one's phonemes as said
    /// alone, in the clause's order): 24 kHz sound, where in it those words lie, for the level
    /// they get once the clause is mastered (`finish_clause_audio`), and where his last sound
    /// ends when the mood tints his manner (else 0). The mood's tempo is in `speed` already. A
    /// model in one piece says it with its own melody and leans on nothing.
    pub fn speak(&mut self, ipa: &str, voice: &str, speed: f32, mood: jai_voice_dsp::Mood, lean: &[String]) -> Result<(Vec<f32>, Vec<(usize, usize)>, usize), String> {
        self.utter(ipa, voice, speed, mood, lean, None)
    }

    fn utter(&mut self, ipa: &str, voice: &str, speed: f32, mood: jai_voice_dsp::Mood, lean: &[String], sung: Option<&crate::sing::Line>) -> Result<(Vec<f32>, Vec<(usize, usize)>, usize), String> {
        use crate::prosody;
        let ipa = if self.legacy { crate::phonemizer::unmerge(ipa) } else { ipa.to_string() };
        let mut said: Vec<char> = ipa.chars().filter(|c| self.vocab.contains_key(c)).take(MAX_TOKENS).collect();
        if said.is_empty() {
            return Ok(Default::default());
        }
        let staged = matches!(self.model, Model::Staged { .. });
        // Where he leans, in tokens (the pad comes first): each word after the one before, and
        // its secondary stress made the main one where the sentence left it no other.
        let (mut stress, mut from) = (Vec::new(), 0);
        for word in lean.iter().filter(|_| staged) {
            let Some((a, b)) = prosody::find(&said, &word.chars().collect::<Vec<_>>(), from) else { continue };
            if !said[a..b].contains(&'ˈ') {
                if let Some(mark) = said[a..b].iter_mut().find(|c| **c == 'ˌ') {
                    *mark = 'ˈ';
                }
            }
            stress.push((a + 1, b + 1));
            from = b;
        }
        let style_table = self.voice(voice)?;
        let row = |table: &[f32]| said.len().min((table.len() / STYLE_DIM).saturating_sub(1)) * STYLE_DIM;
        let mut style = style_table[row(&style_table)..][..STYLE_DIM].to_vec();
        // The style's second half is how the voice speaks, its first what it sounds like: the
        // mood moves the second towards another speaker's and leaves his timbre alone.
        if staged && mood.colour != 0.0 {
            match self.voice(if mood.colour > 0.0 { LIVELY_VOICE } else { LEVEL_VOICE }) {
                Ok(other) if other.len() >= STYLE_DIM => {
                    let other = &other[row(&other)..][..STYLE_DIM];
                    for i in STYLE_DIM / 2..STYLE_DIM {
                        style[i] += mood.colour.abs() * (other[i] - style[i]);
                    }
                }
                _ => {}
            }
        }
        let tokens: Vec<i64> = std::iter::once(0).chain(said.iter().map(|c| self.vocab[c])).chain([0]).collect();
        let n = tokens.len();
        let style = || Tensor::from_array(([1usize, STYLE_DIM], style.clone()));
        let mut run = || -> ort::Result<(Vec<f32>, Vec<(usize, usize)>, usize)> {
            let read = |value: &ort::value::DynValue| -> ort::Result<Vec<f32>> { Ok(value.try_extract_tensor::<f32>()?.1.to_vec()) };
            let text = ort::inputs!["tokens" => Tensor::from_array(([1usize, n], tokens.clone()))?, "style" => style()?, "speed" => Tensor::from_array(([1usize], vec![speed]))?];
            let (front, melody, decoder) = match &mut self.model {
                Model::Whole(session) => return Ok((read(&session.run(text)?[0])?, Vec::new(), 0)),
                Model::Staged { front, melody, decoder } => (front, melody, decoder),
            };
            let (mut dur, for_melody, for_sound) = {
                let out = front.run(text)?;
                (read(&out[DUR])?, read(&out[D_T])?, read(&out[T_EN])?)
            };
            // (The tokens as said, pads and all: what `prosody` reads beside the lengths.)
            let said: Vec<char> = std::iter::once(' ').chain(said.iter().copied()).chain([' ']).collect();
            let frames = match sung {
                Some(line) => line.frames(&dur, &said),
                None => {
                    prosody::timing(&mut dur, &said, &stress, mood.pause);
                    prosody::frames(&dur)
                }
            };
            let lengths = || Tensor::from_array(([1usize, n], frames.clone()));
            let (mut pitch, mut energy) = {
                let out = melody.run(ort::inputs![D_T => Tensor::from_array(([1usize, for_melody.len() / n, n], for_melody))?, DUR_INT => lengths()?, "style" => style()?])?;
                (read(&out[F0])?, read(&out[ENERGY])?)
            };
            match sung {
                Some(line) => line.voice(&mut pitch, &mut energy, &frames, &said),
                None => {
                    prosody::melody(&mut pitch, mood.pitch_st, mood.range);
                    prosody::lean(&mut pitch, &mut energy, &frames, &said, &stress, mood.range);
                }
            }
            let (pitches, energies) = (pitch.len(), energy.len());
            let out = decoder.run(ort::inputs![
                T_EN => Tensor::from_array(([1usize, for_sound.len() / n, n], for_sound))?,
                DUR_INT => lengths()?,
                F0 => Tensor::from_array(([1usize, pitches], pitch))?,
                ENERGY => Tensor::from_array(([1usize, energies], energy))?,
                "style" => style()?
            ])?;
            // (A tinted manner trails off more quietly than his own: the silence trim took the end
            // of his last word for silence, and every pause came out a quarter of a second short.)
            let end = said.iter().rposition(|c| c.is_alphabetic()).filter(|_| mood.colour != 0.0).map_or(0, |last| prosody::span(&frames, (0, last + 1), prosody::FRAME).1);
            Ok((read(&out[0])?, stress.iter().map(|word| prosody::span(&frames, *word, prosody::FRAME)).collect(), end))
        };
        run().map_err(|e| e.to_string())
    }
}

/// "bm_george:0.45+bm_fable:0.35+bm_lewis:0.2" or "bm_george,bm_lewis" (equal weights) →
/// (voice, weight) pairs; malformed or non-positive parts are ignored.
fn voice_components(name: &str) -> Vec<(String, f32)> {
    name.split(['+', ','])
        .filter_map(|part| {
            let part = part.trim();
            let (voice, weight) = match part.split_once(':') {
                Some((voice, weight)) => (voice.trim(), weight.trim().parse::<f32>().ok()?),
                None => (part, 1.0),
            };
            (!voice.is_empty() && weight.is_finite() && weight > 0.0).then(|| (voice.to_string(), weight))
        })
        .collect()
}

fn bytes_to_f32(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

fn load_vocab(config_path: &Path) -> HashMap<char, i64> {
    let parsed = std::fs::read_to_string(config_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.get("vocab").and_then(|m| m.as_object().cloned()));
    if let Some(map) = parsed {
        let vocab: HashMap<char, i64> = map
            .iter()
            .filter_map(|(k, v)| {
                let mut chars = k.chars();
                let c = chars.next()?;
                chars.next().is_none().then_some((c, v.as_i64()?))
            })
            .collect();
        if vocab.len() > 100 {
            return vocab;
        }
    }
    warn!("[TTS] kokoro_config.json vocab unavailable; using the built-in table.");
    builtin_vocab()
}

fn builtin_vocab() -> HashMap<char, i64> {
    const TABLE: &str = ";:,.!?—…\"()“” \u{303}ʣʥʦʨᵝ\u{AB67}AIOQSTWYᵊabcdefhijklmnopqrstuvwxyzɑɐɒæβɔɕçɖðʤəɚɛɜɟɡɥɨɪʝɯɰŋɳɲɴøɸθœɹɾɻʁɽʂʃʈʧʊʋʌɣɤχʎʒʔˈˌːʰʲ↓→↗↘ᵻ";
    const IDS: &[i64] = &[
        1, 2, 3, 4, 5, 6, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 31, 33, 35, 36, 39,
        41, 42, 43, 44, 45, 46, 47, 48, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67,
        68, 69, 70, 71, 72, 75, 76, 77, 78, 80, 81, 82, 83, 85, 86, 87, 90, 92, 99, 101, 102, 103, 110, 111, 112,
        113, 114, 115, 116, 118, 119, 120, 123, 125, 126, 128, 129, 130, 131, 132, 133, 135, 136, 138, 139, 140,
        142, 143, 147, 148, 156, 157, 158, 162, 164, 169, 171, 172, 173, 177,
    ];
    TABLE.chars().zip(IDS.iter().copied()).collect()
}

/// The pause after a clause, as a speaker leaves it: 120 ms after the film's quick beats
/// ("Checking.", "On it, Sir."), 150 ms at a comma, longer between sentences (a question waits
/// longest, an ellipsis trails), 40 ms where a long sentence was cut without punctuation. Some
/// 55 ms more are heard, the fall of the one clause and the start of the next. These are for a
/// line of some 45 letters: a short one takes less breath and a long one more, so no two sound alike.
fn breath_ms(text: &str) -> usize {
    if let Some(ms) = jai_voice_dsp::breath_cue_ms(text) {
        return ms;
    }
    let pause = match text.trim_end().trim_end_matches(['"', '\'', ')', '”']).chars().last() {
        Some('.') => 350.0,
        Some('!') => 330.0,
        Some('?') => 400.0,
        Some('…') => 500.0,
        Some(';' | ':') => 220.0,
        Some('—' | '–') => 200.0,
        Some(',') => 150.0,
        _ => 40.0,
    };
    (pause * (0.72 + text.chars().count() as f32 / 160.0).clamp(0.78, 1.25)) as usize
}

/// Trims silence, runs the film mastering chain (`jai_voice_dsp::master`: 24 kHz → 48 kHz with
/// the pitch lock and the mood's level, the studio EQ and de-esser, the compressor and limiter),
/// gives the words he leans on their level (`lean`: where they lie in `audio`; after the
/// compressor, which would take half of it back), fades in over 6 ms (a consonant keeps its
/// attack) and out over 25 ms, and appends the clause's pause, as long as the mood takes it.
/// `said`: where his last sound ends, when the synthesis knows that (`Kokoro::speak`); nothing
/// before it is trimmed as silence. Returns `jai_voice_dsp::MASTER_RATE` audio.
pub(crate) fn finish_clause_audio(audio: Vec<f32>, text: &str, mood: jai_voice_dsp::Mood, lean: &[(usize, usize)], said: usize) -> Vec<f32> {
    finish_voice(audio, text, mood, lean, said, None)
}

fn finish_voice(mut audio: Vec<f32>, text: &str, mood: jai_voice_dsp::Mood, lean: &[(usize, usize)], said: usize, mix: Option<jai_voice_dsp::PrivateMix>) -> Vec<f32> {
    let thresh = 0.003;
    let first = audio.iter().position(|s| s.abs() > thresh).unwrap_or(0);
    let last = audio.iter().rposition(|s| s.abs() > thresh).unwrap_or(audio.len().saturating_sub(1));
    let start = first.saturating_sub(360); // keep 15 ms attack
    let end = (last.max(said) + 960).min(audio.len()); // keep 40 ms decay
    if start < end {
        audio = audio[start..end].to_vec();
    }
    let trimmed = audio.len().max(1) as f32;
    let mut audio = if let Some(mix) = mix {
        jai_voice_dsp::master_private(&audio, KOKORO_RATE, mood, mix)
    } else {
        jai_voice_dsp::master(&audio, KOKORO_RATE, jai_voice_dsp::is_question(text), mood)
    };
    let rate = jai_voice_dsp::MASTER_RATE as usize;
    // (Where a place lies now: the trim took `start`, the mastering doubled the rate and stretched.)
    let stretch = audio.len() as f32 / trimmed;
    let now = |at: usize| (at.saturating_sub(start) as f32 * stretch) as usize;
    // His end once more, now by 5 ms of sound: to the trim above the model's rumble, which the
    // mastering takes out, and a tick of three samples were sound, a quarter of a second of it. (At
    // the level he is mastered to, such a tick has -55 dB and the softest last "p" -49.)
    if let Some(k) = audio.chunks(rate / 200).rposition(|w| dsp::rms(w) > 0.0025) {
        audio.truncate(((k + 1) * rate / 200).max(now(said)) + rate / 25);
    }
    if !lean.is_empty() {
        let spans: Vec<(usize, usize)> = lean.iter().map(|(from, to)| (now(*from), now(*to))).collect();
        crate::prosody::swell(&mut audio, &spans, crate::prosody::STRESS_DB, rate * 30 / 1000);
        audio.iter_mut().for_each(|s| *s = jai_voice_dsp::limit(*s));
    }
    let fade = (rate * jai_voice_dsp::CROSSFADE_MS / 1000).min(audio.len() / 4);
    let attack = (rate * 6 / 1000).min(fade);
    for (i, s) in audio.iter_mut().take(attack).enumerate() {
        *s *= raised_cosine(i, attack);
    }
    for (i, s) in audio.iter_mut().rev().take(fade).enumerate() {
        *s *= raised_cosine(i, fade);
    }
    audio.extend(std::iter::repeat_n(0.0, (rate as f32 * breath_ms(text) as f32 * mood.pause / 1000.0) as usize));
    audio
}

/// RIFF/WAVE, PCM 16-bit mono: the 44-byte header and the samples.
pub(crate) fn wav_i16(pcm: &[f32], rate: u32) -> Vec<u8> {
    let data = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + pcm.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    out.extend(pcm.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()));
    out
}

fn raised_cosine(index: usize, length: usize) -> f32 {
    let t = index as f32 / length.saturating_sub(1).max(1) as f32;
    0.5 - 0.5 * (std::f32::consts::PI * t.clamp(0.0, 1.0)).cos()
}

/// Four-point cubic Hermite interpolation retains waveform curvature when converting the
/// model's 24 kHz PCM to 44.1/48/96 kHz. Lower device rates use the existing anti-alias FIR.
fn resample_voice(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if input.is_empty() || from == 0 || to == 0 { return Vec::new(); }
    if from == to { return input.to_vec(); }
    if to < from { return dsp::resample(input, from, to); }
    let count = (input.len() as f64 * to as f64 / from as f64).round() as usize;
    let sample = |i: isize| input[i.clamp(0, input.len() as isize - 1) as usize];
    (0..count).map(|i| {
        let pos = i as f64 * from as f64 / to as f64;
        let k = pos.floor() as isize;
        let t = (pos - k as f64) as f32;
        let (a, b, c, d) = (sample(k - 1), sample(k), sample(k + 1), sample(k + 2));
        let c0 = b;
        let c1 = 0.5 * (c - a);
        let c2 = a - 2.5 * b + 2.0 * c - 0.5 * d;
        let c3 = 0.5 * (d - a) + 1.5 * (b - c);
        dsp::soft_clip(((c3 * t + c2) * t + c1) * t + c0)
    }).collect()
}

/// Keeps the final 25 ms outside the SPSC ring until the next clause arrives (stage 5 of the film
/// chain). Complementary
/// raised-cosine windows overlap actual consecutive PCM; ring memory is never rewritten while
/// cpal reads it. Generation/device changes discard the tail, so barge-in cannot leak old speech.
#[derive(Default)]
struct ClauseJoiner { tail: Vec<f32>, generation: u64, rate: u32 }

impl ClauseJoiner {
    fn push(&mut self, mut audio: Vec<f32>, generation: u64, rate: u32) -> Vec<f32> {
        if generation != self.generation || rate != self.rate { self.tail.clear(); }
        self.generation = generation;
        self.rate = rate;
        let overlap = (rate as usize * jai_voice_dsp::CROSSFADE_MS / 1000).max(1).min(audio.len());
        if self.tail.iter().all(|s| s.abs() < 1e-4) {
            // After a pause the next clause starts as it is: a fade from silence only took the
            // edge off its first consonant.
            audio.splice(..0, self.tail.drain(..));
        } else {
            let n = self.tail.len().min(overlap);
            let prefix = self.tail.len() - n;
            for (i, sample) in audio.iter_mut().take(n).enumerate() {
                let gain = raised_cosine(i, n);
                *sample = self.tail[prefix + i] * (1.0 - gain) + *sample * gain;
            }
            if prefix > 0 { audio.splice(..0, self.tail[..prefix].iter().copied()); }
        }
        let keep = overlap.min(audio.len());
        self.tail = audio.split_off(audio.len() - keep);
        audio
    }

    fn finish(&mut self, generation: u64) -> Vec<f32> {
        if generation != self.generation { return Vec::new(); }
        let mut tail = std::mem::take(&mut self.tail);
        let length = tail.len();
        for (i, sample) in tail.iter_mut().enumerate() { *sample *= 1.0 - raised_cosine(i, length); }
        tail
    }
}

// ---------------------------------------------------------------------------------------------
// Audio output
// ---------------------------------------------------------------------------------------------

/// Loudness of what leaves the speaker right now (RMS of the latest output block, f32 bits): the
/// echo of him that the microphone is to expect.
static OUTPUT_LEVEL: AtomicU32 = AtomicU32::new(0);
/// The last samples of his voice as he speaks it, before the volume (f32 bits, a ring), and where
/// the next one goes: what the HUD shows of it (`voice_level`, `voice_bands`).
static VOICED: [AtomicU32; 1024] = [const { AtomicU32::new(0) }; 1024];
static VOICED_AT: AtomicUsize = AtomicUsize::new(0);
static VOICED_RATE: AtomicU32 = AtomicU32::new(48_000);
/// The same for the Discord copy of his voice (the HUD's routing meter).
static MIRROR_LEVEL: AtomicU32 = AtomicU32::new(0);

/// JAI's voice in a Discord call as his own account (`discord_bot`): every clause he renders
/// (48 kHz mono), and `None` when he is interrupted (the call drops what is still queued).
pub type VoiceTap = Box<dyn Fn(Option<&[f32]>) + Send + Sync>;
static VOICE_TAP: Mutex<Option<VoiceTap>> = Mutex::new(None);

/// Sir is in that call himself: he hears JAI through Discord, so the speaker at the PC plays
/// silence of the same length (no second copy of his voice a moment later).
static TAP_EXCLUSIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Where his voice goes besides the speaker (None: nowhere else).
pub fn set_voice_tap(tap: Option<VoiceTap>) {
    let mut slot = VOICE_TAP.lock().unwrap_or_else(|e| e.into_inner());
    if tap.is_none() {
        TAP_EXCLUSIVE.store(false, Ordering::Release);
    }
    *slot = tap;
}

pub fn set_voice_exclusive(on: bool) {
    TAP_EXCLUSIVE.store(on, Ordering::Release);
}

/// His voice goes elsewhere alone (the TV, a phone call): the speaker of the PC is silent.
pub fn voice_exclusive() -> bool {
    TAP_EXCLUSIVE.load(Ordering::Acquire) && VOICE_TAP.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// The words of the clause that goes out next, for who shows them beside his voice (`tv`).
static SAYING: Mutex<String> = Mutex::new(String::new());

pub fn saying() -> String {
    SAYING.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn tap_voice(clause: Option<&[f32]>) {
    if let Some(tap) = VOICE_TAP.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        tap(clause);
    }
}

/// The speaker path for the HUD board's earcons (set when the controller starts).
static EARCONS: std::sync::OnceLock<(Arc<Output>, Arc<AudioControls>)> = std::sync::OnceLock::new();

/// Plays a HUD earcon (report chime, confirmation tone, power-down) straight into the speaker
/// buffer, like the listening chime: no synthesis and no turn. The microphone treats it as
/// JAI's own sound.
pub fn play_earcon(kind: jai_voice_dsp::Earcon) {
    let Some((output, controls)) = EARCONS.get() else { return };
    let rate = output.device_rate.load(Ordering::Acquire).max(8_000);
    let samples = jai_voice_dsp::earcon(kind, rate);
    controls.guard_echo((samples.len() as u64 * 1000) / rate as u64);
    output.push(&samples);
}

/// His own stream plays again if it rests (`recorded`), for a sound that comes from no clause of
/// his: a bed of rain, the metronome, a memo.
pub fn wake_speaker() {
    if let Some((output, _)) = EARCONS.get() {
        output.wake();
    }
}

/// A screen share with sound records his stream by itself (`sound_events`). Discord's share mixes
/// every program's stream so, and Discord 1.0.176 reads on for ever once the one stream left
/// playing is one it had begun to record late: when Sir paused his music, that was the silence of
/// J.A.I.'s, never paused, and 16 GB and thirteen seconds later Discord crashed (2026-12-22 and
/// -23). So as long as he is recorded he plays only while there is something to hear. (Not in the first
/// ten seconds: his may be the one stream in step, whose pause sets Discord off. By then the silent one
/// beside the share is: `share_guard`.)
static RECORDED: AtomicBool = AtomicBool::new(false);

#[cfg(target_os = "linux")]
pub fn recorded(on: bool) {
    if RECORDED.load(Ordering::Acquire) != on {
        info!("[TTS] {}", if on { "A screen share records his voice: he pauses his sound whenever he is silent" } else { "No screen share records his voice any more" });
        wake_speaker();
        RECORDED.store(on, Ordering::Release);
    }
}

/// The board's sound cues are on (`interface.sound_cues`).
static CUES_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// The last cue and when it played.
static LAST_CUE: Mutex<Option<(jai_voice_dsp::Earcon, std::time::Instant)>> = Mutex::new(None);
/// The same cue is not repeated inside this window (twelve blocks arriving at once chime once).
const CUE_SPACING: Duration = Duration::from_millis(160);

pub fn set_cues(on: bool) {
    CUES_ON.store(on, Ordering::Release);
}

pub fn cues_on() -> bool {
    CUES_ON.load(Ordering::Acquire)
}

/// Whether `kind` may sound now: cues are on and it is not the cue that just played.
fn cue_due(kind: jai_voice_dsp::Earcon, now: std::time::Instant) -> bool {
    if !cues_on() {
        return false;
    }
    let mut last = LAST_CUE.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|(known, at)| known == kind && now.saturating_duration_since(at) < CUE_SPACING) {
        return false;
    }
    *last = Some((kind, now));
    true
}

/// His tempo at night, against the day's.
const NIGHT_TEMPO: f32 = 0.94;

/// A HUD micro-interaction's cue (a block materialising, the spotlight, a mode change, an
/// alert): played like an earcon, unless Sir turned the cues off or it has just sounded.
pub fn play_cue(kind: jai_voice_dsp::Earcon) {
    // At night the board makes no sound (the edge light and the cards say it).
    if crate::hud_feel::night_active() {
        return;
    }
    if cue_due(kind, std::time::Instant::now()) {
        play_earcon(kind);
    }
}

pub fn output_level() -> f32 {
    f32::from_bits(OUTPUT_LEVEL.load(Ordering::Relaxed))
}

fn voiced() -> [f32; VOICED.len()] {
    let from = VOICED_AT.load(Ordering::Relaxed);
    std::array::from_fn(|i| f32::from_bits(VOICED[(from + i) % VOICED.len()].load(Ordering::Relaxed)))
}

/// How loud he speaks at this moment (RMS, 0-1 of full scale), whatever the volume: at 20 % his
/// core hardly moved with the speaker's own level.
pub fn voice_level() -> f32 {
    (voiced().iter().map(|s| s * s).sum::<f32>() / VOICED.len() as f32).sqrt()
}

/// The shape of his voice at this moment, for the core that shows it (`holo_core::voice_bands`).
pub fn voice_bands() -> [f32; crate::holo_core::BANDS] {
    crate::holo_core::voice_bands(&voiced(), VOICED_RATE.load(Ordering::Relaxed) as f32)
}

/// Loudness of the copy of his voice going into the Discord call right now.
pub fn mirror_level() -> f32 {
    f32::from_bits(MIRROR_LEVEL.load(Ordering::Relaxed))
}

static STREAMS_OPENED: AtomicU32 = AtomicU32::new(0);

/// How often a stream of his voice has been opened: what was linked to the one before is gone with it.
pub fn streams_opened() -> u32 {
    STREAMS_OPENED.load(Ordering::Acquire)
}

/// Every output by name. (Linux: the sound server's, as Plasma's settings name them. cpal opens
/// every ALSA device to list it, and a card's `sysdefault` one that a killed program had left half
/// set up ended him at his start, with a division by zero in ALSA's own code.)
pub fn list_output_devices() -> Vec<String> {
    #[cfg(target_os = "linux")]
    if let Some(outputs) = crate::pulse_mic::outputs() {
        return outputs;
    }
    cpal::default_host()
        .output_devices()
        .map(|it| it.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

struct Output {
    producer: Mutex<Option<HeapProducer<f32>>>,
    device_rate: AtomicU32,
    flush: AtomicBool,
    volume: Arc<AtomicU8>,
    switch: AtomicBool,
    worker: std::sync::OnceLock<std::thread::Thread>,
    requested: Mutex<Option<String>>,
    active: Mutex<String>,
    /// The Discord copy of his voice: open only on the device asked for (never the default
    /// speaker), closed while none is.
    mirror: bool,
    level: &'static AtomicU32,
    /// The stream is paused, or about to be: he is recorded and silent (`recorded`).
    resting: AtomicBool,
    /// Frames of silence it has played since the last sound.
    quiet: AtomicU32,
}

impl Output {
    fn new(requested: Option<String>, volume: Arc<AtomicU8>, mirror: bool) -> Self {
        Self {
            producer: Mutex::new(None),
            device_rate: AtomicU32::new(48_000),
            flush: AtomicBool::new(false),
            volume,
            switch: AtomicBool::new(false),
            worker: std::sync::OnceLock::new(),
            requested: Mutex::new(requested),
            active: Mutex::new("—".into()),
            mirror,
            level: if mirror { &MIRROR_LEVEL } else { &OUTPUT_LEVEL },
            resting: AtomicBool::new(false),
            quiet: AtomicU32::new(0),
        }
    }

    fn unpark(&self) {
        if let Some(worker) = self.worker.get() {
            worker.unpark();
        }
    }

    fn request(&self, name: Option<String>) {
        *self.requested.lock().unwrap_or_else(|e| e.into_inner()) = name;
        self.switch.store(true, Ordering::Release);
        self.unpark();
    }

    /// True for a failed stream, false for a change requested by the user. `play` resumes the
    /// stream (true) or pauses it (false) in between, as he wakes and rests.
    fn wait_for_disconnect(&self, fault: &AtomicBool, play: impl Fn(bool)) -> bool {
        let mut playing = true;
        while !self.switch.load(Ordering::Acquire) && !fault.load(Ordering::Acquire) {
            if self.buffered() > 0 {
                self.resting.store(false, Ordering::Release); // (Filled just as it went to rest.)
            }
            if self.resting.load(Ordering::Acquire) == playing {
                playing = !playing;
                play(playing);
            }
            std::thread::park();
        }
        !self.switch.swap(false, Ordering::AcqRel)
    }

    /// `frames` were played, silent or not: ten seconds of silence and, while he is recorded, the
    /// stream goes to rest.
    fn played(&self, frames: usize, silent: bool, rate: u32) {
        let quiet = if silent { self.quiet.load(Ordering::Acquire).saturating_add(frames as u32) } else { 0 };
        self.quiet.store(quiet, Ordering::Release);
        if quiet >= 10 * rate && RECORDED.load(Ordering::Acquire) {
            self.resting.store(true, Ordering::Release);
            self.unpark();
        }
    }

    /// A resting stream plays again.
    fn wake(&self) {
        self.quiet.store(0, Ordering::Release);
        if self.resting.swap(false, Ordering::AcqRel) {
            // (Nothing is queued in it: a stop's flush would only take what comes now.)
            self.flush.store(false, Ordering::Release);
            self.unpark();
        }
    }

    /// `samples` into the stream, as many as it has room for.
    fn push(&self, samples: &[f32]) -> usize {
        let pushed = self.producer.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map_or(0, |p| p.push_slice(samples));
        self.wake();
        pushed
    }

    /// A new selection interrupts a retry. A leftover wake from a failed stream
    /// must not shorten the backoff.
    fn wait_for_device(&self, delay: Option<Duration>) {
        let start = Instant::now();
        while !self.switch.swap(false, Ordering::AcqRel) {
            if let Some(delay) = delay {
                let Some(left) = delay.checked_sub(start.elapsed()) else { break };
                std::thread::park_timeout(left);
            } else {
                std::thread::park();
            }
        }
    }

    /// A clause (at the master rate) into this output at its device's rate, without waiting
    /// for room: the Discord copy plays alongside the speaker.
    fn push_clause(&self, audio48: &[f32]) {
        if self.producer.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            self.push(&resample_voice(audio48, jai_voice_dsp::MASTER_RATE, self.device_rate.load(Ordering::Acquire)));
        }
    }

    /// Waits (80 ms at most) until the speaker's callback has honoured a stop's flush: what is
    /// pushed before that goes with it. A line ready at once from the cache was lost so, unheard
    /// (2026-12-10: Mom's group message, said again 44 s after her own one).
    fn flushed(&self) {
        let asked = Instant::now();
        while self.flush.load(Ordering::Acquire) && self.producer.lock().unwrap_or_else(|e| e.into_inner()).is_some() && asked.elapsed() < Duration::from_millis(80) {
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn buffered(&self) -> usize {
        self.producer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|p| p.len())
            .unwrap_or(0)
    }
}

/// Which of `names` is `pref` (exactly, else the first whose name contains it).
fn named(names: &[String], pref: &str) -> Option<usize> {
    let p = pref.to_lowercase();
    names.iter().position(|n| n.to_lowercase() == p).or_else(|| names.iter().position(|n| n.to_lowercase().contains(&p)))
}

/// The output named `pref`. (Linux: opened at the sound server's own door; `speaker_thread` puts
/// the stream on that output.)
fn find_output_device(pref: &str) -> Option<(cpal::Device, String)> {
    #[cfg(target_os = "linux")]
    if let Some(mut outputs) = crate::pulse_mic::outputs() {
        let at = named(&outputs, pref)?;
        return Some((cpal::default_host().default_output_device()?, outputs.swap_remove(at)));
    }
    let (devices, names): (Vec<cpal::Device>, Vec<String>) = cpal::default_host()
        .output_devices()
        .map(|it| it.filter_map(|d| d.name().ok().map(|n| (d, n))).unzip())
        .unwrap_or_default();
    devices.into_iter().zip(names.clone()).nth(named(&names, pref)?)
}

fn select_output_device(preferred: Option<&str>) -> Option<(cpal::Device, String)> {
    let host = cpal::default_host();
    if let Some(pref) = preferred {
        if let Some(hit) = find_output_device(pref) {
            return Some(hit);
        }
        if crate::ears::first_missing("speaker", pref) {
            warn!("[TTS] Preferred speaker '{pref}' not found; using the system default output.");
        }
    }
    host.default_output_device().map(|d| {
        let n = d.name().unwrap_or_else(|_| "Default output".into());
        (d, n)
    })
}

/// Somebody speaks over him and may not mean him: he falls silent where he is, and takes the
/// phrase up again should nobody have meant him. His voice on its way to the speaker.
struct Patience {
    /// The last two and a half seconds as they were heard; the oldest sample stands at `at`.
    past: Vec<f32>,
    at: usize,
    /// The phrase he says again, and how much of it he has said.
    phrase: Vec<f32>,
    said: usize,
    /// 1: he speaks, 0: he waits; `step` a sample on the way to silence (50 ms).
    open: f32,
    step: f32,
}

impl Patience {
    fn new(rate: usize) -> Self {
        let most = rate * 5 / 2;
        Self { past: vec![0.0; most], at: 0, phrase: Vec::with_capacity(most), said: 0, open: 1.0, step: 20.0 / rate as f32 }
    }

    /// Samples of the phrase he says again that are still to come.
    fn left(&self) -> usize {
        self.phrase.len() - self.said
    }

    /// The next sample of his voice, from the phrase he says again or the `queue`.
    fn next(&mut self, held: bool, queue: impl FnOnce() -> Option<f32>) -> f32 {
        if held {
            self.open = (self.open - self.step).max(0.0);
            if self.open == 0.0 {
                return 0.0;
            }
        } else if self.open < 1.0 {
            if self.open == 0.0 {
                if self.left() == 0 {
                    self.recall();
                }
                self.said = 0;
            }
            self.open = (self.open + 5.0 * self.step).min(1.0);
        }
        let again = self.phrase.get(self.said).copied();
        self.said += usize::from(again.is_some());
        let voice = again.or_else(queue).unwrap_or(0.0);
        self.past[self.at] = voice;
        self.at = (self.at + 1) % self.past.len();
        voice * self.open
    }

    /// The phrase since his last pause: from the quietest 20 ms of what was heard, the newest of
    /// them where several are silent, and a word or two (0.3 s) at the least.
    fn recall(&mut self) {
        let (most, block) = (self.past.len(), self.past.len() / 125);
        let sound = |from: usize| (from..from + block).map(|i| self.past[(self.at + i) % most].abs()).sum::<f32>();
        let quiet = (0..most - 15 * block).step_by(block).min_by(|a, b| sound(*a).total_cmp(&sound(*b)).then(b.cmp(a))).unwrap_or(0);
        self.phrase.clear();
        self.phrase.extend((quiet + block / 2..most).map(|i| self.past[(self.at + i) % most]));
    }

    /// A stop: None while he speaks from the queue; else (nothing of the queue has begun to
    /// sound) how much of the phrase he says again is left to fade out.
    fn stopped(&mut self) -> Option<usize> {
        if self.open == 1.0 && self.left() == 0 {
            return None;
        }
        if self.open == 0.0 {
            self.said = self.phrase.len();
        }
        self.open = 1.0;
        Some(self.left())
    }
}

/// A stop under way at the speaker: `left` of `total` frames of the fade to go, then the `drop`
/// frames of the old speech still queued behind them are skipped (speech queued after the stop
/// stays).
#[derive(Clone, Copy, Debug, PartialEq)]
struct SoftStop {
    left: usize,
    total: usize,
    drop: usize,
}

impl SoftStop {
    /// `queued` frames were waiting when the stop came; the fade takes `fade` of them.
    fn new(queued: usize, fade: usize) -> Option<Self> {
        let total = fade.min(queued);
        (total > 0).then_some(SoftStop { left: total, total, drop: queued - total })
    }

    /// The next frame's gain, and the stop after it (None: the fade is over).
    fn step(self) -> (f32, Option<Self>) {
        (self.left as f32 / self.total as f32, (self.left > 1).then_some(SoftStop { left: self.left - 1, ..self }))
    }
}

fn build_output<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut consumer: HeapConsumer<f32>,
    out: Arc<Output>,
    failed: Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let channels = config.channels.max(1) as usize;
    let rate = config.sample_rate.0;
    // A stop fades what is playing out over 50 ms (a hard cut clicks in a headset).
    let fade = (rate as usize / 20).max(1);
    let mut fading: Option<SoftStop> = None;
    let mut patience = Patience::new(rate as usize);
    // The focus sounds under his voice and a memo of Sir's played back (the speaker's output
    // only: `focus_sounds`, `voice_memos`).
    let mut under = vec![0.0f32; rate as usize / 2];
    let mut memo = vec![0.0f32; rate as usize / 2];
    // (The speaker's own stream, not the Discord copy: its samples are the shape the core shows.)
    let own = !out.mirror;
    if own {
        VOICED_RATE.store(rate, Ordering::Relaxed);
    }
    let first_fault = crate::ears::stream_fault(failed);
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            if out.flush.swap(false, Ordering::AcqRel) {
                fading = match patience.stopped() {
                    Some(left) => {
                        consumer.skip(consumer.len());
                        SoftStop::new(left, fade)
                    }
                    None => SoftStop::new(consumer.len(), fade),
                };
            }
            let held = held();
            // (At night he speaks more quietly.)
            let gain = out.volume.load(Ordering::Relaxed) as f32 / 100.0 * crate::hud_feel::night_gain();
            let needed = data.len() / channels;
            let voiced = consumer.len() > 0 || patience.left() > 0;
            if under.len() < needed {
                under.resize(needed, 0.0);
                memo.resize(needed, 0.0);
            }
            let mut with_bed = own && crate::focus_sounds::fill(&mut under[..needed], rate, voiced);
            // (The metronome, Morse and a workout's beeps share the bed's buffer: `tones`.)
            let beeps = if own { crate::tones::mix(&mut under[..needed], rate, !with_bed) } else { None };
            with_bed |= beeps.is_some();
            let fireworks = own && crate::fireworks::mix(&mut under[..needed], rate, !with_bed);
            with_bed |= fireworks;
            with_bed |= own && crate::game_sounds::mix(&mut under[..needed], rate, !with_bed);
            let with_memo = own && crate::voice_memos::play_into(&mut memo[..needed], rate);
            if with_memo || beeps == Some(true) || fireworks {
                // (His recorded voice and his beeps from the speaker are no order to the microphone.)
                if let Some((_, controls)) = EARCONS.get() {
                    controls.guard_echo(needed as u64 * 1000 / rate.max(1) as u64);
                }
            }
            let mut energy = 0.0f32;
            let mut frames = 0usize;
            for frame in data.chunks_mut(channels) {
                let mut voice = patience.next(held, || consumer.pop());
                let mut s = dsp::soft_clip(voice * gain);
                if let Some(stop) = fading {
                    let (fade_gain, next) = stop.step();
                    voice *= fade_gain;
                    s *= fade_gain;
                    if next.is_none() {
                        if patience.left() > 0 {
                            patience.said = patience.phrase.len();
                        } else {
                            consumer.skip(stop.drop);
                        }
                    }
                    fading = next;
                }
                if with_memo {
                    s = dsp::soft_clip(s + memo[frames] * gain);
                }
                energy += s * s;
                if own {
                    let at = VOICED_AT.load(Ordering::Relaxed);
                    VOICED[at % VOICED.len()].store(voice.to_bits(), Ordering::Relaxed);
                    VOICED_AT.store(at.wrapping_add(1), Ordering::Relaxed);
                }
                if with_bed {
                    s = dsp::soft_clip(s + under[frames] * gain);
                }
                frames += 1;
                let v = T::from_sample(s);
                for (i, out) in frame.iter_mut().enumerate() {
                    // Front L/R only; extra channels (5.1/7.1 headsets) stay silent.
                    *out = if i < 2 { v } else { T::EQUILIBRIUM };
                }
            }
            out.level.store((energy / frames.max(1) as f32).sqrt().to_bits(), Ordering::Relaxed);
            out.played(frames, !voiced && !with_bed && !with_memo, rate);
        },
        move |err| {
            // At most one line per 5 s, however often ALSA reports a gone device (34,000 lines, 2026-12-05).
            static LAST_WARN: Mutex<Option<Instant>> = Mutex::new(None);
            if !first_fault() {
                return;
            }
            let mut last = LAST_WARN.lock().unwrap_or_else(|e| e.into_inner());
            if last.map_or(true, |t| t.elapsed() >= Duration::from_secs(5)) {
                *last = Some(Instant::now());
                warn!("[TTS] Output stream error: {err}");
            }
        },
        None,
    )
}

/// Wait before reopening a failed output: 0.5 s doubling to 30 s while it keeps failing within 10 s of opening.
fn reopen_delay(quick_fails: &mut u32, lived: Duration) -> Duration {
    *quick_fails = if lived < Duration::from_secs(10) { (*quick_fails + 1).min(7) } else { 0 };
    Duration::from_millis(500u64 << (*quick_fails).saturating_sub(1).min(6)).min(Duration::from_secs(30))
}

fn speaker_thread(out: Arc<Output>) {
    out.worker.get_or_init(std::thread::current);
    let mut quick_fails = 0u32;
    // (Said once until one works again, not every two seconds.)
    let mut told = false;
    // (Linux: his stream stands on an output Sir chose, not on the default one.)
    #[cfg(target_os = "linux")]
    let mut placed = false;
    loop {
        let preferred = out.requested.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let selected = if out.mirror { preferred.as_deref().and_then(find_output_device) } else { select_output_device(preferred.as_deref()) };
        if out.mirror && selected.is_none() {
            // The Discord copy: only on the device asked for; idle until one is (or it appears).
            out.wait_for_device(preferred.map(|_| Duration::from_secs(5)));
            continue;
        }
        let Some((device, name)) = selected else {
            if !std::mem::replace(&mut told, true) {
                warn!("[TTS] No audio output device; retrying every 2 s.");
            }
            out.wait_for_device(Some(Duration::from_secs(2)));
            continue;
        };
        let supported = match device.default_output_config() {
            Ok(c) => c,
            Err(e) => {
                if !std::mem::replace(&mut told, true) {
                    warn!("[TTS] Output device '{name}' unusable, retrying every 2 s: {e}");
                }
                out.wait_for_device(Some(Duration::from_secs(2)));
                continue;
            }
        };
        told = false;
        let rate = supported.sample_rate().0;
        let channels = supported.channels();
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let (producer, consumer) = HeapRb::<f32>::new(rate as usize * 30).split();
        let fault = Arc::new(AtomicBool::new(false));
        let (to, failed) = (Arc::clone(&out), Arc::clone(&fault));
        #[cfg(target_os = "linux")]
        let moves = (placed || name != "default").then(crate::audio_mixer::own_streams);
        let stream = match format {
            SampleFormat::F32 => build_output::<f32>(&device, &config, consumer, to, failed),
            SampleFormat::I16 => build_output::<i16>(&device, &config, consumer, to, failed),
            SampleFormat::U16 => build_output::<u16>(&device, &config, consumer, to, failed),
            SampleFormat::I32 => build_output::<i32>(&device, &config, consumer, to, failed),
            SampleFormat::F64 => build_output::<f64>(&device, &config, consumer, to, failed),
            other => {
                warn!("[TTS] Unsupported output sample format {other:?} on '{name}'");
                out.wait_for_device(Some(Duration::from_secs(2)));
                continue;
            }
        };
        let stream = match stream {
            Ok(s) => s,
            Err(e) => {
                warn!("[TTS] Could not open output on '{name}': {e}");
                out.wait_for_device(Some(Duration::from_secs(2)));
                continue;
            }
        };
        if let Err(e) = stream.play() {
            drop(stream);
            warn!("[TTS] Could not start output on '{name}': {e}");
            out.wait_for_device(Some(Duration::from_secs(2)));
            continue;
        }
        #[cfg(target_os = "linux")]
        if let Some(before) = moves {
            placed = name != "default";
            crate::audio_mixer::new_stream_on(placed.then(|| name.clone()), before);
        }
        out.device_rate.store(rate, Ordering::Release);
        out.wake();
        *out.producer.lock().unwrap_or_else(|e| e.into_inner()) = Some(producer);
        *out.active.lock().unwrap_or_else(|e| e.into_inner()) = name.clone();
        let opened = Instant::now();
        info!("[TTS] {} output: '{name}' ({rate} Hz, {channels} ch, {format:?})", if out.mirror { "Discord voice" } else { "Speaker" });
        STREAMS_OPENED.fetch_add(1, Ordering::Release);

        let retry = out.wait_for_disconnect(&fault, |on| {
            let _ = if on { stream.play().map_err(|e| e.to_string()) } else { stream.pause().map_err(|e| e.to_string()) };
        });
        *out.producer.lock().unwrap_or_else(|e| e.into_inner()) = None;
        // A failed ALSA stream can still run its error callback at full speed.
        drop(stream);
        out.level.store(0, Ordering::Relaxed);
        *out.active.lock().unwrap_or_else(|e| e.into_inner()) = "—".into();
        if retry {
            warn!("[TTS] Output stream failed (device removed?); reopening.");
            out.wait_for_device(Some(reopen_delay(&mut quick_fails, opened.elapsed())));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Controller
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod reopen_tests {
    use super::*;

    #[test]
    fn a_chosen_speaker_is_found_by_its_whole_name_first() {
        let names = ["Muster Headset Analog Stereo", "Muster Headset", "HDMI Muster"].map(str::to_string);
        assert_eq!(named(&names, "muster headset"), Some(1), "the whole name before a longer one that holds it");
        assert_eq!(named(&names, "hdmi"), Some(2));
        assert_eq!(named(&names, "Speakers (Muster Headset)"), None, "a name of Windows' is none of Linux'");
        assert_eq!(named(&[], "hdmi"), None);
    }

    /// Against a real sound server (`JAI_SINKS="name of one output"`): a silent stream goes to that
    /// output and back to the default one.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn a_stream_goes_to_the_chosen_output_and_back() {
        let wanted = std::env::var("JAI_SINKS").expect("JAI_SINKS names an output");
        assert!(list_output_devices().contains(&wanted), "{:?}", list_output_devices());
        let (device, name) = find_output_device(&wanted).unwrap();
        assert_eq!(name, wanted);
        for output in [Some(name), None] {
            let before = crate::audio_mixer::own_streams();
            let config = device.default_output_config().unwrap().config();
            let stream = device.build_output_stream(&config, |data: &mut [f32], _| data.fill(0.0), |_| {}, None).unwrap();
            stream.play().unwrap();
            crate::audio_mixer::new_stream_on(output, before);
            std::thread::sleep(Duration::from_millis(1500));
            let seen = std::process::Command::new("sh").args(["-c", "pactl list short sink-inputs; pactl list short sinks; pactl get-default-sink"]).output().unwrap();
            println!("{}", String::from_utf8_lossy(&seen.stdout));
        }
    }

    #[test]
    fn a_device_change_wakes_the_mirror_and_interrupts_a_retry() {
        let out = Arc::new(Output::new(None, Arc::new(AtomicU8::new(100)), true));
        let mirror = Arc::clone(&out);
        let (ready, step) = mpsc::channel();
        let join = std::thread::spawn(move || {
            mirror.worker.get_or_init(std::thread::current);
            ready.send(()).unwrap();
            mirror.wait_for_device(None);
            assert_eq!(mirror.requested.lock().unwrap().as_deref(), Some("Test speaker"));
            let fault = Arc::new(AtomicBool::new(false));
            let report = crate::ears::stream_fault(fault.clone());
            assert!(std::thread::spawn(report).join().unwrap());
            assert!(mirror.wait_for_disconnect(&fault, |_| {}));
            ready.send(()).unwrap();
            mirror.wait_for_device(Some(Duration::from_secs(30)));
            assert!(mirror.requested.lock().unwrap().is_none());
            ready.send(()).unwrap();
            assert!(!mirror.wait_for_disconnect(&AtomicBool::new(false), |_| {}));
            ready.send(()).unwrap();
        });
        let next = || step.recv_timeout(Duration::from_secs(3)).unwrap();
        next();
        out.request(Some("Test speaker".into()));
        next();
        out.request(None);
        next();
        out.request(Some("New speaker".into()));
        next();
        join.join().unwrap();
    }

    #[test]
    fn a_recorded_stream_rests_in_silence_and_wakes_for_his_next_word() {
        let out = Arc::new(Output::new(None, Arc::new(AtomicU8::new(100)), false));
        let (producer, mut consumer) = HeapRb::<f32>::new(48_000).split();
        *out.producer.lock().unwrap() = Some(producer);
        let fault = Arc::new(AtomicBool::new(false));
        let (told, heard) = mpsc::channel();
        let (thread, broken) = (Arc::clone(&out), Arc::clone(&fault));
        let join = std::thread::spawn(move || {
            thread.worker.get_or_init(std::thread::current);
            told.send(true).unwrap();
            thread.wait_for_disconnect(&broken, |on| told.send(on).unwrap())
        });
        let next = || heard.recv_timeout(Duration::from_secs(3)).unwrap();
        let nothing = |why: &str| assert!(heard.recv_timeout(Duration::from_millis(60)).is_err(), "{why}");
        assert!(next());
        out.played(960_000, true, 48_000);
        nothing("nobody records him: his silence plays on");
        out.wake();
        RECORDED.store(true, Ordering::Release);
        out.played(479_520, true, 48_000);
        nothing("silent for long when the share began: the guard is given its time");
        out.played(480, true, 48_000);
        assert!(!next(), "ten seconds of the share in silence");
        out.flush.store(true, Ordering::Release);
        assert_eq!(out.push(&[0.5; 480]), 480);
        assert!(next(), "his next word wakes it");
        assert!(!out.flush.load(Ordering::Acquire), "and a stop from before does not take the word");
        out.played(480, false, 48_000);
        out.played(24_000, true, 48_000);
        nothing("half a second between two sentences is no rest");
        out.played(456_000, true, 48_000);
        nothing("a word queued just as it goes to rest is played");
        consumer.skip(480);
        out.played(48_000, true, 48_000);
        assert!(!next());
        RECORDED.store(false, Ordering::Release);
        out.wake();
        assert!(next(), "the share is over: it plays on as before");
        fault.store(true, Ordering::Release);
        out.unpark();
        assert!(join.join().unwrap());
    }

    #[test]
    fn a_stale_wake_cannot_skip_the_retry_delay() {
        let out = Output::new(None, Arc::new(AtomicU8::new(100)), false);
        let delay = Duration::from_millis(10);
        let start = Instant::now();
        std::thread::current().unpark();
        out.wait_for_device(Some(delay));
        assert!(start.elapsed() >= delay);
    }

    #[test]
    fn reopen_backs_off_and_resets() {
        let mut n = 0;
        let d: Vec<u64> = (0..9).map(|_| reopen_delay(&mut n, Duration::from_secs(1)).as_millis() as u64).collect();
        assert_eq!(d[..4], [500, 1000, 2000, 4000]);
        assert_eq!(*d.last().unwrap(), 30000);
        assert_eq!(reopen_delay(&mut n, Duration::from_secs(60)).as_millis(), 500);
    }
}

#[derive(Debug, Clone)]
pub enum TtsEvent {
    /// First audio of a turn entered the speaker buffer.
    PlaybackStarted { generation: u64, synth_ms: u64 },
    /// Everything queued for the turn has been played.
    PlaybackFinished { generation: u64 },
}

enum Job {
    /// `released`: when the reply let the clause go (the gap to its first sound is measured);
    /// `mood`: the reply's, as its model named it (`TtsController::set_mood`).
    Clause { text: String, generation: u64, released: Instant, mood: Option<jai_voice_dsp::Mood> },
    Finish { generation: u64 },
    /// Speech for the phone app: rendered with the same voice, played nowhere (48 kHz samples).
    Render { text: String, voice: Option<&'static str>, reply: mpsc::Sender<Vec<f32>> },
}

/// The most a reply's first clause should wait for its first sound.
pub const FIRST_SOUND_BUDGET: Duration = Duration::from_millis(250);
/// The last replies' gaps from first clause to first sound (ms), newest last.
static FIRST_SOUNDS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn note_first_sound(gap: Duration) {
    let ms = gap.as_millis().min(u32::MAX as u128) as u32;
    let mut kept = FIRST_SOUNDS.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() >= 20 {
        kept.remove(0);
    }
    kept.push(ms);
    tracing::debug!("[TTS] First clause to first sound {ms} ms (budget {} ms)", FIRST_SOUND_BUDGET.as_millis());
}

/// The median gap from a reply's first clause to its first sound over the last replies (ms),
/// and how many of them missed `FIRST_SOUND_BUDGET`.
pub fn first_sound() -> Option<(u32, usize)> {
    let mut kept = FIRST_SOUNDS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if kept.is_empty() {
        return None;
    }
    kept.sort_unstable();
    Some((kept[kept.len() / 2], kept.iter().filter(|ms| u128::from(**ms) > FIRST_SOUND_BUDGET.as_millis()).count()))
}

/// The reply being spoken: its clauses, each with when its sound ends (None: not yet played).
static SAID: Mutex<(u64, Vec<(String, Option<Instant>)>)> = Mutex::new((0, Vec::new()));
/// What a stop cut off, and when ("go on" says it again: `cut_off`).
static CUT: Mutex<Option<(Instant, String)>> = Mutex::new(None);

/// When he fell silent for somebody who speaks over him (`ears::now_ms`; 0: he did not).
static HELD: AtomicU64 = AtomicU64::new(0);

/// Whether he waits: 40 s at most, should no end of that speech ever arrive (the microphone
/// was switched off in the middle of a word).
fn held() -> bool {
    let since = HELD.load(Ordering::Acquire);
    since > 0 && crate::ears::now_ms() < since + 40_000
}

/// He was silent from `since` until now: what he still had to say ends that much later.
fn said_later(since: u64) {
    let late = Duration::from_millis(crate::ears::now_ms().saturating_sub(since));
    let Some(fell_silent) = Instant::now().checked_sub(late).filter(|_| since > 0) else { return };
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    for end in said.1.iter_mut().filter_map(|(_, end)| end.as_mut()).filter(|end| **end > fell_silent) {
        *end += late;
    }
}

/// Whether words heard while he spoke are his own, back from the speakers: most of them are
/// in the reply he is saying (or was, until a moment ago).
pub fn echoes_him(heard: &str) -> bool {
    let said = SAID.lock().unwrap_or_else(|e| e.into_inner()).1.iter().map(|(text, _)| text.clone()).collect::<Vec<_>>().join(" ");
    echo_of(heard, &said)
}

/// Seven in ten of the words heard are words of `said`. One word alone is never an echo: "stop".
fn echo_of(heard: &str, said: &str) -> bool {
    let words = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 2).map(String::from).collect::<Vec<_>>();
    let (heard, said) = (words(heard), words(said));
    if heard.len() < 2 {
        return false;
    }
    let found = heard.iter().filter(|w| said.iter().any(|s| s == *w || strsim::jaro_winkler(s, w) >= 0.9)).count();
    found * 10 >= heard.len() * 7
}

/// The text a stop at `now` cut off: from the start of the sentence that was playing to the end
/// of the reply. None when everything had been heard.
fn cut_from(clauses: &[(String, Option<Instant>)], now: Instant) -> Option<String> {
    let mut first = clauses.iter().position(|(_, end)| end.is_none_or(|end| end > now))?;
    while first > 0 && !clauses[first - 1].0.trim_end().ends_with(['.', '!', '?', '…']) {
        first -= 1;
    }
    Some(clauses[first..].iter().map(|(text, _)| text.trim()).collect::<Vec<_>>().join(" "))
}

/// Whether something he was saying was cut off within the last `within` (left where it is).
pub fn was_cut(within: Duration) -> bool {
    CUT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|(at, _)| at.elapsed() <= within)
}

/// What he was cut off saying within the last `within`, taken (said once).
pub fn cut_off(within: Duration) -> Option<String> {
    let mut cut = CUT.lock().unwrap_or_else(|e| e.into_inner());
    cut.take_if(|(at, _)| at.elapsed() <= within).map(|(_, text)| text)
}

struct Inner {
    jobs: mpsc::Sender<Job>,
    generation: AtomicU64,
    output: Arc<Output>,
    /// The copy of his voice for Sir's Discord call (`set_mirror_device`).
    mirror: Arc<Output>,
    controls: Arc<AudioControls>,
    voice: RwLock<String>,
    voices: RwLock<Vec<String>>,
    status: RwLock<String>,
    /// Speaking rate (f32 bits), changed live ("speak faster").
    speed: Arc<AtomicU32>,
    /// The last clause queued (generation, normalised words): the same clause twice in a row
    /// within one reply is spoken once.
    last_clause: Mutex<(u64, String)>,
    /// The mood of the reply of a generation, as its model opened it ("[warm]").
    mood: Mutex<(u64, Option<jai_voice_dsp::Mood>)>,
}

/// Lower-case words only, for comparing clauses.
fn clause_key(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Clone)]
pub struct TtsController {
    inner: Arc<Inner>,
}

impl TtsController {
    pub fn start(cfg: &JaiConfig, controls: Arc<AudioControls>, events: UnboundedSender<TtsEvent>) -> Self {
        let output = Arc::new(Output::new(cfg.preferred_speaker.clone(), Arc::new(AtomicU8::new(cfg.loudness_pct.min(200))), false));
        // Same loudness; no device until the Discord bridge (or the HUD's test) asks for one.
        let mirror = Arc::new(Output::new(None, Arc::clone(&output.volume), true));
        for (name, out) in [("jai-speaker", &output), ("jai-discord-voice", &mirror)] {
            let out_thread = Arc::clone(out);
            if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(move || crate::crash_guard::supervise(name, || speaker_thread(Arc::clone(&out_thread)))) {
                error!("[TTS] Could not start {name} thread: {e}");
            }
        }

        let _ = EARCONS.set((Arc::clone(&output), Arc::clone(&controls)));
        let (jobs, rx) = mpsc::channel::<Job>();
        let inner = Arc::new(Inner {
            jobs,
            generation: AtomicU64::new(1),
            output,
            mirror,
            controls,
            voice: RwLock::new(cfg.kokoro_voice.clone()),
            voices: RwLock::new(vec![cfg.kokoro_voice.clone()]),
            status: RwLock::new("loading".into()),
            speed: Arc::new(AtomicU32::new(cfg.kokoro_speed.clamp(0.5, 2.0).to_bits())),
            last_clause: Mutex::new((0, String::new())),
            mood: Mutex::new((0, None)),
        });
        let worker_inner = Arc::clone(&inner);
        let cfg = cfg.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("jai-tts".into())
            .spawn(move || crate::crash_guard::supervise("jai-tts", || synth_worker(cfg.clone(), Arc::clone(&worker_inner), &rx, events.clone())))
        {
            error!("[TTS] Could not start synthesis thread: {e}");
        }
        Self { inner }
    }

    pub fn generation(&self) -> u64 {
        self.inner.generation.load(Ordering::Acquire)
    }

    /// His voice is playing right now.
    pub fn is_speaking(&self) -> bool {
        self.inner.controls.is_speaking.load(Ordering::Acquire)
    }

    /// Somebody speaks over him: he falls silent and keeps all he still has to say.
    pub fn hold(&self) {
        if self.is_speaking() {
            said_later(HELD.swap(crate::ears::now_ms().max(1), Ordering::AcqRel));
        }
    }

    /// Nobody meant him: he goes on from his last pause. False when he was not waiting.
    pub fn resume(&self) -> bool {
        let since = HELD.swap(0, Ordering::AcqRel);
        said_later(since);
        since > 0
    }

    /// Barge-in / interrupt: drops everything queued or playing. Returns the new generation.
    pub fn stop(&self) -> u64 {
        self.resume();
        let said = SAID.lock().unwrap_or_else(|e| e.into_inner()).1.clone();
        if let Some(text) = cut_from(&said, Instant::now()) {
            *CUT.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), text));
        }
        let next = self.inner.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.inner.output.flush.store(true, Ordering::Release);
        self.inner.mirror.flush.store(true, Ordering::Release);
        tap_voice(None);
        if self.inner.controls.is_speaking.load(Ordering::Acquire) {
            self.inner.controls.set_speaking(false);
        }
        next
    }

    pub fn enqueue_clause(&self, text: String, generation: u64) {
        let text = sanitize_for_display_and_speech(&crate::persona::addressed(&text));
        if !text.chars().any(char::is_alphanumeric) || generation != self.generation() {
            return;
        }
        // Anti-repetition safety net: an acknowledgement and an LLM opener that say the same
        // thing back to back ("Right away, Sir. Right away, Sir.") are heard once.
        let key = clause_key(&text);
        {
            let mut last = self.inner.last_clause.lock().unwrap_or_else(|e| e.into_inner());
            if last.0 == generation && !key.is_empty() && last.1 == key {
                tracing::debug!("[TTS] Skipped a clause repeated back to back: '{text}'");
                return;
            }
            *last = (generation, key);
        }
        {
            let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
            if said.0 != generation {
                *said = (generation, Vec::new());
            }
            said.1.push((text.clone(), None));
        }
        let (of, mood) = *self.inner.mood.lock().unwrap_or_else(|e| e.into_inner());
        let mood = mood.filter(|_| of == generation);
        let _ = self.inner.jobs.send(Job::Clause { text, generation, released: Instant::now(), mood });
    }

    /// The mood the reply of `generation` is said in, from its next clause on.
    pub fn set_mood(&self, generation: u64, mood: jai_voice_dsp::Mood) {
        *self.inner.mood.lock().unwrap_or_else(|e| e.into_inner()) = (generation, Some(mood));
    }

    /// Splits a complete text into clauses and queues them.
    pub fn speak(&self, text: &str, generation: u64) {
        let mut splitter = ClauseSplitter::for_text();
        let mut clauses = splitter.push(text);
        clauses.extend(splitter.flush());
        for c in clauses {
            self.enqueue_clause(c, generation);
        }
    }

    /// `text` in his voice as 24 kHz mono samples, played nowhere (the phone app's replies):
    /// it queues behind what the PC is saying. None when the voice is not ready or the wait
    /// (`timeout`) runs out.
    pub fn render(&self, text: &str, timeout: Duration) -> Option<Vec<f32>> {
        self.render_as(text, None, timeout)
    }

    /// `render` for other people's ears (the telephone): his built-in voice, never the one Sir
    /// has made for himself.
    pub fn render_for_others(&self, text: &str, timeout: Duration) -> Option<Vec<f32>> {
        self.render_as(text, Some(JAI_VOICE_BLEND), timeout)
    }

    fn render_as(&self, text: &str, voice: Option<&'static str>, timeout: Duration) -> Option<Vec<f32>> {
        let (reply, rx) = mpsc::channel();
        self.inner.jobs.send(Job::Render { text: text.to_string(), voice, reply }).ok()?;
        let audio = rx.recv_timeout(timeout).ok().filter(|a| !a.is_empty())?;
        Some(resample_voice(&audio, jai_voice_dsp::MASTER_RATE, KOKORO_RATE))
    }

    /// `render` as a WAV file (PCM 16-bit mono, 24 kHz), for the phone to play.
    pub fn render_wav(&self, text: &str) -> Option<Vec<u8>> {
        self.render(text, Duration::from_secs(90)).map(|pcm| wav_i16(&pcm, KOKORO_RATE))
    }

    /// Marks the end of a turn; `PlaybackFinished` fires once the audio has drained.
    pub fn finish(&self, generation: u64) {
        let _ = self.inner.jobs.send(Job::Finish { generation });
    }

    /// A soft two-note chime (the "I'm listening" cue after a bare "JAI" or a double clap),
    /// written straight into the speaker buffer: no synthesis and no turn. The microphone treats
    /// it, plus the usual echo tail, as JAI's own sound.
    pub fn chime(&self) {
        let rate = self.inner.output.device_rate.load(Ordering::Acquire).max(8_000) as f32;
        let mut samples: Vec<f32> = Vec::with_capacity((rate * 0.2) as usize);
        for (freq, secs) in [(1046.5f32, 0.075f32), (1568.0, 0.11)] {
            let n = (rate * secs) as usize;
            for i in 0..n {
                let t = i as f32 / rate;
                let attack = (i as f32 / (rate * 0.006)).min(1.0);
                let decay = (-t * 22.0).exp();
                samples.push((std::f32::consts::TAU * freq * t).sin() * 0.07 * attack * decay);
            }
        }
        let ms = (samples.len() as f32 / rate * 1000.0) as u64;
        self.inner.controls.guard_echo(ms);
        self.inner.output.push(&samples);
    }

    pub fn set_voice(&self, voice: &str) {
        *self.inner.voice.write().unwrap_or_else(|e| e.into_inner()) = voice.trim().to_string();
    }

    pub fn voice(&self) -> String {
        self.inner.voice.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn voices(&self) -> Vec<String> {
        self.inner.voices.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn status(&self) -> String {
        self.inner.status.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn speed_handle(&self) -> Arc<AtomicU32> {
        Arc::clone(&self.inner.speed)
    }

    pub fn volume_handle(&self) -> Arc<AtomicU8> {
        Arc::clone(&self.inner.output.volume)
    }

    pub fn volume(&self) -> u8 {
        self.inner.output.volume.load(Ordering::Relaxed)
    }

    pub fn set_volume(&self, pct: u8) {
        self.inner.output.volume.store(pct.min(200), Ordering::Relaxed);
    }

    pub fn set_output_device(&self, name: Option<String>) {
        let name = name.filter(|n| !n.trim().is_empty() && !n.eq_ignore_ascii_case("auto"));
        self.inner.output.request(name);
    }

    /// Also plays his voice on `name` (the output that reaches Sir's Discord call; resampled to
    /// that device), or stops doing so. The normal speaker keeps playing either way.
    pub fn set_mirror_device(&self, name: Option<String>) {
        let name = name.filter(|n| !n.trim().is_empty());
        self.inner.mirror.request(name);
    }

    /// The device the Discord copy of his voice plays on ("—" while there is none).
    pub fn mirror_device(&self) -> String {
        self.inner.mirror.active.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn requested_device(&self) -> Option<String> {
        self.inner.output.requested.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn active_device(&self) -> String {
        self.inner.output.active.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

enum Engine {
    Kokoro(Box<Kokoro>),
    /// Windows SAPI voices (emergency fallback when Kokoro cannot load).
    Sapi,
    None,
}

/// Openers JAI uses constantly (wake acknowledgements, fast-path confirmations, typical LLM
/// first clauses). They are rendered while idle and served from the cache, so the first audio
/// of most turns needs no synthesis at all.
const WARM_PHRASES: &[&str] = &[
    "Yes, Sir?", "At your service, Sir.", "Sir?", "Right away, Sir.", "Of course, Sir.", "Certainly, Sir.",
    "Very good, Sir.", "One moment, Sir.", "Let me check, Sir.", "Checking now, Sir.", "On it, Sir.",
    "Done, Sir.", "Working on it, Sir.", "Leave it with me, Sir.", "Sound restored, Sir.", "Is this better, Sir?",
    "Good day, Sir.", "All systems are online.", "There you are, Sir.", "I'm afraid not, Sir.",
    "Noted, Sir.", "Understood, Sir.", "Consider it forgotten, Sir.", "As you wish, Sir.", "Powering down.",
    "Shutting down now. Goodbye, Sir.", "All secondary windows have been closed.",
    "I'm back online, Sir.",
    // The rotating acknowledgements of the anti-repetition engine, and the Stark systems' lines.
    "On it.", "At once.", "Consider it done, Sir.", "Straight away, Sir.", "Reply sent, Sir.", "Welcome home, Sir.",
    "Checking the sky above you, Sir.", "Nothing new since my last answer, Sir.",
    // Executive-initiative openers and the interface/calendar confirmations.
    "Excellent choice, Sir.", "Allow me, Sir.", "Yes, Sir.", "Indeed, Sir.", "Very well, Sir.", "Absolutely, Sir.",
];
/// How much of what he said is kept on the disk, and how many of the newest lines in memory.
const KEPT_BYTES: u64 = 64 << 20;
const RECENT: usize = 12;

/// Rendered (48 kHz, mastered) clause audio, keyed by voice + speed + mood + text: what he says
/// a second time is kept beside the model, across restarts, and starts at once from then on
/// (2026-12-24: a quarter of his answers begin with a line he has said before, and making it
/// took 0.4 to 1.5 s). Only its index is in memory. The file holds no text, only a hash of it:
/// the renderer's stamp, then for each line its hash, how many samples follow, their own hash
/// and they themselves (none: it was said, that is all).
#[derive(Default)]
struct ClauseCache {
    file: Option<std::fs::File>,
    /// Where each kept line's samples begin in the file, how many there are, and their hash.
    kept: HashMap<u64, (u64, u32, u64)>,
    once: std::collections::HashSet<u64>,
    recent: std::collections::VecDeque<(u64, Arc<Vec<f32>>)>,
}

impl ClauseCache {
    fn key(voice: &str, speed: f32, mood: jai_voice_dsp::Mood, speech: &str) -> u64 {
        Self::hash(format!("{voice}|{}|{speed}|{}|{}|{}|{}|{}|{}", crate::phonemizer::manner(), mood.pitch_st, mood.range, mood.colour, mood.gain_db, mood.pause, speech.trim().to_lowercase()).as_bytes())
    }

    fn hash(bytes: &[u8]) -> u64 {
        let mut h = DefaultHasher::new();
        h.write(bytes);
        h.finish()
    }

    fn cacheable(speech: &str) -> bool {
        speech.split_whitespace().nth(14).is_none()
    }

    fn get(&mut self, key: u64) -> Option<Arc<Vec<f32>>> {
        if let Some((_, audio)) = self.recent.iter().find(|(k, _)| *k == key) {
            return Some(Arc::clone(audio));
        }
        let (at, samples, hash) = *self.kept.get(&key)?;
        let mut bytes = vec![0; samples as usize * 4];
        let file = self.file.as_mut()?;
        // (Never a line the disk has spoilt: that would be noise in his ears.)
        if file.seek(SeekFrom::Start(at)).and_then(|_| file.read_exact(&mut bytes)).is_err() || Self::hash(&bytes) != hash {
            warn!("[TTS] A kept line could not be read; it is made anew.");
            self.kept.remove(&key);
            return None;
        }
        Some(Arc::new(bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()))
    }

    /// He says it now: the second time it is kept.
    fn said(&mut self, key: u64, audio: &Arc<Vec<f32>>) {
        if !self.recent.iter().any(|(k, _)| *k == key) {
            self.recent.push_front((key, Arc::clone(audio)));
            self.recent.truncate(RECENT);
        }
        let again = !self.once.insert(key);
        self.write(key, if again && !self.kept.contains_key(&key) { audio } else { &[] });
    }

    fn write(&mut self, key: u64, audio: &[f32]) {
        let Some(file) = &mut self.file else { return };
        let samples: Vec<u8> = audio.iter().flat_map(|s| s.to_le_bytes()).collect();
        let hash = Self::hash(&samples);
        let record = [&key.to_le_bytes()[..], &(audio.len() as u32).to_le_bytes(), &hash.to_le_bytes(), &samples].concat();
        // (Appended in one piece; another J.A.I. may write to the same file.)
        match file.write_all(&record).and_then(|_| file.stream_position()) {
            Ok(end) if !audio.is_empty() => {
                self.kept.insert(key, (end - samples.len() as u64, audio.len() as u32, hash));
            }
            Ok(_) => {}
            Err(e) => {
                warn!("[TTS] What he says is no longer kept on disk ({e}).");
                self.file = None;
                self.kept.clear();
            }
        }
    }

    /// Takes up the lines this renderer made before, else begins a new file. One grown too large
    /// is written anew with what was said last.
    fn open(&mut self, path: &Path, stamp: &str) -> std::io::Result<()> {
        *self = Self::default();
        let mut last = HashMap::new();
        if let Ok(file) = std::fs::File::open(path) {
            let end = file.metadata()?.len();
            let mut file = std::io::BufReader::new(file);
            let mut head = vec![0; stamp.len()];
            if file.read_exact(&mut head).is_ok() && head == stamp.as_bytes() {
                let (mut at, mut record) = (head.len() as u64, [0; 20]);
                while file.read_exact(&mut record).is_ok() {
                    let key = u64::from_le_bytes(record[..8].try_into().unwrap_or_default());
                    let samples = u32::from_le_bytes(record[8..12].try_into().unwrap_or_default());
                    let hash = u64::from_le_bytes(record[12..].try_into().unwrap_or_default());
                    let next = at + 20 + u64::from(samples) * 4;
                    // (Cut short: he was stopped while he wrote it.)
                    if next > end {
                        break;
                    }
                    if samples > 0 {
                        self.kept.insert(key, (at + 20, samples, hash));
                        file.seek_relative(i64::from(samples) * 4)?;
                    }
                    self.once.insert(key);
                    last.insert(key, at);
                    at = next;
                }
                self.file = Some(std::fs::OpenOptions::new().read(true).append(true).open(path)?);
                if at == end && end <= KEPT_BYTES {
                    return Ok(());
                }
            }
        }
        let mut lines: Vec<(u64, u64)> = last.into_iter().map(|(key, at)| (at, key)).collect();
        lines.sort_unstable();
        let mut room = KEPT_BYTES / 2;
        let mut keep: Vec<(u64, Vec<f32>)> = Vec::new();
        for (_, key) in lines.into_iter().rev() {
            let bytes = self.kept.get(&key).map_or(0, |(_, samples, _)| u64::from(*samples) * 4);
            if bytes <= room {
                room -= bytes;
                keep.push((key, self.get(key).map(|audio| audio.to_vec()).unwrap_or_default()));
            }
        }
        *self = Self::default();
        let part = path.with_extension("part");
        std::fs::write(&part, stamp)?;
        self.file = Some(std::fs::OpenOptions::new().read(true).append(true).open(&part)?);
        for (key, audio) in keep.into_iter().rev() {
            self.once.insert(key);
            self.write(key, &audio);
        }
        std::fs::rename(part, path)
    }
}

/// Include the actual speaker tables, even if a voice was replaced under its old name.
fn renderer_stamp(k: &mut Kokoro, voice: &str, phonemizer: &Phonemizer) -> String {
    let mut h = DefaultHasher::new();
    (env!("JAI_SPEECH_BUILD"), ort::info(), phonemizer.backend_name(), k.legacy).hash(&mut h);
    if voice == JAI_VOICE {
        k.personal.as_ref().map(|p| &p.stamp).hash(&mut h);
    }
    let staged = matches!(k.model, Model::Staged { .. });
    staged.hash(&mut h);
    for name in [voice, LIVELY_VOICE, LEVEL_VOICE].iter().take(if staged { 3 } else { 1 }) {
        name.hash(&mut h);
        if let Ok(table) = k.voice(name) {
            table.len().hash(&mut h);
            for sample in table.iter() {
                sample.to_bits().hash(&mut h);
            }
        }
    }
    format!("{:016x}", h.finish())
}

/// Check large model files by path, size and modification time without reading them twice.
fn phrase_stamp(renderer: &str, cfg: &JaiConfig, voice: Option<&crate::fish_zero_shot_tts::ReferenceProfile>) -> String {
    let mut h = DefaultHasher::new();
    (renderer, cfg.tts_gpu, cfg.voice_f0_flatten.to_bits(), &cfg.espeak_path).hash(&mut h);
    let model = Path::new(&cfg.kokoro_model_path);
    for path in [model.to_owned(), model.with_file_name("kokoro_config.json"), PathBuf::from(&cfg.kokoro_voices_archive_path)] {
        path.hash(&mut h);
        std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok())).hash(&mut h);
    }
    format!("{:016x} {:?}", h.finish(), voice.map(|p| (&p.blend, p.flatten, p.source)))
}

/// A line of his song, 48 kHz, over the piano. He sings with his built-in voice, always: a private one may be modelled on
/// somebody who never agreed to sing.
pub(crate) fn sung(k: &mut Kokoro, phonemizer: &Phonemizer, line: &crate::sing::Line) -> Result<Vec<f32>, String> {
    let raw = k.sing(&phonemizer.phonemize(&line.words), JAI_VOICE_BLEND, line)?;
    Ok(line.over_the_piano(jai_voice_dsp::master(&raw, KOKORO_RATE, false, jai_voice_dsp::Mood::PLAIN)))
}

/// Phonemise + synthesise + post-process one clause (cache-aware).
fn render_clause(
    engine: &mut Engine,
    phonemizer: &Phonemizer,
    cache: &mut ClauseCache,
    speech: &str,
    voice: &str,
    speed: f32,
    mood: jai_voice_dsp::Mood,
    cancelled: &dyn Fn() -> bool,
) -> Option<Arc<Vec<f32>>> {
    if let (Some(line), Engine::Kokoro(k)) = (crate::sing::line(speech), &mut *engine) {
        match sung(k, phonemizer, &line) {
            Ok(audio) => return (!cancelled()).then(|| Arc::new(audio)),
            Err(e) => warn!("[TTS] He says it instead of singing: {e}"),
        }
    }
    let mut key = ClauseCache::cacheable(speech).then(|| ClauseCache::key(voice, speed, mood, speech));
    if let Some((key, hit)) = key.and_then(|k| Some((k, cache.get(k)?))) {
        cache.said(key, &hit);
        return Some(hit);
    }
    crate::mind_activity::chain(&["pronunciation_lexicon.rs", "phonemizer.rs", "tts.rs", "jai_voice_dsp.rs", "fish_zero_shot_tts.rs"]);
    let audio = match engine {
        // In one piece: Kokoro's melody spans what it is given ("Sir," synthesised on its own was
        // a sentence of its own, finished and flat).
        Engine::Kokoro(k) => {
            let personal = k.personal.as_deref_mut().filter(|_| voice == JAI_VOICE);
            let mix = personal.as_deref().map(|v| v.mix());
            let direct = personal.and_then(|v| match v.speak(speech, speed, mood, cancelled) {
                Ok(line) => line,
                Err(_) if cancelled() => None,
                Err(e) => {
                    // A transient failure must never replace a common reply on disk.
                    key = None;
                    tracing::debug!("[VOICE] Using backup speech for this clause ({e}).");
                    v.recording(speech, speed)
                }
            });
            if cancelled() {
                return None;
            }
            if let Some(line) = direct {
                finish_voice(line, speech, mood, &[], 0, mix)
            } else {
                let lean = phonemizer.words(&crate::prosody::stressed_words(speech), speech);
                let (raw, stress, said) = match k.speak(&phonemizer.phonemize(speech), voice, jai_voice_dsp::synthesis_speed(speed), mood, &lean) {
                    Ok(a) => a,
                    Err(e) => {
                        warn!("[TTS] Synthesis failed for '{speech}': {e}");
                        return None;
                    }
                };
                if raw.is_empty() || cancelled() {
                    return None;
                }
                if let Some(line) = k.personal.as_mut().filter(|_| mix.is_some()).and_then(|v| v.convert(&raw)) {
                    finish_voice(line, speech, mood, &stress, said, mix)
                } else {
                    if mix.is_some() {
                        key = None;
                    }
                    finish_clause_audio(raw, speech, mood, &stress, said)
                }
            }
        }
        Engine::Sapi => resample_voice(&sapi_synthesize(speech), KOKORO_RATE, jai_voice_dsp::MASTER_RATE),
        Engine::None => return None,
    };
    if audio.is_empty() || cancelled() {
        return None;
    }
    let audio = Arc::new(audio);
    if let Some(key) = key {
        cache.said(key, &audio);
    }
    Some(audio)
}

/// Re-creates Kokoro after the zero-VRAM standby.
fn reload_kokoro(cfg: &JaiConfig, engine: &mut Engine, unloaded: &mut bool) {
    let t0 = Instant::now();
    match Kokoro::live(cfg) {
        Ok(k) => {
            *engine = Engine::Kokoro(Box::new(k));
            *unloaded = false;
            crate::vram_guard::report_tts(true);
            info!("[TTS] Kokoro re-loaded in {} ms.", t0.elapsed().as_millis());
        }
        Err(e) => warn!("[TTS] Kokoro could not be re-loaded: {e}"),
    }
}

fn synth_worker(cfg: JaiConfig, inner: Arc<Inner>, rx: &mpsc::Receiver<Job>, events: UnboundedSender<TtsEvent>) {
    let phonemizer = Phonemizer::new(cfg.espeak_path.as_deref());
    crate::phonemizer::set_accent(&cfg.voice_accent);
    crate::models::wait();
    let mut engine = match Kokoro::live(&cfg) {
        Ok(k) => Engine::Kokoro(Box::new(k)),
        Err(e) => {
            error!("[TTS] Kokoro unavailable: {e}");
            if cfg!(windows) {
                warn!("[TTS] Falling back to Windows SAPI voices.");
                Engine::Sapi
            } else {
                Engine::None
            }
        }
    };
    if let Engine::Kokoro(k) = &mut engine {
        let voices = k.available_voices();
        if !voices.is_empty() {
            *inner.voices.write().unwrap_or_else(|e| e.into_inner()) = voices;
        }
        let t0 = Instant::now();
        let voice = inner.voice.read().unwrap_or_else(|e| e.into_inner()).clone();
        match k.synthesize(&phonemizer.phonemize("Sir."), &voice, cfg.kokoro_speed) {
            Ok(_) => info!("[TTS] Kokoro warm-up {} ms (G2P: {})", t0.elapsed().as_millis(), phonemizer.backend_name()),
            Err(e) => warn!("[TTS] Kokoro warm-up failed for voice '{voice}': {e}"),
        }
        crate::vram_guard::report_tts(true);
    }
    *inner.status.write().unwrap_or_else(|e| e.into_inner()) = match &engine {
        Engine::Kokoro(k) if k.personal.is_some() && cfg.kokoro_voice == JAI_VOICE => "private voice · local CPU".into(),
        Engine::Kokoro(_) => format!("kokoro + {}", phonemizer.backend_name()),
        Engine::Sapi => "windows sapi (fallback)".into(),
        Engine::None => "unavailable".into(),
    };

    let mut cache = ClauseCache::default();
    let phrase_file = Path::new(&cfg.kokoro_model_path).with_file_name("jai_phrases.cache");
    let mut warm_voice = String::new();
    let mut warm_next = 0usize;
    let mut started_generation = 0u64;
    // When the sound queued so far will have played (for what a stop cuts off: `SAID`).
    let mut joiner = ClauseJoiner::default();
    // Zero-VRAM standby: Kokoro is dropped (`Engine::None`, its ONNX session and any DirectML
    // buffers freed) and re-created on the next clause or wake-up.
    let mut unloaded = false;
    let mut last_job = Instant::now();
    let mut epoch = crate::vram_guard::flush_epoch();
    let mut retry_at: Option<Instant> = None;
    loop {
        let job = match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(job) => {
                last_job = Instant::now();
                if unloaded && matches!(job, Job::Clause { .. } | Job::Render { .. }) {
                    reload_kokoro(&cfg, &mut engine, &mut unloaded);
                }
                job
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let kokoro = matches!(engine, Engine::Kokoro(_));
                if kokoro || unloaded {
                    match crate::vram_guard::worker_action(kokoro, &mut epoch, last_job, retry_at) {
                        crate::vram_guard::WorkerAction::Unload => {
                            engine = Engine::None;
                            unloaded = true;
                            cache = ClauseCache::default();
                            warm_next = 0;
                            crate::vram_guard::report_tts(false);
                            info!("[TTS] Kokoro unloaded (zero-VRAM standby).");
                            continue;
                        }
                        crate::vram_guard::WorkerAction::Reload => {
                            reload_kokoro(&cfg, &mut engine, &mut unloaded);
                            retry_at = unloaded.then(|| Instant::now() + crate::vram_guard::RELOAD_BACKOFF);
                        }
                        crate::vram_guard::WorkerAction::Keep => {}
                    }
                }
                // Idle: pre-render one common phrase per tick for the current voice — never during
                // a turn, where a clause arriving mid-render would wait for it.
                if unloaded || inner.controls.turn_active.load(Ordering::Acquire) || !crate::platform::may_work_hard() {
                    continue;
                }
                let current = inner.voice.read().unwrap_or_else(|e| e.into_inner());
                if *current != warm_voice {
                    warm_voice.clone_from(&current);
                    warm_next = 0;
                }
                drop(current);
                let voice = &warm_voice;
                if let Some(phrase) = WARM_PHRASES.get(warm_next) {
                    if warm_next == 0 {
                        if let Engine::Kokoro(k) = &mut engine {
                            let stamp = phrase_stamp(&renderer_stamp(k, voice, &phonemizer), &cfg, crate::fish_zero_shot_tts::profile());
                            match cache.open(&phrase_file, &stamp) {
                                Ok(()) => tracing::debug!("[TTS] {} lines read from {}", cache.kept.len(), phrase_file.display()),
                                Err(e) => warn!("[TTS] What he says could not be kept on disk: {e}"),
                            }
                        }
                    }
                    warm_next += 1;
                    let speech = normalize_for_speech(phrase);
                    // (In the mood a reply will ask for it: "All done, Sir." is good news.)
                    let mood = jai_voice_dsp::Mood::of(phrase);
                    let speed = f32::from_bits(inner.speed.load(Ordering::Relaxed)) * mood.tempo;
                    let key = ClauseCache::key(voice, speed, mood, &speech);
                    if !cache.kept.contains_key(&key) {
                        // (Kept from the first time: he says these every day.)
                        cache.once.insert(key);
                        render_clause(&mut engine, &phonemizer, &mut cache, &speech, voice, speed, mood, &|| inner.controls.turn_active.load(Ordering::Acquire) || !crate::platform::may_work_hard());
                    }
                }
                continue;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        match job {
            Job::Clause { text, generation, released, mood } => {
                if generation != inner.generation.load(Ordering::Acquire) {
                    continue;
                }
                let t0 = Instant::now();
                // (A stream that rests is running again by the time the clause is ready.)
                inner.output.wake();
                inner.mirror.wake();
                let speech = normalize_for_speech(&text);
                let voice = inner.voice.read().unwrap_or_else(|e| e.into_inner()).clone();
                let mood = jai_voice_dsp::Mood::within(&text, mood);
                // At night he speaks a little slower, as one does late in the evening.
                let speed = f32::from_bits(inner.speed.load(Ordering::Relaxed)) * if crate::hud_feel::night_active() { NIGHT_TEMPO } else { 1.0 } * mood.tempo;
                let Some(audio48) = render_clause(&mut engine, &phonemizer, &mut cache, &speech, &voice, speed, mood, &|| generation != inner.generation.load(Ordering::Acquire))
                else {
                    continue;
                };
                let synth_ms = t0.elapsed().as_millis() as u64;
                if generation != inner.generation.load(Ordering::Acquire) {
                    continue;
                }
                let rate = inner.output.device_rate.load(Ordering::Acquire);
                inner.output.flushed();
                inner.mirror.flushed();
                inner.mirror.push_clause(&audio48);
                SAYING.lock().unwrap_or_else(|e| e.into_inner()).clone_from(&text);
                tap_voice(Some(&audio48));
                let mut audio = joiner.push(resample_voice(&audio48, jai_voice_dsp::MASTER_RATE, rate), generation, rate);
                // Sir hears him through the call: the speaker keeps the timing, not the voice.
                if voice_exclusive() {
                    audio.fill(0.0);
                }
                tracing::debug!("[TTS] '{speech}' → {:.2}s audio in {synth_ms} ms", audio48.len() as f32 / jai_voice_dsp::MASTER_RATE as f32);
                let plays_until = Instant::now() + Duration::from_secs_f32((inner.output.buffered() + audio.len()) as f32 / rate.max(1) as f32);
                {
                    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
                    if said.0 == generation {
                        if let Some(clause) = said.1.iter_mut().find(|(said, end)| end.is_none() && *said == text) {
                            clause.1 = Some(plays_until);
                        }
                    }
                }

                let mut offset = 0;
                let mut announced = started_generation == generation;
                while offset < audio.len() {
                    if generation != inner.generation.load(Ordering::Acquire) {
                        break;
                    }
                    let pushed = inner.output.push(&audio[offset..]);
                    offset += pushed;
                    if pushed > 0 && !announced {
                        announced = true;
                        started_generation = generation;
                        note_first_sound(released.elapsed());
                        inner.controls.set_speaking(true);
                        let _ = events.send(TtsEvent::PlaybackStarted { generation, synth_ms });
                    }
                    if offset < audio.len() {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                }
            }
            Job::Render { text, voice, reply } => {
                let voice = voice.map_or_else(|| inner.voice.read().unwrap_or_else(|e| e.into_inner()).clone(), str::to_string);
                let speed = f32::from_bits(inner.speed.load(Ordering::Relaxed));
                let mut splitter = ClauseSplitter::for_text();
                let mut clauses = splitter.push(&text);
                clauses.extend(splitter.flush());
                let mut audio = Vec::new();
                for clause in clauses {
                    let mood = jai_voice_dsp::Mood::of(&clause);
                    if let Some(a) = render_clause(&mut engine, &phonemizer, &mut cache, &normalize_for_speech(&clause), &voice, speed * mood.tempo, mood, &|| false) {
                        audio.extend_from_slice(&a);
                    }
                }
                let _ = reply.send(audio);
            }
            Job::Finish { generation } => {
                let mut tail = joiner.finish(generation);
                if voice_exclusive() {
                    tail.fill(0.0);
                }
                let mut offset = 0;
                while offset < tail.len() && generation == inner.generation.load(Ordering::Acquire) {
                    offset += inner.output.push(&tail[offset..]);
                    if offset < tail.len() { std::thread::sleep(Duration::from_millis(5)); }
                }
                while generation == inner.generation.load(Ordering::Acquire) && inner.output.buffered() > 0 {
                    std::thread::sleep(Duration::from_millis(10));
                }
                if generation == inner.generation.load(Ordering::Acquire) {
                    if inner.controls.is_speaking.load(Ordering::Acquire) {
                        inner.controls.set_speaking(false);
                    }
                    let _ = events.send(TtsEvent::PlaybackFinished { generation });
                }
            }
        }
    }
}

/// Emergency fallback on Linux: the espeak-ng program's own voice (22.05 kHz WAV on stdout, a
/// 44-byte header) at 24 kHz. Nothing when espeak-ng is not installed (sudo pacman -S espeak-ng).
#[cfg(not(windows))]
fn sapi_synthesize(text: &str) -> Vec<f32> {
    let Some(cli) = crate::apps::which("espeak-ng") else { return Vec::new() };
    match crate::shell::run_helper_blocking(&cli, ["-v", "en-gb", "--stdout", text], Duration::from_secs(30)) {
        Ok(out) if out.success() && out.stdout.len() > 44 => {
            let pcm: Vec<f32> = out.stdout[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            resample_voice(&pcm, 22_050, KOKORO_RATE)
        }
        _ => Vec::new(),
    }
}

/// Emergency fallback when Kokoro cannot load: Windows SAPI rendered to 24 kHz PCM.
#[cfg(windows)]
fn sapi_synthesize(text: &str) -> Vec<f32> {
    let safe = text.replace(['\'', '"', '`', '$'], " ");
    let script = format!(
        "Add-Type -AssemblyName System.Speech; $s=New-Object System.Speech.Synthesis.SpeechSynthesizer; \
         $m=New-Object System.IO.MemoryStream; \
         $f=New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(24000,[System.Speech.AudioFormat.AudioBitsPerSample]::Sixteen,[System.Speech.AudioFormat.AudioChannel]::Mono); \
         $s.SetOutputToAudioStream($m,$f); $s.Speak('{safe}'); $b=$m.ToArray(); [Console]::OpenStandardOutput().Write($b,0,$b.Length)"
    );
    match crate::shell::run_helper_blocking(Path::new("powershell"), ["-NoProfile", "-NonInteractive", "-Command", script.as_str()], Duration::from_secs(30)) {
        Ok(out) if out.success() => out
            .stdout
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect(),
        _ => Vec::new(),
    }
}

/// The two-sink fan-out, checked without opening a device (the exhaustive verifier's dual-sink
/// check): one clause goes to the speaker output and to the copy for Sir's call, each at its
/// own device rate and under one shared loudness; a sink that has no device takes nothing and
/// holds nothing up.
pub fn dual_sink_probe() -> Result<String, String> {
    let volume = Arc::new(AtomicU8::new(100));
    let speaker = Output::new(None, Arc::clone(&volume), false);
    let call = Output::new(None, Arc::clone(&volume), true);
    let clause: Vec<f32> = (0..jai_voice_dsp::MASTER_RATE / 2).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
    call.push_clause(&clause);
    if call.buffered() != 0 {
        return Err("a sink without a device queued audio".to_string());
    }
    // The ring buffers a device would drain; the consumers stay alive for the check.
    let mut drains = Vec::new();
    for (out, rate) in [(&speaker, 48_000u32), (&call, 44_100)] {
        let (producer, consumer) = HeapRb::<f32>::new(rate as usize * 4).split();
        *out.producer.lock().unwrap_or_else(|e| e.into_inner()) = Some(producer);
        out.device_rate.store(rate, Ordering::Release);
        drains.push(consumer);
    }
    for out in [&speaker, &call] {
        out.push_clause(&clause);
    }
    let (to_speaker, to_call) = (speaker.buffered() as i64, call.buffered() as i64);
    if (to_speaker - 24_000).abs() > 2 || (to_call - 22_050).abs() > 2 {
        return Err(format!("half a second of speech became {to_speaker} samples at 48 kHz and {to_call} at 44.1 kHz"));
    }
    if !Arc::ptr_eq(&speaker.volume, &call.volume) || !call.mirror || speaker.mirror {
        return Err("the two sinks do not share one loudness".to_string());
    }
    drop(drains);
    Ok(format!("one clause reaches both sinks: {to_speaker} samples at 48 kHz for the speaker, {to_call} at 44.1 kHz for the call, one loudness"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phone app plays what the PC renders: a plain 24 kHz mono 16-bit WAV.
    #[test]
    fn the_phones_speech_is_a_plain_wav_of_24_khz_mono_16_bit() {
        let wav = wav_i16(&[0.0, 0.5, -0.5, 2.0], KOKORO_RATE);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize, wav.len() - 8);
        assert_eq!(u16::from_le_bytes(wav[20..22].try_into().unwrap()), 1, "PCM");
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into().unwrap()), 1, "mono");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 24_000);
        assert_eq!(u32::from_le_bytes(wav[28..32].try_into().unwrap()), 48_000);
        assert_eq!(u16::from_le_bytes(wav[34..36].try_into().unwrap()), 16);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into().unwrap()), 8);
        let samples: Vec<i16> = wav[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        assert_eq!(samples, vec![0, 16384, -16384, 32767]);
        assert_eq!(wav_i16(&[], KOKORO_RATE).len(), 44);
    }

    /// Sir, 2026-11-26: over speakers "he hears himself and responds to himself". What Whisper
    /// makes of his own voice is mostly his own words; Sir speaking over him is not.
    #[test]
    fn his_own_words_heard_back_are_an_echo_and_sirs_are_not() {
        let said = "The weather in Musterstadt is sunny, Sir, with twenty degrees this afternoon.";
        for echo in ["the weather in Musterstadt is sunny", "Weather in Musterstadt. Sunny with twenty degrees.", "with twenty degrees this afternoon"] {
            assert!(echo_of(echo, said), "{echo}");
        }
        for sir in ["Stop.", "stop talking", "No, that's wrong", "What about tomorrow?", "open the weather window", "sunny"] {
            assert!(!echo_of(sir, said), "{sir}");
        }
        assert!(!echo_of("the weather in Musterstadt", ""), "nothing said, no echo");
    }

    /// Cut off mid-reply, he keeps what was not heard from the start of the sentence that was
    /// playing; a reply heard to its end leaves nothing.
    #[test]
    fn a_stop_keeps_the_rest_from_the_start_of_its_sentence() {
        let now = Instant::now();
        let (past, later) = (now - Duration::from_secs(1), now + Duration::from_secs(1));
        let reply = |ends: [Option<Instant>; 4]| ["Your calendar is clear.", "Tomorrow at nine,", "you have maths,", "then sport."].into_iter().map(str::to_string).zip(ends).collect::<Vec<_>>();
        assert_eq!(cut_from(&reply([Some(past), Some(past), Some(later), None]), now).as_deref(), Some("Tomorrow at nine, you have maths, then sport."));
        assert_eq!(cut_from(&reply([Some(later), None, None, None]), now).as_deref(), Some("Your calendar is clear. Tomorrow at nine, you have maths, then sport."));
        assert_eq!(cut_from(&reply([Some(past); 4]), now), None);
        *CUT.lock().unwrap() = Some((now, "then sport.".into()));
        assert_eq!(cut_off(Duration::from_secs(30)).as_deref(), Some("then sport."));
        assert_eq!(cut_off(Duration::from_secs(30)), None, "said once");
    }

    /// Somebody speaks over him and does not mean him: silence where he was, then his words from
    /// his last pause on and all that was queued, not a sample lost.
    #[test]
    fn spoken_over_he_waits_and_takes_the_phrase_up_again() {
        let rate = 8_000;
        let mut his = Patience::new(rate);
        // A phrase, a pause of 100 ms and the next phrase.
        let said: Vec<f32> = (0..rate).map(|i| if (3_000..3_800).contains(&i) { 0.0 } else { 0.5 + i as f32 * 1e-5 }).collect();
        let mut queue = said.iter().copied().chain(std::iter::repeat(0.1));
        let mut heard = |his: &mut Patience, held: bool, samples: usize| (0..samples).map(|_| his.next(held, || queue.next())).collect::<Vec<f32>>();
        assert_eq!(heard(&mut his, false, 7_000), said[..7_000]);
        assert!(his.stopped().is_none(), "a stop drops what is queued");
        let waits = heard(&mut his, true, rate);
        assert!(waits[0] > 0.5 && waits[200] < 0.3 && waits[400..].iter().all(|s| *s == 0.0), "he fades out in 50 ms and waits");
        let again = heard(&mut his, false, 4_000);
        let from = again.iter().position(|s| *s != 0.0).expect("he goes on");
        assert!(from <= 240, "from the end of his pause: {from}");
        assert_eq!(again[from..], said[3_800..7_800 - from]);
        // Spoken over while he says it again: the phrase from its beginning once more.
        heard(&mut his, true, 1_000);
        let first = heard(&mut his, false, 500);
        heard(&mut his, true, 1_000);
        assert_eq!(heard(&mut his, false, 500), first);
        // Told to stop while he waits: nothing of it comes back.
        heard(&mut his, true, 1_000);
        assert_eq!((his.stopped(), his.left()), (Some(0), 0));
        assert_eq!(his.next(false, || Some(0.25)), 0.25);
    }


    /// A reply's first clause to its first sound: the median of the last twenty, and how many
    /// missed the 250 ms budget.
    #[test]
    fn the_gap_to_the_first_sound_is_kept_against_its_budget() {
        for ms in [120, 180, 900, 200, 240] {
            note_first_sound(Duration::from_millis(ms));
        }
        assert_eq!(first_sound(), Some((200, 1)));
        for _ in 0..30 {
            note_first_sound(Duration::from_millis(100));
        }
        assert_eq!(first_sound(), Some((100, 0)), "only the last twenty count");
    }

    /// Talked over, his voice fades out over 50 ms instead of stopping dead, and only the speech
    /// that was queued then is dropped.
    /// A warm phrase too long to keep was "new" at every start and rewrote the phrase file.
    #[test]
    fn every_warm_phrase_can_be_kept() {
        for phrase in WARM_PHRASES {
            assert!(ClauseCache::cacheable(&normalize_for_speech(phrase)), "{phrase}");
        }
    }

    #[test]
    fn common_phrases_are_kept_on_disk_for_the_same_renderer() {
        let path = std::env::temp_dir().join(format!("jai_phrases_test_{}.cache", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let key = |line| ClauseCache::key("bf_fable", 1.0, jai_voice_dsp::Mood::PLAIN, line);
        let (yes, done, long) = (key("Yes, Sir?"), key("Done, Sir."), key("Something else."));
        let audio = |samples: &[f32]| Arc::new(samples.to_vec());
        let open = |stamp: &str| {
            let mut cache = ClauseCache::default();
            cache.open(&path, stamp).unwrap();
            cache
        };
        let mut cache = open("build 1");
        cache.said(yes, &audio(&[0.25, -0.5, 1.0]));
        assert!(cache.kept.is_empty(), "said once: only remembered as said");
        assert!(cache.get(yes).is_some(), "and at hand while it is new");
        // The second time, a restart later, it is kept.
        let mut cache = open("build 1");
        assert!(cache.get(yes).is_none());
        cache.said(yes, &audio(&[0.25, -0.5, 1.0]));
        cache.said(done, &audio(&[0.125; 3]));
        cache.said(done, &audio(&[0.125; 3]));
        cache.said(yes, &audio(&[0.25, -0.5, 1.0]));
        let mut cache = open("build 1");
        assert_eq!(cache.kept.len(), 2);
        assert_eq!(cache.get(yes).as_deref(), Some(&vec![0.25, -0.5, 1.0]));
        assert_eq!(cache.get(done).as_deref(), Some(&vec![0.125; 3]));
        // (Read, then written on: the next line lands at the end.)
        cache.once.insert(long);
        cache.said(long, &audio(&[0.75; 4]));
        cache.recent.clear();
        assert_eq!(cache.get(long).as_deref(), Some(&vec![0.75; 4]));
        // A file cut short keeps what is whole, and goes on from there.
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() - 2]).unwrap();
        let mut cache = open("build 1");
        assert_eq!((cache.kept.len(), cache.get(long)), (2, None));
        cache.once.insert(long);
        cache.said(long, &audio(&[0.75; 4]));
        let mut cache = open("build 1");
        assert_eq!((cache.kept.len(), cache.get(long).as_deref(), cache.get(yes).as_deref()), (3, Some(&vec![0.75; 4]), Some(&vec![0.25, -0.5, 1.0])));
        // Spoilt on the disk, a line is made anew and never played.
        let mut bytes = std::fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(cache.get(long), None);
        assert!(!cache.kept.contains_key(&long));
        assert!(open("build 2").kept.is_empty(), "another renderer's voice is not used");
        assert!(open("build 1").kept.is_empty(), "nor kept beside the new one");
        // Grown too large, it goes on with what was said last.
        let mut cache = open("build 1");
        let second = audio(&vec![0.5; 48_000 * 8]);
        for n in 0..50 {
            cache.once.insert(n);
            cache.said(n, &second);
        }
        cache.recent.clear();
        cache.said(3, &second);
        assert!(std::fs::metadata(&path).unwrap().len() > KEPT_BYTES);
        let mut cache = open("build 1");
        assert!(std::fs::metadata(&path).unwrap().len() <= KEPT_BYTES / 2 + 4096);
        assert!(cache.get(3).is_some_and(|a| a == second) && cache.get(49).is_some_and(|a| a == second) && cache.get(4).is_none());
        let _ = std::fs::remove_file(&path);
        assert!(open("build 1").kept.is_empty(), "no file, nothing kept");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn common_phrases_follow_replaced_files_and_exact_speed() {
        let path = std::env::temp_dir().join(format!("jai_model_{}.onnx", std::process::id()));
        let mut cfg = JaiConfig { kokoro_model_path: path.to_string_lossy().into_owned(), ..Default::default() };
        std::fs::write(&path, b"one").unwrap();
        let stamp = phrase_stamp(env!("JAI_SPEECH_BUILD"), &cfg, None);
        cfg.history_turns += 1;
        assert_eq!(stamp, phrase_stamp(env!("JAI_SPEECH_BUILD"), &cfg, None));
        std::fs::write(&path, b"another model").unwrap();
        assert_ne!(stamp, phrase_stamp(env!("JAI_SPEECH_BUILD"), &cfg, None));
        let _ = std::fs::remove_file(path);
        let key = |speed| ClauseCache::key("bf_fable", speed, jai_voice_dsp::Mood::PLAIN, "Done, Sir.");
        assert_ne!(key(1.002), key(1.003));
    }

    #[test]
    fn kept_phrases_belong_to_the_voice_and_model_that_rendered_them() {
        use crate::fish_zero_shot_tts::{F0Stats, ReferenceProfile, MEL_BANDS};
        let measured = |blend: &str, modified: u64| ReferenceProfile {
            envelope_db: [-30.0; MEL_BANDS],
            rms_db: -20.0,
            crest_db: 12.0,
            speech_secs: 4.0,
            f0: F0Stats { mean_hz: 110.0, median_hz: 108.0, std_st: 2.0, voiced_ratio: 0.6 },
            blend: Some(blend.to_string()),
            flatten: Some(0.3),
            source: (96_000, modified),
        };
        let cfg = JaiConfig { kokoro_model_path: crate::models::KOKORO_V1_MODEL.to_string(), ..JaiConfig::default() };
        let clip = measured("bm_fable:0.5+bm_lewis:0.5", 1_763_000_000);
        let stamp = phrase_stamp("build 1", &cfg, Some(&clip));
        assert_eq!(stamp, phrase_stamp("build 1", &cfg, Some(&measured("bm_fable:0.5+bm_lewis:0.5", 1_763_000_000))), "the same build and voice keep their phrases");
        assert_ne!(stamp, phrase_stamp("build 2", &cfg, Some(&clip)), "another build");
        assert_ne!(stamp, phrase_stamp("build 1", &cfg, Some(&measured("bm_fable:0.75+bm_george:0.25", 1_763_000_000))), "a new calibration");
        assert_ne!(stamp, phrase_stamp("build 1", &cfg, Some(&measured("bm_fable:0.5+bm_lewis:0.5", 1_763_086_400))), "another clip");
        assert_ne!(stamp, phrase_stamp("build 1", &cfg, None), "no clip");
        let other = JaiConfig { kokoro_model_path: crate::models::KOKORO_V019_MODEL.to_string(), ..cfg.clone() };
        assert_ne!(stamp, phrase_stamp("build 1", &other, Some(&clip)), "another model");
        let other = JaiConfig { voice_f0_flatten: 0.5, ..cfg.clone() };
        assert_ne!(stamp, phrase_stamp("build 1", &other, Some(&clip)), "Sir's own flattening");
    }

    #[test]
    fn a_stop_fades_out_and_drops_only_the_old_speech() {
        assert_eq!(SoftStop::new(0, 2400), None, "nothing playing: nothing to fade");
        let mut stop = SoftStop::new(100_000, 2400);
        assert_eq!(stop.map(|s| s.drop), Some(97_600));
        let mut gains = Vec::new();
        while let Some(s) = stop {
            let (gain, next) = s.step();
            gains.push(gain);
            stop = next;
        }
        assert_eq!(gains.len(), 2400, "50 ms at 48 kHz");
        assert_eq!(gains[0], 1.0);
        assert!(gains.windows(2).all(|w| w[1] < w[0]) && gains[2399] < 0.001, "an even ramp down to silence");
        // A clip shorter than the fade fades over what is left of it.
        assert_eq!(SoftStop::new(300, 2400), Some(SoftStop { left: 300, total: 300, drop: 0 }));
    }

    #[test]
    fn the_discord_copy_gets_every_clause_at_its_own_rate_and_stops_with_him() {
        let mirror = Output::new(None, Arc::new(AtomicU8::new(100)), true);
        let clause: Vec<f32> = (0..jai_voice_dsp::MASTER_RATE / 2).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        // No device: nothing is queued (and nothing blocks the speaker).
        mirror.push_clause(&clause);
        assert_eq!(mirror.buffered(), 0);
        // A 44.1 kHz virtual cable: half a second at its rate.
        let (producer, consumer) = HeapRb::<f32>::new(44_100 * 30).split();
        *mirror.producer.lock().unwrap() = Some(producer);
        mirror.device_rate.store(44_100, Ordering::Release);
        mirror.push_clause(&clause);
        let queued = mirror.buffered() as i64;
        assert!((queued - 22_050).abs() <= 2, "{queued} samples at 44.1 kHz");
        assert!(mirror.mirror && std::ptr::eq(mirror.level, &MIRROR_LEVEL));
        assert!(std::ptr::eq(Output::new(None, Arc::new(AtomicU8::new(100)), false).level, &OUTPUT_LEVEL));
        drop(consumer);
    }

    #[test]
    fn german_words_survive_speech_normalisation() {
        // Kept for the bilingual phonemizer, never translated ("Advanced Mathematics") or
        // respelled ("Mueller").
        assert_eq!(normalize_for_speech("You have LK Mathematik first."), "You have LK Mathematik first.");
        assert_eq!(normalize_for_speech("Then Geschichte with Herr Müller."), "Then Geschichte with Herr Müller.");
        assert_eq!(normalize_for_speech("Today is **Arme**, 5 GB free."), "Today is Arme, 5 gigabytes free.");
    }

    #[test]
    fn breaths_follow_punctuation_and_the_film_beats() {
        let after = |end: &str| breath_ms(&format!("{}{end}", "a".repeat(45 - end.chars().count())));
        assert_eq!((after("done."), after("first,"), after("and then")), (350, 150, 40));
        assert_eq!((after("shall I?"), after("splendid!"), after("well…"), after("quite.\"")), (400, 330, 500, 350), "a question waits longest");
        // A short line takes less breath than a long one.
        let long = "I looked through all of your files and found two that nobody has opened since the spring.";
        assert!(breath_ms("Done.") < 280 && breath_ms(long) > 430, "{} and {}", breath_ms("Done."), breath_ms(long));
        assert_eq!((breath_ms("On it, Sir."), breath_ms("Checking."), breath_ms("Sir,")), (120, 120, 120), "the film's quick beats");
    }

    fn stream(tokens: &[&str]) -> Vec<String> {
        let mut s = ClauseSplitter::new();
        let mut out: Vec<String> = tokens.iter().flat_map(|t| s.push(t)).collect();
        out.extend(s.flush());
        out
    }

    #[test]
    fn the_opener_leaves_at_once_so_speech_starts_early() {
        let mut s = ClauseSplitter::new();
        assert_eq!(s.push("Right away, Sir. "), vec!["Right away, Sir."], "a pre-rendered opener plays immediately");
        assert!(s.push("Opening your favourite").is_empty());
        assert_eq!(s.push(" Spotify playlist now. Enjoy"), vec!["Opening your favourite Spotify playlist now."]);
        assert_eq!(s.flush().as_deref(), Some("Enjoy"));
    }

    #[test]
    fn vocative_sir_is_never_split_off() {
        // Streaming: 3 words before the comma, but ", Sir." must stay attached.
        let mut s = ClauseSplitter::new();
        assert!(s.push("Let me check,").is_empty());
        assert!(s.push(" S").is_empty(), "could still become 'Sir'");
        assert!(s.push("ir.").is_empty(), "a full stop needs look-ahead");
        assert_eq!(s.push(" The"), vec!["Let me check, Sir."]);
        assert_eq!(s.flush().as_deref(), Some("The"));
        // Four words at a comma leave at once (after the look-ahead for "Sir"); three wait.
        let mut s = ClauseSplitter::new();
        assert_eq!(s.push("The weather in Berlin, "), Vec::<String>::new());
        assert_eq!(s.push("according to"), vec!["The weather in Berlin,"]);
        let mut s = ClauseSplitter::new();
        assert_eq!(s.push("In Berlin, "), Vec::<String>::new());
        assert!(s.push("it is").is_empty());
    }

    #[test]
    fn complete_texts_split_at_sentences_with_the_opener_first() {
        let mut s = ClauseSplitter::for_text();
        let mut out = s.push("Let me check, Sir. It's 21 minutes to 6 in the afternoon, Sir.");
        out.extend(s.flush());
        assert_eq!(out, vec!["Let me check, Sir.", "It's 21 minutes to 6 in the afternoon, Sir."]);
    }

    #[test]
    fn long_first_sentences_are_cut_at_a_breath() {
        let mut s = ClauseSplitter::new();
        let out = s.push("I have collapsed the audio devices panel the skills panel and the telemetry sidebar for a clean workspace ");
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0], "I have collapsed the audio devices panel", "cut before the article at eight words");
        assert_eq!(s.flush().as_deref(), Some("the skills panel and the telemetry sidebar for a clean workspace"));
        let mut s = ClauseSplitter::new();
        let out = s.push("Your next lesson is maths and then you have history with Mr Smith ");
        assert_eq!(out, vec!["Your next lesson is maths"], "a conjunction wins over an article");
    }

    #[test]
    fn voice_blends_parse_with_weights() {
        assert_eq!(
            voice_components(JAI_VOICE_BLEND),
            vec![("bm_fable".to_string(), 0.75), ("bm_george".to_string(), 0.25)]
        );
        assert_eq!(voice_components("bm_george, bm_lewis"), vec![("bm_george".to_string(), 1.0), ("bm_lewis".to_string(), 1.0)]);
        assert!(voice_components("bm_george:-1+:2").is_empty());
    }

    #[test]
    fn bracketed_notes_tags_and_stage_directions_are_never_spoken() {
        let raw = "<think>plan</think>Natürlich, Sir. [Answered your request with varied phrasing as per instructions.] *clears throat* Done. (Note: internal) [TOOL_CALL: x] See https://example.org now.";
        let clean = sanitize_for_display_and_speech(raw);
        assert_eq!(clean, "Natürlich, Sir. Done. See now.");
        // The same text split into arbitrary streaming pieces gives the same result.
        let mut f = MetaStreamFilter::new();
        let mut streamed = String::new();
        let chars: Vec<char> = raw.chars().collect();
        for piece in chars.chunks(3) {
            streamed.push_str(&f.push(&piece.iter().collect::<String>()));
        }
        streamed.push_str(&f.flush());
        assert_eq!(streamed, clean);
        assert_eq!(sanitize_for_display_and_speech("[CMD: open spotify] Opening Spotify, Sir."), "Opening Spotify, Sir.");
        assert_eq!(sanitize_for_display_and_speech("The ratio is 3 * 4 (roughly)."), "The ratio is 3 * 4 (roughly).");
        assert_eq!(sanitize_for_display_and_speech("I recommend *The Grand Budapest Hotel*, Sir. *Smiles warmly.* It is *buenos días* there."), "I recommend The Grand Budapest Hotel, Sir. It is buenos días there.");
    }

    /// His real voice in its three stages (skipped where the model is not on disk): a mood's
    /// pitch, melody and tempo are in the sound itself, and a word he leans on is found among
    /// the phonemes and takes longer.
    #[test]
    fn a_mood_is_heard_in_his_real_voice() {
        use jai_voice_dsp::Mood;
        let cfg = JaiConfig::default();
        if !Path::new(&cfg.kokoro_model_path).exists() {
            return;
        }
        let mut kokoro = Kokoro::load(&cfg).expect("Kokoro in models/");
        assert!(matches!(kokoro.model, Model::Staged { .. }), "the stock model is cut into its stages");
        let phonemizer = Phonemizer::new(cfg.espeak_path.as_deref());
        let line = "I have looked at the numbers again, Sir, and they are exactly what we expected.";
        let (ipa, lean) = (phonemizer.phonemize(line), phonemizer.words(&crate::prosody::stressed_words(line), line));
        let mut say = |mood: Mood, lean: &[String]| {
            let (audio, spans, said) = kokoro.speak(&ipa, &cfg.kokoro_voice, cfg.kokoro_speed * mood.tempo, mood, lean).expect("speech");
            // (A tinted mood says where its last sound ends; his own manner leaves that to the trim.)
            assert!(if mood.colour == 0.0 { said == 0 } else { said > audio.len() / 2 && said <= audio.len() }, "{said} of {}", audio.len());
            let pitch = crate::fish_zero_shot_tts::f0_stats(&crate::fish_zero_shot_tts::pitch_track(&audio, KOKORO_RATE)).expect("a voice");
            (audio, spans, pitch)
        };
        let [(calm, none, calm_pitch), (excited, _, excited_pitch), (grave, _, grave_pitch)] = [Mood::PLAIN, Mood::EXCITED, Mood::GRAVE].map(|mood| say(mood, &[]));
        let above = |pitch: &crate::fish_zero_shot_tts::F0Stats| 12.0 * (pitch.median_hz / calm_pitch.median_hz).log2();
        println!("calm {:.0} Hz ± {:.2} st, {} samples; excited {:+.2} st ± {:.2}, {}; grave {:+.2} st ± {:.2}, {}", calm_pitch.median_hz, calm_pitch.std_st, calm.len(), above(&excited_pitch), excited_pitch.std_st, excited.len(), above(&grave_pitch), grave_pitch.std_st, grave.len());
        assert!((1.0..4.5).contains(&above(&excited_pitch)) && (-3.5..-0.7).contains(&above(&grave_pitch)), "higher in excitement, lower in a grave matter");
        assert!(excited_pitch.std_st > grave_pitch.std_st, "and the melody wider");
        assert!(excited.len() < calm.len() && calm.len() < grave.len(), "quicker and slower");
        // "exactly" leant on: found, inside the sound, and longer than said plainly.
        let (leant, spans, _) = say(Mood::PLAIN, &lean);
        assert!(none.is_empty() && spans.len() == 1 && spans[0].0 < spans[0].1 && spans[0].1 <= leant.len(), "{spans:?}");
        assert!(leant.len() >= calm.len() + crate::prosody::FRAME, "{} against {}", leant.len(), calm.len());
        assert_eq!(kokoro.synthesize(&ipa, &cfg.kokoro_voice, cfg.kokoro_speed).map(|a| a.len()), Ok(calm.len()), "a plain line is the calm one");
    }

    /// Each mood in his real voice, for the ear, beside the same lines said plain:
    /// `cargo test --release mood_samples -- --ignored` writes `target/voice-samples/<mood>.wav`
    /// and `<mood>-plain.wav` (the models in `models/`).
    #[test]
    #[ignore]
    fn mood_samples() {
        let cfg = JaiConfig::default();
        let kokoro = Kokoro::load(&cfg).expect("Kokoro in models/");
        let (mut engine, phonemizer) = (Engine::Kokoro(Box::new(kokoro)), crate::phonemizer::Phonemizer::new(cfg.espeak_path.as_deref()));
        let mut cache = ClauseCache::default();
        let lines = [
            ("calm", "Your next meeting is at three, Sir. The room is booked."),
            ("warm", "Good evening, Sir. It's good to have you back."),
            ("cheerful", "The build passed on the first try, Sir. Not a single error."),
            ("excited", "We did it, Sir! The engine runs twice as fast now!"),
            ("amused", "That's the fourth time you've asked today, Sir. I'm starting to think you enjoy the answer."),
            ("concerned", "Your graphics card is running extremely hot, Sir. Perhaps give it a minute."),
            ("serious", "The backup drive has stopped responding, Sir. Today's files are saved absolutely nowhere else."),
            ("sorry", "I'm afraid the parcel won't come today, Sir. The courier has moved it to Monday."),
            ("german-warm", "Guten Abend, Sir. Ich habe die Unterlagen für morgen früh vorbereitet."),
            ("german-serious", "Die Grafikkarte läuft wirklich sehr heiß, Sir. Vielleicht sollten wir eine Pause machen."),
            ("french-warm", "Bonsoir, Sir. Le dîner sera prêt dans une demi-heure."),
            ("spanish-warm", "Buenas tardes, Sir. La cena estará lista en media hora."),
            ("italian-warm", "Buonasera, Sir. La cena sarà pronta tra mezz'ora."),
            ("american-calm", "Good evening, Sir. The water in the bottle is getting hotter, and your car is parked outside."),
            ("scottish-calm", "Good evening, Sir. The water in the bottle is getting hotter, and your car is parked outside."),
        ];
        let dir = std::path::Path::new("target/voice-samples");
        std::fs::create_dir_all(dir).unwrap();
        for (name, line) in lines {
            // (A sample named for an accent is said in it; this test runs alone.)
            if crate::phonemizer::set_accent(name).is_none() {
                crate::phonemizer::set_accent("british");
            }
            let mood = jai_voice_dsp::Mood::named(name.rsplit('-').next().unwrap()).unwrap();
            for (file, reply) in [(format!("{name}.wav"), Some(mood)), (format!("{name}-plain.wav"), None)] {
                let mut splitter = ClauseSplitter::for_text();
                let mut clauses = splitter.push(line);
                clauses.extend(splitter.flush());
                let mut audio = Vec::new();
                for clause in clauses {
                    let mood = reply.map_or(jai_voice_dsp::Mood::PLAIN, |m| jai_voice_dsp::Mood::within(&clause, Some(m)));
                    audio.extend_from_slice(&render_clause(&mut engine, &phonemizer, &mut cache, &normalize_for_speech(&clause), &cfg.kokoro_voice, cfg.kokoro_speed * mood.tempo, mood, &|| false).expect("speech"));
                }
                std::fs::write(dir.join(&file), wav_i16(&audio, jai_voice_dsp::MASTER_RATE)).unwrap();
                println!("{file}: {:.1} s", audio.len() as f32 / jai_voice_dsp::MASTER_RATE as f32);
            }
        }
    }

    /// The reply's opening mood tag ("[warm]") is taken for the voice and never shown or said,
    /// however the stream cuts it; a tag later on, or a word that is no mood, names none.
    #[test]
    fn the_replys_mood_tag_goes_to_the_voice_only() {
        for size in [1, 2, 3, 7, 40] {
            let mut filter = MetaStreamFilter::new();
            let (mut shown, mut mood) = (String::new(), None);
            let chars: Vec<char> = " [Cheerful] Good news, Sir: it passed.".chars().collect();
            for piece in chars.chunks(size) {
                shown.push_str(&filter.push(&piece.iter().collect::<String>()));
                mood = mood.or(filter.take_mood());
            }
            shown.push_str(&filter.flush());
            assert_eq!((shown.as_str(), mood), ("Good news, Sir: it passed.", Some(jai_voice_dsp::Mood::BRIGHT)), "{size} at a time");
        }
        // The word without its brackets, before a sentence of its own.
        for size in [1, 3, 40] {
            for (raw, shown, mood) in [("calm You could bake them.", "You could bake them.", Some(jai_voice_dsp::Mood::PLAIN)), ("warm milk helps.", "warm milk helps.", None), ("calm", "calm", None)] {
                let mut filter = MetaStreamFilter::new();
                let mut out: String = raw.chars().collect::<Vec<char>>().chunks(size).map(|piece| filter.push(&piece.iter().collect::<String>())).collect();
                let heard = filter.take_mood();
                out.push_str(&filter.flush());
                assert_eq!((out.as_str(), heard), (shown, mood), "{raw}, {size} at a time");
            }
        }
        for (raw, shown) in [("Done, Sir. [warm]", "Done, Sir."), ("[Answered as asked] Done.", "Done.")] {
            let mut filter = MetaStreamFilter::new();
            let mut out = filter.push(raw);
            out.push_str(&filter.flush());
            assert_eq!((out.as_str(), filter.take_mood()), (shown, None), "{raw}");
        }
    }

    /// "The current temperature inBerlin is 7°C" (silent session, 2026-11-06): whatever the
    /// model wraps a word in, taking the wrapping away must leave the words apart, in one piece
    /// and in a stream cut anywhere.
    #[test]
    fn taking_the_markup_away_never_glues_two_words() {
        let clean = "The current temperature in Berlin is 7°C, feeling like 4°C.";
        for raw in [
            "The current temperature in **Berlin** is 7°C, feeling like 4°C.",
            "The current temperature in *Berlin* is 7°C, feeling like 4°C.",
            "The current temperature in __Berlin__ is 7°C, feeling like 4°C.",
            "The current temperature in `Berlin` is 7°C, feeling like 4°C.",
            "The current temperature in\u{a0}Berlin is 7°C, feeling like 4°C.",
            "The current temperature in\u{200b} Berlin is 7°C, feeling like 4°C.",
            "The current temperature in \u{200b}Berlin is 7°C, feeling like 4°C.",
            "The current temperature in\u{200b}Berlin is 7°C, feeling like 4°C.",
            "The current temperature in\u{2060}Berlin is 7°C, feel\u{00ad}ing like 4°C.",
            "The current temperature in\tBerlin is 7°C, feeling like 4°C.",
            "The current temperature in\nBerlin is 7°C, feeling like 4°C.",
        ] {
            // (A code span keeps its ticks on screen, and underscore emphasis is only taken away
            // from the finished reply: neither is a glued word.)
            let words = |text: &str| text.replace(['`', '_'], "").split_whitespace().collect::<Vec<_>>().join(" ");
            assert_eq!(words(&sanitize_for_display_and_speech(raw)), clean, "{raw:?} in one piece");
            for size in [1, 2, 3, 5, 7, 11] {
                let mut filter = MetaStreamFilter::new();
                let mut streamed = String::new();
                let chars: Vec<char> = raw.chars().collect();
                for piece in chars.chunks(size) {
                    streamed.push_str(&filter.push(&piece.iter().collect::<String>()));
                }
                streamed.push_str(&filter.flush());
                assert_eq!(words(&streamed), clean, "{raw:?} streamed {size} characters at a time: {streamed:?}");
            }
        }
    }

    /// Repro (silent session, 2026-11-06): a joke that slipped into Chinese half way through.
    #[test]
    fn the_models_chinese_never_reaches_the_voice_or_the_screen() {
        let raw = "Why was the math book sad?因为它没有封面（它是一本无解的书）。但这可能不是您期望听到的答案，让我们来个更轻松一点的吧：Why did the chicken cross the road? To get to the other side!  哪个笑话更适合您？";
        let chars: Vec<char> = raw.chars().collect();
        for size in [1, 2, 3, 5, 7, 11, chars.len()] {
            let mut filter = MetaStreamFilter::new();
            let mut streamed = String::new();
            for piece in chars.chunks(size) {
                streamed.push_str(&filter.push(&piece.iter().collect::<String>()));
            }
            streamed.push_str(&filter.flush());
            assert_eq!(streamed.trim(), "Why was the math book sad? Why did the chicken cross the road? To get to the other side!", "{size} characters at a time");
        }
        // A reply of nothing else leaves nothing, so the turn's own retry takes over.
        let mut filter = MetaStreamFilter::new();
        let mut all = filter.push("这是一个笑话。");
        all.push_str(&filter.flush());
        assert_eq!(all.trim(), "");
        // What stays is everything else he writes: names, accents, degrees, German.
        let mut filter = MetaStreamFilter::new();
        let mut kept = filter.push("Müller in Köln: 7°C, café, 50 % — fine.");
        kept.push_str(&filter.flush());
        assert_eq!(kept, "Müller in Köln: 7°C, café, 50 % — fine.");
    }

    #[test]
    fn comma_requires_fourteen_words_and_never_detaches_sir() {
        let out = stream(&["I have checked every connected system and all fourteen separate services are operating normally, ", "so we are ready."]);
        assert_eq!(out.len(), 2);
        assert!(out[0].ends_with("normally,"));
    }

    #[test]
    fn hermite_resampling_preserves_dc_length_and_intermediate_curvature() {
        let constant = resample_voice(&[0.2; 100], 24_000, 48_000);
        assert_eq!(constant.len(), 200);
        assert!(constant.iter().all(|x| (*x - 0.2).abs() < 1e-6));
        let tone: Vec<f32> = (0..1200).map(|i| (i as f32 * 0.13).sin() * 0.4).collect();
        let output = resample_voice(&tone, 24_000, 48_000);
        let error: f32 = output[4..2396].iter().enumerate().map(|(i, x)| (*x - ((i + 4) as f32 * 0.065).sin() * 0.4).abs()).sum();
        assert!(error / 2392.0 < 0.0001);
    }

    #[test]
    fn joining_overlaps_twenty_five_ms_and_drops_cancelled_generation() {
        let mut joiner = ClauseJoiner::default();
        let first = joiner.push(vec![0.3; 4800], 1, 48_000);
        let second = joiner.push(vec![-0.3; 4800], 1, 48_000);
        assert_eq!(first.len(), 3600);
        assert!((second[0] - 0.3).abs() < 1e-6);
        assert!((second[1199] + 0.3).abs() < 1e-6);
        assert!(second[..1200].windows(2).all(|p| (p[1] - p[0]).abs() < 0.002));
        assert_eq!(joiner.push(vec![0.1; 4800], 2, 48_000)[0], 0.1);
        assert!(joiner.finish(1).is_empty());
        assert_eq!(joiner.finish(2).len(), 1200);
        // After a pause the next clause is not faded in a second time.
        let mut joiner = ClauseJoiner::default();
        joiner.push([vec![0.3; 2400], vec![0.0; 2400]].concat(), 3, 48_000);
        let after = joiner.push(vec![0.2; 4800], 3, 48_000);
        assert_eq!((after.len(), after[1199], after[1200]), (4800, 0.0, 0.2), "the pause, then the clause as it is");
    }

    #[test]
    fn numbers_acronyms_and_abbreviations_do_not_split() {
        let out = stream(&["The CPU runs at 3.5 GHz ", "and it is 12:30 now, Sir. ", "J.A.I. is ", "online, e.g. fully."]);
        assert_eq!(out[0], "The CPU runs at 3.5 GHz and it is 12:30 now, Sir.");
        assert_eq!(out[1], "J.A.I. is online, e.g. fully.");
        // A German day and its month are one, also when the month comes a letter at a time.
        let out = stream(&["Ihr Termin ist am 21. ", "Nov", "ember um zehn. ", "Physik ist in der 3. Stunde."]);
        assert_eq!(out, ["Ihr Termin ist am 21. November um zehn.", "Physik ist in der 3. Stunde."]);
        assert_eq!(stream(&["Das Ergebnis ist 21. Damit sind wir fertig."]), ["Das Ergebnis ist 21.", "Damit sind wir fertig."]);
    }

    #[test]
    fn code_blocks_and_markdown_are_never_spoken() {
        let out = stream(&[
            "**Certainly**, Sir. Here it is:\n```power",
            "shell\nGet-Process | Sort-Object CPU\n```",
            "\n- I have *saved* it as `top_cpu`. See [docs](https://example.com/x).",
        ]);
        let joined = out.join(" | ");
        assert!(!joined.contains("Get-Process") && !joined.contains("powershell"), "{joined}");
        assert!(!joined.contains('*') && !joined.contains('`') && !joined.contains("https"), "{joined}");
        assert!(joined.contains("Certainly, Sir."), "{joined}");
        assert!(joined.contains("I have saved it as top cpu."), "{joined}");
        assert!(joined.contains("See docs."), "{joined}");
    }

    #[test]
    fn clause_keys_ignore_case_and_punctuation() {
        assert_eq!(clause_key("Right away, Sir."), clause_key("right away sir"));
        assert_ne!(clause_key("Right away, Sir."), clause_key("On it."));
    }

    #[test]
    fn speech_normalisation() {
        // The pronunciation lexicon respells the acronyms ("G P U", "V-Ram").
        assert_eq!(normalize_for_speech("GPU at 48°C, 6.5 GB VRAM"), "G P U at 48 degrees Celsius, 6.5 gigabytes V-Ram");
        assert_eq!(normalize_for_speech("**Spotify** at 15:00 on the RTX 3060 Ti"), "Spot-ify at three P M on the R T X thirty sixty T I");
        assert_eq!(normalize_for_speech("J.A.I. online & ready"), "Jay online and ready");
        // A heading and each list line end like a sentence: the voice pauses after each.
        assert_eq!(strip_markdown("## Status\n* **CPU**: 12% \u{1F680}"), "Status. CPU: 12%.");
        assert_eq!(strip_markdown("Three things:\r\n- milk\r\n- eggs!\r\n1. bread"), "Three things: milk. eggs! bread.");
        assert_eq!(strip_markdown("A sentence that wraps\nonto a second line"), "A sentence that wraps onto a second line", "a wrapped line is no list");
        // A link is its site and its first part, said with "dot" and "slash".
        assert_eq!(strip_markdown("See https://github.com/example/repo?tab=1 now"), "See github dot com slash example now");
        assert_eq!(strip_markdown("At https://www.example.org."), "At example dot org.");
        assert_eq!(strip_markdown("Open http://localhost:8080/"), "Open localhost");
        assert_eq!(spoken_link("https://news.example.de/a-very-long-article-title-that-goes-on"), "news dot example dot de");
    }

    #[test]
    fn builtin_vocab_matches_kokoro_table() {
        let v = builtin_vocab();
        assert_eq!(v.len(), 114);
        assert_eq!(v[&'ɹ'], 123);
        assert_eq!(v[&'ˈ'], 156);
        assert_eq!(v[&' '], 16);
    }

    #[test]
    fn clause_audio_gets_pause_and_fades() {
        let tone: Vec<f32> = (0..24_000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
        let out = finish_clause_audio(tone.clone(), "Done.", jai_voice_dsp::Mood::PLAIN, &[], 0);
        // 1 s at 24 kHz → ~1.02 s at 48 kHz (pitch lock) plus the 140 ms breath.
        assert!(out.len() > 48_000 + 6_000, "{}", out.len());
        assert!(out[out.len() - 100..].iter().all(|s| *s == 0.0));
        assert!(dsp::peak(&out) <= 0.9, "the limiter holds −1 dBFS");
        assert!(out[0].abs() < 1e-3, "zero-click fade-in");
        // A word he leans on (0.4 s to 0.6 s of the synthesis) is louder where it lies in the
        // mastered sound, and nothing else is; the limiter still holds.
        let leant = finish_clause_audio(tone.clone(), "Done.", jai_voice_dsp::Mood::PLAIN, &[(9_600, 14_400)], 0);
        let gain = |at: std::ops::Range<usize>| 20.0 * (dsp::rms(&leant[at.clone()]) / dsp::rms(&out[at])).log10();
        assert_eq!(leant.len(), out.len());
        assert!((1.0..=crate::prosody::STRESS_DB + 0.1).contains(&gain(21_000..28_000)), "{} dB on the word", gain(21_000..28_000));
        assert!(gain(2_000..17_000).abs() < 1e-3 && gain(33_000..48_000).abs() < 1e-3, "the rest is as it was");
        assert!(dsp::peak(&leant) <= 0.9);
        // A last sound that trails off under the trim's threshold is cut as silence, unless the
        // synthesis says where it ends.
        let trailing: Vec<f32> = tone.iter().enumerate().map(|(i, s)| if i < 16_800 { *s } else { s * 0.005 }).collect();
        let (cut, kept) = (finish_clause_audio(trailing.clone(), "Done.", jai_voice_dsp::Mood::PLAIN, &[], 0), finish_clause_audio(trailing, "Done.", jai_voice_dsp::Mood::PLAIN, &[], 24_000));
        assert!(cut.len() + 10_000 < kept.len() && kept.len() == out.len(), "{} cut, {} kept, {} whole", cut.len(), kept.len(), out.len());
        // The model's rumble behind his last sound, and a tick of three samples in it, are silence too.
        let rumble: Vec<f32> = tone.iter().enumerate().map(|(i, s)| if i < 16_800 { *s } else if (21_000..21_003).contains(&i) { 0.008 } else { 0.004 }).collect();
        let ended = finish_clause_audio(rumble, "Done.", jai_voice_dsp::Mood::PLAIN, &[], 0);
        assert!(ended.len().abs_diff(cut.len()) < 1_200, "{} with rumble, {} without", ended.len(), cut.len());
    }
}
