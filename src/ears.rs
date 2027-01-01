//! Microphone capture → 16 kHz mono → 512-sample frames → Silero VAD → [`VadMachine`].
//!
//! Threads:
//! * `jai-mic`: owns the cpal input stream(s). The real-time callback only down-mixes to
//!   mono and pushes into a lock-free SPSC ring buffer (no locks, no allocation).
//! * `jai-vad` (high priority): drains the ring, resamples to 16 kHz with an anti-aliasing
//!   FIR, cuts exact 512-sample frames, runs Silero + the state machine and emits events.
//!
//! In "Auto" mode the default microphone plus one more physical microphone are opened; if the
//! active one goes dead (muted headset) while the other carries signal, capture fails over.

use crate::acoustic_radar::{AcousticEvent, AcousticRadar};
use crate::microphones::{Aside, Stands};
use crate::config::{AcousticSettings, JaiConfig};
use crate::dsp::{self, StreamResampler};
use crate::vad::{self, EndReason, FrameContext, SileroVad, VadEvent, VadParams, VadPhase, FRAME};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use ringbuf::{HeapConsumer, HeapProducer, HeapRb};
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::{mpsc, Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{debug, error, info, warn};

static CLOCK: LazyLock<Instant> = LazyLock::new(Instant::now);

/// These whole-utterance phrases deliberately bypass the ordinary wake-word gate. Keeping
/// the match anchored prevents a quoted lyric or a question about the protocol from firing it.
pub fn is_homecoming_phrase(text: &str) -> bool {
    let normalized = text.to_lowercase().replace(['\'', '’'], "").chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect::<String>();
    // His name may stand in front or behind ("JAI, I'm home": `wake::canon` puts it in front),
    // or be said as Sir says it ("I'm home, Jay").
    let is_name = |w: &str| matches!(w, "jai" | "jay");
    let named = normalized.split_whitespace().any(is_name);
    let said = normalized.split_whitespace().filter(|w| !is_name(w)).collect::<Vec<_>>().join(" ");
    matches!(said.as_str(), "wake up daddys home" | "daddys home" | "i am back") || (named && matches!(said.as_str(), "wake up" | "im home" | "i am home"))
}

#[cfg(test)]
mod homecoming_tests {
    #[test]
    fn protocol_requires_the_whole_utterance() {
        for text in ["Wake up, Daddy's home!", "Daddy’s home", "JAI wake up", "I'm home JAI", "I am back", "JAI, I'm home", "Jay, wake up, daddy's home", "I'm home, Jay."] {
            assert!(super::is_homecoming_phrase(text), "{text}");
        }
        // As the voice path hands them over: his name in its one spelling, in front.
        for said in ["I'm home, Jay.", "Jay, I am back", "Wake up, Jay"] {
            assert!(super::is_homecoming_phrase(&crate::wake::canon(said)), "{said} → {}", crate::wake::canon(said));
        }
        for text in ["what happens when I say daddy's home", "play daddy's home", "I am back at school tomorrow", "wake up", "I'm home"] {
            assert!(!super::is_homecoming_phrase(text), "{text}");
        }
    }
}

// ------------------------------------------------------------------ addressee detection ----
// Sir never has to say "JAI" when he is obviously talking to him, and what he says to a friend,
// on the phone or to himself is not for him. His name settles it; everything else is weighed
// (`addressee::judge`): the words, what was said before and by whom, how things stand (his
// window, a game, a call) and how it was said.

/// To whom an utterance was spoken, and why JAI thinks so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Addressee {
    /// Sir said "JAI" (anywhere, as a vocative).
    WakeWord,
    /// It goes on from what he said last.
    Conversation,
    /// JAI's own window is in front.
    Focus,
    /// A direct command or question.
    DirectIntent,
    /// Free-hand mode, and more speaks for him than against.
    HandsFree,
    /// Talk over a game, a call or his window, not meant for JAI (ignored).
    Chatter,
    /// Meant for somebody else, or for nobody (ignored).
    Unaddressed,
}

impl Addressee {
    pub fn accepted(self) -> bool {
        !matches!(self, Self::Chatter | Self::Unaddressed)
    }

    /// The HUD transcript's source label.
    pub fn label(self) -> &'static str {
        match self {
            Self::WakeWord => "wake-word",
            Self::Conversation => "follow-up",
            Self::Focus => "jai in focus",
            Self::DirectIntent => "direct intent",
            Self::HandsFree => "voice",
            Self::Chatter => "ignored · chatter",
            Self::Unaddressed => "ignored",
        }
    }
}

/// What the app knows when an utterance arrives.
#[derive(Debug, Clone, Copy, Default)]
pub struct AddresseeContext<'a> {
    pub wake_word: bool,
    pub wake_required: bool,
    /// Sir is finishing a sentence whose first half was his to hear.
    pub finishing: bool,
    /// The conversation window is open, or a turn is running.
    pub conversation_open: bool,
    /// One of JAI's windows is the foreground window.
    pub jai_focused: bool,
    /// A game, a full-screen app or a voice chat (Discord, TeamSpeak …) is in front, or Sir is
    /// in a call.
    pub gaming: bool,
    /// What was said before and by whom (`addressee::Room`), and how this was said.
    pub scene: crate::addressee::Scene<'a>,
}

/// Lower-case words without punctuation (apostrophes dropped: "what's" → "whats").
fn plain_words(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\'' | '’'))
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

const FILLERS: &[&str] = &["ok", "okay", "hey", "so", "um", "uh", "ähm", "äh", "also", "und", "and", "na", "well", "alright", "right", "now", "then", "dann", "ja", "yes", "no", "nein", "oh"];
/// Imperatives JAI acts on (English and German).
pub(crate) const COMMAND_VERBS: &[&str] = &[
    "open", "close", "play", "pause", "stop", "resume", "skip", "next", "show", "hide", "remove", "make", "set", "turn", "put", "move", "start", "launch",
    "search", "find", "look", "check", "tell", "give", "read", "create", "add", "delete", "remind", "schedule", "send", "text", "mute", "unmute",
    "maximize", "maximise", "minimize", "minimise", "switch", "bring", "clean", "declutter", "translate", "explain", "summarize", "summarise",
    "write", "copy", "save", "run", "restart", "shut", "lock", "pick", "choose", "increase", "decrease", "raise", "lower", "enable", "disable", "zoom",
    "activate", "deactivate", "engage", "disengage", "update", "aktiviere", "aktivier", "deaktiviere", "deaktivier",
    "just", "keep", "leave", "display", "list", "repeat", "cancel", "brief", "calculate", "convert", "go", "take", "get", "plan", "book", "draft",
    "mach", "mache", "öffne", "oeffne", "schließe", "schliesse", "schließ", "spiel", "spiele", "zeig", "zeige", "starte", "stopp", "stoppe", "such",
    "suche", "finde", "sag", "erklär", "erkläre", "setz", "setze", "stell", "stelle", "schalte", "schalt", "trag", "trage", "erinnere", "lies", "schreib",
    "schreibe", "schick", "schicke", "wechsel", "wechsle", "pausiere", "leiser", "lauter", "entferne", "versteck", "verstecke", "blende", "lösche",
];
/// Openings of a question.
pub(crate) const QUESTION_WORDS: &[&str] = &[
    "what", "whats", "when", "how", "where", "who", "whos", "why", "which", "is", "are", "can", "could", "would", "will", "do", "does", "did", "should",
    "have", "has", "am", "wie", "wann", "wo", "was", "wer", "warum", "welche", "welcher", "welches", "hab", "habe", "hast", "kannst", "könntest",
    "ist", "sind", "gibt", "hat", "brauche", "muss",
];
/// Words that only make sense spoken to someone: JAI, when no game or chat is in front.
const SECOND_PERSON: &[&str] = &["you", "your", "yourself", "please", "du", "dich", "dir", "dein", "deine", "bitte"];
/// Callouts and banter of a game lobby or a voice chat.
const CHATTER_WORDS: &[&str] = &[
    "behind", "reload", "reloading", "push", "rush", "flank", "heal", "rez", "revive", "res", "enemy", "enemies", "sniper", "camp", "camping",
    "spawn", "loot", "gg", "lol", "lmao", "bro", "dude", "noob", "nice", "cracked", "one shot", "oneshot", "low", "lethal", "ult", "ultimate",
    "digga", "alter", "junge", "boah", "krass", "geil", "hilfe", "drauf", "rein", "raus", "links", "rechts", "kill", "killed", "dead", "tot",
    "team", "mate", "squad", "lobby", "match", "round", "runde", "wave", "boss", "respawn", "afk", "brb", "wtf", "omg",
];
const THIRD_PERSON: &[&str] = &["he", "hes", "she", "shes", "they", "theyre", "him", "her", "them", "his", "er", "ihn", "ihm"];

/// A request the fast path, the integration router or the layout parser recognises: clearly
/// meant for JAI, even over a game.
pub fn known_command(text: &str) -> bool {
    plain_order(text) || crate::intents::live_info_query(text).is_some()
}

/// Whether `text` is an order or a question he knows; and if it is not, whether it may be one:
/// it names the weather or the news, which people do among themselves too, or it reads as an
/// order said another way (`ways`; over a game an order counts only in its own words).
pub fn order_or_guess(text: &str, gaming: bool) -> (bool, bool) {
    // (In a call or a game "I'm going to the toilet" is told to the friends.)
    // (And of the weather people talk among themselves.)
    let order = plain_order(text) && !(gaming && crate::situations::command(&crate::intents::normalize_phrase(text), text).is_some()) && crate::location_engine::plain_question(text).is_none();
    (order, !order && (crate::intents::live_info_query(text).is_some() || (!gaming && crate::brain::another_way(text).is_some())))
}

fn plain_order(text: &str) -> bool {
    // ("He told me wake me up at seven" is told, and no order that reaches him over a game.)
    if crate::intents::said_aside(text) {
        return false;
    }
    crate::intents::parse_as_said(text).is_some()
        || crate::intents::ui_layout_command(text).is_some()
        || crate::integration_router::route_text(text).is_some()
        || crate::integration_router::calendar_creation_intent(text)
        || crate::integration_router::capability_topic(text).is_some()
        || crate::intents::upfront_tool(text).is_some()
        || crate::intents::is_memory_command(text)
        || is_homecoming_phrase(text)
        || music_request(text)
        // ("Throw it on all monitors" a moment after the live background was switched on, and
        // "cancel that" right after an order was put off: his while they mean something.)
        || crate::brain::own_sound_order(text).is_some()
        || crate::just_did::follow_up(text).is_some()
        || crate::later::cancel_just_made(text).is_some()
        || crate::sound_sense::no_snap(text)
}

/// "Play Highway to Hell", "spiel Back in Black": a play verb and something to play.
pub(crate) fn music_request(text: &str) -> bool {
    let words = plain_words(text);
    let list: Vec<&str> = words.split_whitespace().filter(|w| !FILLERS.contains(w)).collect();
    matches!(list.first(), Some(&("play" | "spiel" | "spiele" | "shuffle" | "queue"))) && list.len() >= 2
}

/// On the words alone: a command, a question or a direct address.
pub fn direct_intent(text: &str) -> bool {
    let words = plain_words(text);
    let mut list: Vec<&str> = words.split_whitespace().collect();
    while list.len() > 1 && FILLERS.contains(&list[0]) {
        list.remove(0);
    }
    let Some(first) = list.first() else { return false };
    if COMMAND_VERBS.contains(first) || QUESTION_WORDS.contains(first) {
        return true;
    }
    let joined = format!(" {} ", list.join(" "));
    ["can you", "could you", "would you", "will you", "kannst du", "könntest du", "do i ", "hab ich", "habe ich", "i need", "i want", "id like", "ich brauche", "ich will", "ich möchte"]
        .iter()
        .any(|p| joined.contains(&format!(" {p}")))
        || list.iter().any(|w| SECOND_PERSON.contains(w))
        || text.trim_end().ends_with('?')
}

