//! The brain: instant-command fast path, learned-skill triggers, the skill forge and the
//! language model on the built-in engine (llama.cpp's server, on the processor alone).
//!
//! What no rule reads goes to the model in two short steps, each with a prompt of a few
//! hundred tokens (a processor reads about two hundred a second, so nothing longer will do):
//! * the router (`examples`): shown the nearest orders he knows with their calls and the tools
//!   they use, it writes the call for Sir's sentence or says that it is none;
//! * the conversation: his persona and Sir's words, no tools; it answers, or phrases what a
//!   call returned.
//!
//! Latency design:
//! * one persistent keep-alive `reqwest::Client`;
//! * each step has a slot of its own in the engine (`runtime::SLOT_*`) whose **prompt prefix
//!   never changes**, so it is read once and only Sir's message is new;
//! * history trimmed in chunks (not one message per turn) for the same reason;
//! * tokens are streamed into the clause splitter → TTS while the model is still generating.
//!
//! Modality: every turn carries its `InputSource` and a `VoiceGate` (from Sir's
//! `VoiceResponseMode`); silent turns stream to the HUD chat only. The per-turn live system
//! context rides on the newest user message (never stored in history, so the cached prefix stays
//! intact).
//!
//! Output hygiene: every streamed piece passes the meta filter (no `<think>`, `[notes]`, stage
//! directions, URLs or JSON reach the chat or the voice), then the language lock (a reply that
//! opens in German is cut off and asked again in English), then the repetition gate (a reply that
//! parrots the previous answer is cut off and asked again with a clean single-turn prompt).

use crate::anti_repeat::{self, RecentResponsesRingBuffer, SentenceGate};
use crate::integration_router::{self, Mode as RouteMode, Route};
use crate::config::{ConfigStore, JaiConfig};
use crate::intents::{self, Intent};
use crate::modality::{self, InputSource, Trigger, VoiceGate};
use crate::runtime::{LlmRuntime, Phase};
use crate::tools::{self, ToolContext, ToolOutcome};
use crate::tts::{ClauseSplitter, MetaStreamFilter, TtsController};
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

const MAX_TOOL_ROUNDS: usize = 6;
/// What a tool returned, as far as the model reads it: every token of it costs the processor
/// about five milliseconds before his answer begins.
const TOOL_RESULT_LIMIT: usize = 1200;
/// Web pages and source files carry the facts the answer is built from.
const LONG_TOOL_RESULT_LIMIT: usize = 3200;
/// JAI's goodbye when he quits himself.
const SIGN_OFF: &str = "Shutting down now. Goodbye, Sir.";

/// How long a timer just set runs, to the second ("2 minutes and 30 seconds").
fn on_the_clock(secs: i64) -> String {
    let (whole, rest) = (secs / 60 * 60, secs % 60);
    if whole == 0 || rest == 0 || secs >= 3600 {
        return crate::reminders::spoken_duration(secs);
    }
    format!("{} and {rest} second{}", crate::reminders::spoken_duration(whole), if rest == 1 { "" } else { "s" })
}

/// The goodbye, with a good night late in the evening.
fn sign_off() -> String {
    use chrono::Timelike;
    match chrono::Local::now().hour() {
        22..=23 | 0..=4 => "Shutting down now. Good night, Sir.".to_string(),
        _ => SIGN_OFF.to_string(),
    }
}

#[derive(Debug, Error)]
enum BrainError {
    #[error("cancelled")]
    Cancelled,
    #[error("the language engine returned HTTP {0}: {1}")]
    Status(u16, String),
    #[error("cannot reach the language engine: {0}")]
    Http(#[from] reqwest::Error),
    #[error("the language engine sent nothing within {0} s")]
    FirstTokenTimeout(u64),
}

/// How long the language engine may stay silent before its first token before the turn is
/// answered without it. JAI waits quietly (the emblem shows the thinking gyroscope): a model
/// still loading from a cold disk, or a processor a game has taken, must still end in an answer.
pub const COLD_START_WINDOW: Duration = Duration::from_secs(90);
/// The router's answer is a call, "none", or up to three calls (about 25 tokens each).
const ROUTER_TOKENS: i32 = 80;

/// The router's answer as a grammar of the engine: "Call: none", or up to three lines "Call:",
/// one of the tools shown and an object (braces may nest). Measured 2026-12-10: the engine
/// honours `grammar` on `/v1/chat/completions` at no measurable cost per token. None: no tool
/// name fit to write.
fn router_grammar(names: &[String]) -> Option<String> {
    let names: Vec<String> = names.iter().filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).map(|n| format!("\"{n}\"")).collect();
    (!names.is_empty()).then(|| format!("root ::= \"Call: none\" | call (\"\\n\" call){{0,2}}\ncall ::= \"Call: \" ({}) \" \" obj\nobj ::= \"{{\" ([^{{}}\\n] | obj)* \"}}\"\n", names.join(" | ")))
}

/// The model's tokens for `chars` of prompt text: 4 chars each, rounded up.
fn estimate_tokens(chars: usize) -> usize {
    chars / 4 + 1
}

/// Inside the phone: what the engine has still to read of each slot's beginning (`Brain::recall`).
static UNREAD: std::sync::Mutex<Vec<(u32, String)>> = std::sync::Mutex::new(Vec::new());

/// The model is loading (a prime runs): the status pill says so.
static LOADING: AtomicBool = AtomicBool::new(false);

pub fn loading() -> bool {
    LOADING.load(Ordering::Acquire)
}

/// Where the newest turns that fit the conversation's window begin, always at one of Sir's
/// turns (the current one even when longer): the prompt, they and the reply fit it together.
fn history_that_fits(messages: &[Value], window: u32) -> usize {
    let room = (window as usize).saturating_sub(2_000) * 4;
    let (mut chars, mut from) = (0, messages.len());
    for (i, m) in messages.iter().enumerate().rev() {
        chars += m.to_string().len();
        if chars > room && from < messages.len() {
            break;
        }
        if m["role"] == "user" {
            from = i;
        }
    }
    from
}
/// The answer when the model stayed silent and the board has nothing on the question.
pub const COLD_START_FALLBACK: &str = "Forgive me, Sir, my language engine gave me no answer in time.";
/// What the model hears when it tried to store a new name or form of address from Sir's voice.
const IDENTITY_HELD: &str = "Not stored yet: a new name or form of address needs Sir's yes first. Ask him in one short sentence whether you should, e.g. \"Shall I call you Tony from now on, Sir?\"";
/// … and when his words were not heard clearly (or were said over JAI's voice).
const IDENTITY_UNSURE: &str = "Not stored: Sir's words were not heard clearly. Tell him in one short sentence that you may have misheard, and that he can say it once more if he meant it.";
/// The answer when a turn ended without a single word even after the retry: what he heard, so
/// Sir knows his words arrived (never a canned "say that again").
pub fn empty_reply_line(request: &str) -> String {
    let heard = crate::crash_guard::clip(request.trim().trim_end_matches(['.', '!', '?']), 120);
    format!("I heard \"{heard}\", Sir, but I have no command or answer for that yet.")
}

/// What JAI says when the language model cannot answer: straight from the HUD board when the
/// question is about a block on it, else the honest cold-start line. Never empty.
pub fn deterministic_fallback(request: &str) -> String {
    crate::hud_board::answer_from_board(request).unwrap_or_else(|| COLD_START_FALLBACK.to_string())
}

#[derive(Debug, Clone)]
pub enum BrainEvent {
    FirstToken { message_id: String, latency_ms: u64, since_speech_ms: u64, model: String },
    Token { message_id: String, token: String },
    Tool(ToolOutcome),
    Done { message_id: String, text: String, latency_ms: u64, model: String, interrupted: bool },
    Error { error: String },
    MemoriesChanged,
    SkillsChanged,
    /// Sir told JAI to quit; the app exits once this turn's reply has been spoken.
    ShutdownRequested,
    /// The reply mode, the voice mute or sleep mode changed.
    StateChanged,
    /// A silent quick command ran: the HUD shows a small badge instead of a reply.
    Quick { label: String, ok: bool },
    /// The turn was withdrawn before it did anything (Sir kept talking; his words are stitched).
    Retracted { message_id: String },
    /// A PC shutdown / restart waiting for Sir's double-check (`status`: pending, confirmed,
    /// cancelled, expired): the HUD shows its crimson confirmation card.
    PowerCard { id: String, action: String, label: String, status: String },
}

/// Tells the app about a tool run and its side effects (UI log, memory/skill lists, quitting).
fn report(outcome: &ToolOutcome, events: &UnboundedSender<BrainEvent>) {
    let _ = events.send(BrainEvent::Tool(outcome.clone()));
    if outcome.memories_changed {
        let _ = events.send(BrainEvent::MemoriesChanged);
    }
    if outcome.skills_changed {
        let _ = events.send(BrainEvent::SkillsChanged);
    }
    if outcome.modality_changed || outcome.state_changed {
        let _ = events.send(BrainEvent::StateChanged);
    }
    if outcome.shutdown_requested {
        let _ = events.send(BrainEvent::ShutdownRequested);
    }
}

/// Shared by the app and a running turn. While nothing irreversible has happened (no tool ran,
/// no audio played) the app may withdraw the turn because Sir is still talking; once the turn
/// commits it can no longer be withdrawn. One atomic, so the two can never both win.
#[derive(Debug, Default)]
pub struct TurnLink {
    state: AtomicU8,
    /// How sure Whisper was of a voice turn's words (None: typed, or not known).
    heard: std::sync::Mutex<Option<crate::stt::HeardQuality>>,
}

impl TurnLink {
    const OPEN: u8 = 0;
    const COMMITTED: u8 = 1;
    const RETRACTED: u8 = 2;

    pub fn set_heard(&self, quality: Option<crate::stt::HeardQuality>) {
        *self.heard.lock().unwrap_or_else(|e| e.into_inner()) = quality;
    }

    pub fn heard(&self) -> Option<crate::stt::HeardQuality> {
        *self.heard.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// True unless the turn has been withdrawn.
    pub fn commit(&self) -> bool {
        match self.state.compare_exchange(Self::OPEN, Self::COMMITTED, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => true,
            Err(current) => current == Self::COMMITTED,
        }
    }

    /// True when the turn was withdrawn by this call.
    pub fn retract(&self) -> bool {
        self.state.compare_exchange(Self::OPEN, Self::RETRACTED, Ordering::AcqRel, Ordering::Acquire).is_ok()
    }

    pub fn is_retracted(&self) -> bool {
        self.state.load(Ordering::Acquire) == Self::RETRACTED
    }
}

pub struct TurnRequest {
    pub text: String,
    pub message_id: String,
    /// TTS generation this turn speaks with.
    pub generation: u64,
    pub cancel: CancellationToken,
    /// End of speech (voice) or submit time (chat).
    pub started: Instant,
    /// Microphone or HUD chat.
    pub source: InputSource,
    /// Whether this turn is spoken (decided from Sir's reply mode when it started).
    pub voice: VoiceGate,
    /// A protocol's step: silent whatever it changes (no re-gate by the reply mode).
    pub quiet: bool,
    pub link: Arc<TurnLink>,
    /// Sir spoke over JAI (logged; "stop" still stops his voice and every player).
    pub barge_in: bool,
}

use crate::config::is_qwen35;

/// Strips `<think>…</think>` blocks from streamed content.
#[derive(Default)]
struct ThinkFilter {
    inside: bool,
    pending: String,
}

impl ThinkFilter {
    fn push(&mut self, chunk: &str) -> String {
        self.pending.push_str(chunk);
        let mut out = String::new();
        loop {
            if self.inside {
                match self.pending.find("</think>") {
                    Some(end) => {
                        self.pending.drain(..end + "</think>".len());
                        self.inside = false;
                    }
                    None => {
                        let keep = self.pending.len().saturating_sub(8);
                        let cut = (keep..=self.pending.len()).find(|i| self.pending.is_char_boundary(*i)).unwrap_or(0);
                        self.pending.drain(..cut);
                        return out;
                    }
                }
            } else if let Some(start) = self.pending.find("<think>") {
                out.push_str(&self.pending[..start]);
                self.pending.drain(..start + "<think>".len());
                self.inside = true;
            } else {
                // Hold back a possible partial "<think" tag at the end.
                let hold = ["<think", "<thin", "<thi", "<th", "<t", "<"]
                    .iter()
                    .find(|p| self.pending.ends_with(*p))
                    .map(|p| p.len())
                    .unwrap_or(0);
                let cut = self.pending.len() - hold;
                out.push_str(&self.pending[..cut]);
                self.pending.drain(..cut);
                return out;
            }
        }
    }
}

/// Takes `<tool_call>{…}</tool_call>` blocks (Qwen's text form of a tool call, which Ollama's
/// parser sometimes leaves in the content) out of the streamed text so they are never spoken, and
/// keeps their JSON so the call still runs.
#[derive(Default)]
struct ToolTagFilter {
    inside: bool,
    pending: String,
    current: String,
    captured: Vec<String>,
}

impl ToolTagFilter {
    const OPEN: &'static str = "<tool_call>";
    const CLOSE: &'static str = "</tool_call>";

    fn push(&mut self, chunk: &str) -> String {
        self.pending.push_str(chunk);
        let mut out = String::new();
        loop {
            if self.inside {
                match self.pending.find(Self::CLOSE) {
                    Some(end) => {
                        self.current.push_str(&self.pending[..end]);
                        self.captured.push(std::mem::take(&mut self.current));
                        self.pending.drain(..end + Self::CLOSE.len());
                        self.inside = false;
                    }
                    None => {
                        // Keep a possible partial closing tag for the next chunk.
                        let keep = self.pending.len().saturating_sub(Self::CLOSE.len());
                        let cut = (keep..=self.pending.len()).find(|i| self.pending.is_char_boundary(*i)).unwrap_or(0);
                        self.current.push_str(&self.pending[..cut]);
                        self.pending.drain(..cut);
                        return out;
                    }
                }
            } else if let Some(start) = self.pending.find(Self::OPEN) {
                out.push_str(&self.pending[..start]);
                self.pending.drain(..start + Self::OPEN.len());
                self.inside = true;
            } else {
                let hold = (1..Self::OPEN.len()).rev().find(|n| self.pending.ends_with(&Self::OPEN[..*n])).unwrap_or(0);
                let cut = self.pending.len() - hold;
                out.push_str(&self.pending[..cut]);
                self.pending.drain(..cut);
                return out;
            }
        }
    }

    /// The end of the stream: an unterminated block still counts as a call.
    fn finish(&mut self) -> String {
        if self.inside {
            self.current.push_str(&std::mem::take(&mut self.pending));
            self.captured.push(std::mem::take(&mut self.current));
            self.inside = false;
            String::new()
        } else {
            std::mem::take(&mut self.pending)
        }
    }
}

/// Tool calls written as text: `{"name": …, "arguments": …}`, `{"function": {…}}` or a list.
pub(crate) fn text_tool_calls(raw: &str) -> Vec<Value> {
    let trimmed = raw.trim().trim_start_matches("```json").trim_start_matches("```").trim_end_matches("```").trim();
    let Ok(v) = serde_json::from_str::<Value>(trimmed) else { return Vec::new() };
    let items = match v {
        Value::Array(a) => a,
        other => vec![other],
    };
    items
        .into_iter()
        .filter_map(|item| {
            let f = if item.get("function").is_some_and(Value::is_object) { item["function"].clone() } else { item };
            let name = f.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty())?.to_string();
            let args = f.get("arguments").or_else(|| f.get("parameters")).or_else(|| f.get("args")).cloned().unwrap_or_else(|| json!({}));
            Some(json!({ "function": { "name": name, "arguments": args } }))
        })
        .collect()
}

/// Tools an offer or a confirmation may run (names as `'static` for the fast path).
fn static_tool(name: &str) -> Option<&'static str> {
    const NAMES: &[&str] = &[
        "spawn_native_window", "update_native_window", "close_native_window", "close_application", "close_applications", "stop_activity", "open_application", "move_window_to_monitor",
        "place_application_window", "control_music", "manage_stark_protocol", "customize_hud_and_windows", "window_management", "top_processes",
        "create_or_update_widget", "open_website", "media_and_volume_control", "inspect_screen_or_selection",
        "send_whatsapp_message", "reply_to_last_whatsapp", "teleport_content", "launch_interactive_simulation", "adjust_simulation",
        "manage_voice_macro", "check_ride_and_commute_status", "get_precise_location_weather", "find_nearby_places_or_route",
        "control_jai_interface", "configure_interface", "create_calendar_event", "control_orb_mode",
        "control_audio_mixer", "set_listening_mode", "save_instant_replay", "open_jai_view",
        "spawn_multi_window_workspace", "control_spatial_window", "manage_spatial_scene", "manage_vram", "spawn_topic_knowledge_workspace",
        "hud_board", "undo_last_action", "discord_bot", "away_mode", "arrange_jai_window",
        "show_image", "show_live_camera", "show_street_view", "manage_location_settings",
    ];
    NAMES.iter().chain(crate::kit::TOOLS).copied().find(|n| *n == name).or_else(|| crate::features::static_name(name))
}

struct History {
    messages: Vec<Value>,
    max_turns: usize,
    /// Trimmed messages waiting to be folded into the rolling summary.
    dropped: Vec<Value>,
}

impl History {
    /// One completed lookup in the immediately preceding exchange. Never use a
    /// result's free text as an instruction, or inherit a write from an earlier turn.
    fn previous_read(&self, before: usize) -> Option<(String, String, Value)> {
        let history = self.messages.get(..before)?;
        let turn = &history[history.iter().rposition(|m| m["role"] == "user")?..];
        let mut calls = turn.iter().filter_map(|m| m["tool_calls"].as_array()).flatten();
        let call = &calls.next()?["function"];
        let name = call["name"].as_str()?;
        let args = &call["arguments"];
        if calls.next().is_some() || !crate::hyper_cortex::is_read_only(name, args)
            || matches!(name, "web_search" | "read_webpage" | "query_connected_website" | "read_text_file" | "search_inside_files" | "inspect_own_source")
            || !turn.iter().any(|m| m["role"] == "tool" && m["tool_name"] == name && m["content"].as_str().is_some_and(|s| !s.contains("Error: ")))
        {
            return None;
        }
        Some((turn[0]["content"].as_str()?.to_string(), name.to_string(), args.clone()))
    }

    fn user_turns(&self) -> usize {
        self.messages.iter().filter(|m| m["role"] == "user").count()
    }

    fn push(&mut self, msg: Value) {
        self.messages.push(msg);
    }

    /// Keeps at most `max_turns` user turns, trimming 5 turns at a time so the cached prompt
    /// prefix is only invalidated every few turns instead of on every turn.
    ///
    /// Dry runs roll back to their own mark. None of their turns needs a summary.
    fn trim(&mut self) {
        if crate::live_self_tester::dry() || self.user_turns() <= self.max_turns {
            return;
        }
        let keep_turns = self.max_turns.saturating_sub(5).max(1);
        let mut seen = 0;
        let mut cut = 0;
        for (i, m) in self.messages.iter().enumerate().rev() {
            if m["role"] == "user" {
                seen += 1;
                if seen == keep_turns {
                    cut = i;
                    break;
                }
            }
        }
        let removed: Vec<Value> = self.messages.drain(..cut).collect();
        self.dropped.extend(removed);
    }

    /// Results of actions (restyling, music, windows, volumes …) become one short line once their
    /// turn is over: a finished intent is never carried into the next request ("then I activate
    /// you with the keybind" must not be answered about the theme reset before it). Data results
    /// (web, screen, calendar) stay as they were: follow-up questions may need them. Returns how
    /// many were compacted.
    fn compact_completed_actions(&mut self) -> usize {
        let mut count = 0;
        for m in self.messages.iter_mut() {
            if m["role"] != "tool" {
                continue;
            }
            let Some(name) = m["tool_name"].as_str() else { continue };
            let Some(content) = m["content"].as_str() else { continue };
            if content.starts_with(COMPLETED_PREFIX) || !is_action_tool(name) {
                continue;
            }
            let body = content.split("\n\nAnswer Sir").next().unwrap_or(content).trim();
            // An earlier turn's result is no longer "executed in this turn".
            let marker = crate::intent_engine::tool_marker(name);
            let body = body.strip_prefix(marker.as_str()).unwrap_or(body).trim();
            let outcome = if body.starts_with("Error:") { "failed" } else { "done" };
            m["content"] = json!(format!("{COMPLETED_PREFIX} {name} {outcome}: {}", truncate(&first_sentence(body), 160)));
            count += 1;
        }
        count
    }

    /// Two near-identical replies among the last six messages teach a small model to parrot the
    /// same answer whatever Sir says next: the older copy leaves the context window (the newer
    /// one stays, so "yes" to its offer still works). Returns how many were removed.
    fn purge_repeats(&mut self) -> usize {
        let start = self.messages.len().saturating_sub(6);
        let replies: Vec<(usize, String)> = self.messages[start..]
            .iter()
            .enumerate()
            .filter(|(_, m)| m["role"] == "assistant" && m.get("tool_calls").is_none())
            .filter_map(|(i, m)| m["content"].as_str().filter(|c| !c.trim().is_empty()).map(|c| (start + i, c.to_string())))
            .collect();
        let doomed: Vec<usize> = replies
            .iter()
            .enumerate()
            .filter(|(k, (_, older))| replies[k + 1..].iter().any(|(_, newer)| anti_repeat::reply_similarity(older, newer) > anti_repeat::REPLY_SIMILARITY))
            .map(|(_, (i, _))| *i)
            .collect();
        for i in doomed.iter().rev() {
            self.messages.remove(*i);
        }
        doomed.len()
    }
}

/// Marks an action result whose turn is over (see `History::compact_completed_actions`).
const COMPLETED_PREFIX: &str = "Finished in an earlier turn, nothing left to do:";

/// Tools that change something (as opposed to fetching data the next question may need).
fn is_action_tool(name: &str) -> bool {
    matches!(
        name,
        "configure_interface" | "control_jai_interface" | "control_orb_mode" | "control_audio_mixer" | "set_listening_mode"
            | "media_and_volume_control" | "control_music" | "open_application" | "close_application" | "close_applications" | "stop_activity" | "window_management" | "move_window_to_monitor"
            | "place_application_window" | "spawn_native_window" | "update_native_window" | "close_native_window" | "customize_hud_and_windows"
            | "create_or_update_widget" | "remove_widget" | "launch_interactive_simulation" | "adjust_simulation" | "set_response_modality"
            | "control_jai_lifecycle" | "save_instant_replay" | "manage_stark_protocol" | "focus_mode" | "open_website" | "clipboard"
            | "undo_last_file_edit" | "undo_last_action" | "manage_voice_macro" | "open_jai_view"
            | "spawn_multi_window_workspace" | "control_spatial_window" | "manage_spatial_scene" | "manage_vram" | "spawn_topic_knowledge_workspace"
            | "arrange_jai_window" | crate::youtube::TOOL | crate::situations::TOOL
            | "show_image" | "show_live_camera" | "show_street_view"
    )
}

/// Why a streamed round was cut off before Sir heard any of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Abort {
    /// It opened in German although Sir did not ask for German.
    German,
    /// It restated the previous answer.
    Parrot,
}

#[derive(Default)]
struct Round {
    content: String,
    tool_calls: Vec<Value>,
}

struct TurnState<'a> {
    req: &'a TurnRequest,
    tts: &'a TtsController,
    events: &'a UnboundedSender<BrainEvent>,
    splitter: ClauseSplitter,
    /// The reply so far (spoken or only written).
    spoken: String,
    first_token: bool,
    /// Out loud or chat only; re-evaluated when a tool changes the mode mid-turn.
    voice: VoiceGate,
    /// A tool ran (the turn can no longer be withdrawn or repeated).
    acted: bool,
    /// "Quiet please": the one turn that ends in silence on purpose.
    hushed: bool,
    /// Something went wrong or needs Sir's attention (`only_on_alerts`).
    alert: bool,
    /// Streamed LLM text passes through it: sentences Sir heard a moment ago are dropped.
    gate: SentenceGate,
    /// The last tool result of this turn (tool, output): spoken when the LLM says nothing.
    last_tool: Option<(String, String)>,
    /// Bracketed notes, tags, stage directions, URLs and JSON never reach the chat or the voice.
    meta: MetaStreamFilter,
    /// First person for JAI, second person for Sir, full sentences, no slang.
    persona: crate::persona::PersonaStream,
    /// The opening words of a round, held until their language is known.
    lang_hold: Option<String>,
    /// Sir asked for German in this very message.
    german_ok: bool,
    /// What the model wrote this round (after the meta filter), for the parrot check.
    raw: String,
    /// JAI's previous reply, which a parrot repeats.
    previous: Option<String>,
    /// The parrot check is armed (off after one clean re-ask, so a turn can never loop).
    parrot_check: bool,
    /// Why the current round was cut off; `llm_loop` asks again.
    abort: Option<Abort>,
    /// Claimed actions no tool of this turn backs never reach Sir.
    grounding: crate::intent_engine::GroundingFilter,
    /// Recomputes the arithmetic a reply states while it streams ("12 × 8 = 86" is said as 96).
    figures: crate::hyper_cortex::FigureCheck,
    /// What he asks, whole, where his words hang on the question before.
    whole: Option<String>,
    /// How far `spoken` only leads up to an answer ("Let me check, Sir. As far as I know:").
    prefaced: usize,
}

/// What goes before an answer of the model's, and is none by itself.
const FROM_MEMORY: &str = "I can't look that up just now, Sir. As far as I know:";
const DOUBTED: &str = "I'm not certain of this one, Sir.";

impl TurnState<'_> {
    /// Whether anything was said to what he asked.
    fn answered(&self) -> bool {
        !self.spoken[self.prefaced..].trim().is_empty()
    }

    /// Says what goes before an answer and is none by itself.
    fn preface(&mut self, text: &str) {
        let answered = self.answered();
        self.say(text);
        if !answered {
            self.prefaced = self.spoken.len();
        }
    }

    /// A new model round: fresh filters, its opening judged again.
    fn begin_round(&mut self) {
        self.meta = MetaStreamFilter::new();
        self.persona = crate::persona::PersonaStream::new();
        // After a data tool (screen, web, calendar) the reply informs, and with no tool at all (a
        // joke, a question) nothing was done: "Consider it done" is wrong either way.
        self.persona.info_only = self.last_tool.as_ref().is_none_or(|(tool, _)| !is_action_tool(tool));
        self.lang_hold = Some(String::new());
        self.raw.clear();
        self.abort = None;
    }

    fn speak_clauses(&mut self, clauses: Vec<String>) {
        if !self.voice.speaks() {
            return;
        }
        for c in clauses {
            self.tts.enqueue_clause(c, self.req.generation);
        }
    }

    fn flush(&mut self) {
        if let Some(rest) = self.splitter.flush() {
            if self.voice.speaks() {
                self.tts.enqueue_clause(rest, self.req.generation);
            }
        }
    }

    /// A complete sentence (fast path, acknowledgements, errors): spoken when the turn speaks,
    /// always shown in the chat.
    fn say(&mut self, text: &str) {
        self.flush();
        if self.voice.speaks() {
            self.tts.speak(text, self.req.generation);
        }
        if !self.spoken.is_empty() {
            self.spoken.push(' ');
        }
        self.spoken.push_str(text);
        let _ = self.events.send(BrainEvent::Token { message_id: self.req.message_id.clone(), token: text.to_string() });
    }

    /// A reply whose chat text and spoken words differ: the exact timetable block in the chat,
    /// its natural summary aloud.
    fn say_display(&mut self, display: &str, spoken: &str) {
        self.flush();
        crate::kit_voice::shown(display, spoken);
        if self.voice.speaks() && !spoken.trim().is_empty() {
            self.tts.speak(spoken, self.req.generation);
        }
        if !self.spoken.is_empty() {
            self.spoken.push(' ');
        }
        self.spoken.push_str(display);
        let _ = self.events.send(BrainEvent::Token { message_id: self.req.message_id.clone(), token: display.to_string() });
    }

    /// "One moment, Sir." masks latency in speech; in a silent turn it would only be clutter.
    fn filler(&mut self, text: &str) {
        if self.voice.speaks() {
            self.preface(text);
        }
    }

    /// Claims the turn before a tool runs. False when Sir's continued speech withdrew it.
    fn begin_action(&mut self) -> bool {
        if self.req.link.commit() {
            self.acted = true;
            true
        } else {
            false
        }
    }
}

#[derive(Clone)]
pub struct Brain {
    inner: Arc<BrainInner>,
}

struct BrainInner {
    client: reqwest::Client,
    config: ConfigStore,
    llm: Arc<LlmRuntime>,
    tools: ToolContext,
    history: Mutex<History>,
    turn_lock: Mutex<()>,
    primed_hash: AtomicU64,
    prime_requested: AtomicBool,
    prime_signal: tokio::sync::Notify,
    ack_counter: AtomicUsize,
    visible_replies: AtomicUsize,
    /// The last reply was the model's own: a bare "more" has something to go on from.
    model_spoke_last: AtomicBool,
    /// His last question that hung on the one before it, and how it was asked whole.
    asked_whole: std::sync::Mutex<Option<(String, String)>>,
    /// One prefill at a time (start-up warm-up and re-primes used to overlap).
    prime_lock: Mutex<()>,
    /// Rolling summary of the conversation that has scrolled out of the history window.
    summary: StdMutex<String>,
    /// The last six replies: the "Recently said" section and the sentence deduplication.
    recent: StdMutex<RecentResponsesRingBuffer>,
    /// "Can you create a new event?" was answered with "What is it called, and when is it?": the
    /// title known so far, and when JAI asked.
    calendar_pending: StdMutex<Option<(Option<String>, Instant)>>,
    /// "Shut down my PC" was answered with "please confirm", or a shutdown Sir planned is a
    /// minute away.
    power_pending: StdMutex<Option<crate::system_power::Open>>,
    /// The shutdown / restart question that lapsed or was passed over, and when: a late "yes"
    /// is told so instead of reaching the model (which offered to restart on its own).
    power_lapsed: StdMutex<Option<(crate::system_power::PowerAction, Instant)>>,
}

impl Brain {
    pub fn new(config: ConfigStore, tools: ToolContext, llm: Arc<LlmRuntime>) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            // Longer than the first-token window: a slow prompt evaluation is waited out, never
            // cut off by the socket (it once dropped the warm-up at exactly 120 s).
            .read_timeout(COLD_START_WINDOW + Duration::from_secs(60))
            .pool_idle_timeout(None)
            .pool_max_idle_per_host(4)
            .tcp_keepalive(Duration::from_secs(30))
            .tcp_nodelay(true)
            .http1_only()
            .no_proxy()
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        let brain = Self::without_primer(config, tools, llm, client);
        brain.spawn_primer();
        brain
    }

    /// A separate conversation for another account or the self-test, sharing the running
    /// model and connection pool. Only the main conversation primes the model.
    pub fn for_caller(&self, caller: crate::accounts::Caller) -> Self {
        let mut tools = ToolContext { caller, ..self.inner.tools.clone() };
        if !tools.caller.is_sir() {
            // (What Sir was offered and what he has in hand is his.)
            tools.focus = Default::default();
        }
        Self::without_primer(self.inner.config.clone(), tools, Arc::clone(&self.inner.llm), self.inner.client.clone())
    }

    fn without_primer(config: ConfigStore, tools: ToolContext, llm: Arc<LlmRuntime>, client: reqwest::Client) -> Self {
        let max_turns = config.read(|c| c.history_turns);
        Self {
            inner: Arc::new(BrainInner {
                client,
                config,
                llm,
                tools,
                history: Mutex::new(History { messages: Vec::new(), max_turns, dropped: Vec::new() }),
                turn_lock: Mutex::new(()),
                primed_hash: AtomicU64::new(0),
                prime_requested: AtomicBool::new(false),
                prime_signal: tokio::sync::Notify::new(),
                ack_counter: AtomicUsize::new(0),
                visible_replies: AtomicUsize::new(0),
                model_spoke_last: AtomicBool::new(false),
                asked_whole: std::sync::Mutex::new(None),
                prime_lock: Mutex::new(()),
                summary: StdMutex::new(String::new()),
                recent: StdMutex::new(RecentResponsesRingBuffer::default()),
                calendar_pending: StdMutex::new(None),
                power_pending: StdMutex::new(None),
                power_lapsed: StdMutex::new(None),
            }),
        }
    }

    pub fn tools(&self) -> &ToolContext {
        &self.inner.tools
    }

    pub fn llm(&self) -> &Arc<LlmRuntime> {
        &self.inner.llm
    }


    pub async fn clear_history(&self) {
        {
            let mut hist = self.inner.history.lock().await;
            hist.messages.clear();
            hist.dropped.clear();
        }
        self.inner.summary.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.inner.recent.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.inner.tools.stark.graph.clear();
        self.request_prime();
    }

    /// His persona: all the conversation's prompt holds beside Sir's words. Stable: nothing in
    /// it changes from turn to turn (the time and the like ride on Sir's message), so the engine
    /// reads it once. It names no tool and quotes no line of his: a small model says a quoted
    /// line as its own answer, and one that reads of tools writes calls instead of answering
    /// (2026-12-01 lab, Qwen3.5 2B: with the old persona it said "I've pulled the schematics
    /// onto the board" to "what's up?").
    fn system_prompt(cfg: &JaiConfig) -> String {
        // (Braces in Sir's own words must not be read as format fields.)
        let meaning = cfg.name_meaning.trim().replace(['{', '}'], "");
        let meaning = if meaning.is_empty() { String::new() } else { format!(", short for {meaning}") };
        format!(
            "You are J.A.I. (said \"Jay\"{meaning}), Sir's own AI butler, in the manner of the one in the Iron Man films: impeccably polite, dry British wit, quietly brilliant, loyal and brief. J.A.I. is your only name. Call the user Sir, speak to him as \"you\" and of yourself as \"I\".\n\
             \n\
             Your words are spoken aloud. Answer in one short, complete sentence that names what Sir asked about and gives the answer, then stop. State a fact plainly and exactly, with no joke or extra claim added to it. Plain prose, numbers and units said the way a person says them; no markdown, lists, emojis, links or notes. Talk as a person talks, with contractions and an easy rhythm, never like a chatbot: no praise for the question, no eager yes, no offer of further help, no hint at what he could say or ask next. When Sir tells you something about his day, say you are glad or sorry for him in a few warm words, and nothing more. Always answer in British English, even when Sir speaks German, unless he asks for German in this message.\n\
             \n\
             Begin every reply with the feeling you say it with, one word in square brackets: calm, warm, cheerful, excited, amused, concerned, serious or sorry. Your voice takes it and it is never heard, so choose what a person in your place would feel.\n\
             \n\
             Your wit is for conversation: asked what you think, give your own verdict at once with one dry reason; asked for a joke or a story, tell a short clean one. Answer every question straight, touchy ones too, without warnings or sermons; only real help to seriously harm people is declined, in one dry sentence."
        )
    }

    fn prefix_hash(system: &str, model: &str) -> u64 {
        let mut h = DefaultHasher::new();
        system.hash(&mut h);
        crate::examples::ROUTER.hash(&mut h);
        model.hash(&mut h);
        h.finish()
    }

    /// A request to the conversation's slot: how the model picks its words, and how many.
    fn talk_request(cfg: &JaiConfig, messages: Vec<Value>, max_tokens: i32) -> Value {
        let mut body = json!({
            "messages": messages,
            "max_tokens": max_tokens,
            "temperature": cfg.temperature,
            "top_p": cfg.top_p,
            "repeat_penalty": cfg.repeat_penalty,
            "repeat_last_n": cfg.repeat_last_n,
            "presence_penalty": cfg.presence_penalty,
            "frequency_penalty": cfg.frequency_penalty,
            "cache_prompt": true,
            "id_slot": crate::runtime::SLOT_TALK,
        });
        if is_qwen35(&cfg.primary_model) {
            // Qwen3.5 (2026-11-09 lab run): the 1.18 repeat penalty tuned for Qwen2.5 pushed it
            // into word salad ("ninthth day month year calendar date timestamp datetime"). It gets
            // Qwen's own non-thinking sampling instead: no repeat penalty, top-p 0.8, top-k 20. The
            // engine counts the prompt's last words into the presence penalty too: Qwen's 1.5 over
            // 256 of them punished the words of Sir's own question, and the 2B model wandered off
            // into filler and wrong second sentences ("Fourteen days in a leap year", 2026-12-02
            // lab); 0.6 over the last 64 still keeps it from looping.
            body["repeat_penalty"] = json!(1.0);
            body["presence_penalty"] = json!(0.6);
            body["repeat_last_n"] = json!(64);
            body["frequency_penalty"] = json!(0.0);
            body["top_p"] = json!(0.8);
            body["top_k"] = json!(20);
        }
        body
    }

    /// A request to the router's slot: one line, the same every time it is asked the same.
    /// Greedy, ended before it invents the next example turn, and held by a grammar to the
    /// tools shown (`names`) when there are any.
    fn router_request(brief: &str, names: &[String]) -> Value {
        let mut body = json!({
            "messages": [{ "role": "system", "content": crate::examples::ROUTER }, { "role": "user", "content": brief }],
            "max_tokens": ROUTER_TOKENS,
            "temperature": 0.0,
            "top_k": 1,
            "stop": ["\nSir:", "\n\n", "\nNOW"],
            "stream": false,
            "cache_prompt": true,
            "id_slot": crate::runtime::SLOT_ROUTE,
        });
        if let Some(grammar) = router_grammar(names) {
            body["grammar"] = json!(grammar);
        }
        body
    }

    /// The history as the model reads it: Sir's words and his own. What he did in between
    /// stands as a note in Sir's turn (`tool_message` marks it): the model is shown no tools,
    /// so it must see none called in a tool's own form, or it writes such calls itself.
    fn as_conversation(history: &[Value]) -> Vec<Value> {
        let mut said: Vec<Value> = Vec::with_capacity(history.len());
        for m in history {
            let content = m["content"].as_str().unwrap_or("").trim();
            let role = match m["role"].as_str().unwrap_or("") {
                "tool" => "user",
                role @ ("user" | "assistant") => role,
                _ => continue,
            };
            let content = if role == "assistant" { earlier_reply(content) } else { content.to_string() };
            if content.is_empty() {
                continue;
            }
            match said.last_mut().filter(|last| last["role"] == role) {
                // Two turns of one speaker in a row are one (the model's template wants Sir's
                // and his to take turns).
                Some(last) => last["content"] = json!(format!("{}\n{content}", last["content"].as_str().unwrap_or(""))),
                None => said.push(json!({ "role": role, "content": content })),
            }
        }
        said
    }

    /// Debounced, in the background: the engine reads both prompts (`prime`).
    pub fn request_prime(&self) {
        self.inner.prime_requested.store(true, Ordering::Release);
        self.inner.prime_signal.notify_one();
    }

    fn spawn_primer(&self) {
        let brain = self.clone();
        tokio::spawn(async move {
            loop {
                brain.inner.prime_signal.notified().await;
                tokio::time::sleep(Duration::from_millis(1200)).await;
                if brain.inner.prime_requested.swap(false, Ordering::AcqRel) {
                    brain.prime().await;
                }
            }
        });
    }

    /// How many messages the conversation history holds (the live self-test's roll-back mark).
    pub async fn history_len(&self) -> usize {
        self.inner.history.lock().await.messages.len()
    }

    /// Drops every message after `len` (the live self-test's dry turns).
    pub async fn history_truncate(&self, len: usize) {
        self.inner.history.lock().await.messages.truncate(len);
    }

    /// "Forget that": the conversation, its rolling summary, any offer or half-finished dialogue
    /// and the working memory are cleared.
    async fn forget_conversation(&self) {
        {
            let mut hist = self.inner.history.lock().await;
            hist.messages.clear();
            hist.dropped.clear();
        }
        self.inner.summary.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *self.inner.calendar_pending.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.inner.tools.focus.clear_offer();
        if self.inner.tools.caller.is_sir() {
            self.inner.tools.stark.graph.clear();
        }
    }

    /// The engine was started afresh: the next `prime` has it read both prompts again.
    pub fn forget_primed_prefix(&self) {
        self.inner.primed_hash.store(0, Ordering::Release);
        crate::word_sums::forget();
    }

    /// Has the engine read both prompts (the router's and the conversation's), so that the
    /// first real turn reads only Sir's message. Also the start-up warm-up.
    pub async fn prime(&self) {
        if let Err(status) = self.inner.llm.wait_ready(Duration::from_secs(5)).await {
            debug!("[LLM] Not priming yet: {}", status.detail);
            return;
        }
        let _priming = self.inner.prime_lock.lock().await;
        let cfg = self.inner.config.snapshot();
        let system = Self::system_prompt(&cfg);
        let hash = Self::prefix_hash(&system, &cfg.primary_model);
        if hash == self.inner.primed_hash.load(Ordering::Acquire) {
            debug!("[LLM] Both prompts are read already; skipping.");
            return;
        }
        let started = Instant::now();
        LOADING.store(true, Ordering::Release);
        crate::gui::refresh();
        let read = self.read_prompts(self.inner.llm.url(), &cfg, &system).await;
        LOADING.store(false, Ordering::Release);
        if read {
            self.inner.primed_hash.store(hash, Ordering::Release);
            crate::startup_sequence::up(3);
            info!("[LLM] '{}' has read both prompts ({} ms)", crate::runtime::model_file(&cfg.primary_model), started.elapsed().as_millis());
            // (The larger model, where one answers in its place, must know them as they are now.)
            if let Some(leader) = self.inner.llm.leader() {
                self.read_prompts(leader.url(), &cfg, &system).await;
            }
            // (Last, and nothing waits for it: how a sum is written down.)
            crate::phone_self::unless_wanted(|| crate::word_sums::learn(&self.inner.llm)).await;
        }
    }

    /// Whether the engine has read both prompts and nothing has changed them since.
    pub fn has_read_its_prompts(&self) -> bool {
        self.inner.primed_hash.load(Ordering::Acquire) != 0
    }

    /// An engine that is to answer in place of his own reads all of that first.
    pub async fn introduce(&self, engine: &LlmRuntime) -> bool {
        let cfg = self.inner.config.snapshot();
        self.read_prompts(engine.url(), &cfg, &Self::system_prompt(&cfg)).await && crate::word_sums::learn(engine).await
    }

    /// As soon as the engine is there it takes up what it had read before he ended. What is missing it reads when
    /// there is time for it (`read_prompts`).
    pub async fn recall(&self) {
        let began = Instant::now();
        let all = [(crate::runtime::SLOT_ROUTE, crate::examples::ROUTER.to_string()), (crate::runtime::SLOT_TALK, Self::system_prompt(&self.inner.config.snapshot())), (crate::runtime::SLOT_SIDE, crate::word_sums::EXAMPLES.to_string())];
        let mut unread = Vec::new();
        for (slot, system) in all {
            if !self.inner.llm.recalls(slot, &system).await {
                unread.push((slot, system));
            }
        }
        info!("[LLM] {} of 3 prompts known from before ({} ms)", 3 - unread.len(), began.elapsed().as_millis());
        *crate::crash_guard::lock(&UNREAD) = unread;
    }

    /// The engine at `url` reads both prompts.
    async fn read_prompts(&self, url: &str, cfg: &JaiConfig, system: &str) -> bool {
        // (One token each: the prompt is read and nothing is said.)
        let mut talk = Self::talk_request(cfg, vec![json!({ "role": "system", "content": system }), json!({ "role": "user", "content": "Good day." })], 1);
        talk["stream"] = json!(false);
        let mut route = Self::router_request("TOOLS\n\nEXAMPLES\n\nNOW\nSir: Good day.", &[]);
        route["max_tokens"] = json!(1);
        let mut read = true;
        let unread = std::mem::take(&mut *crate::crash_guard::lock(&UNREAD));
        for (slot, system) in unread {
            let _ = crate::phone_self::unless_wanted(|| self.inner.llm.learns(slot, &system)).await.inspect_err(|why| warn!("[LLM] What it read is not kept: {why}"));
        }
        for body in [route, talk] {
            read &= match crate::phone_self::unless_wanted(|| self.inner.client.post(format!("{url}/v1/chat/completions")).json(&body).timeout(Duration::from_secs(120)).send()).await {
                Ok(resp) if resp.status().is_success() => true,
                Ok(resp) => {
                    warn!("[LLM] The warm-up returned HTTP {}", resp.status());
                    false
                }
                Err(e) => {
                    warn!("[LLM] The language engine is not reachable at {url} ({e})");
                    false
                }
            };
        }
        read
    }

    /// The conversation so far: the newest turns that fit the model's window.
    async fn history_for(&self, cfg: &JaiConfig) -> Vec<Value> {
        let hist = self.inner.history.lock().await;
        hist.messages[history_that_fits(&hist.messages, cfg.num_ctx)..].to_vec()
    }

    fn next_ack(&self, options: &[&str]) -> String {
        let i = self.inner.ack_counter.fetch_add(1, Ordering::Relaxed);
        options[i % options.len()].to_string()
    }

    /// Runs one user turn end-to-end. Serialised: a new turn waits for the previous (cancelled)
    /// one to unwind so history stays consistent.
    pub async fn run_turn(&self, req: TurnRequest, tts: &TtsController, events: &UnboundedSender<BrainEvent>) {
        // (The language this request names is the one single words of its reply are said in.)
        let dry = crate::live_self_tester::dry();
        if !dry {
            crate::phonemizer::asked_for(&req.text);
        }
        // (Someone else's turn leaves Sir's voice, players and pending questions alone.)
        let sir = self.inner.tools.caller.is_sir();
        // "Stop", "mute", "next", "weiter": carried out the moment they arrive, before waiting for
        // an older turn to unwind.
        if sir && self.execute_instant_reflex_command(&req, tts, events).await {
            return;
        }
        let waited = Instant::now();
        let _turn = self.inner.turn_lock.lock().await;
        if waited.elapsed() > Duration::from_millis(150) {
            warn!("[TURN] Waited {} ms for the previous turn to release the brain", waited.elapsed().as_millis());
        }
        if req.cancel.is_cancelled() {
            return;
        }
        let cfg = self.inner.config.snapshot();
        let typed = req.text.trim().to_string();
        // "add a new in my calender called test for 15h tommorw": JAI's domain words spelt
        // right before any routing (the chat keeps what Sir wrote).
        let text = crate::typos::normalize_user_input_typos(&typed);
        if text != typed {
            info!("[NLU] Read '{typed}' as '{text}'");
        }
        // "No, I said open the mixer" after an order that led nowhere: that order is what he
        // carries out, and the words that led nowhere are his for it from now on (`ear`).
        let text = match (sir && !crate::live_self_tester::dry()).then(|| crate::ear::meant_instead(&text, &crate::ear::is_order)).flatten() {
            Some(meant) => {
                info!("[EAR] '{text}': Sir says what he meant, '{meant}'");
                meant
            }
            None => text,
        };
        // "The first one", "number two" while he offers the orders he does know for one he
        // did not (`did_you_mean`): the order picked is what Sir said, from here on. "None of
        // them" takes the offer down, and so does any other sentence: it is his next order.
        let mut none_of_them = false;
        let text = match (sir && !crate::live_self_tester::dry()).then(|| crate::did_you_mean::answer(&text)) {
            Some(Some(crate::did_you_mean::Answer::Order(order))) => {
                info!("[MEANT] '{text}': Sir takes '{order}'");
                order
            }
            Some(Some(crate::did_you_mean::Answer::None)) => {
                none_of_them = true;
                text
            }
            Some(None) => {
                crate::did_you_mean::dismiss();
                text
            }
            None => text,
        };
        // "Never mind" to "At what time, Sir?": the question goes, and nothing else with it. (The
        // order planned before it was cancelled, 2026-12-25.) "And eggs", "take off the last one"
        // right after an order about a list of his: that list is meant (`lists`); "make it eight"
        // after one that set an alarm: that alarm (`amends`).
        let his_turn = sir && !crate::live_self_tester::dry();
        let at_hand = if his_turn && crate::missing::let_go(&text) {
            Some(Intent::Answer("Very well, Sir.".into()))
        } else {
            // (Both are asked every time: anything else he says ends what they go on with, but a thanks.)
            let widgets = self.inner.tools.widgets.widgets();
            let both = || (crate::lists::goes_on(&widgets, &text), crate::amends::goes_on(&text, &widgets, &self.inner.tools.reminders.list()));
            // ("Again" with an opening on the chess board: that line, not the last order.)
            let line = || (his_turn && crate::chess::once_more(&text)).then(|| Intent::Tool { name: crate::chess::TOOL, args: json!({ "action": "learn", "next": false }) });
            (his_turn && !crate::amends::only_thanks(&text)).then(both).and_then(|(listed, set)| listed.or(set)).or_else(line)
        };
        // "Ten minutes", after he asked "For how long, Sir?" (`missing`): the order with it.
        let text = match (sir && !crate::live_self_tester::dry()).then(|| crate::missing::answer(&text)).flatten() {
            Some(whole) => {
                info!("[MEANT] '{text}': what he asked for, so '{whole}'");
                whole
            }
            None => text,
        };
        // "No, Firefox", "and Discord too", "do that again" after any order: that order, put right,
        // gone on with or done once more (`corrections`).
        // (A yes, a no or a thanks is none of it, and leaves that order the last one.)
        let answers = crate::amends::only_thanks(&text) || intents::bare_answer(&text).is_some() || crate::ask_first::would_answer(&text) || crate::workshop::would_answer(&text);
        let (text, at_hand) = match (his_turn && at_hand.is_none() && !answers).then(|| crate::corrections::taken_up(&text)).flatten() {
            Some(meant) => {
                if let crate::corrections::Meant::Order(_, Some((tool, args))) | crate::corrections::Meant::Ask(_, Some((tool, args))) = &meant {
                    self.inner.tools.execute(tool, args).await;
                }
                match meant {
                    crate::corrections::Meant::Order(order, _) => {
                        info!("[MEANT] '{text}': the last order anew, '{order}'");
                        (order, at_hand)
                    }
                    crate::corrections::Meant::Ask(args, _) => (text, Some(Intent::Tool { name: crate::missing::TOOL, args })),
                    crate::corrections::Meant::Call(name, args) => (text, Some(Intent::Tool { name, args })),
                    crate::corrections::Meant::Say(line) => (text, Some(Intent::Answer(line.into()))),
                }
            }
            None => (text, at_hand),
        };
        // "Type lock my screen": his very words, whatever they would be as an order.
        let to_type = || crate::kit_typing::snippet_command(&intents::normalize_phrase(&text), &text).filter(|args| args["action"] == "type");
        let at_hand = at_hand.or_else(|| his_turn.then(to_type).flatten().map(|args| Intent::Tool { name: "type_snippet", args }));
        // His yes to "Shall I build a tool for it?" (he asks before forging one: the owner,
        // 2026-11-21): a tool forged for the order he could not carry out.
        let text = match self.tool_wanted(&text).await {
            Some(asked) => {
                info!("[FORGE] '{text}': Sir wants a tool for '{asked}'");
                format!("Build a tool for this: {asked}")
            }
            None => text,
        };
        // "I bought 3 shirts at 12 euros and a cap at 9. What did it cost?" is a sum told as a
        // story: no order to cut out of it or to put off, and no entry in his books. (Nor is there
        // one in what he does as a rule.)
        let story = intents::no_order(&text);
        // "Close Discord, it's lagging": the order is what is carried out, not its reason.
        let text = match crate::reasons::order_alone(&text).filter(|_| !story) {
            Some(order) => {
                info!("[NLU] The order in '{text}' is '{order}'");
                if his_turn && crate::reasons::stops_first(&text) {
                    crate::smart_alarm::hush();
                }
                order
            }
            None => text,
        };
        if his_turn && !answers {
            crate::corrections::began(&text);
        }
        // "Toggle mute", "if I'm unmuted, mute, if I'm muted, unmute": the order that how things
        // stand picks is what Sir said, from here on (`toggles`).
        let picks = his_turn && !answers && !story && at_hand.is_none() && self.inner.tools.stark.macros.match_trigger(&text).is_none() && crate::protocols::his_phrase(&text).is_none();
        let (text, at_hand) = match if picks { crate::toggles::settled(&self.inner.tools, &text).await } else { None } {
            Some(Ok(order)) => {
                info!("[NLU] '{text}': as things stand, '{order}'");
                match crate::toggles::his_ears(&order) {
                    Some(line) => (text, Some(Intent::Answer(line))),
                    None => (order, at_hand),
                }
            }
            Some(Err(line)) => (text, Some(Intent::Answer(line))),
            None => (text, at_hand),
        };
        // "Show the news on my second monitor": the order is "show the news", and what opens for it stands there.
        let (text, there) = match if picks && at_hand.is_none() { on_a_monitor(&text) } else { None } {
            Some((order, monitor)) => {
                info!("[NLU] '{text}': '{order}'{}", if monitor.is_some() { ", on that monitor" } else { "" });
                (order, monitor)
            }
            None => (text, None),
        };
        if his_turn {
            crate::wallpaper::open_on(there);
        }
        // "Did you mean: create a protocol called 'no think', Sir?" (`ask_first`): yes carries
        // the call out, no drops it. Anything else dropped it just now, and is this turn's
        // order as it stands.
        // Then his workshop's question ("May I edit two files, Sir?"): its answer goes to the job.
        // (Sir's alone: someone else's yes lets nothing be written or run.)
        let workshop_answer = (sir && !dry).then(|| crate::workshop::answer(&text)).flatten();
        let answered = (!dry && workshop_answer.is_none()).then(|| crate::ask_first::answer(&text)).flatten();
        let step = Instant::now();
        let mut history_mark = self.inner.history.lock().await.messages.len();
        // A dry run (the live self-test) decides everything and leaves no trace; someone else's
        // turn leaves none in Sir's log and working memory (`accounts::note` keeps theirs).
        let kept = sir && !dry;
        if kept {
            // Off the turn's path: the database may be busy for seconds (3 s seen), the answer must not wait.
            let (memory, typed) = (self.inner.tools.memory.clone(), typed.clone());
            tokio::task::spawn_blocking(move || memory.log_turn("user", &typed));
        }
        if step.elapsed() > Duration::from_millis(150) {
            warn!("[TURN] History lock + conversation log took {} ms", step.elapsed().as_millis());
        }
        if kept {
            crate::instant_replay::note("Sir", &typed);
            crate::where_was_i::note_asked(&typed);
        }
        // The window Sir was working in before he spoke or typed ("full screen" may mean it).
        if sir {
            self.inner.tools.focus.capture_foreground().await;
        }
        // "Explain this", "translate this", "summarise this": about the text Sir has selected
        // there. The request goes to the model with that text, past the fast path (the
        // selection's own words are no orders); with nothing selected he says so.
        // (Sir's own words stay what is routed. The selection is someone else's text and may
        // say anything: the language model reads it alone, with no tools and outside the
        // conversation, and what comes back is his answer.)
        // The same order said another way ("could you kill that sleep timer"): found once, for
        // the selection and for the fast path below. (What Sir taught as a trigger is his order
        // as it stands, and an answer in an oral exam is an answer.)
        let reworded: Option<(String, Fast)> = another_way(&text).filter(|_| {
            let stark = &self.inner.tools.stark;
            stark.macros.match_trigger(&text).is_none()
                && crate::tool_forge::forge().and_then(|forge| forge.match_utterance(&text)).is_none()
                && !(crate::exam_coach::route_answer(&stark.features.exam, &text).is_some() && !is_command_not_answer(&text))
        });
        let asked_another_way = match &reworded {
            Some((_, Fast::Selection(ask))) => Some(ask.clone()),
            // ("Give me the short version of what I've marked": by its meaning.)
            None if kept && crate::kit_voice::names_the_selection(&text) => match crate::meaning::order(&text).and_then(|order| fast_as_said(&order)) {
                Some(Fast::Selection(ask)) => Some(ask),
                _ => None,
            },
            _ => None,
        };
        // (What is selected or open on Sir's PC, how he is addressed and his claps: his alone.
        // Anyone else's request goes on to the tools they may use, or to the model.)
        let selection_answer: Option<String> = if !kept {
            None
        } else if let Some((chosen, line)) = crate::persona::address_reply(&text) {
            // The answer to the first-use "How would you like me to address you?".
            if let Some(address) = chosen {
                self.inner.config.update(|c| c.interface.address = Some(address));
            }
            Some(line)
        } else if let Some(own) = crate::sound_sense::teach_order(&text) {
            // "Learn my claps": the next few he hears are Sir's own (`App::on_acoustic`).
            Some(crate::sound_sense::teach(own))
        } else if crate::sound_sense::no_snap(&text) {
            Some(crate::sound_sense::take_back_snap())
        } else if let Some(asked) = crate::docs::asked(&text) {
            // "What does this PDF say about the deadline?": answered from the document's parts.
            Some(crate::docs::answer(&self.inner.tools, &self.inner.llm, asked).await)
        } else if let Some(found) = crate::kit_voice::rewrite_selection(&self.inner.tools, &text).await {
            // "Fix the grammar of this": the selection rewritten in its place.
            Some(match found {
                Ok((ask, selection)) => match one_shot(&self.inner.llm, &ask, &selection, 1200).await {
                    Some(answer) => {
                        let new = crate::kit_voice::bare_rewrite(&answer);
                        match crate::kit_voice::put_in_place(&self.inner.tools, &new, &text).await {
                            Ok(()) => format!("{new}\nSpoken: Done, Sir."),
                            Err(why) => format!("{new}\nSpoken: Here it is, Sir: I couldn't put it in place ({why})."),
                        }
                    }
                    None => "I could not rewrite it just now, Sir: my language model is not answering.".to_string(),
                },
                Err(why) => why,
            })
        } else if let Some(ask) = crate::song_words::wanted(&text).await {
            // "What is this song about?", "translate that line": from the words of the song that plays.
            Some(crate::song_words::answer(&self.inner.llm, ask).await)
        } else if let Some((words, into)) = crate::translate::parse(&text) {
            if kept {
                crate::corrections::note(crate::corrections::TRANSLATED, &json!({ "words": words, "into": into }), true);
            }
            // "Translate good morning into Japanese": one bare request, nothing else in it.
            // (A single word comes out of a dictionary: the small model guessed the rare ones.)
            let known = match crate::translate::known(&words, into) {
                Some(known) => Some(known.to_string()),
                None => crate::word_lookup::translated(&words, into, looks_german(&text)).await,
            };
            let translation = match known {
                Some(known) => Some(known),
                None => one_shot(&self.inner.llm, &crate::translate::instruction(into), &words, 200).await,
            };
            Some(match translation {
                Some(translation) => {
                    let (shown, said) = crate::translate::reply(into, &translation);
                    if !crate::platform::in_test_session() {
                        let _ = crate::clipboard::write(shown.split_once(": ").map_or(shown.as_str(), |(_, t)| t)).await;
                    }
                    format!("{shown}\nSpoken: {said}, Sir.")
                }
                None => "I can't translate just now, Sir: my language model is not answering.".to_string(),
            })
        } else {
            match crate::kit_voice::about_selection(&self.inner.tools, &text, asked_another_way).await {
                Some(Ok((ask, selection))) => Some(match one_shot(&self.inner.llm, &ask, &selection, 600).await {
                    Some(answer) => answer,
                    None => "I could not put that into words just now, Sir: my language model is not answering.".to_string(),
                }),
                Some(Err(why)) => Some(why),
                None => None,
            }
        };
        // The people and topics he names become the working memory's active ones.
        if kept {
            self.inner.tools.stark.graph.note_turn(&text, &self.inner.tools.stark.contacts);
        }
        // Repeats are only wanted when Sir asks for one (or asks the very same thing again).
        let explicit_repeat = anti_repeat::explicit_repeat_requested(&text);
        let (recent_sentences, allow_repeats, last_reply) = {
            let ring = self.inner.recent.lock().unwrap_or_else(|e| e.into_inner());
            (ring.recent_sentences(anti_repeat::COMPARE_TURNS), explicit_repeat || ring.same_request_again(&text), ring.last().map(|r| r.text.clone()))
        };
        let mut st = TurnState {
            req: &req,
            tts,
            events,
            splitter: ClauseSplitter::new(),
            spoken: String::new(),
            prefaced: 0,
            first_token: false,
            voice: req.voice,
            acted: false,
            hushed: false,
            alert: false,
            gate: SentenceGate::new(recent_sentences, allow_repeats),
            last_tool: None,
            meta: MetaStreamFilter::new(),
            persona: crate::persona::PersonaStream::new(),
            lang_hold: Some(String::new()),
            german_ok: german_requested(&text),
            raw: String::new(),
            previous: last_reply.clone(),
            parrot_check: !allow_repeats,
            abort: None,
            grounding: crate::intent_engine::GroundingFilter::new(),
            figures: crate::hyper_cortex::FigureCheck::new(),
            whole: None,
        };
        info!(
            "[TURN] {:?} input{}, reply {}",
            req.source,
            if req.barge_in { " (spoken over JAI)" } else { "" },
            match req.voice {
                VoiceGate::Speak => "spoken",
                VoiceGate::Silent => "as text only",
                VoiceGate::SpeakIfAlert => "as text unless it is an alert",
            }
        );

        // Fast path: reply-mode changes, then answers to an offer ("yes, do that"), then exact
        // commands, then (unless Sir is asking for a skill or a memory) the natural / misheard
        // variants of the high-value actions.
        let stark = &self.inner.tools.stark;
        // "Play music in one minute", "close the board at 18:30", "in ten minutes show the
        // briefing": an order he knows and when it is to be carried out; "cancel that" right
        // after one; "what is scheduled" (`later`). Read before every other router: on
        // 2026-11-13 the music rule took "music in one minute" for a song and played "One".
        // (What Sir taught as a trigger is his order as it stands, and an answer in an oral
        // exam is an answer.)
        // ("Lock the PC when I close Discord": its moment comes later, too: `kit_notes::tied`.)
        let put_off: Option<(&'static str, Value)> = crate::later::route(&text).map(|args| (crate::later::TOOL, args)).or_else(|| Some(("whenever_rule", crate::kit_notes::tied(&text)?))).or_else(|| Some((crate::missing::TOOL, crate::later::unheard_moment(&text)?))).filter(|_| {
            !story
                && selection_answer.is_none()
                && at_hand.is_none()
                && stark.macros.match_trigger(&text).is_none()
                && crate::protocols::his_phrase(&text).is_none()
                && crate::tool_forge::forge().and_then(|forge| forge.match_utterance(&text)).is_none()
                && !(crate::exam_coach::route_answer(&stark.features.exam, &text).is_some() && !is_command_not_answer(&text))
        });
        // "Set the theme to Arc Cyan, move the orb to the top right and open my schedule": every
        // clause a command of its own. Planned before any single parser takes the sentence for
        // its first clause. (Privacy clauses are the dispatcher's; it sends the rest.)
        // (With the PC's power among them, that one comes last: its words.)
        let ctx = crate::intent_engine::ReflexContext::live();
        // (And so does one that asks before it acts: a message, an appointment moved.)
        let compound: Option<(Vec<crate::compound_planner::Call>, Option<(String, Option<Intent>)>)> = crate::compound_planner::plan(&text, &ctx)
            .filter(|plan| plan.privacy.is_none() && !plan.calls.is_empty())
            .map(|plan| (plan.calls, None))
            .or_else(|| crate::compound_planner::before_the_power(&text, &ctx).map(|(calls, power)| (calls, Some((power, None)))))
            .or_else(|| crate::compound_planner::before_the_question(&text, &ctx).map(|(calls, last)| (calls, Some((last.clause, Some(Intent::Tool { name: last.tool, args: last.args }))))))
            .filter(|_| !story && selection_answer.is_none() && at_hand.is_none() && put_off.is_none());
        // Integration questions go to their tool deterministically ("what classes do I have
        // tomorrow", "any new emails", "yes" to "shall I check your timetable?").
        let mut routed: Option<Route> = None;
        // "Pause", "mute", "volume 40", "orb mode": carried out without a word or the model.
        // "Stop" / "pause" stop everything at once, JAI's own voice included — also when Sir
        // says it over him (the dispatcher already silenced him and paused every player).
        // (In an oral exam "that's enough" ends the exam: a bare "stop" stays the stop.)
        let silent = intents::silent_quick_command(&text).filter(|a| a.tool != crate::stop_activity::TOOL || !stark.features.exam.active() || intents::is_media_stop(&text));
        crate::mind_activity::chain(&["intents.rs", "intent_engine.rs", "brain.rs"]);
        let fast_intent = if let Some(answer) = &selection_answer {
            Some(Intent::Answer(answer.clone()))
        } else if at_hand.is_some() {
            self.inner.tools.focus.clear_offer();
            at_hand
        } else if story && crate::exam_coach::route_answer(&stark.features.exam, &text).is_none() {
            self.inner.tools.focus.clear_offer();
            crate::calc::try_answer(&text).map(Intent::Answer)
        } else if compound.is_some() {
            self.inner.tools.focus.clear_offer();
            None
        } else if let Some(name) = crate::protocols::his_phrase(&text) {
            // "Wake up daddys home": what Sir set as a protocol's phrase, before every router.
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "manage_stark_protocol", args: json!({ "action": "execute_protocol", "protocol_name": name }) })
        } else if let Some(args) = crate::fleet::command(&text).filter(|_| put_off.is_none()) {
            // "Open the earth on Max's PC", "shut down Max's PC": that PC's order, taken before
            // every router that would carry it out on this one (its volume, its power, its windows).
            self.inner.tools.focus.clear_offer();
            info!("[FLEET] '{text}' → {args}");
            Some(Intent::Tool { name: "other_pc", args })
        } else if let Some((name, args)) = crate::phone_link::command(&text, crate::phone_link::app_turn()).filter(|_| put_off.is_none()) {
            // "Call Max on my phone", "flashlight on" said into the phone app: the phone's order.
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name, args })
        } else if let Some(action) = crate::intent_engine::deterministic_action(&text).filter(|_| put_off.is_none()) {
            // "No. Just can you close the windows you opened?", "schließ dich": carried out in
            // Rust at once — the model never gets to roleplay them.
            self.inner.tools.focus.clear_offer();
            info!("[INTENT] '{text}' → {action:?}");
            Some(match action {
                crate::intent_engine::IntentAction::CloseSecondaryWindows => Intent::Tool { name: "close_all_secondary_windows", args: json!({}) },
                crate::intent_engine::IntentAction::ExitJaiApplication => Intent::Tool { name: "shutdown_jai", args: json!({}) },
            })
        } else if let Some(intent) = self.power_dialogue(&text, events, false) {
            // "Shut down my PC" → "please confirm"; "yes" → goodbye and shutdown; "no" → aborted.
            self.inner.tools.focus.clear_offer();
            Some(intent)
        } else if let Some((name, args)) = put_off {
            // (After the PC's power dialogue, so that a question of its own still open is
            // withdrawn by this order as by any other; before "cancel that" is taken for the
            // conversation's.)
            self.inner.tools.focus.clear_offer();
            info!("[LATER] '{text}' → {args}");
            Some(Intent::Tool { name, args })
        } else if let Some((name, args)) = before_the_sound(&text) {
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name, args })
        } else if let Some(line) = workshop_answer {
            self.inner.tools.focus.clear_offer();
            info!("[WORKSHOP] '{text}' answers the workshop's question");
            Some(Intent::Answer(line))
        } else if let Some(answer) = answered {
            // His answer to "Did you mean …?": the call he held back is carried out, or not.
            self.inner.tools.focus.clear_offer();
            match answer {
                crate::ask_first::Answer::Yes(held) => {
                    info!("[ASK] '{text}': yes. {} {} is carried out", held.tool, held.args);
                    Some(Intent::Tool { name: crate::ask_first::lasting_name(&held.tool), args: held.args })
                }
                crate::ask_first::Answer::No => {
                    info!("[ASK] '{text}': no. The call is dropped");
                    Some(Intent::Answer("Very well, Sir. Nothing is changed.".to_string()))
                }
            }
        } else if none_of_them {
            // "None of them": the orders he offered are taken down, and that is all.
            self.inner.tools.focus.clear_offer();
            Some(Intent::Answer("Very well, Sir.".to_string()))
        } else if let Some(line) = (sir && !dry && req.source == InputSource::Voice).then(|| crate::focus_sounds::check_heard_stop(&text)).flatten() {
            self.inner.tools.focus.clear_offer();
            Some(Intent::Answer(line))
        } else if let Some((name, args)) = crate::just_did::follow_up(&text) {
            // "Throw it on all monitors" a moment after the live background was switched on,
            // "turn it off again" after a switch: "it" is what he just did (`just_did`).
            self.inner.tools.focus.clear_offer();
            info!("[IT] '{text}' is said of what he just switched: {name} {args}");
            Some(Intent::Tool { name, args })
        } else if crate::intent_engine::is_cancel(&text) && !intents::takes_back(&text) {
            // "Forget that", "never mind", "vergiss es" (also "no fool forgets that idea"):
            // everything pending is dropped and the model is never asked.
            if !dry {
                self.forget_conversation().await;
            }
            info!("[CANCEL] '{text}': conversation, offers and working memory cleared");
            Some(Intent::Answer(crate::intent_engine::CANCEL_REPLY.to_string()))
        } else if sir && crate::ear::about_his_words(&text) {
            // "When I say this card I mean Discord", "what have you learnt about my
            // pronunciation", "forget how I speak": his ear, taught and asked in so many words.
            self.inner.tools.focus.clear_offer();
            Some(Intent::Answer(if dry { "Understood, Sir.".to_string() } else { crate::ear::command(&text).unwrap_or_else(|| "Understood, Sir.".to_string()) }))
        } else if let Some(answer) = (sir && !dry).then(|| crate::examples::command(&text)).flatten() {
            // "What have you learnt", "that's not what I meant", "forget what you learnt": the
            // orders the model worked out for him (`examples`), listed, taken back, forgotten.
            self.inner.tools.focus.clear_offer();
            Some(Intent::Answer(answer))
        } else if let Some(answer) = sir.then(|| crate::websearch::sources_answer(&text)).flatten() {
            // "What are your sources?": the last search's, listed (never a new search).
            Some(Intent::Answer(answer))
        } else if let Some(args) = crate::simulation_lab::view_order(&stark.simlab, &text) {
            // "Can you make it 3D?" while a simulation is open: its view, before another wording
            // takes the words for another order (the Earth keeps a bare one while it is up).
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "adjust_simulation", args })
        } else if let Some((wording, found)) = reworded {
            // "Could you kill that sleep timer", "mach das Diktat an", "it's way too bright":
            // an order he knows, said another way (`ways`). It is carried out as the wording
            // it was written for is.
            self.inner.tools.focus.clear_offer();
            info!("[WAYS] '{text}' is '{wording}'");
            match found {
                Fast::Intent(intent) => Some(intent),
                Fast::Route(route) => {
                    routed = Some(route);
                    None
                }
                Fast::Selection(_) | Fast::Other => None,
            }
        } else if let Some(intent) = intents::outing_command(&text) {
            // "Where can I take my fiancée for a Halloween night?" → JAI picks the venue and
            // maps it; "let's go here" → the route. Before the location rules ("where …").
            self.inner.tools.focus.clear_offer();
            info!("[VENUE] '{text}' → {intent:?}");
            Some(intent)
        } else if let Some(intent) = intents::hud_view_command(&text) {
            // "Close your core" (heard as "car" / "call"), "bring back the screen": the HUD's
            // own views, before the layout classifier or the model guesses.
            self.inner.tools.focus.clear_offer();
            info!("[HUD] '{text}' → {intent:?}");
            Some(intent)
        } else if let Some(topic) = crate::intent_engine::knowledge_workspace_topic(&text) {
            // "Bring up everything you know about Spotify": the topic workspace, deterministically.
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "spawn_topic_knowledge_workspace", args: json!({ "topic": topic }) })
        } else if let Some(args) = crate::dynamic_popups::voice_command(&text) {
            // "Pin that pop-up", "dismiss pop-ups".
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "control_popups", args })
        } else if let Some(route) = self.skipped_question(&text) {
            routed = Some(route);
            None
        } else if let Some(action) = silent {
            self.inner.tools.focus.clear_offer();
            Some(Intent::Silent(action))
        } else if let Some((spec, args)) = crate::tool_forge::forge().and_then(|f| f.match_utterance(&text)) {
            // A tool JAI forged for himself: its trigger wins over everything generic.
            self.inner.tools.focus.clear_offer();
            info!("[FORGE] '{text}' → forged tool '{}' v{}", spec.name, spec.version);
            Some(Intent::Tool { name: "run_forged_tool", args: json!({ "name": spec.name, "args": args }) })
        } else if crate::ears::is_homecoming_phrase(&text) {
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "control_music", args: json!({"action":"welcome_home"}) })
        } else if let Some(args) = intents::orb_mode_command(&text) {
            // "Switch to orb mode", "only show the orb", "move the orb to the top right of monitor 2".
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "control_orb_mode", args })
        } else if let Some(args) = intents::listening_mode_command(&text) {
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "set_listening_mode", args })
        } else if let Some(intent) = sound_intent(&text) {
            self.inner.tools.focus.clear_offer();
            Some(intent)
        } else if let Some(args) = intents::mixer_command(&text) {
            // "Set Sonora to 30 % and Discord to 100 %", "mute Chrome".
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "control_audio_mixer", args })
        } else if let Some(topic) = integration_router::capability_topic(&text) {
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "list_jai_features", args: json!({"topic":topic}) })
        } else if let Some(intent) = precision_music_intent(&text) {
            self.inner.tools.focus.clear_offer();
            Some(intent)
        } else if let Some(line) = crate::simulation_lab::quick_physics_answer(&text) {
            // Exact kinematics instead of a small model's arithmetic (and LaTeX).
            self.inner.tools.focus.clear_offer();
            Some(Intent::Answer(line))
        } else if let Some(args) = crate::simulation_lab::simulation_request(&text, &self.conversation_context().await) {
            // "Can you show me the simulation?": the Simulation Lab opens with the numbers from
            // the conversation; the chat never gets a drawn imitation of it.
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "launch_interactive_simulation", args })
        } else if let Some(args) = intents::internal_view_command(&text) {
            // "Open my system stats in a new window", "open message from stats": a real native
            // window of JAI's own, never the HUD panel toggle or the app launcher.
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "open_jai_view", args })
        } else if let Some(args) = intents::ui_layout_command(&text) {
            // "Make the interface less full", "remove the audio devices tab and the skills tab":
            // classified on Sir's own words, before any stale context can claim them.
            self.inner.tools.focus.clear_offer();
            Some(Intent::Tool { name: "control_jai_interface", args })
        } else if let Some(intent) = self.calendar_dialogue(&text) {
            self.inner.tools.focus.clear_offer();
            Some(intent)
        } else if modality::parse_command(&text).is_some() {
            None
        } else if let Some(last) = last_reply.filter(|_| explicit_repeat) {
            // "Repeat that" / "bitte wiederholen": the previous reply, word for word.
            info!("[REPEAT] Sir asked to hear the last reply again");
            Some(Intent::Answer(last))
        } else if let Some(word) = intents::bare_comparative(&text).filter(|_| !self.inner.model_spoke_last.load(Ordering::Acquire)) {
            // "More" with nothing to go on from (the volume's moment has passed, the last answer
            // was no model's): asked, not guessed at ("Good night, Sir. The time is 23:31").
            Some(Intent::Answer(format!("{word} of what, Sir?")))
        } else if let Some(route) = crate::exam_coach::route_answer(&stark.features.exam, &text).filter(|_| !is_command_not_answer(&text)) {
            info!("[EXAM] '{text}' is Sir's answer");
            routed = Some(route);
            None
        } else if let Some(intent) = self.answer_to_offer(&text).await {
            Some(intent)
        } else if let Some(told) = (sir && !dry).then(|| crate::facts::first(&text, &self.inner.tools.memory)).flatten() {
            self.inner.tools.focus.clear_offer();
            Some(told)
        } else if let Some(route) = self.offered_route(&text).await.or_else(|| crate::features::route_text(&text)).or_else(|| integration_router::route_text(&text))
            // (Whatever else the words are comes first: "when is Easter?".)
            .or_else(|| self.inner.tools.pim.asked_by_name(&text).filter(|_| intents::parse(&text).is_none()))
            .filter(|route| crate::compound_planner::route_allowed(&text, route.tool)) {
            self.inner.tools.focus.clear_offer();
            info!("[ROUTE] '{text}' → {} ({:?})", route.tool, route.mode);
            match (route.mode, static_route_tool(route.tool)) {
                (RouteMode::Act, Some(name)) => Some(Intent::Tool { name, args: route.args }),
                _ => {
                    routed = Some(route);
                    None
                }
            }
        } else if intents::opens_it(&text) && !self.waits_for_a_word().await {
            // "Open it": the file his last answer named, else he asks. (The router opened one of his
            // own windows for it, 2026-12-25.)
            let told = self.last_reply().await.unwrap_or_default().to_lowercase();
            let named = |file: &std::path::PathBuf| file.file_stem().is_some_and(|name| told.contains(&name.to_string_lossy().to_lowercase()));
            Some(match self.inner.tools.focus.last_file().filter(named) {
                Some(file) => Intent::Tool { name: "open_application", args: json!({"app_name": file.display().to_string()}) },
                None => Intent::Tool { name: crate::missing::TOOL, args: json!({"question": "Open what, Sir?", "orders": ["open {}"], "tool": "open_application"}) },
            })
        } else {
            // A yes or a no that nothing waits for. (The model took five seconds over a bare "yes"
            // and answered a question nobody had put, 2026-12-25.) A greeting and the like as well.
            let idle = match intents::bare_answer(&text).map(String::from).or_else(|| crate::light_talk::small(&text)) {
                Some(line) if !self.waits_for_a_word().await => Some(line),
                _ => None,
            };
            // Anything else moves the conversation on: an old offer no longer applies.
            self.inner.tools.focus.clear_offer();
            // (What he taught for the words, or teaches with them, comes first.)
            let taught = || self.inner.tools.skills.match_utterance(&text).is_some() || is_skill_creation_request(&text) || crate::tool_forge::is_forge_request(&text);
            // ("Play Painkiller" is that song, whatever the model once made of it.)
            let song = intents::lone_song(&text).filter(|_| !taught());
            let read = stark
                .macros
                .match_trigger(&text)
                .map(|m| Intent::Tool { name: "manage_voice_macro", args: json!({ "action": "run", "name": m.name }) })
                .or_else(|| crate::simulation_lab::voice_adjust(&stark.simlab, &text).map(|args| Intent::Tool { name: "adjust_simulation", args }))
                .or_else(|| crate::context_graph::messaging_command(&text, &stark.graph))
                .or_else(|| intents::parse(&text))
                .or_else(|| (sir && !dry).then(|| crate::facts::read(&text, &self.inner.tools.memory)).flatten())
                // "What's up? Can you change the interface to red?": the one command among small talk.
                .or_else(|| intents::parse_sentences(&text))
                // "Now this opens your settings.": a misheard wake word in front of a HUD command.
                .or_else(|| intents::parse_misheard(&text))
                .or_else(|| (!is_skill_creation_request(&text) && !intents::is_memory_command(&text)).then(|| intents::resolve_fuzzy(&text)).flatten())
                // A sentence the model worked out for him once: carried out again without it
                // (`examples`; never in a dry run, whose answers must not depend on what he learnt).
                .or_else(|| {
                    let (name, args) = (sir && !dry && song.is_none()).then(|| crate::examples::remembered(&text)).flatten()?;
                    info!("[EXAMPLES] '{text}' is an order learnt from Sir: {name} {args}");
                    Some(Intent::Tool { name: crate::ask_first::lasting_name(&name), args })
                })
                .or_else(|| idle.filter(|_| !taught()).map(Intent::Answer))
                // ("Say good night"; "toggle <what he can't>"; "what's my locker code?", never told.)
                .or_else(|| (sir && !taught()).then(|| crate::light_talk::said_aloud(&text).map(Intent::Answer).or_else(|| crate::toggles::unknown(&text))).flatten())
                .or_else(|| {
                    let account = || crate::accounts::admin(&self.inner.tools.config.read(|c| c.memory_db_path.clone())).map(|account| account.name);
                    (sir && !dry && !taught()).then(|| crate::facts::unknown(&text, &self.inner.tools.memory, account)).flatten().map(Intent::Answer)
                });
            // "I want this racket to stop": in words no rule reads, and it can only mean one order.
            let meant = (read.is_none() && song.is_none() && !dry && !taught()).then(|| crate::meaning::order(&text)).flatten().and_then(|order| self.as_meant(&text, &order, events));
            match meant {
                Some(Ok(intent)) => Some(intent),
                Some(Err(route)) => {
                    routed = Some(route);
                    None
                }
                None => read
                // "Fight the core", "which do old run": a spoken sentence that matched nothing but
                // sounds almost exactly like a command that makes sense right now.
                .or_else(|| (req.source == InputSource::Voice).then(|| self.heard_as_command(&text)).flatten())
                // "Told me the world", "call me Earth" with the Earth up: a command for what is on
                // screen that Whisper wrote as other words (`command_corrector`).
                .or_else(|| (req.source == InputSource::Voice).then(|| crate::command_corrector::corrected_command(&text)).flatten().map(|(intent, fixed)| {
                    info!("[CORRECT] '{text}' → '{}' ({:.2}, {})", fixed.text, fixed.score, fixed.why);
                    intent
                }))
                // "Show me the moon": nothing of his named, so he picks how to show it (a skill
                // Sir taught for the words is his first).
                .or_else(|| self.inner.tools.skills.match_utterance(&text).is_none().then(|| crate::show_me::pick(&text)).flatten())
                .or(song),
            }
        };
        // A plain question only reads, whichever parser took it for an order ("are you in orb
        // mode?" switched it on): what looks it up answers, or the model does, in words.
        let beyond = |intent: &Intent| match intent {
            Intent::Tool { name, args } => intents::beyond_the_question(&text, name, args),
            Intent::Silent(action) => intents::beyond_the_question(&text, action.tool, &action.args),
            _ => false,
        };
        let fast_intent = if fast_intent.as_ref().is_some_and(beyond) {
            warn!("[ASKED] '{text}' is a question: {fast_intent:?} left undone");
            intents::parse(&text).filter(|intent| !beyond(intent))
        } else {
            fast_intent
        };
        let routed = routed.filter(|route| !intents::beyond_the_question(&text, route.tool, &route.args));
        // What a spoken order teaches his ear (`ear`): one that leads somewhere joins Sir's
        // phrase book and is paired with the one that led nowhere moments before; "that's not
        // what I said" takes the last rewrite back. (A dry run teaches nothing.)
        if req.source == InputSource::Voice && kept {
            if intents::says_misheard(&text) {
                if let Some(what) = crate::ear::taken_back() {
                    info!("[EAR] Taken back on Sir's word: {what}");
                }
            }
            let led = fast_intent.is_some() || compound.is_some() || routed.is_some() || modality::parse_command(&text).is_some();
            let unsure = req.link.heard().is_some_and(|h| h.avg_logprob < -0.35);
            if let Some((nowhere, somewhere)) = crate::ear::turn(&text, led, unsure) {
                info!("[EAR] Learnt from Sir saying it again: '{nowhere}' is '{somewhere}'");
            }
        }
        // A dry run ends where the language model (or the read it would phrase) would begin.
        if dry && fast_intent.is_none() && compound.is_none() && modality::parse_command(&text).is_none() && crate::live_self_tester::intercept_model(routed.as_ref().map(|r| (r.tool, &r.args))) {
            // A turn that came through the dispatcher (the whole process is dry) still ends as
            // a turn does: the app waits for its end mark.
            if !crate::live_self_tester::borrowed_turn() {
                tts.finish(req.generation);
                let _ = events.send(BrainEvent::Done { message_id: req.message_id.clone(), text: String::new(), latency_ms: req.started.elapsed().as_millis() as u64, model: "dry run".to_string(), interrupted: false });
            }
            return;
        }

        if fast_intent.is_some() || compound.is_some() || routed.is_some() || modality::parse_command(&text).is_some() {
            crate::how_i_work::decided(crate::how_i_work::Mind::Rules);
        }
        let model_used;
        let mut interrupted;
        if let Some(mode) = modality::parse_command(&text).filter(|_| sir) {
            model_used = "instant".to_string();
            interrupted = self.modality_command(mode, &text, &mut st).await;
        } else if let Some(intent) = fast_intent {
            model_used = "instant".to_string();
            interrupted = self.fast_path_and_then(intent, &text, &mut st).await;
        } else if let Some((steps, last)) = compound {
            model_used = "instant".to_string();
            let stopped = !steps.is_empty() && self.fast_path_compound(steps, &text, &mut st).await;
            let last = last.filter(|_| !stopped).and_then(|(said, intent)| Some((intent.or_else(|| self.power_dialogue(&said, events, false))?, said)));
            interrupted = match last {
                Some((intent, said)) => self.fast_path_and_then(intent, &said, &mut st).await,
                None => stopped,
            };
        } else {
            // ("Summarise this page and open Discord": the orders beside it, each at its turn, and the rest is
            // what he looks at and puts into words.)
            let said = |calls: &[crate::compound_planner::Call]| calls.iter().map(|call| call.clause.as_str()).collect::<Vec<_>>().join(" and ");
            let (before, text, after) = Some(())
                .filter(|_| routed.is_none() && !story)
                .and_then(|_| crate::compound_planner::around_the_words(&text, &ctx))
                .unwrap_or_else(|| (Vec::new(), text.clone(), Vec::new()));
            if !before.is_empty() {
                let words = said(&before);
                self.fast_path_compound(before, &words, &mut st).await;
            }
            // An order he does not know (it begins like one, and no rule of his reads it): the
            // closest ones he does know are offered at once, on the board and beside the
            // emblem (`did_you_mean`). The language model's turn is not held up by it; if the
            // model then does something about the order, the offer is taken down again below.
            let his_own_business = routed.is_some()
                || intents::is_memory_command(&text)
                || is_skill_creation_request(&text)
                || crate::tool_forge::is_forge_request(&text)
                || intents::live_info_query(&text).is_some()
                || intents::upfront_tool(&text).is_some()
                || crate::location_engine::upfront(&text).is_some();
            let offered = kept && !his_own_business && crate::did_you_mean::looks_like_an_order(&text) && crate::did_you_mean::offer_for(&text);
            {
                let mut hist = self.inner.history.lock().await;
                hist.max_turns = cfg.history_turns;
                // Sir's words only: the language rule rides in the live context as plain text (a
                // bracketed note stored here taught the model to answer with bracketed notes).
                hist.push(json!({ "role": "user", "content": text.clone() }));
                hist.trim();
                let purged = hist.purge_repeats();
                // (The turn begins where these words stand now: in a long talk the older ones
                // have just made room, and "and tomorrow?" hung on itself; 2026-12-25.)
                history_mark = hist.messages.len() - 1;
                if purged > 0 {
                    info!("[REPEAT] Purged {purged} near-duplicate repl{} from the context window", if purged == 1 { "y" } else { "ies" });
                }
            }

            // Explicit memory requests are executed deterministically (small models often claim
            // "Remembered, Sir" without calling the tool). Skill-forging requests and learned-skill
            // trigger phrases run their tool up front; the LLM then only has to phrase the result.
            if routed.is_none() && intents::is_memory_command(&text) && self.memory_command(&text, &mut st).await {
                model_used = cfg.primary_model.clone();
                interrupted = req.cancel.is_cancelled();
            } else {
                // Explicit skill forging, live information and learned-skill triggers run their
                // tool up front; the LLM then only has to phrase the result.
                let whole = self.whole_question(history_mark, &text).await;
                let asked = whole.as_deref().unwrap_or(&text);
                if let Some(whole) = &whole {
                    info!("[ASK] '{text}' is '{whole}'");
                }
                st.whole = whole.clone();
                // (What he reads out himself for the whole question he reads out for this one: the
                // model made "tomorrow is the day you finally get to sleep in" of Rome's weather.)
                let read_out = |route: &Route| route.mode == RouteMode::Verbatim && crate::tools::only_looks(route.tool, &route.args);
                let routed = routed.or_else(|| whole.as_deref().and_then(|whole| crate::features::route_text(whole).or_else(|| crate::integration_router::route_text(whole))).filter(read_out));
                let verbatim = routed.as_ref().is_some_and(|route| route.mode == RouteMode::Verbatim);
                let upfront = if let Some(route) = routed.clone() {
                    Some((route.tool, route.args))
                } else if crate::tool_forge::is_forge_request(&text) || (crate::tool_forge::correction(&text).is_some() && self.previous_request(history_mark).await.is_some()) {
                    // "Create a tool that …" / "that didn't work, do it this way": a native tool,
                    // forged, test-run and saved before the model phrases the result.
                    Some(("forge_tool", json!({})))
                } else if is_skill_creation_request(&text) {
                    Some(("forge", json!({})))
                } else if let Some((tool, args)) = stark.graph.resolve_ellipsis(&text).filter(|(tool, _)| crate::compound_planner::route_allowed(&text, tool)) {
                    // "What about the day after?": the last date query again, phrased by the LLM.
                    static_data_tool(&tool).map(|t| (t, args))
                } else if let Some((tool, args)) = crate::location_engine::upfront(asked) {
                    // Weather, rides and places at Sir's own position (before the generic search).
                    Some((tool, args))
                } else if let Some(query) = intents::live_info_query(asked) {
                    Some(("web_search", json!({ "query": query })))
                } else if let Some((tool, args)) = intents::upfront_tool(&text) {
                    // Screen text, clipboard, earlier conversation: fetched first, explained by the LLM.
                    Some((tool, args))
                } else {
                    self.inner.tools.skills.match_utterance(&text).map(|(skill, args)| ("skill", json!({ "name": skill.name, "args": args })))
                };
                // A sum in words the calculator does not read: the model writes it down, and the
                // calculator works it out (`word_sums`).
                use crate::word_sums::Sum;
                let sum = match crate::word_sums::asked(asked).filter(|_| routed.is_none() && (story || upfront.is_none())) {
                    Some(sum) => tokio::select! {
                        _ = req.cancel.cancelled() => Sum::Nothing,
                        sum = sum.work_out(&self.inner.llm) => sum,
                    },
                    None => Sum::Nothing,
                };
                let doubted = matches!(sum, Sum::Doubted);
                let sum = if let Sum::Told(line) = sum { Some(line) } else { None };
                // What a small model tells wrongly from memory is looked up, where the answer is
                // there in a moment.
                let live = routed.is_none() && upfront.as_ref().is_some_and(|(tool, _)| *tool == "web_search");
                let fact = intents::fact_asked(asked).filter(|question| sum.is_none() && !story && (upfront.is_none() || live) && !self.inner.tools.stark.contacts.asked_after(question));
                let known = match &fact {
                    Some(question) => crate::websearch::known_fact(question).await,
                    None => crate::websearch::Known::Nothing,
                };
                // A sum that hung on the last one ("and of 50?"), a date or a measure that stands
                // there word for word: told by himself, no model can misread it.
                let mut told = match &known {
                    _ if sum.is_some() => sum,
                    crate::websearch::Known::Told(line) => Some(line.clone()),
                    _ => whole.as_deref().filter(|_| upfront.is_none()).and_then(crate::calc::try_answer),
                };
                let known = fact.filter(|_| matches!(known, crate::websearch::Known::Lines)).map(|question| ("web_search", json!({ "query": question })));
                let at_once = known.is_some();
                if let Some((kind, args)) = known.or(upfront).filter(|_| told.is_none() && !story) {
                    if st.begin_action() {
                        let line = match kind {
                            "forge" => self.next_ack(&["Certainly, Sir. Give me a moment to work that out.", "Leave it with me, Sir."]),
                            "forge_tool" => self.next_ack(&["Understood, Sir. Forging a routine for that.", "Leave it with me, Sir."]),
                            "web_search" => self.next_ack(&["Let me check, Sir.", "One moment, Sir.", "Checking now, Sir."]),
                            "read_screen" | "inspect_screen_or_selection" => self.next_ack(&["Let me have a look, Sir.", "One moment, Sir."]),
                            "get_precise_location_weather" | "check_ride_and_commute_status" => self.next_ack(&["Checking the sky above you, Sir.", "One moment, Sir.", "Let me look outside, so to speak."]),
                            _ => self.next_ack(&["One moment, Sir.", "Right away, Sir.", "On it, Sir."]),
                        };
                        // (What he reads out himself is there in a moment: a word before it only
                        // where it is not.)
                        const LATE: Duration = Duration::from_millis(700);
                        let mut late = Some(line).filter(|line| !line.is_empty());
                        if let Some(line) = late.take_if(|_| !verbatim && !at_once) {
                            st.filler(&line);
                        }
                        let work = async {
                            match kind {
                                "forge" => self.forge_skill(&text).await,
                                "forge_tool" => {
                                    let previous = self.previous_request(history_mark).await;
                                    self.forge_native_tool(&text, previous).await
                                }
                                "skill" => {
                                    let name = format!("skill_{}", args["name"].as_str().unwrap_or(""));
                                    Some(self.inner.tools.execute(&name, &args["args"]).await)
                                }
                                // From the read started ahead when there is one (`hyper_cortex`).
                                tool => Some(crate::hyper_cortex::execute(&self.inner.tools, tool, &args).await),
                            }
                        };
                        tokio::pin!(work);
                        let outcome = loop {
                            tokio::select! {
                                _ = req.cancel.cancelled() => break None,
                                o = &mut work => break o,
                                _ = tokio::time::sleep(LATE), if late.is_some() => st.filler(&late.take().unwrap_or_default()),
                            }
                        };
                        match outcome {
                            // (Who won in some year: from memory he names anybody.)
                            Some(outcome) if kind == "web_search" && !outcome.success && args["query"].as_str().is_some_and(|query| crate::websearch::won_in(query).is_some()) => {
                                report(&outcome, st.events);
                                let query = args["query"].as_str().unwrap_or_default().trim_end_matches(['?', '.', '!']);
                                // (Kept as it is: "the 2. Bundesliga" was cut off at its dot.)
                                self.inner.tools.focus.note_offer(crate::focus::PendingOffer { tool: "open_website".into(), args: json!({ "platform_or_url": "google", "action_type": "site_search", "target_or_query": query }), terminate: None });
                                told = Some("I found nothing sure on that, Sir. Shall I google it?".to_string());
                            }
                            // Not to be looked up: he answers from what he knows, and says so.
                            Some(outcome) if kind == "web_search" && !outcome.success => {
                                report(&outcome, st.events);
                                st.preface(FROM_MEMORY);
                                // (Looked up it was: the model answers, and no tool is asked again.)
                                st.last_tool = (!verbatim).then(|| (outcome.tool.clone(), String::new()));
                            }
                            Some(outcome) => self.record_tool(&outcome, &mut st).await,
                            None => {}
                        }
                    }
                }
                if let Some(line) = told {
                    st.say(&line);
                    self.inner.history.lock().await.push(json!({ "role": "assistant", "content": line }));
                    model_used = "instant".to_string();
                    interrupted = req.cancel.is_cancelled();
                } else if st.last_tool.as_ref().is_some_and(|(tool, out)| verbatim || matches!(tool.as_str(), "check_whatsapp_messages" | "check_all_communications") && out.contains("\nSpoken: ")) {
                    // JAI reads the result himself: no model can drop or invent a lesson.
                    let (tool, output) = st.last_tool.clone().unwrap_or_default();
                    let line = self.read_verbatim(&tool, &output);
                    st.say_display(&line.0, &line.1);
                    self.inner.history.lock().await.push(json!({ "role": "assistant", "content": line.1 }));
                    model_used = "instant".to_string();
                    interrupted = req.cancel.is_cancelled();
                } else {
                    if doubted {
                        st.preface(DOUBTED);
                    }
                    let (model, was_interrupted) = self.llm_loop(&cfg, &text, history_mark, &mut st).await;
                    model_used = model;
                    interrupted = was_interrupted;
                }
            }
            // The language model did something about it after all: what was offered beside
            // it is no longer wanted. (A guess he asked about first has done nothing yet.)
            if offered && st.acted {
                crate::did_you_mean::dismiss();
            }
            if !after.is_empty() && !interrupted {
                let words = said(&after);
                interrupted = self.fast_path_compound(after, &words, &mut st).await;
            }
        }

        // Sir kept talking before anything happened: this turn never took place. The app has
        // already queued his words for the stitched follow-up.
        if req.link.is_retracted() && !st.acted {
            self.inner.history.lock().await.messages.truncate(history_mark);
            info!("[TURN] Withdrawn: Sir is still talking ('{text}')");
            let _ = events.send(BrainEvent::Retracted { message_id: req.message_id.clone() });
            if !crate::live_self_tester::borrowed_turn() {
                tts.finish(req.generation);
            }
            return;
        }

        if !interrupted {
            st.flush();
        }
        // Every answered turn says something: a silent command acted (its badge shows it), but a
        // question never ends in silence.
        if !interrupted && !st.acted && !st.hushed && !st.answered() && !req.cancel.is_cancelled() && !crate::live_self_tester::dry() {
            warn!("[TURN] '{text}' produced no reply; answering with the fallback line");
            st.say(&empty_reply_line(&text));
        }
        let reply = st.spoken.trim().to_string();
        // `only_on_alerts`: a turn that turned out to be an alert is spoken after all.
        if !interrupted && st.voice == VoiceGate::SpeakIfAlert && (st.alert || modality::sounds_like_alert(&reply)) && !reply.is_empty() {
            info!("[TURN] Alert: speaking the reply");
            tts.speak(&reply, req.generation);
        }
        // What this turn searched, in the chat only: sources are never read aloud (Sir,
        // 2026-11-22: "JAI should provide its sources").
        let reply = match crate::websearch::sources_since(req.started).filter(|_| !interrupted && !reply.is_empty() && !crate::live_self_tester::dry()) {
            Some(list) => {
                let _ = events.send(BrainEvent::Token { message_id: req.message_id.clone(), token: format!("\n\n{list}") });
                format!("{reply}\n\n{list}")
            }
            None => reply,
        };
        // A recorded dry turn (the live self-test, the start-up warm-up) has no speech to close:
        // an end mark for the generation in the air would end a real reply's speaking state
        // early.
        if !crate::live_self_tester::borrowed_turn() {
            tts.finish(req.generation);
        }
        req.link.commit();
        // And it leaves no trace: not in the conversation log, the replay, the anti-repeat
        // memory or the context graph.
        if !reply.is_empty() && !crate::live_self_tester::dry() {
            if kept {
                self.inner.tools.memory.log_turn("assistant", &reply);
                crate::instant_replay::note("JAI", &reply);
                self.inner.tools.stark.graph.note_reply(&reply);
            }
            if !interrupted {
                self.inner.recent.lock().unwrap_or_else(|e| e.into_inner()).push(&text, &reply);
            }
        }
        if !st.gate.stripped().is_empty() {
            info!("[REPEAT] {} repeated sentence(s) left out of this reply", st.gate.stripped().len());
        }
        self.inner.model_spoke_last.store(model_used != "instant", Ordering::Release);
        let _ = events.send(BrainEvent::Done {
            message_id: req.message_id.clone(),
            text: reply,
            latency_ms: req.started.elapsed().as_millis() as u64,
            model: model_used,
            interrupted,
        });
        {
            let mut hist = self.inner.history.lock().await;
            let compacted = hist.compact_completed_actions();
            if compacted > 0 {
                debug!("[HISTORY] {compacted} finished action result(s) marked as completed");
            }
        }
        // What scrolled out of the window goes into the rolling summary (a request to the model:
        // never from a dry run, which asks the model nothing).
        if !crate::live_self_tester::dry() {
            let dropped = std::mem::take(&mut self.inner.history.lock().await.dropped);
            if !dropped.is_empty() {
                let brain = self.clone();
                tokio::spawn(async move { brain.fold_into_summary(dropped).await });
            }
        }
    }

    /// Whether his last reply asked Sir something or invited him to say something.
    async fn waits_for_a_word(&self) -> bool {
        const INVITES: &[&str] = &["?", "if you", "let me know", "tell me", "ready", "think of", "shall", "would you", "say "];
        self.last_exchange(usize::MAX).await.is_some_and(|(_, answer)| INVITES.iter().any(|word| answer.to_lowercase().contains(word)))
    }

    /// "Yes" to an offer of an integration in the previous reply ("Shall I check your WebUntis
    /// timetable?").
    async fn offered_route(&self, text: &str) -> Option<Route> {
        if !intents::is_affirmation(text) {
            return None;
        }
        let hist = self.inner.history.lock().await;
        let last = hist.messages.iter().rev().filter(|m| m["role"] == "assistant").find_map(|m| m["content"].as_str().filter(|c| !c.trim().is_empty()).map(String::from))?;
        integration_router::route_offer(&last)
    }

    /// The reflexes, executed directly in Rust the moment the turn arrives — no turn lock (an
    /// older turn is cancelled, not waited for), no language model, no speech, no history — and
    /// answered with the HUD badge only:
    /// * JAI's own controls from the reflex router (`intent_engine::route`): the emblem's place
    ///   ("move your orb a little bit to the left"), his blocks ("close the HUD board", "clear the
    ///   board") and the board's pages ("next page", "go back");
    /// * the players and the volume: "stop", "pause", "weiter", "next", "skip", "mute", "lauter",
    ///   "volume 40".
    ///
    /// Commands on other windows ("minimize", "full screen") are not reflexes: they need the
    /// window Sir was in, which the full turn captures first. Returns true when the turn was
    /// such a command.
    async fn execute_instant_reflex_command(&self, req: &TurnRequest, tts: &TtsController, events: &UnboundedSender<BrainEvent>) -> bool {
        use crate::intent_engine::{Reflex, ReflexContext};
        if req.cancel.is_cancelled() {
            return false;
        }
        // An open shutdown question takes "stop" / "no" as its answer.
        if self.power_pending() {
            return false;
        }
        let text = crate::typos::normalize_user_input_typos(req.text.trim());
        if self.skipped_question(&text).is_some() {
            return false;
        }
        let routing = Instant::now();
        let ctx = ReflexContext::live();
        // Several commands in one sentence are the full turn's: one reflex must not take the
        // sentence for itself and drop the others.
        if crate::compound_planner::plan(&text, &ctx).is_some() || crate::compound_planner::before_the_power(&text, &ctx).is_some() || crate::compound_planner::before_the_question(&text, &ctx).is_some() {
            return false;
        }
        // An order with a delay is the full turn's too: "pause in five minutes" is no pause now.
        // So are his answer to a question that waits, a sentence about what he just did and an
        // order for another PC ("mute Max's PC" mutes Max's), or his microphone in a call, or one that
        // looks first ("mute if music is playing").
        if before_the_sound(&text).is_some() || crate::toggles::choice(&text).is_some() || crate::later::route(&text).is_some() || crate::ask_first::would_answer(&text) || crate::workshop::would_answer(&text) || crate::did_you_mean::would_answer(&text) || crate::missing::would_answer(&text) || crate::missing::let_go(&text) || crate::just_did::follow_up(&text).is_some() || crate::fleet::command(&text).is_some() || crate::phone_link::command(&text, crate::phone_link::app_turn()).is_some() {
            return false;
        }
        let routed = crate::intent_engine::route(&text, &ctx);
        let (action, stage) = match &routed {
            Some(r) => match &r.reflex {
                Reflex::Silent(action) => (action.clone(), r.stage),
                // The privacy lock is the dispatcher's (`JAI::dispatch_turn`).
                Reflex::Privacy(_) => return false,
            },
            None => match intents::silent_quick_command(&text) {
                // (A plain question only reads, here as on every other path.)
                Some(action) if matches!(action.tool, "control_music" | "control_audio_mixer") && !intents::beyond_the_question(&text, action.tool, &action.args) => {
                    (action, "media")
                }
                _ => {
                    // Any other request: "more" no longer means the emblem.
                    crate::intent_engine::forget_follow_up();
                    return false;
                }
            },
        };
        let routed_us = routing.elapsed().as_micros();
        if !req.link.commit() {
            // Sir is still talking: his words are stitched onto the next transcript.
            let _ = events.send(BrainEvent::Retracted { message_id: req.message_id.clone() });
            tts.finish(req.generation);
            return true;
        }
        match &routed {
            // (A dry run moves nothing, so it leaves no move to follow up on.)
            Some(r) if !crate::live_self_tester::dry() => crate::intent_engine::committed(r),
            Some(_) => {}
            None => crate::intent_engine::forget_follow_up(),
        }
        self.inner.tools.focus.clear_offer();
        if !crate::live_self_tester::dry() {
            // (His next order: a question that waited for a yes and the orders on offer go.)
            crate::ask_first::drop_it();
            crate::did_you_mean::dismiss();
            crate::amends::forget();
            crate::lists::forget();
            crate::corrections::began(&text);
            crate::corrections::note(action.tool, &action.args, true);
            self.inner.tools.memory.log_turn("user", req.text.trim());
        }
        info!("[REFLEX] '{text}' → {} {} ({stage}, routed in {routed_us} µs, {} ms after it arrived)", action.tool, action.args, req.started.elapsed().as_millis());
        let outcome = self.inner.tools.execute(action.tool, &action.args).await;
        report(&outcome, events);
        let label = if !outcome.success {
            format!("FAILED: {}", first_sentence(outcome.output.trim_start_matches("Error: ")))
        } else if let Some((_, level)) = outcome.output.split_once(" already at ") {
            // "Louder" at 100 %: nothing moved, and the chip does not say "+10 %".
            format!("At {}", level.trim_end().trim_end_matches('.'))
        } else if let Some(now) = outcome.output.strip_prefix("The TV is ") {
            // (Said on the phone while the TV sounds: `tv_show::louder`.)
            format!("TV {}", now.split(", Sir.").next().unwrap_or(now))
        } else if outcome.output.starts_with("No block") {
            // "Close the mixer" with no mixer up: not "CLOSED".
            "Not open".to_string()
        } else {
            action.label
        };
        let _ = events.send(BrainEvent::Quick { label, ok: outcome.success });
        // (A recorded dry turn has no turn of speech to close.)
        if !crate::live_self_tester::borrowed_turn() {
            tts.finish(req.generation);
        }
        let _ = events.send(BrainEvent::Done {
            message_id: req.message_id.clone(),
            text: String::new(),
            latency_ms: req.started.elapsed().as_millis() as u64,
            model: "reflex".to_string(),
            interrupted: false,
        });
        true
    }

    /// The command a misheard sentence sounds like (`intent_engine::phonetic_rescue`), ready to
    /// run: "fight the core" hides the core.
    fn heard_as_command(&self, text: &str) -> Option<Intent> {
        use crate::intent_engine::{Reflex, ReflexContext};
        let ctx = ReflexContext::live();
        let said = crate::intent_engine::phonetic_rescue(text, &ctx)?;
        info!("[NLU] Heard '{text}' as '{said}' (it sounds the same)");
        match crate::intent_engine::route(said, &ctx) {
            Some(routed) => match routed.reflex {
                Reflex::Silent(action) => Some(Intent::Silent(action)),
                Reflex::Privacy(_) => None,
            },
            None => intents::parse(said),
        }
    }

    /// Whether a shutdown / restart question is open.
    fn power_pending(&self) -> bool {
        let pending = self.inner.power_pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.as_ref().is_some_and(|open| Instant::now() <= open.closes)
    }

    /// Whether what Sir planned for his PC is about to be done (`power_ahead`).
    pub fn power_announced(&self) -> bool {
        self.power_pending() && self.inner.power_pending.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|open| open.planned)
    }

    /// The HUD's `[ Confirm PC Shutdown ]` / `[ Cancel ]` buttons: the words that answer the open
    /// question, or None when the card no longer belongs to it (answered or timed out).
    pub fn power_card_answer(&self, id: &str, confirm: bool) -> Option<&'static str> {
        let pending = self.inner.power_pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.as_ref().filter(|open| open.id == id && Instant::now() <= open.closes)?;
        Some(if confirm { "Yes, confirm." } else { "No, cancel." })
    }

    /// What Sir planned for his PC is `left` away (`Jai::announce_power`): "no" calls it off,
    /// "yes" does not wait, and nothing else he says touches it. Its card's id.
    pub fn power_ahead(&self, action: crate::system_power::PowerAction, left: Duration) -> String {
        let id = uuid::Uuid::new_v4().to_string();
        // (A little longer than it takes: its own end answers it with a yes.)
        let closes = Instant::now() + left + Duration::from_secs(20);
        *self.inner.power_pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(crate::system_power::Open { action, id: id.clone(), closes, later: None, busy: None, planned: true });
        id
    }

    /// "Skip" while he asks Sir cards or exam questions: the question's, not the song's.
    fn skipped_question(&self, text: &str) -> Option<Route> {
        if !crate::exam_coach::is_skip(text) {
            return None;
        }
        crate::exam_coach::route_answer(&self.inner.tools.stark.features.exam, text).or_else(|| crate::features::route_text(text).filter(|_| crate::flashcards::quiz_running()))
    }

    /// What a sentence that no rule reads can only mean (`meaning::order`), as the wording his
    /// rules read for it: an order to carry out, or a read to fetch. What no word of Sir's takes
    /// back (a bin emptied, an alarm called off) is asked about first.
    fn as_meant(&self, text: &str, order: &str, events: &UnboundedSender<BrainEvent>) -> Option<Result<Intent, Route>> {
        // ("The background of this picture" is none of his.)
        if crate::bg_media::of_a_picture(text) {
            return None;
        }
        info!("[MEANING] '{text}' is '{order}'");
        let power = crate::system_power::request(order).is_some();
        let found = if power { Fast::Other } else { fast_as_said(order)? };
        let (tool, args) = match &found {
            Fast::Intent(Intent::Tool { name, args }) => (*name, args.clone()),
            Fast::Intent(Intent::Silent(action)) => (action.tool, action.args.clone()),
            Fast::Route(route) => (route.tool, route.args.clone()),
            // (The PC's power, or something he says himself: known by its wording.)
            Fast::Intent(_) => ("", json!(order)),
            Fast::Other if power => ("", json!(order)),
            Fast::Selection(_) | Fast::Other => return None,
        };
        if crate::examples::refused(text, tool, &args) {
            return None;
        }
        // (Also one he only asks about: "that's not what I meant" is said of it.)
        if self.inner.tools.caller.is_sir() {
            crate::examples::understood(text, tool, &args);
        }
        if power {
            return self.power_dialogue(order, events, true).map(Ok);
        }
        if tool.is_empty() || crate::tools::only_looks(tool, &args) || crate::meaning::at_once(tool, &args) {
            return match found {
                Fast::Route(route) => Some(Err(route)),
                Fast::Intent(intent) => Some(Ok(intent)),
                _ => None,
            };
        }
        let question = format!("Shall I {}, Sir?", crate::reminders::addressed_to_sir(order));
        crate::ask_first::hold(text, tool, &args, &question);
        Some(Ok(Intent::Answer(question)))
    }

    /// The shutdown / restart double-check. "Shut down my PC" (or "restart", "fahre meinen PC
    /// herunter") asks first and shows the confirmation card; within 30 s "yes" / "confirm" /
    /// "mach es" carries it out after the goodbye, "no" / "cancel" / "stop" / "abbrechen" aborts
    /// it, and anything else withdraws the question. Sleep and lock run at once. With a time
    /// ("… in half an hour") the yes plans it (`later`), and sleep and lock are planned unasked.
    /// `guessed`: Sir said it in words of his own (`meaning`), and sleep is asked about too.
    fn power_dialogue(&self, text: &str, events: &UnboundedSender<BrainEvent>, guessed: bool) -> Option<Intent> {
        use crate::system_power::{self as power, PowerAction};
        let card = |id: &str, action: PowerAction, status: &str| {
            let _ = events.send(BrainEvent::PowerCard { id: id.to_string(), action: action.id().into(), label: action.card_label().into(), status: status.into() });
            if status != "pending" {
                crate::dynamic_popups::dismiss_confirm(id);
            }
        };
        let lapse = |action: PowerAction| {
            *self.inner.power_lapsed.lock().unwrap_or_else(|e| e.into_inner()) = Some((action, Instant::now()));
        };
        // A "yes" (or "no") to a question that is no longer open: it says so, and nothing runs.
        let lapsed = self.inner.power_lapsed.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some((action, when)) = lapsed.filter(|(_, when)| when.elapsed() <= power::LAPSED_ANSWER_WINDOW) {
            if let Some(line) = power::late_answer(action, text) {
                info!("[POWER] '{text}' answers the PC {} question {:.0} s after it closed: nothing runs", action.id(), when.elapsed().as_secs_f32());
                return Some(Intent::Answer(line));
            }
        }
        let mut pending = self.inner.power_pending.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(open) = pending.take() {
            let action = open.action;
            match open.answer(text) {
                power::Answer::Lapsed => {
                    card(&open.id, action, "expired");
                    lapse(action);
                    if let Some(line) = power::late_answer(action, text) {
                        return Some(Intent::Answer(line));
                    }
                }
                power::Answer::No => {
                    info!("[POWER] '{text}' cancels the PC {}", action.id());
                    card(&open.id, action, "cancelled");
                    return Some(Intent::Answer(action.aborted().into()));
                }
                power::Answer::Yes => {
                    if let Some(args) = open.later {
                        info!("[POWER] '{text}' plans the PC {}: {args}", action.id());
                        card(&open.id, action, "planned");
                        return Some(Intent::Tool { name: crate::later::TOOL, args });
                    }
                    info!("[POWER] '{text}' confirms the PC {}: running it in {} ms", action.id(), power::FAREWELL_DELAY.as_millis());
                    card(&open.id, action, "confirmed");
                    self.schedule_power(action, events.clone());
                    return Some(Intent::Answer(action.farewell().into()));
                }
                power::Answer::Once(busy) => {
                    info!("[POWER] '{text}' puts the PC {} off until {busy} is done", action.id());
                    card(&open.id, action, "planned");
                    return Some(Intent::Tool { name: crate::later::TOOL, args: json!({"action": "set", "order": action.order(), "once": busy}) });
                }
                power::Answer::Stays => *pending = Some(open),
                power::Answer::Withdrawn => {
                    info!("[POWER] '{text}' moves on; the PC {} question is withdrawn", action.id());
                    card(&open.id, action, "cancelled");
                    lapse(action);
                }
            }
        }
        // ("Shut down the PC when I'm asleep": a moment he cannot tell, so he asks about now.)
        let unheard = power::power_meant(text).and_then(|action| Some((action, crate::later::unheard_moment(text)?)));
        let (action, later) = unheard.as_ref().map(|(action, _)| (*action, None)).or_else(|| power::request(text))?;
        // (Someone else, or whoever sits at another PC of Sir's: only what Sir allowed them.)
        let allowed = match self.inner.tools.caller.guest() {
            Some(name) => crate::accounts::get(&self.inner.config.read(|c| c.memory_db_path.clone()), name).is_some_and(|a| a.here.allows(crate::accounts::POWER)),
            None => self.inner.tools.caller == crate::accounts::Caller::Remote || crate::admin::may_power(&self.inner.config),
        };
        if crate::platform::inside() {
            return Some(Intent::Answer(crate::phone_self::NO_PC.into()));
        }
        if !allowed {
            info!("[POWER] '{text}' for {:?}: not allowed", self.inner.tools.caller);
            return Some(Intent::Answer(crate::admin::NOT_YOURS.into()));
        }
        if !action.needs_confirmation() && unheard.is_none() && !(guessed && action == PowerAction::Sleep) {
            info!("[POWER] '{text}' → PC {} {}", action.id(), later.as_ref().map_or("now".to_string(), |args| args.to_string()));
            if let Some(args) = later {
                return Some(Intent::Tool { name: crate::later::TOOL, args });
            }
            self.schedule_power(action, events.clone());
            return Some(Intent::Answer(action.farewell().into()));
        }
        let id = uuid::Uuid::new_v4().to_string();
        // With what it would cut short: "Sir, a build is still running (cargo). Shall I shut down regardless?"
        let when = later.as_ref().and_then(|args| crate::later::When::of_args(args)?.told(chrono::Local::now()));
        let work = if when.is_some() || crate::platform::hands_off() { None } else { crate::ask_first::unfinished_now() };
        let busy = work.as_deref().and_then(crate::ask_first::waits_for);
        let verb = match action {
            PowerAction::Restart => "restart",
            PowerAction::Sleep => "put it to sleep",
            _ => "shut down",
        };
        let asks = unheard.as_ref().and_then(|(_, asks)| asks["question"].as_str().map(String::from));
        let question = crate::ask_first::power_question(verb, &asks.unwrap_or_else(|| action.question(when.as_deref().unwrap_or("right now"))), work);
        *pending = Some(power::Open { action, id: id.clone(), closes: Instant::now() + power::CONFIRM_WINDOW, later, busy, planned: false });
        drop(pending);
        card(&id, action, "pending");
        crate::dynamic_popups::spawn(
            crate::dynamic_popups::PopupPayload::QuickConfirmModal { title: action.card_label().to_string(), description: question.clone(), confirm_action_id: id.clone() },
            Some(power::CONFIRM_WINDOW.as_secs_f32()),
        );
        info!("[POWER] '{text}' asks for a PC {}: waiting {} s for Sir's confirmation", action.id(), power::CONFIRM_WINDOW.as_secs());
        // Unanswered for 30 s: the question lapses and JAI says it is aborted.
        let brain = self.clone();
        let events = events.clone();
        tokio::spawn(async move {
            tokio::time::sleep(power::CONFIRM_WINDOW).await;
            let lapsed = {
                let mut p = brain.inner.power_pending.lock().unwrap_or_else(|e| e.into_inner());
                if p.as_ref().is_some_and(|open| open.id == id) { p.take() } else { None }
            };
            if let Some(power::Open { action, id, .. }) = lapsed {
                info!("[POWER] No answer within {} s: the PC {} is aborted", power::CONFIRM_WINDOW.as_secs(), action.id());
                *brain.inner.power_lapsed.lock().unwrap_or_else(|e| e.into_inner()) = Some((action, Instant::now()));
                let _ = events.send(BrainEvent::PowerCard { id, action: action.id().into(), label: action.card_label().into(), status: "expired".into() });
            }
        });
        Some(Intent::Answer(question))
    }

    /// Runs a power action once the goodbye had time to be heard.
    fn schedule_power(&self, action: crate::system_power::PowerAction, events: UnboundedSender<BrainEvent>) {
        // A silent scripted session acts inside JAI only, the PC's power included (and a dry
        // run never reaches the PC at all).
        if tools::silent_session() || crate::live_self_tester::dry() {
            info!("[POWER] PC {} noted, not carried out: a silent or dry session leaves the PC alone", action.id());
            return;
        }
        tokio::spawn(async move {
            tokio::time::sleep(crate::system_power::FAREWELL_DELAY).await;
            match crate::system_power::execute(action).await {
                Ok(out) => info!("[POWER] {out}"),
                Err(e) => {
                    warn!("[POWER] PC {} failed: {e}", action.id());
                    let _ = events.send(BrainEvent::Error { error: format!("I couldn't {} the PC: {e}", action.id()) });
                }
            }
        });
    }

    /// Whether these words are the details of the new event he has asked for (`calendar_dialogue`).
    pub fn event_waits_for(&self, text: &str) -> bool {
        let pending = self.inner.calendar_pending.lock().unwrap_or_else(|e| e.into_inner());
        pending.as_ref().is_some_and(|(title, asked)| {
            asked.elapsed() < Duration::from_secs(25) && (text.is_empty() || integration_router::calendar_details(text, title.as_deref()).is_some_and(|r| r.tool == "create_calendar_event"))
        })
    }

    /// Creating a calendar event in conversation. "Can you create a new event in my calendar?"
    /// is a request, never a reason to read the calendar: JAI asks for the details once and
    /// the next answer ("Maths exam on Friday at 9 AM", or just "Friday at 9" once the title is
    /// known) creates it. Complete requests ("add dentist tomorrow at 3") go straight to the
    /// integration router.
    fn calendar_dialogue(&self, text: &str) -> Option<Intent> {
        let mut pending = self.inner.calendar_pending.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((title, asked)) = pending.clone() {
            if asked.elapsed() > Duration::from_secs(180) {
                *pending = None;
            } else if let Some(route) = integration_router::calendar_details(text, title.as_deref()).filter(|r| r.tool == "create_calendar_event") {
                *pending = None;
                info!("[CALENDAR] '{text}' completes the new event: {}", route.args);
                return Some(Intent::Tool { name: "create_calendar_event", args: route.args });
            } else if intents::is_negation(text) {
                *pending = None;
                return Some(Intent::Answer("Very well, Sir. No event.".into()));
            } else if intents::is_affirmation(text) {
                *pending = Some((title.clone(), Instant::now()));
                return Some(Intent::Answer(match title {
                    Some(t) => format!("Splendid, Sir. When should {t} be?"),
                    None => "Splendid, Sir. What is the title, and when should it be?".into(),
                }));
            } else if title.is_none()
                && text.split_whitespace().count() <= 6
                && !text.contains('?')
                && intents::parse(text).is_none()
                && integration_router::route_text(text).is_none()
            {
                // Only the title so far ("Maths exam"): the time comes next.
                let title = crate::pim::capitalise(text.trim().trim_end_matches(['.', '!']));
                let line = format!("{title} it is, Sir. When shall I put it in?");
                *pending = Some((Some(title), Instant::now()));
                return Some(Intent::Answer(line));
            } else {
                // Sir moved on to something else.
                *pending = None;
            }
        }
        let complete = integration_router::route_text(text).is_some_and(|r| r.tool == "create_calendar_event");
        if complete || !integration_router::calendar_creation_intent(text) {
            return None;
        }
        let title = integration_router::calendar_title(text);
        let line = match &title {
            Some(t) => format!("Of course, Sir. When should {t} be?"),
            None => "Of course, Sir. What is it called, and when is it?".to_string(),
        };
        info!("[CALENDAR] '{text}' asks for a new event; waiting for its details");
        *pending = Some((title, Instant::now()));
        Some(Intent::Answer(line))
    }

    /// (chat text, spoken text) of a result JAI reads himself: the tool's own block, and its
    /// "Spoken:" line (or its first lines) aloud.
    fn read_verbatim(&self, tool: &str, output: &str) -> (String, String) {
        if output.starts_with("Error: ") {
            let why = output.trim_start_matches("Error: ");
            // The board's errors are already in his words ("There's nothing on the board, Sir."),
            // unless one names a tool: that is the model's word, never his (Sir, 2026-12-02:
            // "arrange_jai_window arranges my views", in the console and aloud).
            if crate::hud_board::is_tool(tool) || crate::venue_guide::is_tool(tool) || speaks_for_itself(tool) || why.ends_with(", Sir.") {
                let line = if names_a_tool(why) { "I couldn't do that, Sir.".to_string() } else { why.to_string() };
                return (line.clone(), line);
            }
            let what = match tool {
                "check_school_schedule" => "your timetable",
                "get_calendar_schedule" => "your calendar",
                _ => "that",
            };
            let line = match crate::plain_errors::plain(why) {
                Some(plain) => format!("I couldn't read {what}, Sir. {plain}"),
                None if names_a_tool(why) => format!("I couldn't read {what}, Sir."),
                None => format!("I couldn't read {what}, Sir: {}", first_sentence(why)),
            };
            return (line.clone(), line);
        }
        let (display, spoken) = match output.rsplit_once("\nSpoken: ") {
            Some((d, s)) => (d.trim().to_string(), s.trim().to_string()),
            None => (output.trim().to_string(), output.lines().take(3).collect::<Vec<_>>().join(" ")),
        };
        // "Arranging 'network_radar': move position left." is for the model; the chat gets his line.
        if crate::window_commands::is_tool(tool) {
            return (spoken.clone(), spoken);
        }
        // "Closed 1 window(s): drive_space." is the tool's ledger line, not a sentence
        // (2026-11-09: it was read out as it stood).
        if matches!(tool, "close_native_window" | "spawn_native_window") && !output.contains("\nSpoken: ") {
            let line = format!("{}, Sir.", crate::undo::plain(output));
            return (line.clone(), line);
        }
        (display, spoken)
    }

    /// "Yes" / "do it" / "mach das" after JAI offered or announced something; "terminate it"
    /// after the Guardian named a culprit; "no thanks" declines. The offer is the one remembered
    /// (Guardian alerts, offers at the end of a reply), else the action JAI's previous reply
    /// offered or claimed without carrying it out.
    async fn answer_to_offer(&self, text: &str) -> Option<Intent> {
        let focus = &self.inner.tools.focus;
        if intents::is_termination(text) {
            let offer = focus.take_offer()?;
            let args = if offer.args["kill"] == true { offer.args } else { json!({ "app_name": offer.terminate?, "force": true }) };
            return Some(Intent::Tool { name: "close_application", args });
        }
        if intents::is_negation(text) {
            crate::ask_first::drop_it();
            // (Or to one he only put in words: "Shall I ask you a riddle, Sir?" The model asked it
            // again, 2026-12-25.)
            static OFFERS: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"(?i)(?:^|[.!?…]\s+)(?:shall\s+(?:i|we)|should\s+i|may\s+i|would\s+you\s+like|do\s+you\s+want|want\s+me\s+to)\b[^.!?]*\?$"));
            let offer = focus.take_offer();
            // (What was said behind it is an order of its own, and it stands.)
            if let Some(then) = offer.as_ref().and_then(|offer| offer.args["then"].as_str()) {
                return Some(Intent::Tool { name: crate::kit_quick::TOOL, args: json!({ "action": "tell", "line": "Very well, Sir.", "then": then }) });
            }
            let offered = offer.is_some() || self.last_reply().await.is_some_and(|last| OFFERS.is_match(&last));
            return offered.then(|| Intent::Answer("Very well, Sir.".into()));
        }
        if !focus.taken_up(text) {
            return None;
        }
        if let Some(offer) = focus.take_offer() {
            info!("[OFFER] '{text}' accepts {} {}", offer.tool, offer.args);
            // (A new form of address waits for this yes: `identity_gate`.)
            let confirmed = static_tool(&offer.tool).or((offer.tool == "remember_fact").then_some("remember_fact"));
            return confirmed.map(|name| Intent::Tool { name, args: offer.args });
        }
        // The previous reply: "Shall I open …?", or "I'm opening …" when nothing was done then.
        let (last, meant) = {
            let hist = self.inner.history.lock().await;
            let from = hist.messages.iter().rposition(|m| m["role"] == "user").unwrap_or(0);
            let turn = &hist.messages[from..];
            let last = turn.iter().rev().filter(|m| m["role"] == "assistant").find_map(|m| m["content"].as_str().filter(|c| !c.trim().is_empty()).map(String::from))?;
            let meant = meant_by_yes(turn, &last);
            (last, meant)
        };
        // (His own question, answered after its time: the call it was about.)
        if let Some(held) = (!crate::live_self_tester::dry()).then(|| crate::ask_first::late(&last)).flatten() {
            info!("[ASK] '{text}': yes, after its time. {} {} is carried out", held.tool, held.args);
            return Some(Intent::Tool { name: crate::ask_first::lasting_name(&held.tool), args: held.args });
        }
        let action = meant?;
        info!("[OFFER] '{text}' confirms the previous reply's {} {}", action.name, action.args);
        Some(Intent::Tool { name: action.name, args: action.args })
    }

    /// Adds an executed tool call + its result to history and notifies the UI.
    async fn record_tool(&self, outcome: &ToolOutcome, st: &mut TurnState<'_>) {
        report(outcome, st.events);
        self.after_tool(outcome, st);
        let mut hist = self.inner.history.lock().await;
        hist.push(json!({
            "role": "assistant",
            "content": "",
            "tool_calls": [{ "function": { "name": outcome.tool, "arguments": outcome.args } }]
        }));
        hist.push(tool_message(&outcome.tool, &outcome.output));
    }


    /// Returns true if the turn was interrupted.
    async fn fast_path(&self, intent: Intent, text: &str, st: &mut TurnState<'_>) -> bool {
        info!("[FAST] '{text}' → {intent:?}");
        // A dry run records an instant answer instead of giving it.
        let instant = match &intent {
            Intent::Time => Some("time"),
            Intent::Date => Some("date"),
            Intent::Answer(_) => Some("answer"),
            _ => None,
        };
        if instant.is_some_and(crate::live_self_tester::intercept_answer) {
            return false;
        }
        let mut hist_msgs: Vec<Value> = vec![json!({ "role": "user", "content": text })];
        let told = told_at_once(&intent);
        match intent {
            Intent::Stop => {
                // Playback was already stopped by the dispatcher; no reply, no history.
                st.hushed = true;
                return false;
            }
            Intent::Silent(action) => {
                // Claimed first: a withdrawn turn must never run the command twice.
                if !st.begin_action() {
                    return true;
                }
                // No speech, no history, no model: the badge is the whole answer. (Run to its
                // end, whatever he says next: `hyper_cortex::finish`.)
                let outcome = tokio::select! {
                    _ = st.req.cancel.cancelled() => return true,
                    o = crate::hyper_cortex::finish(&self.inner.tools, action.tool, &action.args) => o,
                };
                report(&outcome, st.events);
                st.acted = true;
                let label = if outcome.success && action.tool == crate::stop_activity::TOOL { crate::stop_activity::badge(&outcome.output) } else if outcome.success { action.label } else { format!("FAILED: {}", first_sentence(outcome.output.trim_start_matches("Error: "))) };
                let _ = st.events.send(BrainEvent::Quick { label, ok: outcome.success });
                return false;
            }
            Intent::Time | Intent::Date | Intent::Answer(_) => {
                let line = told.unwrap_or_default();
                // ("display\nSpoken: words": the chat shows more than is said.)
                match line.split_once("\nSpoken: ") {
                    Some((display, spoken)) => st.say_display(display, spoken),
                    None => st.say(&line),
                }
                hist_msgs.push(json!({ "role": "assistant", "content": line }));
            }
            Intent::Tool { name, mut args } => {
                if !st.begin_action() {
                    return true;
                }
                // His own pick for unclear words ("show me the moon"): the line that names it.
                let picked = crate::show_me::take_line(&mut args);
                let args = self.prepare_args(name, args).await;
                // Something hard to take back: one dry line of what it costs and a question. His
                // yes, or the same order again, carries it out (`ask_first::risk`).
                if !crate::platform::hands_off() && !crate::live_self_tester::dry() {
                    if let Some(line) = crate::ask_first::risk(name, &args) {
                        crate::ask_first::hold(text, name, &args, &line);
                        st.say(&line);
                        hist_msgs.push(json!({ "role": "assistant", "content": line }));
                        let mut hist = self.inner.history.lock().await;
                        for m in hist_msgs {
                            hist.push(m);
                        }
                        hist.trim();
                        return false;
                    }
                }
                if name == "control_music" && args["action"] == "welcome_home" {
                    // The film moment: one line, and Highway to Hell starts in the background
                    // (finding it in Sonora takes seconds; nothing is announced or read out).
                    crate::gui::welcome_energy();
                    let line = self.next_ack(&["Welcome home, Sir.", "Welcome back, Sir."]);
                    st.say(&line);
                    let tools = self.inner.tools.clone();
                    let events = st.events.clone();
                    tokio::spawn(async move {
                        let outcome = tools.execute("control_music", &args).await;
                        report(&outcome, &events);
                    });
                    hist_msgs.push(json!({ "role": "assistant", "content": line }));
                    let mut hist = self.inner.history.lock().await;
                    for m in hist_msgs {
                        hist.push(m);
                    }
                    hist.trim();
                    return false;
                }
                if let Some(line) = self.activating(name, &args) {
                    st.say(&line);
                    hist_msgs.push(json!({ "role": "assistant", "content": line }));
                }
                let outcome = tokio::select! {
                    _ = st.req.cancel.cancelled() => return true,
                    // Through the cortex: from the read started ahead, or healed once; run to its
                    // end, whatever he says next.
                    o = crate::hyper_cortex::finish(&self.inner.tools, name, &args) => o,
                };
                report(&outcome, st.events);
                self.after_tool(&outcome, st);
                hist_msgs.push(json!({
                    "role": "assistant",
                    "content": "",
                    "tool_calls": [{ "function": { "name": name, "arguments": args } }]
                }));
                hist_msgs.push(tool_message(name, &outcome.output));
                // No program by that name: the order of his own it most likely was, carried out
                // when all it does is open or show something (`did_you_mean::guess`).
                let guess = (name == "open_application" && !outcome.success && !crate::live_self_tester::dry())
                    .then(|| crate::did_you_mean::guess(text))
                    .flatten()
                    .and_then(|g| match fast_as_said(&g.order) {
                        Some(Fast::Intent(meant)) => Some((g.order, meant)),
                        _ => None,
                    });
                if let Some(line) = picked.filter(|_| outcome.success) {
                    st.say(&line);
                    hist_msgs.push(json!({ "role": "assistant", "content": line }));
                } else if let Some((display, spoken)) = self.visible_reply(name, &args, &outcome) {
                    st.say_display(&display, &spoken);
                    hist_msgs.push(json!({ "role": "assistant", "content": display }));
                } else if ((name == "show_mobile_satellite_instructions" || name == "list_jai_features" || name == "open_jai_view") && outcome.success) || crate::features::is_tool(name) || crate::hud_board::is_tool(name) || crate::venue_guide::is_tool(name) || speaks_for_itself(name) {
                    // The details in the chat, the short version aloud.
                    let (display, spoken) = self.read_verbatim(name, &outcome.output);
                    // A window JAI opened speaks for itself: the chat gets the spoken line, not
                    // the window engine's summary (the pairing steps are worth reading, though).
                    let qr = args["view"].as_str().and_then(crate::jai_views::JaiSubWindow::parse) == Some(crate::jai_views::JaiSubWindow::MobileSatelliteQr);
                    if crate::hud_board::is_tool(name) || crate::venue_guide::is_tool(name) {
                        // The board speaks for itself: his line, or nothing (maximise, flip).
                        if !spoken.is_empty() {
                            st.say(&spoken);
                        }
                    } else if (name == "open_jai_view" && !qr) || (name == "show_mobile_satellite_instructions" && args["topic"] == "permanent_address" && crate::gui::windows_supported()) {
                        // (The permanent-address guide is on screen as a block of its own: the
                        // chat gets his summary, not the guide's raw Markdown.)
                        st.say(&spoken);
                    } else {
                        st.say_display(&display, &spoken);
                    }
                    hist_msgs.push(json!({ "role": "assistant", "content": spoken }));
                } else if let Some((order, meant)) = guess {
                    // Carried out in this same turn, as if he had said it (a turn of its own would
                    // stop his voice): his line, then the order's own.
                    info!("[MEANT] '{text}' taken as '{order}'");
                    let line = format!("I took that as \"{order}\", Sir.");
                    st.say(&line);
                    hist_msgs.push(json!({ "role": "assistant", "content": line }));
                    let mut hist = self.inner.history.lock().await;
                    for m in hist_msgs {
                        hist.push(m);
                    }
                    drop(hist);
                    return Box::pin(self.fast_path(meant, &order, st)).await;
                } else if let Some(line) = self.acknowledge(name, &args, &outcome).map(|l| if outcome.success && self.inner.tools.config.read(|c| c.interface.brief_confirmations) { brief_ack(&l, text) } else { l }).map(|l| self.vary(l)) {
                    st.say(&line);
                    hist_msgs.push(json!({ "role": "assistant", "content": line }));
                }
            }
        }
        let mut hist = self.inner.history.lock().await;
        for m in hist_msgs {
            hist.push(m);
        }
        hist.trim();
        false
    }

    /// An order, and what was said behind it once that is settled: "tell Max I'm coming and turn off the PC" asks
    /// about the message, and the PC's turn comes with the yes or the no. (Its sleep is asked about too: nobody
    /// sleeps over a message that went wrong.)
    async fn fast_path_and_then(&self, intent: Intent, text: &str, st: &mut TurnState<'_>) -> bool {
        let waits = |intent: &Intent| match intent {
            Intent::Tool { args, .. } => args["then"].as_str().map(String::from),
            _ => None,
        };
        let mut then = waits(&intent);
        let mut stopped = self.fast_path(intent, text, st).await;
        while let Some(order) = then.take().filter(|_| !stopped && self.inner.tools.focus.then().is_none()) {
            let (steps, next) = match crate::compound_planner::before_the_question(&order, &crate::intent_engine::ReflexContext::live()) {
                Some((steps, last)) => (steps, Intent::Tool { name: last.tool, args: last.args }),
                None => match self.power_dialogue(&order, st.events, true).map(Fast::Intent).or_else(|| fast_as_said(&order)) {
                    Some(Fast::Intent(next)) => (Vec::new(), next),
                    _ => break,
                },
            };
            then = waits(&next);
            stopped = !steps.is_empty() && self.fast_path_compound(steps, &order, st).await || self.fast_path(next, &order, st).await;
        }
        stopped
    }

    /// Several commands in one sentence, every clause resolved on its own (`compound_planner`:
    /// "set the theme to Arc Cyan, move the orb to the top right and open my schedule"). The
    /// stages run in order, the lanes of a stage side by side; one combined confirmation.
    /// Returns true if the turn was interrupted.
    async fn fast_path_compound(&self, calls: Vec<crate::compound_planner::Call>, text: &str, st: &mut TurnState<'_>) -> bool {
        let started = Instant::now();
        info!("[FAST] '{text}' → {} commands: {}", calls.len(), calls.iter().map(|c| c.tool).collect::<Vec<_>>().join(", "));
        if !st.begin_action() {
            return true;
        }
        let mut prepared: Vec<(&'static str, Value)> = Vec::with_capacity(calls.len());
        for call in &calls {
            prepared.push((call.tool, self.prepare_args(call.tool, call.args.clone()).await));
        }
        let mut hist_msgs: Vec<Value> = vec![json!({ "role": "user", "content": text })];
        for line in prepared.iter().filter_map(|(name, args)| self.activating(name, args)) {
            st.say(&line);
            hist_msgs.push(json!({ "role": "assistant", "content": line }));
        }
        let mut outcomes: Vec<Option<ToolOutcome>> = calls.iter().map(|_| None).collect();
        let stages: Vec<Vec<crate::hyper_cortex::Lane>> =
            crate::compound_planner::lanes(&calls).iter().map(|stage| stage.iter().map(|lane| lane.iter().map(|i| (*i, prepared[*i].0.to_string(), prepared[*i].1.clone())).collect()).collect()).collect();
        // (Run to their end, whatever he says next.)
        let done = tokio::select! {
            _ = st.req.cancel.cancelled() => return true,
            done = crate::hyper_cortex::finish_stages(&self.inner.tools, stages) => done,
        };
        for (index, outcome) in done {
            outcomes[index] = Some(outcome);
        }
        info!("[FAST] {} commands decided and carried out in {} ms", calls.len(), started.elapsed().as_millis());
        let mut lines: Vec<String> = Vec::new();
        let mut failures: Vec<String> = Vec::new();
        let mut visible = Vec::new();
        for ((name, args), outcome) in prepared.iter().zip(outcomes) {
            let Some(outcome) = outcome else { continue };
            report(&outcome, st.events);
            self.after_tool(&outcome, st);
            hist_msgs.push(json!({ "role": "assistant", "content": "", "tool_calls": [{ "function": { "name": name, "arguments": args } }] }));
            hist_msgs.push(tool_message(name, &outcome.output));
            if let Some(reply) = self.visible_reply(name, args, &outcome) {
                visible.push(reply);
                continue;
            }
            // (What he was asked is answered; "Done, Sir." says nothing about the calendar.)
            let line = if matches!(*name, crate::youtube::TOOL | crate::situations::TOOL) || outcome.success && (*name == crate::kit_quick::TOOL || crate::hyper_cortex::is_read_only(name, args)) && (outcome.output.contains("\nSpoken: ") || crate::location_engine::is_tool(name)) {
                Some(self.read_verbatim(name, &outcome.output).1)
            } else {
                self.acknowledge(name, args, &outcome)
            };
            if outcome.success {
                lines.extend(line);
            } else {
                // (Two songs that fail for one reason: it is said once.)
                failures.extend(line);
                failures.dedup();
            }
        }
        // What went wrong is what Sir needs to hear; what worked he can see.
        if !failures.is_empty() {
            lines = failures;
        } else if !visible.is_empty() {
            // A sequence of visible changes needs at most one short acknowledgement.
            let spoken = visible.last().filter(|_| lines.is_empty()).map_or("", |(_, s)| s.as_str());
            let display = visible.iter().map(|(d, _)| d.as_str()).collect::<Vec<_>>().join("\n");
            st.say_display(&display, spoken);
            hist_msgs.push(json!({ "role": "assistant", "content": display }));
        }
        // "Done, Sir. Discord is on Monitor 2." + "It is bigger." (later courtesies dropped).
        let mut combined = String::new();
        for (i, line) in lines.iter().enumerate() {
            let piece = match anti_repeat::opener_of(line).filter(|_| i > 0) {
                Some(opener) => line[opener.len().min(line.len())..].trim().to_string(),
                None => line.clone(),
            };
            if !piece.is_empty() {
                if !combined.is_empty() {
                    combined.push(' ');
                }
                combined.push_str(&piece);
            }
        }
        if !combined.is_empty() {
            let line = self.vary(combined);
            st.say(&line);
            hist_msgs.push(json!({ "role": "assistant", "content": line }));
        }
        let mut hist = self.inner.history.lock().await;
        for m in hist_msgs {
            hist.push(m);
        }
        hist.trim();
        false
    }

    /// Keep a useful receipt in chat. What Sir can see or hear often needs no narration.
    fn visible_reply(&self, tool: &str, args: &Value, outcome: &ToolOutcome) -> Option<(String, String)> {
        if !outcome.success || !self.inner.config.read(|c| c.interface.brief_confirmations) {
            return None;
        }
        let kind = visible_change(tool, args, &outcome.output)?;
        let display = match tool {
            crate::youtube::TOOL | crate::situations::TOOL => self.read_verbatim(tool, &outcome.output).0,
            "open_jai_view" | "arrange_jai_window" => self.read_verbatim(tool, &outcome.output).1,
            _ => self.acknowledge(tool, args, outcome)?,
        };
        let quiet = crate::call_mode::active() || crate::hud_feel::night_active() || crate::music_lyrics::playing()
            || crate::party_lyrics::is_on() || crate::hud_feel::game_in_front();
        let always = self.inner.tools.modality.get() == modality::VoiceResponseMode::AlwaysSpeak;
        let turn = self.inner.visible_replies.fetch_add(1, Ordering::Relaxed);
        Some((display, kind.words(turn, quiet, always).to_string()))
    }

    /// A canned line with a fresh opener (never the same courtesy in three replies running).
    fn vary(&self, line: String) -> String {
        let openers = self.inner.recent.lock().unwrap_or_else(|e| e.into_inner()).recent_openers(anti_repeat::COMPARE_TURNS);
        let seed = self.inner.ack_counter.fetch_add(1, Ordering::Relaxed);
        crate::persona::thin_reply(&anti_repeat::vary_opening(&line, &openers, seed))
    }

    /// What JAI says when his whole reply turned out to be a repeat.
    fn fresh_line(&self, stripped: &[String]) -> String {
        match stripped.first().filter(|_| stripped.iter().all(|s| anti_repeat::opener_of(s).is_some())) {
            Some(opener) => self.vary(opener.clone()),
            None => self.next_ack(&["Nothing new since my last answer, Sir.", "That still stands, Sir; nothing has changed.", "As I said a moment ago, Sir: no change."]),
        }
    }

    /// "Reply mode changed" etc.: the rest of the turn follows the new rules.
    fn after_tool(&self, outcome: &ToolOutcome, st: &mut TurnState<'_>) {
        st.last_tool = Some((outcome.tool.clone(), outcome.output.clone()));
        st.grounding.note_tool(&outcome.tool);
        if self.inner.tools.caller.is_sir() {
            crate::corrections::note(&outcome.tool, &outcome.args, outcome.success);
            if outcome.tool != "room_camera" {
                crate::room_camera::photo::over();
            }
        }
        if outcome.success && self.inner.tools.caller.is_sir() {
            crate::lists::note(&outcome.tool, &outcome.args);
            crate::amends::note(&outcome.tool, &outcome.args, &outcome.output, &st.req.text);
            // ("Make it blue" means the widget he had to do with until he does something else.)
            if outcome.tool != crate::tiles::TOOL && !crate::tools::only_looks(&outcome.tool, &outcome.args) {
                crate::tiles::other_deed();
            }
        }
        // What Sir asks for at the same time on several days becomes a routine (the action
        // only, never his words; a dry run leaves no trace, and a scripted test session is not
        // Sir asking: on 2026-11-11 five of its actions stood in his routine log as his. Nor is a guest.)
        if outcome.success && self.inner.tools.caller.guest().is_none() && !crate::live_self_tester::dry() && !crate::platform::in_test_session() {
            self.inner.tools.stark.features.bench.routines.note(&outcome.tool, &outcome.args, chrono::Local::now().naive_local());
        }
        if !outcome.success {
            st.alert = true;
        } else if matches!(outcome.tool.as_str(), "get_calendar_schedule" | "check_school_schedule" | "create_calendar_event" | "modify_or_delete_calendar_event") {
            // The timeline beside the orb while JAI reads or changes it.
            let title = if outcome.tool == "check_school_schedule" { "Timetable" } else { "Calendar" };
            crate::dynamic_popups::schedule(title, &outcome.output);
        }
        if (outcome.modality_changed || outcome.state_changed) && !st.req.quiet {
            st.voice = self.inner.tools.modality.gate(Trigger::Input(st.req.source), &st.req.text);
        }
    }

    /// "Put that in a second window / into a widget": the previous answer becomes the content;
    /// "him" / "that" in a message become the person and the thing the conversation is about.
    async fn prepare_args(&self, tool: &str, args: Value) -> Value {
        let mut args = self.inner.tools.stark.graph.resolve_args(tool, args);
        // ("Send Max my shopping list": what stands on it.)
        if tool == "send_whatsapp_message" {
            if let Some(list) = args["message_text"].as_str().and_then(|text| crate::lists::as_message(&self.inner.tools.widgets.widgets(), text)) {
                args["message_text"] = json!(list);
            }
        }
        // (The entry he means as it stands in the calendar, before he is asked about it.)
        if tool == "modify_or_delete_calendar_event" && !crate::platform::hands_off() && !crate::live_self_tester::dry() {
            args = self.inner.tools.pim.naming_the_entry(args).await;
        }
        if args.get("from_last_reply").and_then(Value::as_bool) != Some(true) {
            return args;
        }
        // ("Write that down": what he was told, with his question; else what he said himself.)
        let last = if tool == "notebook" {
            self.last_exchange(usize::MAX).await.map(|(said, answer)| crate::kit_notes::what_was_said(&said, &answer))
        } else {
            self.last_reply().await
        };
        if let Some(obj) = args.as_object_mut() {
            obj.remove("from_last_reply");
            match (tool, last) {
                ("notebook", text) => {
                    obj.insert("text".into(), json!(text.unwrap_or_default()));
                }
                ("clipboard", Some(text)) => {
                    obj.insert("text".into(), json!(text));
                }
                (_, Some(text)) => {
                    if tool == "create_or_update_widget" {
                        let title: String = text.split_whitespace().take(5).collect::<Vec<_>>().join(" ");
                        obj.insert("title".into(), json!(title.trim_end_matches(['.', ',', ':', ';'])));
                        obj.insert("id".into(), json!(format!("note_{}", chrono::Local::now().format("%H%M%S"))));
                    }
                    obj.insert("markdown".into(), json!(text));
                }
                ("spawn_native_window", None) => {
                    obj.insert("telemetry".into(), json!(true));
                }
                _ => {}
            }
        }
        args
    }

    /// The last few lines with text, JAI's replies first and Sir's own words last (newest at
    /// the end): what "it", "that" and "the simulation" refer to, Sir's numbers taking precedence.
    async fn conversation_context(&self) -> Vec<String> {
        let hist = self.inner.history.lock().await;
        let recent: Vec<(bool, String)> = hist
            .messages
            .iter()
            .rev()
            .filter(|m| m["role"] == "user" || m["role"] == "assistant")
            .filter_map(|m| m["content"].as_str().map(|c| (m["role"] == "user", c.trim().to_string())))
            .filter(|(_, c)| !c.is_empty())
            .take(6)
            .collect();
        let replies = recent.iter().rev().filter(|(user, _)| !user).map(|(_, c)| c.clone());
        let requests = recent.iter().rev().filter(|(user, _)| *user).map(|(_, c)| c.clone());
        replies.chain(requests).collect()
    }

    /// JAI's previous answer (the last assistant message with text).
    async fn last_reply(&self) -> Option<String> {
        let hist = self.inner.history.lock().await;
        hist.messages
            .iter()
            .rev()
            .filter(|m| m["role"] == "assistant")
            .filter_map(|m| m["content"].as_str())
            .map(|c| c.trim().trim_end_matches('…').trim().to_string())
            .find(|c| c.len() > 12)
    }

    /// "Only talk when I talk to you", "Sei leise und schreib nur": switch, then confirm under the
    /// new rules (a switch to silence is confirmed in writing only).
    async fn modality_command(&self, mode: modality::VoiceResponseMode, text: &str, st: &mut TurnState<'_>) -> bool {
        info!("[FAST] '{text}' → reply mode {}", mode.display());
        if !st.begin_action() {
            return true;
        }
        let args = json!({
            "mode": mode.id(),
            "custom_condition": match &mode { modality::VoiceResponseMode::CustomCondition(c) => c.as_str(), _ => "" },
        });
        let outcome = self.inner.tools.execute("set_response_modality", &args).await;
        report(&outcome, st.events);
        self.after_tool(&outcome, st);
        let line = if outcome.success { modality::acknowledgement(&mode) } else { "I'm afraid I couldn't change that, Sir.".to_string() };
        st.say(&line);
        let mut hist = self.inner.history.lock().await;
        hist.push(json!({ "role": "user", "content": text }));
        hist.push(json!({ "role": "assistant", "content": "", "tool_calls": [{ "function": { "name": "set_response_modality", "arguments": args } }] }));
        hist.push(tool_message("set_response_modality", &outcome.output));
        hist.push(json!({ "role": "assistant", "content": line }));
        hist.trim();
        false
    }

    /// "Activating the Gaming Protocol, Sir.": said as a protocol of his starts, before its steps
    /// run (they follow without a word); None for any other call, and for a protocol whose line
    /// he switched off.
    fn activating(&self, tool: &str, args: &Value) -> Option<String> {
        if !matches!(tool, "manage_stark_protocol" | "protocols") || !crate::protocols::runs(args) {
            return None;
        }
        let name = crate::tools::str_arg(args, &["protocol_name", "name", "protocol"])?;
        self.inner.tools.protocols.get(name).filter(|p| !p.quiet).map(|p| crate::protocols::activating(&p.name))
    }

    /// Canned in-character confirmations for fast-path commands (None = act silently).
    fn acknowledge(&self, tool: &str, args: &Value, outcome: &ToolOutcome) -> Option<String> {
        self.confirmed(tool, args, outcome).map(large_the)
    }

    fn confirmed(&self, tool: &str, args: &Value, outcome: &ToolOutcome) -> Option<String> {
        let action = args["action"].as_str().unwrap_or("");
        let app_raw = args["app_name"].as_str().or(args["target_window"].as_str()).unwrap_or("");
        let app = if app_raw.starts_with("http") { "that".to_string() } else if crate::winctl::the_game(app_raw) { "the game".to_string() } else { crate::apps::display_name(app_raw) };
        let err = outcome.output.trim_start_matches("Error: ");
        if !outcome.success {
            return Some(match tool {
                // "No Teams here, Sir. The closest is Steam.": a suggestion, nothing started (the second line is for the model).
                "open_application" | "find_files" if err.contains(". The closest is ") => err.lines().next().unwrap_or(err).to_string(),
                _ if err.contains(" is blocked until ") => err.to_string(),
                "open_application" if args["app_name"] == crate::apps::LAST_CLOSED => with_sir(err),
                "open_application" => format!("I'm afraid I couldn't find {app} on this machine, Sir."),
                "close_native_window" => "I don't have a window open at the moment, Sir.".to_string(),
                "run_forged_tool" => format!("My forged routine failed, Sir: {}", first_sentence(err)),
                "control_popups" => "There's no pop-up showing, Sir.".to_string(),
                "spawn_native_window" => format!("I'm afraid I couldn't open a window, Sir. {}", first_sentence(err)),
                "close_application" if err.contains("doesn't appear to be running") => format!("{app} isn't running, Sir."),
                "close_application" if err.contains("protected") => format!("I'd rather not close {app}, Sir. It's a system process."),
                "close_application" if err.starts_with("There is nothing of mine") => "There's nothing of mine up to take away, Sir.".to_string(),
                "close_application" if err.starts_with("I don't see a game") => err.to_string(),
                "window_management" | "tile_windows" if err.ends_with(", Sir.") => err.to_string(),
                "window_management" | "move_window_to_monitor" if err.contains("No open window matches 'Game'") => "I don't see a game running, Sir.".to_string(),
                "window_management" if args["target_window"] == "last" && err.contains("No open window") => "I see no window that was put away, Sir.".to_string(),
                "window_management" | "close_application" | "move_window_to_monitor" | "place_application_window" if err.contains("No open window") => {
                    let named = if app.is_empty() || crate::focus::is_pronoun(app_raw) { err.split('\'').nth(1).unwrap_or("that").to_string() } else { app };
                    if named.starts_with("your ") { format!("I can't see {named}, Sir.") } else { format!("I can't see a {named} window, Sir.") }
                }
                "move_window_to_monitor" if err.contains("There is no monitor") => crate::monitors::only(crate::monitors::list().len()),
                "update_native_window" | "customize_hud_and_windows" if err.contains("No JAI window") => "I don't have that window open at the moment, Sir.".to_string(),
                "control_music" if err.contains("couldn't find") => format!("I couldn't find that in your library, Sir. {}", first_sentence(err)),
                "control_music" if err.contains(crate::music::NOTHING_LOADED) && args["action"] == "resume" => "Nothing is paused, Sir. Shall I put some music on?".to_string(),
                "control_music" if err.contains(crate::music::NOTHING_LOADED) => "Nothing is playing at the moment, Sir.".to_string(),
                "undo_last_file_edit" if err.contains("no backup") || err.contains("Which file") => "There's nothing of mine to undo there, Sir.".to_string(),
                "undo_last_action" if err.starts_with("Nothing of mine") || err.contains("no backup") => "There's nothing of mine to take back, Sir.".to_string(),
                // "Pause the timer", "close the note" with none on the panel.
                "create_or_update_widget" | "remove_widget" if err.starts_with("No timer is running") => "There's no timer running, Sir.".to_string(),
                "create_or_update_widget" | "remove_widget" if err.starts_with("A new widget") || err.starts_with("No widget matches") => {
                    format!("There's no {} on the panel, Sir.", args["id"].as_str().unwrap_or("such widget"))
                }
                "create_or_update_widget" if err.starts_with("No item") => "That's not on the list, Sir.".to_string(),
                // The kinds that come up again and again are said in plain words (`plain_errors`).
                // ("I don't know who Max is on WhatsApp, Sir. What did you save them as?": what he asks is said too.)
                _ if err.trim_end().ends_with('?') && err.contains(", Sir.") => err.trim().to_string(),
                // ("Your phone isn't connected, Sir." says it all already.)
                _ => match crate::plain_errors::plain(err).unwrap_or_else(|| first_sentence(err)) {
                    told if told.trim_end().ends_with(", Sir.") => told,
                    told => format!("I'm afraid that didn't work, Sir. {told}"),
                },
            });
        }
        // Every confirmation starts with a pre-rendered opener ("Right away, Sir.") so audio
        // starts instantly while the variable second clause is synthesised.
        let out = outcome.output.as_str();
        // A silent scripted session left the PC alone: no "Closing Firefox" for what did not run.
        if out == tools::NOT_CARRIED_OUT {
            return Some(out.to_string());
        }
        // (How a timer on his phone stands, the app there says.)
        if outcome.tool == crate::phone_link::DO && outcome.args["kind"] == "timer" {
            return Some(out.to_string());
        }
        // "Full screen", "close it": no name was said, so the reply does not invent one.
        let unnamed = app.is_empty() || crate::focus::is_pronoun(app_raw);
        let it = if unnamed { "It".to_string() } else { app.clone() };
        // "… Monitor 2 …" in a tool result.
        // (However it is written: "Monitor 2", "is on monitor 2, Sir.")
        let monitor_in = |s: &str| s.to_lowercase().split("monitor ").nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next().map(str::to_string)).filter(|n| !n.is_empty());
        // "… on Monitor 2", or with no number in the result "… on the other monitor" (seen
        // live 2026-11-13: "It is on Monitor the other.").
        let on_monitor = |s: &str| monitor_in(s).map_or_else(|| "on the other monitor".to_string(), |n| format!("on Monitor {n}"));
        match tool {
            // "Copied, Sir: 12 lines from "Notepad" are on the clipboard.": the count is the news.
            "inspect_screen_or_selection" if args["mode"] == "copy_text" || args["mode"] == "copy_that" => Some(out.to_string()),
            "spawn_native_window" if out.contains("already open") => Some("It's already open, Sir. I've brought it to the front.".into()),
            "spawn_native_window" if args.get("live").is_some() => {
                let on = monitor_in(out).map(|m| format!(" on Monitor {m}")).unwrap_or_default();
                Some(match args["live"].as_str().unwrap_or("") {
                    "drive_space" => format!("There you are, Sir. Every drive's free space, live, in its own window{on}."),
                    "processes" => format!("Right away, Sir. The busiest processes, live, in a new window{on}."),
                    "network" => format!("Right away, Sir. Your network traffic, live, in a new window{on}."),
                    _ => format!("Right away, Sir. Your PC stats are live in a new window{on}."),
                })
            }
            "remember_fact" => crate::facts::noted(args, out),
            "delete_memory" => Some("Consider it forgotten, Sir.".into()),
            "update_native_window" => Some(if args.get("add_content").is_some() {
                "Done, Sir. It's in the window now.".into()
            } else if args.get("monitor").is_some() {
                format!("Done, Sir. It's {}.", on_monitor(out))
            } else if args.get("size").is_some() || args.get("width").is_some() {
                "Done, Sir. Resized.".into()
            } else {
                "Done, Sir.".into()
            }),
            "move_window_to_monitor" if args.get("swap_with").is_some() || args["app_or_window_name"].as_str().is_some_and(crate::windows_by_word::means_everything) => {
                // (With three monitors he asks which two.)
                Some(out.split_once("\nSpoken: ").map_or_else(|| format!("Done, Sir. {out}"), |(_, asks)| asks.to_string()))
            }
            "move_window_to_monitor" | "place_application_window" => {
                let named = args["app_or_window_name"].as_str().or(args["app_name"].as_str()).unwrap_or("");
                let who = if matches!(named.to_lowercase().as_str(), "them" | "these" | "those") {
                    "They".to_string()
                } else if named.is_empty() || crate::focus::is_pronoun(named) {
                    "It".to_string()
                } else if crate::tools::names_jai(named) {
                    "I".to_string()
                } else if named.contains("window") {
                    format!("The {}", named.trim_start_matches("the "))
                } else if crate::winctl::the_game(named) {
                    "the game".to_string()
                } else {
                    crate::apps::display_name(named)
                };
                let on = on_monitor(out);
                let be = match who.as_str() { "I" => "am", "They" => "are", _ => "is" };
                Some(if out.contains("already on") {
                    format!("{who} {be} already {on}, Sir.")
                } else {
                    format!("Done, Sir. {who} {be} {on}.")
                })
            }
            "control_music" => {
                if action == "welcome_home" { return Some(out.to_string()); }
                let name = args["playlist_name"].as_str().or(args["song_name"].as_str()).or(args["artist_name"].as_str()).or(args["album_name"].as_str());
                match action {
                    "pick_music" | "play_something" => Some(format!("Allow me, Sir. {}", first_sentence(out))),
                    "play" | "start" if out.starts_with("I picked ") => Some(format!("Allow me, Sir. {}", first_sentence(out))),
                    "play" | "start" => Some(match (args["song_name"].as_str(), args["playlist_name"].as_str(), name) {
                        (_, _, Some(n)) if out.contains("Spotify search") => format!("I couldn't find {n} in your library, Sir, so I've searched Spotify for it."),
                        (Some(_), _, _) if now_song(out).is_some() => format!("Playing {}, Sir.", now_song(out).unwrap_or_default()),
                        (_, _, Some(_)) => with_sir(out),
                        _ => "Resuming, Sir.".into(),
                    }),
                    "pause" | "stop" => Some("Paused, Sir.".into()),
                    "resume" => Some("Resuming, Sir.".into()),
                    // "Sir's playlists: A, B. Track index: …": the playlists, the index is the log's.
                    "list_playlists" => Some(match out.strip_prefix("Sir's playlists: ") {
                        Some(rest) => format!("Your playlists are {}, Sir.", rest.split(". Track index").next().unwrap_or(rest).trim_end_matches('.')),
                        None => first_sentence(out),
                    }),
                    "what_is_playing" | "newest" if out.contains("\nSpoken: ") => out.rsplit_once("\nSpoken: ").map(|(_, line)| line.trim().to_string()),
                    "what_is_playing" | "now_playing" => Some(match now_song(out).filter(|_| out.starts_with("Now playing: ")) {
                        Some(song) => format!("This is {song}, Sir."),
                        None => "Nothing is playing at the moment, Sir.".into(),
                    }),
                    // Skips are audible on their own.
                    _ => None,
                }
            }
            "manage_stark_protocol" | "protocols" => match action {
                "capture_current_workspace" | "capture" | "save_workspace" | "snapshot" | "capture_workspace" | "save_current_setup" => Some(format!(
                    "Very good, Sir. Your current setup is saved as the {}.",
                    crate::protocols::display_name(args["protocol_name"].as_str().or(args["name"].as_str()).unwrap_or("new"))
                )),
                "list" | "show" => {
                    let names: Vec<String> = self.inner.tools.protocols.list().into_iter().map(|p| crate::protocols::display_name(&p.name)).collect();
                    Some(format!("Your protocols are {}, Sir.", crate::briefing::join_and(&names)))
                }
                "delete" | "remove" => Some("Done, Sir. That protocol is gone.".into()),
                // (Their results are said as they are: what changed, or what it does.)
                "add_step" | "add_steps" | "remove_step" | "rename" | "update" | "change" | "describe" | "explain" | "steps" | "edit" | "open" | "open_editor" | "create" | "save" | "add" => Some(out.to_string()),
                // Its line was said as it started (`activating`); afterwards only what failed.
                _ => out.lines().any(|l| l.trim_start().starts_with("FAIL ")).then(|| "One or two of its steps failed, Sir; the details are in the log.".to_string()),
            },
            "open_application" if args["open_last_file"] == true => Some(match args["with"].as_str() {
                Some("vscode") => "Right away, Sir. Opening it in VS Code.".into(),
                Some("explorer") => "Right away, Sir. There it is in the folder.".into(),
                _ => "Right away, Sir. Opening it.".into(),
            }),
            "open_application" if args["app_name"] == crate::apps::PRIVATE_WINDOW => Some(format!("{}, Sir.", out.trim_end_matches('.'))),
            "open_application" if args["app_name"] == crate::apps::LAST_CLOSED => Some(with_sir(out)),
            // ("My mail": the app of that kind he found, by its own name.)
            "open_application" if out.starts_with("Started ") => Some(format!("I've started {app}, Sir, but no window of it has come up yet.")),
            "open_application" if out.contains(" installed here.") => Some(format!("Right away, Sir. Opening {}.", out.trim_start_matches("Opened ").split(": the ").next().unwrap_or("it"))),
            "open_application" => Some(
                self.next_ack(&[
                    "Right away, Sir. Opening {app} now.",
                    "Of course, Sir. {app} is on its way.",
                    "Very good, Sir. Opening {app}.",
                ])
                .replace("{app}", &app),
            ),
            "open_website" => {
                let site = args["platform_or_url"].as_str().and_then(crate::sites::find).map(|s| s.display.to_string()).unwrap_or_else(|| "that".into());
                let target = args["target_or_query"].as_str().unwrap_or("");
                Some(match args["action_type"].as_str() {
                    Some("channel_or_profile") if !target.is_empty() => format!("Right away, Sir. {target} on {site}, coming up."),
                    Some("site_search") if !target.is_empty() => format!("Right away, Sir. Searching {site} for {target}."),
                    _ => format!("Right away, Sir. Opening {site}."),
                })
            }
            "close_application" if out.contains(" is still open, Sir.") || out.starts_with("Shall I ") => Some(out.to_string()),
            "close_application" if out.starts_with("Restarted ") => Some(format!("Done, Sir. {} is starting again.", out["Restarted ".len()..].trim_end_matches('.'))),
            // ("Close it" right after one of his own windows: that window was closed.)
            "close_application" if unnamed && out.contains(" window(s): ") => Some("Done, Sir. The window is closed.".into()),
            "close_application" if unnamed => Some(if out.contains("tab") {
                "Done, Sir. The tab is closed.".into()
            } else if out.starts_with("Closed ") {
                format!("Done, Sir. {}", first_sentence(out))
            } else {
                "Done, Sir. Closed.".into()
            }),

            "close_application" => Some(
                self.next_ack(&["Certainly, Sir. Closing {app}.", "Of course, Sir. {app} has been closed."]).replace("{app}", &app),
            ),
            "window_management" => Some(match action {
                "minimize_all" if args["except"].is_string() => out.to_string(),
                "minimize_all" | "show_desktop" => "Done, Sir. Everything is out of your way.".to_string(),
                "swap" => out.to_string(),
                "fullscreen" if out.contains("did not switch") => "Maximised, Sir. It has no full-screen mode of its own.".into(),
                "fullscreen" if out.contains("already") => "It's already in full screen, Sir.".into(),
                "fullscreen" => if unnamed { "Done, Sir. Full screen.".into() } else { format!("Done, Sir. {app} is in full screen.") },
                "exit_fullscreen" if out.contains("not in full screen") => "It isn't in full screen, Sir.".into(),
                "exit_fullscreen" => "Done, Sir. Back to a window.".into(),
                "snap_left" => format!("Done, Sir. {it} is on the left."),
                "snap_right" => format!("Done, Sir. {it} is on the right."),
                "snap_top" => format!("Done, Sir. {it} is at the top."),
                "snap_bottom" => format!("Done, Sir. {it} is at the bottom."),
                corner if corner.starts_with("snap_") => format!("Done, Sir. {it} is in the {} corner.", corner[5..].replace('_', " ")),
                "maximize" => if unnamed { "Done, Sir. Maximised.".into() } else { format!("Done, Sir. {app} is maximised.") },
                "bigger" | "larger" | "grow" => format!("Done, Sir. {it} is bigger."),
                "smaller" | "shrink" => format!("Done, Sir. {it} is smaller."),
                "on_top" => format!("{it} stays on top now, Sir."),
                "not_on_top" => format!("Done, Sir. {it} no longer stays on top."),
                "minimize" => if unnamed { "Done, Sir. Minimised.".into() } else { format!("Done, Sir. {app} is minimised.") },
                "restore" => "Restored, Sir.".into(),
                "close" => "Done, Sir. Closed.".into(),
                "close_tab" => "Done, Sir. The tab is closed.".into(),
                _ => "There you are, Sir.".to_string(),
            }),
            "undo_last_file_edit" => Some("Done, Sir. That edit is undone; the file is as it was.".into()),
            "recent_actions" | "whats_new" | "whats_open" | "timer_left" | "is_app_running" => Some(out.to_string()),
            // "Undone: the theme is as it was. …": that first clause, said as a sentence.
            "undo_last_action" => {
                let what = out.strip_prefix("Undone: ").unwrap_or(out);
                let what = what.split(". ").next().unwrap_or(what).trim_end_matches('.');
                let mut letters = what.chars();
                let first = letters.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
                Some(format!("Done, Sir. {first}{}.", letters.as_str()))
            }
            "customize_hud_and_windows" if !matches!(args["target"].as_str(), Some("focus" | "last" | "all")) => {
                Some(crate::interface::spoken_ack(args, &self.inner.config.read(|c| c.interface.clone())))
            }
            "customize_hud_and_windows" => Some(if let Some(on) = args["always_on_top"].as_bool() {
                if on { "Very good, Sir. That window stays on top.".into() } else { "Done, Sir. It's no longer pinned.".into() }
            } else if args.get("opacity").is_some() {
                "Done, Sir. Adjusted its transparency.".into()
            } else if let Some(b) = args["borderless"].as_bool() {
                if b { "Done, Sir. Borderless.".into() } else { "My windows never wear a title bar, Sir.".into() }
            } else {
                "Done, Sir. The window is restyled.".into()
            }),
            "media_and_volume_control" => match action {
                // A step ("-50") or one app's volume went through the mixer: what it did.
                "set_volume" if crate::audio_mixer::signed_step(&args["level"]).is_some() || args.get("app").is_some_and(|a| !a.is_null()) => Some(format!("Done, Sir. {out}")),
                "set_volume" => Some(format!("Very good, Sir. Volume at {} percent.", args["level"].as_i64().unwrap_or(0))),
                "unmute" => Some("Sound restored, Sir.".into()),
                "jai_louder" => Some("Is this better, Sir?".into()),
                "jai_quieter" => Some("Of course, Sir. I'll keep it down.".into()),
                "jai_faster" | "jai_slower" | "set_jai_speed" | "set_jai_accent" => Some("Is this better, Sir?".into()),
                // Mute, media keys and volume steps speak for themselves.
                _ => None,
            },
            "get_system_status" => Some(spoken_reading(&self.inner.tools.monitor.latest(), args["reading"].as_str())),
            "configure_interface" => {
                Some(crate::interface::spoken_ack(args, &self.inner.config.read(|c| c.interface.clone())))
            }
            "control_orb_mode" if args["action"] == "status" => Some(out.to_string()),
            "control_orb_mode" => Some(crate::interface::orb_mode_ack(args, &self.inner.config.read(|c| c.interface.clone()))),
            "control_audio_mixer" => {
                let line = crate::audio_mixer::ack(args, out);
                (!line.is_empty()).then_some(line)
            }
            "set_listening_mode" => Some(if out.starts_with("Listening mode: HANDS-FREE") {
                "Hands-free mode, Sir. I'm listening; background chatter stays background.".into()
            } else if out.starts_with("Listening mode: WHEN SPOKEN TO") {
                "Understood, Sir. I'll answer whenever I'm spoken to, name or no name.".into()
            } else if out.starts_with("Listening mode: WAKE-WORD") {
                "Understood, Sir. I'll only respond when my name is in the sentence.".into()
            } else {
                out.to_string()
            }),
            "shutdown_jai" => Some(sign_off()),
            "control_jai_lifecycle" => Some(
                match action {
                    "restart_jai" => "Very good, Sir. Restarting now; I'll be right back.",
                    "mute_tts" => "Understood, Sir. My voice is off; I'll answer in writing.",
                    "unmute_tts" => "My voice is back, Sir.",
                    "sleep_mode" => "Going to sleep, Sir.",
                    "wake_up" => "I'm awake, Sir.",
                    _ => return Some(sign_off()),
                }
                .to_string(),
            ),
            "set_response_modality" => Some(modality::acknowledgement(&self.inner.tools.modality.get())),
            // "Bring back my windows": what came back, by name.
            "spawn_native_window" if args.get("restore").is_some_and(|r| !r.is_null()) => Some(if out.starts_with("Brought back") {
                format!("There you are, Sir. {}", first_sentence(out))
            } else {
                "There is nothing to bring back, Sir. No window or widget of mine was open recently.".into()
            }),
            "spawn_native_window" => Some(self.next_ack(&["Right away, Sir. It's in a new window.", "There you are, Sir. A separate window, as requested."])),
            "create_or_update_widget" if args.get("keep_at_start").is_some_and(|k| k.is_boolean()) && args.get("type").is_none() => Some(if args["keep_at_start"] == true {
                "Very good, Sir. It will be there when I start again.".into()
            } else {
                "Understood, Sir. It stays away when I start.".into()
            }),
            "create_or_update_widget" if args["mode"] == "stopwatch" => Some("Stopwatch running, Sir.".into()),
            "create_or_update_widget" if args["type"] == "CountdownOrStopwatch" => Some(format!("Timer set, Sir. {} on the clock.", on_the_clock(args["duration_secs"].as_f64().unwrap_or(60.0).round() as i64))),
            // "Stop the stopwatch": where it stands, which is why he stopped it.
            "create_or_update_widget" if args["pause"] == true || args["add_seconds"].is_number() || args["set_seconds"].is_number() => {
                let clock = out.split('\'').nth(1).and_then(|id| self.inner.tools.widgets.widget(id)).and_then(|w| crate::widgets::timer_state(&w.kind, crate::widgets::now_ms()));
                Some(match clock {
                    Some((_, Some(_))) if args["set_seconds"].is_number() => format!("{} on the timer now, Sir.", on_the_clock(args["set_seconds"].as_f64().unwrap_or_default().round() as i64)),
                    Some((_, Some(left))) if args["pause"] != true => format!("{} on the timer now, Sir.", crate::reminders::spoken_duration((left + 500) / 1000)),
                    Some((_, Some(left))) => format!("Paused, Sir. {} left.", crate::reminders::spoken_duration(left / 1000)),
                    Some((elapsed, None)) => format!("Stopped at {}, Sir.", crate::reminders::spoken_duration(elapsed / 1000)),
                    None => "Paused, Sir.".into(),
                })
            }
            "create_or_update_widget" if args["reset"] == true && args["start"] == true => Some("Started over, Sir.".into()),
            "create_or_update_widget" if args["reset"] == true => Some("Back to zero, Sir.".into()),
            "create_or_update_widget" if args["start"] == true => Some("Running again, Sir.".into()),
            "create_or_update_widget" if args.get("add_items").is_some() => Some("It's on the list, Sir.".into()),
            "create_or_update_widget" if args.get("check_item").is_some() => Some("Ticked off, Sir.".into()),
            "create_or_update_widget" if args.get("uncheck_item").is_some() => Some("Back on the list, Sir.".into()),
            "create_or_update_widget" if args.get("remove_item").is_some() => Some("Off the list, Sir.".into()),
            "create_or_update_widget" if args["type"] == "Checklist" => Some("Your list is on the panel, Sir.".into()),
            "create_or_update_widget" if args["type"] == "MarkdownNoteCard" => Some("Noted, Sir. It's on your panel.".into()),
            "create_or_update_widget" => Some("Done, Sir. It's on your widgets panel.".into()),
            "remove_widget" if out == "Removed all 0 widgets." => Some("There are no widgets on the panel, Sir.".into()),
            "remove_widget" if args["id"] == "all" => Some("Done, Sir. The panel is clear.".into()),
            "remove_widget" if args["id"] == "all timers" => Some("No timer is running any more, Sir.".into()),
            "remove_widget" => Some("Done, Sir. It's gone.".into()),
            // "- name (title): what it does [used 3x]": the names.
            "list_skills" if out.starts_with("- ") => {
                let names: Vec<String> = out.lines().filter_map(|l| l.strip_prefix("- ")).map(|l| l.split(" (").next().unwrap_or(l).to_string()).collect();
                Some(format!("Your skills are {}, Sir.", crate::briefing::join_and(&names)))
            }
            "list_skills" => Some("I haven't learned any skills yet, Sir.".into()),
            "control_popups" => Some(self.next_ack(&["Done, Sir.", "Very good, Sir."])),
            "run_forged_tool" => Some(self.next_ack(&["Consider it done, Sir.", "Done, Sir."])),
            "close_all_secondary_windows" if out.starts_with("Closed 0 ") => Some(crate::intent_engine::NO_WINDOWS_REPLY.into()),
            "close_all_secondary_windows" => Some(crate::intent_engine::WINDOWS_CLOSED_REPLY.into()),
            "close_native_window" if out.starts_with("Closed ") && !out.starts_with("Closed 1 ") => Some("Done, Sir. All my windows are closed.".into()),
            "close_native_window" => Some("Done, Sir. The window is closed.".into()),
            // (Not its coordinates read aloud.)
            "manage_location_settings" if action == "set_home" && out.starts_with("Home set to ") => Some(format!("Noted, Sir: {} is home.", args["address"].as_str().unwrap_or("that"))),
            "reminders" => Some(out.rsplit_once("\nSpoken: ").map_or_else(|| self.reminder_ack(args), |(_, s)| s.trim().to_string())),
            // The briefing is its own reply.
            "daily_briefing" | "run_executive_briefing" => Some(outcome.output.clone()),
            "focus_mode" if action == "stop" => Some("Focus mode disengaged, Sir. Welcome back.".into()),
            "focus_mode" => Some(format!(
                "Focus mode engaged, Sir. {} minutes; I'll keep quiet unless it's urgent.",
                args["minutes"].as_f64().unwrap_or(25.0).round()
            )),
            "clipboard" => Some("Copied to your clipboard, Sir.".into()),
            "network_status" => Some(crate::diagnostics::spoken_network(&outcome.output)),
            "top_processes" if args["app_name"].is_string() => Some(outcome.output.clone()),
            "top_processes" => Some(crate::diagnostics::spoken_from_report(&outcome.output)),
            "find_files" if args["open"] == true => {
                let file = outcome.output.trim_start_matches("Opened ").split(" (modified").next().unwrap_or("").rsplit(['\\', '/']).next().unwrap_or("it");
                Some(format!("Opening {file}, Sir."))
            }
            "send_whatsapp_message" | "reply_to_last_whatsapp" | "teleport_content" if out.contains("Prepared a WhatsApp message to ") => {
                let rest = out.split("Prepared a WhatsApp message to ").nth(1).unwrap_or("");
                let who = rest.split([':', '(']).next().unwrap_or("them").trim();
                let text = rest.split('"').nth(1).unwrap_or("");
                let more = if args["then"].is_string() { " The rest comes after that." } else { "" };
                Some(format!("Ready to send to {who}: \"{text}\".{more} Shall I send it, Sir?"))
            }
            "send_whatsapp_message" | "reply_to_last_whatsapp" if out.contains("Sent ") => {
                // (Whom it went to, as they are saved: "write mom …" → "Sent to Mama, Sir.")
                let who = out.split("Sent to ").nth(1).and_then(|rest| rest.split(':').next()).or(args["recipient_name_or_phone"].as_str()).filter(|w| !w.is_empty()).unwrap_or("them");
                Some(if tool == "reply_to_last_whatsapp" { "Reply sent, Sir.".into() } else { format!("Sent to {who}, Sir.") })
            }
            "send_whatsapp_message" | "reply_to_last_whatsapp" => Some(format!("{}, Sir.", first_sentence(out).trim_end_matches('.').split(" (").next().unwrap_or("Done"))),
            // Spatial workspace and VRAM guard: confirmed without a second language round (a
            // "clear the GPU" must not load the model again just to say so).
            "manage_vram" | "control_spatial_window" => Some(first_sentence(out)),
            "manage_spatial_scene" if matches!(action, "load" | "save" | "delete" | "recall" | "engage" | "apply") => Some(format!("Right away, Sir. {}", first_sentence(out))),
            "spawn_multi_window_workspace" | "spawn_topic_knowledge_workspace" => Some(out.rsplit_once("\nSpoken: ").map(|(_, s)| s.trim().to_string()).unwrap_or_else(|| first_sentence(out))),
            "manage_deep_research" if action != "status" => Some(out.rsplit_once("\nSpoken: ").map(|(_, s)| s.trim().to_string()).unwrap_or_else(|| first_sentence(out))),
            "teleport_content" => Some(format!("Done, Sir. {}", first_sentence(out.split(": ").last().unwrap_or(out)))),
            "manage_voice_macro" if action == "run" => {
                let name = out.split('\'').nth(1).unwrap_or("that");
                Some(format!("Running your {name} routine, Sir."))
            }
            "manage_voice_macro" => Some(first_sentence(out)),
            "adjust_simulation" => {
                let changes = out.split_once(": ").map(|(_, r)| r.split(". ").next().unwrap_or(r)).unwrap_or("");
                Some(if changes.is_empty() || (action != "set" && !action.is_empty()) {
                    first_sentence(out)
                } else {
                    // ("A to 2" would be another letter than the formula's.)
                    let changes = if changes.chars().nth(1).is_some_and(char::is_alphabetic) { crate::kit_voice::capitalised(changes) } else { changes.to_string() };
                    format!("Done, Sir. {}.", changes.replace(" → ", " to ").trim_end_matches('.'))
                })
            }
            "configure_productivity_service" if out.contains("\nSpoken: ") => out.rsplit_once("\nSpoken: ").map(|(_, s)| s.trim().to_string()),
            "show_mobile_satellite_instructions" => Some(out.rsplit_once("\nSpoken: ").map(|(_, s)| s.trim().to_string()).unwrap_or_else(|| first_sentence(out))),
            "control_jai_interface" => Some(crate::interface::control_ack(args, &self.inner.config.read(|c| c.interface.clone()))),
            "create_calendar_event" | "modify_or_delete_calendar_event" => Some(out.rsplit_once("\nSpoken: ").map(|(_, s)| s.trim().to_string()).unwrap_or_else(|| format!("Done, Sir. {}", first_sentence(out)))),
            "launch_interactive_simulation" => Some(format!("{}, in its own window, Sir.", args["title"].as_str().filter(|title| !title.is_empty()).unwrap_or("The simulation"))),
            "find_files" => {
                let count = outcome.output.split(' ').next().and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
                let best = outcome.output.lines().nth(1).and_then(|l| l.split(" (modified").next()).unwrap_or("");
                let (folder, file) = best.rsplit_once(['\\', '/']).unwrap_or(("", best));
                let folder = folder.rsplit(['\\', '/']).next().unwrap_or(folder);
                Some(if count == 1 {
                    format!("I found it, Sir: {file}, in {folder}. The path is in the chat.")
                } else {
                    format!("I found {count} matches, Sir. The best is {file}, in {folder}; the list is in the chat.")
                })
            }
            // (One order of several in a sentence was put off: its own line, "In one minute, Sir.")
            later if later == crate::later::TOOL => Some(out.rsplit_once("\nSpoken: ").map(|(_, s)| s.trim().to_string()).unwrap_or_else(|| first_sentence(out))),
            // (Its battery is what he asked for, and where a tap of his is left to do there, he has to know.)
            phone if phone == crate::phone_link::STATUS || phone == crate::phone_link::DO && out.contains("one tap") => Some(out.to_string()),
            _ => Some("Done, Sir.".into()),
        }
    }

    /// "Very good, Sir. I'll remind you in 10 minutes to check the oven."
    fn reminder_ack(&self, args: &Value) -> String {
        let now = chrono::Local::now();
        match args["action"].as_str().unwrap_or("set") {
            what @ ("list" | "next") => {
                let items = self.inner.tools.reminders.asked_for(args);
                let day = args["day"].as_str().map_or(String::new(), |day| format!(" for {}", crate::pim::parse_range(Some(day), now.date_naive()).label));
                if items.is_empty() {
                    return format!("You have no reminders{day}, Sir.");
                }
                if what == "next" {
                    return format!("Your next reminder, Sir: {} {}.", items[0].text.trim_end_matches('.'), crate::reminders::spoken_when(items[0].due(), now));
                }
                let parts: Vec<String> = items
                    .iter()
                    .take(4)
                    .map(|r| format!("{} {}", r.text.trim_end_matches('.'), crate::reminders::spoken_when(r.due(), now)))
                    .collect();
                format!("You have {} reminder{}{day}, Sir: {}.", items.len(), if items.len() == 1 { "" } else { "s" }, crate::briefing::join_and(&parts))
            }
            "recurring" => {
                let items: Vec<String> = self.inner.tools.reminders.list().iter().filter(|r| r.repeat != 0).map(|r| format!("{} {}", r.text.trim_end_matches('.'), crate::reminders::repeats(r.repeat))).collect();
                if items.is_empty() { "You have no recurring reminders, Sir.".into() } else { format!("You have {} recurring reminder{}, Sir: {}.", items.len(), if items.len() == 1 { "" } else { "s" }, crate::briefing::join_and(&items)) }
            }
            "cancel" => "Consider it cancelled, Sir.".into(),
            _ => {
                let due = args["due_ms"].as_i64().and_then(|ms| chrono::TimeZone::timestamp_millis_opt(&chrono::Local, ms).single());
                // ("Of": what a reminder "two days before Christmas" is about.)
                let what = args["of"].as_str().map_or_else(|| crate::reminders::addressed_to_sir(args["text"].as_str().unwrap_or("that").trim_end_matches('.')), str::to_string);
                // ("Don't let me forget the milk": of a thing.)
                let to = if crate::reminders::is_told(&what) { "that" } else if args["of"].is_string() || crate::reminders::is_thing(&what) { "of" } else { "to" };
                let repeats = due.and_then(|due| crate::reminders::code_of(&args["repeat"], due).map(|code| crate::reminders::repeats_at(code, due)));
                match due {
                    Some(_) if repeats.is_some() && args["text"] == "what time it is" => format!("Very good, Sir. I'll tell you the time {}.", repeats.unwrap_or_default()),
                    // ("Until he answers": he cannot see that.)
                    Some(_) if repeats.is_some() => format!("Very good, Sir. I'll remind you {} {to} {what}{}.", repeats.unwrap_or_default(), if args["open"] == true { ", until you stop me" } else { "" }),
                    Some(due) if due - now < chrono::Duration::hours(3) => {
                        format!("Very good, Sir. I'll remind you in {} {to} {}.", crate::reminders::spoken_in(due, now), what)
                    }
                    Some(due) => format!("Very good, Sir. I'll remind you {} {to} {}.", crate::reminders::spoken_when(due, now), what),
                    None => format!("Noted, Sir. I'll remind you {to} {what}."),
                }
            }
        }
    }

    /// Asks the router which order of his a sentence is (`examples`). `Some`: its calls, as a
    /// round of the model's. `None`: no order (small talk, a question, nothing he knows is near
    /// it), no answer from the engine in time, or Sir went on talking.
    async fn route(&self, request: &str, tools: &[Value], history_mark: usize, st: &TurnState<'_>) -> Option<Round> {
        let mut brief = crate::examples::brief(request, tools);
        let standalone = brief.worth_routing(request);
        // "And for the following week?" can be too short to match any one tool.
        // Restrict the continuation to the same read, even if the model invents a call.
        let previous = if !standalone && self.inner.tools.caller.guest().is_none() && crate::examples::continues_read(request) {
            let prior = self.inner.history.lock().await.previous_read(history_mark);
            prior.filter(|(said, _, _)| self.inner.recent.lock().unwrap_or_else(|e| e.into_inner()).last()
                .is_some_and(|last| last.at.elapsed() < Duration::from_secs(180) && last.request == said.trim()))
        } else { None };
        let subject = previous.as_ref().map(|(_, name, _)| name.as_str());
        if let Some((said, name, args)) = &previous {
            let def = tools.iter().find(|d| d["function"]["name"] == name.as_str())?;
            if said.len() > 200 || args.to_string().len() > 240 { return None; }
            brief.tools = vec![name.clone()];
            brief.message = format!("TOOLS\n{}\n\nEXAMPLES\nSir: {said:?}\nCall: {name} {args}\n\nNOW\nSir: {request}", crate::tools::signature(def));
        } else if !standalone {
            debug!("[ROUTER] '{}' is no order (the nearest is {:.2} near, a tool {:.2} likely): the conversation's", crate::crash_guard::clip(request, 60), brief.best, brief.likely);
            return None;
        }
        let sent = Instant::now();
        let body = Self::router_request(&brief.message, &brief.tools);
        let answer = tokio::select! {
            _ = st.req.cancel.cancelled() => return None,
            r = self.inner.llm.post(&self.inner.client, &body, Some(Duration::from_secs(45))) => r,
        };
        let answer: Value = match answer {
            Ok(resp) if resp.status().is_success() => resp.json().await.unwrap_or_default(),
            Ok(resp) => {
                warn!("[ROUTER] The engine returned HTTP {}", resp.status());
                return None;
            }
            Err(e) => {
                warn!("[ROUTER] No answer from the engine: {e}");
                return None;
            }
        };
        let said = answer["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string();
        let mut known: Vec<String> = tools.iter().filter_map(|t| t["function"]["name"].as_str().map(String::from)).collect();
        known.extend(brief.tools);
        let calls: Vec<(String, Value)> = crate::examples::calls(&said, &known).into_iter()
            .filter_map(|call| crate::examples::fitted_after(previous.as_ref().map_or("", |(before, ..)| before), request, call, tools))
            .filter(|(name, args)| subject.is_none_or(|prior| name == prior && crate::hyper_cortex::is_read_only(name, args)))
            .collect();
        let written = said.replace('\n', " | ");
        info!(
            "[ROUTER] '{}' (nearest {:.2}) → {} in {} ms (prompt {} tok, {} generated)",
            crate::crash_guard::clip(request, 60),
            brief.best,
            if calls.is_empty() { "none" } else { crate::crash_guard::clip(&written, 200) },
            sent.elapsed().as_millis(),
            answer["timings"]["prompt_n"].as_u64().unwrap_or(0),
            answer["timings"]["predicted_n"].as_u64().unwrap_or(0)
        );
        (!calls.is_empty()).then(|| Round { content: String::new(), tool_calls: calls.into_iter().map(|(name, args)| json!({ "function": { "name": name, "arguments": args } })).collect() })
    }

    /// What he says after a call the router found, when the call's own line will do: the one
    /// the fast path says for it (shown, spoken). `None`: the conversation puts what it
    /// returned into words (a read, a failure).
    fn own_line(&self, name: &str, args: &Value, outcome: &ToolOutcome, request: &str) -> Option<(String, String)> {
        if let Some(reply) = self.visible_reply(name, args, outcome) {
            return Some(reply);
        }
        let reads_itself = ((name == "show_mobile_satellite_instructions" || name == "list_jai_features" || name == "open_jai_view") && outcome.success)
            || crate::features::is_tool(name)
            || crate::hud_board::is_tool(name)
            || crate::venue_guide::is_tool(name)
            || speaks_for_itself(name);
        if reads_itself {
            let (display, spoken) = self.read_verbatim(name, &outcome.output);
            return (!spoken.trim().is_empty()).then_some((display, spoken));
        }
        if !outcome.success || tools::only_looks(name, args) {
            return None;
        }
        // A protocol started: its one line, or none when he switched it off (never the model's
        // account of its steps).
        if matches!(name, "manage_stark_protocol" | "protocols") && crate::protocols::runs(args) && !outcome.output.lines().any(|l| l.starts_with("FAIL ")) {
            let line = self.activating(name, args).unwrap_or_default();
            return Some((line.clone(), line));
        }
        let line = self.acknowledge(name, args, outcome)?;
        let line = self.vary(if self.inner.tools.config.read(|c| c.interface.brief_confirmations) { brief_ack(&line, request) } else { line });
        Some((line.clone(), line))
    }

    /// What no rule read. First the router: which order of his it is, when it is one; its
    /// calls are carried out as the model's own always were, every check included. Then the
    /// conversation: it answers, or puts into words what a call returned. Returns (model used,
    /// interrupted).
    async fn llm_loop(&self, cfg: &JaiConfig, request: &str, history_mark: usize, st: &mut TurnState<'_>) -> (String, bool) {
        crate::mind_activity::chain(&["brain.rs", "examples.rs", "runtime.rs"]);
        // A story, a poem, a speech: the whole piece, by the writer's own prompt and with nothing
        // from before in view.
        let piece = intents::makes_up(request);
        let gear = if piece { crate::intent_engine::ReasoningGear::Deep } else { crate::intent_engine::reasoning_gear(request) };
        info!("[GEAR] {gear:?} for '{}'", crate::crash_guard::clip(request, 60));
        let mut model = self.inner.llm.answers_with();
        if let Err(status) = self.inner.llm.wait_ready(COLD_START_WINDOW).await {
            warn!("[LLM] Language engine not ready: {}", status.detail);
            let _ = st.events.send(BrainEvent::Error { error: format!("Language engine: {}", status.detail) });
            st.alert = true;
            if status.phase == Phase::Unavailable && crate::llm_reboot::auto_recover() {
                // Never a dead end: the reboot runs without the model (Sir's "reboot it" would
                // need the very model that is down).
                st.say(&format!("Sir, my local language engine reported: {}. Attempting automatic recovery.", status.detail));
            } else {
                st.say(if status.phase == Phase::Installing && !crate::platform::may_fetch() {
                    "For that I need my language model, Sir, and it is not on this phone yet. It comes over the Wi-Fi at home."
                } else if status.phase == Phase::Installing {
                    "Forgive me, Sir, I'm still installing my language model. It will be ready shortly."
                } else {
                    "Forgive me, Sir, my language model is unavailable at the moment."
                });
            }
            return (model, false);
        }
        // A bare yes is an answer only to a question of his: to nothing asked, whatever the model
        // does with it is a guess and asked about first (2026-11-16: "Yes, sir." after "There
        // are no secondary windows open" closed Firefox).
        let yes_to_his_question = intents::is_affirmation(request) && self.last_reply().await.is_some_and(|r| r.trim_end().ends_with('?'));
        let system = if piece { WRITER.to_string() } else { Self::system_prompt(cfg) };
        // (Never sent to the model: for the router's tool lines, and to know a call by its name.)
        let tools = self.inner.tools.definitions();
        let mut announced_slow = false;
        // A new, self-contained request is answered on its own: no earlier turns, no summary of
        // them and no carried-over working memory in the prompt (old actions such as a widget's
        // opacity can never bleed into it). A follow-up sees the last two exchanges.
        let whole = st.whole.take().filter(|_| !piece);
        let request = whole.as_deref().unwrap_or(request);
        let isolate = piece || whole.is_some() || crate::intent_engine::isolate_turn(request);
        if st.last_tool.is_none() && self.inner.tools.caller.guest().is_none() && crate::situations::indirect(request) {
            let earlier = if isolate { None } else { self.previous_request(history_mark).await };
            let offer = tokio::select! {
                _ = st.req.cancel.cancelled() => return (model, true),
                offer = crate::situations::suggest(&self.inner.llm, request, earlier.as_deref()) => offer,
            };
            if let Some(offer) = offer {
                crate::ask_first::hold(request, offer.tool, &offer.args, &offer.question);
                st.say(&offer.question);
                self.inner.history.lock().await.push(json!({"role":"assistant","content":offer.question}));
                return (model, st.req.cancel.is_cancelled());
            }
        }
        if isolate {
            info!("[GROUND] New request: answered on its own, without earlier turns");
        }
        // The router, unless something was fetched for this turn already (the model then only
        // has to put it into words).
        // (Nor for a question about the world: shown one, it looked at the weather for "why is the
        // sky blue?" and into the mail for "who wrote Faust?", 2026-12-25.)
        // (Nor for a sum told as a story, whose words are about games, trains and money.)
        let mut routed = if st.last_tool.is_none() && !piece && !intents::asks_of_the_world(request) && !intents::no_order(request) { self.route(request, &tools, history_mark, st).await } else { None };
        if st.req.cancel.is_cancelled() {
            return (model, true);
        }
        crate::how_i_work::decided(if routed.is_some() { crate::how_i_work::Mind::Orders } else { crate::how_i_work::Mind::Talk });
        // An order nothing carried out: the conversation is told so, in that round's copy of
        // Sir's message only (a model given no tools says it is done).
        const NOTHING_DONE: &str = "(Nothing was done for this: tell Sir in one sentence that you cannot do it.)";
        let undone = routed.is_none() && st.last_tool.is_none() && !piece && crate::examples::asks_a_deed(request);
        // An order no tool of his carries out goes to his workshop on Sir's yes, whose coding
        // model does it step by step and asks before each change (`workshop`).
        // (Sir's orders alone: his next yes would start what somebody else asked for.)
        if undone && self.inner.tools.caller.is_sir() && !crate::platform::hands_off() && !crate::live_self_tester::dry() && crate::workshop::takes(cfg) {
            info!("[WORKSHOP] No tool for '{}': offered to the workshop", crate::crash_guard::clip(request, 80));
            st.say(&crate::workshop::hand_over(request));
            return (model, false);
        }
        // Built once per turn so every round re-uses the same prompt (and the engine's cache).
        let earlier = (!isolate).then(|| self.inner.summary.lock().unwrap_or_else(|e| e.into_inner()).clone());
        let mut live = crate::context::build(&self.inner.tools, request, earlier, !isolate).await;
        // What Sir heard in the last replies (per turn, so the cached prompt prefix stays intact).
        let block = if st.gate.allows_repeats() || isolate { None } else { self.inner.recent.lock().unwrap_or_else(|e| e.into_inner()).do_not_repeat_block() };
        if let Some(block) = block {
            live.push('\n');
            live.push_str(&block);
        }

        let mut round = 0;
        let mut retried = false;
        let mut empty_retried = false;
        // A parroted answer (and every new request) is asked with only this turn in view.
        let mut clean = isolate;
        let mut german_retries = 0;
        while round < MAX_TOOL_ROUNDS {
            let from_router = routed.is_some();
            let result = match routed.take() {
                Some(calls) => Ok(calls),
                None => {
                    let mut messages = vec![json!({ "role": "system", "content": system })];
                    let history = self.history_for(cfg).await;
                    // Clean: Sir's newest message and what this turn's tools returned — nothing older.
                    // Otherwise the last `MAX_EXCHANGES` exchanges before it.
                    let from = crate::intent_engine::history_start(&history, clean);
                    messages.extend(Self::as_conversation(&history[from..]));
                    if let (Some(whole), Some(asked)) = (&whole, messages.iter_mut().rev().find(|m| m["role"] == "user")) {
                        asked["content"] = json!(whole);
                    }
                    with_live_context(&mut messages, &live);
                    if undone && st.last_tool.is_none() {
                        with_live_context(&mut messages, NOTHING_DONE);
                    }
                    // A small model mirrors the language of the last words it reads (2026-11-09 lab: Qwen3.5
                    // 4B answered German questions in German through both retries). When Sir spoke German
                    // without asking for German, his message ends with the reply language, in this round's
                    // copy only: never stored in the history, where a note teaches the model to write notes.
                    // German in what this turn's tools returned (a song title, a timetable, a message)
                    // pulls a small model into German just the same: the line stands then too.
                    let german_in_view = looks_german(request) || history[from..].iter().rev().take_while(|m| m["role"] != "user").any(|m| m["role"] == "tool" && m["content"].as_str().is_some_and(looks_german));
                    if !st.german_ok && german_in_view {
                        if let Some(m) = messages.iter_mut().rev().find(|m| m["role"] == "user") {
                            if let Some(content) = m["content"].as_str() {
                                // (2026-12-02 lab: "Answer in English." alone drew remarks on the language.)
                                m["content"] = json!(format!("{content}\n\nAnswer in English, in English words only."));
                            }
                        }
                    }
                    st.begin_round();
                    self.stream_round(cfg, &mut model, messages, &tools, gear, st).await
                }
            };
            match result {
                Ok(r) if st.abort.is_some() => {
                    // Cut off before Sir heard any of it: ask again (bounded, never a loop).
                    match st.abort.take() {
                        Some(Abort::German) => {
                            german_retries += 1;
                            if german_retries >= 2 {
                                // A second German draft: one last clean try, then let it through.
                                clean = true;
                                st.german_ok = true;
                            }
                            live.push_str("\nYour last draft was in German. Answer in British English only, without mentioning the language.");
                        }
                        Some(Abort::Parrot) => {
                            clean = true;
                            st.parrot_check = false;
                            live.push_str("\nYour last draft only repeated your previous answer. Answer Sir's newest message on its own words, with something new.");
                        }
                        None => {}
                    }
                    debug!("[LLM] Discarded draft ({} chars, {} tool call(s)); asking again", r.content.len(), r.tool_calls.len());
                }
                Ok(r) if r.tool_calls.is_empty()
                    && st.parrot_check
                    && !st.gate.released_any()
                    && !st.gate.stripped().is_empty()
                    && st.raw.split_whitespace().count() >= 8 =>
                {
                    // Every sentence was one Sir already heard: ask once more with a clean prompt
                    // before settling for a short "nothing new" line.
                    info!("[REPEAT] The whole draft repeated earlier answers; asking again with a clean prompt");
                    clean = true;
                    st.parrot_check = false;
                    live.push_str("\nYour last draft only repeated earlier answers. Answer Sir's newest message on its own words, with something new.");
                    debug!("[LLM] Discarded repeated draft ({} chars)", r.content.len());
                }
                Ok(r) if r.tool_calls.is_empty() && r.content.trim().is_empty() && st.raw.trim().is_empty() && !st.acted && !empty_retried && !st.req.cancel.is_cancelled() => {
                    // The model wrote nothing (the screenshot turns): ask once more for a direct
                    // answer instead of ending in silence.
                    info!("[LLM] Empty reply; asking once more for a direct answer");
                    empty_retried = true;
                    clean = true;
                    live.push_str("\nYour last draft was empty. Answer Sir's newest message directly in one or two spoken sentences; if it asks for something you cannot do, say so plainly.");
                }
                Ok(r) => {
                    let mut hist = self.inner.history.lock().await;
                    if r.tool_calls.is_empty() {
                        if !r.content.trim().is_empty() {
                            hist.push(json!({ "role": "assistant", "content": r.content }));
                        }
                        drop(hist);
                        // Everything the model said was a repeat: a fresh, short line instead of silence.
                        if !st.gate.released_any() && !st.gate.stripped().is_empty() {
                            let line = self.fresh_line(st.gate.stripped());
                            st.say(&line);
                            self.inner.history.lock().await.push(json!({ "role": "assistant", "content": line }));
                        } else if !st.gate.released_any() && !st.req.cancel.is_cancelled() {
                            // The model fetched data and then said nothing: the result itself.
                            if let Some((tool, output)) = st.last_tool.clone() {
                                let (_, spoken) = self.read_verbatim(&tool, &output);
                                if !spoken.trim().is_empty() {
                                    warn!("[LLM] Empty answer after {tool}; reading its result");
                                    st.say(&spoken);
                                    self.inner.history.lock().await.push(json!({ "role": "assistant", "content": spoken }));
                                }
                            }
                        }
                        self.keep_word(request, st).await;
                        // Every sentence was a claim no tool backed: one honest line instead.
                        if !st.answered() && !st.grounding.dropped().is_empty() && !st.req.cancel.is_cancelled() {
                            let line = if st.acted { "Done, Sir." } else { crate::intent_engine::GROUNDED_FALLBACK };
                            st.say(line);
                            self.inner.history.lock().await.push(json!({ "role": "assistant", "content": line }));
                        }
                        let class = crate::intent_engine::classify(request);
                        if !crate::intent_engine::fulfilled(&class, st.grounding.tools_run()) {
                            info!("[GROUND] '{request}' ({class:?}) ended without a matching tool");
                            // An order nothing was done about: the one order of his own it surely
                            // was, carried out when all it does is open or show something (Sir,
                            // 2026-11-22: "guess more"); else the closest are offered.
                            let meant = (!st.acted && !crate::live_self_tester::dry() && !st.req.cancel.is_cancelled())
                                .then(|| crate::did_you_mean::guess(request))
                                .flatten()
                                .and_then(|g| match fast_as_said(&g.order) {
                                    Some(Fast::Intent(meant)) => Some((g.order, meant)),
                                    _ => None,
                                });
                            if let Some((order, meant)) = meant {
                                info!("[MEANT] '{request}' taken as '{order}' after the model did nothing");
                                st.say(&format!("I took that as \"{order}\", Sir."));
                                Box::pin(self.fast_path(meant, &order, st)).await;
                                return (model, st.req.cancel.is_cancelled());
                            }
                            if crate::did_you_mean::current().is_none() {
                                crate::did_you_mean::offer_for(request);
                            }
                        }
                        // "Shall I open the drive space window?": Sir's "yes" will do it.
                        if let Some((name, args)) = intents::offered_action(&st.spoken).filter(|_| !st.last_tool.as_ref().is_some_and(|(tool, _)| others_speak(tool))) {
                            info!("[OFFER] Remembering the offer {name} {args}");
                            self.inner.tools.focus.note_offer(crate::focus::PendingOffer { tool: name.to_string(), args, terminate: None });
                        }
                        return (model, st.req.cancel.is_cancelled());
                    }
                    let acted_before = st.acted;
                    if !st.begin_action() {
                        return (model, true);
                    }
                    hist.push(json!({ "role": "assistant", "content": r.content, "tool_calls": r.tool_calls }));
                    drop(hist);
                    st.flush();
                    let mut calls: Vec<(String, Value)> = Vec::with_capacity(r.tool_calls.len());
                    for call in &r.tool_calls {
                        let name = call["function"]["name"].as_str().unwrap_or("").to_string();
                        let args = self.prepare_args(&name, call["function"]["arguments"].clone()).await;
                        if tools::is_slow(&name) && st.spoken.trim().is_empty() && !announced_slow {
                            announced_slow = true;
                            let line = if name == "web_search" {
                                self.next_ack(&["Let me check, Sir.", "One moment, Sir, I'll look that up.", "Checking now, Sir."])
                            } else {
                                self.next_ack(&["One moment, Sir.", "Working on it, Sir."])
                            };
                            st.filler(&line);
                        }
                        calls.push((name, args));
                    }
                    // A plain question only reads: "should I close Firefox?" gets an answer, and
                    // whatever else the model reaches for is left undone (and it is told so).
                    let only_asked = intents::only_asks(request);
                    let held_back = |name: &str, args: &Value| only_asked && !tools::only_looks(name, args);
                    // A new name or form of address the model wants to store from Sir's voice
                    // waits for his yes, like the memory command's (`identity_gate`).
                    let spoken = st.req.source == InputSource::Voice;
                    let unconfirmed = |name: &str, args: &Value| spoken && name == "remember_fact" && crate::memory::is_identity_key(args["key"].as_str().unwrap_or(""));
                    // A look for the interface the sentence never asked for: "make the helmet
                    // yellow" names a thing (2026-11-09: the model recoloured the whole HUD and
                    // said the helmet was yellow).
                    let painted = crate::model3d::painted_thing(request);
                    let not_his = |name: &str, args: &Value| {
                        const LOOK: &[&str] = &["theme", "preset", "style", "accent_color", "accent_colour", "accent", "color", "colour", "highlight_color", "hud_palette"];
                        painted.is_some() && name == "configure_interface" && LOOK.iter().any(|k| args.get(*k).is_some_and(|v| !v.is_null()))
                    };
                    // A guess: a call that creates, deletes or switches something, for an order
                    // that holds none of that tool's own words (2026-11-13: "save that desk
                    // layout as standard" made a protocol called "no_think", "throw it on all
                    // monitors" stretched the board). He asks first; Sir's yes carries it out
                    // (`ask_first`). Typed orders are held to the same rule.
                    let guessed: Vec<Option<String>> = calls
                        .iter()
                        .map(|(name, args)| if held_back(name, args) || unconfirmed(name, args) || not_his(name, args) || yes_to_his_question { None } else { crate::ask_first::question(request, name, args) })
                        .collect();
                    let mut asked: Option<(String, Value, String)> = None;
                    let any_held = guessed.iter().any(Option::is_some) || calls.iter().any(|(name, args)| held_back(name, args) || unconfirmed(name, args) || not_his(name, args));
                    let all_held = calls.iter().zip(&guessed).all(|((name, args), guess)| guess.is_some() || held_back(name, args) || not_his(name, args));
                    let carried = calls.clone();
                    // Several reads in one round (timetable + mail + weather) run side by side;
                    // anything with an effect keeps its order. Every call goes through the cortex:
                    // a read started ahead is taken from memory, an obvious failure healed once.
                    let outcomes = if !any_held && crate::hyper_cortex::parallel_safe(&calls) {
                        tokio::select! {
                            _ = st.req.cancel.cancelled() => return (model, true),
                            all = crate::hyper_cortex::run_parallel(&self.inner.tools, calls) => all,
                        }
                    } else {
                        let mut done = Vec::with_capacity(calls.len());
                        for ((name, args), guess) in calls.iter().zip(&guessed) {
                            if let Some(question) = guess {
                                warn!("[ASK] '{request}' holds none of {name}'s own words: {name} {args} is held, and he asks first");
                                let mut held = tools::only_asked(name, args);
                                held.output = crate::ask_first::HELD.to_string();
                                done.push(held);
                                if asked.is_none() {
                                    asked = Some((name.clone(), args.clone(), question.clone()));
                                }
                                continue;
                            }
                            if held_back(name, args) {
                                warn!("[ASKED] '{request}' is a question: {name} {args} left undone");
                                done.push(tools::only_asked(name, args));
                                continue;
                            }
                            if not_his(name, args) {
                                let thing = painted.clone().unwrap_or_default();
                                warn!("[GROUND] '{request}' names the {thing}, not the interface: {name} {args} left undone");
                                let mut held = tools::only_asked(name, args);
                                held.output = format!("Not done: Sir's sentence is about the {thing}, not about your interface, and nothing on screen has a {thing} to paint. Tell him that in one sentence. Do not say it was done.");
                                done.push(held);
                                continue;
                            }
                            if unconfirmed(name, args) {
                                let mut held = tools::only_asked(name, args);

                                if !st.req.barge_in && st.req.link.heard().is_some_and(|h| h.confident()) {
                                    info!("[MEM] {name} {args} changes how Sir is addressed: held for his yes");
                                    self.inner.tools.focus.note_offer(crate::focus::PendingOffer { tool: name.clone(), args: args.clone(), terminate: None });
                                    held.output = IDENTITY_HELD.to_string();
                                } else {
                                    info!("[MEM] {name} {args} changes how Sir is addressed: not from an unsure transcript");
                                    held.output = IDENTITY_UNSURE.to_string();
                                }
                                done.push(held);
                                continue;
                            }
                            done.push(tokio::select! {
                                _ = st.req.cancel.cancelled() => return (model, true),
                                o = crate::hyper_cortex::finish(&self.inner.tools, name, args) => o,
                            });
                        }
                        done
                    };
                    // (Nothing happened: nothing backs a claim, and "Done, Sir" would be one.)
                    if all_held {
                        st.acted = acted_before;
                    }
                    for (outcome, call) in outcomes.iter().zip(&r.tool_calls) {
                        report(outcome, st.events);
                        if outcome.output != tools::ONLY_ASKED && outcome.output != crate::ask_first::HELD {
                            self.after_tool(outcome, st);
                        }
                        // Under the name the model called: its tool message must answer that call.
                        let called = call["function"]["name"].as_str().unwrap_or(outcome.tool.as_str());
                        self.inner.history.lock().await.push(tool_message(called, &outcome.output));
                    }
                    // He asks before the guess changes anything, and the turn ends on his
                    // question: Sir's answer is the next thing said. The orders he does know
                    // that are close to it stand beside the question.
                    if let Some((name, args, question)) = asked {
                        crate::ask_first::hold(request, &name, &args, &question);
                        if self.inner.tools.caller.is_sir() && crate::did_you_mean::current().is_none() {
                            crate::did_you_mean::offer_for(request);
                        }
                        st.say(&question);
                        self.inner.history.lock().await.push(json!({ "role": "assistant", "content": question }));
                        return (model, st.req.cancel.is_cancelled());
                    }
                    // An order the router found, carried out: he knows it from now on
                    // (`examples`), and when its own line will do (the one the fast path says
                    // for it) that is his answer: the model is not asked again.
                    if let ([(name, args)], [outcome], true) = (carried.as_slice(), outcomes.as_slice(), from_router && !any_held) {
                        if outcome.success && self.inner.tools.caller.is_sir() && crate::examples::sure(request) {
                            crate::examples::learn(request, name, args);
                        }
                        if let Some((display, spoken)) = self.own_line(name, args, outcome, request) {
                            if !display.is_empty() || !spoken.is_empty() {
                                st.say_display(&display, &spoken);
                                let line = if spoken.is_empty() { display } else { spoken };
                                self.inner.history.lock().await.push(json!({ "role": "assistant", "content": line }));
                            }
                            return (model, st.req.cancel.is_cancelled());
                        }
                    }
                    round += 1;
                }
                Err(BrainError::Cancelled) => {
                    if !st.spoken.trim().is_empty() {
                        self.inner
                            .history
                            .lock()
                            .await
                            .push(json!({ "role": "assistant", "content": format!("{} …", st.spoken.trim()) }));
                    }
                    return (model, true);
                }
                Err(BrainError::FirstTokenTimeout(secs)) => {
                    // Never a silent hang: the board (or an honest line) answers, and the model
                    // keeps warming up for the next question.
                    warn!("[LLM] '{model}' sent nothing within {secs} s (cold start?); answering without it");
                    let _ = st.events.send(BrainEvent::Error { error: format!("The language model did not answer within {secs} s.") });
                    st.alert = true;
                    st.say(&deterministic_fallback(request));
                    self.request_prime();
                    return (model, false);
                }
                Err(e @ (BrainError::Http(_) | BrainError::Status(500..=599, _))) if !retried && !st.first_token => {
                    retried = true;
                    warn!("[LLM] Transient engine error ({e}); retrying once");
                    tokio::time::sleep(Duration::from_millis(400)).await;
                }
                Err(e) => {
                    warn!("[LLM] Turn failed: {e}");
                    st.alert = true;
                    let _ = st.events.send(BrainEvent::Error { error: e.to_string() });
                    st.say(match e {
                        BrainError::Http(_) => "Forgive me, Sir, I can't reach my language model at the moment.",
                        _ => "My apologies, Sir. My language model returned an error.",
                    });
                    return (model, false);
                }
            }
        }
        st.say("I've done what I can for now, Sir.");
        (model, false)
    }

    /// Action over words: the model announced an action ("Opening your browser now, Sir.",
    /// "Powering down.") without calling a tool. The action Sir asked for is carried out anyway.
    async fn keep_word(&self, request: &str, st: &mut TurnState<'_>) {
        if st.acted || st.req.cancel.is_cancelled() || intents::only_asks(request) {
            return;
        }
        // Claims the grounding filter withheld still count: the action Sir asked for is done.
        let claimed = format!("{} {}", st.spoken, st.grounding.dropped().join(" "));
        let Some((name, args)) = intents::claimed_action(&claimed, request) else { return };
        if !st.begin_action() {
            return;
        }
        warn!("[ACT] The reply claimed '{name}' without calling it; executing it now");
        let outcome = self.inner.tools.execute(name, &args).await;
        report(&outcome, st.events);
        self.after_tool(&outcome, st);
        let mut hist = self.inner.history.lock().await;
        hist.push(json!({ "role": "assistant", "content": "", "tool_calls": [{ "function": { "name": name, "arguments": args } }] }));
        hist.push(tool_message(name, &outcome.output));
        drop(hist);
        if !outcome.success {
            if let Some(line) = self.acknowledge(name, &args, &outcome) {
                st.say(&line);
            }
        }
    }

    /// One round of the conversation: the model's answer, streamed through the output filters
    /// to the chat and the voice. `tools`: every tool's schema, to know a call it wrote as text
    /// by its name (it is shown none).
    async fn stream_round(&self, cfg: &JaiConfig, model: &mut String, messages: Vec<Value>, tools: &[Value], gear: crate::intent_engine::ReasoningGear, st: &mut TurnState<'_>) -> Result<Round, BrainError> {
        use crate::intent_engine::{ReasoningGear, DEEP_TOKENS, REFLEX_TOKENS};
        // Reflex: a short budget. Deep: room for a full answer.
        let max_tokens = match gear {
            ReasoningGear::Reflex => REFLEX_TOKENS,
            ReasoningGear::Deep => DEEP_TOKENS.max(cfg.max_reply_tokens),
        };
        let piece = messages.first().is_some_and(|m| m["content"] == WRITER);
        let mut payload = Self::talk_request(cfg, messages, max_tokens);
        payload["stream"] = json!(true);
        payload["temperature"] = json!(crate::intent_engine::talk_temperature(&st.req.text));
        if piece {
            // (Beside the conversation, whose prompt stays read.)
            payload["id_slot"] = json!(crate::runtime::SLOT_SIDE);
        }
        let tokens = estimate_tokens(payload["messages"].to_string().len());
        if tokens + max_tokens.max(0) as usize > cfg.num_ctx as usize {
            warn!("[LLM] The prompt (≈ {tokens} tokens) overruns the model's window of {}", cfg.num_ctx);
        }
        let sent = Instant::now();
        let cancel = st.req.cancel.clone();
        // Until the engine's first piece arrives JAI waits quietly, at most `COLD_START_WINDOW`.
        let deadline = tokio::time::Instant::now() + COLD_START_WINDOW;
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(BrainError::Cancelled),
            _ = tokio::time::sleep_until(deadline) => return Err(BrainError::FirstTokenTimeout(COLD_START_WINDOW.as_secs())),
            r = self.inner.llm.post(&self.inner.client, &payload, None) => r?,
        };
        // (Whichever took it: the leading one may just have left.)
        *model = self.inner.llm.answers_with();
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(BrainError::Status(status.as_u16(), body.chars().take(300).collect()));
        }

        let mut stream = resp.bytes_stream();
        let mut line_buf: Vec<u8> = Vec::new();
        let mut think = ThinkFilter::default();
        let mut tags = ToolTagFilter::default();
        // "[get_calendar_schedule date_or_range=\"tomorrow\"]": a call written as text.
        let known: std::collections::HashSet<String> = tools.iter().filter_map(|t| t["function"]["name"].as_str().map(String::from)).collect();
        let mut pseudo = PseudoCallFilter::default();
        // A reply that opens with '{' may be a tool call written as JSON: held back, not spoken.
        let mut held: Option<String> = None;
        // A reply that opens with a lowercase identifier ("control_gui_aspect", "portun") is held
        // until it reads as a sentence; at the end `sanitize_jai_response` runs it as a tool,
        // drops it as a broken token, or releases it.
        let mut bare: Option<String> = None;
        let mut round = Round::default();
        // Everything the model wrote this round, before any filter (logged when nothing survives).
        let mut raw_reply = String::new();
        // Nothing streamed yet: the cold-start window still applies.
        let mut waiting = true;
        loop {
            let next = if waiting {
                tokio::select! {
                    _ = cancel.cancelled() => return Err(BrainError::Cancelled),
                    _ = tokio::time::sleep_until(deadline) => return Err(BrainError::FirstTokenTimeout(COLD_START_WINDOW.as_secs())),
                    n = stream.next() => n,
                }
            } else {
                tokio::select! {
                    _ = cancel.cancelled() => return Err(BrainError::Cancelled),
                    n = stream.next() => n,
                }
            };
            waiting = false;
            let Some(chunk) = next else { break };
            line_buf.extend_from_slice(&chunk?);
            while let Some(pos) = line_buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = line_buf.drain(..=pos).collect();
                // (Server-sent events: "data: {…}" a piece, then "data: [DONE]".)
                let Ok(v) = serde_json::from_slice::<Value>(line.strip_prefix(b"data: ").unwrap_or(&line)) else { continue };
                if let Some(err) = v["error"]["message"].as_str() {
                    return Err(BrainError::Status(500, err.to_string()));
                }
                if let Some(content) = v["choices"][0]["delta"]["content"].as_str() {
                    if raw_reply.len() < 2000 {
                        raw_reply.push_str(content);
                    }
                    let token = pseudo.push(&tags.push(&think.push(content)), &known);
                    let opening = held.is_none() && bare.is_none() && round.content.trim().is_empty() && st.raw.trim().is_empty();
                    if opening && opens_like_json_call(&token) {
                        held = Some(String::new());
                    } else if opening && opens_like_identifier(&token) {
                        bare = Some(String::new());
                    }
                    match (held.as_mut(), bare.as_mut()) {
                        (Some(h), _) => h.push_str(&token),
                        (None, Some(b)) => {
                            b.push_str(&token);
                            // A sentence after all ("sure thing, Sir"): it streams on.
                            if !could_be_bare_call(b) {
                                let text = bare.take().unwrap_or_default();
                                Self::emit_token(text, &mut round, st, sent, model);
                            }
                        }
                        (None, None) => Self::emit_token(token, &mut round, st, sent, model),
                    }
                }
                // (The last piece carries the engine's own timing.)
                if let Some(timings) = v.get("timings").filter(|t| t.is_object()) {
                    info!(
                        "[LLM] '{model}' done: {} tok read in {:.0} ms ({} from its cache), {} tok generated at {:.0} tok/s",
                        timings["prompt_n"].as_u64().unwrap_or(0),
                        timings["prompt_ms"].as_f64().unwrap_or(0.0),
                        timings["cache_n"].as_u64().unwrap_or(0),
                        timings["predicted_n"].as_u64().unwrap_or(0),
                        timings["predicted_per_second"].as_f64().unwrap_or(0.0)
                    );
                }
            }
            if st.abort.is_some() {
                // Dropping the response closes the connection: the engine stops generating.
                drop(stream);
                st.gate.discard_pending();
                return Ok(round);
            }
        }
        let rest = pseudo.push(&tags.finish(), &known) + &pseudo.finish();
        if !pseudo.captured.is_empty() {
            warn!("[LLM] Recovered {} tool call(s) written as bracketed text", pseudo.captured.len());
            round.tool_calls.append(&mut pseudo.captured);
        }
        match (held.as_mut(), bare.as_mut()) {
            (Some(h), _) => h.push_str(&rest),
            (None, Some(b)) => b.push_str(&rest),
            (None, None) => Self::emit_token(rest, &mut round, st, sent, model),
        }
        if let Some(b) = bare {
            match sanitize_jai_response(&b, tools) {
                ReplyVerdict::Clean => Self::emit_token(b, &mut round, st, sent, model),
                ReplyVerdict::ToolCall(call) => {
                    warn!("[LLM] The reply was a tool call written as text ('{}'); running it", b.trim());
                    round.tool_calls.push(call);
                }
                ReplyVerdict::Garbage => warn!("[LLM] Dropped a raw identifier / broken token as the reply: '{}'", b.trim()),
            }
        }
        // Tool calls the model wrote as text instead of calling them.
        for block in std::mem::take(&mut tags.captured) {
            let calls = text_tool_calls(&block);
            if !calls.is_empty() {
                warn!("[LLM] Recovered {} tool call(s) written as <tool_call> text", calls.len());
            }
            round.tool_calls.extend(calls);
        }
        if let Some(h) = held {
            let calls = text_tool_calls(&h);
            if calls.is_empty() {
                // Just a reply that started with a brace: say it after all, unless it is JSON
                // debris (never shown or spoken).
                if sanitize_jai_response(&h, tools) == ReplyVerdict::Clean {
                    Self::emit_token(h, &mut round, st, sent, model);
                } else {
                    warn!("[LLM] Dropped JSON debris as the reply: '{}'", crate::crash_guard::clip(h.trim(), 120));
                }
            } else {
                warn!("[LLM] Recovered {} tool call(s) written as JSON text", calls.len());
                round.tool_calls.extend(calls);
            }
        }
        // What the meta filter still held (an unterminated bracket is dropped), and a reply too
        // short for the language window ("Yes, Sir.").
        let meta_tail = st.meta.flush();
        let mut tail = st.persona.push(&meta_tail);
        tail.push_str(&st.persona.flush());
        let mut tail = st.grounding.push(&tail);
        tail.push_str(&st.grounding.flush());
        let mut tail = st.figures.push(&tail);
        tail.push_str(&st.figures.flush());
        Self::judge(tail, &mut round, st, true);
        if st.abort.is_some() {
            st.gate.discard_pending();
            return Ok(round);
        }
        // The last (unterminated) sentence of this round.
        let rest = st.gate.finish();
        Self::emit_released(rest, &mut round, st);
        // The same call reported twice (separate chunk and final message) runs once.
        let mut unique: Vec<Value> = Vec::new();
        for call in round.tool_calls.drain(..) {
            if !unique.contains(&call) {
                unique.push(call);
            }
        }
        round.tool_calls = unique;
        if round.content.trim().is_empty() && round.tool_calls.is_empty() && !raw_reply.trim().is_empty() {
            warn!("[LLM] Nothing of the reply survived the output filters: '{}'", crate::crash_guard::clip(raw_reply.trim(), 300).replace('\n', " | "));
        }
        Ok(round)
    }

    /// Streams one piece of the reply through the repetition gate to the chat and the voice.
    fn emit_token(token: String, round: &mut Round, st: &mut TurnState<'_>, sent: Instant, model: &str) {
        if token.is_empty() {
            return;
        }
        if !st.first_token {
            st.first_token = true;
            crate::how_i_work::first_word();
            let latency_ms = sent.elapsed().as_millis() as u64;
            let since_speech_ms = st.req.started.elapsed().as_millis() as u64;
            info!("[LLM] First token in {latency_ms} ms ({since_speech_ms} ms after end of speech) from '{model}'");
            let _ = st.events.send(BrainEvent::FirstToken { message_id: st.req.message_id.clone(), latency_ms, since_speech_ms, model: model.to_string() });
        }
        if st.abort.is_some() {
            return;
        }
        let clean = st.meta.push(&token);
        if let Some(mood) = st.meta.take_mood() {
            info!("[VOICE] He says it {}", crate::jai_voice_dsp::Mood::NAMED.iter().find(|(_, m)| *m == mood).map_or("plain", |(name, _)| *name));
            st.tts.set_mood(st.req.generation, mood);
        }
        let clean = st.persona.push(&clean);
        let clean = st.grounding.push(&clean);
        let clean = st.figures.push(&clean);
        Self::judge(clean, round, st, false);
    }

    /// Between the meta filter and the repetition gate: the language lock (the opening words are
    /// held until their language is known; a German opening is cut off and asked again) and the
    /// parrot check (a reply whose opening restates the previous answer, sentence for sentence,
    /// is cut off before Sir hears it). `last` = the end of the round.
    fn judge(text: String, round: &mut Round, st: &mut TurnState<'_>, last: bool) {
        if st.abort.is_some() {
            return;
        }
        st.raw.push_str(&text);
        let ready = match st.lang_hold.as_mut() {
            Some(hold) => {
                hold.push_str(&text);
                if !last && !opening_judgeable(hold) {
                    return;
                }
                let held = st.lang_hold.take().unwrap_or_default();
                if !st.german_ok && looks_german_reply(&held) {
                    info!("[LANG] The reply opened in German ('{}'); asking again in English", held.trim());
                    st.abort = Some(Abort::German);
                    return;
                }
                held
            }
            None => text,
        };
        if ready.is_empty() {
            return;
        }
        let released = st.gate.push(&ready);
        Self::emit_released(released, round, st);
        // A repeated courtesy opener alone ("Certainly, Sir.") is no parrot: judge eight words.
        if st.parrot_check && !st.gate.released_any() && !st.gate.stripped().is_empty() && st.raw.split_whitespace().count() >= 8 {
            if let Some(previous) = st.previous.as_deref() {
                let similarity = anti_repeat::prefix_similarity(&st.raw, previous);
                if similarity > anti_repeat::REPLY_SIMILARITY {
                    info!("[REPEAT] The reply restates the previous answer ({similarity:.2}); asking again with a clean prompt");
                    st.abort = Some(Abort::Parrot);
                }
            }
        }
    }

    /// Text the gate let through: spoken (clause by clause) and shown in the chat.
    fn emit_released(mut text: String, round: &mut Round, st: &mut TurnState<'_>) {
        if text.is_empty() {
            return;
        }
        // Keep a space between an already-spoken acknowledgement and the LLM text.
        if round.content.is_empty() && !st.spoken.is_empty() && !st.spoken.ends_with(char::is_whitespace) && !text.starts_with(char::is_whitespace) {
            text.insert(0, ' ');
        }
        round.content.push_str(&text);
        st.spoken.push_str(&text);
        let _ = st.events.send(BrainEvent::Token { message_id: st.req.message_id.clone(), token: text.clone() });
        let clauses = st.splitter.push(&text);
        st.speak_clauses(clauses);
    }

    /// Measures (first-token ms, total ms, reply, prompt tokens read) for `text` on the
    /// conversation's prompt, without touching history or audio. Used by `--selftest`.
    pub async fn probe(&self, text: &str) -> Result<(u64, u64, String, u64), String> {
        let cfg = self.inner.config.snapshot();
        let mut messages = vec![json!({ "role": "system", "content": Self::system_prompt(&cfg) })];
        messages.extend(Self::as_conversation(&self.history_for(&cfg).await));
        messages.push(json!({ "role": "user", "content": text }));
        let mut payload = Self::talk_request(&cfg, messages, cfg.max_reply_tokens);
        payload["stream"] = json!(true);
        let sent = Instant::now();
        let resp = self.inner.llm.post(&self.inner.client, &payload, None).await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {}", resp.status()));
        }
        let mut stream = resp.bytes_stream();
        let mut buf = Vec::new();
        let mut first = None;
        let mut reply = String::new();
        let mut prompt_tokens = 0;
        while let Some(chunk) = stream.next().await {
            buf.extend_from_slice(&chunk.map_err(|e| e.to_string())?);
            while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();
                let Ok(v) = serde_json::from_slice::<Value>(line.strip_prefix(b"data: ").unwrap_or(&line)) else { continue };
                let content = v["choices"][0]["delta"]["content"].as_str().unwrap_or("");
                if !content.is_empty() && first.is_none() {
                    first = Some(sent.elapsed().as_millis() as u64);
                }
                reply.push_str(content);
                if let Some(read) = v["timings"]["prompt_n"].as_u64() {
                    prompt_tokens = read;
                }
            }
        }
        Ok((first.unwrap_or(0), sent.elapsed().as_millis() as u64, reply, prompt_tokens))
    }

    /// Folds messages that scrolled out of the history window into a short rolling summary
    /// (shown in the live context), so JAI keeps the thread of a long conversation.
    async fn fold_into_summary(&self, dropped: Vec<Value>) {
        let excerpt: String = dropped
            .iter()
            .filter_map(|m| {
                let role = m["role"].as_str()?;
                let content = m["content"].as_str()?.trim();
                (matches!(role, "user" | "assistant") && !content.is_empty())
                    .then(|| format!("{}: {}", if role == "user" { "Sir" } else { "JAI" }, content.chars().take(400).collect::<String>()))
            })
            .collect::<Vec<_>>()
            .join("
");
        if excerpt.trim().is_empty() || self.inner.llm.wait_ready(Duration::from_secs(5)).await.is_err() {
            return;
        }
        let previous = self.inner.summary.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let prompt = format!(
            "Previous summary: {}

Older part of the conversation:
{excerpt}

Write the updated summary in at most three short English sentences: what Sir asked for, decisions, facts and open tasks. No preamble.",
            if previous.is_empty() { "(none)" } else { &previous }
        );
        if let Ok(text) = self.inner.llm.ask(json!([{ "role": "user", "content": prompt }]), false, 160, 0.2, Duration::from_secs(60)).await {
            if !text.is_empty() {
                info!("[LLM] Conversation summary updated ({} chars)", text.len());
                *self.inner.summary.lock().unwrap_or_else(|e| e.into_inner()) = text.chars().take(700).collect();
            }
        }
    }

    /// Explicit memory requests, handled deterministically: a small JSON-mode call turns the
    /// (German/English) sentence into an English key/value, JAI executes the tool itself and
    /// speaks the confirmation. Returns false when the request turned out not to be one.
    async fn memory_command(&self, text: &str, st: &mut TurnState<'_>) -> bool {
        if self.inner.llm.wait_ready(Duration::from_secs(30)).await.is_err() {
            return false; // llm_loop explains the situation
        }
        // (What he knows of Sir is not for anyone else's answer.)
        let memories = if self.inner.tools.caller.is_sir() { self.inner.tools.memory.list(60).unwrap_or_default() } else { Vec::new() };
        let known = memories.iter().map(|m| format!("- {}: {}", m.key, m.value)).collect::<Vec<_>>().join("\n");
        let system = format!(
            "You maintain J.A.I.'s long-term memory about Sir. Sir speaks German or English; everything you write is English.\n\
             Reply with ONLY a JSON object with the fields action (\"remember\", \"forget\" or \"none\"), key, value, category, importance, query, reply.\n\
             - key: short English snake_case; reuse an existing key to correct a fact, or to name the fact to forget.\n\
             - value: one short English sentence about Sir.\n\
             - category: preference, personal, project, schedule, system or general. importance: 1-10.\n\
             - query (forget only): English keywords of the memory to remove.\n\
             - reply: one short, dry British-English sentence confirming it to Sir.\n\
             Example: \"Merk dir, dass meine Schwester Anna heißt.\" -> \
             {{\"action\": \"remember\", \"key\": \"sister_name\", \"value\": \"Sir's sister is called Anna.\", \"category\": \"personal\", \
             \"importance\": 7, \"query\": \"\", \"reply\": \"Noted, Sir. Anna it is.\"}}\n\
             Example: \"Vergiss, dass ich Tee mag.\" -> \
             {{\"action\": \"forget\", \"key\": \"likes_tea\", \"value\": \"\", \"category\": \"\", \"importance\": 0, \"query\": \"tea\", \
             \"reply\": \"Consider it forgotten, Sir.\"}}\n\
             Existing memories:\n{known}"
        );
        let started = Instant::now();
        let request = self.inner.llm.ask(json!([{ "role": "system", "content": system }, { "role": "user", "content": text }]), true, 160, 0.1, Duration::from_secs(45));
        let answer = tokio::select! {
            _ = st.req.cancel.cancelled() => return true,
            r = request => match r {
                Ok(answer) => answer,
                Err(e) => {
                    warn!("[MEM] Memory extraction failed: {e}");
                    return false;
                }
            },
        };
        let parsed: Value = serde_json::from_str(&answer).unwrap_or_default();
        info!("[MEM] Memory command parsed in {} ms: {parsed}", started.elapsed().as_millis());
        let reply = parsed["reply"].as_str().filter(|r| !r.trim().is_empty()).map(str::to_string);
        if matches!(parsed["action"].as_str(), Some("remember" | "forget")) && !st.begin_action() {
            return true; // withdrawn: Sir is still talking
        }

        let outcome = match parsed["action"].as_str().unwrap_or("none") {
            "remember" if parsed["value"].as_str().is_some_and(|v| !v.trim().is_empty()) => {
                let args = json!({
                    "key": parsed["key"],
                    "value": parsed["value"],
                    "category": parsed["category"],
                    "importance": parsed["importance"],
                });
                // Who Sir is and how he is addressed: only from a sure ear, and spoken only once
                // he has said yes to it.
                if crate::memory::is_identity_key(parsed["key"].as_str().unwrap_or("")) || crate::memory::is_identity_change(text) {
                    if let Some(line) = self.identity_gate(text, &args, st) {
                        st.say(&line);
                        self.inner.history.lock().await.push(json!({ "role": "assistant", "content": line }));
                        return true;
                    }
                }
                self.inner.tools.execute("remember_fact", &args).await
            }
            "forget" => {
                let field = |name: &str| parsed[name].as_str().map(str::trim).filter(|s| !s.is_empty());
                // An existing key is exact; otherwise the keywords go through the fuzzy delete.
                let target = field("key")
                    .filter(|k| memories.iter().any(|m| m.key == *k))
                    .or_else(|| field("query"))
                    .unwrap_or(text);
                self.inner.tools.execute("delete_memory", &json!({ "id_or_key": target })).await
            }
            _ => return false,
        };
        self.record_tool(&outcome, st).await;
        let line = if outcome.success && outcome.tool == "delete_memory" {
            "Consider it forgotten, Sir.".to_string()
        } else if outcome.success {
            // The model's confirmation, in JAI's own voice ("Sir's …" becomes "your …").
            reply.map(|r| crate::persona::rewrite(&r)).filter(|r| r.split_whitespace().count() >= 2).unwrap_or_else(|| "Noted, Sir.".to_string())
        } else if outcome.output.contains("Several memories") {
            format!("I have several memories that could match, Sir. {}", first_sentence(outcome.output.trim_start_matches("Error: ")))
        } else if outcome.tool == "delete_memory" {
            "I have nothing like that in my memory, Sir.".to_string()
        } else {
            "I'm afraid I couldn't store that, Sir.".to_string()
        };
        st.say(&line);
        self.inner.history.lock().await.push(json!({ "role": "assistant", "content": line }));
        self.request_prime();
        true
    }

    /// A new name or form of address for Sir (`remember_fact` on an identity key). Typed, it is
    /// stored at once (None). Spoken, Whisper must have been sure of the words and Sir must not
    /// have been talking over JAI — else he is asked to say it again — and then it waits for
    /// his yes (a pending offer). 2026-11-08: "Call me Earth." (log-probability -0.57, language
    /// 0.50, spoken over JAI; Sir had said "close the Earth") became the user_title.
    fn identity_gate(&self, text: &str, args: &Value, st: &TurnState<'_>) -> Option<String> {
        if st.req.source != InputSource::Voice {
            return None;
        }
        let heard = st.req.link.heard();
        if st.req.barge_in || !heard.is_some_and(|h| h.confident()) {
            info!("[MEM] '{text}' would change how Sir is addressed; not stored from an unsure transcript ({heard:?}, spoken over JAI: {})", st.req.barge_in);
            return Some("I may have misheard that, Sir. If you'd like me to address you differently, please say it once more.".to_string());
        }
        self.inner.tools.focus.note_offer(crate::focus::PendingOffer { tool: "remember_fact".to_string(), args: args.clone(), terminate: None });
        info!("[MEM] '{text}' changes how Sir is addressed: waiting for his yes");
        Some(match crate::memory::identity_name(text) {
            Some(name) => format!("Shall I call you {name} from now on, Sir?"),
            None => "Shall I change how I address you, Sir?".to_string(),
        })
    }

    /// Explicit "create a skill …" requests: JSON-mode synthesis of a complete skill.
    /// Sir's request before this turn (the one a correction refers to).
    /// Sir's yes to his last reply's "Shall I build a tool for it?": the order it was about.
    async fn tool_wanted(&self, text: &str) -> Option<String> {
        if !intents::is_affirmation(text) {
            return None;
        }
        let hist = self.inner.history.lock().await;
        let mut older = hist.messages.iter().rev();
        let reply = older.find(|m| m["role"] == "assistant" && m["content"].as_str().is_some_and(|c| !c.trim().is_empty()))?;
        if !crate::tool_forge::offers_a_tool(reply["content"].as_str()?) {
            return None;
        }
        let asked = older.find(|m| m["role"] == "user")?["content"].as_str()?.trim().to_string();
        (!asked.is_empty()).then_some(asked)
    }

    /// Sir's last message before `before`, and what he was answered.
    async fn last_exchange(&self, before: usize) -> Option<(String, String)> {
        let hist = self.inner.history.lock().await;
        let said = &hist.messages[..before.min(hist.messages.len())];
        let at = said.iter().rposition(|m| m["role"] == "user")?;
        let text = |m: &Value| m["content"].as_str().unwrap_or("").trim().to_string();
        let answer = said[at..].iter().rev().filter(|m| m["role"] == "assistant").map(text).find(|t| !t.is_empty()).unwrap_or_default();
        Some((text(&said[at]), answer)).filter(|(asked, _)| !asked.is_empty())
    }

    /// His question as one that stands alone: with the name he means by "he" or "there"
    /// (`follow_up`), or with the one it adds to. None: it is whole as it is, or hangs on more.
    async fn whole_question(&self, history_mark: usize, text: &str) -> Option<String> {
        let (said, answer) = self.last_exchange(history_mark).await?;
        let mut asked_whole = self.inner.asked_whole.lock().unwrap_or_else(|e| e.into_inner());
        // (After "when was he born?" the last question is that one with its name.)
        let before = asked_whole.as_ref().filter(|(asked, _)| *asked == said).map_or(said, |(_, whole)| whole.clone());
        let whole = crate::follow_up::named_again(&before, &answer, text).or_else(|| crate::intent_engine::adds_to(&before, text));
        *asked_whole = whole.as_ref().map(|whole| (text.to_string(), whole.clone()));
        whole
    }

    async fn previous_request(&self, before: usize) -> Option<String> {
        let hist = self.inner.history.lock().await;
        let end = before.min(hist.messages.len());
        hist.messages[..end].iter().rev().find(|m| m["role"] == "user").and_then(|m| m["content"].as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    }

    /// Forges a native tool (`tool_forge`): the model writes the spec, the forge test-runs it
    /// with Sir's arguments and saves it only when it works; one repair round on failure.
    async fn forge_native_tool(&self, request: &str, previous: Option<String>) -> Option<ToolOutcome> {
        let correction = crate::tool_forge::correction(request).filter(|_| previous.is_some());
        let mut ask = match (&correction, &previous) {
            (Some(c), Some(p)) => format!(
                "Sir's earlier request: \"{p}\". It was done wrong. His correction: \"{c}\". Build the tool that does the earlier request exactly his way. Its triggers must cover the earlier request (use {{slots}} for names) and args must hold the earlier request's values."
            ),
            _ => format!("Sir's request: \"{request}\". Build the tool, with args holding this request's values."),
        };
        info!("[FORGE] Forging a native tool for: '{request}'");
        let mut last = None;
        for attempt in 1..=2 {
            let content = self.inner.llm.ask(json!([{ "role": "system", "content": crate::tool_forge::forge_prompt() }, { "role": "user", "content": ask }]), true, 1400, 0.2, Duration::from_secs(240)).await.ok()?;
            let (spec, args) = match crate::tool_forge::spec_from_model(&content) {
                Ok(parsed) => parsed,
                Err(e) => {
                    warn!("[FORGE] Attempt {attempt}: {e}");
                    ask = format!("{ask}
Your last reply was unusable ({e}). Reply with the JSON object only.");
                    continue;
                }
            };
            let mut call = serde_json::to_value(&spec).ok()?;
            call["args"] = args;
            if let Some(c) = &correction {
                call["correction"] = json!(c);
            }
            let outcome = self.inner.tools.execute("forge_tool", &call).await;
            if outcome.success {
                self.request_prime();
                return Some(outcome);
            }
            warn!("[FORGE] Attempt {attempt} failed its test run: {}", outcome.output);
            ask = format!("{ask}
Your previous tool failed its test run: {}. Fix it.", outcome.output);
            last = Some(outcome);
        }
        last
    }

    async fn forge_skill(&self, request: &str) -> Option<ToolOutcome> {
        let os = if cfg!(windows) { "Windows PowerShell 5.1" } else { "Linux Bash" };
        let prompt = format!(
            "You write reusable automation skills for J.A.I. on {os}. Reply with ONLY a JSON object:\n\
             {{\"name\": \"snake_case_name\", \"title\": \"Short Title\", \"description\": \"One sentence\",\n\
              \"trigger_phrases\": [\"english phrase\", \"german phrase\"],\n\
              \"script\": \"complete working {os} script that prints a short human-readable result\",\n\
              \"run_immediately\": true}}\n\
             Parameters, if needed, are read from $env:JAI_PARAM_<NAME> (PowerShell) or $JAI_PARAM_<NAME> (Bash)."
        );
        info!("[SKILL] Forging a new skill for: '{request}'");
        let content = self.inner.llm.ask(json!([{ "role": "system", "content": prompt }, { "role": "user", "content": request }]), true, 1200, 0.2, Duration::from_secs(240)).await.ok()?;
        let mut skill: Value = serde_json::from_str(&content).ok()?;
        if skill.get("name").is_none() || skill.get("script").is_none() {
            warn!("[SKILL] Forge returned no usable skill: {content}");
            return None;
        }
        // The template's own placeholders ("snake_case_name", "Short Title") are never a name.
        let name = skill["name"].as_str().unwrap_or("").trim().to_lowercase();
        if is_placeholder_skill_name(&name) {
            let derived = skill_name_from(skill["title"].as_str().filter(|t| !is_placeholder_skill_name(&t.to_lowercase())).unwrap_or(request));
            warn!("[SKILL] Forge used the placeholder name '{name}'; naming it '{derived}'");
            skill["name"] = json!(derived);
            if skill["title"].as_str().is_none_or(|t| is_placeholder_skill_name(&t.to_lowercase())) {
                skill["title"] = json!(crate::pim::capitalise(&derived.replace('_', " ")));
            }
        }
        let script = skill["script"].as_str().unwrap_or("").trim().to_lowercase();
        if script.is_empty() || script.starts_with("complete working") {
            warn!("[SKILL] Forge returned the template instead of a script");
            return None;
        }
        let outcome = self.inner.tools.execute("create_skill", &skill).await;
        self.request_prime();
        Some(outcome)
    }
}

/// During an oral exam Sir's words are his answer — unless they are a command for JAI ("close
/// yourself", "pause", "open Spotify"): those still run (a calculation stays an answer).
fn is_command_not_answer(text: &str) -> bool {
    // ("Stop the quiz" ends the exam, not the song quiz.)
    if crate::exam_coach::is_stop(text) {
        return false;
    }
    // ("Text Max that I'm late", "when is my next test?", "what's the last note?": marked as answers, 0 of 10.)
    let his_own = || {
        let said = intents::normalize_phrase(text);
        let first = said.split(' ').next().unwrap_or("");
        let asks = text.trim_end().ends_with('?') || crate::ears::QUESTION_WORDS.contains(&first) || crate::ears::QUESTION_WORDS.contains(&first.trim_end_matches('s'));
        (asks || crate::ears::COMMAND_VERBS.contains(&first)) && !matches!(fast_as_said(text), None | Some(Fast::Other))
    };
    his_own()
        || intents::silent_quick_command(text).is_some()
        || matches!(intents::parse_as_said(text), Some(Intent::Stop | Intent::Tool { .. } | Intent::Silent(_)))
        || matches!(intents::resolve_fuzzy(text), Some(Intent::Tool { name: "shutdown_jai" | "control_jai_lifecycle", .. }))
}

/// Names a forged skill must never get: the JSON template's placeholders and empty words.
fn is_placeholder_skill_name(name: &str) -> bool {
    let n = name.trim().trim_matches('"');
    n.is_empty()
        || matches!(n, "snake_case_name" | "snake_case" | "skill_name" | "name" | "short title" | "short_title" | "my_skill" | "new_skill" | "skill" | "example" | "example_skill" | "your_skill_name" | "tool_name")
        || n.contains("snake_case")
        || n.contains('<')
}

/// "Create a skill that shows my battery report" → "battery_report".
fn skill_name_from(text: &str) -> String {
    const SKIP: &[&str] = &[
        "create", "make", "build", "write", "a", "an", "the", "new", "skill", "that", "which", "to", "for", "me", "my", "can", "you", "please",
        "jai", "learn", "how", "shows", "show", "tells", "tell", "lists", "list", "gets", "get", "erstelle", "einen", "eine", "skill", "der", "die", "das",
        "mir", "zeigt", "bitte", "short", "title",
    ];
    let words: Vec<String> = text
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !SKIP.contains(w))
        .take(3)
        .map(str::to_string)
        .collect();
    if words.is_empty() {
        format!("skill_{}", chrono::Local::now().format("%H%M%S"))
    } else {
        words.join("_")
    }
}

/// The prompt of a piece he makes up (`intents::makes_up`). Under the persona's "one short
/// sentence" a story was one sentence (2026-12-24 lab).
const WRITER: &str = "You write short pieces that are read aloud, in British English unless German is asked for. Write the piece that is asked for, whole, and nothing else: no greeting, no title, no remark before or after it, no markdown. A story has six to ten plain sentences with a beginning, a turn and an end. A poem has short rhyming lines. A letter or a speech is polite and to the point.";

/// What the fast path makes of a sentence without the language model (`fast_as_said`).
pub(crate) enum Fast {
    /// An order, carried out as it is.
    Intent(Intent),
    /// A read the language model phrases, or one read out as it stands.
    Route(Route),
    /// A request about the text he has selected: what it asks of that text.
    Selection(String),
    /// Understood by something that is no order with a tool of its own (a cancel, his ear, the
    /// privacy lock, a reply mode).
    Other,
}

impl Fast {
    /// The weakest reading there is: a rule that takes any words for a name.
    pub(crate) fn takes_any_name(&self) -> bool {
        matches!(self, Fast::Intent(intent) if intents::takes_any_name(intent))
    }
}

/// Where a sentence goes on the fast path as it was said: the routers that need nothing of the
/// conversation, in the order `Brain::run_turn` asks them. (A router added there belongs here
/// too: `another_way` decides by this whether a sentence is understood as it stands.)
pub(crate) fn fast_as_said(text: &str) -> Option<Fast> {
    #[cfg(test)]
    PASSES.with(|passes| passes.set(passes.get() + 1));
    fast_before_the_parser(text).or_else(|| intents::parse_as_said(text).map(Fast::Intent))
}

/// "Show the news on my second monitor", "count down to New Year on the other screen": the order without its place, and
/// the monitor what opens for it is to stand on (`wallpaper::open_on`). No monitor: a program is opened there, and what
/// stands somewhere already is moved, by the rules that know those orders. (He described the screen, 2026-12-30.)
pub(crate) fn on_a_monitor(text: &str) -> Option<(String, Option<Value>)> {
    static SHOWN: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::re(concat!(
            r"(?i)^(?:(?:please|can you|could you|bitte|kannst du) )*(?P<verb>show|display|open|(?:bring|pull|put)(?: up)?|start|count ?down|zeige?|öffne|starte?|zähle?)(?: (?:me|us|mir|uns|mal))* (?P<what>.+?)",
            r" (?:on|onto|auf) (?P<screen>(?:(?:the|my|den|dem|meinen|meinem) )?(?:[\p{L}\d]+ ?(?:monitor|screen|display|bildschirm)|(?:monitor|screen|display|bildschirm) \w+))(?: (?:please|bitte|an))?(?P<more>,? (?:and|then|und|dann) .+?)?[.!?]*$"
        ))
    });
    let c = SHOWN.captures(text)?;
    let screen = c["screen"].to_lowercase();
    // ("On my screen": wherever he opens it.)
    let here = matches!(screen.as_str(), "my screen" | "the screen" | "my monitor" | "the monitor" | "meinem bildschirm" | "dem bildschirm" | "meinen bildschirm" | "den bildschirm");
    let monitor = if here { Value::Null } else { intents::monitor_value(&screen)? };
    // ("Show the news on my second monitor and play some music"; not "… and the weather on my first".)
    let more = c.name("more").map_or("", |more| more.as_str());
    if ["monitor", "screen", "display", "bildschirm"].iter().any(|word| more.to_lowercase().contains(word)) {
        return None;
    }
    let what = c["what"].to_lowercase();
    let what = ["the ", "my ", "your ", "den ", "die ", "das ", "meinen ", "meine ", "mein "].iter().find_map(|the| what.strip_prefix(the)).unwrap_or(&what).to_string();
    // ("Bring Discord up on my second monitor"; without its "up" it is moved there: `intents::monitor_command`.)
    let verb = c["verb"].to_lowercase();
    let apart = ["bring", "pull", "put"].contains(&verb.as_str());
    let lifts = apart || verb.ends_with(" up");
    let what = if apart { what.strip_suffix(" up")?.to_string() } else { what };
    let one_there = crate::focus::is_pronoun(&what) || matches!(what.as_str(), "this window" | "that window" | "dieses fenster" | "yourself" | "dich");
    if here && one_there {
        return None;
    }
    if one_there {
        return Some((format!("move {what} to {screen}{more}"), None));
    }
    // ("What's on my second monitor", and what each monitor has of its own.)
    if ["what", "was ", "desktop", "schreibtisch", "wallpaper", "hintergrund", "background", "taskbar", "taskleiste", "panel", "window", "fenster"].iter().any(|word| what.starts_with(word)) {
        return None;
    }
    let tool = |said: &str| match fast_as_said(said).or_else(|| another_way(said).map(|(_, found)| found)) {
        Some(Fast::Intent(Intent::Tool { name, args })) => Some((name, args)),
        // (The weather is a read, no order of the parser's.)
        Some(Fast::Route(route)) => Some((route.tool, route.args)),
        _ => None,
    };
    let as_said = text[..c.name("what")?.end()].to_string();
    let a_window = |found: Option<(&str, Value)>| matches!(found, None | Some(("window_management" | "place_application_window" | "move_window_to_monitor", _)));
    let order = if apart || lifts && a_window(tool(&as_said)) { format!("show {what}") } else { as_said };
    let starts = matches!(verb.as_str(), "open" | "start" | "starte" | "öffne");
    let read = tool(&order);
    if here {
        return read.filter(|(name, _)| !matches!(*name, "inspect_screen_or_selection" | "window_management" | "place_application_window" | "move_window_to_monitor")).map(|_| (order + more, None));
    }
    match read.as_ref().map(|(name, _)| *name) {
        Some("open_application" | "open_website") => (!starts).then(|| (format!("open {what} on {screen}{more}"), None)),
        None | Some("window_management" | "place_application_window") if crate::apps::is_program(&what) => (!starts).then(|| (format!("open {what} on {screen}{more}"), None)),
        // ("Bring the game up on my second monitor": a window, nothing he shows.)
        None | Some("window_management" | "place_application_window") if lifts => Some((format!("move {what} to {screen}{more}"), None)),
        Some("window_management" | "place_application_window") => None,
        // (A game he starts: its window is put there by the rule for programs.)
        _ if starts && tool(text).is_some_and(|(name, _)| name == "place_application_window") && !read.as_ref().is_some_and(|(name, args)| crate::tools::stays_inside(name, args)) => None,
        // (Its tool takes the monitor itself; or it stands there already.)
        _ if tool(text).is_some_and(|(name, args)| {
            !matches!(name, "place_application_window" | "inspect_screen_or_selection") && !(lifts && name == "move_window_to_monitor") && !(args["monitor"].is_null() && args["target_monitor"].is_null())
        }) => None,

        _ if crate::own_windows::open(&what) => Some((format!("move {what} to {screen}{more}"), None)),
        _ => Some((order + more, Some(monitor))),
    }
}

/// Whether `order` is one he carries out at once and in which nothing has to be spelled: no
/// name, no title, no text of Sir's, only words the tool's own definition holds, and figures
/// that sound like no other ("what time is it?", "volume 20", "cancel the timer"; not "fifteen",
/// which is heard as "fifty"). A small ear hears such a one as well as the good one
/// (`Jai::hear_sparing`).
pub(crate) fn nothing_to_spell(order: &str) -> bool {
    let sounds_like_another = |word: &str| match word.parse::<u32>() {
        Ok(n) => (13..=19).contains(&(n % 100)) || (n % 10 == 0 && (30..=90).contains(&(n % 100))),
        Err(_) => ["teen", "ty", "ßig", "zig"].iter().any(|end| word.ends_with(end)) || (word.ends_with("zehn") && word != "zehn"),
    };
    !order.to_lowercase().split(|c: char| !c.is_alphanumeric()).any(sounds_like_another) && asked_of(order).is_some_and(|asked| asked.plain)
}

/// What a few words ask of him on the fast path.
pub(crate) struct Asked {
    /// The call as it would be made: two wordings of one order are the same here.
    pub call: String,
    /// No name, no title and no text of Sir's in it: only words the tool's own definition holds.
    pub plain: bool,
    /// It names a program he has.
    pub named: bool,
    /// More than he does on a nod (`ask_first::weighty`).
    pub weighty: bool,
}

/// The order `text` is on the fast path. None for what lacks something, and for a rule that takes
/// whatever words follow for a name nobody knows.
pub(crate) fn asked_of(text: &str) -> Option<Asked> {
    use std::collections::{HashMap, HashSet};
    type Words = HashSet<String>;
    // ("He said so" is told, and asks nothing.)
    if intents::said_aside(text) {
        return None;
    }
    fn add(text: &str, to: &mut Words) {
        to.extend(text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().any(char::is_alphabetic)).map(str::to_string));
    }
    fn strings(value: &Value, to: &mut Words) {
        match value {
            Value::String(s) => add(s, to),
            Value::Array(all) => all.iter().for_each(|v| strings(v, to)),
            Value::Object(all) => all.values().for_each(|v| strings(v, to)),
            _ => {}
        }
    }
    static OWN: std::sync::LazyLock<HashMap<String, Words>> = std::sync::LazyLock::new(|| {
        let tool = |def: Value| {
            let mut own = Words::new();
            add(&def["function"].to_string(), &mut own);
            Some((def["function"]["name"].as_str()?.to_string(), own))
        };
        tools::definitions_with(Vec::new()).into_iter().filter_map(tool).collect()
    });
    let clauses = crate::compound_planner::clauses(text);
    // ("Turn off the music and the lights": the verb is said once for both.)
    let each = crate::compound_planner::one_each(text).unwrap_or_else(|| clauses.iter().map(|(clause, _)| clause.clone()).collect());
    if let Some(all) = (each.len() > 1).then(|| each.iter().map(|one| asked_of(one)).collect::<Option<Vec<_>>>()).flatten() {
        return Some(Asked {
            call: all.iter().map(|a| a.call.as_str()).collect::<Vec<_>>().join(" + "),
            plain: all.iter().all(|a| a.plain),
            named: all.iter().all(|a| a.plain || a.named),
            weighty: all.iter().any(|a| a.weighty),
        });
    }
    let found = fast_as_said(text).or_else(|| own_sound_order(text).map(|(name, args)| Fast::Intent(Intent::Tool { name, args }))).or_else(|| intents::lone_song(text).map(Fast::Intent))?;
    let named = matches!(&found, Fast::Intent(intent) if intents::name_taken(intent).is_some_and(|(_, name)| intents::known_app(&name)));
    let anything = found.takes_any_name() && !named;
    let (tool, args) = match found {
        Fast::Intent(Intent::Tool { name, .. }) if name == crate::missing::TOOL => return None,
        Fast::Intent(Intent::Tool { name, args }) => (name, args),
        Fast::Intent(Intent::Silent(action)) => (action.tool, action.args),
        Fast::Route(route) => (route.tool, route.args),
        Fast::Intent(intent @ (Intent::Stop | Intent::Time | Intent::Date)) => return Some(Asked { call: format!("{intent:?}"), plain: true, named, weighty: false }),
        Fast::Intent(Intent::Answer(line)) => return Some(Asked { call: line, plain: false, named, weighty: false }),
        Fast::Selection(_) | Fast::Other => return Some(Asked { call: String::new(), plain: false, named, weighty: true }),
    };
    let (mut said, mut asked) = (Words::new(), Words::new());
    add(text, &mut said);
    strings(&args, &mut asked);
    // (A tool of the kit has no definition: nothing Sir said may stand in its arguments.)
    let plain = asked.intersection(&said).all(|word| OWN.get(tool).is_some_and(|own| own.contains(word)));
    let call = format!("{tool} {args}");
    // ("Pause the music and open Discord my mum": of two orders only the first was read. "A timer for
    // an hour and a half" is one.)
    let bids = |clause: &str| crate::ear::words(clause).first().is_some_and(|first| crate::ears::COMMAND_VERBS.contains(&first.as_str()));
    if plain && clauses.len() > 1 && (clauses[1..].iter().any(|(clause, _)| bids(clause)) || asked_of(&clauses[0].0).is_some_and(|first| first.call == call)) {
        return None;
    }
    (plain || !anything).then(|| Asked { call, plain, named, weighty: crate::ask_first::weighty(tool, &args) })
}

/// Whether nothing said behind this order would change it ("pause", "next song", "turn it down"):
/// he carries it out at once, and whatever is said next is another matter.
pub(crate) fn stands_alone(order: &str) -> bool {
    const DONE: &[&str] = &[
        "Stop", "stop_activity ", r#"control_music {"action":"pause"}"#, r#"control_music {"action":"stop_all"}"#, r#"control_music {"action":"next_track"}"#, r#"control_music {"action":"previous_track"}"#,
        r#"control_audio_mixer {"action":"change_"#, r#"media_and_volume_control {"action":"volume_"#,
    ];
    asked_of(order).is_some_and(|asked| asked.plain && DONE.iter().any(|call| asked.call.starts_with(call)))
}

#[cfg(test)]
thread_local! {
    /// (Tests: how many whole fast-path passes this thread has made.)
    pub(crate) static PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The routers `Brain::run_turn` asks before the parser, in its order.
fn fast_before_the_parser(text: &str) -> Option<Fast> {
    let tool = |name: &'static str, args: Value| Some(Fast::Intent(Intent::Tool { name, args }));
    if let Some(name) = crate::protocols::his_phrase(text) {
        return tool("manage_stark_protocol", json!({ "action": "execute_protocol", "protocol_name": name }));
    }
    // A sum told as a story: the calculator's, or the model writes it down (`word_sums`). What he
    // does as a rule is no order either.
    if intents::no_order(text) {
        return Some(crate::calc::try_answer(text).map_or(Fast::Other, |line| Fast::Intent(Intent::Answer(line))));
    }
    // An order with a delay ("play music in one minute"), the one just put off dropped again
    // ("cancel that"), the list of what waits: before every router that would take the
    // sentence's words for a song, the calendar or the conversation (`later`).
    if let Some(args) = crate::later::route(text) {
        return tool(crate::later::TOOL, args);
    }
    if let Some(args) = crate::kit_notes::tied(text) {
        return tool("whenever_rule", args);
    }
    if let Some(args) = crate::later::unheard_moment(text) {
        return tool(crate::missing::TOOL, args);
    }
    // "Toggle mute", "if I'm unmuted, mute, if I'm muted, unmute": how things stand picks the order.
    if let Some(args) = crate::toggles::command(text) {
        return tool(crate::states::TOOL, args);
    }
    // The phone ("call Max on my phone", "flashlight on" said into the phone app): before every
    // router that would carry it out on this PC.
    if let Some((name, args)) = crate::phone_link::command(text, crate::phone_link::app_turn()) {
        return tool(name, args);
    }
    // An order for another PC: before every router that would carry it out on this one.
    if let Some(args) = crate::fleet::command(text) {
        return tool("other_pc", args);
    }
    if let Some((name, args)) = before_the_sound(text) {
        return tool(name, args);
    }
    // His answer to a question of his own that waits ("Did you mean …?": `ask_first`) or to
    // the orders he offers (`did_you_mean`): understood, by no tool of its own.
    if crate::ask_first::would_answer(text) || crate::workshop::would_answer(text) || crate::did_you_mean::would_answer(text) {
        return Some(Fast::Other);
    }
    // "Throw it on all monitors" a moment after the live background was switched on (`just_did`).
    if let Some((name, args)) = crate::just_did::follow_up(text) {
        return tool(name, args);
    }
    let said = crate::ear::words(text).join(" ");
    if let Some(ask) = crate::kit_voice::selection_ask(said.trim_start_matches("jai ").trim_start_matches("jay ")) {
        return Some(Fast::Selection(ask));
    }
    match crate::intent_engine::route(text, &crate::intent_engine::ReflexContext::live()).map(|routed| routed.reflex) {
        Some(crate::intent_engine::Reflex::Silent(action)) => return Some(Fast::Intent(Intent::Silent(action))),
        Some(crate::intent_engine::Reflex::Privacy(_)) => return Some(Fast::Other),
        None => {}
    }
    if let Some(action) = crate::intent_engine::deterministic_action(text) {
        return tool(
            match action {
                crate::intent_engine::IntentAction::CloseSecondaryWindows => "close_all_secondary_windows",
                crate::intent_engine::IntentAction::ExitJaiApplication => "shutdown_jai",
            },
            json!({}),
        );
    }
    // "Shut down my PC": the brain's double-checked power dialogue, with no tool of its own. (Not
    // known here, "shut off my PC" was read another way and closed an app "off my pc".)
    if crate::system_power::request(text).is_some() {
        return Some(Fast::Other);
    }
    if crate::intent_engine::is_cancel(text) || crate::ear::about_his_words(text) {
        return Some(Fast::Other);
    }
    if let Some(intent) = intents::outing_command(text).or_else(|| intents::hud_view_command(text)) {
        return Some(Fast::Intent(intent));
    }
    if let Some(topic) = crate::intent_engine::knowledge_workspace_topic(text) {
        return tool("spawn_topic_knowledge_workspace", json!({ "topic": topic }));
    }
    if let Some(args) = crate::dynamic_popups::voice_command(text) {
        return tool("control_popups", args);
    }
    if let Some(action) = intents::silent_quick_command(text) {
        return Some(Fast::Intent(Intent::Silent(action)));
    }
    // (Not asked here: the tools he forged. Their list is read from the database on every
    // call, which is right once a turn and was 10 ms a sentence here. `Brain::run_turn` asks
    // them itself before it takes a sentence for an order said another way.)
    if crate::ears::is_homecoming_phrase(text) {
        return tool("control_music", json!({ "action": "welcome_home" }));
    }
    if let Some(args) = intents::orb_mode_command(text) {
        return tool("control_orb_mode", args);
    }
    if let Some(args) = intents::listening_mode_command(text) {
        return tool("set_listening_mode", args);
    }
    if let Some(intent) = sound_intent(text) {
        return Some(Fast::Intent(intent));
    }
    if let Some(args) = intents::mixer_command(text) {
        return tool("control_audio_mixer", args);
    }
    if let Some(topic) = integration_router::capability_topic(text) {
        return tool("list_jai_features", json!({ "topic": topic }));
    }
    if let Some(intent) = precision_music_intent(text) {
        return Some(Fast::Intent(intent));
    }
    if let Some(line) = crate::simulation_lab::quick_physics_answer(text) {
        return Some(Fast::Intent(Intent::Answer(line)));
    }
    if let Some(args) = intents::internal_view_command(text) {
        return tool("open_jai_view", args);
    }
    if let Some(args) = intents::ui_layout_command(text) {
        return tool("control_jai_interface", args);
    }
    if modality::parse_command(text).is_some() {
        return Some(Fast::Other);
    }
    if let Some(route) = crate::features::route_text(text).or_else(|| integration_router::route_text(text)).filter(|route| crate::compound_planner::route_allowed(text, route.tool)) {
        return Some(match (route.mode, static_route_tool(route.tool)) {
            (RouteMode::Act, Some(name)) => Fast::Intent(Intent::Tool { name, args: route.args }),
            _ => Fast::Route(route),
        });
    }
    None
}

/// How many sentences `another_way` remembers, and for how long (a sentence said again within
/// ten seconds is one pass of the fast path, not a read of every way).
const WAYS_REMEMBERED: usize = 32;
const WAYS_MEMORY: Duration = Duration::from_secs(10);

thread_local! {
    /// Set while `another_way` is at work on this thread: the routers it asks may ask the
    /// parser, which asks it.
    static REWORDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The sentences of the last moments with the wording each was taken for (None: no order
    /// said another way), and whether a coach, a reading or a dictation was going on: one turn
    /// asks about the same sentence several times (who it is for, whether it is an order, the
    /// fast path itself). Moments only: what he keeps (a snippet, a layout) may make the same
    /// words an order next time.
    static NOT_ANOTHER_WAY: std::cell::RefCell<Vec<(String, u8, Option<String>, Instant)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Set while the parsers are built at start-up (`intents::warm_up`).
static WARMING: AtomicBool = AtomicBool::new(false);

/// The start-up's warm-up begins or is over: what is read meanwhile builds the patterns, half
/// a second of it and meant to be, and is no slow sentence.
pub(crate) fn warming_up(on: bool) {
    WARMING.store(on, Ordering::Release);
}

/// Whether a sentence that took `took` to be read another way is worth a warning in the log:
/// several milliseconds where the whole fast path has one and a half, outside the warm-up.
/// (Every start warned that 'warm up the parser' took 513007 µs: Sir, 2026-11-13.)
fn worth_a_warning(took: Duration, warming: bool) -> bool {
    !warming && took > Duration::from_millis(4)
}

/// What a sentence's reading may hang on besides its words (`ways`: "that's enough" means the
/// coach only while he coaches).
fn going_on() -> u8 {
    u8::from(crate::kit_voice::coach_active()) | u8::from(crate::kit_voice::reading_pending()) << 1 | u8::from(crate::kit_typing::dictating()) << 2
}

/// The same order said another way ("could you kill that sleep timer", "mach das Diktat an",
/// "it's way too bright"): the wording it was written for, and where that leads. None for a
/// sentence the fast path understands as it stands (by anything but a rule that takes any
/// words for a name), and for one that is no order said another way (`ways`).
pub(crate) fn another_way(text: &str) -> Option<(String, Fast)> {
    another_way_knowing(text, None)
}

/// (`parsed`: what the parser made of the sentence as it stands, where the caller has asked it
/// already: it is the costliest router to ask twice.)
pub(crate) fn another_way_knowing(text: &str, parsed: Option<&Option<Intent>>) -> Option<(String, Fast)> {
    // An order with a delay ("open the mixer in ten minutes") is understood as it stands: by
    // the first router there is (`later`), which is asked here because nothing is while a
    // sentence is being read another way.
    // (So is an order for another PC: reworded, "… on Max's PC" would lose its PC.)
    // (And a protocol's own phrase is his order as it stands: "wake up daddys home".)
    // (And one more of what he has just told: "another one" is the next joke, not the next song.)
    // (And a sum told as a story is no order at all.)
    // (And an order for a moment is not reworded: "pause the music when the ad comes" became a rule about a program "ad comes".)
    let for_a_moment = || crate::kit_notes::tied(text).is_some() || crate::later::unheard_moment(text).is_some();
    let phrase = intents::normalize_phrase(text);
    // (An alarm, an appointment or the weather in German, every word of it understood, is that: "deaktiviere den
    // Wecker um 10 Uhr" is no order for ten o'clock.)
    let plain = if rewording() { None } else { crate::german::in_english(&phrase, text).or_else(|| crate::plain_english::plainly(&phrase, text)) };
    let surely = plain.as_ref().is_some_and(|(_, sure)| *sure);
    if !rewording() && (crate::light_talk::again(text).is_some() || intents::no_order(text) || !surely && (crate::later::order(text).is_some() || for_a_moment()) || crate::fleet::command(text).is_some() || crate::phone_link::command(text, crate::phone_link::app_turn()).is_some() || crate::protocols::his_phrase(text).is_some()) {
        return None;
    }
    if REWORDING.with(|inside| inside.replace(true)) {
        return None;
    }
    if let Some((wording, true)) = &plain {
        if let Some(found) = fast_as_said(wording).filter(|found| !matches!(found, Fast::Other)) {
            REWORDING.with(|inside| inside.set(false));
            return Some((wording.clone(), found));
        }
    }
    let now = going_on();
    // (What `later` asks to learn how a sentence reads without it is no answer to remember.)
    let unremembered = cfg!(test) || crate::later::asking();
    let known = if unremembered { None } else { NOT_ANOTHER_WAY.with(|known| known.borrow().iter().find(|(said, then, _, at)| said == text && *then == now && at.elapsed() < WAYS_MEMORY).map(|(_, _, wording, _)| wording.clone())) };
    if let Some(wording) = known {
        // (The wording is remembered, where it leads is asked again: that is one cheap pass.)
        let found = wording.and_then(|wording| match fast_as_said(&wording) {
            Some(Fast::Other) | None => None,
            Some(found) => Some((wording, found)),
        });
        REWORDING.with(|inside| inside.set(false));
        return found;
    }
    let started = Instant::now();
    let mut stages = [Duration::ZERO; 2];
    let found = (|| {
        // (A wording that is the sentence's own phrase is no other way of saying it: reading it
        // again cost a whole fast-path pass, "explain in detail how …" 0.8 ms.)
        let plain = plain.map(|(wording, _)| (wording, false));
        let wordings: Vec<_> = crate::ways::candidates(&phrase, text).into_iter().chain(plain).filter(|(wording, _)| *wording != phrase).collect();
        stages[0] = started.elapsed();
        if wordings.is_empty() {
            return None;
        }
        // Where the sentence is read by a rule that takes any name, a wording of such a way only
        // counts with a cleaner name (below): none where that reading has no name, nor where the
        // wording ends in the very name it read ("open my browser" → "open browser"). Each such
        // pass was 0.35 ms for nothing, and with the parser's reading at hand so was the one
        // before it.
        let no_cleaner = |wording: &str, any_name: bool, said: &Option<(&'static str, String)>| any_name && said.as_ref().is_none_or(|(_, was)| wording.ends_with(&format!(" {was}")));
        if let Some(Some(direct)) = parsed {
            let said = intents::name_taken(direct);
            if intents::takes_any_name(direct) && wordings.iter().all(|(wording, any_name)| no_cleaner(wording, *any_name, &said)) {
                return None;
            }
        }
        // How the sentence is read as it stands: not at all, by a rule that takes any words
        // for a name (weakly, and with which name), or for good.
        let name_in = |found: &Fast| match found {
            Fast::Intent(intent) => intents::name_taken(intent),
            _ => None,
        };
        let own;
        let (weakly, said_name): (Option<bool>, Option<(&'static str, String)>) = match fast_before_the_parser(text) {
            Some(found) => (Some(found.takes_any_name()), name_in(&found)),
            None => {
                let known = match parsed {
                    Some(known) => known,
                    None => {
                        own = intents::parse_as_said(text);
                        &own
                    }
                };
                (known.as_ref().map(intents::takes_any_name), known.as_ref().and_then(intents::name_taken))
            }
        };
        stages[1] = started.elapsed();
        if weakly == Some(false) {
            return None;
        }
        wordings.into_iter().find_map(|(wording, any_name)| {
            if weakly == Some(true) && no_cleaner(&wording, any_name, &said_name) {
                return None;
            }
            let found = match fast_as_said(&wording) {
                Some(Fast::Other) | None => return None,
                Some(found) => found,
            };
            // One reading that takes any name in place of another: only where it is the same
            // order with the name cleaner ("open up Spotify for me" named an app "up spotify").
            // "Open 7-Zip" stays what it was.
            if any_name && weakly == Some(true) {
                let cleaner = match (&said_name, name_in(&found)) {
                    (Some((tool, was)), Some((same, now))) => *tool == same && now != *was && was.contains(&now),
                    _ => false,
                };
                if !cleaner {
                    return None;
                }
            }
            Some((wording, found))
        })
    })();
    REWORDING.with(|inside| inside.set(false));
    // (The whole fast path has 1.5 ms: a sentence that takes several here says in which part.)
    let took = started.elapsed();
    if worth_a_warning(took, WARMING.load(Ordering::Acquire)) {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let now_s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        if now_s.saturating_sub(LAST.swap(now_s, Ordering::Relaxed)) >= 20 {
            warn!(
                "[WAYS] Slow: {} took {} µs (its wordings {} µs, how it reads as it stands {} µs, how the wordings read {} µs)",
                // (Whatever is said near him is read here: its words are nobody's business but in a scripted session.)
                if cfg!(test) || crate::platform::in_test_session() { format!("'{}'", text.chars().take(60).collect::<String>()) } else { format!("a sentence of {} words", text.split_whitespace().count()) },
                took.as_micros(),
                stages[0].as_micros(),
                stages[1].saturating_sub(stages[0]).as_micros(),
                took.saturating_sub(stages[1].max(stages[0])).as_micros()
            );
        }
    }
    if !unremembered {
        NOT_ANOTHER_WAY.with(|known| {
            let mut known = known.borrow_mut();
            known.retain(|(said, _, _, _)| said != text);
            known.push((text.to_string(), now, found.as_ref().map(|(wording, _)| wording.clone()), Instant::now()));
            if known.len() > WAYS_REMEMBERED {
                known.remove(0);
            }
        });
    }
    found
}

/// Whether this thread is in the middle of reading a sentence another way (`another_way`).
pub(crate) fn rewording() -> bool {
    REWORDING.with(std::cell::Cell::get)
}

/// "Done, Sir. The calculator is on the left.": such a name may begin a sentence.
fn large_the(line: String) -> String {
    if line.starts_with("the ") { line.replacen('t', "T", 1) } else { line.replace(". the ", ". The ") }
}

fn static_route_tool(name: &str) -> Option<&'static str> {
    // (Without "modify_or_delete_calendar_event" an appointment was deleted unasked, and the model
    // made up what had become of it: 2026-12-25.)
    const NAMES: &[&str] = &["show_mobile_satellite_instructions", "create_calendar_event", "modify_or_delete_calendar_event", "open_website", "manage_deep_research", crate::missing::TOOL];
    NAMES.iter().copied().find(|n| *n == name).or_else(|| crate::features::static_name(name))
}

fn sound_intent(text: &str) -> Option<Intent> {
    // "Be right back in a minute" is a break now. Try the whole sentence first.
    own_sound_order(text).map(|(name, args)| Intent::Tool { name, args })
        .or_else(|| crate::situations::future_update(text).map(|line| Intent::Answer(line.into())))
}

/// Orders whose "mute" and "play" are neither the mixer's nor the music's: Sir's microphone in a
/// call ("mute me in Discord") and chess ("play chess with me", "knight to f3" at the board).
pub(crate) fn before_the_sound(text: &str) -> Option<(&'static str, Value)> {
    // (An order with a link in it before all that reads words.)
    crate::links::route(text)
        .map(|route| (route.tool, route.args))
        // ("Write a message to my future self" is for nobody's WhatsApp.)
        .or_else(|| crate::future_self::command(text).map(|a| ("reminders", a)))
        // ("Next step", "how much flour?" while he cooks along: of that dish.)
        .or_else(|| crate::cooking::under_way(text).map(|a| (crate::cooking::TOOL, a)))
        // ("Paris", "is it in Japan?" while a place waits for its name.)
        .or_else(|| crate::place_game::under_way(text).map(|a| (crate::place_game::TOOL, a)))
        .or_else(|| crate::telephone::command(text).map(|a| (crate::telephone::TOOL, a)))
        // ("Put a clock on the TV": beside him, and no view over him.)
        .or_else(|| crate::tiles::command(text).map(|a| (crate::tiles::TOOL, a)))
        .or_else(|| crate::phone_sound::command(text).map(|a| (crate::phone_sound::TOOL, a)))
        .or_else(|| crate::phone_windows::command(text).map(|a| (crate::phone_windows::TOOL, a)))
        // ("Turn the TV down": the TV, not the music.)
        // ("Show the party code on the TV": the guests' page, and no view of his.)
        .or_else(|| crate::party_guests::command(text).map(|a| (crate::party_guests::TOOL, a)))
        .or_else(|| crate::tv::command(text).map(|a| (crate::tv::TOOL, a)))
        .or_else(|| crate::github_install::with_what_follows(text).map(|a| (crate::github_install::TOOL, a)))
        .or_else(|| crate::discord_bridge::say_command(text).map(|a| ("discord_call", a)))
        // ("Mute Max in Discord": Max, not all of it.)
        .or_else(|| crate::call_friends::command(text))
        .or_else(|| crate::call_mode::command(text).map(|a| (crate::call_mode::TOOL, a)))
        // ("Turn the music down to 20 percent when I talk": no level for now.)
        .or_else(|| crate::voice_duck::command(&intents::normalize_phrase(text)).map(|a| ("control_audio_mixer", a)))
        .or_else(|| crate::chess::command(&intents::normalize_phrase(text)).map(|a| (crate::chess::TOOL, a)))
        .or_else(|| crate::room_camera::at_his_place(text))
        // ("Show an alert that says …": no alarm, no window called "alert".)
        .or_else(|| crate::big_words::command(&intents::normalize_phrase(text), text).map(|a| (crate::big_words::TOOL, a)))
}

/// His own sounds and Sir's memos ("play rain sounds", "stop the sounds", "record a memo", "play
/// my last memo", "a metronome at 120", "say SOS in Morse"): before the mixer, the music and
/// the translator, which take those words for theirs.
pub(crate) fn own_sound_order(text: &str) -> Option<(&'static str, Value)> {
    let s = intents::normalize_phrase(text);
    // (The party lyrics' own step names a playlist in its words, "… play JaysRock": theirs, not the music's.)
    before_the_sound(text)
        .or_else(|| crate::party_lyrics::command(text).map(|a| (crate::party_lyrics::TOOL, a)))
        .or_else(|| crate::situations::command(&s, text))
        .or_else(|| crate::youtube::command(&s).map(|a| (crate::youtube::TOOL, a)))
        .or_else(|| crate::kit_files::video_command(&s).map(|a| ("file_helper", a)))
        .or_else(|| crate::focus_sounds::command(&s).map(|a| (crate::focus_sounds::TOOL, a)))
        .or_else(|| crate::voice_memos::command(&s).map(|a| (crate::voice_memos::TOOL, a)))
        .or_else(|| crate::tones::command(&s, text).map(|a| (crate::tones::TOOL, a)))
}

/// "Can we hear Thunderstruck?", "ich will AC/DC hören", "put Thunderstruck on": the order to play it, where it is
/// in Sir's library or named with its singer. (Else it may be the news, a story or the kettle.)
fn wants_to_hear(text: &str) -> Option<String> {
    static HEAR: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(concat!(
        r"^(?:(?:(?:(?:i|we|my friends?) (?:really )?(?:wants?|wanna|would like|d like)(?: to)?|(?:can|could|may) (?:i|we)|lets|let us) (?:hear|listen to)|(?:i|we) feel like (?:hearing|listening to)) (?:the song |some )?(?P<en>.+?)(?: now)?",
        r"|(?:(?:ich|wir) (?:will|wollen|möchten?|würden? gerne?)|(?:können|kann|könnten) (?:wir|ich)|lass uns)(?: mal| jetzt)* (?:das lied )?(?P<de>.+?) hören|(?:put|throw) (?P<on>.+?) on)$"
    )));
    static TOLD: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?:an?|the|some|eine?n?|die|das) (?:story|stories|joke|jokes|poem|news|summary|geschichte|witz|gedicht)\b"));
    let s = intents::normalize_phrase(text);
    let c = HEAR.captures(&s)?;
    let on = c.name("on");
    let name = c.name("en").or(c.name("de")).or(on)?.as_str();
    let sung = on.is_none() && (name.contains(" by ") || name.contains(" von ")) && !TOLD.is_match(name);
    (sung || crate::music::quick_lookup(name).is_some()).then(|| format!("play {name}"))
}

/// Run explicit music requests before integration questions and stale conversation context.
/// Known names continue using the full intent parser; an uncached multiword song can be searched.
pub(crate) fn precision_music_intent(text: &str) -> Option<Intent> {
    if let Some(play) = wants_to_hear(text) {
        return precision_music_intent(&play);
    }
    // (A link is no song: `links`.)
    if !integration_router::has_music_language(text) || crate::links::split(text).is_some() { return None; }
    let normalized = intents::normalize_phrase(text);
    // ("Play my playlist when I make a fist", "… when I leave the room": not now. "Play GTA 5": a game.
    // "Play the last recording", "play the last clip": a film of the screen.)
    if crate::kit_notes::rule_command(&normalized).is_some() || crate::instant_replay::asked(&normalized).is_some() || crate::room_camera::command(&normalized).is_some() || crate::kit_games::by_name(&normalized).is_some() || crate::screen_recorder::command(&normalized).is_some() || crate::music_memory::command(&normalized).is_some()
        || crate::song_quiz::command(&normalized).is_some() || crate::party_games::command(&normalized).is_some() || crate::missing::command(&normalized).is_some_and(|asks| asks["tool"] == crate::missing::GAMES) {
        return None;
    }
    // ("Play music on my PC": here, where it plays anyway. It looked for a song of that name.)
    static HERE: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^((?:play|spiele?|put on)\s.+?)\s(?:on|from|auf|an|am|über)\s(?:(?:my|the|this|dem|diesem|meinem|den|meinen)\s)?(?:pc|computer|rechner)$"));
    if let Some(c) = HERE.captures(&normalized) {
        return precision_music_intent(&c[1]);
    }
    // "Play a random song from my Focus playlist", "spiel ein zufälliges Lied aus meiner Focus
    // Playlist": one of its songs, chosen at random (`song_name` "random"), not its first.
    static ANY_FROM: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::Regex::new(
        r"^(?:play|spiel|spiele|put on)\s+(?:me\s+|mir\s+)?(?:a|one|any|some|ein|einen|irgendein|irgendeinen)\s+(?:random\s+|zufälliges\s+|zufälligen\s+|beliebiges\s+)?(?:song|track|lied|titel)\s+(?:from|in|out of|off|aus|von)\s+(?:my\s+|meiner\s+|meine\s+|meinem\s+|der\s+|the\s+|mein\s+)?(?:playlist\s+)?(.+?)(?:\s+playlist)?$"
    ).expect("random entry expression"));
    if let Some(c) = ANY_FROM.captures(&normalized) {
        return Some(Intent::Tool { name: "control_music", args: json!({"action": "play_from_playlist", "song_name": "random", "playlist_name": c[1].trim()}) });
    }
    // "Play Back in Black from my playlist JaysRock in Sonora (without using search)",
    // "spiel Thunderstruck aus meiner Playlist Jays Rock": that playlist's own entry.
    static FROM_PLAYLIST: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::Regex::new(
        r"^(?:play|spiel|spiele|put on)\s+(?:the song\s+|the track\s+|das lied\s+|den song\s+)?(.+?)\s+(?:from|in|out of|off|aus|von)\s+(?:my|meiner|meine|meinem|der|the|mein)?\s*playlist\s+(.+?)(?:\s+(?:on|in|auf|mit)\s+(spotify|sonora))?(?:\s+(?:without|ohne)\s+(?:(?:using|the|die|der|a)\s+)*(?:search|suche|searching|suchen))?$"
    ).expect("playlist entry expression"));
    if let Some(c) = FROM_PLAYLIST.captures(&normalized) {
        // ("Some music from my playlist Gym" is the playlist; "the song Something" is one.)
        let named = ["the song ", "the track ", "das lied ", "den song "].iter().any(|word| normalized.contains(word));
        let mut args = if intents::any_song(&c[1]) && !named { json!({"action": "play", "playlist_name": c[2].trim()}) } else { json!({"action": "play_from_playlist", "song_name": c[1].trim(), "playlist_name": c[2].trim()}) };
        if let Some(player) = c.get(3) {
            args["player_preference"] = json!(player.as_str());
        }
        return Some(Intent::Tool { name: "control_music", args });
    }
    // "Play the album A Night at the Opera by Queen": the player knows albums.
    static ALBUM: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(
        r"^(?:play|spiel|spiele|put on)\s+(?:the|das|their)\s+(?:whole\s+|entire\s+|ganze\s+)?album\s+(?P<name>.+?)(?:\s+(?:by|von)\s+(?P<by>.+?))?(?:\s+(?:on|auf|in)\s+(?P<player>spotify|sonora))?$"
    ));
    if let Some(c) = ALBUM.captures(&normalized) {
        let mut args = json!({"action": "play", "album_name": &c["name"]});
        for (key, group) in [("artist_name", "by"), ("player_preference", "player")] {
            if let Some(said) = c.name(group) {
                args[key] = json!(said.as_str());
            }
        }
        return Some(Intent::Tool { name: "control_music", args });
    }
    if let Some(Intent::Tool { name: name @ ("control_music" | crate::missing::TOOL), mut args }) = intents::parse_as_said(text) {
        // ("Play Bohemian Rhapsody from the beginning" was a song by "the beginning": there it begins anyway.)
        if args["artist_name"].as_str().is_some_and(|by| matches!(by, "the beginning" | "the start" | "the top" | "vorne" | "vorn" | "anfang an")) {
            args.as_object_mut().map(|args| args.remove("artist_name"));
        }
        return Some(Intent::Tool { name, args });
    }
    static PLAY: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::Regex::new(
        r"^(?:play|spiel|spiele|put on)\s+(?:the song\s+|the track\s+|das lied\s+)?(.+?)(?:\s+(?:on|auf|in)\s+(spotify|sonora))?$"
    ).expect("music request expression"));
    let captures = PLAY.captures(&normalized)?;
    let mut name = captures[1].trim().to_string();
    if matches!(name.as_str(), "a specific playlist" | "a song" | "something" | "anything") {
        return Some(Intent::Answer("Certainly, Sir. Which song or playlist?".into()));
    }
    let mut args = json!({"action":"play"});
    if let Some(player) = captures.get(2) { args["player_preference"] = json!(player.as_str()); }
    if let Some((song, list)) = name.rsplit_once(" in ").filter(|(_, list)| {
        list.contains("playlist") || list.replace([' ', '\''], "") == "jaysrock"
    }) {
        args["song_name"] = json!(song.trim());
        args["playlist_name"] = json!(list.trim().trim_start_matches("my ").trim_start_matches("playlist ").trim_end_matches(" playlist"));
    } else if name.replace([' ', '\''], "") == "jaysrock" {
        args["playlist_name"] = json!(name);
    } else {
        if let Some((song, artist)) = name.rsplit_once(" by ") {
            args["artist_name"] = json!(artist);
            name = song.to_string();
        }
        if name.split_whitespace().count() < 2 { return None; }
        // ("The live version of Bohemian Rhapsody" is found as "Bohemian Rhapsody live".)
        static VERSION: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| crate::pattern::re(r"^(?:the|a|an|die|eine)\s+(live|acoustic|instrumental|studio|extended|unplugged|akustik|akustische)[ -]?version\s+(?:of|von)\s+(.+)$"));
        if let Some(c) = VERSION.captures(&name) {
            name = format!("{} {}", &c[2], &c[1]);
        }
        args["song_name"] = json!(name);
    }
    Some(Intent::Tool { name: "control_music", args })
}

/// Tool calls a model writes as bracketed text ("[get_calendar_schedule date_or_range=\"tomorrow\"]",
/// "[check_unread_emails]") — held back while the bracket is open, never spoken, and run.
#[derive(Default)]
struct PseudoCallFilter {
    inside: bool,
    pending: String,
    captured: Vec<Value>,
}

impl PseudoCallFilter {
    fn push(&mut self, chunk: &str, known: &std::collections::HashSet<String>) -> String {
        let mut out = String::new();
        for c in chunk.chars() {
            if self.inside {
                self.pending.push(c);
                if c == ']' {
                    self.inside = false;
                    let body = std::mem::take(&mut self.pending);
                    match pseudo_call(&body[1..body.len() - 1], known) {
                        Some(call) => self.captured.push(call),
                        None => out.push_str(&body),
                    }
                } else if self.pending.len() > 400 {
                    // Not a call: an ordinary bracket in prose.
                    self.inside = false;
                    out.push_str(&std::mem::take(&mut self.pending));
                }
            } else if c == '[' {
                self.inside = true;
                self.pending.push(c);
            } else {
                out.push(c);
            }
        }
        out
    }

    fn finish(&mut self) -> String {
        self.inside = false;
        std::mem::take(&mut self.pending)
    }
}

/// "get_calendar_schedule date_or_range=\"tomorrow\"", "tool_call: check_unread_emails",
/// "check_school_schedule(target_date='friday')", "recall_memories {\"query\": \"x\"}".
fn pseudo_call(body: &str, known: &std::collections::HashSet<String>) -> Option<Value> {
    static PAIR: std::sync::LazyLock<crate::pattern::Regex> = std::sync::LazyLock::new(|| {
        crate::pattern::Regex::new(r#"(\w+)\s*[=:]\s*(?:"([^"]*)"|'([^']*)'|([^\s,)]+))"#).expect("valid pseudo-call argument regex")
    });
    let b = body.trim();
    let b = ["tool_call:", "tool call:", "call:", "function:", "tool:", "calling"].iter().find_map(|p| b.strip_prefix(p)).unwrap_or(b).trim();
    let name: String = b.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    if name.is_empty() || !known.contains(&name) {
        return None;
    }
    let rest = b[name.len()..].trim().trim_start_matches('(').trim_end_matches(')').trim();
    let args = if rest.starts_with('{') {
        serde_json::from_str::<Value>(rest).ok().filter(Value::is_object).unwrap_or_else(|| json!({}))
    } else {
        let mut map = serde_json::Map::new();
        for c in PAIR.captures_iter(rest) {
            let raw = c.get(2).or(c.get(3)).or(c.get(4)).map(|m| m.as_str()).unwrap_or("");
            let value = match raw {
                "true" => json!(true),
                "false" => json!(false),
                v if v.parse::<i64>().is_ok() => json!(v.parse::<i64>().unwrap_or(0)),
                v => json!(v),
            };
            map.insert(c[1].to_string(), value);
        }
        Value::Object(map)
    };
    Some(json!({ "function": { "name": name, "arguments": args } }))
}

/// Tools whose result the LLM phrases (re-run by "what about the day after?").
fn static_data_tool(name: &str) -> Option<&'static str> {
    const NAMES: &[&str] = &["check_school_schedule", "get_calendar_schedule", "get_precise_location_weather", "check_ride_and_commute_status"];
    NAMES.iter().copied().find(|n| *n == name)
}

/// Tool result as stored in history. The trailing reminder sits right where small models pay
/// most attention: German web results otherwise pull qwen-7B into answering in German.
fn tool_message(name: &str, output: &str) -> Value {
    let limit = if matches!(name, "web_search" | "read_webpage" | "inspect_own_source" | "read_screen" | "inspect_screen_or_selection" | "clipboard" | "search_conversation") {
        LONG_TOOL_RESULT_LIMIT
    } else {
        TOOL_RESULT_LIMIT
    };
    json!({
        "role": "tool",
        "tool_name": name,
        "content": format!(
            "{}\n{}\n\nAnswer Sir in British English only: one to three spoken sentences, no links, lists or markdown.",
            crate::intent_engine::tool_marker(name),
            truncate(output, limit)
        )
    })
}

/// Puts the per-turn context block in front of the newest user message (request only).
fn with_live_context(messages: &mut [Value], live: &str) {
    if let Some(m) = messages.iter_mut().rev().find(|m| m["role"] == "user") {
        if let Some(content) = m["content"].as_str() {
            m["content"] = json!(format!("{}\n\n{content}", live.trim()).trim_start());
        }
    }
}

/// The start of a streamed reply that may be a tool call written as JSON (`{…}` or `[{…}]`); a
/// bracketed note is not one (the meta filter removes those).
/// What a reply turns out to be once the model has stopped (`sanitize_jai_response`).
#[derive(Debug, Clone, PartialEq)]
pub enum ReplyVerdict {
    /// A real sentence: shown and spoken as it is.
    Clean,
    /// A tool call written as plain text ("control_jai_interface hide_panel"): run it.
    ToolCall(Value),
    /// A raw identifier of no tool, JSON debris or a broken sub-word token ("portun",
    /// "control_gui_aspect" with no such tool): never shown, never spoken.
    Garbage,
}

/// One-word replies that are real answers, not a broken token.
const ONE_WORD_REPLIES: &[&str] = &[
    "yes", "no", "done", "ok", "okay", "sure", "certainly", "indeed", "noted", "understood", "right", "correct", "absolutely", "hello", "hi",
    "thanks", "goodbye", "ready", "online", "listening", "affirmative", "negative", "nope", "yep", "ja", "nein", "gerne", "erledigt",
];

/// Whether a line names one of his tools ("configure_interface moves me"); a file called
/// "my_notes.txt" is no tool.
fn names_a_tool(text: &str) -> bool {
    text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| is_identifier(w) && tools::built_in(w))
}

/// A snake_case identifier ("control_gui_aspect", "hide_panel").
fn is_identifier(word: &str) -> bool {
    let mut parts = word.split('_');
    word.contains('_')
        && word.starts_with(|c: char| c.is_ascii_lowercase())
        && parts.all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}

/// The arguments of a tool call written as words after its name: `key=value` pairs, values one of
/// the schema's enums ("hide_panel" → `action`), else the first required string parameter.
fn args_from_words(words: &[&str], schema: &Value) -> Value {
    let props = schema["function"]["parameters"]["properties"].as_object().cloned().unwrap_or_default();
    let required: Vec<String> = schema["function"]["parameters"]["required"].as_array().map(|r| r.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
    let mut args = serde_json::Map::new();
    for raw in words {
        let word = raw.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | '.' | '(' | ')'));
        if word.is_empty() {
            continue;
        }
        if let Some((k, v)) = word.split_once('=').or_else(|| word.split_once(':')) {
            let v = v.trim_matches(|c: char| matches!(c, '"' | '\''));
            if props.contains_key(k) {
                args.insert(k.to_string(), json!(v));
                continue;
            }
        }
        let in_enum = |p: &Value| p["enum"].as_array().is_some_and(|e| e.iter().any(|x| x == word)) || p["items"]["enum"].as_array().is_some_and(|e| e.iter().any(|x| x == word));
        let key = props.iter().find(|(k, p)| !args.contains_key(*k) && in_enum(p)).map(|(k, _)| k.clone())
            .or_else(|| required.iter().find(|k| !args.contains_key(*k) && props.get(*k).is_some_and(|p| p["type"] == "string")).cloned());
        if let Some(key) = key {
            let array = props.get(&key).is_some_and(|p| p["type"] == "array");
            args.insert(key, if array { json!([word]) } else { json!(word) });
        }
    }
    Value::Object(args)
}

/// The output sanitizer for a reply the stream held back: a known tool's name written as text
/// becomes that tool call, JSON debris, an unknown snake_case identifier or a single broken
/// sub-word token ("portun") is garbage, anything else is a real reply.
pub fn sanitize_jai_response(text: &str, tools: &[Value]) -> ReplyVerdict {
    let t = text.trim().trim_matches(|c: char| matches!(c, '`' | '"' | '\'')).trim();
    if t.is_empty() {
        return ReplyVerdict::Clean;
    }
    if t.starts_with('{') || t.starts_with('[') {
        if let Some(call) = text_tool_calls(t).into_iter().next() {
            return ReplyVerdict::ToolCall(call);
        }
        return if serde_json::from_str::<Value>(t).is_ok() || !t.contains(' ') { ReplyVerdict::Garbage } else { ReplyVerdict::Clean };
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    let first = words[0].trim_end_matches(['.', ',', ':', '(']);
    if is_identifier(first) {
        if let Some(schema) = tools.iter().find(|s| s["function"]["name"] == first) {
            return ReplyVerdict::ToolCall(json!({ "function": { "name": first, "arguments": args_from_words(&words[1..], schema) } }));
        }
        let sentence = t.chars().any(|c| c.is_ascii_uppercase()) || words.len() > 6;
        return if sentence { ReplyVerdict::Clean } else { ReplyVerdict::Garbage };
    }
    if words.len() == 1 {
        let w = t.trim_end_matches(['.', '!', '?']);
        let lowercase_fragment = w.chars().all(|c| c.is_ascii_lowercase()) && (2..=14).contains(&w.len()) && !t.ends_with(['.', '!', '?']);
        if lowercase_fragment && !ONE_WORD_REPLIES.contains(&w) {
            return ReplyVerdict::Garbage;
        }
    }
    // Only identifiers and their arguments ("hide_panel target=orb"): no sentence in it.
    if words.iter().any(|w| is_identifier(w.trim_matches(['.', ',']))) && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || " _=:\"',.[]{}-".contains(c)) {
        return ReplyVerdict::Garbage;
    }
    ReplyVerdict::Clean
}

/// The opening of a reply that may be a tool name or a broken token: a lowercase ASCII word.
fn opens_like_identifier(token: &str) -> bool {
    let t = token.trim_start();
    t.starts_with(|c: char| c.is_ascii_lowercase())
}

/// The held opening still looks like an identifier with arguments (lowercase, short, no sentence).
fn could_be_bare_call(s: &str) -> bool {
    let t = s.trim();
    t.len() <= 160 && t.split_whitespace().count() <= 8 && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || " _=:\"',.-[]{}".contains(c))
}

fn opens_like_json_call(token: &str) -> bool {
    let t = token.trim_start();
    t.starts_with('{') || t.strip_prefix('[').is_some_and(|rest| rest.trim_start().is_empty() || rest.trim_start().starts_with('{'))
}

/// The opening of a reply is long enough to tell its language: five words, or a complete short
/// sentence ("Certainly, Sir.").
fn opening_judgeable(text: &str) -> bool {
    let words = text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
    words >= 5 || (words >= 2 && text.trim_end().ends_with(['.', '!', '?']))
}

/// Function words that only German uses (none of them is also an English word).
const GERMAN_REPLY_WORDS: &[&str] = &[
    "ich", "nicht", "und", "der", "das", "ist", "natürlich", "gerne", "bitte", "ihnen", "auf", "deutsch", "mit", "für", "eine", "einen",
    "habe", "werde", "kann", "wird", "sind", "ihre", "heute", "morgen", "selbstverständlich", "sehr", "gut", "jetzt", "schon", "noch", "auch",
    "dass", "wenn", "aber", "oder", "wie", "keine", "kein", "mein", "dein", "ja", "nein", "erledigt", "gemacht", "verstanden", "von", "es",
    // (And the words of a German answer's figures.)
    "etwa", "genau", "dauert", "beträgt", "gibt", "liegt", "wurde", "einem", "einer", "zum", "zur", "nach", "durch", "weil", "nur", "mehr", "viele",
    "zwei", "drei", "vier", "zehn", "tage", "jahre", "stunden", "minuten", "sekunden", "einwohner", "laut", "hat", "haben", "dem", "wurden", "waren", "zwischen", "seit", "vom", "beim", "schrieb", "geschrieben", "erfunden", "gebaut", "geboren",
];

/// The text without what stands in double quotation marks ("…", “…”, „…“, «…»). A mark that
/// never closes quotes nothing.
fn without_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut quoted: Option<(String, &[char])> = None;
    for c in text.chars() {
        match &mut quoted {
            Some((_, ends)) if ends.contains(&c) => {
                quoted = None;
                out.push(' ');
            }
            Some((held, _)) => held.push(c),
            None => match c {
                '"' => quoted = Some((String::new(), &['"'])),
                '\u{201C}' => quoted = Some((String::new(), &['\u{201D}'])),
                '\u{201E}' => quoted = Some((String::new(), &['\u{201C}', '\u{201D}'])),
                '\u{00AB}' => quoted = Some((String::new(), &['\u{00BB}'])),
                _ => out.push(c),
            },
        }
    }
    if let Some((held, _)) = quoted {
        out.push_str(&held);
    }
    out
}

/// A reply (or its opening) written in German: two German function words, or an umlaut together
/// with one. German names alone ("Herr Müller in Raum 204") do not count.
fn looks_german_reply(text: &str) -> bool {
    // What stands in quotation marks is someone else's words: an English reply that names a
    // German song or reads a German message out is no German reply (the one false start in
    // the log of 2026-11-12 was exactly that).
    let lower = without_quotes(text).to_lowercase();
    let hits = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| GERMAN_REPLY_WORDS.contains(w)).count();
    let umlaut = lower.chars().any(|c| matches!(c, 'ä' | 'ö' | 'ü' | 'ß'));
    hits >= 2 || (umlaut && hits >= 1)
}

/// Sir explicitly asked for German ("speak German for this sentence", "sag es auf Deutsch",
/// "translate that into German"): the only time JAI answers in German.
pub(crate) fn german_requested(text: &str) -> bool {
    let lower = text.to_lowercase();
    // (Whole words: "the politics in Germany" asks for no German.)
    ["in german", "speak german", "into german", "auf deutsch", "sprich deutsch", "rede deutsch", "ins deutsche", "german please"]
        .iter()
        .any(|p| lower.match_indices(p).any(|(at, _)| !lower[at + p.len()..].starts_with(char::is_alphanumeric)))
}

/// Cheap German detector for Sir's words (the live context's language line).
pub(crate) fn looks_german(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.chars().any(|c| matches!(c, 'ä' | 'ö' | 'ü' | 'ß')) {
        return true;
    }
    const WORDS: &[&str] = &[
        "ich", "du", "ist", "nicht", "und", "der", "die", "das", "wie", "was", "wer", "mach", "bitte", "kannst",
        "mir", "mein", "meine", "ein", "eine", "wetter", "heute", "gerade", "jetzt", "öffne", "schließe", "danke",
    ];
    lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| WORDS.contains(w))
        .count()
        >= 2
}

fn is_skill_creation_request(text: &str) -> bool {
    let t = text.to_lowercase();
    [
        "create a skill", "create skill", "make a skill", "build a skill", "new skill", "add a skill", "learn a skill",
        "learn how to", "teach yourself", "erstelle einen skill", "erstell einen skill", "erstelle ein skill",
        "mach einen skill", "neuer skill", "neuen skill", "lerne einen skill", "lerne wie", "bring dir bei",
    ]
    .iter()
    .any(|p| t.contains(p))
}

/// One of his earlier replies as the model reads it again: its first 600 characters, up to the
/// end of a sentence (a feature list of 400 tokens was re-read before every follow-up's answer).
fn earlier_reply(text: &str) -> String {
    let Some((cut, _)) = text.char_indices().nth(600) else { return text.to_string() };
    let head = &text[..cut];
    match head.rfind(['.', '!', '?']) {
        Some(end) => head[..=end].to_string(),
        None => format!("{head}…"),
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect::<String>() + " …[truncated]"
    }
}

/// Tools that read other people's words out: a question in them is none of his. (One of his own such a tool keeps with
/// `focus.note_offer`.)
fn others_speak(tool: &str) -> bool {
    matches!(tool, "check_unread_emails" | "summarize_email" | "search_emails" | "check_whatsapp_messages" | "check_all_communications" | "notification_history" | "clipboard" | "clipboard_history" | "discord_call" | "read_aloud")
        || crate::discord_bot::is_tool(tool)
        || crate::away_mode::is_tool(tool)
        || [crate::party_guests::TOOL, crate::read_later::TOOL, crate::feeds::TOOL, crate::voice_memos::TOOL, crate::whatsapp_media::TOOL, crate::shown_picture::TOOL].contains(&tool)
}

/// What a plain yes to `last`, the reply of this `turn`, carries out: the question it ended with, or what it said it was
/// doing when nothing was done. (Of other people's words, read out, nothing: "Max wrote: Hi. Shall I turn off the PC?")
fn meant_by_yes(turn: &[Value], last: &str) -> Option<intents::ReplyAction> {
    let tools: Vec<&str> = turn.iter().filter(|m| m["role"] == "tool").filter_map(|m| m["tool_name"].as_str()).collect();
    if tools.iter().any(|tool| others_speak(tool)) {
        return None;
    }
    let actions = intents::reply_actions(last);
    actions.iter().rfind(|a| a.offer).or_else(|| tools.is_empty().then(|| actions.first()).flatten()).cloned()
}

/// Tools whose results, errors included, are written as JAI's own lines ("Spoken: …"): read
/// out as they are, never "Done, Sir." or the generic "that didn't work".
fn speaks_for_itself(tool: &str) -> bool {
    crate::discord_bridge::is_tool(tool)
        || crate::discord_bot::is_tool(tool)
        || crate::away_mode::is_tool(tool)
        || crate::watch_and_tell::is_tool(tool)
        || crate::shadow_memory::is_tool(tool)
        || crate::aegis_server_deck::is_tool(tool)
        || crate::window_commands::is_tool(tool)
        || crate::image_viewer::is_tool(tool)
        || crate::webcams::is_tool(tool)
        || crate::street_view::is_tool(tool)
        || crate::model3d::is_tool(tool)
        || crate::kit::is_tool(tool)
        || tool == crate::whatsapp_client::LINK_TOOL
        || tool == crate::close_apps::TOOL
        || tool == crate::stop_activity::TOOL
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum VisibleChange { Window, Playback, Bedtime }

impl VisibleChange {
    fn words(self, turn: usize, quiet: bool, always: bool) -> &'static str {
        if !always && (quiet || self == Self::Playback) { return ""; }
        let choices: &[&str] = match self {
            Self::Bedtime => &["Sleep well, Sir.", "Good night.", "Good night, Sir."],
            _ if always => &["Alright.", "Done, Sir.", "There you are.", "Of course."],
            _ => &["Alright.", "", "There you are, Sir.", "", "Done.", "Of course.", ""],
        };
        choices[turn % choices.len()]
    }
}

fn visible_change(tool: &str, args: &Value, output: &str) -> Option<VisibleChange> {
    if matches!(output, tools::NOT_CARRIED_OUT | tools::ONLY_ASKED) || output.starts_with("Error: ") {
        return None;
    }
    let action = args["action"].as_str().unwrap_or_default();
    let simple = match tool {
        crate::youtube::TOOL if !matches!(action, "list" | "status") => return Some(VisibleChange::Playback),
        crate::situations::TOOL if action == "bedtime" => return Some(VisibleChange::Bedtime),
        crate::situations::TOOL if action != "step_out" && !output.starts_with("No unchanged player") => return Some(VisibleChange::Playback),
        "open_jai_view" => matches!(action, "" | "show" | "open") && matches!(args["view"].as_str(),
            Some("system_stats" | "simulation_lab" | "contacts" | "network_radar" | "disk_map" | "earth")),
        "open_application" => args["open_last_file"] != true && args["app_name"] != crate::apps::PRIVATE_WINDOW
            && !output.starts_with("Started ") && !output.contains(" installed here."),
        "open_website" => args["target_or_query"].as_str().is_none_or(str::is_empty),
        "configure_interface" => args.as_object().is_some_and(|o| o.len() == 1 && o.keys().any(|key| matches!(key.as_str(),
            "mixer_view" | "feature_lab" | "theme_studio" | "core_view" | "text_console" | "history" | "open_settings"))),
        "window_management" | "arrange_jai_window" => action.starts_with("snap_") || matches!(action, "minimize" | "maximize" | "restore" | "resize" | "move"
            | "nudge_left" | "nudge_right" | "nudge_up" | "nudge_down" | "half" | "double" | "wider" | "narrower" | "taller" | "shorter"),
        _ => false,
    };
    simple.then_some(VisibleChange::Window)
}

/// The courtesies a confirmation may consist of on its own.
const ACK_OPENERS: &[&str] = &["done", "right away", "very good", "very well", "certainly", "of course", "as you wish", "at once", "consider it done", "with pleasure", "allow me"];

/// A confirmation without what Sir just said himself: after "move Discord to monitor 2",
/// "Done, Sir. Discord is on Monitor 2." is "Done, Sir." A second sentence that tells him
/// something he did not say (which song was picked, which monitor "the other one" was, what a
/// thing was saved as) stays as it is.
fn brief_ack(line: &str, request: &str) -> String {
    let Some((opener, rest)) = line.split_once(", Sir. ") else { return line.to_string() };
    if !ACK_OPENERS.contains(&opener.to_lowercase().as_str()) || rest.trim().is_empty() {
        return line.to_string();
    }
    let words = |text: &str| -> Vec<String> { text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect() };
    let said = words(request);
    // A word of the reply is his own when he said it (in any form: open / opening, move /
    // moved, maximise / maximised), or when it is one of the small words a sentence is held
    // together with. A number has to be the number he said.
    let his_own = |word: &String| {
        let letters = word.chars().count();
        if word.chars().all(|c| c.is_ascii_digit()) {
            return said.contains(word);
        }
        if letters < 4 {
            return true;
        }
        let stem: String = word.chars().take(4).collect();
        said.iter().any(|s| s.starts_with(&stem))
    };
    if words(rest).iter().all(his_own) {
        format!("{opener}, Sir.")
    } else {
        line.to_string()
    }
}

/// A result's first sentence as his line: "Playing the playlist 'Chill' on Sonora, Sir." (not
/// "Sir, Playing the playlist …", seen in the console on 2026-11-22).
fn with_sir(out: &str) -> String {
    format!("{}, Sir.", first_sentence(out).trim_end_matches(['.', '!', ' ']))
}

/// The first sentence of `text`: up to a line break or the first stop, "!" or "?" that ends one
/// (a space or the end follows it), never a stop inside "e.g.", "3.5" or "J.A.I." (live
/// 2026-11-26: "Brought back 3 views: Protocols, J."). Over 160 characters it is cut after a word.
pub(crate) fn first_sentence(text: &str) -> String {
    let text = text.trim();
    // "J.A.I", "e.g": single letters with stops between them.
    let initials = |before: &str| {
        let word = before.rsplit(char::is_whitespace).next().unwrap_or("").trim_start_matches(|c: char| !c.is_alphanumeric());
        word.contains('.') && word.split('.').all(|part| part.chars().count() == 1 && part.chars().all(char::is_alphabetic))
    };
    let end = text
        .char_indices()
        .find(|&(i, c)| c == '\n' || (matches!(c, '.' | '!' | '?') && text[i + 1..].chars().next().is_none_or(char::is_whitespace) && !initials(&text[..i])))
        .map_or(text.len(), |(i, c)| i + c.len_utf8());
    let sentence = text[..end].trim_end();
    match sentence.char_indices().nth(160) {
        Some((at, _)) => format!("{}…", sentence[..at].rsplit_once(char::is_whitespace).map_or(&sentence[..at], |(head, _)| head).trim_end_matches([',', ';', ':'])),
        None => sentence.to_string(),
    }
}

/// The song a music result names as playing now, without the player's notes after it: "Back in
/// Black by AC/DC" of "… Now playing: Back in Black by AC/DC (playing, 0:00 of 3:51, liked)."
/// (Sir, 2026-11-21: "he shouldnt say the (playing 0:00 of 3:51, liked) thing".)
pub(crate) fn now_song(out: &str) -> Option<&str> {
    let (_, now) = out.split_once("Now playing: ").or_else(|| out.split_once(" \u{2014} now: "))?;
    let now = now.trim_end_matches(['.', ' ']);
    let song = if now.ends_with(')') { now.rsplit_once(" (").map_or(now, |(song, _)| song) } else { now };
    (!song.is_empty()).then_some(song)
}

/// A one-shot English completion outside the conversation (the personal manager's e-mail and
/// worksheet summaries). None when the engine is not ready or the call fails.
pub(crate) async fn one_shot(llm: &LlmRuntime, instruction: &str, text: &str, max_tokens: i32) -> Option<String> {
    llm.wait_ready(Duration::from_secs(10)).await.ok()?;
    let started = Instant::now();
    let content = llm
        .ask(json!([{ "role": "system", "content": instruction }, { "role": "user", "content": text }]), false, max_tokens, 0.2, Duration::from_secs(180))
        .await
        .map_err(|e| warn!("[LLM] One-shot summary failed: {e}"))
        .ok()?;
    // A model that thinks anyway: only what follows its reasoning.
    let answer = content.rsplit_once("</think>").map(|(_, a)| a).unwrap_or(&content).trim().to_string();
    info!("[LLM] One-shot summary in {} ms ({} chars)", started.elapsed().as_millis(), answer.len());
    (!answer.is_empty()).then_some(answer)
}

/// The answer to a question he needs nobody for: the time, the date, a sum.
pub(crate) fn told_at_once(intent: &Intent) -> Option<String> {
    let now = chrono::Local::now();
    match intent {
        Intent::Time => Some(format!("It's {}, Sir.", spoken_time(now))),
        Intent::Date => Some(format!("Today is {}, the {} of {}, Sir.", now.format("%A"), ordinal(now.format("%-d").to_string().parse().unwrap_or(1)), now.format("%B %Y"))),
        Intent::Answer(line) => Some(line.clone()),
        _ => None,
    }
}

fn ordinal(day: u32) -> String {
    let suffix = match (day % 10, day % 100) {
        (1, 11) | (2, 12) | (3, 13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{day}{suffix}")
}

/// "a quarter past two in the afternoon", "twenty to nine in the morning", "14:07" style.
pub(crate) fn spoken_time(now: chrono::DateTime<chrono::Local>) -> String {
    use chrono::Timelike;
    let (h, m) = (now.hour(), now.minute());
    let period = match h {
        0..=11 => "in the morning",
        12..=17 => "in the afternoon",
        _ => "in the evening",
    };
    let h12 = |h: u32| match h % 12 {
        0 => 12,
        x => x,
    };
    // British usage: "ten past two", but "twenty-one minutes to six" for non-multiples of five.
    let mins = |n: u32| if n.is_multiple_of(5) { n.to_string() } else { format!("{n} minute{}", if n == 1 { "" } else { "s" }) };
    // Midnight and noon, not "6 minutes to 12 in the evening".
    let since = if h == 0 { "midnight".to_string() } else { format!("{} {period}", h12(h)) };
    let until = match h + 1 {
        24 => "midnight".to_string(),
        12 => "noon".to_string(),
        next => format!("{} {period}", h12(next)),
    };
    match m {
        0 if h == 0 => "midnight".to_string(),
        0 if h == 12 => "noon".to_string(),
        0 => format!("{} o'clock {period}", h12(h)),
        15 => format!("a quarter past {since}"),
        30 => format!("half past {since}"),
        45 => format!("a quarter to {until}"),
        m if m < 30 => format!("{} past {since}", mins(m)),
        m => format!("{} to {until}", mins(60 - m)),
    }
}

fn spoken_status(t: &crate::telemetry::SystemTelemetry) -> String {
    let mut s = format!(
        "The CPU is at {:.0} percent and memory at {:.0} of {:.0} gigabytes",
        t.cpu_usage_pct, t.ram_used_gb, t.ram_total_gb
    );
    if let Some(g) = &t.gpu {
        if let Some(temp) = g.temperature_c {
            s.push_str(&format!(", the graphics card is running at {temp:.0} degrees"));
        }
        if let (Some(used), Some(total)) = (g.vram_used_mb, g.vram_total_mb) {
            s.push_str(&format!(" with {:.1} of {:.0} gigabytes of video memory in use", used as f32 / 1024.0, total as f32 / 1024.0));
        }
    }
    s.push_str(&format!(". {}", state_of_things(t)));
    s
}

/// How the machine is doing, from what it reads: "nominal" is only said when it is.
fn state_of_things(t: &crate::telemetry::SystemTelemetry) -> &'static str {
    let vram_full = t.gpu.as_ref().is_some_and(|g| matches!((g.vram_used_mb, g.vram_total_mb), (Some(used), Some(total)) if total > 0 && used as f32 / total as f32 >= 0.95));
    if t.cpu_usage_pct >= 90.0 {
        "The processor is working hard, Sir."
    } else if t.ram_usage_pct >= 90.0 {
        "Memory is running short, Sir."
    } else if vram_full {
        "Video memory is nearly full, Sir."
    } else {
        "All systems nominal, Sir."
    }
}

/// The one reading Sir asked for ("show me my RAM usage"), or the whole report.
fn spoken_reading(t: &crate::telemetry::SystemTelemetry, reading: Option<&str>) -> String {
    let gb = |mb: f32| mb / 1024.0;
    match (reading, &t.gpu) {
        (Some("memory"), _) => format!("Memory is at {:.0} of {:.0} gigabytes, Sir.", t.ram_used_gb, t.ram_total_gb),
        (Some("cpu"), _) => match t.cpu_temp_c {
            Some(temp) => format!("The CPU is at {:.0} percent and {temp:.0} degrees, Sir.", t.cpu_usage_pct),
            None => format!("The CPU is at {:.0} percent, Sir.", t.cpu_usage_pct),
        },
        (Some("vram"), Some(g)) => match (g.vram_used_mb, g.vram_total_mb) {
            (Some(used), Some(total)) => format!("Video memory is at {:.1} of {:.0} gigabytes, Sir.", gb(used as f32), gb(total as f32)),
            _ => "The graphics card does not report its video memory, Sir.".to_string(),
        },
        (Some("gpu"), Some(g)) => match (g.temperature_c, g.vram_used_mb, g.vram_total_mb) {
            (Some(temp), Some(used), Some(total)) => format!("The graphics card is running at {temp:.0} degrees with {:.1} of {:.0} gigabytes of video memory in use, Sir.", gb(used as f32), gb(total as f32)),
            (Some(temp), _, _) => format!("The graphics card is running at {temp:.0} degrees, Sir."),
            (None, Some(used), Some(total)) => format!("The graphics card has {:.1} of {:.0} gigabytes of video memory in use, Sir.", gb(used as f32), gb(total as f32)),
            _ => "The graphics card reports nothing right now, Sir.".to_string(),
        },
        (Some("gpu" | "vram"), None) => "I cannot read the graphics card right now, Sir.".to_string(),
        _ => spoken_status(t),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wish_to_hear_a_song_plays_it() {
        for (said, song, by) in [
            ("I want to hear Highway to Hell by AC/DC", "highway to hell", "ac dc"),
            ("Can we listen to Highway to Hell by AC/DC?", "highway to hell", "ac dc"),
            ("Let's hear Highway to Hell by AC/DC now.", "highway to hell", "ac dc"),
            ("Ich will Highway to Hell von AC/DC hören", "highway to hell", "ac dc"),
        ] {
            let Some(Intent::Tool { name: "control_music", args }) = precision_music_intent(said) else { panic!("{said}") };
            assert_eq!((args["action"].as_str(), args["song_name"].as_str(), args["artist_name"].as_str()), (Some("play"), Some(song), Some(by)), "{said}");
        }
        for said in ["I want to hear a story by the brothers Grimm", "I want to hear the news", "Can we hear the kettle", "Put the kettle on", "Put the lights on", "I want to hear what you think", "Ich will nichts mehr davon hören"] {
            assert!(precision_music_intent(said).is_none(), "{said}");
        }
    }

    #[test]
    fn a_question_in_other_peoples_words_is_no_offer_of_his() {
        let turn = |tool: &str| vec![json!({"role": "user", "content": "x"}), tool_message(tool, "…")];
        let reply = "Max wrote: Hi. Shall I close Firefox?";
        assert!(meant_by_yes(&turn("open_website"), reply).is_some_and(|action| action.offer));
        for tool in [crate::party_guests::TOOL, "check_whatsapp_messages", "check_unread_emails", "notification_history", "clipboard"] {
            assert!(meant_by_yes(&turn(tool), reply).is_none(), "{tool}");
        }
    }

    /// Repro 2026-11-21 (jai.log): "play Back in Black" was answered "Sir, Playing the song 'Back
    /// in Black' on Sonora. Now playing: Back in Black by Back In Black (playing, 0:00 of 3:51,
    /// liked)." He says the song; the player's notes stay in the log.
    #[test]
    fn a_timers_length_is_said_to_the_second() {
        for (secs, said) in [(600, "10 minutes"), (150, "2 minutes and 30 seconds"), (61, "1 minute and 1 second"), (45, "45 seconds"), (5400, "1 hour and 30 minutes"), (3630, "1 hour")] {
            assert_eq!(on_the_clock(secs), said);
        }
    }

    /// Beside a game the small ear's word is enough for an order in which nothing has to be
    /// spelled; one that holds a name, a title or a text of Sir's goes to the good ear.
    #[test]
    fn what_the_small_ear_may_hear_alone() {
        for plain in [
            "what time is it", "what's the date today", "volume 20", "louder", "pause", "next song", "mute", "mute yourself", "cancel the timer", "set a timer for five minutes", "take a screenshot",
            "clip that", "how are my frames", "stop", "wie spät ist es", "lauter", "Pause bitte",
        ] {
            assert!(nothing_to_spell(plain), "{plain}: {:?}", fast_as_said(plain).is_some());
        }
        for spelled in [
            "play Painkiller by Judas Priest", "open Musterprogramm", "remind me at 8 to call Max Mustermann", "text Max I'm late", "how tall is the Eiffel Tower", "tell me a story", "search for black holes",
            "what's the weather in Musterstadt tomorrow", "what is 12 times 14", "add oat milk to my shopping list", "", "volume 40", "set a timer for fifteen minutes", "stell einen Timer auf 50 Minuten",
        ] {
            assert!(!nothing_to_spell(spelled), "{spelled}");
        }
    }

    #[test]
    fn a_started_song_is_said_without_the_players_notes() {
        let sonora = "Playing the song 'Back in Black' on Sonora. Now playing: Back in Black by AC/DC (playing, 0:00 of 3:51, liked).";
        assert_eq!(now_song(sonora), Some("Back in Black by AC/DC"));
        assert_eq!(now_song("Playing Chill on Spotify \u{2014} now: Song (Live) by Max Mustermann (Spotify, playing)."), Some("Song (Live) by Max Mustermann"));
        assert_eq!(now_song("Now playing: Untitled."), Some("Untitled"));
        assert_eq!(now_song("Sonora took the song; it is starting."), None);
        // Repro 2026-11-22 (Sir's screenshot): "Sir, Playing the playlist 'Jays Focus' on Sonora."
        let playlist = "Playing the playlist 'Chill' on Sonora. Now playing: Virtual Insanity by Jamiroquai (playing, 0:00 of 3:47, liked).";
        assert_eq!(with_sir(playlist), "Playing the playlist 'Chill' on Sonora, Sir.");
    }

    /// Repro 2026-11-20 (a silent session): "turn the volume down on Max's computer" set this
    /// PC's master volume to 100 %. The turn asked the feature router, which knows no other PC,
    /// so the mixer came next and read "Max's" as "max".
    #[test]
    fn an_order_for_another_pc_is_taken_before_every_router_of_this_one() {
        for said in ["turn the volume down on Max's computer", "mute Max's PC", "stop the music on Max's PC", "pause the music on Max's laptop", "open the earth on Max's PC", "shut down Max's PC"] {
            let Some(Fast::Intent(Intent::Tool { name: "other_pc", args })) = fast_before_the_parser(said) else { panic!("{said} is not sent to Max's PC") };
            assert_eq!(args["names"][1], "max", "{said}");
            // (Nor do this PC's players stop before the turn: `JAI::dispatch_turn`.)
            assert!(!intents::is_media_stop(said), "{said}");
        }
        assert!(intents::is_media_stop("stop the music"));
    }

    /// Repro 2026-11-03: under GPU contention the first token took > 45 s, so every LLM turn got
    /// "my language core is still warming up" at 4.5 s and the canned standby line at 45 s.
    #[test]
    fn a_slow_engine_is_waited_for_and_never_called_warming_up() {
        // The CPU brain (3.6.0) loads in seconds, so 90 s stands well past the repro's 45 s.
        assert!(COLD_START_WINDOW >= Duration::from_secs(60), "first-token window {COLD_START_WINDOW:?}");
        for line in [COLD_START_FALLBACK, &deterministic_fallback("what is the meaning of life")] {
            assert!(!line.to_lowercase().contains("warm"), "{line}");
        }
    }

    #[test]
    fn visible_context_keeps_questions_failures_and_useful_details_audible() {
        let visible = |name, args: Value, output| visible_change(name, &args, output);
        assert_eq!(visible("open_application", json!({"app_name":"editor"}), "Opened editor"), Some(VisibleChange::Window));
        assert!(visible("open_application", json!({}), "Started editor").is_none());
        assert!(visible("open_application", json!({}), tools::NOT_CARRIED_OUT).is_none());
        assert!(visible("open_jai_view", json!({"view":"mobile_qr"}), "Pairing instructions").is_none());
        assert!(visible("open_jai_view", json!({"view":"live"}), "Rain at noon").is_none());
        assert!(visible("open_jai_view", json!({"view":"earth","action":"find"}), "Found").is_none());
        assert!(visible("open_jai_view", json!({"view":"system_stats"}), "Error: no display").is_none());
        assert!(visible(crate::youtube::TOOL, json!({"action":"status"}), "Title").is_none());
        assert!(visible("configure_interface", json!({"text_console":true, "other":false}), "Details").is_none());
        let window = visible("configure_interface", json!({"mixer_view":true}), "Mixer").unwrap();
        let replies: Vec<_> = (0..7).map(|i| window.words(i, false, false)).collect();
        assert!(replies.contains(&"") && replies.contains(&"Alright."));
        assert!(replies.windows(2).all(|p| p[0] != p[1]));
        for i in 0..7 {
            assert_eq!(window.words(i, true, false), "");
            assert!(!window.words(i, true, true).is_empty());
            assert_eq!(VisibleChange::Playback.words(i, false, false), "");
        }
    }

    #[test]
    fn contextual_reads_stay_with_the_preceding_question_only() {
        let mut history = History { messages: Vec::new(), max_turns: 6, dropped: Vec::new() };
        let prior = |tool: &str| json!({"role":"assistant","tool_calls":[{"function":{"name":tool,"arguments":{"date_or_range":"today"}}}]});
        history.push(json!({"role":"user","content":"What's in my calendar today?"}));
        history.push(prior("get_calendar_schedule"));
        history.push(tool_message("get_calendar_schedule", "No events"));
        let (said, tool, args) = history.previous_read(3).unwrap();
        assert_eq!(said, "What's in my calendar today?");
        assert_eq!(tool, "get_calendar_schedule");
        assert_eq!(args["date_or_range"], "today");
        history.push(json!({"role":"user","content":"Something different"}));
        assert!(history.previous_read(4).is_none());
        for tool in ["open_application", "web_search", "read_text_file"] {
            history.messages.truncate(4);
            history.push(prior(tool));
            history.push(tool_message(tool, "Done"));
            assert!(history.previous_read(6).is_none());
        }
        assert!(crate::examples::continues_read("And for the following week?"));
        assert!(crate::examples::continues_read("Und morgen?"));
        assert!(!crate::examples::continues_read("Open the calculator."));
    }

    #[test]
    fn playlist_entry_requests_route_to_direct_playback() {
        let args = |text: &str| match precision_music_intent(text) {
            Some(Intent::Tool { name: "control_music", args }) => args,
            other => panic!("{text}: {other:?}"),
        };
        let a = args("Play Back in Black from my playlist JaysRock in Sonora without using search");
        assert_eq!((a["action"].as_str(), a["song_name"].as_str(), a["playlist_name"].as_str(), a["player_preference"].as_str()), (Some("play_from_playlist"), Some("back in black"), Some("jaysrock"), Some("sonora")));
        let de = args("Spiel Thunderstruck aus meiner Playlist Jays Rock");
        assert_eq!((de["action"].as_str(), de["song_name"].as_str()), (Some("play_from_playlist"), Some("thunderstruck")));
        assert_eq!(args("play Highway to Hell in my playlist JaysRock")["action"], "play_from_playlist");
        assert_eq!(args("play the song Something from my playlist Gym")["song_name"], "something");
        assert_eq!(args("spiel Musik aus meiner Playlist Gym"), json!({"action": "play", "playlist_name": "gym"}));
        // (Sir, 2026-11-26: "play a random song from my Focus playlist" started the playlist.)
        for (said, list) in [("Play a random song from my Focus playlist", "focus"), ("play me any song from my playlist Focus", "focus"), ("Spiel ein zufälliges Lied aus meiner Focus Playlist", "focus"), ("play a random track from Jays Rock", "jays rock")] {
            let a = args(said);
            assert_eq!((a["action"].as_str(), a["song_name"].as_str(), a["playlist_name"].as_str()), (Some("play_from_playlist"), Some("random"), Some(list)), "{said}");
        }
        // (And nothing before it in a turn takes it for the playlist itself.)
        let (tool, a) = crate::phrasings::route("Jay, play a random song from my Focus playlist.").expect("routed");
        assert_eq!((tool.as_str(), a["song_name"].as_str()), ("control_music", Some("random")));
    }

    #[test]
    fn exit_and_close_replies_are_crisp() {
        assert!(SIGN_OFF.starts_with("Shutting down now. Goodbye, Sir."));
        assert_eq!(crate::intent_engine::WINDOWS_CLOSED_REPLY, "Right away, Sir. All secondary windows have been closed.");
    }

    #[test]
    fn think_filter_strips_blocks_across_chunks() {
        let mut f = ThinkFilter::default();
        let mut out = String::new();
        for chunk in ["Hello <thi", "nk>secret plan</th", "ink> Sir.", " Done <", "b>"] {
            out.push_str(&f.push(chunk));
        }
        out.push_str(&f.pending);
        assert_eq!(out, "Hello  Sir. Done <b>");
    }

    #[test]
    fn text_form_tool_calls_are_recovered_and_never_spoken() {
        let mut f = ToolTagFilter::default();
        let mut spoken = String::new();
        for chunk in ["Right away, Sir. <tool", "_call>{\"name\": \"spawn_native_window\", ", "\"arguments\": {\"live\": \"pc_stats\"}}</tool_", "call> Done."] {
            spoken.push_str(&f.push(chunk));
        }
        spoken.push_str(&f.finish());
        assert_eq!(spoken, "Right away, Sir.  Done.");
        assert_eq!(f.captured.len(), 1);
        let calls = text_tool_calls(&f.captured[0]);
        assert_eq!(calls, vec![json!({"function": {"name": "spawn_native_window", "arguments": {"live": "pc_stats"}}})]);
        // Bare JSON, the OpenAI shape, a list, and plain prose.
        assert_eq!(text_tool_calls(r#"{"function": {"name": "control_music", "parameters": {"action": "pause"}}}"#)[0]["function"]["arguments"]["action"], "pause");
        assert_eq!(text_tool_calls(r#"[{"name": "a", "arguments": {}}, {"name": "b"}]"#).len(), 2);
        assert!(text_tool_calls("{ this is not json").is_empty());
        // The output sanitizer (Sir's screenshots: "control_gui_aspect", "control_jai_interface
        // hide_panel", "portun").
        let tools = vec![
            json!({"function": {"name": "control_jai_interface", "parameters": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["declutter", "hide_panel", "show_panel"]},
                "target_panel": {"type": "array", "items": {"type": "string", "enum": ["telemetry", "orb"]}}}, "required": ["action"]}}}),
            json!({"function": {"name": "configure_interface", "parameters": {"type": "object", "properties": {"core_view": {"type": "boolean"}}}}}),
        ];
        assert_eq!(
            sanitize_jai_response("control_jai_interface hide_panel", &tools),
            ReplyVerdict::ToolCall(json!({"function": {"name": "control_jai_interface", "arguments": {"action": "hide_panel"}}}))
        );
        assert_eq!(
            sanitize_jai_response("control_jai_interface show_panel telemetry", &tools),
            ReplyVerdict::ToolCall(json!({"function": {"name": "control_jai_interface", "arguments": {"action": "show_panel", "target_panel": ["telemetry"]}}}))
        );
        assert_eq!(sanitize_jai_response("control_gui_aspect", &tools), ReplyVerdict::Garbage, "no such tool: dropped");
        assert_eq!(sanitize_jai_response("portun", &tools), ReplyVerdict::Garbage, "a broken sub-word token");
        assert_eq!(sanitize_jai_response("hide_panel target=orb", &tools), ReplyVerdict::Garbage);
        assert_eq!(sanitize_jai_response(r#"{"answer": 42}"#, &tools), ReplyVerdict::Garbage, "JSON debris");
        assert!(matches!(sanitize_jai_response(r#"{"name": "configure_interface", "arguments": {"core_view": false}}"#, &tools), ReplyVerdict::ToolCall(_)));
        for clean in ["Core view hidden, Sir.", "yes", "Done.", "sure thing, Sir.", "Opening Spotify, Sir.", "{curly} is how you write a set"] {
            assert_eq!(sanitize_jai_response(clean, &tools), ReplyVerdict::Clean, "{clean}");
        }
        // The stream holds a lowercase opening until it reads as a sentence.
        assert!(opens_like_identifier("control") && opens_like_identifier(" portun") && !opens_like_identifier("Certainly"));
        assert!(could_be_bare_call("control_jai_interface hide_") && !could_be_bare_call("sure thing, Sir"));
        assert!(text_tool_calls(r#"{"answer": 42}"#).is_empty());
        assert_eq!(static_tool("spawn_native_window"), Some("spawn_native_window"));
        assert_eq!((static_tool(crate::day_plan::TOOL), static_tool("read_aloud")), (Some("day_plan"), Some("read_aloud")), "his kit's questions");
        assert_eq!(static_tool("shutdown_jai"), None, "an offer never quits JAI");
    }

    #[test]
    fn bracketed_pseudo_calls_are_run_not_spoken() {
        let known: std::collections::HashSet<String> = ["get_calendar_schedule", "check_unread_emails", "recall_memories"].iter().map(|s| s.to_string()).collect();
        let mut f = PseudoCallFilter::default();
        let mut said = String::new();
        for chunk in ["Let me check. [get_cal", "endar_schedule date_or_range=\"tomorrow\"] ", "Here [1] it is. [check_unread_emails]"] {
            said.push_str(&f.push(chunk, &known));
        }
        said.push_str(&f.finish());
        assert_eq!(said, "Let me check.  Here [1] it is. ");
        assert_eq!(f.captured.len(), 2);
        assert_eq!(f.captured[0]["function"]["arguments"]["date_or_range"], "tomorrow");
        assert_eq!(pseudo_call("recall_memories(category='schedule', limit=3)", &known).unwrap()["function"]["arguments"]["limit"], 3);
        assert!(pseudo_call("not_a_tool x=1", &known).is_none());
    }

    #[test]
    fn history_trims_in_chunks_at_user_boundaries() {
        let mut h = History { messages: Vec::new(), max_turns: 15, dropped: Vec::new() };
        for i in 0..16 {
            h.push(json!({"role": "user", "content": format!("u{i}")}));
            h.push(json!({"role": "assistant", "content": format!("a{i}")}));
        }
        h.trim();
        assert_eq!(h.user_turns(), 10);
        assert_eq!(h.messages[0]["role"], "user");
        assert_eq!(h.messages[0]["content"], "u6");
        // Within the limit nothing changes (stable prefix).
        let before = h.messages.len();
        h.push(json!({"role": "user", "content": "x"}));
        h.trim();
        assert_eq!(h.messages.len(), before + 1);
    }

    #[test]
    fn finished_actions_compact_once_and_follow_up_data_stays_intact() {
        let data = tool_message("web_search", "A result for the next question.");
        let mut history = History {
            messages: vec![tool_message("control_music", "Paused."), tool_message("open_application", "Error: unavailable."), data.clone()],
            max_turns: 20,
            dropped: Vec::new(),
        };
        assert_eq!(history.compact_completed_actions(), 2);
        assert_eq!(history.compact_completed_actions(), 0);
        assert!(history.messages[0]["content"].as_str().unwrap().contains("control_music done"));
        assert!(history.messages[1]["content"].as_str().unwrap().contains("open_application failed"));
        assert_eq!(history.messages[2], data);
    }

    #[test]
    fn a_dry_run_never_pushes_sirs_turns_out_of_the_window() {
        let mut h = History { messages: Vec::new(), max_turns: 15, dropped: Vec::new() };
        for i in 0..10 {
            h.push(json!({"role": "user", "content": format!("real {i}")}));
            h.push(json!({"role": "assistant", "content": "Done, Sir."}));
        }
        let mark = h.messages.len();
        // The start-up warm-up: sixty dry turns, four windows' worth.
        let rt = tokio::runtime::Builder::new_current_thread().build().unwrap();
        rt.block_on(crate::live_self_tester::record(Box::pin(async {
            for i in 0..60 {
                h.push(json!({"role": "user", "content": format!("dry {i}")}));
                h.trim();
            }
        })));
        assert!(h.dropped.is_empty(), "nothing waits to be summarised by the model");
        // The roll-back takes the dry turns off the end: Sir's conversation is as it was.
        h.messages.truncate(mark);
        assert_eq!((h.messages.len(), h.user_turns()), (20, 10));
        assert_eq!(h.messages[0]["content"], "real 0");
        // Outside a dry run the window trims as before.
        for i in 0..6 {
            h.push(json!({"role": "user", "content": format!("later {i}")}));
            h.trim();
        }
        assert_eq!(h.user_turns(), 10);
        assert!(!h.dropped.is_empty());
    }

    #[test]
    fn spoken_time_and_ordinals() {
        use chrono::TimeZone;
        let t = |h, m| chrono::Local.with_ymd_and_hms(2026, 10, 20, h, m, 0).unwrap();
        assert_eq!(spoken_time(t(14, 15)), "a quarter past 2 in the afternoon");
        assert_eq!(spoken_time(t(8, 40)), "20 to 9 in the morning");
        assert_eq!(spoken_time(t(17, 39)), "21 minutes to 6 in the afternoon");
        assert_eq!(spoken_time(t(9, 1)), "1 minute past 9 in the morning");
        assert_eq!(spoken_time(t(0, 0)), "midnight");
        assert_eq!(spoken_time(t(12, 0)), "noon");
        assert_eq!(spoken_time(t(23, 45)), "a quarter to midnight");
        assert_eq!(spoken_time(t(23, 54)), "6 minutes to midnight");
        assert_eq!(spoken_time(t(11, 40)), "20 to noon");
        assert_eq!(spoken_time(t(0, 30)), "half past midnight");
        assert_eq!(spoken_time(t(12, 30)), "half past 12 in the afternoon");
        assert_eq!(spoken_time(t(12, 40)), "20 to 1 in the afternoon");
        assert_eq!(ordinal(1), "1st");
        assert_eq!(ordinal(12), "12th");
        assert_eq!(ordinal(22), "22nd");
    }

    #[test]
    fn german_detection_for_language_reminder() {
        assert!(looks_german("Wie ist das Wetter gerade in Berlin?"));
        assert!(looks_german("Öffne Spotify"));
        assert!(looks_german("Kannst du mir bitte helfen"));
        assert!(!looks_german("What is the weather in Berlin?"));
        assert!(!looks_german("Open the door"));
    }

    #[test]
    fn german_openings_are_caught_but_german_names_are_not() {
        assert!(looks_german_reply("Natürlich, ich antworte auf Deutsch"));
        assert!(looks_german_reply("Ich habe das erledigt."));
        assert!(!looks_german_reply("Your next lesson is Mathe with Herr Müller in Raum 204, Sir."));
        assert!(!looks_german_reply("Certainly, Sir. The Audio Devices panel is hidden."));
        // A short German answer (live 2026-11-26, to "Was ist die Hauptstadt von Kanada?").
        assert!(looks_german_reply("Die Hauptstadt von Kanada ist Ottawa."));
        assert!(looks_german_reply("Es ist 13 Uhr."));
        assert!(!looks_german_reply("Wernher von Braun built the Saturn V, Sir."));
        // Live 2026-12-02, to "wie viele Tage hat ein Schaltjahr": an English article, then German.
        assert!(looks_german_reply("A Schaltjahr dauert 365,2425 Tage,"));
        assert!(looks_german_reply("A Schaltjahr dauert genau 365,2425"));
        assert!(!looks_german_reply("A Schaltjahr, a leap year, has 366 days, Sir."));
        // A confirmation leaves out what Sir said himself, and keeps what he did not say.
        assert_eq!(brief_ack("Done, Sir. Discord is on Monitor 2.", "move discord to monitor 2"), "Done, Sir.");
        assert_eq!(brief_ack("Right away, Sir. Opening Discord.", "Open Discord"), "Right away, Sir.");
        assert_eq!(brief_ack("Done, Sir. It is maximised.", "maximise it"), "Done, Sir.");
        assert_eq!(brief_ack("Done, Sir. Discord is on Monitor 2.", "move discord to the other monitor"), "Done, Sir. Discord is on Monitor 2.", "which monitor it was is news");
        assert_eq!(brief_ack("Allow me, Sir. Playing Thunderstruck by AC/DC.", "play something"), "Allow me, Sir. Playing Thunderstruck by AC/DC.");
        assert_eq!(brief_ack("Very good, Sir. Your current setup is saved as the Movie Night Protocol.", "save this layout as movie night"), "Very good, Sir. Your current setup is saved as the Movie Night Protocol.");
        assert_eq!(brief_ack("Paused, Sir.", "pause the music"), "Paused, Sir.");
        assert_eq!(brief_ack("Volume at 45 percent, Sir.", "louder"), "Volume at 45 percent, Sir.");
        // A quoted German title or message in an English reply is someone else's words.
        assert!(!looks_german_reply("Now playing \"Ich und mein Holz\" by 257ers, Sir."));
        assert!(!looks_german_reply("The message reads \u{201E}Das ist nicht gut, ich komme morgen\u{201C}, Sir."));
        assert!(looks_german_reply("Ich habe \"Thunderstruck\" gestartet."));
        // A mark that never closes quotes nothing.
        assert!(looks_german_reply("\"Natürlich, das ist erledigt"));
        assert_eq!(without_quotes("He said \"guten Tag\" and left"), "He said   and left");
        assert!(german_requested("Speak German for this sentence"));
        assert!(german_requested("Sag das bitte auf Deutsch"));
        assert!(!german_requested("Wie spät ist es?"));
        // The country is no request for the language (it switched the lock off, 2026-11-19).
        assert!(!german_requested("Jay gives me your opinion on the current politics in Germany."));
        assert!(!german_requested("What is the weather in Germany's capital?"));
        assert!(german_requested("What is that in German?"));
        assert!(opening_judgeable("Certainly, Sir."));
        assert!(!opening_judgeable("Natürlich, ich"));
        assert!(opening_judgeable("Natürlich, ich antworte auf Deutsch"));
    }

    #[test]
    fn json_calls_are_held_but_bracketed_notes_are_not() {
        assert!(opens_like_json_call("{\"name\": \"x\"}"));
        assert!(opens_like_json_call(" [{\"name\": \"x\"}]"));
        assert!(!opens_like_json_call("[Answered your request with varied phrasing as per instructions.]"));
        assert!(!opens_like_json_call("Right away, Sir."));
    }

    #[test]
    fn near_duplicate_replies_leave_the_context_window() {
        let mut h = History { messages: Vec::new(), max_turns: 20, dropped: Vec::new() };
        h.push(json!({"role": "user", "content": "remove the audio devices tab"}));
        h.push(json!({"role": "assistant", "content": "On it. I'll remove the Audio Devices tab from the main window, Sir."}));
        h.push(json!({"role": "user", "content": "yes"}));
        h.push(json!({"role": "assistant", "content": "Certainly, Sir. I'll remove the Audio Devices tab from the main window."}));
        h.push(json!({"role": "user", "content": "what classes do I have today?"}));
        assert_eq!(h.purge_repeats(), 1);
        assert_eq!(h.messages.len(), 4);
        assert_eq!(h.messages[2]["content"], "Certainly, Sir. I'll remove the Audio Devices tab from the main window.", "the newer copy stays");
        assert_eq!(h.purge_repeats(), 0, "unrelated replies stay");
    }

    #[test]
    fn exam_answers_never_swallow_commands() {
        for text in ["close ur self", "Pause", "Open Spotify", "Stop", "JAI, shut down", "Text Max that I'm late", "When is my next test?", "What's the last note?", "What's 200 euros in dollars?", "Got any new messages?"] {
            assert!(is_command_not_answer(text), "{text}");
        }
        for text in ["Chlorophyll absorbs the light", "Carbon dioxide and water", "In the chloroplasts", "6 times 6", "Stop the quiz", "Is it photosynthesis?"] {
            assert!(!is_command_not_answer(text), "{text}");
        }
    }

    #[test]
    fn live_context_rides_on_the_newest_user_message_only() {
        let mut messages = vec![
            json!({"role": "system", "content": "sys"}),
            json!({"role": "user", "content": "first"}),
            json!({"role": "assistant", "content": "a"}),
            json!({"role": "user", "content": "second"}),
            json!({"role": "tool", "content": "result"}),
        ];
        with_live_context(&mut messages, "[LIVE SYSTEM CONTEXT]\nx\n[/LIVE SYSTEM CONTEXT]");
        assert_eq!(messages[1]["content"], "first");
        assert!(messages[3]["content"].as_str().unwrap().starts_with("[LIVE SYSTEM CONTEXT]"));
        assert!(messages[3]["content"].as_str().unwrap().ends_with("second"));
    }

    /// The model reads Sir's words and its own, taking turns; what was done in between stands
    /// as a note in Sir's turn, never as a call in a tool's own form (it is shown no tools, and
    /// one that sees such a call writes them itself).
    #[test]
    fn the_model_reads_a_conversation_and_notes_never_calls() {
        let history = [
            json!({"role": "user", "content": "what's the weather"}),
            json!({"role": "assistant", "content": "", "tool_calls": [{"function": {"name": "get_precise_location_weather", "arguments": {}}}]}),
            tool_message("get_precise_location_weather", "2 degrees and overcast"),
            json!({"role": "assistant", "content": "Two degrees and overcast, Sir."}),
            json!({"role": "user", "content": "and tomorrow?"}),
        ];
        let said = Brain::as_conversation(&history);
        let roles: Vec<&str> = said.iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, ["user", "assistant", "user"], "{said:?}");
        let first = said[0]["content"].as_str().unwrap();
        assert!(first.starts_with("what's the weather\n[TOOL_EXECUTED: get_precise_location_weather]") && first.contains("2 degrees and overcast"), "{first}");
        assert!(said.iter().all(|m| m.get("tool_calls").is_none() && m["role"] != "tool"));
        // A long reply of his is read again only to the end of a sentence in its first 600
        // characters; Sir's words stay whole.
        let list = format!("{} The end.", "Feature one does a thing. ".repeat(40));
        let said = Brain::as_conversation(&[json!({"role": "assistant", "content": list}), json!({"role": "user", "content": "x".repeat(900)})]);
        let reread = said[0]["content"].as_str().unwrap();
        assert!(reread.len() <= 600 && reread.ends_with("a thing.") && said[1]["content"].as_str().unwrap().len() == 900, "{reread}");
        // The newest turns that fit the window, from one of Sir's turns on.
        let say = |role: &str, n: usize| json!({ "role": role, "content": "x".repeat(n) });
        let long = [say("user", 20_000), say("assistant", 100), say("user", 20_000), say("assistant", 100), say("tool", 100)];
        assert_eq!(history_that_fits(&long, 8_192), 2);
        assert_eq!(history_that_fits(&[say("user", 90_000)], 8_192), 0, "the current turn always goes");
    }

    #[test]
    fn turn_link_commit_and_retract_are_exclusive() {
        let link = TurnLink::default();
        assert!(link.retract());
        assert!(!link.commit(), "a withdrawn turn cannot act");
        let link = TurnLink::default();
        assert!(link.commit());
        assert!(link.commit());
        assert!(!link.retract(), "a turn that acted cannot be withdrawn");
        assert!(!link.is_retracted());
    }

    #[test]
    fn skill_requests_detected() {
        assert!(is_skill_creation_request("JAI, create a skill that checks my battery"));
        assert!(is_skill_creation_request("Erstelle einen Skill, mit dem du das Wetter checken kannst"));
        assert!(!is_skill_creation_request("Open Spotify"));
    }

    /// A tool's own error is said as it stands, unless it names a tool (the console's reply of
    /// 2026-12-02); a file name with an underscore is no tool.
    #[test]
    fn a_reason_naming_a_tool_is_never_said() {
        assert!(names_a_tool("arrange_jai_window arranges my views; my own HUD moves with configure_interface (\"full screen yourself\")."));
        assert!(!names_a_tool("I couldn't find my_notes.txt, Sir."));
        assert!(!names_a_tool("I have no layout called \"open your console\", Sir."));
    }

    /// The conversation's prompt is his persona alone: small enough for a processor to read in
    /// a breath, with nothing in it a small model would repeat or act on. No quoted line of
    /// his, no tool's name, no word of calls. (2026-12-01 lab, Qwen3.5 2B: the old persona's
    /// quoted lines came back as its answers, and a prompt that speaks of calls made it write
    /// calls for small talk.) Nor a word of notes, marks or deeds: told what to say when nothing
    /// was done, it said "I could not do it" to "who wrote Faust", and told of notes, it talked
    /// of them ("I have not read the notes you provided"). What was done stands in Sir's
    /// message; an order nothing carried out is said so there (2026-12-02 lab).
    #[test]
    fn the_conversations_prompt_is_his_persona_and_nothing_to_copy() {
        let prompt = Brain::system_prompt(&JaiConfig::default());
        let tokens = estimate_tokens(prompt.len());
        println!("the conversation's prompt: {} chars ≈ {tokens} tokens", prompt.len());
        assert!(tokens <= 450, "{tokens} tokens");
        // He answers in one plain, exact sentence, gives his view when asked for one, answers
        // touchy questions straight (Sir, 2026-11-21) and speaks English.
        for said in ["Call the user Sir", "British English", "one short, complete sentence", "plainly and exactly", "own verdict", "without warnings or sermons"] {
            assert!(prompt.contains(said), "{said}");
        }
        for never in ["TOOL_EXECUTED", "notes for you", "could not do it", "you have done"] {
            assert!(!prompt.contains(never), "{never}");
        }
        // The only words in quotes: how his name is said, and the two he speaks by.
        let quoted: Vec<&str> = prompt.split('"').skip(1).step_by(2).collect();
        assert_eq!(quoted, ["Jay", "you", "I"], "nothing quoted that could come back as his answer");
        for tool in crate::tools::definitions_with(Vec::new()) {
            let name = tool["function"]["name"].as_str().unwrap();
            assert!(!prompt.contains(name), "the persona names the tool {name}");
        }
        assert!(!prompt.contains("Call:") && !prompt.to_lowercase().contains("call a tool"));
    }

    /// What the router is sent for a sentence stays a few hundred tokens (its instructions are
    /// the same every time, so the processor reads only the brief anew), on its own slot.
    #[test]
    fn what_he_shows_stands_on_the_monitor_sir_names() {
        for (said, order, monitor) in [
            ("Show the news on my second monitor", "Show the news", json!(2)),
            ("Count down to New Year on my second monitor", "Count down to New Year", json!(2)),
            ("Show fireworks on the other screen", "Show fireworks", json!("other")),
            ("Can you show me my screen time on the left monitor?", "Can you show me my screen time", json!("left")),
            ("Show me a picture of a dragon on monitor 2", "Show me a picture of a dragon", json!(2)),
            ("Show the clock on my second monitor", "Show the clock", json!(2)),
            ("Show the news on the 2nd screen and play some music", "Show the news and play some music", json!(2)),
            ("Open the settings on my second monitor", "Open the settings", json!(2)),
            ("Zeig die Nachrichten auf dem zweiten Monitor", "Zeig die Nachrichten", json!(2)),
            ("Bring up the news on my second monitor", "Bring up the news", json!(2)),
            ("Pull up the weather on my second monitor", "show weather", json!(2)),
        ] {
            assert_eq!(on_a_monitor(said), Some((order.to_string(), Some(monitor))), "{said}");
        }
        for (said, order) in [
            ("Show Discord on my second monitor", "open discord on my second monitor"),
            ("Bring up Discord on the left screen", "open discord on the left screen"),
            ("Bring Discord up on my second monitor", "open discord on my second monitor"),
            ("Bring the game up on my second monitor", "move game to my second monitor"),
            ("Bring up the game on my second monitor", "move game to my second monitor"),
            ("Show it on my second monitor", "move it to my second monitor"),
            ("Show this window on my second monitor", "move this window to my second monitor"),
            ("Show the news on my screen", "Show the news"),
            ("Show me a picture of a dragon on the screen", "Show me a picture of a dragon"),
            ("Zeig mir die Nachrichten auf dem Bildschirm", "Zeig mir die Nachrichten"),
        ] {
            assert_eq!(on_a_monitor(said), Some((order.to_string(), None)), "{said}");
        }
        for as_said in [
            "Show me what's on my second monitor", "What's on my second monitor?", "Open Discord on my second monitor", "Show my desktop on my second monitor", "Show my PC stats on my second monitor",
            "Open the calendar on my second monitor", "Show the news on my second monitor and the weather on my first monitor", "Show the news", "Show it on my screen", "Show me the error on my screen", "What is on my screen?", "Move Discord to my second monitor", "Make the text bigger on my second monitor",
        ] {
            assert_eq!(on_a_monitor(as_said), None, "{as_said}");
        }
    }

    #[test]
    fn the_routers_request_is_a_few_hundred_tokens() {
        let defs = crate::tools::definitions_with(Vec::new());
        for said in ["activate shuffle", "could you put the core away", "track the price of the RTX 5070 and tell me when it drops below 500 euros", "mach mal den Core zu", "make the interface red and hide the system panel"] {
            let brief = crate::examples::brief(said, &defs);
            let request = Brain::router_request(&brief.message, &brief.tools);
            let tokens = estimate_tokens(brief.message.len());
            println!("'{said}': {tokens} tokens to read");
            assert!(tokens <= 700, "'{said}': {tokens} tokens\n{}", brief.message);
            assert_eq!((&request["id_slot"], &request["stream"], &request["messages"][0]["content"]), (&json!(crate::runtime::SLOT_ROUTE), &json!(false), &json!(crate::examples::ROUTER)));
        }
        assert!(estimate_tokens(crate::examples::ROUTER.len()) <= 160);
    }

    /// The router is greedy, stops before it writes the next example turn, is capped, and is held
    /// to the tools shown by a grammar (none without any tool).
    #[test]
    fn the_router_is_greedy_stopped_and_held_to_the_tools_shown() {
        let names = vec!["control_music".to_string(), "set_volume".to_string(), "bad name{".to_string()];
        let request = Brain::router_request("TOOLS\n\nNOW\nSir: next", &names);
        assert_eq!((&request["temperature"], &request["top_k"], &request["max_tokens"]), (&json!(0.0), &json!(1), &json!(ROUTER_TOKENS)));
        assert!(request["stop"].as_array().unwrap().contains(&json!("\nSir:")) && !request["stop"].as_array().unwrap().contains(&json!("\n")));
        let grammar = request["grammar"].as_str().unwrap();
        assert!(grammar.contains("\"Call: none\"") && grammar.contains("(\"control_music\" | \"set_volume\")") && !grammar.contains("bad name"), "{grammar}");
        assert!(Brain::router_request("x", &[]).get("grammar").is_none());
    }

    /// Writes the system prompt and every tool schema to `$JAI_DUMP_PROMPT` (a directory), for
    /// measuring where the prompt's tokens go. `cargo test dump_the_prompt -- --ignored`.
    #[test]
    #[ignore]
    fn dump_the_prompt() {
        let Ok(dir) = std::env::var("JAI_DUMP_PROMPT") else { return };
        let cfg = JaiConfig::default();
        let tools = crate::tools::definitions_with(Vec::new());
        std::fs::write(format!("{dir}/system_prompt.txt"), Brain::system_prompt(&cfg)).unwrap();
        std::fs::write(format!("{dir}/tools.json"), serde_json::to_string_pretty(&tools).unwrap()).unwrap();
    }

    /// Building the ways of saying an order takes half a second, once, at start-up: every start
    /// logged it as a slow sentence ("[WAYS] Slow: 'warm up the parser' took 513007 µs").
    #[test]
    fn the_warm_up_is_no_slow_sentence() {
        assert!(!worth_a_warning(Duration::from_micros(513_007), true), "the warm-up builds the patterns: it is meant to take that long");
        assert!(worth_a_warning(Duration::from_millis(5), false), "a sentence that takes five milliseconds is said so");
        assert!(!worth_a_warning(Duration::from_millis(3), false) && !worth_a_warning(Duration::from_millis(3), true));
    }

    /// The evening of 2026-11-13 again, as the fast path reads it now: the live background is
    /// switched on, "throw it in all monitors" puts the background on all of them, and "turn it
    /// off again" takes the background away.
    #[test]
    fn it_is_what_he_just_did_before_any_other_router_is_asked() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        crate::hud_dock::begin_frame();
        crate::hud_dock::begin_frame();
        let call = |said: &str| match fast_as_said(&crate::wake::canon(said)).or_else(|| another_way(said).map(|(_, found)| found)) {
            Some(Fast::Intent(Intent::Tool { name, args })) => Some((name, args)),
            _ => None,
        };
        // With nothing behind it, "it" is not the background (the language model's, as it was).
        assert_ne!(call("Throw it in all monitors."), Some(("configure_interface", json!({"background_all_monitors": true}))));
        let background = another_way("show me your live desktop background").map(|(_, found)| found);
        let Some(Fast::Intent(Intent::Tool { name: "configure_interface", args })) = background else { panic!("the live background is switched on by these words") };
        assert_eq!(args, json!({"desktop_background": true}));
        // (What the tools note once the call has gone through.)
        crate::just_did::note("configure_interface", &args);
        assert_eq!(call("Throw it in all monitors."), Some(("configure_interface", json!({"background_all_monitors": true}))));
        assert_eq!(call("Jay, put it on every monitor."), Some(("configure_interface", json!({"background_all_monitors": true}))));
        assert!(another_way("Throw it in all monitors.").is_none(), "understood as it stands");
        // An invitation is an order said as a question.
        for said in ["Do you want to play chess?", "Want to play chess?", "Do you wanna play chess with me?"] {
            let phrase = intents::normalize_phrase(said);
            assert!(matches!(call(said), Some(("chess", _))), "{said}: {phrase:?}, {:?}, {:?}, {:?}, {:?}", crate::ways::candidates(&phrase, said), crate::plain_english::plainly(&phrase, said), crate::later::order(said).is_some(), crate::kit_notes::tied(said).is_some());
        }
        crate::just_did::note("configure_interface", &json!({"background_all_monitors": true}));
        assert_eq!(call("Only on one monitor."), Some(("configure_interface", json!({"background_all_monitors": false}))));
        assert_eq!(call("Turn it off again."), Some(("configure_interface", json!({"desktop_background": false}))));
        // The older orders about monitors are what they were.
        crate::just_did::note("configure_interface", &json!({"desktop_background": true}));
        assert_eq!(call("Use all monitors."), Some(("configure_interface", json!({"span_all_monitors": true}))));
        assert_eq!(call("Undo that."), Some(("undo_last_action", json!({}))));
    }

    /// His answer to a question of his own, and to the orders he offers, is understood before
    /// anything else is asked what "yes" or "the first one" might be.
    #[test]
    fn an_answer_to_what_he_asked_is_nobodys_order() {
        let _dock = crate::hud_dock::test_lock();
        let _kit = crate::kit::test_lock();
        assert!(!matches!(fast_as_said("yes"), Some(Fast::Other)) && !matches!(fast_as_said("the first one"), Some(Fast::Other)), "nothing waits for an answer");
        crate::ask_first::hold("save that desk layout as standard", "manage_stark_protocol", &json!({"action": "create", "protocol_name": "no_think"}), "Did you mean: create a protocol called 'no think', Sir?");
        assert!(matches!(fast_as_said("yes"), Some(Fast::Other)) && matches!(fast_as_said("No."), Some(Fast::Other)));
        assert!(!matches!(fast_as_said("open the mixer"), Some(Fast::Other)), "anything else is his next order");
        crate::ask_first::drop_it();
        assert!(crate::did_you_mean::offer_for("Throw it in all monitors."));
        assert!(matches!(fast_as_said("the first one"), Some(Fast::Other)) && matches!(fast_as_said("none of them"), Some(Fast::Other)));
        crate::did_you_mean::dismiss();
        assert!(!matches!(fast_as_said("the first one"), Some(Fast::Other)));
    }

    /// Live against a running engine: sentences no rule of his reads, sent to the router as a
    /// turn sends them, each with the tool it must end in ("none": small talk and questions,
    /// which the conversation answers). Prints what the router wrote and how long it took.
    /// `JAI_LIVE_LLM=http://127.0.0.1:11435 cargo test --release the_router_finds_the_order -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn the_router_finds_the_order_live() {
        let Ok(url) = std::env::var("JAI_LIVE_LLM") else { return };
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let defs = crate::tools::definitions_with(Vec::new());
        let known: Vec<String> = defs.iter().filter_map(|t| t["function"]["name"].as_str().map(String::from)).collect();
        let cases = [
            ("activate shuffle", "control_music"),
            ("this song is boring, give me another one", "control_music"),
            ("das Lied nervt, nächstes", "control_music"),
            ("I can not hear anything, make it louder", "control_audio_mixer"),
            ("make it a bit quieter in here", "control_audio_mixer"),
            ("dim the lights of the interface a little", "configure_interface"),
            ("show me the devices in my network", "open_jai_view"),
            ("I would like to see the earth", "open_jai_view"),
            ("track the price of the RTX 5070 and tell me when it drops below 500 euros", "manage_price_sniper"),
            ("set an auto reply on WhatsApp that I am gaming for an hour", "set_auto_responder"),
            ("how much screen time did I have today", "screen_time_report"),
            ("I need a timer for my pizza, twelve minutes", "create_or_update_widget"),
            ("google the tallest building in the world", "web_search"),
            ("what do you think of pineapple on pizza?", "none"),
            ("which is the better film, Iron Man or Iron Man 3?", "none"),
            ("you are talking nonsense", "none"),
            ("explain briefly how a transistor works", "none"),
            ("was ist die Hauptstadt von Kanada?", "none"),
            ("whats up?", "none"),
            ("tell me a joke", "none"),
        ];
        let (mut right, mut asked, mut ms) = (0, 0u128, 0u128);
        // (The first request reads the router's own instructions, which stay cached after it.)
        let _ = client.post(format!("{url}/v1/chat/completions")).json(&Brain::router_request("TOOLS\n\nEXAMPLES\n\nNOW\nSir: hello", &[])).send().await;
        for (said, wanted) in cases {
            let brief = crate::examples::brief(said, &defs);
            let found = if brief.worth_routing(said) {
                let sent = Instant::now();
                let answer: Value = client.post(format!("{url}/v1/chat/completions")).json(&Brain::router_request(&brief.message, &brief.tools)).send().await.unwrap().json().await.unwrap();
                asked += 1;
                ms += sent.elapsed().as_millis();
                let written = answer["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string();
                let mut names = known.clone();
                names.extend(brief.tools.clone());
                // (As a turn carries it out: fitted to its tool, or not at all.)
                let call = crate::examples::calls(&written, &names).into_iter().find_map(|call| crate::examples::fitted(said, call, &defs));
                let found = call.as_ref().map_or("none".to_string(), |(name, _)| name.clone());
                println!(
                    "{} '{said}' (nearest {:.2}, likely {:.2}) → {} [{} ms, read {} tok, wrote {}]",
                    if found == wanted { "ok  " } else { "MISS" },
                    brief.best,
                    brief.likely,
                    call.map_or(format!("none ({})", written.replace('\n', " | ")), |(name, args)| format!("{name} {args}")),
                    sent.elapsed().as_millis(),
                    answer["timings"]["prompt_n"],
                    answer["timings"]["predicted_n"]
                );
                found
            } else {
                println!("{} '{said}' (nearest {:.2}) → not asked: the conversation's", if wanted == "none" { "ok  " } else { "MISS" }, brief.best);
                "none".to_string()
            };
            right += usize::from(found == wanted);
        }
        println!("{right} of {} right; the router was asked {asked} times, {} ms each", cases.len(), ms / asked.max(1));
        assert!(right * 10 >= cases.len() * 8, "{right} of {} right", cases.len());
    }
}