/// Fragments, callouts and talk about third persons, as heard over a game or a chat.
pub fn looks_like_chatter(text: &str) -> bool {
    let words = plain_words(text);
    let list: Vec<&str> = words.split_whitespace().collect();
    if list.len() <= 2 {
        return true;
    }
    let joined = format!(" {words} ");
    let callout = CHATTER_WORDS.iter().any(|w| joined.contains(&format!(" {w} ")));
    let addresses_someone = list.iter().any(|w| SECOND_PERSON.contains(w));
    let third = list.iter().any(|w| THIRD_PERSON.contains(w));
    callout || (third && !addresses_someone) || addresses_someone
}

/// "Pause", "mute", "continue", "nächstes Lied": a media word on its own. His at once without
/// his name (Sir, 2026-11-21: "even if i dont say the wake word JAI should execute it
/// immidiatly"), also where the clip is too short for the voice lock to judge.
pub fn bare_media_order(text: &str) -> bool {
    // (A bare "stop" is `stop_activity`'s now, still at once: `intents::instant_stop`.)
    crate::intents::silent_quick_command(text).is_some_and(|a| matches!(a.tool, "control_music" | "control_audio_mixer")) || crate::intents::instant_stop(text).is_some()
}

/// "Close", "minimise" on their own: a word anyone in the room or on Discord says. They act on
/// JAI's own window only when he is addressed (his name, an open conversation, his window).
fn bare_window_word(text: &str) -> bool {
    crate::intents::silent_quick_command(text).is_some_and(|a| matches!(a.tool, "configure_interface" | "window_management"))
}

/// An order of the kit that presses keys or types in the app in front, or answers aloud about
/// the room: "reload the page", "press enter", "paste it", "who was that?" are things people
/// say to each other. Without his name, his window or an open conversation they are not his.
fn needs_his_name(text: &str) -> bool {
    matches!(crate::intents::parse(text), Some(crate::intents::Intent::Tool { name, .. }) if crate::kit::acts_for_whoever_speaks(name))
}

/// Who Sir is talking to: his name settles it, and the few words that are his always or only by
/// name; the rest is weighed.
pub fn classify_addressee(text: &str, ctx: &AddresseeContext) -> Addressee {
    if ctx.wake_word {
        return Addressee::WakeWord;
    }
    if ctx.finishing {
        return Addressee::Conversation;
    }
    let not_his = if ctx.gaming || ctx.jai_focused { Addressee::Chatter } else { Addressee::Unaddressed };
    if !ctx.conversation_open && !ctx.jai_focused && (bare_window_word(text) || needs_his_name(text)) {
        return not_his;
    }
    let (order, guess) = order_or_guess(text, ctx.gaming);
    if !bare_media_order(text) {
        let scene = crate::addressee::Scene {
            order,
            guess,
            hands_free: !ctx.wake_required,
            since_him: if ctx.conversation_open { Some(ctx.scene.since_him.unwrap_or(0.0).min(8.0)) } else { ctx.scene.since_him },
            focused: ctx.jai_focused,
            gaming: ctx.gaming,
            ..ctx.scene
        };
        let verdict = crate::addressee::judge(text, &scene);
        info!("[ADDRESSEE] {} ({})", if verdict.for_him() { "for him" } else { "not for him" }, verdict.told());
        if !verdict.for_him() {
            return not_his;
        }
    }
    if ctx.jai_focused {
        Addressee::Focus
    } else if ctx.conversation_open {
        Addressee::Conversation
    } else if order || guess || direct_intent(text) {
        Addressee::DirectIntent
    } else {
        Addressee::HandsFree
    }
}

// ------------------------------------------------------------- hands-free relevance ----
// Without the wake word JAI only reacts to speech that is plausibly meant for him: humming,
// sung syllables, Whisper's all-caps hallucinations ("HABIT FOOTBALL") and lone fragments are
// dropped silently (logged as "[Background Speech Ignored]").

/// Below this mean log-probability Whisper is unsure of what it wrote.
pub const UNSURE_LOGPROB: f32 = -0.5;

/// A song through the microphone: words that are the song's, not Sir's, should a player be
/// playing. No command JAI knows, and either Whisper is unsure of them (jai.log 2026-11-05 19:45:
/// "Fix that my heart, hope it never stops war. Yeah." was answered as a request), or they came
/// without his name (`unnamed`) and do not open as an order or a question: a lyric speaks to
/// someone too ("You wanna fly, you want dude on a ground, you stay up." launched a simulation
/// on 2026-11-21, Whisper sure of it), but seldom opens like that. With the wake word,
/// push-to-talk or a barge-in this is never asked.
pub fn maybe_sung(text: &str, avg_logprob: f32, unnamed: bool) -> bool {
    let opens_as_order = || {
        let words = plain_words(text);
        let first = words.split_whitespace().find(|w| !FILLERS.contains(w));
        first.is_some_and(|w| COMMAND_VERBS.contains(&w) || QUESTION_WORDS.contains(&w))
    };
    !known_command(text) && (avg_logprob < UNSURE_LOGPROB || (unnamed && !opens_as_order()))
}

/// Sounds, not words: humming, "la la la", "mm-hm".
const HUM_WORDS: &[&str] = &[
    "hm", "hmm", "hmmm", "hmmmm", "mm", "mmm", "mmmm", "mhm", "mmhm", "uh", "uhh", "um", "umm", "ah", "ahh", "oh", "ohh", "ooh", "oooh", "la", "lala",
    "na", "nana", "da", "dada", "doo", "dum", "dee", "di", "ba", "bam", "pa", "ta", "tra", "yeah", "hey", "ha", "haha", "hahaha", "he", "hehe", "ay",
    "äh", "ähm", "öhm", "mh", "hmhm", "shh", "psst", "woo", "whoa", "wow", "ugh", "huh", "eh",
];
/// Words that carry no request on their own.
const STOP_WORDS: &[&str] = &[
    "the", "a", "an", "and", "or", "but", "so", "to", "of", "in", "on", "at", "it", "its", "is", "was", "be", "i", "me", "my", "we", "this", "that", "just",
    "ok", "okay", "yeah", "yes", "no", "well", "like", "um", "uh", "oh", "der", "die", "das", "und", "oder", "ich", "ja", "nein", "ist", "es", "so", "na",
    "also", "halt", "mal", "doch", "eben", "hey", "right", "then", "now", "too", "very", "really",
];

fn alpha_words(text: &str) -> Vec<String> {
    plain_words(text).split_whitespace().map(str::to_string).collect()
}

/// Content words (no fillers, stop words or sounds).
fn meaningful_words(text: &str) -> Vec<String> {
    alpha_words(text).into_iter().filter(|w| w.chars().count() > 1 && !STOP_WORDS.contains(&w.as_str()) && !HUM_WORDS.contains(&w.as_str())).collect()
}

/// Humming or sung syllables: every word a sound, or musical notes.
pub fn is_humming(text: &str) -> bool {
    if text.contains('\u{266A}') || text.contains('\u{266B}') || text.contains("\u{1F3B5}") {
        return true;
    }
    let words = alpha_words(text);
    !words.is_empty()
        && words.iter().all(|w| {
            HUM_WORDS.contains(&w.as_str())
                // "Mmmmmm", "lalala", "hmhmhm": one or two letters repeated.
                || { let letters: std::collections::BTreeSet<char> = w.chars().collect(); letters.len() <= 2 && w.chars().count() >= 4 }
        })
}

/// "La la la la", "ich bin cool, ich bin cool, ich bin cool": the same few words over and over.
pub fn is_repetition(text: &str) -> bool {
    let words = alpha_words(text);
    if words.len() < 4 {
        return false;
    }
    let distinct: std::collections::BTreeSet<&str> = words.iter().map(String::as_str).collect();
    distinct.len() * 10 <= words.len() * 4
}

/// Whisper's hallucination pattern on noise: a short line in capitals ("HABIT FOOTBALL").
pub fn is_caps_hallucination(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).collect();
    if words.is_empty() || words.len() > 6 {
        return false;
    }
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    // A single acronym ("GPU", "OK") is not a hallucination of a whole line.
    letters.len() >= 5 && letters.iter().all(|c| c.is_uppercase()) && !(words.len() == 1 && letters.len() <= 4)
}

/// Why an utterance without the wake word is not for JAI, or `None` when it may be.
/// `hands_free`: the stricter checks of hands-free mode (no open conversation): fewer than two
/// meaningful words (unless it is a quick command) and no plausible link to a request or to the
/// last two turns (`recent`).
pub fn background_speech(text: &str, hands_free: bool, recent: &[String]) -> Option<&'static str> {
    if is_humming(text) {
        return Some("humming");
    }
    if is_caps_hallucination(text) {
        return Some("all-caps hallucination");
    }
    if is_repetition(text) {
        return Some("repeated syllables");
    }
    if !hands_free {
        return None;
    }
    let quick = crate::intents::silent_quick_command(text).is_some() || known_command(text) || crate::intents::resumes_speech(text);
    let meaningful = meaningful_words(text);
    if meaningful.len() < 2 && !quick {
        return Some("fragment");
    }
    if quick || direct_intent(text) {
        return None;
    }
    // Continuity: the same subject as the last exchange.
    let related = recent.iter().any(|turn| {
        let earlier = meaningful_words(turn);
        meaningful.iter().any(|w| w.chars().count() >= 4 && earlier.contains(w))
    });
    if related || (meaningful.len() >= 5 && !looks_like_chatter(text)) {
        return None;
    }
    Some("implausible")
}

/// The last few things heard (addressed or not), for the retroactive wake word: "…turn the
/// music down. JAI, do that." acts on the words spoken before the name.
#[derive(Debug, Default)]
pub struct RollingSpeechTranscriptBuffer {
    segments: std::collections::VecDeque<HeardSegment>,
}

#[derive(Debug, Clone)]
struct HeardSegment {
    text: String,
    at: Instant,
    /// Not addressed to JAI when it was heard.
    ignored: bool,
}

impl RollingSpeechTranscriptBuffer {
    pub const CAPACITY: usize = 5;
    pub const MAX_AGE: Duration = Duration::from_secs(60);
    /// "JAI, do that" refers back to speech at most this old …
    pub const REFERENCE_WINDOW: Duration = Duration::from_secs(12);
    /// … and stitches everything ignored within this span.
    pub const STITCH_SPAN: Duration = Duration::from_secs(25);

    pub fn push(&mut self, text: &str, ignored: bool) {
        self.push_at(text, ignored, Instant::now());
    }

    /// (What was written down later than it was said stands where it was said.)
    pub fn push_at(&mut self, text: &str, ignored: bool, at: Instant) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let place = self.segments.partition_point(|s| s.at <= at);
        self.segments.insert(place, HeardSegment { text: text.to_string(), at, ignored });
        while self.segments.len() > Self::CAPACITY {
            self.segments.pop_front();
        }
        let newest = self.segments.back().map_or(at, |s| s.at);
        self.segments.retain(|s| newest.duration_since(s.at) <= Self::MAX_AGE);
    }

    /// Whether something that was not for him was said lately enough to be meant by "do that".
    pub fn referable(&self, now: Instant) -> bool {
        self.segments.iter().rev().find(|s| s.ignored).is_some_and(|s| now.duration_since(s.at) <= Self::REFERENCE_WINDOW)
    }

    /// The ignored speech a bare "JAI" / "JAI, do that for me" refers to: every ignored
    /// segment of the last 25 s (oldest first), when the newest is at most 12 s old. Taken out of
    /// the buffer so it is never acted on twice.
    /// (`now`: when he said "do that". What was written down for it took its time.)
    pub fn take_referenced(&mut self, now: Instant) -> Option<String> {
        if !self.referable(now) {
            return None;
        }
        let picked: Vec<String> = self
            .segments
            .iter()
            .filter(|s| s.ignored && now.duration_since(s.at) <= Self::STITCH_SPAN && background_speech(&s.text, false, &[]).is_none())
            .map(|s| s.text.trim().trim_end_matches(['.', ',']).to_string())
            .collect();
        self.segments.retain(|s| !s.ignored);
        (!picked.is_empty()).then(|| picked.join(". "))
    }

    /// The texts heard most recently (newest last).
    #[cfg(test)]
    fn recent(&self, n: usize) -> Vec<String> {
        let skip = self.segments.len().saturating_sub(n);
        self.segments.iter().skip(skip).map(|s| s.text.clone()).collect()
    }
}

/// What Sir says after "JAI" to mean the words he just spoke: nothing, "do that (for me)",
/// "you heard me", "mach das".
pub fn is_retro_reference(command: &str) -> bool {
    let w = plain_words(command);
    let w = w.trim_start_matches("please ").trim_end_matches(" please").trim_start_matches("bitte ").trim_end_matches(" bitte").trim();
    w.is_empty()
        || matches!(
            w,
            "do that" | "do that for me" | "do it" | "do it for me" | "do this" | "do this for me" | "that" | "you heard me" | "you heard that" | "did you hear that"
                | "can you do that" | "could you do that" | "go ahead" | "make it so" | "that one" | "exactly that" | "mach das" | "mach das für mich"
                | "mach es" | "genau das" | "hast du gehört" | "du hast es gehört" | "erledige das" | "mach mal"
        )
}

#[cfg(test)]
mod relevance_tests {
    use super::*;

    /// His chosen microphone by its name: the same name before one that holds it, any case.
    #[test]
    fn his_chosen_microphone_is_found_by_its_name() {
        let names = ["Microphone (USB Audio)", "Audio Mix (Elgato Virtual Audio) 2", "Audio Mix (Elgato Virtual Audio)"];
        assert_eq!(chosen_at(names.iter().copied(), "audio mix (elgato virtual audio)"), Some(2));
        assert_eq!(chosen_at(names.iter().copied(), "Elgato"), Some(1));
        assert_eq!(chosen_at(names.iter().copied(), "Headset"), None, "not there yet: looked for again");
    }

    /// On Linux only the sound server's own names are microphones to choose by themselves: a raw
    /// card that PipeWire holds, opened beside it, took the microphone from his default one, and
    /// a plugin hears nothing (Sir, 2026-11-27, on J.A.I.OS: "JAI doesn't even hear me").
    #[test]
    fn on_linux_only_the_sound_servers_inputs_are_taken_by_themselves() {
        for raw in ["hw:CARD=Device,DEV=0", "plughw:CARD=Device,DEV=0", "sysdefault:CARD=Device", "front:CARD=Device,DEV=0", "dsnoop:CARD=Device,DEV=0", "null", "samplerate", "lavrate", "jack", "oss"] {
            assert!(is_virtual(raw, true), "{raw}");
        }
        for server in ["default", "pipewire", "pulse"] {
            assert!(!is_virtual(server, true), "{server}");
        }
        // Windows' names are as they were: a real microphone is taken, a mix is not.
        assert!(!is_virtual("Microphone (USB Audio Device)", false) && is_virtual("Stereo Mix (Realtek)", false));
    }

    /// Sir's PC under Plasma (2026-12-05): the server's default was the headset's microphone, off
    /// (-87 dB), while he spoke into the desk microphone, which ALSA's "default" could not reach,
    /// so he heard nothing. Now the desk microphone is opened beside it for the failover; a
    /// filter's microphone and a Bluetooth headset's are not, and his own choice stands alone.
    #[test]
    fn beside_a_dead_default_microphone_the_pcs_others_are_heard_too() {
        use crate::pulse_mic::Source;
        let source = |index, name: &str, default, physical| Source { index, name: name.into(), default, physical };
        let sources = [
            source(55, "G733 Gaming Headset Mono", true, true),
            source(56, "fifine Microphone Mono", false, true),
            source(4430, "OpenWave Chat Mix", false, false),
            source(10325, "OpenWave FX: fifine Microphone Mono", false, false),
            source(77, "Pixel Buds Headset", false, false),
        ];
        let names = |picked: Vec<&Source>| picked.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(pick_sources(&sources, None)), ["G733 Gaming Headset Mono", "fifine Microphone Mono"]);
        assert_eq!(names(pick_sources(&sources, Some("fifine"))), ["fifine Microphone Mono"], "his choice alone");
        assert_eq!(names(pick_sources(&sources, Some("OpenWave FX"))), ["OpenWave FX: fifine Microphone Mono"], "a filter, when chosen");
        assert_eq!(names(pick_sources(&sources, Some("Microphone (fifine Microphone)"))), ["G733 Gaming Headset Mono", "fifine Microphone Mono"], "Windows' name: automatic");
        // A filter as the server's default comes first; no default at all: the PC's own; nothing
        // of its own: whatever there is.
        let filtered = [source(1, "Noise Filter", true, false), source(2, "USB Mic", false, true)];
        assert_eq!(names(pick_sources(&filtered, None)), ["Noise Filter", "USB Mic"]);
        assert_eq!(names(pick_sources(&sources[1..], None)), ["fifine Microphone Mono"]);
        assert_eq!(names(pick_sources(&sources[2..3], None)), ["OpenWave Chat Mix"]);
        let many: Vec<Source> = (0..6).map(|i| source(i, &format!("Mic {i}"), i == 4, true)).collect();
        assert_eq!(names(pick_sources(&many, None)), ["Mic 4", "Mic 0", "Mic 1"], "the default and two more");
        // After the PC is switched on he comes before the sound server (2026-12-26: ALSA's
        // "default" stayed open, the silent headset, and he was deaf for the evening), and it
        // names its microphones one by one.
        let both = ["G733 Gaming Headset Mono", "fifine Microphone Mono"];
        assert_eq!(other_microphones(&sources, None, &["default"]).as_deref(), Some(&both[..]));
        assert_eq!(other_microphones(&sources, None, &both[..1]).as_deref(), Some(&both[..]));
        assert_eq!(other_microphones(&sources, Some("fifine"), &both).as_deref(), Some(&both[1..]), "his choice is there now");
        assert_eq!(other_microphones(&sources, None, &both), None);
        assert_eq!(other_microphones(&[], None, &["default"]), None, "no server yet: he keeps what he has");
    }

    #[test]
    fn lyrics_through_the_microphone_are_the_songs_not_sirs() {
        // jai.log 2026-11-05 19:45:25-29, with Whisper's own log-probabilities.
        for (text, logprob) in [
            ("Fix that lahat how it never stops war.", -0.63),
            ("Fix that my heart, hope it never stops war. Yeah.", -0.57),
            ("Fix that lahard how it never stops war. Yeah. Baby.", -0.84),
        ] {
            assert!(maybe_sung(text, logprob, false), "{text}");
        }
        // What Sir really said without the wake word, while unsure or not (same log, 11-03/04).
        assert!(!maybe_sung("Close yourself.", -0.60, true), "a command is a command, however unsure");
        assert!(!maybe_sung("Can you test the Discord bars?", -0.34, true), "a question, and Whisper is sure of it");
        assert!(!maybe_sung("Yes.", -0.29, false), "an answer in an open conversation");
        // jai.log 2026-11-21 11:52, his playlist playing, Whisper sure of every word: lines that
        // only speak to someone are the song's while a player plays. (A remark of Sir's like
        // "That's not your voice." needs his name then.)
        for (text, logprob) in [("You're not shy, you get round.", -0.16), ("You wanna fly, you want dude on a ground, you stay up.", -0.34), ("That's not your voice.", -0.21)] {
            assert!(maybe_sung(text, logprob, true), "{text}");
            assert!(!maybe_sung(text, logprob, false), "in an open conversation, or with his name: his");
        }
        assert!(!maybe_sung("What is the weather tomorrow?", -0.2, true) && !maybe_sung("Open the settings", -0.3, true), "an order or a question without his name");
    }

    #[test]
    fn humming_hallucinations_and_fragments_are_background() {
        for (text, why) in [
            ("Hmm hmm hmm.", "humming"),
            ("La la la la la", "humming"),
            ("Mmmmmm", "humming"),
            ("\u{266A} \u{266A}", "humming"),
            ("HABIT FOOTBALL", "all-caps hallucination"),
            ("Ich bin cool, ich bin cool, ich bin cool, ich bin cool.", "repeated syllables"),
            ("Welp.", "fragment"),
            ("Banana", "fragment"),
        ] {
            assert_eq!(background_speech(text, true, &[]), Some(why), "{text}");
        }
        assert_eq!(background_speech("I was talking to my mum about the weekend", true, &[]), Some("implausible"));
    }

    #[test]
    fn requests_and_follow_ups_pass() {
        for text in ["Pause", "What's the weather tomorrow?", "Open Spotify", "Can you make it darker", "Volume 40"] {
            assert_eq!(background_speech(text, true, &[]), None, "{text}");
        }
        // An acronym is not a hallucinated line.
        assert_eq!(background_speech("GPU", false, &[]), None);
        let recent = vec!["Your maths exam is on Friday at nine.".to_string()];
        assert_eq!(background_speech("The maths exam moved to Monday actually", true, &recent), None, "continues the subject");
        // In an open conversation only noise is filtered.
        assert_eq!(background_speech("Banana", false, &[]), None);
    }

    #[test]
    fn retroactive_wake_word_stitches_recent_ignored_speech() {
        let mut buf = RollingSpeechTranscriptBuffer::default();
        let start = Instant::now();
        buf.push_at("Turn the music down a bit", true, start);
        buf.push_at("and open Discord", true, start + Duration::from_secs(3));
        assert_eq!(buf.take_referenced(start + Duration::from_secs(8)).as_deref(), Some("Turn the music down a bit. and open Discord"));
        assert!(buf.take_referenced(start + Duration::from_secs(9)).is_none(), "taken once");
        // Written down later than what came after it: it stands where it was said.
        buf.push_at("and open Discord", true, start + Duration::from_secs(3));
        buf.push_at("Turn the music down a bit", true, start);
        assert!(buf.referable(start + Duration::from_secs(8)));
        assert_eq!(buf.take_referenced(start + Duration::from_secs(8)).as_deref(), Some("Turn the music down a bit. and open Discord"));
        buf.push_at("Turn the music down", true, start);
        assert!(buf.take_referenced(start + Duration::from_secs(30)).is_none(), "too old to refer to");
        for i in 0..8 {
            buf.push_at(&format!("line {i}"), false, start);
        }
        assert_eq!(buf.recent(10).len(), RollingSpeechTranscriptBuffer::CAPACITY);
        assert!(is_retro_reference("") && is_retro_reference("do that for me") && is_retro_reference("Mach das, bitte") && !is_retro_reference("open Spotify"));
    }
}

/// Process names of games and voice chats (Layer D's "something else is talking").
pub fn is_game_or_voice_chat(process: &str) -> bool {
    let p = process.to_lowercase();
    let p = p.trim_end_matches(".exe");
    [
        "discord", "discordptb", "discordcanary", "teamspeak", "ts3client_win64", "ts3client", "mumble", "guilded", "javaw", "minecraft", "minecraftlauncher",
        "valorant", "valorant-win64-shipping", "cs2", "csgo", "fortniteclient-win64-shipping", "r5apex", "league of legends", "leagueclient", "overwatch",
        "rocketleague", "gta5", "eldenring", "rainbowsix", "cod", "modernwarfare", "destiny2", "dota2", "pubg", "tslgame", "apex", "robloxplayerbeta", "sober",
        "witcher3", "cyberpunk2077", "starfield", "bg3", "helldivers2", "deadlock", "marvelrivals", "savagewind",
    ]
    .iter()
    // Short names only exactly ("cod" must not catch VS Code's "code").
    .any(|g| p == *g || (g.len() >= 6 && p.starts_with(g)))
}

#[cfg(test)]
mod addressee_tests {
    use super::*;

    fn ctx() -> AddresseeContext<'static> {
        AddresseeContext { wake_required: true, ..Default::default() }
    }

    /// He has just asked `question`.
    fn asked(question: &'static str) -> crate::addressee::Scene<'static> {
        crate::addressee::Scene { since_him: Some(2.0), his_last: question, ..Default::default() }
    }

    #[test]
    fn follow_ups_need_no_wake_word() {
        let open = AddresseeContext { conversation_open: true, ..ctx() };
        let text = "Just leave the normal chat window, but remove the Audio Devices tab and the Skills tab, please.";
        assert_eq!(classify_addressee(text, &open), Addressee::Conversation);
        // Even after the window closed: a direct request is still for JAI.
        assert_eq!(classify_addressee(text, &ctx()), Addressee::DirectIntent);
        assert_eq!(classify_addressee("Ich bin cool, ich bin cool, ich bin cool.", &ctx()), Addressee::Unaddressed);
        assert_eq!(classify_addressee("What classes do I have tomorrow?", &ctx()), Addressee::DirectIntent);
        assert_eq!(classify_addressee("Hab ich morgen Mathe?", &ctx()), Addressee::DirectIntent);
        assert_eq!(classify_addressee("What is 5 plus 5?", &ctx()), Addressee::DirectIntent);
        assert_eq!(classify_addressee("Can you create a new event in my calendar?", &ctx()), Addressee::DirectIntent);
        let focused = AddresseeContext { jai_focused: true, ..ctx() };
        assert_eq!(classify_addressee("the weather in Paris", &focused), Addressee::Focus);
        // With his window in front: orders, questions and anything said to "you" are his;
        // talk about someone else and loose fragments are not.
        for his in ["Next song", "Stop", "What time is it?", "Can you open Discord", "Mach die Musik leiser", "Tell me a joke about school"] {
            assert_eq!(classify_addressee(his, &focused), Addressee::Focus, "{his}");
        }
        for theirs in ["He said he would come later", "She is not at home right now", "Oh man", "Yeah right"] {
            assert_eq!(classify_addressee(theirs, &focused), Addressee::Chatter, "{theirs}");
        }
        // In an open conversation an answer is his, whatever it is about; a remark to whoever
        // else is there is not (Sir, 2026-12-14: "when i am in a talk with my friend …").
        let talking = AddresseeContext { conversation_open: true, ..ctx() };
        let answer = AddresseeContext { scene: asked("When does your brother arrive, Sir?"), ..talking };
        assert_eq!(classify_addressee("He said he would come later", &answer), Addressee::Conversation);
        assert_eq!(classify_addressee("He said he would come later", &talking), Addressee::Unaddressed);
        let hands_free = AddresseeContext { wake_required: false, ..ctx() };
        assert_eq!(classify_addressee("I was thinking about the holidays", &hands_free), Addressee::Unaddressed);
        assert_eq!(classify_addressee("Tell me about the holidays in Japan", &hands_free), Addressee::DirectIntent);
        // The second half of a sentence that was his is his, whatever it says.
        assert_eq!(classify_addressee("and then he said", &AddresseeContext { finishing: true, ..ctx() }), Addressee::Conversation);
    }

    #[test]
    fn game_and_discord_banter_is_ignored_but_commands_are_not() {
        let gaming = AddresseeContext { gaming: true, ..ctx() };
        for chatter in ["He's behind you, push him!", "nice", "Can you heal me?", "lol that was cracked", "Er ist links, drauf!"] {
            assert_eq!(classify_addressee(chatter, &gaming), Addressee::Chatter, "{chatter}");
        }
        for command in ["Play Highway to Hell", "Pause the music", "What classes do I have tomorrow?", "Open Spotify", "Make the orb bigger"] {
            assert_eq!(classify_addressee(command, &gaming), Addressee::DirectIntent, "{command}");
        }
        let open = AddresseeContext { conversation_open: true, scene: asked("Shall I do that for every day, Sir?"), ..gaming };
        assert_eq!(classify_addressee("Yes, do that for the whole week", &open), Addressee::Conversation);
        assert_eq!(classify_addressee("Yes, please.", &open), Addressee::Conversation, "an answer to JAI's question");
        assert_eq!(classify_addressee("Yes, please.", &gaming), Addressee::Chatter, "no open question: banter");
        assert!(is_game_or_voice_chat("Discord.exe") && is_game_or_voice_chat("javaw") && !is_game_or_voice_chat("Code"));
        // "Close" from a Discord friend never hides JAI; said to him it does. (With nothing of
        // his up: a block another test has on the board makes a bare "close" an order for it.)
        let (_dock, _board) = (crate::hud_dock::test_lock(), crate::hud_board::test_lock());
        if !crate::hud_board::is_active() && crate::hud_dock::open_blocks().is_empty() {
            assert_eq!(classify_addressee("Close", &gaming), Addressee::Chatter);
        }
        let hands_free = AddresseeContext { wake_required: false, ..ctx() };
        assert_eq!(classify_addressee("Minimize", &hands_free), Addressee::Unaddressed);
        assert_eq!(classify_addressee("Close", &AddresseeContext { wake_word: true, ..ctx() }), Addressee::WakeWord);
        assert_eq!(classify_addressee("Pause", &gaming), Addressee::DirectIntent, "music commands still work over a game");
    }

    /// What is said while he speaks: at the desk it is his but for talk, in a call or a game only
    /// an order is (Sir's talk with his friends stopped him and was answered, 2026-12-23).
    #[test]
    fn talk_over_him_is_weighed_like_any_other() {
        let desk = AddresseeContext { conversation_open: true, scene: crate::addressee::Scene { over_him: true, since_him: Some(0.0), ..Default::default() }, ..ctx() };
        let call = AddresseeContext { gaming: true, scene: crate::addressee::Scene { since_him: Some(0.0), ..Default::default() }, ..ctx() };
        for his in ["No, the other one", "Wait.", "What does that mean?", "Psst!", "Open Spotify"] {
            assert!(classify_addressee(his, &desk).accepted(), "{his}");
        }
        for theirs in ["Yeah, okay.", "He said he would come later", "Bro, did you see that?", "Alter, was macht der denn da?"] {
            assert!(!classify_addressee(theirs, &desk).accepted(), "{theirs}");
        }
        for theirs in ["No, the other one", "Wait.", "I'm going to the toilet", "I'm gonna eat something real quick", "Hast du das gesehen?"] {
            assert!(!classify_addressee(theirs, &call).accepted(), "{theirs}");
        }
        assert!(classify_addressee("Open Spotify", &call).accepted());
    }

    /// Sir, 2026-11-21: "When i simply say things like pause, play, mute, unmute, continue or so
    /// even if i dont say the wake word JAI should execute it immidiatly". jai.log: "Pause." alone
    /// (384 ms) was addressed, then refused by the voice lock at a likeness of 0.10: such a word
    /// is too short to judge, and passes (`app`). Everything else waits for his name.
    #[test]
    fn a_bare_media_word_is_his_at_once() {
        for said in ["Pause.", "Play", "Mute.", "Unmute", "Continue.", "Resume", "Next song", "Skip", "Louder", "Stop", "weiter", "Stumm", "Ton an", "nächstes Lied"] {
            assert!(bare_media_order(said), "{said}");
            assert_eq!(classify_addressee(said, &ctx()), Addressee::DirectIntent, "{said}");
        }
        for said in ["Close", "Minimise", "Play Highway to Hell", "Pause the game for me, Max", "Open Chrome", "Next time maybe"] {
            assert!(!bare_media_order(said), "{said}");
        }
    }

    /// Sir, 2026-11-26: over speakers "he hears himself and stops talking". The gauge learns
    /// how loud his voice comes back; Sir must be louder than that to speak over him. With a
    /// headset the microphone hears only the room, and Sir's voice gets through as before.
    #[test]
    fn his_echo_is_learned_and_only_a_louder_voice_speaks_over_him() {
        // Speakers: the microphone hears his voice at a third of what he plays, half a second late.
        let mut speakers = EchoGauge::default();
        let played = |k: usize| if k % 8 < 6 { 0.2 } else { 0.0 };
        let mut floor = 0.0;
        for k in 0..200 {
            let heard = if k >= 3 { played(k - 3) / 3.0 } else { 0.0 } + 0.002;
            floor = speakers.frame(played(k), heard, true, false);
            assert!(heard < floor.max(0.01) || k < 24, "frame {k}: his own echo {heard} over the floor {floor}");
        }
        assert!(speakers.coupling > SPEAKERS, "speakers: {}", speakers.coupling);
        assert!(0.2 > floor, "Sir at 0.2 speaks over him: floor {floor}");
        // A headset: the microphone hears the room only.
        let mut headset = EchoGauge::default();
        for k in 0..200 {
            floor = headset.frame(played(k), 0.002, true, false);
        }
        assert!(headset.coupling < SPEAKERS && floor < 0.01, "headset: {} {floor}", headset.coupling);
        // Loud music in the room is not his voice, with a headset or with speakers.
        let music = |k: usize| 0.05 + 0.03 * ((k * 7 % 11) as f32 / 10.0);
        for back in [0.0, 1.0 / 3.0] {
            let mut gauge = EchoGauge::default();
            for k in 0..200 {
                gauge.frame(0.0, music(k), false, false);
            }
            for k in 0..200 {
                let echo = if k >= 3 { played(k - 3) * back } else { 0.0 };
                gauge.frame(played(k), (echo * echo + music(k).powi(2)).sqrt(), true, false);
            }
            assert_eq!(gauge.coupling > SPEAKERS, back > 0.0, "music, {back} of his voice comes back: {}", gauge.coupling);
        }
        // Not speaking: nothing is his echo.
        assert_eq!(speakers.frame(0.2, 0.05, false, false), 0.0);
    }
}

/// Monotonic milliseconds since process start.
pub fn now_ms() -> u64 {
    CLOCK.elapsed().as_millis() as u64
}

/// ALSA can report a lost device in a tight loop. Wake the thread that owns the
/// stream on the first error so it can close it, even if opening hasn't returned yet.
pub(crate) fn stream_fault(failed: Arc<AtomicBool>) -> impl Fn() -> bool {
    let owner = std::thread::current();
    move || {
        let first = !failed.swap(true, Ordering::AcqRel);
        if first {
            owner.unpark();
        }
        first
    }
}

/// True the first time a device name is reported as missing: a stale saved name (another OS's)
/// warned on every start and every reopen.
pub fn first_missing(kind: &str, name: &str) -> bool {
    static SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let key = format!("{kind}|{name}");
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let new = !seen.contains(&key);
    if new {
        seen.push(key);
    }
    new
}

fn f32_atomic(v: f32) -> AtomicU32 {
    AtomicU32::new(v.to_bits())
}

fn load_f32(a: &AtomicU32) -> f32 {
    f32::from_bits(a.load(Ordering::Relaxed))
}

/// State shared between capture, TTS, the orchestrator and the HUD.
pub struct AudioControls {
    pub mic_enabled: AtomicBool,
    /// The self-test's guarantee: the microphone's audio is dropped whatever its switch or the
    /// push-to-talk key say (the test clicks the `[ MIC ]` chip; the room must not get in).
    deaf: AtomicBool,
    pub ptt_active: AtomicBool,
    pub wake_word_required: AtomicBool,
    /// IS_SPEAKING: JAI audio is being played.
    pub is_speaking: AtomicBool,
    /// An LLM/tool turn is in progress (thinking or speaking).
    pub turn_active: AtomicBool,
    /// Sir is mid-utterance (VAD speaking/hangover or push-to-talk held).
    pub in_speech: AtomicBool,
    pub mic_test_requested: AtomicBool,
    pub recalibrate_requested: AtomicBool,
    device_switch: AtomicBool,
    speech_tail_until: AtomicU64,
    window_until: AtomicU64,
    start_threshold: AtomicU32,
    release_threshold: AtomicU32,
    noise_multiplier: AtomicU32,
    hangover_ms: AtomicU32,
    noise_floor: AtomicU32,
    requested_mic: Mutex<Option<String>>,
    active_mic: Mutex<String>,
    /// Acoustic radar gestures: bit 0 = double clap, bit 1 = door knock.
    acoustic_flags: AtomicU8,
    acoustic_sensitivity: AtomicU32,
    /// How much of his own voice the microphone hears back (`EchoGauge::coupling`, f32 bits).
    echo_coupling: AtomicU32,
    echo_forgotten: AtomicBool,
}

/// The coupling above which the microphone hears his voice back from speakers (a headset's
/// stays near nothing).
const SPEAKERS: f32 = 0.12;
/// How much louder than his own echo Sir's voice must be to speak over him (about 7 dB).
const ECHO_MARGIN: f32 = 2.2;

/// What his own voice comes back as at the microphone, measured while he talks: his output's
/// loudness over the last half second (the echo arrives late) against what the microphone hears.
/// (Sir, 2026-11-26: "when I have JAI speaking over speakers he hears himself and stops talking".)
pub struct EchoGauge {
    played: std::collections::VecDeque<f32>,
    ratios: std::collections::VecDeque<f32>,
    /// What the microphone hears while nobody speaks: music in the room is none of his voice.
    room: std::collections::VecDeque<f32>,
    /// Microphone loudness per unit of his output (the 80th percentile of the last ~4 s of his speech).
    pub coupling: f32,
}

impl Default for EchoGauge {
    fn default() -> Self {
        // (Until it has heard him, speakers are assumed: his first words must not cut themselves off.)
        Self { played: Default::default(), ratios: Default::default(), room: Default::default(), coupling: 0.3 }
    }
}

impl EchoGauge {
    /// One frame: how loud he plays (`played`, rms of his output) and how loud the microphone
    /// hears (`heard`), while he speaks or not; the loudness below which the frame is his echo.
    pub fn frame(&mut self, played: f32, heard: f32, speaking: bool, sir_speaking: bool) -> f32 {
        self.played.push_back(played);
        if self.played.len() > 16 {
            self.played.pop_front();
        }
        let reference = self.played.iter().copied().fold(0.0f32, f32::max);
        let keep = |all: &mut std::collections::VecDeque<f32>, one: f32| {
            all.push_back(one);
            if all.len() > 128 {
                all.pop_front();
            }
        };
        if !speaking {
            if !sir_speaking && reference < 0.001 {
                keep(&mut self.room, heard);
            }
            return 0.0;
        }
        // (What the microphone hears while Sir is speaking says nothing of the echo.)
        if !sir_speaking && reference > 0.01 {
            let high = |all: &std::collections::VecDeque<f32>| {
                let mut sorted: Vec<f32> = all.iter().copied().collect();
                sorted.sort_by(f32::total_cmp);
                sorted.get(sorted.len() * 4 / 5).copied().unwrap_or(0.0)
            };
            let his = (heard * heard - high(&self.room).powi(2)).max(0.0).sqrt();
            keep(&mut self.ratios, (his / reference).min(4.0));
            if self.ratios.len() >= 24 {
                self.coupling = high(&self.ratios);
            }
        }
        self.coupling * reference * ECHO_MARGIN
    }
}

const CLAP: u8 = 1;
const KNOCK: u8 = 2;
const SNEEZE: u8 = 4;
/// How long after JAI's audio ends the microphone still counts what it hears as his echo.
const ECHO_TAIL_MS: u64 = 350;

fn acoustic_bits(a: &AcousticSettings) -> u8 {
    (if a.double_clap { CLAP } else { 0 }) | (if a.knock_alert { KNOCK } else { 0 }) | (if a.bless_sneezes { SNEEZE } else { 0 })
}

impl AudioControls {
    pub fn new(cfg: &JaiConfig) -> Self {
        Self {
            mic_enabled: AtomicBool::new(true),
            deaf: AtomicBool::new(false),
            ptt_active: AtomicBool::new(false),
            wake_word_required: AtomicBool::new(cfg.wake_word_required),
            is_speaking: AtomicBool::new(false),
            turn_active: AtomicBool::new(false),
            in_speech: AtomicBool::new(false),
            mic_test_requested: AtomicBool::new(false),
            recalibrate_requested: AtomicBool::new(false),
            device_switch: AtomicBool::new(false),
            speech_tail_until: AtomicU64::new(0),
            window_until: AtomicU64::new(0),
            start_threshold: f32_atomic(cfg.vad_start_threshold),
            release_threshold: f32_atomic(cfg.vad_release_threshold),
            noise_multiplier: f32_atomic(cfg.vad_noise_multiplier),
            hangover_ms: AtomicU32::new(cfg.silence_hangover_ms),
            noise_floor: f32_atomic(0.0),
            requested_mic: Mutex::new(cfg.preferred_mic.clone()),
            active_mic: Mutex::new("—".to_string()),
            acoustic_flags: AtomicU8::new(acoustic_bits(&cfg.acoustic)),
            acoustic_sensitivity: f32_atomic(cfg.acoustic.sensitivity),
            echo_coupling: f32_atomic(EchoGauge::default().coupling),
            echo_forgotten: AtomicBool::new(false),
        }
    }

    /// His voice comes from somewhere else now: what the microphone hears back of it is to be learnt anew, and until then speakers are assumed.
    pub fn forget_echo(&self) {
        self.echo_forgotten.store(true, Ordering::Release);
    }

    /// The microphone hears his voice back (speakers): words heard over him wait for their
    /// transcript before they stop him, and his own come to nothing (`tts::echoes_him`).
    pub fn hears_himself(&self) -> bool {
        load_f32(&self.echo_coupling) >= SPEAKERS
    }

    /// Applies changed acoustic-radar settings live.
    pub fn set_acoustic(&self, a: &AcousticSettings) {
        self.acoustic_flags.store(acoustic_bits(a), Ordering::Release);
        self.acoustic_sensitivity.store(a.sensitivity.clamp(0.5, 2.0).to_bits(), Ordering::Relaxed);
    }

    /// The sounds he waits for besides words: 2 = any (a rule or a protocol waits on one), 1 = two claps or a knock, 0 = none.
    pub fn sounds_awaited(&self) -> u8 {
        if crate::sound_sense::wanted() { 2 } else { u8::from(self.acoustic_flags.load(Ordering::Acquire) & (CLAP | KNOCK) != 0) }
    }

    pub fn vad_live(&self) -> (f32, f32, f32, u32) {
        (
            load_f32(&self.start_threshold),
            load_f32(&self.release_threshold),
            load_f32(&self.noise_multiplier),
            self.hangover_ms.load(Ordering::Relaxed),
        )
    }

    /// The room's noise as the VAD measures it right now (linear, 0-1).
    pub fn noise_floor_now(&self) -> f32 {
        f32::from_bits(self.noise_floor.load(Ordering::Relaxed))
    }

    pub fn set_vad(&self, start: Option<f32>, release: Option<f32>, hangover_ms: Option<u32>, multiplier: Option<f32>) {
        if let Some(s) = start {
            self.start_threshold.store(s.clamp(0.05, 0.98).to_bits(), Ordering::Relaxed);
        }
        let start = load_f32(&self.start_threshold);
        let release = release.unwrap_or_else(|| load_f32(&self.release_threshold)).clamp(0.02, start);
        self.release_threshold.store(release.to_bits(), Ordering::Relaxed);
        if let Some(h) = hangover_ms {
            self.hangover_ms.store(h.clamp(96, 3000), Ordering::Relaxed);
        }
        if let Some(m) = multiplier {
            self.noise_multiplier.store(m.clamp(1.0, 10.0).to_bits(), Ordering::Relaxed);
        }
    }

    /// Marks playback start/stop. Stopping leaves a 350 ms echo-tail guard (room reverb, the
    /// speaker's last syllable reaching the mic): JAI never hears himself as a wake word.
    pub fn set_speaking(&self, speaking: bool) {
        self.is_speaking.store(speaking, Ordering::Release);
        if !speaking {
            self.speech_tail_until.store(now_ms() + ECHO_TAIL_MS, Ordering::Release);
        }
    }

    /// JAI makes a short sound of his own (a chime) for `ms`: the microphone treats it and the
    /// echo tail after it as his voice.
    pub fn guard_echo(&self, ms: u64) {
        self.speech_tail_until.fetch_max(now_ms() + ms + ECHO_TAIL_MS, Ordering::AcqRel);
    }

    pub fn speaking_or_tail(&self) -> bool {
        self.is_speaking.load(Ordering::Acquire) || now_ms() < self.speech_tail_until.load(Ordering::Acquire)
    }

    /// Opens the active conversation window (wake word not needed until it expires).
    pub fn open_window(&self, secs: u64) {
        self.window_until.store(now_ms() + secs * 1000, Ordering::Release);
    }

    pub fn close_window(&self) {
        self.window_until.store(0, Ordering::Release);
    }

    pub fn window_remaining_ms(&self) -> u64 {
        self.window_until.load(Ordering::Acquire).saturating_sub(now_ms())
    }

    /// From now on nothing the microphone picks up is processed, whatever its switch says (the
    /// self-test, which clicks that switch).
    pub fn make_deaf(&self) {
        self.deaf.store(true, Ordering::Release);
    }

    pub fn request_mic(&self, name: Option<String>) {
        let name = name.filter(|n| !n.trim().is_empty() && !n.eq_ignore_ascii_case("auto"));
        *self.requested_mic.lock().unwrap_or_else(|e| e.into_inner()) = name;
        self.device_switch.store(true, Ordering::Release);
    }

    pub fn requested_mic(&self) -> Option<String> {
        self.requested_mic.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn active_mic(&self) -> String {
        self.active_mic.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_active_mic(&self, name: &str) {
        *self.active_mic.lock().unwrap_or_else(|e| e.into_inner()) = name.to_string();
        *FAILED_OVER.lock().unwrap_or_else(|e| e.into_inner()) = name.strip_suffix(FAILOVER).map(str::to_string);
    }
}

/// What the name of the microphone he hears through ends in once he switched to it by himself.
const FAILOVER: &str = " (auto failover)";
static FAILED_OVER: Mutex<Option<String>> = Mutex::new(None);

/// The microphone he switched to by himself because the default one stayed silent (a headset
/// muted on the device): he hears through that one, though the system calls its default muted.
pub fn failed_over_to() -> Option<String> {
    FAILED_OVER.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The microphone he hears Sir with, as a recorder opens it: its number in the sound server, on
/// Windows its name.
pub fn heard_by(preferred: Option<String>) -> Option<String> {
    let (input, name) = select_input_devices(failed_over_to().or(preferred).as_deref()).into_iter().next()?;
    match input {
        #[cfg(target_os = "linux")]
        Input::Pulse(index) => Some(index.to_string()),
        Input::Cpal(_) => cfg!(windows).then_some(name),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioLevel {
    pub rms: f32,
    pub rms_db: f32,
    pub probability: f32,
    pub noise_floor: f32,
    pub start_gate: f32,
    pub start_threshold: f32,
    pub release_threshold: f32,
    pub phase: &'static str,
    pub speaking: bool,
}

#[derive(Debug)]
pub struct Utterance {
    pub pcm: Vec<f32>,
    pub speech_ms: u32,
    pub silence_ms: u32,
    pub reason: EndReason,
    pub barge_in: bool,
    pub ptt: bool,
    /// Speech started inside the conversation window or during an active turn.
    pub in_window: bool,
    pub ended_at: Instant,
}

#[derive(Debug)]
pub enum AudioEvent {
    Level(AudioLevel),
    SpeechStarted { barge_in: bool, ptt: bool },
    /// A pause that may be the end of the utterance: the words so far, exactly as `Utterance`
    /// will carry them if nothing more is said, so Whisper can start on them now.
    Paused { pcm: Vec<f32>, speech_ms: u32 },
    /// While Sir is still speaking: the speech so far, in case he is called in the middle of it
    /// (sent every `mid_talk::EVERY`), and now and then (`words`) for the live line on the HUD.
    SoFar { pcm: Vec<f32>, speech_ms: u32, words: bool },
    /// Sir carried on after such a pause.
    Resumed,
    Utterance(Utterance),
    Discarded { speech_ms: u32 },
    Calibrated { noise_floor: f32 },
    MicTest { pcm: Vec<f32>, peak: f32, rms: f32, mic: String },
    DeviceActive { name: String, sample_rate: u32, channels: u16 },
    /// The acoustic radar: claps, a knock on the door, a click or a sound that lasts, with the
    /// last seconds of the microphone (16 kHz) for the sound model to name it by.
    Acoustic(AcousticEvent, Vec<f32>),
}

pub fn list_input_devices() -> Vec<String> {
    #[cfg(target_os = "linux")]
    if let Some(sources) = crate::pulse_mic::sources() {
        return sources.into_iter().map(|s| s.name).collect();
    }
    cpal::default_host()
        .input_devices()
        .map(|it| it.filter_map(|d| d.name().ok()).collect())
        .unwrap_or_default()
}

/// A microphone to open: one of cpal's, or (Linux) one of the sound server's by its index.
enum Input {
    Cpal(cpal::Device),
    #[cfg(target_os = "linux")]
    Pulse(u32),
}

/// The sound server's microphones he hears at once (Linux): the default and two more for failover.
#[cfg(target_os = "linux")]
const MOST_SOURCES: usize = 3;

/// Which of the sound server's microphones to open (Linux): the one Sir chose; else the server's
/// default first, then the PC's other microphones of its own, which the failover turns to when the
/// default one hears nothing (a headset's microphone that is off, while Sir speaks into the desk's).
#[cfg(target_os = "linux")]
fn pick_sources<'a>(sources: &'a [crate::pulse_mic::Source], preferred: Option<&str>) -> Vec<&'a crate::pulse_mic::Source> {
    if let Some(i) = preferred.and_then(|p| chosen_at(sources.iter().map(|s| s.name.as_str()), p)) {
        return vec![&sources[i]];
    }
    let mut picked: Vec<&crate::pulse_mic::Source> = sources.iter().filter(|s| s.default).take(1).collect();
    picked.extend(sources.iter().filter(|s| s.physical && !s.default));
    if picked.is_empty() {
        picked.extend(sources.first());
    }
    picked.truncate(MOST_SOURCES);
    picked
}

/// The microphones he would open now, by name, where they are others than those that are `open`.
#[cfg(target_os = "linux")]
fn other_microphones<'a>(sources: &'a [crate::pulse_mic::Source], preferred: Option<&str>, open: &[&str]) -> Option<Vec<&'a str>> {
    let now: Vec<&str> = pick_sources(sources, preferred).into_iter().map(|s| s.name.as_str()).collect();
    (!now.is_empty() && now != open).then_some(now)
}

/// A stream that delivers no sound this long has stalled.
const MIC_STALL: Duration = Duration::from_secs(4);

/// Whether an input of this name is no microphone of its own (`linux`: ALSA's names).
fn is_virtual(name: &str, linux: bool) -> bool {
    let l = name.to_lowercase();
    // (On Linux every ALSA name but the sound server's own is a plugin or a raw card, which
    // PipeWire holds: opened beside it, a raw card takes the microphone from Sir's default one,
    // and a plugin such as "null" or "samplerate" hears nothing of its own.)
    if linux && !matches!(l.as_str(), "default" | "pipewire" | "pulse") {
        return true;
    }
    ["stereo mix", "stereomix", "what u hear", "vb-audio", "cable output", "voicemeeter", "steam streaming", "loopback", "monitor of"]
        .iter()
        .any(|k| l.contains(k))
}

/// Where the microphone Sir chose stands among `names`: the same name, else one that holds it.
fn chosen_at<'a>(names: impl Iterator<Item = &'a str> + Clone, preferred: &str) -> Option<usize> {
    let p = preferred.to_lowercase();
    names.clone().position(|n| n.to_lowercase() == p).or_else(|| names.map(str::to_lowercase).position(|n| n.contains(&p)))
}

/// Preferred device (exact, then substring match); otherwise the default input plus one more
/// physical microphone for failover (on Linux the sound server's: `pick_sources`).
fn select_input_devices(preferred: Option<&str>) -> Vec<(Input, String)> {
    #[cfg(target_os = "linux")]
    if let Some(sources) = crate::pulse_mic::sources() {
        if let Some(pref) = preferred.filter(|p| chosen_at(sources.iter().map(|s| s.name.as_str()), p).is_none()) {
            if first_missing("mic", pref) {
                warn!("[MIC] Preferred microphone '{pref}' not found; using automatic selection.");
            }
        }
        return pick_sources(&sources, preferred).into_iter().map(|s| (Input::Pulse(s.index), s.name.clone())).collect();
    }
    let host = cpal::default_host();
    // (Android lists every input under the phone's name, the system's own mix among them, which
    // no app may record: the one it picks itself is the microphone.)
    if cfg!(target_os = "android") {
        return host.default_input_device().map(|d| (Input::Cpal(d), "default".to_string())).into_iter().collect();
    }
    let all: Vec<(cpal::Device, String)> = host
        .input_devices()
        .map(|it| it.filter_map(|d| d.name().ok().map(|n| (d, n))).collect())
        .unwrap_or_default();

    if let Some(pref) = preferred {
        if let Some(i) = chosen_at(all.iter().map(|(_, n)| n.as_str()), pref) {
            return all.into_iter().skip(i).take(1).map(|(d, n)| (Input::Cpal(d), n)).collect();
        }
        if first_missing("mic", pref) {
                warn!("[MIC] Preferred microphone '{pref}' not found; using automatic selection.");
            }
    }

    let default_name = host.default_input_device().and_then(|d| d.name().ok());
    let mut chosen: Vec<(cpal::Device, String)> = Vec::new();
    let mut rest: Vec<(cpal::Device, String)> = Vec::new();
    for (d, n) in all {
        if Some(&n) == default_name.as_ref() && chosen.is_empty() {
            chosen.push((d, n));
        } else if !is_virtual(&n, cfg!(target_os = "linux")) && d.default_input_config().is_ok() {
            rest.push((d, n));
        }
    }
    if chosen.is_empty() {
        if let Some(first) = rest.pop() {
            chosen.push(first);
        }
    }
    // (On Linux the sound server's default is the microphone Sir chose in Plasma's settings: a
    // second stream through it would hear the same microphone twice. A phone gives its
    // microphone to one stream: a second one takes it from the first.)
    if let Some(backup) = rest.into_iter().next().filter(|_| cfg!(windows)) {
        chosen.push(backup);
    }
    chosen.into_iter().map(|(d, n)| (Input::Cpal(d), n)).collect()
}

struct DeviceFeed {
    name: String,
    sample_rate: u32,
    channels: u16,
    consumer: HeapConsumer<f32>,
}

/// One notification per block, shared by every microphone. Unpark keeps a pending wake
/// even if the block arrives between the reader checking the ring and going to sleep.
struct Deliveries {
    count: AtomicU64,
    reader: std::thread::Thread,
}

impl Deliveries {
    fn ready(&self) {
        self.count.fetch_add(1, Ordering::Relaxed);
        self.reader.unpark();
    }
}

fn build_input<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut producer: HeapProducer<f32>,
    (failed, alive): (Arc<AtomicBool>, Arc<Deliveries>),
    name: String,
) -> Result<cpal::Stream, cpal::BuildStreamError>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let first_fault = stream_fault(failed);
    device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            if channels == 1 {
                producer.push_iter(&mut data.iter().copied().map(f32::from_sample));
                alive.ready();
                return;
            }
            // Some USB mics deliver signal on one channel of a stereo stream only; averaging
            // would halve the level, so use the live channel when the others are (near) silent.
            let tracked = channels.min(8);
            let mut energy = [0.0f32; 8];
            for frame in data.chunks_exact(channels) {
                for (c, &s) in frame.iter().take(tracked).enumerate() {
                    let v = f32::from_sample(s);
                    energy[c] += v * v;
                }
            }
            let (best, max_e) = energy[..tracked]
                .iter()
                .enumerate()
                .fold((0, 0.0f32), |acc, (i, &e)| if e > acc.1 { (i, e) } else { acc });
            let min_e = energy[..tracked].iter().copied().fold(f32::MAX, f32::min);
            let single = max_e > 1e-9 && min_e < max_e * 0.01;
            producer.push_iter(&mut data.chunks_exact(channels).map(|frame| {
                if single {
                    f32::from_sample(frame[best])
                } else {
                    frame.iter().map(|&s| f32::from_sample(s)).sum::<f32>() / channels as f32
                }
            }));
            alive.ready();
        },
        move |err| {
            if first_fault() {
                warn!("[MIC] Stream error on '{name}': {err}");
            }
        },
        None,
    )
}

/// Opens one microphone: what keeps it open (dropped, it stops) and its feed.
fn open_input(input: &Input, name: &str, failed: &Arc<AtomicBool>, alive: &Arc<Deliveries>) -> Result<(Box<dyn std::any::Any>, DeviceFeed), String> {
    let device = match input {
        Input::Cpal(device) => device,
        #[cfg(target_os = "linux")]
        Input::Pulse(index) => {
            let rate = crate::pulse_mic::RATE;
            let (mut producer, consumer) = HeapRb::<f32>::new(rate as usize * 2).split();
            let alive = Arc::clone(alive);
            let capture = crate::pulse_mic::capture(*index, move |samples| {
                let _ = producer.push_slice(samples);
                alive.ready();
            })?;
            info!("[MIC] Capturing '{name}' ({rate} Hz, 1 ch, through the sound server)");
            return Ok((Box::new(capture), DeviceFeed { name: name.to_string(), sample_rate: rate, channels: 1, consumer }));
        }
    };
    let supported = device.default_input_config().map_err(|e| e.to_string())?;
    let sample_rate = supported.sample_rate().0;
    let channels = supported.channels();
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let (producer, consumer) = HeapRb::<f32>::new(sample_rate as usize * 2).split();
    let f = (Arc::clone(failed), Arc::clone(alive));
    let n = name.to_string();
    let stream = match format {
        SampleFormat::F32 => build_input::<f32>(device, &config, producer, f, n),
        SampleFormat::I16 => build_input::<i16>(device, &config, producer, f, n),
        SampleFormat::U16 => build_input::<u16>(device, &config, producer, f, n),
        SampleFormat::I32 => build_input::<i32>(device, &config, producer, f, n),
        SampleFormat::U8 => build_input::<u8>(device, &config, producer, f, n),
        SampleFormat::F64 => build_input::<f64>(device, &config, producer, f, n),
        other => return Err(format!("unsupported sample format {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    info!("[MIC] Capturing '{name}' ({sample_rate} Hz, {channels} ch, {format:?})");
    Ok((
        Box::new(stream),
        DeviceFeed {
            name: name.to_string(),
            sample_rate,
            channels,
            consumer,
        },
    ))
}

fn mic_thread(controls: Arc<AudioControls>, feeds_tx: mpsc::Sender<Vec<DeviceFeed>>, reader: std::thread::Thread) {
    // The phone gives him the microphone once Sir has allowed it.
    #[cfg(target_os = "android")]
    crate::android::hear();
    // (Each delivery of sound counts here: a stream that stops delivering without an error, as
    // one through a sound server that restarted does, is opened again.)
    let alive = Arc::new(Deliveries { count: AtomicU64::new(0), reader });
    let mut warned_empty = false;
    loop {
        let requested = controls.requested_mic();
        let devices = select_input_devices(requested.as_deref());
        if devices.is_empty() {
            if !warned_empty {
                warn!("[MIC] No microphone found; retrying every 2 s.");
                warned_empty = true;
            }
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        warned_empty = false;

        let failed = Arc::new(AtomicBool::new(false));
        let mut streams = Vec::new();
        let mut feeds = Vec::new();
        for (device, name) in &devices {
            match open_input(device, name, &failed, &alive) {
                Ok((stream, feed)) => {
                    streams.push(stream);
                    feeds.push(feed);
                }
                Err(e) => warn!("[MIC] Could not open '{name}': {e}"),
            }
        }
        if feeds.is_empty() {
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        if feeds_tx.send(feeds).is_err() {
            return;
        }
        alive.reader.unpark();
        // (His chosen microphone can come after J.A.I., as at login: on another one, it is looked
        // for every few seconds and taken once it is there.)
        #[cfg(not(target_os = "linux"))]
        let missing = requested.filter(|p| chosen_at(devices.iter().map(|(_, n)| n.as_str()), p).is_none());
        let mut looked = Instant::now();
        let mut heard = (alive.count.load(Ordering::Relaxed), Instant::now());
        while !controls.device_switch.swap(false, Ordering::AcqRel) {
            if failed.load(Ordering::Acquire) {
                break;
            }
            let count = alive.count.load(Ordering::Relaxed);
            if count != heard.0 {
                heard = (count, Instant::now());
            } else if heard.1.elapsed() >= MIC_STALL {
                warn!("[MIC] No sound delivered for {:?} (the sound server restarted?); reopening.", heard.1.elapsed());
                break;
            }
            // (At login he comes before the sound server, and its microphones come one by one: on
            // ALSA's default alone, a headset's that was off, he heard nothing for a whole evening
            // (2026-12-26). So what he would open now is looked at again, and one plugged in later
            // is heard too; never in the middle of a sentence.)
            #[cfg(target_os = "linux")]
            if looked.elapsed() >= Duration::from_secs(if crate::PROCESS_START.elapsed() < Duration::from_secs(120) { 5 } else { 30 }) && !controls.in_speech.load(Ordering::Acquire) {
                looked = Instant::now();
                let open: Vec<&str> = devices.iter().map(|(_, n)| n.as_str()).collect();
                if let Some(names) = other_microphones(&crate::pulse_mic::sources().unwrap_or_default(), requested.as_deref(), &open) {
                    info!("[MIC] The microphones are others now: {}.", names.join(", "));
                    break;
                }
            }
            #[cfg(not(target_os = "linux"))]
            if let Some(p) = missing.as_deref().filter(|_| looked.elapsed() >= Duration::from_secs(5)) {
                looked = Instant::now();
                // (Only one that can be opened: a working microphone is not left for a dead one.)
                let names: Vec<String> = cpal::default_host().input_devices().map(|it| it.filter(|d| d.default_input_config().is_ok()).filter_map(|d| d.name().ok()).collect()).unwrap_or_default();
                if chosen_at(names.iter().map(String::as_str), p).is_some() {
                    info!("[MIC] '{p}' is here now: switching to it.");
                    break;
                }
            }
            std::thread::park_timeout(Duration::from_millis(100));
        }
        let retry = failed.load(Ordering::Acquire);
        drop(streams);
        if retry {
            warn!("[MIC] Input stream failed (device unplugged?); reopening.");
            std::thread::sleep(Duration::from_millis(500));
        }
    }
}

struct FeedState {
    feed: DeviceFeed,
    resampler: StreamResampler,
    last_signal: Instant,
    /// What is heard there while he listens to another one.
    aside: Option<Aside>,
}

/// Starts capture + VAD. Events are delivered on `events`.
pub fn spawn(cfg: &JaiConfig, controls: Arc<AudioControls>, events: UnboundedSender<AudioEvent>) {
    let (feeds_tx, feeds_rx) = mpsc::channel::<Vec<DeviceFeed>>();
    let mic_controls = Arc::clone(&controls);
    let cfg = cfg.clone();
    let reader = match std::thread::Builder::new()
        .name("jai-vad".into())
        .spawn(move || crate::crash_guard::supervise("jai-vad", || vad_thread(cfg.clone(), Arc::clone(&controls), &feeds_rx, events.clone())))
    {
        Ok(handle) => handle.thread().clone(),
        Err(e) => {
            error!("[VAD] Could not start VAD thread: {e}");
            return;
        }
    };
    if let Err(e) = std::thread::Builder::new()
        .name("jai-mic".into())
        .spawn(move || crate::crash_guard::supervise("jai-mic", || mic_thread(Arc::clone(&mic_controls), feeds_tx.clone(), reader.clone())))
    {
        error!("[MIC] Could not start capture thread: {e}");
    }
}

fn vad_thread(
    cfg: JaiConfig,
    controls: Arc<AudioControls>,
    feeds_rx: &mpsc::Receiver<Vec<DeviceFeed>>,
    events: UnboundedSender<AudioEvent>,
) {
    crate::platform::raise_thread_priority(true);
    crate::models::wait();
    let load = || SileroVad::load(Path::new(&cfg.silero_vad_model_path));
    let silero = match load() {
        Ok(s) => Some(s),
        Err(e) => {
            error!("[VAD] Silero VAD unavailable ({e}); falling back to energy-only detection.");
            None
        }
    };
    // The microphone he listens to. (The energy gate listens to the voice band, 100 Hz – 3.5 kHz, not the whole room.)
    let mut here = Aside::new(VadParams::from_config(&cfg), silero, cfg.silero_vad_model_path.clone().into());
    let mut radar = AcousticRadar::new(cfg.acoustic.sensitivity);
    let mut echo = EchoGauge::default();
    // The last three seconds the radar heard: what the sound model names a sound by.
    let mut heard: std::collections::VecDeque<f32> = std::collections::VecDeque::with_capacity(48_000);
    let mut feeds: Vec<FeedState> = Vec::new();
    let mut active = 0usize;
    // A speech that another microphone has begun to hear.
    let mut taken_over = false;
    let mut scratch = vec![0.0f32; 8192];
    let mut mic_test: Option<Vec<f32>> = None;
    let mut last_level = Instant::now();
    // When the speech so far was last handed over, and how often (None between utterances).
    let mut live_at: Option<(Instant, u32)> = None;
    let mut started_in_window = false;
    let mut muted_reported = false;

    loop {
        match feeds_rx.try_recv() {
            Ok(new_feeds) => {
                feeds = new_feeds
                    .into_iter()
                    .enumerate()
                    .map(|(i, f)| FeedState {
                        resampler: StreamResampler::new(f.sample_rate, vad::SAMPLE_RATE),
                        feed: f,
                        last_signal: Instant::now(),
                        aside: (i > 0).then(|| Aside::new(VadParams::from_config(&cfg), here.silero.as_ref().and_then(|_| load().ok()), cfg.silero_vad_model_path.clone().into())),
                    })
                    .collect();
                (here.stands, taken_over) = (Stands::default(), false);
                active = 0;
                here.pcm.clear();
                if let Some(s) = here.silero.as_mut() {
                    s.reset();
                }
                here.machine.recalibrate();
                let label = if feeds.len() > 1 {
                    format!("{} (auto, failover: {})", feeds[0].feed.name, feeds[1].feed.name)
                } else {
                    feeds[0].feed.name.clone()
                };
                controls.set_active_mic(&label);
                let _ = events.send(AudioEvent::DeviceActive {
                    name: feeds[0].feed.name.clone(),
                    sample_rate: feeds[0].feed.sample_rate,
                    channels: feeds[0].feed.channels,
                });
            }
            Err(mpsc::TryRecvError::Disconnected) if feeds.is_empty() => return,
            Err(_) => {}
        }
        if feeds.is_empty() {
            std::thread::park_timeout(Duration::from_secs(2));
            continue;
        }

        let mut got_audio = false;
        for (i, f) in feeds.iter_mut().enumerate() {
            loop {
                let n = f.feed.consumer.pop_slice(&mut scratch);
                if n == 0 {
                    break;
                }
                got_audio = true;
                if dsp::rms(&scratch[..n]) > 0.0008 {
                    f.last_signal = Instant::now();
                }
                if i == active {
                    f.resampler.process(&scratch[..n], &mut here.pcm);
                } else if let Some(aside) = f.aside.as_mut() {
                    f.resampler.process(&scratch[..n], &mut aside.pcm);
                }
            }
        }

        // Somebody speaks whom another microphone hears much better, or it alone.
        let off = controls.deaf.load(Ordering::Acquire) || !controls.mic_enabled.load(Ordering::Acquire) || controls.ptt_active.load(Ordering::Acquire)
            || controls.speaking_or_tail() || mic_test.is_some() || crate::voice_memos::recording();
        if controls.echo_forgotten.swap(false, Ordering::AcqRel) {
            echo = EchoGauge::default();
        }
        let live = controls.vad_live();
        feeds.iter_mut().filter_map(|f| f.aside.as_mut()).for_each(|aside| aside.listen(live, off));
        if let Some(i) = crate::microphones::better(&mut here.stands, feeds.iter().enumerate().filter_map(|(i, f)| Some((i, f.aside.as_ref()?.stands)))) {
            if let Some(mut there) = feeds[i].aside.take() {
                info!("[MIC] '{}' hears the voice {:.0} dB over the room, '{}' {}: he listens there.", feeds[i].feed.name, there.stands.over, feeds[active].feed.name, if here.stands.frames > 0 { format!("only {:.0}", here.stands.over) } else { "not at all".into() });
                // (That speech has begun there; here it may have, too.)
                taken_over = !here.machine.in_utterance();
                std::mem::swap(&mut here, &mut there);
                there.rests();
                feeds[active].aside = Some(there);
                active = i;
                // (How much of his own voice comes back there is not known yet.)
                echo = EchoGauge::default();
                controls.set_active_mic(&feeds[i].feed.name);
            }
        }

        // Failover between microphones (only when the active one is dead and another is live).
        if feeds.len() > 1 && feeds[active].last_signal.elapsed() > Duration::from_millis(1500) {
            if let Some((i, _)) = feeds
                .iter()
                .enumerate()
                .find(|(i, f)| *i != active && f.last_signal.elapsed() < Duration::from_millis(300))
            {
                info!(
                    "[MIC] '{}' is silent; switched to '{}'.",
                    feeds[active].feed.name, feeds[i].feed.name
                );
                if let Some(mut there) = feeds[i].aside.take() {
                    std::mem::swap(&mut here, &mut there);
                    there.rests();
                    feeds[active].aside = Some(there);
                }
                active = i;
                echo = EchoGauge::default();
                here.rests();
                controls.set_active_mic(&format!("{}{FAILOVER}", feeds[i].feed.name));
            }
        }

        let mut offset = 0;
        while here.pcm.len() - offset >= FRAME {
            let frame: [f32; FRAME] = here.pcm[offset..offset + FRAME].try_into().unwrap_or([0.0; FRAME]);
            let frame = &frame;
            offset += FRAME;

            let (start, release, multiplier, hangover) = controls.vad_live();
            here.machine.params.apply_live(start, release, multiplier, hangover);
            if controls.recalibrate_requested.swap(false, Ordering::AcqRel) {
                info!("[VAD] Recalibrating noise floor…");
                here.machine.recalibrate();
            }
            if controls.mic_test_requested.swap(false, Ordering::AcqRel) {
                info!("[MIC] Microphone test: recording 2.5 s…");
                mic_test = Some(Vec::with_capacity(40_000));
            }
            if let Some(buf) = mic_test.as_mut() {
                buf.extend_from_slice(frame);
                if buf.len() >= 40_000 {
                    let pcm = mic_test.take().unwrap_or_default();
                    let _ = events.send(AudioEvent::MicTest {
                        peak: dsp::peak(&pcm),
                        rms: dsp::rms(&pcm),
                        mic: controls.active_mic(),
                        pcm,
                    });
                }
            }

            let ptt = controls.ptt_active.load(Ordering::Acquire);
            // (With the microphone off the key still talks, and what it said ends as it is let go.)
            if controls.deaf.load(Ordering::Acquire) || (!controls.mic_enabled.load(Ordering::Acquire) && !ptt && !here.machine.ptt_held()) {
                if here.machine.in_utterance() {
                    here.machine.reset();
                    let _ = events.send(AudioEvent::Discarded { speech_ms: 0 });
                }
                controls.in_speech.store(false, Ordering::Release);
                if !muted_reported {
                    muted_reported = true;
                    let _ = events.send(AudioEvent::Level(AudioLevel {
                        rms: 0.0,
                        rms_db: -120.0,
                        probability: 0.0,
                        noise_floor: here.machine.noise_floor(),
                        start_gate: here.machine.start_gate(),
                        start_threshold: start,
                        release_threshold: release,
                        phase: "muted",
                        speaking: false,
                    }));
                }
                continue;
            }
            muted_reported = false;

            // (In a loud room both are told by the sound without its music and noise.)
            let (prob, rms) = here.hears(frame, false);
            let prob = prob.unwrap_or_else(|| vad::energy_probability(rms, here.machine.noise_floor()));
            let assistant_speaking = controls.speaking_or_tail();
            // Claps, knocks and other sounds only count while nobody is talking (JAI or Sir).
            // Beyond his own two claps and knocks, every sound when a rule or a protocol waits
            // on one, or the protocol window shows what he hears.
            let flags = controls.acoustic_flags.load(Ordering::Acquire);
            let awaited = crate::sound_sense::wanted();
            if flags != 0 || awaited {
                radar.set_sensitivity(load_f32(&controls.acoustic_sensitivity));
                radar.set_personal(crate::sound_sense::personal());
                heard.extend(frame.iter().copied());
                let over = heard.len().saturating_sub(48_000);
                heard.drain(..over);
                // (Not listening, he hears no claps or knocks either: Sir, 2026-11-26.)
                let speaks = here.machine.in_utterance();
                let listening = !assistant_speaking && !ptt && mic_test.is_none() && !speaks && !crate::listening_lock::is_locked();
                // (Words right after a clap, where a protocol waits for some: it is told now.)
                let cut = if speaks && crate::sound_sense::words_awaited() { radar.cut_short() } else { None };
                if let Some(ev) = radar.process(frame, listening).or(cut) {
                    let wanted = awaited
                        || match ev {
                            AcousticEvent::Claps { count: 2 } => flags & CLAP != 0,
                            AcousticEvent::Knock { .. } => flags & KNOCK != 0,
                            // (A sneeze is a click or a short sound to the radar; the model tells.)
                            // (So is a laugh that is no word.)
                            AcousticEvent::Single | AcousticEvent::Sound => flags & SNEEZE != 0 || ev == AcousticEvent::Sound && crate::highlights::on(),
                            _ => false,
                        };
                    if wanted {
                        info!("[RADAR] {ev:?}");
                        // The sound model hears it from 300 ms before it began, a second at least
                        // (without the words that cut it short).
                        let keep = (((radar.span_ms() + 300.0) * 16.0) as usize).clamp(16_000, 48_000);
                        let words = if cut.is_some() { 4_800 } else { 0 };
                        let _ = events.send(AudioEvent::Acoustic(ev, heard.iter().skip(heard.len().saturating_sub(keep)).take(keep - words).copied().collect()));
                    }
                }
            } else {
                radar.reset_patterns();
                heard.clear();
            }
            let echo_floor = echo.frame(crate::tts::output_level(), rms, assistant_speaking, here.machine.in_utterance());
            controls.echo_coupling.store(echo.coupling.to_bits(), Ordering::Relaxed);
            // A voice memo takes what he says, and none of it is an order (`voice_memos`).
            let memo = crate::voice_memos::recording();
            if memo {
                // (Words that break into his "Recording, Sir" are dropped, never taken for an order.)
                if here.machine.in_utterance() {
                    here.machine.reset();
                }
                if !assistant_speaking {
                    crate::voice_memos::hear(frame, prob);
                }
            }
            let ctx = FrameContext {
                assistant_speaking,
                ptt,
                suspended: mic_test.is_some() || memo,
                echo_floor,
            };

            let taken = std::mem::take(&mut taken_over).then_some(VadEvent::SpeechStarted { barge_in: false, ptt: false });
            for event in taken.into_iter().chain(here.machine.process(frame, prob, rms, ctx)) {
                match event {
                    VadEvent::Calibrated { noise_floor } => {
                        info!("[VAD] Noise floor calibrated: rms {noise_floor:.4} ({:.1} dBFS)", dsp::to_dbfs(noise_floor));
                        let _ = events.send(AudioEvent::Calibrated { noise_floor });
                    }
                    VadEvent::SpeechStarted { barge_in, ptt } => {
                        started_in_window = controls.window_remaining_ms() > 0
                            || controls.turn_active.load(Ordering::Acquire);
                        info!(
                            "[VAD] Speech started (p={prob:.2}, rms={rms:.4}, floor={:.4}, {:.0} dB over the room{}{})",
                            here.machine.noise_floor(),
                            dsp::to_dbfs(rms) - dsp::to_dbfs(here.machine.noise_floor()),
                            if barge_in { ", BARGE-IN" } else { "" },
                            if ptt { ", PTT" } else { "" }
                        );
                        let _ = events.send(AudioEvent::SpeechStarted { barge_in, ptt });
                    }
                    VadEvent::SpeechEnded { pcm, speech_ms, silence_ms, reason, barge_in, ptt } => {
                        info!(
                            "[VAD] Speech ended ({}; {} ms voiced, {} ms audio)",
                            match reason {
                                EndReason::Silence => format!("{silence_ms}ms silence"),
                                EndReason::MaxLength => "max length".to_string(),
                                EndReason::PttReleased => "push-to-talk released".to_string(),
                            },
                            speech_ms,
                            pcm.len() / 16
                        );
                        let _ = events.send(AudioEvent::Utterance(Utterance {
                            pcm,
                            speech_ms,
                            silence_ms,
                            reason,
                            barge_in,
                            ptt,
                            in_window: started_in_window,
                            ended_at: Instant::now(),
                        }));
                        // (No other microphone hands the same sentence on as well.)
                        feeds.iter_mut().filter_map(|f| f.aside.as_mut()).for_each(Aside::rests);
                    }
                    VadEvent::SpeechPaused { pcm, speech_ms } => {
                        debug!("[VAD] A pause after {speech_ms} ms of voice: the words so far go ahead to Whisper");
                        let _ = events.send(AudioEvent::Paused { pcm, speech_ms });
                    }
                    VadEvent::SpeechResumed => {
                        debug!("[VAD] Sir carried on");
                        let _ = events.send(AudioEvent::Resumed);
                    }
                    VadEvent::Discarded { speech_ms } => {
                        debug!("[VAD] Discarded {speech_ms} ms blip");
                        let _ = events.send(AudioEvent::Discarded { speech_ms });
                    }
                }
            }
            here.stands.hears(here.machine.in_utterance() && !assistant_speaking && !ptt, prob >= start, rms, here.machine.noise_floor());
            controls.noise_floor.store(here.machine.noise_floor().to_bits(), Ordering::Relaxed);
            controls.in_speech.store(here.machine.in_utterance(), Ordering::Release);
            if here.machine.in_utterance() {
                crate::conditions::speaking();
            }
            // While he speaks, the speech so far goes out now and then.
            let (at, times) = *live_at.get_or_insert_with(|| (Instant::now(), 1));
            if !here.machine.in_utterance() {
                live_at = None;
            } else if at.elapsed() >= crate::mid_talk::EVERY {
                live_at = Some((Instant::now(), times + 1));
                if let Some((pcm, speech_ms)) = here.machine.so_far() {
                    let _ = events.send(AudioEvent::SoFar { pcm, speech_ms, words: times % crate::hud_lines::LIVE_EVERY == 0 });
                }
            }

            if last_level.elapsed() >= Duration::from_millis(50) {
                last_level = Instant::now();
                let _ = events.send(AudioEvent::Level(AudioLevel {
                    rms,
                    rms_db: dsp::to_dbfs(rms),
                    probability: prob,
                    noise_floor: here.machine.noise_floor(),
                    start_gate: here.machine.start_gate(),
                    start_threshold: here.machine.params.start_threshold,
                    release_threshold: here.machine.params.release_threshold,
                    phase: if here.machine.phase() == VadPhase::Idle && mic_test.is_some() {
                        "mic_test"
                    } else {
                        here.machine.phase().as_str()
                    },
                    speaking: assistant_speaking,
                }));
            }
        }
        here.pcm.drain(..offset);

        if !got_audio {
            // The timeout is only for a stalled stream. Each incoming block wakes us directly.
            std::thread::park_timeout(Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
mod stream_tests {
    use super::*;

    #[test]
    fn a_streams_fault_is_said_once() {
        let failed = Arc::new(AtomicBool::new(false));
        let first = stream_fault(failed.clone());
        let second = stream_fault(failed.clone());
        assert!(first());
        assert!((0..1000).all(|_| !second()) && failed.load(Ordering::Acquire));
        let reopened = Arc::new(AtomicBool::new(false));
        assert!(!first() && !reopened.load(Ordering::Acquire));
        assert!(stream_fault(reopened)());
    }
}
