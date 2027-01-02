//! Orchestrator: wires audio events → STT → wake-word gating → brain turns → TTS, keeps the HUD
//! state machine (idle / listening / thinking / speaking / interrupted / sleeping) and handles
//! UI commands.
//!
//! Every turn is tagged with its `InputSource`; Sir's `VoiceResponseMode` decides whether it is
//! spoken. Voice turns are *stitched*: when Sir resumes speaking while his previous words are
//! still being transcribed, or before JAI has acted or made a sound, the premature turn is
//! withdrawn and the new speech is appended to the earlier transcript as one request.

use crate::brain::{Brain, BrainEvent, TurnLink, TurnRequest};
use crate::config::ConfigStore;
use crate::ears::{AudioControls, AudioEvent, RollingSpeechTranscriptBuffer as Heard, Utterance};
use crate::hud::{ConfigState, HudCommand, HudEvent};
use crate::lifecycle::{self, Signal};
use crate::modality::{InputSource, Trigger};
use crate::mid_talk::{Look, Moment};
use crate::name_ear::Verdict;
use crate::runtime::{LlmRuntime, Phase};
use crate::stt::SttEngine;
use crate::telemetry::SystemTelemetry;
use crate::tools::{ToolContext, ToolOutcome};
use crate::tts::{TtsController, TtsEvent};
use crate::vad::EndReason;
use crate::wake::WakeWordMatcher;
use crate::widgets::WidgetKind;
use serde::Serialize;
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, mpsc};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

/// A voice turn younger than this may still be withdrawn when Sir keeps talking.
const STITCH_TURN_MAX_AGE: Duration = Duration::from_secs(15);
/// Words waiting for the rest of the sentence expire after this.
const CARRY_MAX_AGE: Duration = Duration::from_secs(25);
/// After a bare "JAI", how long JAI waits for the rest before he only listens on — with
/// the 160 ms reflex cutoff this keeps the old ~0.7 s of room for a breath.
const BARE_WAKE_GRACE: Duration = Duration::from_millis(560);

/// The audio of a sentence Sir paused in ("JAI, … change the colour"): the next utterance is
/// transcribed together with it, so Whisper hears the whole sentence instead of fragments.
struct CarryAudio {
    id: u64,
    pcm: Vec<f32>,
    speech_ms: u32,
    barge_in: bool,
    ptt: bool,
    /// The piece was spoken to him (`held_for_him`): only then does the sentence it becomes
    /// part of count as said in a conversation with him.
    addressed: bool,
    /// The speech it began in.
    epoch: u64,
    /// What it says, where it was heard as an order or a question of its own already.
    request: Option<String>,
    at: Instant,
}

/// Whether a piece of speech that is held for the rest of its sentence was spoken to him. One
/// that was judged and accepted was (his name, his window, an order he knows: `judged`); one
/// that was held before anything was known of it (Sir was already speaking again, or Whisper
/// found no words in it) was only if it began inside a conversation with him or with the
/// push-to-talk key held; and a piece joined to an earlier one inherits what that one was
/// (`earlier`).
fn held_for_him(judged: bool, earlier: Option<bool>, began_in_window: bool, ptt: bool) -> bool {
    judged || earlier == Some(true) || began_in_window || ptt
}

/// Layer A of the addressee detector for one sentence: whether it is heard as part of a
/// conversation with him. It began inside the conversation window (or during a turn), words of
/// his are held for it (`held_words`: always from a sentence that was his to hear), the window
/// is open or a turn is running right now, or it was stitched from held audio that was itself
/// spoken to him (`held_audio`: Some(whether it was) for a sentence heard together with a held
/// piece).
///
/// (2026-11-13, 18:11: a song played in the room. Whisper found no words in a first piece, the
/// song went on, and the piece was held "for the rest". Stitched to the next one it counted as
/// said in a conversation for being stitched alone: with the window closed for a minute and no
/// name in it, a lyric went to the model as a follow-up, without a `[WAKE]` line. A stitched
/// sentence is judged like any other; the stitching proves nothing about whom it was for.)
fn in_conversation(began_in_window: bool, held_words: bool, held_audio: Option<bool>, window_open: bool, turn_active: bool) -> bool {
    began_in_window || held_words || held_audio == Some(true) || window_open || turn_active
}

/// What he is at while a sound is still being written down (nobody has spoken to him yet).
pub const TRANSCRIBING: &str = "Transcribing…";

/// Utterances being transcribed right now.
pub static STT_PENDING: AtomicUsize = AtomicUsize::new(0);

/// Silence put between two stitched pieces of audio (16 kHz samples, 150 ms).
const STITCH_GAP_SAMPLES: usize = 16_000 * 150 / 1000;
/// Whisper hears at most 30 s: stitched audio keeps its newest 28 s.
const STITCH_MAX_SAMPLES: usize = 16_000 * 28;
/// A clip longer than this (8 s) gets no second hearing: that is talk, not an order.
const SECOND_HEARING_MOST: usize = 16_000 * 8;

/// A dispatched voice turn this young is re-heard with the rest of the sentence; older ones are
/// stitched as text.
const STITCH_AUDIO_MAX_AGE: Duration = Duration::from_secs(6);

/// What `hear_sparing` answers for speech that holds no call of him and that nothing else would
/// make his: nobody wrote it down.
const NOT_CALLED: &str = "his name is not in it";
/// Speech this soon after other speech is talk going on: what follows a longer quiet is written
/// down as ever, whoever it is for.
const TALK_GOES_ON: Duration = Duration::from_secs(20);
/// What begins this long after a speech ended is not the rest of its sentence, however long its words took to be written down.
const SAME_SENTENCE: Duration = Duration::from_secs(3);
/// A piece with this much voice is written down though he goes on: from there on its words wait for the rest, not its sound.
const LONG_PIECE_MS: u32 = 12_000;
/// A sneeze is over within this much voice.
const SNEEZE_MOST_MS: u32 = 900;

/// The name ear's word on a clip (off the runtime's own threads: it takes a twentieth of a second).
async fn name_heard(pcm: &[f32]) -> Verdict {
    let pcm = pcm.to_vec();
    tokio::task::spawn_blocking(move || crate::name_ear::hear(&pcm)).await.unwrap_or(Verdict::Unsure)
}

/// So much more like his print than it must be is a clip in which nobody speaks but Sir.
const CLEARLY_HIS: f32 = 0.12;
/// And so much less is one in which it is plainly somebody else. (By a second and a half: one in 47 of his own stretches is, and 270 in 275 of strangers'.)
const PLAINLY_ANOTHER: f32 = 0.15;

/// Two pieces of one sentence with a short silence between them (the newest 28 s at most).
pub(crate) fn join_audio(mut first: Vec<f32>, second: Vec<f32>) -> Vec<f32> {
    first.extend(std::iter::repeat_n(0.0, STITCH_GAP_SAMPLES));
    first.extend(second);
    if first.len() > STITCH_MAX_SAMPLES {
        first.drain(..first.len() - STITCH_MAX_SAMPLES);
    }
    first
}

/// While these speeches are heard as a whole, no moment of them is forgotten (`mid_talk`).
struct Hears(Jai, u64);

impl Drop for Hears {
    fn drop(&mut self) {
        self.0.mid_talk().over(self.1);
    }
}

/// Sir's unfinished words, waiting for the rest of the sentence.
struct Carry {
    id: u64,
    text: String,
    at: Instant,
}

/// A head start: the words so far, being transcribed while it is not yet certain that Sir has
/// finished (`AudioEvent::Paused`). When the utterance ends with exactly this audio, the
/// transcript is taken from here; when he carries on, the decode is called off.
struct HeadStart {
    samples: usize,
    speech_ms: u32,
    /// When Whisper was given the audio.
    at: Instant,
    called_off: Arc<AtomicBool>,
    transcript: tokio::sync::watch::Receiver<Option<Result<crate::stt::Transcript, String>>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HudState {
    pub state: String,
    pub detail: String,
}

struct ActiveTurn {
    id: String,
    cancel: CancellationToken,
    generation: u64,
    /// End of speech (or submit) – the reference point for latency metrics.
    started: Instant,
    stt_ms: u64,
    first_token_ms: Option<u64>,
    first_audio_logged: bool,
    /// Conversation window opens after this turn's audio finishes.
    opens_window: bool,
    /// None for JAI's own lines (greeting, alerts).
    source: Option<InputSource>,
    /// Sir's request of a voice turn (what gets stitched when he keeps talking).
    request: Option<String>,
    /// Its audio (16 kHz) and voiced milliseconds, re-heard with the rest of the sentence.
    audio: Option<(Vec<f32>, u32)>,
    link: Arc<TurnLink>,
}

struct Inner {
    config: ConfigStore,
    controls: Arc<AudioControls>,
    brain: Brain,
    /// Startup and live probes can overlap a real turn. Their history and turn lock are private.
    checks: Brain,
    stt: SttEngine,
    tts: TtsController,
    events: broadcast::Sender<HudEvent>,
    brain_tx: mpsc::UnboundedSender<BrainEvent>,
    wake: RwLock<WakeWordMatcher>,
    turn: Mutex<Option<ActiveTurn>>,
    hud: Mutex<HudState>,
    llm: Arc<LlmRuntime>,
    /// Cancelled to quit the app (HUD power button, tray menu, voice, Ctrl+C).
    shutdown: CancellationToken,
    /// A spoken goodbye is playing; the app quits when it ends.
    quitting: AtomicBool,
    /// Incremented whenever Sir starts speaking (an utterance whose epoch moved on while it was
    /// being transcribed is not finished yet).
    speech_epoch: AtomicU64,
    /// The newest speech (its epoch) known to be for him before all its words are: he waits for
    /// an answer, or the scout heard his name in the first of them. And the newest the scout has
    /// looked at for it.
    his_speech: AtomicU64,
    /// And the one that is surely somebody else's.
    not_sirs: AtomicU64,
    scouted: AtomicU64,
    /// The newest speeches that only his name could make his: said on their own, soon after other
    /// talk (`may_spare`). (More than one: on a slow computer they are worked through later than said.)
    talk: Mutex<std::collections::VecDeque<u64>>,
    /// The first speech since a silence too long for one sentence.
    run: AtomicU64,
    /// When the last speech ended.
    quiet_since: Mutex<Option<Instant>>,
    /// What was said without his name and not written down (`name_ear`), the newest last: for
    /// "Jay, do that" (`write_down`).
    unwritten: Mutex<Vec<(Instant, Vec<f32>, u32)>>,
    carry: Mutex<Option<Carry>>,
    /// What waited there last and was answered after all: it does not wait again.
    held_once: Mutex<Option<(String, Instant)>>,
    carry_seq: AtomicU64,
    /// Audio of an unfinished sentence (see `CarryAudio`).
    carry_audio: Mutex<Option<CarryAudio>>,
    /// The words of the current pause, already with Whisper (see `HeadStart`).
    head_start: Mutex<Option<HeadStart>>,
    /// The live line's decode of the words so far, while it runs (its call-off flag), or that of
    /// a moment he may have been called in (Some(whether the speech began with his name)).
    live_decode: Mutex<Option<(Arc<AtomicBool>, Option<bool>)>>,
    /// The last words so far that held his name, the speech they were heard in, and their sound.
    called_so_far: Mutex<Option<(u64, String, Vec<f32>)>>,
    /// The talk he may be called in the middle of, and the one look at it that runs.
    mid_talk: Mutex<crate::mid_talk::Talk>,
    /// His ear for Sir's voice alone, beside other people's talk, and whether it listens.
    lone_ear: Mutex<crate::mid_talk::LoneEar>,
    hears_him_alone: AtomicBool,
    looking: Arc<tokio::sync::Mutex<()>>,
    /// The audio of the voice request about to be dispatched (moved into its `ActiveTurn`).
    turn_audio: Mutex<Option<(Vec<f32>, u32)>>,
    /// Utterances decide about stitching one after the other (a later one waits for the earlier): the one that has its turn.
    utterance_order: tokio::sync::Mutex<()>,
    in_turn: AtomicU64,
    /// Orders found in the middle of talk: one after the other, and hardly behind a speech that is still being heard.
    call_order: tokio::sync::Mutex<()>,
    /// How Sir last talked to JAI (voice macros run their steps the same way).
    last_source: Mutex<InputSource>,
    /// The macros that run and wait, the one at work in front: name, steps, quietly.
    macros: Mutex<std::collections::VecDeque<Macro>>,
    /// The last few things heard (addressed or not): the retroactive wake word stitches them.
    heard: Mutex<crate::ears::RollingSpeechTranscriptBuffer>,
    /// The utterance being dispatched was spoken over JAI's own voice.
    barge_in_turn: AtomicBool,
    /// How sure Whisper was of the utterance being dispatched (taken by `dispatch_turn`).
    heard_turn: Mutex<Option<crate::stt::HeardQuality>>,
    /// The last requests and replies, for the hands-free continuity check.
    recent_turns: Mutex<std::collections::VecDeque<String>>,
    /// Who said what around him last (`addressee`).
    room: Mutex<crate::addressee::Room>,
    /// A brain for each account that asked (its own conversation), by name in lower case.
    others: Mutex<std::collections::HashMap<String, Brain>>,
}

#[derive(Clone)]
pub struct Jai {
    inner: Arc<Inner>,
}

pub struct Channels {
    pub audio: mpsc::UnboundedReceiver<AudioEvent>,
    pub tts: mpsc::UnboundedReceiver<TtsEvent>,
}

/// What a burst of commands spoken over JAI left behind (`JAI::probe_barge_in`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BargeIn {
    /// A turn was running (he was speaking) when the first command arrived.
    pub was_speaking: bool,
    /// How long it took to hand all commands to the dispatcher.
    pub fired_in: Duration,
    /// When no turn was running and the thinking guard was released again (None: never, within
    /// the limit).
    pub settled: Option<Duration>,
    /// The thinking guard is still held.
    pub thinking: bool,
    /// A turn is still running.
    pub busy: bool,
    /// The sentence he was saying was cut off.
    pub speech_cut: bool,
}

/// What the dispatcher does with a request before any turn exists (`JAI::admit`).
#[derive(Debug, Clone, PartialEq)]
pub enum Admission {
    /// The privacy lock and nothing else.
    Privacy(crate::listening_lock::LockCommand),
    /// Several commands in one sentence: the privacy switch among them, and the other clauses
    /// as one request for the brain.
    Compound { privacy: Option<crate::listening_lock::LockCommand>, rest: String },
    /// A turn for the brain.
    Turn,
}

fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

impl Jai {
    pub fn start(
        config: ConfigStore,
        controls: Arc<AudioControls>,
        brain: Brain,
        stt: SttEngine,
        tts: TtsController,
        channels: Channels,
        shutdown: CancellationToken,
    ) -> Self {
        let llm = Arc::clone(brain.llm());
        // (The accounts' names, so that "resume Max" is known for an account's order at once.)
        crate::accounts::all(&config.read(|c| c.memory_db_path.clone()));
        let (events, _) = broadcast::channel(1024);
        let (brain_tx, brain_rx) = mpsc::unbounded_channel();
        let wake = config.read(|c| WakeWordMatcher::new(&c.wake_words, c.wake_word_similarity_threshold));
        let app = Self {
            inner: Arc::new(Inner {
                config,
                controls,
                checks: brain.for_caller(crate::accounts::Caller::Sir),
                brain,
                stt,
                tts,
                events,
                brain_tx,
                wake: RwLock::new(wake),
                turn: Mutex::new(None),
                hud: Mutex::new(HudState { state: "idle".into(), detail: "Starting up".into() }),
                llm,
                shutdown,
                quitting: AtomicBool::new(false),
                speech_epoch: AtomicU64::new(0),
                his_speech: AtomicU64::new(0),
                not_sirs: AtomicU64::new(0),
                scouted: AtomicU64::new(0),
                talk: Mutex::default(),
                run: AtomicU64::new(0),
                quiet_since: Mutex::new(None),
                unwritten: Mutex::default(),
                carry: Mutex::new(None),
                held_once: Mutex::default(),
                carry_seq: AtomicU64::new(0),
                carry_audio: Mutex::new(None),
                head_start: Mutex::new(None),
                live_decode: Mutex::new(None),
                called_so_far: Mutex::new(None),
                mid_talk: Mutex::default(),
                lone_ear: Mutex::default(),
                hears_him_alone: AtomicBool::new(false),
                looking: Arc::default(),
                turn_audio: Mutex::new(None),
                utterance_order: tokio::sync::Mutex::new(()),
                in_turn: AtomicU64::new(0),
                call_order: tokio::sync::Mutex::new(()),
                last_source: Mutex::new(InputSource::Voice),
                macros: Mutex::default(),
                heard: Mutex::new(crate::ears::RollingSpeechTranscriptBuffer::default()),
                barge_in_turn: AtomicBool::new(false),
                heard_turn: Mutex::new(None),
                recent_turns: Mutex::new(std::collections::VecDeque::new()),
                room: Mutex::default(),
                others: Mutex::new(std::collections::HashMap::new()),
            }),
        };
        app.spawn_loops(channels, brain_rx);
        // Background work (a self-rebuild) talks to Sir through these, strictly in order (an
        // announcement is spoken before the shutdown that follows it).
        let (signals, mut pending) = mpsc::unbounded_channel::<Signal>();
        lifecycle::set_hook(move |signal| {
            let _ = signals.send(signal);
        });
        let hook = app.clone();
        tokio::spawn(async move {
            while let Some(signal) = pending.recv().await {
                match signal {
                    Signal::Notice(message) => hook.emit(HudEvent::Notice { message }),
                    Signal::Alert(message) => hook.raise_alert(message),
                    Signal::Shutdown => hook.shutdown_after_reply(),
                }
            }
        });
        // Sir's Discord call (off until he asks).
        crate::discord_bridge::install(app.clone(), app.inner.stt.clone(), app.inner.tts.clone());
        // Whisper writes down Sir's voice memos.
        crate::voice_memos::install(app.inner.stt.clone());
        // JAI's own Discord account (connects once Sir has pasted its token).
        crate::discord_bot::start(app.clone(), app.inner.stt.clone(), app.inner.tts.clone(), app.inner.shutdown.clone());
        crate::telephone::start(app.clone(), app.inner.stt.clone(), app.inner.tts.clone());
        app
    }

    // ---------------------------------------------------------------- accessors ---------

    pub fn config(&self) -> &ConfigStore {
        &self.inner.config
    }

    pub fn tools(&self) -> &ToolContext {
        self.inner.brain.tools()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<HudEvent> {
        self.inner.events.subscribe()
    }

    pub fn telemetry(&self) -> SystemTelemetry {
        self.tools().monitor.latest()
    }

    /// A turn is running (thinking or speaking).
    pub fn busy(&self) -> bool {
        self.inner.controls.turn_active.load(Ordering::Acquire)
    }

    /// One request through the real dispatcher stages and the real brain turn as a dry run (the
    /// live self-test): what it would have done, and how long deciding took. Nothing is carried
    /// out, spoken or logged. `voice`: as if Sir had said it (else typed).
    pub async fn dry_run(&self, text: &str, voice: bool) -> (Vec<crate::live_self_tester::Recorded>, Duration) {
        use crate::live_self_tester::Recorded;
        let started = Instant::now();
        let privacy = |cmd: crate::listening_lock::LockCommand| Recorded { kind: "privacy", tool: "listening_lock".into(), args: json!({ "command": format!("{cmd:?}") }) };
        // The privacy lock answers in the dispatcher, before any turn exists; in a sentence that
        // asks for more, the other clauses go on to the brain.
        let mut recorded: Vec<Recorded> = Vec::new();
        let text = match Self::admit(text) {
            Admission::Privacy(cmd) => return (vec![privacy(cmd)], started.elapsed()),
            Admission::Compound { privacy: lock, rest } => {
                recorded.extend(lock.map(privacy));
                if rest.is_empty() {
                    return (recorded, started.elapsed());
                }
                rest
            }
            Admission::Turn => text.to_string(),
        };
        let (events, _kept) = mpsc::unbounded_channel();
        let req = TurnRequest {
            text,
            message_id: uuid::Uuid::new_v4().to_string(),
            generation: self.inner.tts.generation(),
            cancel: CancellationToken::new(),
            started,
            source: if voice { InputSource::Voice } else { InputSource::TextGui },
            voice: crate::modality::VoiceGate::Silent,
            quiet: false,
            link: Arc::new(TurnLink::default()),
            barge_in: false,
        };
        recorded.extend(crate::live_self_tester::record(Box::pin(self.inner.checks.run_turn(req, &self.inner.tts, &events))).await);
        (recorded, started.elapsed())
    }

    /// A turn for someone other than Sir (an account, from its phone or by its voice): a
    /// conversation of their own on a brain of their own that may do what Sir allowed them and
    /// knows nothing of his. Silent and beside his own turn: it never cancels his turn or cuts
    /// his voice off. Kept for Sir's report. The answer (spoken by the caller for a voice).
    pub async fn guest_turn(&self, name: &str, text: &str, via: &str) -> String {
        // (Nobody, before Sir made his admin account on this, his main PC.)
        if crate::fleet::locked(self.config()).is_some() {
            return "Sir has not finished setting J.A.I. up yet.".into();
        }
        let db = self.config().read(|c| c.memory_db_path.clone());
        let Some(account) = crate::accounts::get(&db, name) else { return "That account no longer exists.".into() };
        if let Some(why) = account.turned_away(text) {
            crate::accounts::note(&db, &account.name, via, text, &why, &[]);
            return why;
        }
        let (reply, ran) = self.turn_of(&account.name, text, if via == "voice" { InputSource::Voice } else { InputSource::TextGui }, CancellationToken::new()).await;
        info!("[ACCOUNTS] {} ({via}): '{text}' → '{reply}'{}", account.name, if ran.is_empty() { String::new() } else { format!(" [{}]", ran.join(", ")) });
        crate::accounts::note(&db, &account.name, via, text, &reply, &ran);
        reply
    }

    /// A friend in Sir's Discord call spoke to him (`discord_bridge`): answered as somebody else's
    /// turn, on a brain of the call's own, until `cancel` ends it.
    pub async fn friend_turn(&self, text: &str, cancel: CancellationToken) -> String {
        self.turn_of(crate::discord_bridge::FRIEND, text, InputSource::Voice, cancel).await.0
    }

    /// Nothing of what was said in the call stays.
    pub fn forget_friends(&self) {
        self.inner.others.lock().unwrap_or_else(|e| e.into_inner()).remove(crate::discord_bridge::FRIEND);
    }

    /// Somebody else's turn on their own brain: the answer, and the tools it used.
    async fn turn_of(&self, name: &str, text: &str, source: InputSource, cancel: CancellationToken) -> (String, Vec<String>) {
        let brain = {
            let mut others = self.inner.others.lock().unwrap_or_else(|e| e.into_inner());
            others.entry(name.to_lowercase()).or_insert_with(|| self.inner.brain.for_caller(crate::accounts::Caller::Guest(name.to_string()))).clone()
        };
        let (events, mut heard) = mpsc::unbounded_channel();
        // (A generation no speech of his ever has: nothing of this turn reaches the speaker.)
        let req = TurnRequest {
            text: text.to_string(),
            message_id: uuid::Uuid::new_v4().to_string(),
            generation: u64::MAX,
            cancel,
            started: Instant::now(),
            source,
            voice: crate::modality::VoiceGate::Silent,
            quiet: false,
            link: Arc::new(TurnLink::default()),
            barge_in: false,
        };
        crate::ask_first::GUEST.scope(name.to_string(), brain.run_turn(req, &self.inner.tts, &events)).await;
        let (mut reply, mut ran) = (String::new(), Vec::new());
        // (What the turn sent; a task it left behind may hold the channel open.)
        while let Ok(event) = heard.try_recv() {
            match event {
                BrainEvent::Done { text, .. } if !text.trim().is_empty() => reply = text,
                BrainEvent::Error { error } if reply.is_empty() => reply = error,
                BrainEvent::Tool(o) => ran.push(if o.success { o.tool } else { format!("{} (refused)", o.tool) }),
                _ => {}
            }
        }
        (reply, ran)
    }

    /// An order JAI gives himself whose answer Sir is to hear (the catch-up after a long time
    /// away): carried out like a spoken order, so it is answered aloud where a typed one is
    /// answered in writing.
    pub fn run_spoken(&self, order: &str) {
        self.dispatch_turn(order.to_string(), Instant::now(), 0, InputSource::Voice);
    }

    /// The barge-in pass of the exhaustive verifier: JAI starts saying `line`, then `commands`
    /// arrive `gap` apart through the real dispatcher (each cancels the turn before it). What
    /// had happened once everything settled, or after `limit`. Meant for a process in which
    /// every request is a dry run (`live_self_tester::set_everything_dry`).
    pub async fn probe_barge_in(&self, line: &str, commands: &[&str], gap: Duration, limit: Duration) -> BargeIn {
        self.speak_standalone(line, false, Trigger::Forced);
        let spoken = self.inner.tts.generation();
        // Until his voice is really in the air (the first clause is synthesised first).
        let waiting = Instant::now();
        while !self.inner.tts.is_speaking() && waiting.elapsed() < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let was_speaking = self.inner.tts.is_speaking() && self.busy();
        let started = Instant::now();
        for (i, command) in commands.iter().enumerate() {
            if i > 0 {
                tokio::time::sleep(gap).await;
            }
            self.dispatch_turn(command.to_string(), Instant::now(), 0, InputSource::Voice);
        }
        let fired_in = started.elapsed();
        let mut settled = None;
        while started.elapsed() < limit {
            if !self.busy() && !crate::thinking_guard::is_thinking() {
                settled = Some(started.elapsed());
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        BargeIn { was_speaking, fired_in, settled, thinking: crate::thinking_guard::is_thinking(), busy: self.busy(), speech_cut: self.inner.tts.generation() != spoken }
    }

    /// What the speech recogniser makes of `pcm` (16 kHz mono). The exhaustive verifier hands it
    /// JAI's own sentences as samples (no speaker, no microphone) to check that his voice is
    /// understood. Nothing else happens with the words.
    pub async fn hear(&self, pcm: Vec<f32>) -> Result<String, String> {
        let voiced_ms = (pcm.len() as u64 * 1000 / 16_000) as u32;
        self.inner.stt.transcribe(pcm, voiced_ms).await.map(|t| t.text)
    }

    /// What the wake word leaves of a heard sentence, as the voice path takes it; `None` when
    /// his name is not in it (the exhaustive verifier's spoken commands).
    pub fn wake_command(&self, heard: &str) -> Option<String> {
        let wake = self.inner.wake.read().unwrap_or_else(|e| e.into_inner()).evaluate(heard);
        wake.matched.then_some(wake.command)
    }

    /// Where the self-test will roll its own conversation back to.
    pub async fn history_mark(&self) -> usize {
        self.inner.checks.history_len().await
    }

    pub async fn history_rollback(&self, mark: usize) {
        self.inner.checks.history_truncate(mark).await;
    }

    /// Something Sir must hear about (reminder, finished timer, overheating GPU). Spoken right
    /// away when JAI is idle, otherwise as soon as the current answer is finished — an alert
    /// never cuts a reply short.
    /// A notice in the HUD (toast).
    pub fn notice(&self, message: String) {
        self.emit(HudEvent::Notice { message });
    }

    /// A line in the HUD's rail for three seconds: what he is at beside the conversation.
    pub fn badge(&self, label: String) {
        self.emit(HudEvent::QuickAction { label, ok: true });
    }

    /// Something of his failed: a notice in the alert colour, which stays longer.
    pub fn fault(&self, message: String) {
        self.emit(HudEvent::Error { message });
    }

    pub fn raise_alert(&self, message: String) {
        self.raise(message, Trigger::Alert);
    }

    /// An alert, said as `trigger` allows (`Forced`: whatever mode he is in, as Sir asked of a
    /// message rule: "always tell me, even when you're not listening").
    fn raise(&self, message: String, trigger: Trigger) {
        // While Sir is away: kept for his digest and sent to his phone (Discord DM).
        crate::away_mode::relay_alert(&message);
        crate::speech_gate::note_alert(&message);
        self.emit(HudEvent::Notice { message: message.clone() });
        // Sir's phone shows it too (the mobile satellite).
        self.tools().stark.push_to_satellite(&message);
        self.speak_when_free(message, trigger);
    }

    /// Says a line of his own now, or once whatever he is saying is over (45 s at most).
    fn speak_when_free(&self, line: String, trigger: Trigger) {
        if !self.busy() || self.inner.quitting.load(Ordering::Acquire) {
            self.speak_standalone(&line, false, trigger);
            return;
        }
        let app = self.clone();
        tokio::spawn(async move {
            let deadline = Instant::now() + Duration::from_secs(45);
            while app.busy() && Instant::now() < deadline {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
            app.speak_standalone(&line, false, trigger);
        });
    }

    /// "Good evening, Sir. All systems are online. You have 2 reminders today." (varied each start)
    pub fn startup_greeting(&self, restarted: bool) -> String {
        use chrono::Timelike;
        if restarted {
            return "I'm back online, Sir.".into();
        }
        let now = chrono::Local::now();
        // One look before the greeting: what is wrong is said instead of "all systems online".
        // (An optional model that is missing breaks nothing: he does without it.)
        let missing: Vec<&str> = crate::models::missing(&self.inner.config.snapshot()).iter().filter(|f| f.required).map(|f| f.label).collect();
        let problem = crate::briefing::startup_problem(&missing, &self.tools().monitor.latest().disks);
        let mut line = crate::briefing::startup_line_with(now.hour(), now.timestamp_subsec_micros() as usize, problem.as_deref());
        let today = self.tools().reminders.list().into_iter().filter(|r| r.due().date_naive() == now.date_naive()).count();
        match today {
            0 => {}
            1 => line.push_str(" You have one reminder today."),
            n => line.push_str(&format!(" You have {n} reminders today.")),
        }
        if self.inner.config.read(|c| c.interface.address.is_none()) {
            // First use: he asks once how Sir wants to be addressed (answered in `persona::address_reply`).
            line.push(' ');
            line.push_str(crate::persona::ADDRESS_QUESTION);
            crate::persona::mark_asked();
        }
        line
    }

    pub fn hud_state(&self) -> HudState {
        self.inner.hud.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn emit(&self, ev: HudEvent) {
        let _ = self.inner.events.send(ev);
    }

    fn turn_lock(&self) -> std::sync::MutexGuard<'_, Option<ActiveTurn>> {
        self.inner.turn.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn config_state(&self) -> ConfigState {
        let c = &self.inner.controls;
        let (start, release, multiplier, silence) = c.vad_live();
        let cfg = self.inner.config.snapshot();
        ConfigState {
            mic_enabled: c.mic_enabled.load(Ordering::Relaxed),
            ptt_active: c.ptt_active.load(Ordering::Relaxed),
            wake_word_required: c.wake_word_required.load(Ordering::Relaxed),
            vad_start_threshold: start,
            vad_release_threshold: release,
            silence_ms: silence,
            noise_multiplier: multiplier,
            window_secs: cfg.active_conversation_window_secs,
            model: cfg.primary_model,
            voice: self.inner.tts.voice(),
            voices: self.inner.tts.voices(),
            loudness_pct: self.inner.tts.volume(),
            requested_mic: c.requested_mic(),
            active_mic: c.active_mic(),
            requested_speaker: self.inner.tts.requested_device(),
            headset_off_speaker: cfg.headset_off_speaker,
            active_speaker: self.inner.tts.active_device(),
            stt_ready: self.inner.stt.is_ready(),
            stt_model: self.inner.stt.model_name(),
            tts_status: self.inner.tts.status(),
            hardware_profile: cfg.hardware_profile.display_name().to_string(),
            llm: self.inner.llm.status().detail,
            response_mode: self.tools().modality.get(),
            voice_muted: self.tools().modality.voice_muted(),
            sleeping: lifecycle::is_sleeping(),
        }
    }

    /// Tells the HUD that JAI is going offline.
    pub fn announce_shutdown(&self) {
        self.emit(HudEvent::Shutdown);
    }

    fn devices_event() -> HudEvent {
        HudEvent::Devices {
            inputs: crate::ears::list_input_devices(),
            outputs: crate::tts::list_output_devices(),
            speakers: crate::headset::speakers(),
        }
    }

    /// Everything a freshly opened HUD needs but the sound devices, which it asks for (at login the
    /// sound server may take seconds to name them).
    pub fn snapshot_events(&self) -> Vec<HudEvent> {
        let hud = self.hud_state();
        vec![
            HudEvent::ChatHistory { lines: self.tools().memory.recent_turns(24) },
            HudEvent::ConfigState(self.config_state()),
            HudEvent::Memories { items: self.tools().memory.list(200).unwrap_or_default(), query: None },
            HudEvent::Skills { items: self.tools().skills.list().unwrap_or_default() },
            HudEvent::SystemMetrics { telemetry: self.telemetry() },
            HudEvent::State { state: hud.state, detail: hud.detail, window_ms: self.inner.controls.window_remaining_ms() },
        ]
    }

    fn set_state(&self, state: &str, detail: impl Into<String>) {
        let detail = detail.into();
        {
            let mut hud = self.inner.hud.lock().unwrap_or_else(|e| e.into_inner());
            if hud.state == state && hud.detail == detail {
                return;
            }
            if hud.state != state {
                info!("[STATE] {} → {state} ({detail})", hud.state);
            }
            hud.state = state.to_string();
            hud.detail = detail.clone();
        }
        crate::screen_sense::state(state);
        // (J.A.I.OS's shell shows it as its lamp and its core.)
        #[cfg(target_os = "linux")]
        crate::os_link::state_changed(state);
        self.emit(HudEvent::State {
            state: state.to_string(),
            detail,
            window_ms: self.inner.controls.window_remaining_ms(),
        });
    }

    fn rest_state(&self) {
        if self.inner.controls.turn_active.load(Ordering::Acquire) {
            return;
        }
        let window = self.inner.controls.window_remaining_ms();
        if lifecycle::is_sleeping() {
            self.set_state("idle", "Sleeping");
        } else if window > 0 {
            self.set_state("listening", "Conversation window open — speak without the wake word");
        } else if self.inner.controls.wake_word_required.load(Ordering::Relaxed) {
            self.set_state("idle", "Awaiting \"JAI\"");
        } else {
            self.set_state("idle", "Hands-free — listening for speech");
        }
    }

    // ---------------------------------------------------------------- event loops -------

    fn spawn_loops(&self, channels: Channels, mut brain_rx: mpsc::UnboundedReceiver<BrainEvent>) {
        let Channels { mut audio, tts: mut tts_rx } = channels;

        let app = self.clone();
        tokio::spawn(async move {
            while let Some(ev) = audio.recv().await {
                app.on_audio(ev);
            }
        });

        let app = self.clone();
        tokio::spawn(async move {
            while let Some(ev) = tts_rx.recv().await {
                app.on_tts(ev);
            }
        });

        let app = self.clone();
        tokio::spawn(async move {
            while let Some(ev) = brain_rx.recv().await {
                app.on_brain(ev);
            }
        });

        // Language engine status (start-up, model installation progress, failures).
        let app = self.clone();
        let mut llm = self.inner.llm.subscribe();
        tokio::spawn(async move {
            let mut phase = llm.borrow().phase;
            while llm.changed().await.is_ok() {
                let status = llm.borrow_and_update().clone();
                if status.phase != phase {
                    let before = std::mem::replace(&mut phase, status.phase);
                    match phase {
                        // (That it is there after every start is no news.)
                        Phase::Ready if before == Phase::Starting => {}
                        Phase::Ready => app.emit(HudEvent::Notice { message: format!("Language engine ready ({}).", status.detail) }),
                        Phase::Installing => app.emit(HudEvent::Notice { message: format!("Language engine: {}", status.detail) }),
                        Phase::Unavailable => app.emit(HudEvent::Error { message: format!("Language engine: {}", status.detail) }),
                        Phase::Starting => {}
                    }
                }
                app.emit(HudEvent::ConfigState(app.config_state()));
            }
        });

        let app = self.clone();
        let mut telemetry = self.tools().monitor.subscribe();
        tokio::spawn(async move {
            while telemetry.changed().await.is_ok() {
                let t = telemetry.borrow_and_update().clone();
                app.emit(HudEvent::SystemMetrics { telemetry: t });
            }
        });

        // Reply-mode changes (voice, chat, tool, HUD selector) reach the HUD immediately.
        let app = self.clone();
        let mut modes = self.tools().modality.subscribe();
        tokio::spawn(async move {
            while modes.changed().await.is_ok() {
                modes.borrow_and_update();
                app.emit(HudEvent::ConfigState(app.config_state()));
            }
        });

        // Finished timers and other widget alerts.
        let app = self.clone();
        let mut alerts = self.tools().widgets.subscribe_alerts();
        tokio::spawn(async move {
            loop {
                match alerts.recv().await {
                    Ok(alert) => {
                        info!("[WIDGET] Alert from '{}': {}", alert.widget_id, alert.message);
                        // The timer that just rang is what "close that window" refers to now.
                        app.tools().focus.note_own_thing(crate::focus::OwnThing::Widget(alert.widget_id));
                        crate::announcements::asked_for();
                        app.raise_alert(alert.message);
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        // Due reminders.
        let app = self.clone();
        let mut due = self.tools().reminders.subscribe();
        tokio::spawn(async move {
            loop {
                match due.recv().await {
                    Ok(message) => {
                        crate::announcements::asked_for();
                        app.raise_alert(message);
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        // The personal manager: watcher alerts are spoken like reminders; its activity lights the core.
        let app = self.clone();
        let mut pim_events = self.tools().pim.subscribe();
        tokio::spawn(async move {
            loop {
                match pim_events.recv().await {
                    Ok(crate::pim::PimEvent::Alert(message)) => {
                        crate::phone_alarms::news(app.tools(), &message);
                        app.raise_alert(message);
                    }
                    Ok(crate::pim::PimEvent::Pulse { path, alert }) => app.emit(HudEvent::CorePulse { path, alert }),
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        // The Stark systems: core pulses, alerts, arrival at home, voice macros.
        let app = self.clone();
        let mut stark = self.tools().stark.subscribe();
        tokio::spawn(async move {
            loop {
                match stark.recv().await {
                    Ok(crate::stark::StarkEvent::Pulse { path, alert }) => app.emit(HudEvent::CorePulse { path, alert }),
                    Ok(crate::stark::StarkEvent::Alert(message)) => app.raise_alert(message),
                    Ok(crate::stark::StarkEvent::Insist(message)) => app.raise(message, Trigger::Forced),
                    Ok(crate::stark::StarkEvent::Notice(message)) => app.emit(HudEvent::Notice { message }),
                    Ok(crate::stark::StarkEvent::Arrived { distance_m }) => app.arrival_protocol(distance_m).await,
                    Ok(crate::stark::StarkEvent::RunMacro { name, steps, quiet }) => app.run_macro(name, steps, quiet),
                    Ok(crate::stark::StarkEvent::Say(line)) => app.speak_when_free(line, Trigger::System),
                    Ok(crate::stark::StarkEvent::Hush) => app.interrupt("a raised hand"),
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        // The orders Sir put off ("play music in one minute", `later`): when one falls due it
        // is carried out as if he had just said it, one after the other.
        let app = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(200)).await;
                // (An order Sir took from the ones on offer by a click: `did_you_mean::pick`.)
                for order in crate::did_you_mean::picked() {
                    info!("[MEANT] Carrying out the order Sir picked: '{order}'");
                    app.emit(HudEvent::Transcript { text: order.clone(), language: "text".into(), source: "chat".into(), wake_word: None, stt_ms: 0, audio_ms: 0 });
                    app.dispatch_turn(order, Instant::now(), 0, InputSource::TextGui);
                }
                let (due, missed) = crate::later::fall_due(chrono::Local::now());
                if let Some(line) = missed {
                    info!("[LATER] {line}");
                    crate::hud_notify::record(&line, false);
                    app.speak_when_free(line, Trigger::System);
                }
                for (at, order) in due {
                    match crate::system_power::power_request(&order).filter(|action| action.is_announced()) {
                        Some(action) => {
                            app.announce_power(action, at);
                            // ("In half an hour pause the music and shut down the PC.")
                            if let Some(order) = crate::compound_planner::beside_the_power(&order) {
                                app.run_put_off(order, false).await;
                            }
                        }
                        None => app.run_put_off(order, false).await,
                    }
                }
                // ("Stop the music after this song": the song is over.)
                for (order, quiet) in crate::later::due_now() {
                    app.run_put_off(order, quiet).await;
                }
                // … and what was to last a while ("make the HUD red for an hour") goes back.
                for (order, step, made) in crate::later::backs_due(chrono::Local::now()) {
                    if !crate::later::may_run_here() {
                        info!("[LATER] The end of '{order}' fell due: noted, not carried out (a test session leaves the PC alone)");
                        continue;
                    }
                    let done = step.done;
                    match app.tools().take_back(step, &made).await {
                        Ok(_) => {
                            let line = format!("As planned, Sir: {done}.");
                            info!("[LATER] The end of '{order}': {done}");
                            crate::hud_notify::record(&line, false);
                            app.speak_when_free(line, Trigger::System);
                        }
                        Err(why) => warn!("[LATER] The end of '{order}' was not carried out: {why}"),
                    }
                }
                // Games: after-game reminders, the school-night nudge, a download done; a game's
                // routine when it starts.
                for line in crate::kit_games::due_alerts() {
                    // ("2 things came in while you played. Shall I read them?")
                    if line.ends_with('?') {
                        app.tools().focus.note_offer(crate::focus::PendingOffer { tool: crate::away_mode::TOOL.into(), args: serde_json::json!({ "action": "digest" }), terminate: None });
                    }
                    app.raise_alert(line);
                }
                for order in crate::kit_games::due_orders() {
                    app.run_put_off(order, false).await;
                }
            }
        });

        // WhatsApp message cards (prepared, sent, cancelled) for the HUD chat.
        let app = self.clone();
        let mut cards = self.tools().stark.whatsapp.subscribe_cards();
        tokio::spawn(async move {
            loop {
                match cards.recv().await {
                    Ok(c) => app.emit(HudEvent::MessageCard { id: c.id, recipient: c.recipient, phone: c.phone, text: c.text, status: c.status }),
                    Err(broadcast::error::RecvError::Lagged(_)) => {}
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        });

        // The Guardian: every 10 s JAI looks for overheating, full VRAM / memory, a pegged CPU
        // or a nearly full drive, names the culprit and offers help ("yes" accepts the offer).
        let app = self.clone();
        tokio::spawn(async move {
            let mut guardian = crate::guardian::Guardian::new();
            let mut tick = tokio::time::interval(crate::guardian::CHECK_INTERVAL);
            loop {
                tick.tick().await;
                if !app.inner.config.read(|c| c.proactive_alerts) {
                    continue;
                }
                let t = app.telemetry();
                let mut due = guardian.check(&t, Instant::now());
                // (A warning Sir switched off: "stop warning me about memory".)
                app.inner.config.read(|c| due.retain(|a| crate::guardian::warns(c, a.kind.warning())));
                if due.is_empty() {
                    continue;
                }
                let (processes, gpu) = if crate::guardian::wants_processes(&due) {
                    tokio::task::spawn_blocking(|| (crate::diagnostics::top_processes(), crate::guardian::gpu_process_names())).await.unwrap_or_default()
                } else {
                    (Vec::new(), Vec::new())
                };
                for anomaly in due {
                    crate::guardian::note_told(&anomaly.kind);
                    let culprit = crate::guardian::culprit(&anomaly.kind, &processes, &gpu);
                    let (message, offer) = crate::guardian::compose(&anomaly, culprit.as_deref(), &t);
                    info!("[GUARDIAN] {:?} at {:.1}: {message}", anomaly.kind, anomaly.value);
                    // The same offer as a card: "yes" and "terminate it" are its buttons. A
                    // telemetry alert comes with its two pips.
                    crate::proactive_butler::show(&crate::proactive_butler::hardware(&anomaly, &message, &offer));
                    // (A card alone asks nothing: his next "yes" is the answer to something else.)
                    if anomaly.severity() != crate::speech_gate::Tier::Minor {
                        app.tools().focus.note_offer(crate::focus::PendingOffer {
                            tool: offer.primary.0.to_string(),
                            args: offer.primary.1,
                            terminate: offer.terminate,
                        });
                    }
                    app.emit(HudEvent::Guardian { message: message.clone() });
                    // Minor: the card only; major: when Sir is idle; critical: now (`speech_gate`).
                    if let Some(line) = crate::speech_gate::offer(message, anomaly.severity()) {
                        crate::tts::play_cue(crate::jai_voice_dsp::Earcon::Alert);
                        app.raise_alert(line);
                    }
                }
            }
        });

        // The butler: what starts within the quarter of an hour, a Minecraft crash, a failed
        // build — each as a card with its fix one click away.
        crate::proactive_butler::start(self.clone());

        // Conversation-window expiry and periodic state refresh.
        let app = self.clone();
        tokio::spawn(async move {
            let mut was_open = false;
            // (The switches as they stood at the last look: one that goes on while the privacy
            // lock is on is Sir's explicit word that he wants to see what is heard.)
            let mut showed = (true, true);
            let mut tick = tokio::time::interval(Duration::from_millis(250));
            loop {
                tick.tick().await;
                let open = app.inner.controls.window_remaining_ms() > 0;
                if was_open && !open {
                    info!("[STATE] Conversation window closed");
                    app.rest_state();
                }
                was_open = open;
                // "Don't listen for ten minutes", "until eight": the time is up.
                if crate::listening_lock::take_lapsed() {
                    app.listening_again();
                }
                // A secret sealed with another key: one card to enter it again.
                for line in crate::vault::take_unreadable() {
                    app.notice(line);
                }
                let shows = (app.inner.config.read(|c| c.interface.live_words), crate::hud_feel::subtitles().is_some());
                if (shows.0 && !showed.0) || (shows.1 && !showed.1) {
                    crate::listening_lock::show_asked();
                }
                showed = shows;
            }
        });
    }

    /// A lock with an end has run out by itself ("don't listen for ten minutes", "until eight"):
    /// he listens again and says so, as a notice on the HUD and in a short line of his own (once
    /// he is free to speak; never over an answer). When something else still keeps him from
    /// hearing, the notice says that instead and he claims nothing.
    fn listening_again(&self) {
        info!("[PRIVACY] The time is up: the lock is lifted");
        self.emit(HudEvent::ConfigState(self.config_state()));
        crate::gui::refresh();
        let kept_from_hearing = if !self.inner.controls.mic_enabled.load(Ordering::Acquire) {
            Some("the microphone is switched off")
        } else if lifecycle::is_sleeping() {
            Some("I am asleep until you wake me")
        } else if !crate::vram_guard::voice_wake_allowed() {
            Some("I am in standby")
        } else {
            None
        };
        if let Some(why) = kept_from_hearing {
            self.notice(format!("The time you gave me is up, Sir, but {why}."));
            return;
        }
        let line = crate::listening_lock::reply(crate::listening_lock::LockCommand::Resume);
        self.notice(line.clone());
        let app = self.clone();
        tokio::spawn(async move {
            // (As an alert waits: an answer under way is never cut short.)
            let deadline = Instant::now() + Duration::from_secs(45);
            while app.busy() && Instant::now() < deadline {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            // (Told not to listen again in the meantime: then he does not say that he listens.)
            if !crate::listening_lock::is_locked() && !app.busy() {
                app.speak_standalone(&line, false, Trigger::System);
            }
        });
    }

    fn on_audio(&self, ev: AudioEvent) {
        match ev {
            AudioEvent::Level(level) => self.emit(HudEvent::AudioLevel(level)),
            AudioEvent::Calibrated { noise_floor } => {
                self.emit(HudEvent::VadEvent {
                    event: "calibrated".into(),
                    detail: format!("noise floor {:.1} dBFS", crate::dsp::to_dbfs(noise_floor)),
                });
                self.emit(HudEvent::ConfigState(self.config_state()));
                self.rest_state();
            }
            AudioEvent::DeviceActive { name, sample_rate, channels } => {
                self.emit(HudEvent::Notice { message: format!("Microphone: {name} ({sample_rate} Hz, {channels} ch)") });
                self.emit(HudEvent::ConfigState(self.config_state()));
            }
            AudioEvent::SpeechStarted { barge_in, ptt } => {
                crate::voice_duck::voice(crate::voice_duck::SIR, true, &tokio::runtime::Handle::current());
                crate::screen_sense::look_now();
                // (Whisper is his from here: a video's clip being written along is dropped.)
                crate::live_subtitles::sir_speaks();
                crate::speech_gate::sir_speaks();
                crate::lyric_ear::sir_speaks();
                crate::mind_activity::chain(&["ears.rs", "vad.rs"]);
                let epoch = self.inner.speech_epoch.fetch_add(1, Ordering::AcqRel) + 1;
                let his = ptt || self.awaits_words();
                let listen = !ptt && !self.awaits_answer() && self.may_be_called();
                if self.mid_talk().begins(epoch, listen, barge_in, barge_in && self.inner.controls.hears_himself()) {
                    self.inner.hears_him_alone.store(false, Ordering::Release);
                }
                let quiet = self.inner.quiet_since.lock().unwrap_or_else(|e| e.into_inner()).map_or(Duration::MAX, |at| at.elapsed());
                let goes_on = quiet < SAME_SENTENCE;
                if !goes_on {
                    self.inner.run.store(epoch, Ordering::Release);
                }
                if his {
                    self.inner.his_speech.store(epoch, Ordering::Release);
                } else if !barge_in && quiet < TALK_GOES_ON {
                    let mut talk = self.inner.talk.lock().unwrap_or_else(|e| e.into_inner());
                    talk.push_back(epoch);
                    if talk.len() > 32 {
                        talk.pop_front();
                    }
                }
                // Sir is speaking: the desktop and the media session are read now, so the turn
                // that follows finds them in memory.
                crate::hyper_cortex::prefetch_context();
                // (Words over him, or with the key held, are for him: his good ear loads now.)
                if crate::vram_guard::is_dormant() && (ptt || barge_in && crate::vram_guard::game_now().is_none()) {
                    crate::vram_guard::wake("words over him");
                }
                // Sir is still finishing his thought: pull back the turn his first words started.
                let withdrawn = goes_on && self.withdraw_unanswered_turn();
                // (Whether the words are for him is known once they are heard, in
                // `process_utterance`: until then he waits, and with speakers, where he may be
                // hearing himself, he goes on.)
                if ptt && barge_in && !withdrawn {
                    self.interrupt("push-to-talk");
                    self.emit(HudEvent::VadEvent { event: "barge_in".into(), detail: String::new() });
                } else if barge_in && !withdrawn {
                    let speakers = self.inner.controls.hears_himself();
                    info!("[TURN] Speech over JAI: he {} until he knows whether he is meant", if speakers { "goes on" } else { "waits" });
                    if !speakers {
                        self.inner.tts.hold();
                    }
                }
                self.emit(HudEvent::VadEvent { event: "listening_active".into(), detail: if ptt { "ptt".into() } else { String::new() } });
                self.set_state("listening", if ptt { "Push-to-talk — listening" } else { "listening_active" });
            }
            AudioEvent::Paused { pcm, speech_ms } => {
                self.call_off_live_words(false);
                self.start_head_start(pcm, speech_ms)
            }
            AudioEvent::SoFar { pcm, speech_ms, words } => {
                self.look_for_calls(&pcm);
                if words {
                    self.live_words_ahead(pcm, speech_ms);
                }
            }
            AudioEvent::Resumed => self.call_off_head_start(),
            AudioEvent::Discarded { speech_ms } => {
                crate::voice_duck::voice(crate::voice_duck::SIR, false, &tokio::runtime::Handle::current());
                self.call_off_head_start();
                self.call_off_live_words(true);
                self.mid_talk().ends(self.inner.speech_epoch.load(Ordering::Acquire), &[]);
                crate::hud_lines::speech_over();
                self.emit(HudEvent::VadEvent { event: "discarded".into(), detail: format!("{speech_ms} ms") });
                self.rest_state();
                self.go_on();
            }
            AudioEvent::Utterance(u) => {
                crate::voice_duck::voice(crate::voice_duck::SIR, false, &tokio::runtime::Handle::current());
                crate::highlights::heard(&u.pcm, self.tools());
                // (The sentence itself must never wait behind a guess at half of it.)
                self.call_off_live_words(true);
                *self.inner.quiet_since.lock().unwrap_or_else(|e| e.into_inner()) = Some(u.ended_at);
                let why = match u.reason {
                    EndReason::Silence => format!("{} ms silence", u.silence_ms),
                    EndReason::MaxLength => "length cap".to_string(),
                    EndReason::PttReleased => "push-to-talk released".to_string(),
                };
                self.emit(HudEvent::VadEvent {
                    event: "speech_ended".into(),
                    detail: format!("{} ms voiced, {why}", u.speech_ms),
                });
                // Whisper still loading: keep up to two utterances and hear them once it is ready.
                static WAITING: AtomicUsize = AtomicUsize::new(0);
                let waits = !self.inner.stt.is_ready();
                if waits {
                    if WAITING.fetch_add(1, Ordering::AcqRel) >= 2 {
                        WAITING.fetch_sub(1, Ordering::AcqRel);
                        warn!("[STT] Speech captured but Whisper is not ready yet; dropped.");
                        self.rest_state();
                        return;
                    }
                    info!("[STT] Whisper is not ready yet; the speech waits for it.");
                }
                self.set_state("thinking", TRANSCRIBING);
                let epoch = self.inner.speech_epoch.load(Ordering::Acquire);
                self.mid_talk().ends(epoch, &u.pcm);
                STT_PENDING.fetch_add(1, Ordering::AcqRel);
                let app = self.clone();
                tokio::spawn(async move {
                    if waits {
                        let until = Instant::now() + Duration::from_secs(120);
                        while !app.inner.stt.is_ready() && Instant::now() < until {
                            tokio::time::sleep(Duration::from_millis(250)).await;
                        }
                        WAITING.fetch_sub(1, Ordering::AcqRel);
                    }
                    app.process_utterance(u, epoch, epoch, false, None).await;
                    // (Unless somebody has begun to speak again: then that is heard first.)
                    if app.inner.speech_epoch.load(Ordering::Acquire) == epoch {
                        app.go_on();
                    }
                    STT_PENDING.fetch_sub(1, Ordering::AcqRel);
                });
            }
            AudioEvent::MicTest { pcm, peak, rms, mic } => {
                let app = self.clone();
                tokio::spawn(async move { app.finish_mic_test(pcm, peak, rms, mic).await });
            }
            AudioEvent::Acoustic(ev, clip) => {
                let app = self.clone();
                tokio::spawn(async move { app.on_acoustic(ev, clip).await });
            }
        }
    }

    /// A pause that may be the end of the utterance: Whisper starts on the words so far, and what
    /// they ask for (when they carry JAI's name) is fetched ahead. Nothing is carried out here.
    fn start_head_start(&self, pcm: Vec<f32>, speech_ms: u32) {
        self.call_off_head_start();
        // Not while Whisper sleeps, and not for a piece that will be heard together with audio
        // held from before (the transcript would be of the wrong clip).
        let held = self.inner.carry_audio.lock().unwrap_or_else(|e| e.into_inner()).is_some();
        if held || !self.inner.stt.is_ready() || !crate::vram_guard::voice_wake_allowed() {
            return;
        }
        let samples = pcm.len();
        let called_off = Arc::new(AtomicBool::new(false));
        let (ready, transcript) = tokio::sync::watch::channel(None);
        *self.inner.head_start.lock().unwrap_or_else(|e| e.into_inner()) = Some(HeadStart { samples, speech_ms, at: Instant::now(), called_off: Arc::clone(&called_off), transcript });
        let epoch = self.inner.speech_epoch.load(Ordering::Acquire);
        let his = self.known_his(epoch);
        let app = self.clone();
        tokio::spawn(async move {
            let result = app.hear_sparing(pcm, speech_ms, his, epoch, called_off).await;
            if let Ok(t) = &result {
                if app.live_words_wanted() {
                    crate::hud_lines::heard(&t.text);
                }
                let wake = app.inner.wake.read().unwrap_or_else(|e| e.into_inner()).evaluate(&t.text);
                if wake.matched && !wake.command.trim().is_empty() && !crate::listening_lock::is_locked() && !lifecycle::is_sleeping() {
                    crate::meaning::wake();
                    crate::hyper_cortex::anticipate(app.tools(), &wake.command);
                }
            }
            let _ = ready.send(Some(result));
        });
    }

    /// The words of a clip. Beside a game they are heard by the scout on the processor first
    /// (`stt::start_scout`), and the good ear on the card hears only what may be for him (`his`:
    /// it is known to be) and was no plain order heard clearly: the frames stay the game's, and
    /// "what time is it?" is there half a second sooner. Where nothing but his name would make
    /// them his, the name ear listens before anybody writes them down (`NOT_CALLED`).
    async fn hear_sparing(&self, pcm: Vec<f32>, speech_ms: u32, his: bool, epoch: u64, called_off: Arc<AtomicBool>) -> Result<crate::stt::Transcript, String> {
        let mut called = false;
        if !his && self.may_spare(epoch) {
            match name_heard(&pcm).await {
                Verdict::No => return Err(NOT_CALLED.into()),
                verdict => called = verdict == Verdict::Yes,
            }
        }
        self.hear_scouted(pcm, speech_ms, his, called, None, called_off).await
    }

    /// Beside a game the scout hears it first. `called`: his name surely stands in it; should the
    /// scout miss it, the good ear has the last word. (Of a `moment` in other talk an order is
    /// enough.)
    async fn hear_scouted(&self, pcm: Vec<f32>, speech_ms: u32, his: bool, called: bool, moment: Option<&Moment>, called_off: Arc<AtomicBool>) -> Result<crate::stt::Transcript, String> {
        let ordered = |t: &crate::stt::Transcript| moment.is_some_and(|m| matches!(m.judge(&t.text, &self.inner.wake.read().unwrap_or_else(|e| e.into_inner()), true), Look::Order(_)));
        let stt = &self.inner.stt;
        if stt.scouts() {
            match stt.scout(pcm.clone(), speech_ms, Some(Arc::clone(&called_off))).await {
                // (In standby the good ear is not loaded for what nobody can make out. On 2026-12-25,
                // 21:02 to 21:26, it came and went twelve times beside a game, 823 MB of the card each time.)
                Ok(t) if t.text.is_empty() && !his && !called && crate::vram_guard::is_dormant() => return Ok(t),
                Ok(t) if !t.text.is_empty() && (!his && !called && !self.may_be_his(&t.text) || self.heard_enough(&t, his) || ordered(&t)) => return Ok(t),
                _ if called_off.load(Ordering::Acquire) => return Err(crate::stt::CALLED_OFF.into()),
                _ => {}
            }
        }
        stt.transcribe_ahead(pcm, speech_ms, called_off).await
    }

    /// Whether the scout was sure of what it heard, and that is an order in which a small ear
    /// has nothing to spell wrongly, or a plain no to a question of his. (A yes may delete, send
    /// or shut down something: the good ear hears it too.)
    fn heard_enough(&self, t: &crate::stt::Transcript, his: bool) -> bool {
        let quality = crate::stt::HeardQuality { avg_logprob: t.avg_logprob, language_prob: t.language_prob, no_speech: t.no_speech };
        quality.confident()
            && match self.wake_command(&t.text) {
                Some(order) => crate::brain::nothing_to_spell(&order),
                None => his && (crate::intents::is_negation(&t.text) || crate::brain::nothing_to_spell(&t.text)),
            }
    }

    /// Whether this speech is known to be for him, or is the rest of an order he holds back.
    fn known_his(&self, epoch: u64) -> bool {
        self.inner.his_speech.load(Ordering::Acquire) == epoch || self.has_carry()
    }

    /// Whether he takes what is said now without his name in it: a question of his is open, he
    /// listens for something of Sir's (dictation, the journal, a drill), or a conversation is
    /// under way that needs no name.
    fn awaits_words(&self) -> bool {
        let c = &self.inner.controls;
        let named = c.wake_word_required.load(Ordering::Relaxed);
        let talking = || c.window_remaining_ms() > 0 || c.turn_active.load(Ordering::Acquire) || self.room().scene(Instant::now()).since_him.is_some_and(|s| s < 25.0);
        !named || (!self.inner.config.read(|c| c.name_only) && talking()) || self.awaits_answer()
    }

    /// Whether what is said now may be the answer to a question of his, or is taken down word for
    /// word (dictation, the journal, a drill): no order is cut out of that.
    fn awaits_answer(&self) -> bool {
        crate::hud_lines::offered().is_some()
            || crate::ask_first::pending().is_some()
            || crate::did_you_mean::current().is_some()
            || crate::missing::waits()
            || crate::light_talk::waits()
            || self.inner.brain.event_waits_for("")
            || crate::conditions::waits()
            || crate::voice_setup::active()
            || crate::kit_voice::waits()
            || crate::kit_voice::coach_active()
            || crate::kit_typing::dictating()
            || crate::chess::awaits()
            || crate::journal::running()
            || crate::drill::running()
            || crate::interpreter::running()
            || crate::animal_game::running()
            || crate::song_quiz::running()
    }

    /// Whether nothing but his name could make this speech his, and writing it down would take
    /// the processor: then `name_ear` listens first. (Not for what follows a while of quiet, or
    /// is said over him: "I'm home", "stop", and an order he may ask about, are his without it.)
    fn may_spare(&self, epoch: u64) -> bool {
        let c = &self.inner.controls;
        let stt = &self.inner.stt;
        self.inner.talk.lock().unwrap_or_else(|e| e.into_inner()).contains(&epoch)
            && (stt.scouts() || !stt.on_card())
            && self.inner.config.read(|c| c.name_only && crate::name_ear::knows(&c.wake_words))
            // (In standby he shows nobody's words before he is called.)
            && (crate::vram_guard::is_dormant() || !self.live_words_wanted())
            && !self.awaits_words()
            && c.window_remaining_ms() == 0
            && !c.turn_active.load(Ordering::Acquire)
            && !self.tools().focus.asks()
            && !crate::workshop::asked_lately()
            && !crate::sound_sense::others_awaited()
            && !crate::room_camera::watching()
            && !crate::listening_lock::is_locked()
            && !lifecycle::is_sleeping()
    }

    /// The clips nobody wrote down, without those too old to be meant.
    fn unwritten(&self) -> std::sync::MutexGuard<'_, Vec<(Instant, Vec<f32>, u32)>> {
        let mut clips = self.inner.unwritten.lock().unwrap_or_else(|e| e.into_inner());
        clips.retain(|(at, ..)| at.elapsed() < Heard::STITCH_SPAN);
        clips
    }

    /// Sir means the words before his name, and nobody wrote those down: they are now.
    async fn write_down(&self, said: Instant) {
        let clips = std::mem::take(&mut *self.unwritten());
        let heard = &self.inner.heard;
        if clips.last().is_none_or(|(at, ..)| said.duration_since(*at) > Heard::REFERENCE_WINDOW) && !heard.lock().unwrap_or_else(|e| e.into_inner()).referable(said) {
            return;
        }
        for (at, pcm, speech_ms) in clips.into_iter().rev().take(Heard::CAPACITY).rev() {
            if let Ok(t) = self.inner.stt.transcribe(pcm, speech_ms).await {
                heard.lock().unwrap_or_else(|e| e.into_inner()).push_at(&crate::wake::canon(&t.text), true, at);
            }
        }
    }

    /// Whether his name may stand in it, however it was spelt.
    pub fn may_be_named(&self, text: &str) -> bool {
        self.inner.wake.read().unwrap_or_else(|e| e.into_inner()).may_be_named(text)
    }

    /// Whether what the scout wrote down may be for him: his name, an order he knows, or words
    /// that lift the privacy lock, wake him or answer the Workshop.
    fn may_be_his(&self, text: &str) -> bool {
        self.may_be_named(text)
            || crate::ears::known_command(text)
            || lifecycle::is_wake_up_phrase(text)
            || crate::workshop::would_answer(text)
            || (crate::room_camera::watching() && crate::room_camera::is_stop(text))
            || (crate::listening_lock::is_locked() && crate::listening_lock::verdict(text, true) != crate::listening_lock::Verdict::Ignored)
            || (!self.inner.config.read(|c| c.name_only) && crate::ears::direct_intent(text))
    }

    /// Beside a game: his name is looked for in the first words while they are still being spoken
    /// (by the name ear where that will do, else by the scout). With it in them the good ear hears
    /// the sentence from its first pause on, as ever. (What hardly holds it waits for that pause: a
    /// third of the scout's work beside a game was to look at such beginnings, 2026-12-29.)
    fn look_for_his_name(&self, pcm: Vec<f32>, speech_ms: u32) {
        let epoch = self.inner.speech_epoch.load(Ordering::Acquire);
        if speech_ms < 400 || self.known_his(epoch) || !crate::vram_guard::voice_wake_allowed() || self.inner.scouted.swap(epoch, Ordering::AcqRel) == epoch {
            return;
        }
        let app = self.clone();
        tokio::spawn(async move {
            if app.may_spare(epoch) && matches!(name_heard(&pcm).await, Verdict::No | Verdict::Hardly) {
                return;
            }
            let Ok(t) = app.inner.stt.scout(pcm, speech_ms, None).await else { return };
            if app.may_be_his(&t.text) {
                app.inner.his_speech.fetch_max(epoch, Ordering::AcqRel);
                if crate::vram_guard::is_dormant() && app.wake_command(&t.text).is_some() {
                    crate::vram_guard::wake("his name, mid-sentence");
                }
            }
        });
    }

    /// Whether Sir's words are shown while he speaks: the setting is on and no game is on a screen
    /// (there the extra decodes would cost frames). Not while he is told not to listen: what
    /// the microphone hears then is neither decoded for the screen nor put on it (2026-11-13:
    /// after "don't listen" the song in the room went on appearing under the emblem), unless
    /// Sir asks to see it while the lock is on.
    fn live_words_wanted(&self) -> bool {
        self.inner.config.read(|c| c.interface.live_words) && crate::listening_lock::may_show_heard() && !crate::hud_feel::game_on_screen() && !crate::platform::in_test_session()
    }

    /// The words so far, while Sir is still speaking: transcribed for the HUD's live line when
    /// Whisper has nothing else to do. Called off the moment the utterance pauses or ends.
    fn live_words_ahead(&self, pcm: Vec<f32>, speech_ms: u32) {
        if self.inner.stt.scouts() {
            return self.look_for_his_name(pcm, speech_ms);
        }
        // In standby his name in the words so far starts loading the model before he has finished.
        let warm_up = crate::vram_guard::is_dormant();
        if !(warm_up || self.live_words_wanted()) || !self.inner.stt.is_ready() || !crate::vram_guard::voice_wake_allowed() {
            return;
        }
        // One decode at a time, and never beside a head start.
        if self.inner.head_start.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            return;
        }
        let mut running = self.inner.live_decode.lock().unwrap_or_else(|e| e.into_inner());
        if running.is_some() {
            return;
        }
        let called_off = Arc::new(AtomicBool::new(false));
        *running = Some((Arc::clone(&called_off), None));
        drop(running);
        let epoch = self.inner.speech_epoch.load(Ordering::Acquire);
        let (app, clip) = (self.clone(), pcm.clone());
        tokio::spawn(async move {
            let result = app.inner.stt.transcribe_ahead(pcm, speech_ms, Arc::clone(&called_off)).await;
            let mut running = app.inner.live_decode.lock().unwrap_or_else(|e| e.into_inner());
            running.take_if(|(flag, _)| Arc::ptr_eq(flag, &called_off));
            drop(running);
            if let (Ok(t), false) = (result, called_off.load(Ordering::Acquire)) {
                if app.inner.wake.read().unwrap_or_else(|e| e.into_inner()).is_his(&t.text) {
                    *app.inner.called_so_far.lock().unwrap_or_else(|e| e.into_inner()) = Some((epoch, t.text.clone(), clip));
                }
                if app.wake_command(&t.text).is_some() {
                    app.inner.his_speech.fetch_max(epoch, Ordering::AcqRel);
                    if warm_up && crate::vram_guard::is_dormant() {
                        crate::vram_guard::wake("his name, mid-sentence");
                    }
                }
                if app.live_words_wanted() {
                    crate::hud_lines::heard(&t.text);
                }
            }
        });
    }

    /// The utterance paused or (`over`) ended: a guess at the words so far that is still being
    /// decoded stops, so Whisper is free for the sentence. A look at a call in the middle of talk
    /// goes on: with a pause at every comma it would never be done. (One at a sentence that began
    /// with his name is no use once all of that is there.)
    fn call_off_live_words(&self, over: bool) {
        let mut running = self.inner.live_decode.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((flag, _)) = running.take_if(|(_, look)| look.is_none_or(|front| over && front)) {
            flag.store(true, Ordering::Release);
        }
    }

    fn mid_talk(&self) -> std::sync::MutexGuard<'_, crate::mid_talk::Talk> {
        self.inner.mid_talk.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether the speech that begins may hold a call of him that is to be found while it goes on
    /// (`mid_talk`): he answers to the name the small ear knows, and may listen.
    fn may_be_called(&self) -> bool {
        self.inner.config.read(|c| crate::name_ear::knows(&c.wake_words))
            && crate::vram_guard::voice_wake_allowed()
            && !crate::listening_lock::is_locked()
            && !lifecycle::is_sleeping()
    }

    /// While somebody is still speaking: whether he was called in the middle of it (`mid_talk`).
    /// One look at a time.
    fn look_for_calls(&self, pcm: &[f32]) {
        let epoch = self.inner.speech_epoch.load(Ordering::Acquire);
        if !self.inner.stt.is_ready() || !self.mid_talk().listens(epoch) {
            return;
        }
        let Ok(looking) = Arc::clone(&self.inner.looking).try_lock_owned() else { return };
        let (app, pcm) = (self.clone(), pcm.to_vec());
        tokio::spawn(async move {
            let ear = app.clone();
            let found = tokio::task::spawn_blocking(move || {
                ear.others_go_on(epoch, &pcm);
                // (His own voice from the speakers is nobody else's talk.)
                let himself = ear.mid_talk().himself;
                ear.with_lone_ear(|lone| {
                    // (Beside a game the processor is the game's.)
                    let said = if ear.inner.stt.scouts() {
                        *lone = Default::default();
                        None
                    } else {
                        lone.goes_on(&ear.inner.mid_talk, epoch, &pcm, &|clip| !himself && ear.others_speak(clip) && crate::loud_room::available())
                    };
                    let moment = ear.mid_talk().goes_on(epoch, &pcm);
                    (moment.filter(|_| said.is_none()).map(|moment| lone.alone(&ear.inner.mid_talk, moment)), said)
                })
            });
            let order = match found.await {
                Ok((_, Some(said))) => app.hear_among_others(said, epoch).await,
                Ok((Some(moment), _)) => app.hear_moment(moment, epoch).await,
                _ => None,
            };
            if let Some(order) = order {
                let _ = order.await;
            }
            // (Whoever waits for it to hear all of the speech comes after the order.)
            drop(looking);
        });
    }

    /// Hears a moment his name was heard in on its own, and carries out what he is asked there:
    /// what it returns is that being done.
    async fn hear_moment(&self, moment: Moment, epoch: u64) -> Option<tokio::task::JoinHandle<()>> {
        let called_off = Arc::new(AtomicBool::new(false));
        if !moment.over {
            // (In the live line's place.)
            self.call_off_live_words(true);
            *self.inner.live_decode.lock().unwrap_or_else(|e| e.into_inner()) = Some((Arc::clone(&called_off), Some(moment.front)));
        }
        let (mut look, mut heard) = (Look::Nothing, None);
        for lead in crate::mid_talk::LEADS {
            let clip = moment.clip(lead);
            if heard.as_ref().is_some_and(|(_, shorter): &(crate::stt::Transcript, Vec<f32>)| shorter.len() == clip.len()) {
                break;
            }
            let mut t = match self.hear_scouted(clip.clone(), (clip.len() / 16) as u32, false, moment.sure, Some(&moment), Arc::clone(&called_off)).await {
                Ok(t) => t,
                Err(e) if e == crate::stt::CALLED_OFF => return None,
                Err(_) => continue,
            };
            // (Sung, or beside music, the recogniser is unsure of its words. The ear was sure of his name.)
            if t.text.is_empty() && moment.trusts(&t.unsure, &self.inner.wake.read().unwrap_or_else(|e| e.into_inner())) {
                t.text = std::mem::take(&mut t.unsure);
            }
            let whole = clip.len() == moment.clip(usize::MAX).len();
            let mut said = moment.judge(&t.text, &self.inner.wake.read().unwrap_or_else(|e| e.into_inner()), whole);
            // (In a loud room once more, without what lies over his words: beside other people's talk every second one is theirs.)
            // (Where others talk his sentences are heard by themselves anyway: `hear_among_others`.)
            let alone = whole && !self.hears_him_alone() && (moment.sure || crate::loud_room::loud(&clip));
            if alone && !matches!(said, Look::Waits | Look::Order(_)) {
                if let Some(again) = self.hear_again(clip.clone(), &called_off, false).await {
                    let now = moment.judge(&again.text, &self.inner.wake.read().unwrap_or_else(|e| e.into_inner()), whole);
                    if matches!(now, Look::Waits | Look::Order(_)) || said == Look::Nothing {
                        (said, t) = (now, again);
                    }
                }
            }
            tracing::debug!("[CALL] Where his name was heard (sure: {}, over: {}, {} ms): {said:?} in '{}'", moment.sure, moment.over, clip.len() / 16, t.text);
            let order = matches!(said, Look::Waits | Look::Timed(_) | Look::Order(_));
            if order || look == Look::Nothing {
                (look, heard) = (said, Some((t, clip)));
            }
            // (Nobody is named in it, nor was the ear sure of that: it was another word.)
            if order && !matches!(look, Look::Timed(_)) || look == Look::Nothing && !moment.sure {
                break;
            }
        }
        if let (true, Look::Timed(called)) = (moment.over, &look) {
            look = Look::Order(crate::wake::Called { order: format!("{}, {}", called.before, called.order), ..called.clone() });
        }
        let mut running = self.inner.live_decode.lock().unwrap_or_else(|e| e.into_inner());
        running.take_if(|(flag, _)| Arc::ptr_eq(flag, &called_off));
        drop(running);
        let (over, mut talk) = (moment.over, self.mid_talk());
        let mine = if over { talk.judged(&moment, matches!(look, Look::Order(_))) } else { talk.looked(&moment, &look) };
        let over_him = talk.over_him;
        drop(talk);
        let (Look::Order(called), Some((mut t, pcm)), true) = (look, heard, mine) else { return None };
        info!("[CALL] Called in the middle of other talk{}: '{}'", if over { "" } else { ", which goes on" }, called.order);
        t.text = format!("{}, {}", crate::wake::NAME, called.order);
        let (speech_ms, (pcm, his)) = ((pcm.len() / 16) as u32, moment.call(&called.order, called.behind));
        let u = Utterance { speech_ms, pcm, silence_ms: 0, reason: EndReason::Silence, barge_in: over_him, ptt: false, in_window: false, ended_at: Instant::now() };
        Some(self.carry_out_call(u, epoch, t, his))
    }

    /// The print of the voice in a clip without the music or the other people that lie over it (`loud_room::again`), and, where it
    /// was other people, the clip with nobody but him. None: nothing does, or a game needs the processor.
    async fn print_beneath(&self, sound: Vec<f32>) -> Option<(Vec<f32>, Option<Vec<f32>>)> {
        if self.inner.stt.scouts() || !crate::loud_room::available() {
            return None;
        }
        let beneath = move || {
            let (clear, others) = crate::loud_room::without_others(&sound).ok()??;
            Some((crate::speaker_id::print_of(&clear).ok()?, others.then_some(clear)))
        };
        tokio::task::spawn_blocking(beneath).await.ok()?
    }

    /// What of `text` Sir said, who is known only by what is left of its sound without the people that talked over him (`clip`).
    /// None: an `order` that somebody else gave beside him.
    async fn his_words(&self, text: &str, clip: Vec<f32>, order: bool) -> Option<String> {
        let named = !matches!(name_heard(&clip).await, Verdict::No | Verdict::Hardly);
        let ms = (clip.len() / 16) as u32;
        let own = self.inner.stt.transcribe_ahead(clip, ms, Arc::default()).await.map(|t| crate::wake::canon(&t.text)).unwrap_or_default();
        let (all, his) = (crate::ear::words(text), crate::ear::words(&own));
        let theirs = all.iter().filter(|word| !his.contains(word)).count();
        if theirs < 4 && theirs * 2 <= all.len() || named && (order || crate::ear::leads_somewhere(text, &crate::ear::is_read)) {
            return Some(text.to_string());
        }
        (!order).then_some(own)
    }

    /// An order by his name that stood in the words of a speech while it went on, with all of those words and their sound, where in
    /// the end (`said`) somebody else's stand in its place: where two speak at once, Whisper follows one of them.
    fn called_before(&self, from: u64, epoch: u64, said: &str) -> Option<(String, String, Vec<f32>)> {
        let so_far = self.inner.called_so_far.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let (_, words, clip) = so_far.filter(|(of, ..)| (from..=epoch).contains(of))?;
        let order = {
            let wake = self.inner.wake.read().unwrap_or_else(|e| e.into_inner());
            wake.out_of_talk(&words).unwrap_or_else(|| wake.evaluate(&crate::wake::canon(&words)).command)
        };
        let (own, all) = (crate::ear::words(&order), crate::ear::words(said));
        let lost = own.iter().filter(|word| !all.contains(word)).count() * 2 > own.len();
        let whole = || !crate::intents::looks_incomplete(&order) && (words.trim_end().ends_with('?') || crate::ear::leads_somewhere(&order, &crate::ear::is_read));
        (lost && whole()).then_some((order, words, clip))
    }

    /// Whether the words Whisper wrote down at the last pause of a speech hold an order to him in the middle of other people's talk.
    async fn in_talk(&self, ahead: Option<&mut HeadStart>, from: u64, epoch: u64) -> bool {
        /// (He waits for what follows in any case: a moment for these words is nothing.)
        const MOST: Duration = Duration::from_millis(600);
        let Some(head) = ahead else { return false };
        let heard = tokio::time::timeout(MOST, head.transcript.wait_for(|t| t.is_some())).await.ok().and_then(Result::ok).and_then(|t| (*t).clone()).and_then(Result::ok);
        let Some(heard) = heard else { return false };
        let taken_out = self.inner.wake.read().unwrap_or_else(|e| e.into_inner()).out_of_talk(&heard.text).is_some();
        taken_out || self.called_before(from, epoch, &heard.text).is_some()
    }

    /// Whether it is plainly somebody else who speaks at the end of what was said so far.
    fn somebody_else(&self, pcm: &[f32]) -> bool {
        /// So much of it is looked at, and in so much of that (in 20 ms) somebody speaks: two words of Sir's own tell nothing.
        const LAST: usize = 24_000;
        const SPOKEN: usize = 50;
        // (Under loud music Sir himself is hardly like his print.)
        if pcm.len() < LAST || crate::loud_room::loud(pcm) {
            return false;
        }
        let last = &pcm[pcm.len() - LAST..];
        let power: Vec<f32> = last.chunks(320).map(|c| c.iter().map(|x| x * x).sum()).collect();
        let voice = power.iter().copied().fold(0.0, f32::max) / 144.0;
        let his = self.inner.config.read(|c| crate::speaker_id::known(&c.memory_db_path));
        power.iter().filter(|p| **p > voice).count() >= SPOKEN && his.zip(crate::speaker_id::print_of(last).ok()).is_some_and(|(his, print)| his.likeness_of(&print) < his.bar() - PLAINLY_ANOTHER)
    }

    /// Whether anybody but Sir speaks in a clip, as far as his voice print tells. (Not where music is as loud as he is: that takes
    /// another ear.)
    fn others_speak(&self, clip: &[f32]) -> bool {
        let his = self.inner.config.read(|c| crate::speaker_id::known(&c.memory_db_path));
        !crate::loud_room::loud(clip) && his.zip(crate::speaker_id::print_of(clip).ok()).is_some_and(|(his, print)| his.likeness_of(&print) < his.bar() + CLEARLY_HIS)
    }

    /// Whether his ear for Sir's voice alone listens to the talk that is going on.
    fn hears_him_alone(&self) -> bool {
        self.inner.hears_him_alone.load(Ordering::Acquire)
    }

    /// (Not on the runtime's threads: it takes its time.)
    fn with_lone_ear<R>(&self, work: impl FnOnce(&mut crate::mid_talk::LoneEar) -> R) -> R {
        let mut ear = crate::crash_guard::lock(&self.inner.lone_ear);
        let done = work(&mut ear);
        self.inner.hears_him_alone.store(ear.on(), Ordering::Release);
        done
    }

    /// Other people's talk in which that ear listens goes on over the end of a speech, and so may a sentence of Sir's: the speech
    /// is heard as a whole once the ear has gone past it. False: nobody speaks any more, and what he said last is still to be heard.
    async fn goes_past(&self, epoch: u64) -> bool {
        /// (The ears took 450 ms of silence for the end; a sentence of his among others is over after 700.)
        const BREATH: Duration = Duration::from_millis(250);
        const MOST: Duration = Duration::from_millis(3000);
        let began = Instant::now();
        let goes = async {
            loop {
                tokio::time::sleep(Duration::from_millis(50)).await;
                if self.inner.controls.in_speech.load(Ordering::Acquire) {
                    let app = self.clone();
                    if tokio::task::spawn_blocking(move || crate::crash_guard::lock(&app.inner.lone_ear).past(&app.inner.mid_talk, epoch)).await.unwrap_or(true) {
                        return true;
                    }
                } else if began.elapsed() >= BREATH {
                    return false;
                }
            }
        };
        // (While that ear works off what it is behind, asking it takes as long as that.)
        tokio::time::timeout(MOST, goes).await.unwrap_or(true)
    }

    /// A sentence of Sir's among other people's talk, with nothing in it but his voice: where it is for J.A.I., what it returns
    /// is that being done.
    async fn hear_among_others(&self, said: crate::mid_talk::Sentence, epoch: u64) -> Option<tokio::task::JoinHandle<()>> {
        let speech_ms = (said.pcm.len() / 16) as u32;
        // (Beside a game, and in standby, only what holds his name is written down.)
        if self.may_spare(epoch) && name_heard(&said.pcm).await == Verdict::No {
            return None;
        }
        let mut t = self.inner.stt.transcribe_ahead(said.pcm.clone(), speech_ms, Arc::default()).await.ok()?;
        let for_him = |text: &str| self.inner.wake.read().unwrap_or_else(|e| e.into_inner()).among_others(text);
        let leads = |order: &str| crate::ear::leads_somewhere(&crate::wake::canon(order), &crate::ear::is_read);
        let (mut his, mut wide) = (for_him(&t.text), false);
        if !his.as_deref().is_some_and(leads) && name_heard(&said.pcm).await != Verdict::No {
            for clip in [&said.wide, &said.raw] {
                let Ok(again) = self.inner.stt.transcribe_ahead(clip.clone(), speech_ms, Arc::default()).await else { break };
                if let Some(better) = for_him(&again.text).filter(|order| his.is_none() || leads(order)) {
                    (t, his, wide) = (again, Some(better), true);
                }
                if his.as_deref().is_some_and(leads) {
                    break;
                }
            }
        }
        tracing::debug!("[CALL] Sir's own sentence among others' talk ({speech_ms} ms): '{}' is for him: {}", t.text, his.is_some());
        let order = his?;
        if !self.mid_talk().carried(&said) {
            return None;
        }
        info!("[CALL] Called among other people's talk: '{order}'");
        let (pcm, his) = said.sound_of(&order, &t.text, wide);
        t.text = order;
        let u = Utterance { speech_ms, pcm, silence_ms: 0, reason: EndReason::Silence, barge_in: self.mid_talk().over_him, ptt: false, in_window: false, ended_at: Instant::now() };
        Some(self.carry_out_call(u, epoch, t, Some(his)))
    }

    /// The words of a clip once more, without the music or the other people that lie over them (`loud_room::again`). None: there
    /// is nothing to take away, or a game runs, which needs the processor. `unwritten`: not even the log holds them.
    async fn hear_again(&self, clip: Vec<f32>, called_off: &Arc<AtomicBool>, unwritten: bool) -> Option<crate::stt::Transcript> {
        if self.inner.stt.scouts() || !crate::loud_room::available() {
            return None;
        }
        let clear = move || crate::loud_room::again(&clip).unwrap_or_else(|e| {
            warn!("[EAR] What lies over his words stays there: {e}");
            None
        });
        let clear = tokio::task::spawn_blocking(clear).await.ok()??;
        let speech_ms = (clear.len() / 16) as u32;
        let heard = if unwritten { self.inner.stt.transcribe_unwritten(clear, speech_ms).await } else { self.inner.stt.transcribe_ahead(clear, speech_ms, Arc::clone(called_off)).await };
        heard.ok().filter(|t| !t.text.is_empty())
    }

    /// The moments his name was heard in within these speeches, which are over: whether one of
    /// them held an order.
    async fn hear_open(&self, from: u64, epoch: u64) -> bool {
        let mut called = false;
        loop {
            let ear = self.clone();
            let next = move || {
                let moment = ear.mid_talk().open(from, epoch)?;
                Some(crate::crash_guard::lock(&ear.inner.lone_ear).alone(&ear.inner.mid_talk, moment))
            };
            let Ok(Some(moment)) = tokio::task::spawn_blocking(next).await else { return called };
            called |= self.hear_moment(moment, epoch).await.is_some();
        }
    }

    /// Such an order goes the way of every spoken one, but alone: nothing said before or after it
    /// belongs to it.
    fn carry_out_call(&self, u: Utterance, epoch: u64, order: crate::stt::Transcript, his: Option<Vec<f32>>) -> tokio::task::JoinHandle<()> {
        let app = self.clone();
        STT_PENDING.fetch_add(1, Ordering::AcqRel);
        tokio::spawn(async move {
            app.process_utterance(u, epoch, epoch, true, Some((order, his))).await;
            STT_PENDING.fetch_sub(1, Ordering::AcqRel);
        })
    }

    /// The ear's gate follows his voice. How far each of his sentences stood over the room is
    /// kept for the last eight; every fourth sentence the gate is read from their middle and
    /// moved one step: opened when his voice arrives quietly (a tired evening, the microphone
    /// further away), narrowed when it arrives strong. The set-up does this once; this keeps it
    /// true.
    fn gate_follows(&self, (peak_db, floor_db): (f32, f32)) {
        static OVER: Mutex<(std::collections::VecDeque<f32>, u32)> = Mutex::new((std::collections::VecDeque::new(), 0));
        let over = peak_db - floor_db;
        if !over.is_finite() || !(0.0..=90.0).contains(&over) {
            return;
        }
        let kept: Vec<f32> = {
            let mut guard = OVER.lock().unwrap_or_else(|e| e.into_inner());
            guard.0.push_back(over);
            while guard.0.len() > crate::voice_setup::GATE_SENTENCES {
                guard.0.pop_front();
            }
            guard.1 += 1;
            if guard.1 % 4 != 0 {
                return;
            }
            guard.0.iter().copied().collect()
        };
        let current = self.inner.config.read(|c| c.vad_noise_multiplier);
        if let Some(gate) = crate::voice_setup::gate_step(&kept, current) {
            self.inner.config.update(|c| c.vad_noise_multiplier = gate);
            self.inner.controls.set_vad(None, None, None, Some(gate));
            info!("[EAR] The gate follows his voice: {current:.1} -> {gate:.1} (the middle of his last {} sentences stands {:.0} dB over the room)", kept.len(), {
                let mut sorted = kept.clone();
                sorted.sort_by(|a, b| a.total_cmp(b));
                sorted[sorted.len() / 2]
            });
        }
    }

    /// An order given by name while no print of Sir's voice is known: its voice is gathered,
    /// and once enough of them are one voice, that is his print (the lock holds from then on).
    fn gather_voice(&self, db: &str, clip: Vec<f32>, speech_ms: u32) {
        if let Some(print) = crate::speaker_id::gather(db, clip, speech_ms, true) {
            crate::hud_feel::set_voice_known(true);
            info!("[VOICE] Sir's voice print was gathered from {} orders given by name (a voice is his from a likeness of {:.2})", print.clips, print.threshold);
            crate::hud_notify::record("I know your voice now, Sir, from the orders you gave me. I answer to you alone.", false);
        }
    }

    /// The voice set-up's six lines are read: what JAI learns from them. The spellings the
    /// recogniser wrote for his name join the names he answers to, the ear's gate is set to
    /// Sir's voice over his room, and the clips' mean becomes his voice print.
    fn learn_from_setup(&self, prints: Vec<Vec<f32>>, heard: Vec<String>, levels: Vec<(f32, f32)>) {
        let mut outcome = crate::voice_setup::Outcome::default();
        let spellings = {
            let wake = self.inner.wake.read().unwrap_or_else(|e| e.into_inner());
            crate::voice_setup::learnt_spellings(&heard, |word| wake.evaluate(&format!("{word}, open the mixer")).matched)
        };
        if !spellings.is_empty() {
            self.inner.config.update(|c| {
                for s in &spellings {
                    if !c.wake_words.iter().any(|w| w.eq_ignore_ascii_case(s)) {
                        c.wake_words.push(s.clone());
                    }
                }
            });
            *self.inner.wake.write().unwrap_or_else(|e| e.into_inner()) = self.inner.config.read(|c| WakeWordMatcher::new(&c.wake_words, c.wake_word_similarity_threshold));
        }
        outcome.spellings = spellings;
        // The everyday words his name is written as in his voice ("They ...", "Day ..."): soft
        // names from now on.
        let soft = crate::voice_setup::soft_names(&heard);
        if !soft.is_empty() {
            self.inner.config.update(|c| {
                for s in &soft {
                    let entry = format!("~{s}");
                    if !c.wake_words.iter().any(|w| w.eq_ignore_ascii_case(&entry)) {
                        c.wake_words.push(entry);
                    }
                }
            });
            *self.inner.wake.write().unwrap_or_else(|e| e.into_inner()) = self.inner.config.read(|c| WakeWordMatcher::new(&c.wake_words, c.wake_word_similarity_threshold));
        }
        outcome.soft = soft;
        // The gate: by how far his voice stands over the room in the middle line of the six.
        let mut over: Vec<f32> = levels.iter().map(|(peak, floor)| peak - floor).filter(|d| d.is_finite()).collect();
        over.sort_by(f32::total_cmp);
        let current = self.inner.config.read(|c| c.vad_noise_multiplier);
        if let Some(gate) = over.get(over.len() / 2).and_then(|over| crate::voice_setup::gate_for(*over, current)) {
            self.inner.config.update(|c| c.vad_noise_multiplier = gate);
            self.inner.controls.set_vad(None, None, None, Some(gate));
            outcome.gate = Some((current, gate));
        }
        let db = self.inner.config.read(|c| c.memory_db_path.clone());
        match crate::speaker_id::enrol(&prints) {
            Some(print) => match crate::speaker_id::keep(&db, &print) {
                Ok(()) => {
                    outcome.print = true;
                    crate::hud_feel::set_voice_known(true);
                    info!("[VOICE] Sir's voice print is kept ({} clips; a voice is his from a likeness of {:.2})", print.clips, print.threshold);
                }
                Err(e) => outcome.no_print = Some(e),
            },
            None => outcome.no_print = Some(if crate::speaker_id::available() { "too few lines came through clearly".to_string() } else { "the voice model is not installed".to_string() }),
        }
        outcome.lock = self.inner.config.read(|c| c.interface.voice_lock);
        info!("[VOICE] Set-up done: spellings {:?}, soft names {:?}, gate {:?}, print {}", outcome.spellings, outcome.soft, outcome.gate, outcome.print);
        let line = outcome.spoken();
        crate::voice_setup::finished(outcome);
        self.speak_standalone(&line, true, Trigger::Input(InputSource::Voice));
    }

    /// A clip of Sir's voice recorded elsewhere (the phone's hold-to-talk; 16 kHz): its words,
    /// as he hears them at the PC. (A guest's, too: there is no looking for Sir's voice in that.)
    pub async fn hear_clip(&self, pcm: Vec<f32>, sirs: bool) -> Result<String, String> {
        let ms = (pcm.len() / 16) as u32;
        let heard = crate::wake::canon(&self.inner.stt.transcribe(pcm.clone(), ms).await?.text);
        Ok(if sirs { self.or_clearer(heard, pcm).await } else { heard })
    }

    /// What was heard in such a clip, or what is heard in it without the music or others' talk that lies over it: where the
    /// words lead nowhere.
    async fn or_clearer(&self, text: String, pcm: Vec<f32>) -> String {
        // (Inside the phone there is nothing that could clear it.)
        if crate::platform::inside() || crate::ear::leads_somewhere(&text, &crate::ear::is_read) {
            return text;
        }
        let (db, clip) = (self.inner.config.read(|c| c.memory_db_path.clone()), pcm.clone());
        // (Alone, his clip is as like his print as his voice at the PC is.)
        let over = move || crate::loud_room::loud(&clip) || crate::speaker_id::known(&db).zip(crate::speaker_id::print_of(&clip).ok()).is_some_and(|(his, print)| his.likeness_of(&print) < his.bar() + CLEARLY_HIS);
        if !tokio::task::spawn_blocking(over).await.unwrap_or(false) {
            return text;
        }
        let Some(clear) = self.hear_again(pcm, &Arc::default(), false).await.map(|t| crate::wake::canon(&t.text)) else { return text };
        let better = crate::ear::leads_somewhere(&clear, &crate::ear::is_read) || crate::loud_room::others_spoke(&text, &clear);
        // (His name, once heard, is not lost again.)
        if better && (self.may_be_named(&clear) || !self.may_be_named(&text)) { clear } else { text }
    }

    /// What a phone has heard of a sentence while its speaker pauses: where that is a whole order already, and from `afar` one
    /// that calls him. Of anything else nothing is kept, and the whole sentence is heard anew at its end.
    pub async fn hear_so_far(&self, pcm: Vec<f32>, afar: bool) -> Option<String> {
        // (What he is to interpret is waited for to its end.)
        if crate::interpreter::running() {
            return None;
        }
        if afar && (!crate::vram_guard::voice_wake_allowed() || self.inner.config.read(|c| crate::name_ear::knows(&c.wake_words)) && name_heard(&pcm).await == Verdict::No) {
            return None;
        }
        let ms = (pcm.len() / 16) as u32;
        let heard = self.inner.stt.overhear(pcm, ms, |text| !afar || self.may_be_named(text)).await.ok()?;
        let said = crate::wake::canon(&heard.text);
        let whole = crate::ear::leads_somewhere(&said, &crate::ear::is_read) && !crate::intents::looks_incomplete(&said);
        (whole && (!afar || said.starts_with("JAI"))).then_some(said)
    }

    /// What a phone hears that lies in another room and listens all the time: only what calls him by his name comes back.
    /// Nothing else is written down, not even in the log. `sharp`: claps, a snap or a knock, as its page took it for;
    /// `ear`: which page.
    pub async fn hear_from_afar(&self, pcm: Vec<f32>, sharp: bool, ear: &str) -> Result<String, String> {
        // (After his name alone the order comes next, without it.)
        static CALLED: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
        let call = || *CALLED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        if sharp {
            // (Two claps that are to wake him are as good as his name.)
            return Ok(if self.sounded_afar(pcm, true, ear).await { call(); "JAI".into() } else { String::new() });
        }
        // (One clip after the other: the second may be the order after his name.)
        static IN_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _turn = IN_TURN.lock().await;
        if !crate::vram_guard::voice_wake_allowed() {
            return Ok(String::new());
        }
        let since = CALLED.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|at| at.elapsed() < Duration::from_secs(12));
        let called = since.is_some();
        if !called && !crate::interpreter::running() && self.inner.config.read(|c| crate::name_ear::knows(&c.wake_words)) && name_heard(&pcm).await == Verdict::No {
            self.sounded_afar(pcm, false, ear).await;
            return Ok(String::new());
        }
        let ms = (pcm.len() / 16) as u32;
        // (While he interprets, whoever speaks there speaks to the other one: no name before it.)
        if crate::interpreter::running() {
            let heard = self.inner.stt.transcribe_unwritten(pcm, ms).await?;
            crate::interpreter::hears(&heard.text, &heard.language);
            return Ok(heard.text);
        }
        let mut heard = self.inner.stt.overhear(pcm.clone(), ms, |text| called || self.may_be_named(text)).await?;
        // (Once more without the music or the others' talk over it.)
        if !called && !self.may_be_named(&heard.text) {
            if let Some(clear) = self.hear_again(pcm.clone(), &Arc::default(), true).await.filter(|t| self.may_be_named(&t.text)) {
                heard = clear;
            }
        }
        let wake = self.inner.wake.read().unwrap_or_else(|e| e.into_inner()).evaluate(&heard.text);
        // ("Jay." alone is often written "J": the small ear has heard his name in it.)
        let said = if crate::wake::real_name_word(&heard.text) { "JAI".to_string() } else { crate::wake::canon(&heard.text) };
        // (By the name Sir gave him, too.)
        let said = if said.starts_with("JAI") || !wake.matched { said } else { format!("JAI, {}", wake.command) };
        let said = said.trim_end_matches(", ").to_string();
        // (A cough or the claps themselves: the order is still to come.)
        if said.is_empty() {
            *CALLED.lock().unwrap_or_else(|e| e.into_inner()) = since;
            return Ok(said);
        }
        if !called && !said.starts_with("JAI") {
            self.sounded_afar(pcm, false, ear).await;
            return Ok(String::new());
        }
        // (Told not to listen, he hears no more here than at the PC: the words that end it, and how long it still holds.)
        if crate::listening_lock::is_locked() && crate::listening_lock::verdict(&said, true) == crate::listening_lock::Verdict::Ignored {
            return Ok(String::new());
        }
        // (Nor asleep: the words that wake him.)
        let wakes = lifecycle::is_wake_up_phrase(&said) || crate::ears::is_homecoming_phrase(&said);
        if lifecycle::is_sleeping() && !wakes {
            return Ok(String::new());
        }
        // Where the PC's own microphones hear him too, they go first, and it is done once.
        let hears = || self.inner.controls.in_speech.load(Ordering::Acquire) || STT_PENDING.load(Ordering::Acquire) > 0;
        for _ in 0..30 {
            if !hears() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        if !crate::phone_ear::first(&said, ear) {
            info!("[EAR] '{said}' from a page of Sir's: the PC heard it as well");
            return Ok(String::new());
        }
        if wakes && lifecycle::set_sleeping(false) {
            self.emit(HudEvent::ConfigState(self.config_state()));
        }
        if said == "JAI" {
            call();
        }
        Ok(said)
    }

    /// Whether the PC is the first with these words: what was carried out from a page of Sir's already, it leaves.
    fn first_here(&self, words: &str) -> bool {
        let first = crate::platform::in_test_session() || crate::phone_ear::first(&crate::wake::canon(words), "");
        if !first {
            info!("[EAR] '{words}' was carried out from a page of Sir's");
            crate::hud_lines::speech_over();
            self.rest_state();
        }
        first
    }

    /// The claps, snaps and bells in a piece of what a phone heard, and what waits on them. True where two claps call him.
    async fn sounded_afar(&self, pcm: Vec<f32>, sharp: bool, ear: &str) -> bool {
        if self.sounds_awaited() == 0 || crate::listening_lock::is_locked() {
            return false;
        }
        let sensitivity = self.inner.config.read(|c| c.acoustic.sensitivity);
        let heard = tokio::task::spawn_blocking(move || crate::phone_ear::sounds(&pcm, sharp, sensitivity)).await.unwrap_or_default();
        let mut called = false;
        for h in heard {
            crate::sound_sense::note(h.event, h.sound, h.scores.as_deref());
            info!("[RADAR] From a page of Sir's: {:?} → {} ({})", h.event, h.sound.map_or("nothing to act on", |sound| sound.name()), h.detail);
            if let Some(sound) = h.sound {
                called |= self.on_sound(sound, ear).await;
            }
        }
        called
    }

    /// The sounds he waits for besides words, for the page of a phone (`AudioControls::sounds_awaited`).
    pub fn sounds_awaited(&self) -> u8 {
        self.inner.controls.sounds_awaited()
    }

    /// `text` in his own voice as a 24 kHz mono 16-bit WAV, rendered without playing it (the
    /// phone app's replies). None when the voice is not ready or says nothing.
    pub async fn render_wav(&self, text: String) -> Option<Vec<u8>> {
        // (On its way to a new phone still: that one speaks with its own voice meanwhile.)
        if crate::models::being_fetched() {
            return None;
        }
        let tts = self.inner.tts.clone();
        tokio::task::spawn_blocking(move || tts.render_wav(&text)).await.ok().flatten()
    }

    /// A clip of what the PC plays, for the live subtitles (`live_subtitles`): the flag that
    /// calls it off and the words to come. None while Whisper sleeps or is not loaded.
    pub fn subtitle_ahead(&self, pcm: Vec<f32>, translate: bool) -> Option<(Arc<AtomicBool>, tokio::sync::oneshot::Receiver<Result<crate::stt::Transcript, String>>)> {
        if !self.inner.stt.is_ready() || !crate::vram_guard::voice_wake_allowed() {
            return None;
        }
        self.inner.stt.subtitle(pcm, translate)
    }

    /// Sir carried on (or the sound was nothing): the head start is void and Whisper stops.
    fn call_off_head_start(&self) {
        if let Some(head) = self.inner.head_start.lock().unwrap_or_else(|e| e.into_inner()).take() {
            head.called_off.store(true, Ordering::Release);
        }
    }

    /// The head start for exactly this audio, if Whisper got one.
    fn take_head_start(&self, samples: usize, speech_ms: u32) -> Option<HeadStart> {
        let head = self.inner.head_start.lock().unwrap_or_else(|e| e.into_inner()).take()?;
        if head.samples == samples && head.speech_ms == speech_ms {
            return Some(head);
        }
        head.called_off.store(true, Ordering::Release);
        None
    }

    /// Live acoustic-radar settings (the Quick Connections tab).
    pub fn set_acoustic(&self, a: &crate::config::AcousticSettings) {
        self.inner.controls.set_acoustic(a);
    }

    /// A double clap or a knock on the door.
    /// The radar heard something: the sound model names it from the last seconds of the
    /// microphone, then Sir's own rules and protocols for that sound run, or (when he set none
    /// up for it) J.A.I.'s own reaction to two claps and a knock.
    async fn on_acoustic(&self, ev: crate::acoustic_radar::AcousticEvent, clip: Vec<f32>) {
        // The model's word on the clip, and the prints of its impulses (for Sir's own claps and snaps).
        let model = crate::sound_sense::available();
        let (scores, prints) = tokio::task::spawn_blocking(move || {
            let scores = model.then(|| crate::sound_sense::scores(&clip)).and_then(|s| s.map_err(|e| warn!("[RADAR] The sound model: {e}")).ok());
            (scores, crate::sound_sense::prints(&clip))
        })
        .await
        .unwrap_or_default();
        // ("Learn my claps": while he is taught, what he hears is Sir's own sound, nothing else.)
        if let Some((own, n, done)) = crate::sound_sense::learn(ev, scores.as_deref(), &prints) {
            info!("[RADAR] {ev:?}: Sir's own {own:?}, sample {n}");
            self.tools().stark.pulse(&["acoustic", "ears", "brain"], false);
            match done {
                Some(line) => self.speak_when_free(line, Trigger::System),
                None => crate::hud_notify::record(&format!("Learned {n} of them."), false),
            }
            return;
        }
        let sound = crate::sound_sense::judge(ev, scores.as_deref(), &prints);
        crate::sound_sense::note(ev, sound, scores.as_deref());
        crate::highlights::sounded(scores.as_deref(), self.tools());
        let heard = crate::sound_sense::detail(scores.as_deref(), &prints);
        let Some(sound) = sound else {
            info!("[RADAR] {ev:?}: nothing to act on ({heard})");
            return;
        };
        info!("[RADAR] {ev:?} → {} ({heard})", sound.name());
        self.on_sound(sound, "").await;
    }

    /// What a sound sets off, whichever ear heard it ("": this PC's microphones, else a page of Sir's). True where it calls
    /// him and that page has to listen for the order.
    async fn on_sound(&self, sound: crate::sound_sense::Sound, ear: &str) -> bool {
        use crate::sound_sense::Sound;
        if !crate::phone_ear::first_sound(sound, ear) {
            info!("[RADAR] {}: another ear has told of it", sound.name());
            return false;
        }
        let settings = self.inner.config.read(|c| c.acoustic.clone());
        let stark = &self.tools().stark;
        if crate::kit_notes::heard(self.tools(), sound).await {
            stark.pulse(&["acoustic", "ears", "brain"], false);
            return false;
        }
        match sound {
            Sound::Claps(2) if settings.double_clap => {
                stark.pulse(&["acoustic", "ears", "brain"], false);
                if self.busy() || ear.is_empty() && !self.inner.controls.mic_enabled.load(Ordering::Acquire) {
                    return false;
                }
                if settings.clap_action == "toggle_music" {
                    let playing = crate::music::now_playing().await.is_some_and(|n| n.playing);
                    info!("[RADAR] Double clap → music {}", if playing { "pause" } else { "resume" });
                    self.run_ui_tool("control_music", json!({ "action": if playing { "pause" } else { "resume" } })).await;
                    return false;
                }
                info!("[RADAR] Double clap → listening");
                if lifecycle::set_sleeping(false) {
                    self.emit(HudEvent::ConfigState(self.config_state()));
                }
                if !ear.is_empty() {
                    return true;
                }
                self.wake_listening("Double clap");
            }
            Sound::Knock if settings.knock_alert => {
                let music = crate::music::now_playing().await.filter(|n| n.playing);
                if settings.knock_only_with_music && music.is_none() {
                    info!("[RADAR] Knocking heard, but no music is playing; staying quiet.");
                    return false;
                }
                info!("[RADAR] Knocking: alerting");
                stark.pulse(&["acoustic", "guardian", "voice"], true);
                let message = "Pardon me, Sir, it sounds like someone just knocked on your door.".to_string();
                self.emit(HudEvent::RoomAlert { message: message.clone() });
                // Over the music his own voice goes up; nobody else's volume is his to touch. A knock
                // within the 9 s keeps the first one's volume to come back to (it once came back to
                // the raised one), and a volume Sir sets meanwhile stays.
                static BEFORE: Mutex<Option<u8>> = Mutex::new(None);
                static KNOCKS: AtomicU64 = AtomicU64::new(0);
                let voice = Arc::clone(&self.tools().voice_volume);
                let before = *BEFORE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(voice.load(Ordering::Relaxed));
                let raised = before.saturating_mul(2).clamp(40, 200);
                voice.store(raised, Ordering::Relaxed);
                let knock = KNOCKS.fetch_add(1, Ordering::Relaxed) + 1;
                self.raise_alert(message);
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_secs(9)).await;
                    if KNOCKS.load(Ordering::Relaxed) == knock {
                        BEFORE.lock().unwrap_or_else(|e| e.into_inner()).take();
                        let _ = voice.compare_exchange(raised, before, Ordering::Relaxed, Ordering::Relaxed);
                    }
                });
            }
            // (Heard through the phone, he would say it in another room.)
            Sound::Sneeze if settings.bless_sneezes && ear.is_empty() => self.bless(),
            _ => {}
        }
        false
    }

    /// Sir sneezed: "Bless you, Sir." (Sir, 2026-11-26), once for a fit of them, and never over a
    /// turn or while he is not to listen.
    fn bless(&self) {
        static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if self.busy() || crate::listening_lock::is_locked() || last.is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
            return;
        }
        *last = Some(Instant::now());
        info!("[RADAR] A sneeze: bless you");
        self.speak_standalone("Bless you, Sir.", false, Trigger::System);
    }

    /// The home geofence fired: wake the HUD, start the playlist / protocol, greet Sir.
    async fn arrival_protocol(&self, distance_m: f64) {
        let cfg = self.inner.config.read(|c| c.location.clone());
        info!("[GEOFENCE] Arrival protocol ({distance_m:.0} m from home)");
        self.tools().stark.pulse(&["gps", "commute", "brain"], false);
        if cfg.arrival_wake_hud {
            crate::gui::show();
        }
        if !cfg.arrival_protocol.trim().is_empty() {
            self.run_ui_tool("manage_stark_protocol", json!({ "action": "run", "protocol_name": cfg.arrival_protocol })).await;
        }
        if !cfg.arrival_playlist.trim().is_empty() {
            self.run_ui_tool("control_music", json!({ "action": "play", "playlist_name": cfg.arrival_playlist })).await;
        }
        if cfg.arrival_greeting {
            use chrono::Timelike;
            let greeting = match chrono::Local::now().hour() {
                5..=11 => "Welcome home, Sir. Good morning.",
                12..=17 => "Welcome home, Sir.",
                _ => "Welcome home, Sir. Good evening.",
            };
            self.raise_alert(greeting.to_string());
        }
    }

    /// Runs a voice macro's steps as separate requests, each after the previous answer. `quiet`
    /// (a protocol's): each step without a word, unless it asks something
    /// (`protocols::wants_an_answer`).
    fn run_macro(&self, name: String, steps: Vec<String>, quiet: bool) {
        let app = self.clone();
        // (Sir's nod or thumb answers what is asked now, a step of the one at work too.)
        if matches!(name.as_str(), "nod" | "thumb") {
            tokio::spawn(async move { app.run_steps(&name, &steps, quiet).await });
            return;
        }
        if !queued(&mut lock(&self.inner.macros), (name, steps, quiet)) {
            return;
        }
        tokio::spawn(async move {
            let mut next = lock(&app.inner.macros).front().cloned();
            // (Two that start each other by turns come to an end, too.)
            for _ in 0..12 {
                let Some((name, steps, quiet)) = next else { return };
                app.run_steps(&name, &steps, quiet).await;
                let mut macros = lock(&app.inner.macros);
                macros.pop_front();
                next = macros.front().cloned();
            }
            let mut macros = lock(&app.inner.macros);
            if !macros.is_empty() {
                warn!("[MACRO] Twelve in a row: the {} that wait are dropped", macros.len());
                macros.clear();
            }
        });
    }

    async fn run_steps(&self, name: &str, steps: &[String], quiet: bool) {
        let source = *lock(&self.inner.last_source);
        info!("[MACRO] Running '{name}' ({} steps{})", steps.len(), if quiet { ", quietly" } else { "" });
        // (A gesture's order runs at once where he is doing nothing.)
        if self.busy() {
            self.wait_idle(Duration::from_secs(30)).await;
        }
        for (i, step) in steps.iter().enumerate() {
            info!("[MACRO] '{name}' step {}/{}: {step}", i + 1, steps.len());
            self.emit(HudEvent::Transcript { text: step.clone(), language: "macro".into(), source: format!("macro {name}"), wake_word: None, stt_ms: 0, audio_ms: 0 });
            // (Said as it is: "remind me to lock the PC" locks nothing.)
            if let Some(line) = crate::kit_notes::reminded(step) {
                self.speak_standalone(&line, false, Trigger::Alert);
            } else {
                self.dispatch(step.clone(), Instant::now(), 0, source, None, quiet && !crate::protocols::wants_an_answer(step));
            }
            self.wait_idle(Duration::from_secs(90)).await;
        }
        info!("[MACRO] '{name}' finished");
    }

    /// An order Sir put off has fallen due (`later`): it runs as if he had just said it, once
    /// he and whatever is running are done. One that is carried out without a word ("pause",
    /// "close the board") gets a short word first, so that what happens is no surprise; not
    /// (`quiet`) where he waited for a song's end: the next one would play meanwhile.
    async fn run_put_off(&self, order: String, quiet: bool) {
        // (A scripted session carries it out only where every tool that reaches outside
        // J.A.I. is noted and left undone; any other test session leaves the PC alone.)
        if !crate::later::may_run_here() {
            info!("[LATER] '{order}' fell due: noted, not carried out (a test session leaves the PC alone)");
            return;
        }
        let deadline = Instant::now() + Duration::from_secs(120);
        while (self.busy() || !lock(&self.inner.macros).is_empty()) && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        info!("[LATER] Due now: '{order}'");
        crate::hud_notify::record(&format!("As planned: {order}"), false);
        if !quiet && crate::later::runs_without_a_word(&order) {
            self.speak_standalone("As planned, Sir.", false, Trigger::System);
            self.wait_idle(Duration::from_secs(10)).await;
        }
        let source = *self.inner.last_source.lock().unwrap_or_else(|e| e.into_inner());
        self.emit(HudEvent::Transcript { text: order.clone(), language: "later".into(), source: "planned".into(), wake_word: None, stt_ms: 0, audio_ms: 0 });
        match crate::kit_notes::reminded(&order) {
            Some(line) => self.speak_standalone(&line, false, Trigger::Alert),
            None => self.dispatch_turn(order, Instant::now(), 0, source),
        }
        self.wait_idle(Duration::from_secs(90)).await;
    }

    /// What Sir planned for his PC ("shut it down in half an hour") is a minute away: he says
    /// so, and a card holds the way out. Silence means yes, he has said so already.
    fn announce_power(&self, action: crate::system_power::PowerAction, due: chrono::DateTime<chrono::Local>) {
        if !crate::later::may_run_here() {
            info!("[LATER] The PC's {} fell due: noted, not carried out (a test session leaves the PC alone)", action.id());
            return;
        }
        let left = (due - chrono::Local::now()).to_std().unwrap_or_default();
        let line = action.announcement(left);
        info!("[LATER] {line}");
        crate::hud_notify::record(&line, false);
        let id = self.inner.brain.power_ahead(action, left);
        self.emit(HudEvent::PowerCard { id: id.clone(), action: action.id().into(), label: "Now".into(), status: "ahead".into() });
        crate::dynamic_popups::spawn(
            crate::dynamic_popups::PopupPayload::QuickConfirmModal { title: "As planned".into(), description: line.clone(), confirm_action_id: id.clone() },
            Some(left.as_secs_f32().max(1.0)),
        );
        self.speak_when_free(line, Trigger::System);
        let app = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(left).await;
            // (Nobody called it off: it is carried out as after a yes.)
            if let Some(yes) = app.inner.brain.power_card_answer(&id, true) {
                let source = *app.inner.last_source.lock().unwrap_or_else(|e| e.into_inner());
                app.dispatch_turn(yes.to_string(), Instant::now(), 0, source);
            }
        });
    }

    /// Waits until the running turn (and its audio) is over, at most `limit`.
    async fn wait_idle(&self, limit: Duration) {
        let deadline = Instant::now() + limit;
        tokio::time::sleep(Duration::from_millis(400)).await;
        while self.busy() && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Called when Sir starts speaking: a voice turn that has not acted or made a sound yet is
    /// withdrawn and its words are kept for the stitched request. True when one was withdrawn.
    fn withdraw_unanswered_turn(&self) -> bool {
        // (Where others talk it is they, by all odds: his own ear knows where a sentence of his ends.)
        if !self.inner.config.read(|c| c.utterance_stitching) || self.hears_him_alone() {
            return false;
        }
        let withdrawn = {
            let mut turn = self.turn_lock();
            // (What was held back once is answered now, whoever speaks.)
            let held_once = self.inner.held_once.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|(_, at)| at.elapsed() < CARRY_MAX_AGE).map(|(text, _)| text.clone());
            let stitchable = turn.as_ref().is_some_and(|t| {
                t.source == Some(InputSource::Voice) && t.request.is_some() && t.request != held_once && t.started.elapsed() < STITCH_TURN_MAX_AGE
            });
            if stitchable && turn.as_ref().is_some_and(|t| t.link.retract()) {
                turn.take()
            } else {
                None
            }
        };
        let Some(t) = withdrawn else { return false };
        t.cancel.cancel();
        self.inner.tts.stop();
        self.inner.controls.turn_active.store(false, Ordering::Release);
        let text = t.request.unwrap_or_default();
        match t.audio.filter(|_| t.started.elapsed() < STITCH_AUDIO_MAX_AGE) {
            Some((pcm, speech_ms)) => {
                info!("[STITCH] Sir kept talking; '{text}' is heard again with the rest of the sentence");
                // (It had become a turn: it was his to hear.)
                self.keep_audio_for_stitching(pcm, speech_ms, false, false, true, self.inner.speech_epoch.load(Ordering::Acquire), Some(text));
            }
            None => {
                info!("[STITCH] Sir kept talking; holding '{text}' for the rest of the sentence");
                self.keep_for_stitching(text);
            }
        }
        self.emit(HudEvent::Retracted { message_id: t.id });
        true
    }

    /// Holds the audio of an unfinished sentence; the next utterance is transcribed together with
    /// it. If nothing follows (the new sound was a cough), it is heard on its own. `addressed`:
    /// the piece was spoken to him (`held_for_him`); `epoch`: the speech it began in; `request`: what it says, if that is known.
    #[allow(clippy::too_many_arguments)]
    fn keep_audio_for_stitching(&self, pcm: Vec<f32>, speech_ms: u32, barge_in: bool, ptt: bool, addressed: bool, epoch: u64, request: Option<String>) {
        let id = self.inner.carry_seq.fetch_add(1, Ordering::AcqRel) + 1;
        {
            let mut carry = self.inner.carry_audio.lock().unwrap_or_else(|e| e.into_inner());
            // Two pauses in one sentence: all of it, in order (and his to hear if a part was).
            let (pcm, speech_ms, addressed, epoch, request) = match carry.take() {
                Some(previous) if previous.at.elapsed() < CARRY_MAX_AGE => {
                    // (One that was taken out to be heard and comes back was said before what waits there by now.)
                    let (first, then) = if epoch < previous.epoch { (pcm, previous.pcm) } else { (previous.pcm, pcm) };
                    (join_audio(first, then), previous.speech_ms + speech_ms, addressed || previous.addressed, epoch.min(previous.epoch), None)
                }
                _ => (pcm, speech_ms, addressed, epoch, request),
            };
            *carry = Some(CarryAudio { id, pcm, speech_ms, barge_in, ptt, addressed, epoch, request, at: Instant::now() });
        }
        self.mid_talk().held(epoch);
        let app = self.clone();
        tokio::spawn(async move {
            let quiet_since = Instant::now();
            let mut quiet = Duration::ZERO;
            loop {
                tokio::time::sleep(Duration::from_millis(200)).await;
                let busy = app.inner.controls.in_speech.load(Ordering::Acquire) || STT_PENDING.load(Ordering::Acquire) > 0;
                quiet = if busy { Duration::ZERO } else { quiet + Duration::from_millis(200) };
                let still_mine = app.inner.carry_audio.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|c| c.id == id);
                if !still_mine {
                    return;
                }
                if quiet >= Duration::from_millis(1200) || quiet_since.elapsed() > CARRY_MAX_AGE {
                    break;
                }
            }
            let carried = app.inner.carry_audio.lock().unwrap_or_else(|e| e.into_inner()).take_if(|c| c.id == id);
            if let Some(c) = carried {
                let epoch = app.inner.speech_epoch.load(Ordering::Acquire);
                app.hear_held(c, epoch, false).await;
            }
        });
    }

    /// Nothing of Sir's followed a piece that waited for the rest of its sentence: it is heard by itself. `epoch`: the last speech
    /// that has to do with it. `as_it_stands`: somebody else goes on, and it waits for nothing any more.
    async fn hear_held(&self, c: CarryAudio, epoch: u64, as_it_stands: bool) {
        info!("[STITCH] Nothing followed; hearing {} ms of speech on its own", c.speech_ms);
        let u = Utterance {
            pcm: c.pcm,
            speech_ms: c.speech_ms,
            silence_ms: 0,
            reason: EndReason::Silence,
            barge_in: c.barge_in,
            ptt: c.ptt,
            // (In a conversation only if it was his to hear: a piece that was held
            // before anything was known of it is judged like any other sentence.)
            in_window: c.addressed,
            ended_at: c.at,
        };
        STT_PENDING.fetch_add(1, Ordering::AcqRel);
        self.process_utterance(u, c.epoch, epoch, as_it_stands, None).await;
        STT_PENDING.fetch_sub(1, Ordering::AcqRel);
    }

    /// Whether something of Sir's waits for the rest of its sentence while in this speech, of which that much was heard, somebody else
    /// goes on: it is answered as it stands then.
    fn others_go_on(&self, epoch: u64, pcm: &[f32]) {
        if !self.has_carry() && self.inner.carry_audio.lock().unwrap_or_else(|e| e.into_inner()).is_none() || !self.somebody_else(pcm) {
            return;
        }
        self.inner.not_sirs.store(epoch, Ordering::Release);
        let held = self.inner.carry_audio.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(held) = held {
            let Some(request) = held.request.clone() else {
                let app = self.clone();
                tokio::spawn(async move { app.hear_held(held, epoch.saturating_sub(1), true).await });
                return;
            };
            // (What waited in words is in it already.)
            *self.inner.carry.lock().unwrap_or_else(|e| e.into_inner()) = Some(Carry { id: held.id, text: request, at: held.at });
        }
        self.answer_held(None);
    }

    fn take_carry_audio(&self) -> Option<CarryAudio> {
        self.inner.carry_audio.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|c| c.at.elapsed() < CARRY_MAX_AGE)
    }

    /// Queues unfinished words; the next transcript is appended to them. If nothing follows
    /// (the new sound was a cough), they are answered on their own.
    fn keep_for_stitching(&self, text: String) {
        let id = self.inner.carry_seq.fetch_add(1, Ordering::AcqRel) + 1;
        {
            let mut carry = self.inner.carry.lock().unwrap_or_else(|e| e.into_inner());
            let text = match carry.take() {
                Some(previous) if previous.at.elapsed() < CARRY_MAX_AGE => format!("{} {text}", previous.text),
                _ => text,
            };
            *carry = Some(Carry { id, text, at: Instant::now() });
        }
        let app = self.clone();
        tokio::spawn(async move {
            let quiet_since = Instant::now();
            let mut quiet = Duration::ZERO;
            loop {
                tokio::time::sleep(Duration::from_millis(200)).await;
                let busy = app.inner.controls.in_speech.load(Ordering::Acquire) || STT_PENDING.load(Ordering::Acquire) > 0;
                quiet = if busy { Duration::ZERO } else { quiet + Duration::from_millis(200) };
                let still_mine = app.inner.carry.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|c| c.id == id);
                if !still_mine {
                    return;
                }
                if quiet >= Duration::from_millis(1200) || quiet_since.elapsed() > CARRY_MAX_AGE {
                    break;
                }
            }
            app.answer_held(Some(id));
        });
    }

    /// Nothing of Sir's followed the words that waited for the rest of his sentence (`only`: these ones, if they still wait): they are
    /// answered as they stand.
    fn answer_held(&self, only: Option<u64>) {
        let Some(c) = self.inner.carry.lock().unwrap_or_else(|e| e.into_inner()).take_if(|c| only.is_none_or(|id| c.id == id)) else { return };
        // (An order taken back whose correction never came is dropped, not carried out.)
        if crate::speech_repair::withdrawn(&c.text) {
            info!("[STITCH] '{}' was taken back and nothing followed", c.text);
            return;
        }
        info!("[STITCH] Nothing followed; answering '{}' on its own", c.text);
        *self.inner.held_once.lock().unwrap_or_else(|e| e.into_inner()) = Some((crate::wake::canon(&c.text), Instant::now()));
        self.dispatch_turn(c.text, Instant::now(), 0, InputSource::Voice);
    }

    fn take_carry(&self) -> Option<String> {
        self.inner
            .carry
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .filter(|c| c.at.elapsed() < CARRY_MAX_AGE)
            .map(|c| c.text)
    }

    fn has_carry(&self) -> bool {
        self.inner.carry.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|c| c.at.elapsed() < CARRY_MAX_AGE)
    }

    /// What was said over him was nothing for him to act on: he takes up his words again.
    fn go_on(&self) {
        if self.inner.tts.resume() {
            info!("[TURN] Nobody meant JAI: he goes on from his last pause");
        }
        if self.inner.tts.is_speaking() {
            self.set_state("speaking", "Speaking");
        }
    }

    /// `epoch`: the speech it is, `from`: the one it began in (a held piece). `as_it_stands`: nothing before or after it belongs to
    /// it. `order`: the words of an order that was taken out of other talk (`hear_moment`) and, where that is known, the moment it was
    /// said in with nothing but his voice; `u` is that moment as it sounded.
    async fn process_utterance(&self, mut u: Utterance, mut from: u64, epoch: u64, as_it_stands: bool, order: Option<(crate::stt::Transcript, Option<Vec<f32>>)>) {
        /// So long an order waits behind an earlier speech that is still being heard: by all odds that is other people's talk.
        const IN_TURN: Duration = Duration::from_millis(600);
        let (call, mut past) = (order.is_some(), false);
        let (order, only_his) = order.map_or((None, None), |(order, his)| (Some(order), his));
        if !call {
            // (A look at a call in the middle of it that is still going on knows first.)
            drop(self.inner.looking.lock().await);
            if !u.ptt && !self.known_his(epoch) && self.hears_him_alone() {
                past = self.goes_past(epoch).await;
                // (And so does one that found a sentence meanwhile: it may have begun in this speech.)
                drop(self.inner.looking.lock().await);
            }
        }
        // One utterance at a time decides about stitching: a sentence's second half waits until
        // its first half has been set aside.
        let turn = self.inner.utterance_order.lock();
        let waits = call && self.inner.in_turn.load(Ordering::Acquire) < epoch;
        let _order = if waits { tokio::time::timeout(IN_TURN, turn).await.ok() } else if call { None } else { Some(turn.await) };
        let _call = if call { Some(self.inner.call_order.lock().await) } else { None };
        if !call {
            self.inner.in_turn.store(epoch, Ordering::Release);
        }
        let mut alone = call;
        // (Where others talk his sentences are put together by the ear that hears nobody but him.)
        let mut stitching_enabled = !as_it_stands && !self.hears_him_alone() && self.inner.config.read(|c| c.utterance_stitching);
        // (Not by a speech that is somebody else's, nor by the next sentence.)
        let superseded = || {
            let now = self.inner.speech_epoch.load(Ordering::Acquire);
            now != epoch && now != self.inner.not_sirs.load(Ordering::Acquire) && self.inner.run.load(Ordering::Acquire) <= epoch
        };
        if !as_it_stands {
            self.others_go_on(epoch, &u.pcm);
        }
        // The first half of a sentence Sir paused in: Whisper hears both halves together.
        // (`joined`: Some(whether the held piece was spoken to him) for a stitched sentence.)
        let held = if as_it_stands { None } else { self.take_carry_audio() };
        let (mut pcm, mut speech_ms, joined) = match held {
            Some(previous) => {
                info!("[STITCH] Hearing {} ms + {} ms of speech as one sentence", previous.speech_ms, u.speech_ms);
                u.barge_in |= previous.barge_in;
                from = previous.epoch;
                (join_audio(previous.pcm, u.pcm), previous.speech_ms + u.speech_ms, Some(previous.addressed))
            }
            None => (u.pcm, u.speech_ms, None),
        };
        // The head start Whisper got at the pause (void for audio joined with an earlier piece).
        let mut ahead = if joined.is_some() {
            self.call_off_head_start();
            None
        } else if alone {
            None
        } else {
            self.take_head_start(pcm.len(), speech_ms)
        };
        // What this audio is when it is held before anything is known of its words.
        let unjudged = held_for_him(false, joined, u.in_window, u.ptt);
        let for_him = u.ptt || joined == Some(true) || self.known_his(epoch);
        // Sir is already speaking again: the rest of the sentence follows, so this part is not
        // transcribed on its own. (Not behind an order in other people's talk: what follows is theirs.)
        if stitching_enabled && superseded() && speech_ms < LONG_PIECE_MS && !self.in_talk(ahead.as_mut(), from, epoch).await {
            if let Some(head) = &ahead {
                head.called_off.store(true, Ordering::Release);
            }
            info!("[STITCH] Sir carried on after {speech_ms} ms of speech; holding the audio for the rest");
            self.keep_audio_for_stitching(pcm, speech_ms, u.barge_in, u.ptt, unjudged, from, None);
            return;
        }
        // An order in the middle of it was carried out while it went on (`look_for_calls`): of the
        // speech only what came after that is heard, as any other talk.
        let _hears = (!alone).then(|| Hears(self.clone(), epoch));
        // (Others talked: what Sir said at the end of it, by itself.)
        if !alone && !past && self.hears_him_alone() {
            loop {
                let app = self.clone();
                let said = tokio::task::spawn_blocking(move || app.with_lone_ear(|ear| ear.rest(&app.inner.mid_talk, epoch))).await;
                let Ok(Some(said)) = said else { break };
                self.hear_among_others(said, epoch).await;
            }
        }
        let since = if alone { None } else { self.mid_talk().settles(from, epoch) };
        if let Some(after) = since {
            if let Some(head) = ahead.take() {
                head.called_off.store(true, Ordering::Release);
            }
            // (The place his name was heard at, and half a second for the order.)
            pcm.drain(..pcm.len() - after.saturating_sub(8_000).min(pcm.len()));
            speech_ms = speech_ms.min((pcm.len() / 16) as u32);
            if speech_ms < 1000 {
                crate::hud_lines::speech_over();
                self.rest_state();
                return;
            }
        }
        let spoken = Duration::from_millis(pcm.len() as u64 / 16);
        // Zero-VRAM standby with voice wake off: only the hotkey, the standby button or push-to-talk wake JAI.
        if !u.ptt && !crate::vram_guard::voice_wake_allowed() {
            tracing::debug!("[VRAM] Standby: {speech_ms} ms of speech not transcribed (voice wake is off).");
            self.rest_state();
            return;
        }
        let mut kept = (stitching_enabled && speech_ms < LONG_PIECE_MS).then(|| pcm.clone());
        // (To tell his voice by, where it has to be told once more.)
        let mut sound = pcm.clone();
        // (For "Jay, do that", should nobody write it down.)
        let aside = (!stitching_enabled && self.may_spare(epoch)).then(|| pcm.clone());
        let passed_over = |heard: &Result<crate::stt::Transcript, String>| matches!(heard, Err(e) if e == NOT_CALLED);
        let not_his = ahead.as_ref().is_some_and(|head| head.transcript.borrow().as_ref().is_some_and(passed_over));
        // Whose voice it is (for the voice lock and the voice set-up): worked out on the
        // processor while Whisper hears the words. (Not of what holds no name: `name_ear`.)
        // (A scripted session speaks with stand-in voices and learns nothing that is kept: the
        // lock is the affair of Sir's own sessions. Nor does it hold while guests are welcome.)
        let scripted = crate::platform::in_test_session();
        let lock_on = !u.ptt && !scripted && self.inner.config.read(|c| c.interface.voice_lock) && !crate::speaker_id::guests_welcome();
        let in_setup = crate::voice_setup::active();
        let voice_levels = (crate::voice_setup::peak_db(&pcm), crate::dsp::to_dbfs(self.inner.controls.noise_floor_now()));
        let loudness = crate::addressee::loudness(&pcm);
        // (Lock or no lock: his print learns from every sentence that is his.)
        let mut voice_print = (!not_his && crate::speaker_id::available() && (in_setup || (!u.ptt && !scripted))).then(|| {
            let clip = pcm.clone();
            tokio::task::spawn_blocking(move || crate::speaker_id::print_of(&clip))
        });
        // The clip once more, for a second and careful hearing should its words lead nowhere,
        // and to be kept with what it was taken for (`voice_clips`).
        let mut again_audio = (self.inner.config.read(|c| c.whisper_second_hearing) && pcm.len() <= SECOND_HEARING_MOST).then(|| pcm.clone());
        let mut clip_audio = (!scripted && pcm.len() <= SECOND_HEARING_MOST && self.inner.config.read(|c| c.keep_voice_clips)).then(|| pcm.clone());
        // (A sneeze opens the ears as words do, and the radar is deaf meanwhile: the sound model
        // tells it from the clip should Whisper hear no words in it.)
        let sneeze_audio = (!u.ptt && !alone && pcm.len() <= 40_000 && self.inner.config.read(|c| c.acoustic.bless_sneezes)).then(|| pcm.clone());
        crate::mind_activity::pulse("stt.rs");
        // With a head start the transcript is already on its way (or here): only the rest of the
        // decode is waited for.
        let waiting = Instant::now();
        let heard_ahead = match ahead {
            Some(mut head) => {
                let done = head.transcript.wait_for(|t| t.is_some()).await.ok().and_then(|t| (*t).clone());
                match done {
                    Some(Ok(mut t)) => {
                        let waited = waiting.elapsed().as_millis() as u64;
                        info!(
                            "[STT] Head start: Whisper began {} ms before the end of speech was certain; the transcript was there {waited} ms after it (the decode took {} ms)",
                            u.ended_at.saturating_duration_since(head.at).as_millis(),
                            t.stt_ms
                        );
                        // What the turn waited for, not what the decode cost.
                        t.stt_ms = waited;
                        Some(Ok(t))
                    }
                    Some(heard) if passed_over(&heard) => Some(heard),
                    _ => None,
                }
            }
            None => None,
        };
        let heard = match order.map(Ok).or(heard_ahead) {
            Some(heard) => heard,
            None => self.hear_sparing(pcm, speech_ms, for_him, epoch, Arc::default()).await,
        };
        let not_his = passed_over(&heard);
        let mut transcript = match heard {
            Ok(t) => t,
            Err(_) if not_his => crate::stt::Transcript::default(),
            Err(e) => {
                warn!("[STT] {e}");
                self.emit(HudEvent::Error { message: format!("Speech recognition failed: {e}") });
                self.rest_state();
                return;
            }
        };
        // His name as the fixed phrases know it: "Jay, wake up" / "wake up, J.A.I." → "JAI, wake up".
        let as_said = std::mem::take(&mut transcript.text);
        transcript.text = crate::wake::canon(&as_said);
        // (Of what nobody wrote down only a short sound may be one.)
        if let Some(clip) = sneeze_audio.filter(|_| if transcript.text.is_empty() { !not_his || speech_ms <= SNEEZE_MOST_MS } else { crate::sound_sense::sneeze_word(&transcript.text) }) {
            let model = crate::sound_sense::available();
            let sneezed = !transcript.text.is_empty() || (model && tokio::task::spawn_blocking(move || crate::sound_sense::scores(&clip).is_ok_and(|p| crate::sound_sense::sneezed(&p))).await.unwrap_or(false));
            if sneezed {
                self.bless();
                self.rest_state();
                return;
            }
        }
        if transcript.text.is_empty() {
            // A first piece too short or unclear on its own ("JAI" alone): with the rest of
            // the sentence it may well be words.
            if let Some(pcm) = kept.or(aside) {
                if stitching_enabled && superseded() {
                    info!("[STITCH] Nothing clear in {speech_ms} ms on its own; hearing it again with the rest");
                    self.keep_audio_for_stitching(pcm, speech_ms, u.barge_in, u.ptt, unjudged, from, None);
                    return;
                }
                if not_his {
                    self.unwritten().push((u.ended_at, pcm, speech_ms));
                    let app = self.clone();
                    tokio::spawn(async move {
                        tokio::time::sleep(Heard::STITCH_SPAN).await;
                        drop(app.unwritten());
                    });
                }
            }
            // (Of a line that was sung he may make nothing, and yet have heard his name in it.)
            if alone || u.ptt || self.awaits_answer() || !self.hear_open(from, epoch).await {
                self.rest_state();
            }
            return;
        }
        // Heard over him: his own words back from the speakers are nothing (Sir, 2026-11-26:
        // "he hears himself and stops talking / responds to himself").
        if u.barge_in && !u.ptt && self.inner.controls.hears_himself() && crate::tts::echoes_him(&transcript.text) {
            info!("[ECHO] His own words, heard back from the speakers: '{}'", transcript.text);
            self.rest_state();
            return;
        }

        // Sir's privacy lock ("stop listening"): nothing gets through — no command, no question,
        // not even "JAI" — but "you can listen again", and the question how long the lock still
        // holds. Nor do words that were recorded just before the microphone was switched off.
        // The words are not logged (nor by the recogniser: `stt::words_for_the_log`), and
        // nothing of them stays on screen.
        match crate::listening_lock::verdict(&transcript.text, u.ptt || self.inner.controls.mic_enabled.load(Ordering::Acquire)) {
            crate::listening_lock::Verdict::Heard => {}
            crate::listening_lock::Verdict::Resumes => {
                self.first_here(&transcript.text);
                crate::hud_lines::speech_over();
                self.set_listening_lock(crate::listening_lock::LockCommand::Resume, Trigger::Input(InputSource::Voice));
                return;
            }
            crate::listening_lock::Verdict::Asks => {
                let line = crate::listening_lock::how_long();
                info!("[PRIVACY] Asked how long he does not listen: '{line}' (the lock stays)");
                crate::hud_lines::speech_over();
                self.speak_standalone(&line, false, Trigger::Input(InputSource::Voice));
                return;
            }
            crate::listening_lock::Verdict::Ignored => {
                info!("[PRIVACY] Not listening: {} words ignored", transcript.text.split_whitespace().count());
                // (Nothing of them stays on screen. Where Sir asked to see what is heard under
                // the lock, the words stand their moment and fade, as a guess does.)
                if !crate::listening_lock::may_show_heard() {
                    crate::hud_lines::speech_over();
                }
                self.rest_state();
                return;
            }
        }
        // An order to him in the middle of other talk: only that is his, and he waits for nothing
        // else. Where the words of the whole tell none, the moments his name was heard in are
        // heard on their own. (Where his name stood in it `canon` no longer tells.)
        if !alone && !u.ptt && !self.awaits_answer() {
            let (mut order, his) = {
                let matcher = self.inner.wake.read().unwrap_or_else(|e| e.into_inner());
                (matcher.out_of_talk(&as_said).map(|order| (order, as_said.clone(), None)), matcher.is_his(&as_said))
            };
            if order.is_none() && !his {
                if self.hear_open(from, epoch).await {
                    return;
                }
                if since.is_none() {
                    order = self.called_before(from, epoch, &as_said).map(|(order, words, clip)| (order, words, Some(clip)));
                }
            }
            if let Some((order, words, clip)) = order {
                info!("[CALL] Of what was said only this is for him: '{order}'");
                transcript.text = format!("{}, {order}", crate::wake::NAME);
                alone = true;
                // (Whose voice that was, the talk around it does not tell.)
                // (His name stands in front of it, or behind it.)
                let behind = self.inner.wake.read().unwrap_or_else(|e| e.into_inner()).called_in(&words, crate::wake::Heard::Whole).is_none();
                let shares = crate::mid_talk::share_of(&order, &words).or(clip.is_some().then_some((0.0, 0.0)));
                if let Some((begins, ends)) = shares.filter(|_| voice_print.is_some()) {
                    let call = if clip.is_some() { None } else { self.mid_talk().call(from, epoch, if behind { ends } else { begins }) };
                    let said = clip.unwrap_or(sound);
                    sound = match call {
                        Some(call) => call.call(&order, behind).0,
                        // (His name was missed there: where the words say it was, with two and a half seconds to spare.)
                        None => {
                            let at = (said.len() as f32 * begins) as usize;
                            said[at.saturating_sub(40_000)..(at + order.chars().count() * 1_120 + 40_000).min(said.len())].to_vec()
                        }
                    };
                    let clip = sound.clone();
                    voice_print = Some(tokio::task::spawn_blocking(move || crate::speaker_id::print_of(&clip)));
                }
            }
        }
        if alone {
            // (Others' words are in the clip: it is not kept.)
            (stitching_enabled, kept, again_audio, clip_audio) = (false, None, None, None);
        }
        let voice: Option<Result<Vec<f32>, String>> = match voice_print {
            Some(print) => print.await.ok(),
            None => None,
        };
        // The voice set-up is listening: what is said is a line read to it, not an order.
        if in_setup && crate::voice_setup::heard(&transcript.text, voice.clone().and_then(Result::ok), voice_levels) {
            crate::hud_lines::speech_over();
            if let Some((prints, texts, levels)) = crate::voice_setup::take_finished() {
                self.learn_from_setup(prints, texts, levels);
            }
            self.rest_state();
            return;
        }
        let c = &self.inner.controls;
        let homecoming = crate::ears::is_homecoming_phrase(&transcript.text);
        // Sleep mode: nothing but "wake up" gets through.
        if lifecycle::is_sleeping() {
            if homecoming {
                lifecycle::set_sleeping(false);
                self.emit(HudEvent::ConfigState(self.config_state()));
            } else if lifecycle::is_wake_up_phrase(&transcript.text) {
                self.first_here(&transcript.text);
                lifecycle::set_sleeping(false);
                self.emit(HudEvent::ConfigState(self.config_state()));
                self.speak_standalone("Welcome back, Sir. I'm listening.", true, Trigger::Input(InputSource::Voice));
                return;
            } else {
                info!("[SLEEP] Ignored while asleep: '{}'", transcript.text);
                self.rest_state();
                return;
            }
        }
        let wake_required = c.wake_word_required.load(Ordering::Relaxed);
        // (A stitched sentence is in a conversation only if a piece of it was spoken to him.)
        // (Talk that went on after an order to him in the middle of it is in none.)
        let in_window = since.is_none() && in_conversation(u.in_window, self.has_carry(), joined, c.window_remaining_ms() > 0, c.turn_active.load(Ordering::Acquire));
        // Whose voice it is by Sir's print, and what the print learns from this sentence.
        let db = self.inner.config.read(|c| c.memory_db_path.clone());
        // (Loud music and other people's talk hide it: they are taken away before he is taken for a stranger.)
        let sir = if lock_on { crate::speaker_id::known(&db) } else { None };
        let print = voice.as_ref().and_then(|v| v.as_ref().ok());
        let another = sir.as_ref().zip(print).is_some_and(|(sir, print)| sir.likeness_of(print) < sir.bar());
        let named = || self.inner.wake.read().unwrap_or_else(|e| e.into_inner()).evaluate(&transcript.text).matched;
        let beneath = match only_his {
            _ if !another || !(alone || for_him || in_window || named()) => None,
            Some(clip) => tokio::task::spawn_blocking(move || crate::speaker_id::print_of(&clip).ok()).await.ok().flatten().map(|print| (print, None)),
            None => self.print_beneath(sound).await,
        };
        let overlaid = sir.zip(print).zip(beneath.as_ref()).map(|((sir, print), (beneath, _))| sir.judge_overlaid([print, beneath]));
        let mut judged = match &voice {
            _ if overlaid.is_some() => overlaid,
            Some(Ok(clip)) => crate::speaker_id::hear(&db, clip, speech_ms, !scripted && !alone),
            _ => None,
        };
        // (Known by what is left without the people who talked over him, he has said only what stands in that.)
        if let Some(clip) = beneath.and_then(|(_, his)| his).filter(|_| judged.is_some_and(|j| j.his)) {
            match self.his_words(&transcript.text, clip, alone).await {
                Some(own) if own == transcript.text => {}
                Some(own) if own.is_empty() => {
                    crate::hud_lines::speech_over();
                    self.rest_state();
                    return;
                }
                Some(own) => {
                    info!("[EAR] Others talked over it: of '{}' only '{own}' is Sir's", transcript.text);
                    let order = self.inner.wake.read().unwrap_or_else(|e| e.into_inner()).evaluate(&own).command;
                    if !crate::intents::looks_incomplete(&order) {
                        (alone, stitching_enabled, kept, clip_audio) = (true, false, None, None);
                    }
                    transcript.text = own;
                    again_audio = None;
                }
                None => {
                    info!("[VOICE LOCK] Said beside Sir's voice, not in it: '{}'", transcript.text);
                    judged = judged.map(|j| crate::speaker_id::Judged { his: false, sure: false, plain: false, ..j });
                }
            }
        }
        let his_voice = judged.is_some_and(|j| j.sure);
        // A voice clearly not his: among what he heard, and for the rules that wait on one.
        if let Some(j) = judged.filter(|_| !scripted) {
            if crate::sound_sense::voice(j.his, j.score, j.bar) {
                let tools = self.tools().clone();
                tokio::spawn(async move { crate::kit_notes::heard(&tools, crate::sound_sense::Sound::SomeoneElse).await });
            }
        }
        // In his voice alone while it is locked to his. (A word as short as "yes" is too short to
        // tell by, his own as well: it is taken.)
        let his = !lock_on || speech_ms < crate::speaker_id::SHORT_MS || judged.is_none_or(|j| j.his);
        // "Heard: … – do it?" stands on the HUD and Sir says yes: the offered order is his.
        let asked = || crate::ask_first::pending().is_some() || self.tools().focus.asks();
        if let Some(order) = his.then(|| crate::hud_lines::accept_by_voice(&transcript.text, asked())).flatten() {
            if !self.first_here(&transcript.text) {
                return;
            }
            info!("[WAKE] Sir confirmed the order on offer: '{order}'");
            crate::hud_lines::settled(&order);
            self.emit(HudEvent::Transcript { text: order.clone(), language: transcript.language.clone(), source: "voice".into(), wake_word: Some("confirmed".into()), stt_ms: transcript.stt_ms, audio_ms: transcript.audio_ms });
            self.dispatch_turn(order, Instant::now(), transcript.stt_ms, InputSource::Voice);
            return;
        }
        // He asked "Did you mean …?" (`ask_first`) or offers the orders he does know
        // (`did_you_mean`), and Sir answers ("yes", "no", "the second one"): the answer is
        // his to hear, with or without his name in it.
        // ("Shall I …?" is such a question for the next moments.)
        let offered = || self.tools().focus.just_asked() && (self.tools().focus.taken_up(&transcript.text) || crate::intents::is_negation(&transcript.text));
        if his && (crate::ask_first::would_answer(&transcript.text) || crate::workshop::would_answer(&transcript.text) || crate::did_you_mean::would_answer(&transcript.text) || crate::chess::would_answer(&transcript.text) || crate::missing::would_answer(&transcript.text) || crate::light_talk::would_answer(&transcript.text) || self.inner.brain.event_waits_for(&transcript.text) || offered()) {
            if !self.first_here(&transcript.text) {
                return;
            }
            info!("[WAKE] Sir answers what he was asked: '{}'", transcript.text);
            crate::hud_lines::settled(&transcript.text);
            self.emit(HudEvent::Transcript { text: transcript.text.clone(), language: transcript.language.clone(), source: "voice".into(), wake_word: Some("answer".into()), stt_ms: transcript.stt_ms, audio_ms: transcript.audio_ms });
            self.dispatch_turn(transcript.text.clone(), Instant::now(), transcript.stt_ms, InputSource::Voice);
            return;
        }
        // The words a protocol waits for after a clap or whatever set it off: no order of their own.
        if his && crate::conditions::said_next(&transcript.text, u.ended_at) {
            self.first_here(&transcript.text);
            info!("[PROTOCOL] The words one waits for: '{}'", transcript.text);
            crate::hud_lines::settled(&transcript.text);
            self.emit(HudEvent::Transcript { text: transcript.text.clone(), language: transcript.language.clone(), source: "voice".into(), wake_word: Some("protocol".into()), stt_ms: transcript.stt_ms, audio_ms: transcript.audio_ms });
            self.rest_state();
            return;
        }
        let (jai_focused, gaming) = foreground_context().await;
        // A voice he asked "who am I speaking with?" answers with its name.
        if !scripted && !judged.is_some_and(|j| j.his) {
            if let Some(line) = voice.as_ref().and_then(|v| v.as_ref().ok()).and_then(|clip| crate::kit_voice::introduction(&db, clip, speech_ms, &transcript.text)) {
                self.speak_standalone(&line, true, Trigger::Input(InputSource::Voice));
                crate::hud_lines::speech_over();
                self.rest_state();
                return;
            }
        }
        // A guest Sir has just introduced (or one that told its name) is saying the sentences its
        // print is made of.
        // (Nothing that passes for Sir's own voice, by itself or in the moment of trust.)
        if !scripted && crate::kit_voice::guest_learning() && !judged.is_some_and(|j| j.his) {
            if let Some(Ok(clip)) = &voice {
                match crate::kit_voice::guest_heard(clip.clone(), speech_ms) {
                    Ok(guest) => {
                        let line = match crate::speaker_id::keep_guest(&db, &guest, true) {
                            Ok(()) => {
                                info!("[VOICE] A guest's voice is known now: {} ({} sentences)", guest.name, guest.clips);
                                crate::accounts::for_voice(&db, &guest.name, &guest.may);
                                format!("Thank you, {}. I know your voice now: you may ask me questions, and Sir decides what else you may do.", guest.name)
                            }
                            Err(e) => format!("I could not keep {}'s voice, Sir: {e}", guest.name),
                        };
                        self.speak_standalone(&line, true, Trigger::Input(InputSource::Voice));
                    }
                    Err(left) => {
                        info!("[VOICE] A guest's sentence is taken; {left} more wanted");
                        crate::hud_notify::record(&format!("Heard. {left} more sentence{} in that voice, please.", if left == 1 { "" } else { "s" }), false);
                    }
                }
                crate::hud_lines::speech_over();
                self.rest_state();
                return;
            }
        }
        // Dictation: what Sir says is typed into the app in front, not taken as an order. (In
        // his own voice only, when the lock holds.)
        // (Where his voice is known, only his voice is typed, lock or no lock; where it is not,
        // nothing that is plainly a song, a video or talk in the room.)
        let typed_voice = match judged {
            Some(j) => j.his,
            None => crate::ears::background_speech(&transcript.text, true, &[]).is_none(),
        };
        if crate::kit_typing::dictating() && typed_voice {
            crate::hud_lines::speech_over();
            match crate::kit_typing::dictate(&transcript.text, jai_focused).await {
                Ok(shown) if !crate::kit_typing::dictating() => {
                    self.emit(HudEvent::Transcript { text: transcript.text.clone(), language: transcript.language.clone(), source: "dictation".into(), wake_word: None, stt_ms: transcript.stt_ms, audio_ms: transcript.audio_ms });
                    self.speak_standalone(&format!("{shown}, Sir."), true, Trigger::Input(InputSource::Voice));
                    return;
                }
                Ok(shown) => {
                    crate::hud_lines::settled(&shown);
                    self.emit(HudEvent::Transcript { text: shown, language: transcript.language.clone(), source: "dictation".into(), wake_word: None, stt_ms: transcript.stt_ms, audio_ms: transcript.audio_ms });
                }
                Err(why) => {
                    warn!("[DICTATION] Not typed: {why}");
                    self.emit(HudEvent::Error { message: why });
                }
            }
            self.rest_state();
            return;
        }
        // The pronunciation coach: what Sir says is the sentence on the board, read to him.
        if crate::kit_voice::coach_active() && crate::kit_voice::coach_heard(&transcript.text) {
            crate::hud_lines::speech_over();
            crate::hud_lines::settled(&transcript.text);
            self.rest_state();
            return;
        }
        // The interpreter: whoever speaks, in whatever voice, is said again in the other's language.
        if crate::interpreter::running() {
            crate::hud_lines::speech_over();
            crate::hud_lines::settled(&transcript.text);
            let line = crate::interpreter::says(self.tools(), &transcript.text, Some(&transcript.language)).await;
            self.speak_standalone(&line, true, Trigger::Input(InputSource::Voice));
            return;
        }
        // The voice journal: what Sir says is his answer to the question he was asked.
        if let Some(line) = typed_voice.then(|| crate::journal::heard(&transcript.text)).flatten() {
            crate::hud_lines::speech_over();
            crate::hud_lines::settled(&transcript.text);
            self.speak_standalone(&line, true, Trigger::Input(InputSource::Voice));
            return;
        }
        // The maths drill and the song quiz: a number or a song Sir says is his answer.
        if let Some(line) = typed_voice.then(|| crate::drill::heard(&transcript.text).or_else(|| crate::song_quiz::heard(&transcript.text)).or_else(|| crate::animal_game::heard(&transcript.text))).flatten() {
            crate::hud_lines::speech_over();
            crate::hud_lines::settled(&transcript.text);
            self.speak_standalone(&line, true, Trigger::Input(InputSource::Voice));
            return;
        }
        // His ear for Sir's words (`ear`): what he has learnt to take them for, what sounds
        // like a name where a name belongs, and for words spoken to him that lead nowhere, a
        // second and careful hearing of the clip.
        // (A word that only stands for his name in an accented voice, "They", counts as his
        // name in Sir's own sure voice alone.)
        let named = {
            let matcher = self.inner.wake.read().unwrap_or_else(|e| e.into_inner());
            let first = transcript.text.split_whitespace().next();
            matcher.evaluate(&transcript.text).matched || first.is_some_and(crate::wake::real_name_word) || (his_voice && first.is_some_and(crate::wake::name_word))
        };
        let in_call = crate::call_mode::in_call();
        // Said over him where nobody else is around to be spoken to: his, by all odds. (In a
        // call or a game that he is speaking makes no conversation of what is said.)
        let over_him = u.barge_in && !gaming && !in_call;
        let in_window = in_window && (over_him || !u.barge_in);
        // (Beside a game talk among friends goes on through his answers: it gets no second and
        // careful hearing on the card for falling into one.)
        // (Nor does what will not be carried out in that voice.)
        let spoken_to_him = his && (homecoming || u.ptt || over_him || named || ((in_window || jai_focused) && (for_him || !self.inner.stt.scouts())));
        let first_heard = transcript.text.clone();
        let mut reading = crate::ear::read(&transcript.text, spoken_to_him, &crate::ear::is_order);
        // Spoken to him under music or others' talk, and it leads nowhere: once more without them.
        if reading.is_none() && spoken_to_him {
            if let Some(clip) = again_audio.clone() {
                let clear = self.or_clearer(transcript.text.clone(), clip).await;
                if clear != transcript.text {
                    info!("[EAR] Without what lay over it '{}' is '{clear}'", transcript.text);
                    // (Others spoke around him: what they go on with is no part of his sentence.)
                    let (all, own) = (crate::ear::words(&transcript.text), crate::ear::words(&clear));
                    let order = self.inner.wake.read().unwrap_or_else(|e| e.into_inner()).evaluate(&clear).command;
                    if all.iter().filter(|word| !own.contains(word)).count() >= 4 && !crate::intents::looks_incomplete(&order) {
                        (alone, stitching_enabled, kept, clip_audio) = (true, false, None, None);
                    }
                    transcript.text = clear;
                    again_audio = None;
                    reading = crate::ear::read(&transcript.text, true, &crate::ear::is_order);
                }
            }
        }
        // (first hearing, second hearing) when a second hearing stood for the first.
        let mut heard_twice: Option<(String, String)> = None;
        // (Only for a first hearing the recogniser itself was unsure of, and never for an order
        // he knows, the dispatcher's own included: 2026-11-13 "Jay, don't listen." was heard
        // twice, and the lock came 1.7 s later for it.)
        let first_hearing = crate::stt::HeardQuality { avg_logprob: transcript.avg_logprob, language_prob: transcript.language_prob, no_speech: transcript.no_speech };
        if reading.is_none() && spoken_to_him && crate::ear::worth_hearing_again(&transcript.text, first_hearing, &crate::ear::is_read) {
            if let Some(clip) = again_audio {
                match self.inner.stt.transcribe_carefully(clip, speech_ms, crate::ear::hint()).await {
                    Ok(again) => {
                        let text = crate::wake::canon(&again.text);
                        let second = crate::ear::read(&text, true, &crate::ear::is_order);
                        let led = second.as_ref().map_or_else(|| text.clone(), |r| r.text.clone());
                        if !text.is_empty() && crate::ear::leads_somewhere(&led, &crate::ear::is_read) && !crate::ear::second_hearing_fits(&transcript.text, &led) && !(over_him && crate::stop_activity::silences(&led)) {
                            info!("[EAR] Heard again, carefully: '{led}' does not sound like '{}' (or takes something away): the first hearing stands", transcript.text);
                        } else if !text.is_empty() && crate::ear::leads_somewhere(&led, &crate::ear::is_read) {
                            info!("[EAR] Heard again, carefully: '{}' is '{led}'", transcript.text);
                            // (Learnt once it is carried out, in Sir's voice: below.)
                            heard_twice = Some((transcript.text.clone(), led.clone()));
                            transcript.text = text;
                            transcript.avg_logprob = again.avg_logprob;
                            transcript.no_speech = again.no_speech;
                            transcript.stt_ms += again.stt_ms;
                            reading = second;
                        } else {
                            info!("[EAR] Heard again, carefully: '{text}' is no order he knows either; the first hearing stands");
                        }
                    }
                    Err(e) => tracing::debug!("[EAR] No second hearing: {e}"),
                }
            }
        }
        if let Some(r) = &reading {
            info!("[EAR] '{}' → '{}' ({})", transcript.text, r.text, r.why());
            transcript.text = r.text.clone();
        } else if heard_twice.is_none() && !scripted && !crate::intents::says_misheard(&transcript.text) {
            // Taken as it was written: "that's not what I said" after it is about this sentence.
            crate::ear::no_rewrite();
        }
        // His name: as it is written, and in Sir's own voice also as it arrives there ("They
        // open the mixer.").
        let (wake, new_name) = {
            let matcher = self.inner.wake.read().unwrap_or_else(|e| e.into_inner());
            // (Not over a game or a voice chat: there "they play on PC" is talk about others.)
            let (wake, new_name) = if his_voice && !gaming { matcher.evaluate_in_his_voice(&transcript.text) } else { (matcher.evaluate(&transcript.text), None) };
            // (The words so far had his name set off, "Jay, …", and the last hearing lost the comma.)
            let set_off = (!wake.matched && self.known_his(epoch)).then(|| crate::wake::set_off(&transcript.text)).flatten();
            (set_off.map_or(wake, |text| matcher.evaluate(&text)), new_name)
        };
        // Who is Sir talking to? Push-to-talk and the welcome phrase are always for JAI;
        // everything else is weighed (`ears::classify_addressee`), what is said over him too:
        // Sir's talk with his friends went on through his answers and was taken for orders.
        let sound = [loudness, crate::addressee::pace(&transcript.text, speech_ms)];
        // (A word or two are no proof of a language.)
        let english = (transcript.language_prob >= 0.8 && transcript.text.split_whitespace().count() >= 3).then(|| transcript.language == "en");
        // (What needs no name before it: "stop watching", and "go on" to him who was told to wait.)
        let end_watch = his && !scripted && crate::room_camera::watching() && crate::room_camera::is_stop(&transcript.text);
        let told_on = his && in_window && crate::intents::resumes_speech(&transcript.text);
        let addressee = if homecoming || u.ptt || end_watch || told_on {
            crate::ears::Addressee::WakeWord
        } else if wake_required && !u.barge_in && self.inner.config.read(|c| c.name_only) {
            // "Only answer when I say your name" (Sir, 2026-11-26): his name in the sentence or nothing.
            if wake.matched { crate::ears::Addressee::WakeWord } else { crate::ears::Addressee::Unaddressed }
        } else if !wake_required && !self.inner.config.read(|c| c.addressee_detection) {
            crate::ears::Addressee::HandsFree
        } else {
            let mut room = self.room();
            let manner = if his_voice { room.manner.get_or_insert_with(crate::addressee::Manner::kept).says(sound, english) } else { 0.0 };
            let began = u.ended_at.checked_sub(Duration::from_millis(speech_ms as u64)).unwrap_or(u.ended_at);
            let mut scene = crate::addressee::Scene { manner, over_him, logprob: transcript.avg_logprob, ..room.scene(began) };
            if u.barge_in {
                scene.since_him = Some(0.0);
            }
            let ctx = crate::ears::AddresseeContext { wake_word: wake.matched, wake_required, finishing: self.has_carry() || joined == Some(true), conversation_open: in_window || over_him, jai_focused, gaming: gaming || in_call, scene };
            crate::ears::classify_addressee(&transcript.text, &ctx)
        };
        // How Sir speaks to him and how to others, learnt from the sentences that leave no doubt.
        if his_voice && !scripted && !alone && (wake.matched || (!addressee.accepted() && !crate::ears::known_command(&transcript.text))) {
            let mut room = self.room();
            let manner = room.manner.get_or_insert_with(crate::addressee::Manner::kept);
            manner.learn(wake.matched, sound, english);
            manner.keep();
        }
        let source = if u.ptt {
            "ptt"
        } else if u.barge_in {
            "barge-in"
        } else {
            addressee.label()
        };

        // Background speech: humming, sung syllables, Whisper's all-caps lines and (hands-free)
        // implausible fragments never reach the brain without the wake word.
        // ("Psst" said over him is no hum.)
        let forced = homecoming || u.ptt || wake.matched || (u.barge_in && crate::stop_activity::order(&transcript.text).is_some());
        if !forced && addressee.accepted() {
            let hands_free = addressee == crate::ears::Addressee::HandsFree;
            if let Some(reason) = crate::ears::background_speech(&transcript.text, hands_free, &self.recent_turns()) {
                info!("[Background Speech Ignored] {reason}: '{}'", transcript.text);
                self.room().others_said(&transcript.text);
                self.inner.heard.lock().unwrap_or_else(|e| e.into_inner()).push(&transcript.text, true);
                self.emit(HudEvent::Transcript {
                    text: transcript.text,
                    language: transcript.language,
                    source: "ignored".into(),
                    wake_word: Some(format!("background · {reason}")),
                    stt_ms: transcript.stt_ms,
                    audio_ms: transcript.audio_ms,
                });
                self.rest_state();
                return;
            }
        }
        // A song through the microphone: while a player is playing, words that may be the song's
        // are not Sir's (`ears::maybe_sung`; the player is only asked when in doubt).
        let unnamed = matches!(addressee, crate::ears::Addressee::DirectIntent | crate::ears::Addressee::HandsFree);
        if !forced && addressee.accepted() && crate::ears::maybe_sung(&transcript.text, transcript.avg_logprob, unnamed) {
            let playing = tokio::time::timeout(Duration::from_millis(200), crate::music::now_playing()).await.ok().flatten().is_some_and(|np| np.playing);
            if playing {
                info!("[Background Speech Ignored] sung, not said (a player is playing; log-probability {:.2}, no-speech {:.2}): '{}'", transcript.avg_logprob, transcript.no_speech, transcript.text);
                self.inner.heard.lock().unwrap_or_else(|e| e.into_inner()).push(&transcript.text, true);
                self.emit(HudEvent::Transcript {
                    text: transcript.text,
                    language: transcript.language,
                    source: "ignored".into(),
                    wake_word: Some("background · music".into()),
                    stt_ms: transcript.stt_ms,
                    audio_ms: transcript.audio_ms,
                });
                self.rest_state();
                return;
            }
        }
        if !addressee.accepted() {
            self.inner.heard.lock().unwrap_or_else(|e| e.into_inner()).push(&transcript.text, true);
            self.room().others_said(&transcript.text);
            info!("[WAKE] Not addressed to JAI ({addressee:?}, wake score {:.2}): '{}'", wake.score, transcript.text);
            crate::hud_lines::speech_over();
            // An order he knows, said without his name: he does not act and does not speak,
            // the HUD asks ("Heard: … – do it?"; a click or a spoken yes carries it out).
            if addressee != crate::ears::Addressee::Chatter && !forced && since.is_none() && crate::ears::known_command(&transcript.text) && !crate::platform::in_test_session() {
                crate::hud_lines::offer(&transcript.text);
            }
            self.emit(HudEvent::Transcript {
                text: transcript.text,
                language: transcript.language,
                source: "ignored".into(),
                wake_word: Some(if addressee == crate::ears::Addressee::Chatter { "chatter".into() } else { "no wake word".into() }),
                stt_ms: transcript.stt_ms,
                audio_ms: transcript.audio_ms,
            });
            self.rest_state();
            return;
        }
        self.room().answered();
        if !wake.matched {
            // (Every sentence that becomes a turn without his name says here why it was his to
            // hear, a follow-up too: on 2026-11-13 a lyric went through as one and left no line.)
            let stitched = match joined {
                Some(true) => ", stitched to words that were his to hear",
                Some(false) => ", stitched to audio that was never judged",
                None => "",
            };
            info!("[WAKE] Addressed without the wake word ({addressee:?}{stitched}): '{}'", transcript.text);
        }
        if wake.matched {
            info!("[WAKE] '{}' (score {:.2}) → command '{}'", wake.word, wake.score, wake.command);
            // (His silent "yes?": the emblem ripples.)
            crate::hud_lines::woke();
        }
        // The voice lock: a spoken order is carried out only in Sir's own voice. (Push-to-talk
        // and the keyboard are his hands; a voice that cannot be judged is let through and
        // logged, so a fault of the lock never locks Sir out.)
        // (Whose voice it was, for "who is speaking?".)
        let guest = match (&judged, &voice) {
            (Some(j), Some(Ok(clip))) if !j.his => crate::speaker_id::guest_of(&db, clip),
            _ => None,
        };
        // (The question "who was that?" is about the sentence before it.)
        if !crate::kit_voice::asks_who(&transcript.text) {
            crate::kit_voice::note_speaker(match (&judged, &guest) {
                (Some(j), _) if j.his => "you",
                (_, Some((guest, _))) => guest.name.as_str(),
                (Some(_), None) => "a voice I do not know",
                (None, _) => "someone whose voice I could not judge",
            });
        }
        if lock_on {
            match (&judged, &voice) {
                // Whoever tells him to be quiet while he speaks: he is, and nothing else comes of it.
                (Some(j), _) if !j.his && u.barge_in && crate::stop_activity::silences(if wake.matched { &wake.command } else { &transcript.text }) => {
                    info!("[VOICE LOCK] Told to be quiet in a voice that is not surely Sir's (likeness {:.2}): he is", j.score);
                    crate::speech_gate::hush();
                    crate::hud_lines::speech_over();
                    self.interrupt("told to be quiet");
                    self.rest_state();
                    return;
                }
                // A bare media word is carried out where its clip is too short to judge: "Pause."
                // in 384 ms came out at a likeness of 0.10, the same voice at 0.58 with his name
                // before it (jai.log 2026-11-21).
                (Some(j), _) if !j.his && speech_ms < crate::speaker_id::SHORT_MS && crate::ears::bare_media_order(if wake.matched { &wake.command } else { &transcript.text }) => {
                    info!("[VOICE LOCK] Too short to judge ({speech_ms} ms voiced, likeness {:.2}): the bare order '{}' is carried out", j.score, transcript.text);
                }
                // (Nor does the sound wait for a voice that hardly comes through it.)
                (Some(j), _) if !j.his && overlaid.is_some() && j.score >= crate::speaker_id::HALF_HEARD && crate::brain::stands_alone(if wake.matched { &wake.command } else { &transcript.text }) => {
                    info!("[VOICE LOCK] Hard to tell in all that sound (likeness {:.2}): '{}' is carried out", j.score, transcript.text);
                }
                (Some(j), _) if !j.his => {
                    // A voice he knows by name speaks for its account: what Sir allowed it, in a
                    // brain of its own, never as Sir.
                    if let Some((guest, score)) = &guest {
                        let order = if wake.matched { wake.command.clone() } else { transcript.text.clone() };
                        info!("[VOICE LOCK] {}'s voice (likeness {score:.2}): '{order}' is asked as {0}'s account", guest.name);
                        crate::accounts::for_voice(&db, &guest.name, &guest.may);
                        crate::hud_lines::speech_over();
                        self.set_state("thinking", &format!("Answering {}", guest.name));
                        let (app, name) = (self.clone(), guest.name.clone());
                        tokio::spawn(async move {
                            let reply = app.guest_turn(&name, &order, "voice").await;
                            if reply.trim().is_empty() {
                                app.rest_state();
                            } else {
                                app.speak_standalone(&reply, true, Trigger::Input(InputSource::Voice));
                            }
                        });
                        return;
                    }
                    // A voice he does not know that calls him by name is asked who it is. (Not over loud music or other people: it
                    // would not be known again by that.)
                    if let (true, Some(Ok(clip))) = (wake.matched && overlaid.is_none(), &voice) {
                        if crate::kit_voice::ask_who(clip, speech_ms) {
                            info!("[VOICE] A voice I do not know called me (likeness to Sir's {:.2}): asking who it is", j.score);
                            crate::hud_lines::speech_over();
                            self.speak_standalone("I don't know your voice yet. Who am I speaking with?", true, Trigger::Input(InputSource::Voice));
                            return;
                        }
                    }
                    info!("[VOICE LOCK] Not Sir's voice (likeness {:.2}, his from {:.2}): '{}' is not carried out", j.score, j.bar, transcript.text);
                    self.room().others_said(&transcript.text);
                    // (Orders by name that fall just short, three in a row: the bar goes back
                    // to the set-up's, so that a cold or another microphone is no lock-out.)
                    if crate::speaker_id::turned_away(&db, *j, wake.matched && overlaid.is_none(), !scripted) {
                        crate::hud_notify::record("Voice lock: your voice reached me just short of my bar three times. I have lowered it to where the set-up put it.", false);
                    }
                    crate::hud_lines::speech_over();
                    crate::hud_lines::turned_away();
                    self.emit(HudEvent::Transcript {
                        text: transcript.text,
                        language: transcript.language,
                        source: "ignored".into(),
                        wake_word: Some("voice lock".into()),
                        stt_ms: transcript.stt_ms,
                        audio_ms: transcript.audio_ms,
                    });
                    self.rest_state();
                    return;
                }
                (Some(j), _) => info!("[VOICE LOCK] Sir's voice (likeness {:.2}, his from {:.2}{})", j.score, j.bar, if j.sure { "" } else { "; taken on trust, moments after a sentence that was surely his" }),
                (None, Some(Err(why))) if crate::speaker_id::known(&db).is_some() => warn!("[VOICE LOCK] The voice could not be judged ({why}): the order is carried out"),
                _ => {}
            }
        }
        // Said over him, and for him: now he stops.
        if u.barge_in && !u.ptt {
            info!("[TURN] Barge-in: Sir's words over JAI");
            self.interrupt("barge-in");
            self.emit(HudEvent::VadEvent { event: "barge_in".into(), detail: String::new() });
        }
        // His words stand under the emblem as they were understood.
        crate::hud_lines::settled(&transcript.text);
        crate::hud_lines::dismiss_offer();
        // A bare "JAI" and a breath: since a short burst ends after 160-220 ms of silence, the
        // rest of the sentence often starts a moment later. Wait for it before listening on or
        // acting on words heard earlier (the retroactive wake word).
        if wake.matched && !homecoming && stitching_enabled && crate::ears::is_retro_reference(&wake.command) {
            let deadline = Instant::now() + BARE_WAKE_GRACE;
            while Instant::now() < deadline && !superseded() && !c.in_speech.load(Ordering::Acquire) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            if superseded() || c.in_speech.load(Ordering::Acquire) {
                info!("[STITCH] '{}' — the rest of the sentence follows", transcript.text);
                self.emit(HudEvent::Transcript {
                    text: transcript.text.clone(),
                    language: transcript.language,
                    source: source.into(),
                    wake_word: Some(wake.word),
                    stt_ms: transcript.stt_ms,
                    audio_ms: transcript.audio_ms,
                });
                self.emit(HudEvent::Retracted { message_id: String::new() });
                match kept {
                    // (Said with his name: his to hear.)
                    Some(pcm) => self.keep_audio_for_stitching(pcm, speech_ms, u.barge_in, u.ptt, true, from, None),
                    None => self.keep_for_stitching(transcript.text),
                }
                return;
            }
        }
        let mut heard = if wake.matched && !homecoming { wake.command.clone() } else { transcript.text.clone() };
        // The retroactive wake word: "… turn the music down. — JAI, do that." acts on the
        // words spoken just before the name (ignored then, at most 12 s ago).
        if wake.matched && !homecoming && crate::ears::is_retro_reference(&heard) {
            self.write_down(u.ended_at).await;
            if let Some(earlier) = self.inner.heard.lock().unwrap_or_else(|e| e.into_inner()).take_referenced(u.ended_at) {
                info!("[WAKE] Retroactive: '{}' refers to '{earlier}'", transcript.text);
                heard = earlier;
            }
        }
        self.inner.heard.lock().unwrap_or_else(|e| e.into_inner()).push(&transcript.text, false);
        // The rest of an earlier, unfinished sentence: one request — unless the new words are a
        // command of their own that the held ones would only spoil (2026-11-08: "told me the
        // world", held after a slow turn, made "JAI, show me the world" 13 s later into
        // "told me the world show me the world").
        let carried = if alone || heard.trim().is_empty() { None } else { self.take_carry() };
        let named_first = wake.matched && !homecoming && wake_leads(&transcript.text, &wake.word);
        let carried = match carried {
            Some(earlier) if supersedes(&earlier, heard.trim(), named_first, &crate::ear::is_order) => {
                info!("[STITCH] '{}' is a command of its own; the held '{earlier}' is dropped", heard.trim());
                None
            }
            other => other,
        };
        let command = match &carried {
            Some(earlier) => format!("{earlier} {}", heard.trim()),
            None => heard,
        };
        if carried.is_some() {
            info!("[STITCH] Joined: '{command}'");
        }
        if command.trim().is_empty() {
            // A bare "JAI" (or noise that sounded like it): the orb listens; neither a
            // "JAI" line nor a "Yes, Sir?" reply lands in the chat.
            if self.first_here("") {
                self.wake_listening("Bare wake word");
            }
            return;
        }
        // The request is known: whatever it only needs to read is fetched from this moment on,
        // while the turn is still being set up (and while an unfinished thought is waited for).
        crate::hyper_cortex::anticipate(self.tools(), &command);
        let stitched = carried.is_some() || joined.is_some();
        self.emit(HudEvent::Transcript {
            text: if carried.is_some() { command.clone() } else { transcript.text },
            language: transcript.language,
            source: if stitched { "stitched".into() } else { source.into() },
            wake_word: wake.matched.then_some(wake.word),
            stt_ms: transcript.stt_ms,
            audio_ms: transcript.audio_ms,
        });
        // Sir started speaking again while this was being transcribed: wait for the rest. (Unless
        // that is another matter: "JAI, pause", a breath, and he goes on talking to his friend.)
        if stitching_enabled && superseded() && !u.ptt && crate::brain::stands_alone(&command) {
            (alone, stitching_enabled, kept) = (true, false, None);
        }
        if stitching_enabled && superseded() {
            info!("[STITCH] More speech followed '{command}'; waiting for it");
            // No reply to withdraw; the HUD marks Sir's line as the start of a longer sentence.
            self.emit(HudEvent::Retracted { message_id: String::new() });
            self.stitch_rest(kept, speech_ms, u.barge_in, u.ptt, carried, command, from);
            return;
        }
        // "Set the colour to …", "Open the …": give Sir a moment to finish the thought, and the
        // time a person would give to a sentence that surely goes on ("… and", "Chrome, no wait").
        if stitching_enabled && crate::intents::looks_incomplete(&command) {
            let mut wait = Duration::from_millis(self.inner.config.read(|c| c.incomplete_thought_wait_ms) as u64);
            if crate::intents::hangs(&command) {
                wait = wait.max(Duration::from_millis(2000));
                self.set_state("listening", "Listening — go on, Sir");
            }
            let deadline = Instant::now() + wait;
            while Instant::now() < deadline && !superseded() {
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            if superseded() || self.inner.controls.in_speech.load(Ordering::Acquire) {
                info!("[STITCH] '{command}' sounded unfinished and Sir carried on");
                self.emit(HudEvent::Retracted { message_id: String::new() });
                self.stitch_rest(kept, speech_ms, u.barge_in, u.ptt, carried, command, from);
                return;
            }
            // "Open Chrome, no wait" and nothing more yet: never carried out as it stood. The
            // new words, when they come, join it ("… Firefox" opens Firefox).
            if crate::speech_repair::withdrawn(&command) {
                info!("[STITCH] '{command}' is taken back until its correction comes");
                self.emit(HudEvent::Retracted { message_id: String::new() });
                self.keep_for_stitching(command);
                self.wake_listening("A correction still to come");
                return;
            }
        }
        // What this sentence teaches him, now that it is carried out: a rewrite that stood, his
        // name as it arrives in Sir's voice, and (while no print of that voice is known) the
        // voice of an order given by name.
        if !scripted {
            if let Some(r) = &reading {
                crate::ear::stood(r);
            }
            if let Some((first, second)) = heard_twice.as_ref().filter(|_| judged.is_none_or(|j| j.his)) {
                crate::ear::second_hearing_stood(first, second);
            }
            // (How often his name arrived as another word in his voice: counted for "what have
            // you learnt about my voice". It is his name in his voice only, never a word
            // anyone can call him by.)
            if let Some(word) = &new_name {
                crate::ear::name_heard(word);
            }
            if judged.is_none() && wake.matched && wake.score >= 0.95 && !u.ptt && !alone {
                if let Some(Ok(clip)) = &voice {
                    self.gather_voice(&db, clip.clone(), speech_ms);
                }
            }
            // The ear's gate follows his voice: sentences that were surely his (by his print,
            // or by his name while no print is known), spoken to the open microphone.
            if !u.ptt && judged.map_or(wake.matched && wake.score >= 0.95, |j| j.sure) {
                self.gate_follows(voice_levels);
            }
            // The clip itself, with what it was heard as and taken for: Sir's voice only (by
            // his print, or by his name while no print is known).
            if let Some(pcm) = clip_audio.filter(|_| judged.map_or(wake.matched || u.ptt, |j| j.sure)) {
                crate::voice_clips::keep(pcm, first_heard, command.clone(), crate::ear::leads_somewhere(&command, &crate::ear::is_order), transcript.avg_logprob, judged.map_or(0.0, |j| j.score));
            }
        }
        // (Heard slowly: a look has found it meanwhile.)
        if !call && self.mid_talk().found_since(from, epoch, since) {
            info!("[CALL] '{command}' was carried out while this was being heard");
            crate::hud_lines::speech_over();
            self.rest_state();
            return;
        }
        self.inner.barge_in_turn.store(u.barge_in, Ordering::Release);
        *self.inner.heard_turn.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(crate::stt::HeardQuality { avg_logprob: transcript.avg_logprob, language_prob: transcript.language_prob, no_speech: transcript.no_speech });
        if let Some(pcm) = kept {
            *self.inner.turn_audio.lock().unwrap_or_else(|e| e.into_inner()) = Some((pcm, speech_ms));
        }
        let ago = |time: Duration| u.ended_at.checked_sub(time).unwrap_or(u.ended_at);
        crate::room_camera::heard(ago(spoken), ago(Duration::from_millis(u.silence_ms.into())));
        if !call {
            self.mid_talk().answers(from, epoch);
        }
        if !self.first_here(&command) {
            return;
        }
        self.dispatch_turn(command, u.ended_at, transcript.stt_ms, InputSource::Voice);
        // (The talk around it goes on: that takes nothing back, and is no answer to him.)
        if let Some(turn) = self.turn_lock().as_mut().filter(|_| alone) {
            turn.link.commit();
            turn.opens_window = false;
        }
    }

    /// The first half of a sentence waits for the rest: as audio (heard again together with it),
    /// with any older text still in front; as text when there is no audio. (Only for a first
    /// half that was judged and found to be his to hear.)
    #[allow(clippy::too_many_arguments)]
    fn stitch_rest(&self, kept: Option<Vec<f32>>, speech_ms: u32, barge_in: bool, ptt: bool, carried: Option<String>, command: String, epoch: u64) {
        match kept {
            Some(pcm) => {
                if let Some(earlier) = carried {
                    self.keep_for_stitching(earlier);
                }
                self.keep_audio_for_stitching(pcm, speech_ms, barge_in, ptt, true, epoch, Some(command));
            }
            None => self.keep_for_stitching(command),
        }
    }

    /// "Stop listening (for 5 minutes)" / "you can listen again": the privacy lock, confirmed in
    /// his voice.
    pub fn set_listening_lock(&self, cmd: crate::listening_lock::LockCommand, trigger: Trigger) {
        crate::listening_lock::apply(cmd);
        info!("[PRIVACY] {cmd:?}");
        self.emit(HudEvent::ConfigState(self.config_state()));
        self.speak_standalone(&crate::listening_lock::reply(cmd), false, trigger);
    }

    /// What the dispatcher itself does with a request, before any turn exists: the privacy lock
    /// (the first stage of the reflex router), also as a clause of a sentence that asks for more
    /// ("stop listening and set the theme to Arc Cyan"). The live dispatcher and the dry run both
    /// decide here.
    pub fn admit(text: &str) -> Admission {
        use crate::intent_engine::{Reflex, ReflexContext};
        // (A typed slip is the same command; the routes behind this one read it right anyway.)
        let typed = crate::typos::normalize_user_input_typos(text);
        let text = typed.as_str();
        // ("Mute my mic if music is playing" looks first how things stand.)
        if crate::toggles::choice(text).is_some() {
            return Admission::Turn;
        }
        let ctx = ReflexContext::live();
        if let Some(plan) = crate::compound_planner::plan(text, &ctx).filter(|p| p.privacy.is_some()) {
            return Admission::Compound { privacy: plan.privacy, rest: plan.rest() };
        }
        match crate::intent_engine::route(text, &ctx).map(|r| r.reflex) {
            Some(Reflex::Privacy(cmd)) => Admission::Privacy(cmd),
            _ => Admission::Turn,
        }
    }

    /// Starts a brain turn, superseding any running one.
    pub fn dispatch_turn(&self, text: String, started: Instant, stt_ms: u64, source: InputSource) {
        self.dispatch(text, started, stt_ms, source, None, false);
    }

    /// Sir's order from his main PC (`fleet`): carried out here as his, whatever this PC's
    /// account may.
    pub fn dispatch_sirs_order(&self, order: String) {
        // (Kept under the one name no account can have: his orders are one conversation.)
        let brain = self.inner.others.lock().unwrap_or_else(|e| e.into_inner()).entry(String::new()).or_insert_with(|| self.inner.brain.for_caller(crate::accounts::Caller::Remote)).clone();
        self.dispatch(order, Instant::now(), 0, InputSource::TextGui, Some(brain), false);
    }

    /// A turn on `brain` (none: his own, for whoever is at this PC); `quiet`: without a word,
    /// whatever it changes (a protocol's step).
    fn dispatch(&self, text: String, started: Instant, stt_ms: u64, source: InputSource, brain: Option<Brain>, quiet: bool) {
        crate::aside::asked();
        // His name in one spelling, typed or spoken ("J.A.I., open Spotify", "jay open spotify").
        let text = crate::wake::canon(&text);
        // An order past the late hour: one dry remark a night about the time (said after the answer).
        if !quiet && brain.is_none() {
            if let Some(line) = crate::speech_gate::late_night(chrono::Local::now().naive_local(), &text) {
                crate::announcements::say(line);
            }
        }
        // Another PC of Sir's answers nobody until it is logged in (`fleet`), nor an account Sir
        // paused or a topic he closed to it (`admin`).
        let why = crate::fleet::locked(self.config()).map(String::from).or_else(|| brain.is_none().then(|| crate::admin::turned_away(self.config(), &text)).flatten());
        if let Some(why) = why {
            self.speak_standalone(&why, true, Trigger::Input(source));
            return;
        }
        if brain.is_none() && crate::interpreter::running() {
            let (app, said) = (self.clone(), text.to_string());
            tokio::spawn(async move {
                let line = crate::interpreter::says(app.tools(), &said, None).await;
                app.speak_standalone(&line, true, Trigger::Input(source));
            });
            return;
        }
        // The maths drill's or the song quiz's answer, typed (a spoken one was taken in
        // `process_utterance`).
        if let Some(line) = brain.is_none().then(|| crate::drill::heard(&text).or_else(|| crate::song_quiz::heard(&text)).or_else(|| crate::animal_game::heard(&text))).flatten() {
            self.speak_standalone(&line, true, Trigger::Input(source));
            return;
        }
        // "Hold on": he falls silent and listens. ("Go on" has him finish: `intents::resumes_speech`.
        // While he announces the shutdown it stops that: `power_dialogue`.)
        if !quiet && brain.is_none() && !self.inner.brain.power_announced() && crate::stop_activity::told_to_wait(&text) {
            self.interrupt("told to wait");
            return self.wake_listening("Told to wait");
        }
        // The privacy lock: answered at once — before music or any other parser, and without the
        // model. ("You can listen again" while he is listening anyway is an ordinary sentence.)
        let lifts_nothing = |cmd: crate::listening_lock::LockCommand| cmd == crate::listening_lock::LockCommand::Resume && !crate::listening_lock::is_locked();
        let text = match Self::admit(&text) {
            Admission::Privacy(cmd) if !lifts_nothing(cmd) => {
                crate::intent_engine::forget_follow_up();
                self.set_listening_lock(cmd, Trigger::Input(source));
                return;
            }
            Admission::Compound { privacy, rest } => {
                crate::intent_engine::forget_follow_up();
                let privacy = privacy.filter(|cmd| !lifts_nothing(*cmd));
                info!("[COMPOUND] '{text}' → privacy {privacy:?}, then '{rest}'");
                if rest.is_empty() {
                    // Nothing for the brain: the switch is confirmed in his voice as usual.
                    if let Some(cmd) = privacy {
                        self.set_listening_lock(cmd, Trigger::Input(source));
                    }
                    return;
                }
                // The switch happens now and without a line of its own: the turn for the other
                // clauses answers for the whole sentence.
                if let Some(cmd) = privacy {
                    crate::listening_lock::apply(cmd);
                    info!("[PRIVACY] {cmd:?}");
                }
                self.emit(HudEvent::ConfigState(self.config_state()));
                rest
            }
            // (A typed order loses his name here, as a spoken one has lost it long before.)
            _ => crate::wake::unnamed(&text).to_string(),
        };
        // A turn for JAI: out of the zero-VRAM standby, and the idle countdown starts over.
        crate::vram_guard::touch();
        // Whether his voice was sounding as this turn began: what "stop" and "quiet" mean hangs
        // on it (`stop_activity`; the voice is cut just below, or was as Sir spoke over it).
        let over_him = source == InputSource::Voice && self.inner.barge_in_turn.load(Ordering::Acquire);
        crate::stop_activity::turn_began(over_him || self.inner.tts.is_speaking());
        if crate::room_camera::watching() && crate::room_camera::is_stop(&text) && !crate::smart_home::guarded() {
            crate::room_camera::stop();
        }
        // "Stop" / "pause" (also "stopp", "halt", "pause music", "JAI, stop"): what it means
        // stops right now — the players for "pause", for a bare "stop" whatever is going on —
        // before the turn even queues. The brain's silent command reports the same run (one
        // result per burst).
        // (Not where it answers a question of his: "What shall it do, Sir?" "Pause the music.")
        if let Some(scope) = crate::intents::instant_stop(&text).filter(|_| !crate::missing::would_answer(&text)) {
            if scope == crate::stop_activity::Scope::Media {
                // (A ringing alarm is what "pause" means first.)
                crate::smart_alarm::hush();
                tokio::spawn(async {
                    crate::music::stop_all_active_media().await;
                });
            } else {
                tokio::spawn(crate::stop_activity::stop(scope));
            }
        }
        *self.inner.last_source.lock().unwrap_or_else(|e| e.into_inner()) = source;
        let barge_in = self.inner.barge_in_turn.swap(false, Ordering::AcqRel) && source == InputSource::Voice;
        self.note_turn(&text);
        if lifecycle::set_sleeping(false) {
            self.emit(HudEvent::ConfigState(self.config_state()));
        }
        let generation = self.inner.tts.stop();
        let cancel = CancellationToken::new();
        let id = uuid::Uuid::new_v4().to_string();
        let quiet = quiet || (source == InputSource::TextGui && crate::phone_link::app_turn());
        let voice = if quiet { crate::modality::VoiceGate::Silent } else { self.tools().modality.gate(Trigger::Input(source), &text) };
        let link = Arc::new(TurnLink::default());
        let heard = self.inner.heard_turn.lock().unwrap_or_else(|e| e.into_inner()).take();
        link.set_heard(heard.filter(|_| source == InputSource::Voice));
        // (What a friend in the call says is nobody's to read there.)
        if brain.is_none() {
            crate::how_i_work::begins(&text, source == InputSource::Voice, started);
        }
        {
            let mut turn = self.turn_lock();
            if let Some(prev) = turn.take() {
                prev.cancel.cancel();
            }
            *turn = Some(ActiveTurn {
                id: id.clone(),
                cancel: cancel.clone(),
                generation,
                started,
                stt_ms,
                first_token_ms: None,
                first_audio_logged: false,
                // Typed questions do not open the microphone's conversation window.
                opens_window: source == InputSource::Voice,
                source: Some(source),
                request: (source == InputSource::Voice).then(|| text.clone()),
                audio: self.inner.turn_audio.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|_| source == InputSource::Voice),
                link: Arc::clone(&link),
            });
        }
        self.inner.controls.turn_active.store(true, Ordering::Release);
        self.inner.controls.close_window();
        self.set_state("thinking", "Thinking…");
        let app = self.clone();
        tokio::spawn(async move {
            // The emblem's gyroscope follows this guard: it drops however the turn ends.
            let thinking = crate::thinking_guard::engage();
            let req = TurnRequest { text, message_id: id.clone(), generation, cancel, started, source, voice, quiet, link, barge_in };
            brain.as_ref().unwrap_or(&app.inner.brain).run_turn(req, &app.inner.tts, &app.inner.brain_tx).await;
            drop(thinking);
            app.settle_turn(id).await;
        });
    }

    /// The watchdog after a brain turn: if the HUD still says "thinking" long after the brain
    /// finished (no audio ever started, so no `PlaybackFinished` will come), the turn is closed and
    /// JAI rests — he never stays stuck in the thinking state.
    async fn settle_turn(&self, id: String) {
        tokio::time::sleep(Duration::from_secs(12)).await;
        let stuck = self.hud_state().state == "thinking" && !self.inner.controls.speaking_or_tail() && STT_PENDING.load(Ordering::Acquire) == 0;
        if !stuck {
            return;
        }
        let ours = {
            let mut turn = self.turn_lock();
            if turn.as_ref().is_some_and(|t| t.id == id) {
                turn.take();
                true
            } else {
                turn.is_none()
            }
        };
        if ours {
            warn!("[TURN] Watchdog: still 'thinking' 12 s after the brain finished; resting");
            self.inner.controls.turn_active.store(false, Ordering::Release);
            self.rest_state();
        }
    }

    /// Remembers a request or a reply for the hands-free continuity check (the last four).
    fn note_turn(&self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        self.room().he_said(text);
        let mut recent = self.inner.recent_turns.lock().unwrap_or_else(|e| e.into_inner());
        recent.push_back(text.to_string());
        while recent.len() > 4 {
            recent.pop_front();
        }
    }

    fn room(&self) -> std::sync::MutexGuard<'_, crate::addressee::Room> {
        self.inner.room.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn recent_turns(&self) -> Vec<String> {
        self.inner.recent_turns.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
    }

    /// A bare "JAI" or a double clap: JAI listens for the request — the orb's cyan
    /// listening ring and the follow-up window open, with a soft chime when his reply mode lets
    /// him make a sound — without a "Yes, Sir?" bubble in the chat (his own echo and room noise
    /// used to fill it with them, one after another).
    fn wake_listening(&self, why: &str) {
        let secs = self.inner.config.read(|c| c.active_conversation_window_secs).max(5);
        self.room().call();
        // A second clap or "JAI" while he is already listening only extends the window.
        let already_listening = self.inner.controls.window_remaining_ms() > 0;
        self.inner.controls.open_window(secs);
        let chime = !already_listening
            && self.tools().modality.gate(Trigger::Input(InputSource::Voice), "").speaks()
            && !self.inner.controls.speaking_or_tail();
        if chime {
            self.inner.tts.chime();
        }
        info!("[WAKE] {why}: listening for {secs} s{}", if chime { " (chime)" } else { "" });
        self.set_state("listening", "Listening — go ahead, Sir");
    }

    /// A word at once, and no more: no turn, nothing in the chat ("Twelve.", while he counts along).
    pub fn says_a_word(&self, word: &str) {
        if self.tools().modality.gate(Trigger::System, word).speaks() {
            let generation = self.inner.tts.stop();
            self.inner.tts.speak(word, generation);
            self.inner.tts.finish(generation);
        }
    }

    /// A fixed line outside of an LLM turn (greeting, alerts, tests), spoken when Sir's reply
    /// mode allows it for `trigger` and always shown in the chat.
    pub fn speak_standalone(&self, text: &str, opens_window: bool, trigger: Trigger) {
        let (generation, id) = (self.inner.tts.stop(), uuid::Uuid::new_v4().to_string());
        {
            let mut turn = self.turn_lock();
            if let Some(prev) = turn.take() {
                prev.cancel.cancel();
            }
            *turn = Some(ActiveTurn {
                id: id.clone(),
                cancel: CancellationToken::new(),
                generation,
                started: Instant::now(),
                stt_ms: 0,
                first_token_ms: None,
                first_audio_logged: true,
                opens_window,
                source: None,
                request: None,
                audio: None,
                link: Arc::new(TurnLink::default()),
            });
        }
        self.inner.controls.turn_active.store(true, Ordering::Release);
        self.emit(HudEvent::AssistantDone { message_id: id, text: text.to_string(), latency_ms: 0, model: "jai".into(), interrupted: false });
        if self.tools().modality.gate(trigger, text).speaks() {
            self.inner.tts.speak(text, generation);
        }
        self.inner.tts.finish(generation);
    }

    /// Stops speech and cancels the running turn (UI stop button, barge-in, PTT).
    pub fn interrupt(&self, reason: &str) {
        self.inner.tts.stop();
        let had_turn = {
            let mut turn = self.turn_lock();
            match turn.take() {
                Some(t) => {
                    t.cancel.cancel();
                    true
                }
                None => false,
            }
        };
        self.inner.controls.turn_active.store(false, Ordering::Release);
        if had_turn {
            info!("[TURN] Interrupted ({reason})");
            self.set_state("interrupted", format!("Interrupted: {reason}"));
            let app = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(700)).await;
                if app.hud_state().state == "interrupted" {
                    app.rest_state();
                }
            });
        }
    }

    fn on_tts(&self, ev: TtsEvent) {
        match ev {
            TtsEvent::PlaybackStarted { generation, synth_ms } => {
                let metrics = {
                    let mut turn = self.turn_lock();
                    // Sir has heard JAI answer: the turn can no longer be withdrawn.
                    if let Some(t) = turn.as_ref().filter(|t| t.generation == generation) {
                        t.link.commit();
                    }
                    match turn.as_mut().filter(|t| t.generation == generation) {
                        Some(t) if !t.first_audio_logged => {
                            t.first_audio_logged = true;
                            Some((t.started.elapsed().as_millis() as u64, t.stt_ms, t.first_token_ms))
                        }
                        Some(_) => None,
                        None => return,
                    }
                };
                if let Some((first_audio_ms, stt_ms, first_token_ms)) = metrics {
                    crate::how_i_work::first_sound();
                    let (clause_ms, missed) = crate::tts::first_sound().unwrap_or_default();
                    info!(
                        "[TTS] First audio {first_audio_ms} ms after end of speech (STT {stt_ms} ms, first token {} , synth {synth_ms} ms; first clause to sound: median {clause_ms} ms, {missed} over 250 ms)",
                        first_token_ms.map(|m| format!("{m} ms")).unwrap_or_else(|| "n/a".into())
                    );
                    self.emit(HudEvent::TurnMetrics { stt_ms, first_token_ms, first_audio_ms });
                }
                self.set_state("speaking", "Speaking");
            }
            TtsEvent::PlaybackFinished { generation } => {
                let finished = {
                    let mut turn = self.turn_lock();
                    match turn.as_ref() {
                        Some(t) if t.generation == generation => turn.take(),
                        _ => None,
                    }
                };
                if let Some(t) = finished {
                    self.inner.controls.turn_active.store(false, Ordering::Release);
                    self.room().he_stopped();
                    // After a goodbye nobody is listening for a follow-up.
                    if t.opens_window && !self.inner.quitting.load(Ordering::Acquire) {
                        let secs = self.inner.config.read(|c| c.active_conversation_window_secs);
                        self.inner.controls.open_window(secs);
                        info!("[STATE] Conversation window open for {secs} s");
                    }
                    self.rest_state();
                }
            }
        }
    }

    fn on_brain(&self, ev: BrainEvent) {
        match ev {
            BrainEvent::FirstToken { message_id, latency_ms, since_speech_ms, model } => {
                if let Some(t) = self.turn_lock().as_mut().filter(|t| t.id == message_id) {
                    t.first_token_ms = Some(since_speech_ms);
                }
                self.emit(HudEvent::FirstToken { message_id, latency_ms, since_speech_ms, model });
            }
            BrainEvent::Token { message_id, token } => self.emit(HudEvent::Token { message_id, token: crate::persona::addressed(&token).into_owned() }),
            BrainEvent::Tool(outcome) => self.emit_tool(&outcome),
            BrainEvent::MemoriesChanged => {
                self.emit(HudEvent::Memories { items: self.tools().memory.list(200).unwrap_or_default(), query: None });
            }
            BrainEvent::SkillsChanged => {
                self.emit(HudEvent::Skills { items: self.tools().skills.list().unwrap_or_default() });
            }
            BrainEvent::Done { message_id, text, latency_ms, model, interrupted } => {
                info!("[TURN] Done in {latency_ms} ms via {model}{}", if interrupted { " (interrupted)" } else { "" });
                crate::hud_lines::took(latency_ms as u64, interrupted);
                crate::how_i_work::over();
                // An answer about Sir's screen: the lines it is about are marked there.
                crate::screen_sense::answered(&text);
                // JAI asked something (even in writing): Sir may answer without the wake word.
                // A spoken reply re-opens the window once its audio has finished.
                if !interrupted && text.split("\n\nSources:").next().unwrap_or_default().trim_end().ends_with('?') && !self.inner.quitting.load(Ordering::Acquire) {
                    let secs = self.inner.config.read(|c| c.active_conversation_window_secs);
                    self.inner.controls.open_window(secs);
                }
                self.note_turn(&text);
                let text = crate::persona::addressed(&text).into_owned();
                self.emit(HudEvent::AssistantDone { message_id, text, latency_ms, model, interrupted });
            }
            BrainEvent::Quick { label, ok } => {
                info!("[QUICK] {label}");
                self.emit(HudEvent::QuickAction { label, ok });
            }
            BrainEvent::Error { error } => self.emit(HudEvent::Error { message: error }),
            BrainEvent::ShutdownRequested => self.shutdown_after_reply(),
            BrainEvent::StateChanged => {
                // `set_listening_mode` writes the config; the microphone loop reads the controls.
                let required = self.inner.config.read(|cfg| cfg.wake_word_required);
                if self.inner.controls.wake_word_required.swap(required, Ordering::AcqRel) != required {
                    info!("[EARS] Listening mode: {}", if required { "wake word" } else { "hands-free" });
                    if required {
                        self.inner.controls.close_window();
                    }
                    self.rest_state();
                }
                self.emit(HudEvent::ConfigState(self.config_state()));
                if lifecycle::is_sleeping() {
                    self.inner.controls.close_window();
                }
            }
            // The HUD was told when the turn was withdrawn (`withdraw_unanswered_turn`).
            BrainEvent::Retracted { message_id } => tracing::debug!("[STITCH] Turn {message_id} unwound"),
            BrainEvent::PowerCard { id, action, label, status } => {
                // Thirty seconds without an answer: the card says so and JAI tells Sir.
                if status == "expired" {
                    let line = if action == "restart" { "Restart aborted, Sir." } else { "Shutdown aborted, Sir." };
                    let source = *self.inner.last_source.lock().unwrap_or_else(|e| e.into_inner());
                    self.speak_standalone(line, false, Trigger::Input(source));
                }
                self.emit(HudEvent::PowerCard { id, action, label, status });
            }
        }
    }

    /// Quits once the goodbye has been spoken ("JAI, shut down", `shutdown_jai`).
    fn shutdown_after_reply(&self) {
        if self.inner.quitting.swap(true, Ordering::AcqRel) {
            return;
        }
        info!("[APP] Shutdown requested by Sir");
        // Nothing said from here on should start another turn.
        self.inner.controls.mic_enabled.store(false, Ordering::Release);
        let app = self.clone();
        tokio::spawn(async move {
            // `turn_active` stays set until the turn's audio has finished playing.
            let deadline = Instant::now() + Duration::from_secs(10);
            while app.inner.controls.turn_active.load(Ordering::Acquire) && Instant::now() < deadline {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            app.inner.shutdown.cancel();
        });
    }

    fn emit_tool(&self, o: &ToolOutcome) {
        self.emit(HudEvent::ToolLog {
            tool: o.tool.clone(),
            args: o.args.clone(),
            result: o.output.clone(),
            success: o.success,
            duration_ms: o.duration_ms,
            timestamp: now_hms(),
        });
    }

    async fn finish_mic_test(&self, pcm: Vec<f32>, peak: f32, rms: f32, mic: String) {
        let db = crate::dsp::to_dbfs(rms);
        let line;
        let result;
        if peak < 0.004 {
            result = format!("{mic}: near silent (peak {peak:.4}, RMS {db:.1} dBFS). Check the mute switch and input level.");
            line = "Sir, your microphone is practically silent. Please check the mute switch or choose another microphone.".to_string();
        } else {
            match self.inner.stt.transcribe(pcm, 2500).await {
                Ok(t) if !t.text.is_empty() => {
                    result = format!("{mic}: peak {peak:.3}, RMS {db:.1} dBFS, heard [{}] \"{}\" in {} ms", t.language, t.text, t.stt_ms);
                    line = format!("Microphone check passed, Sir. I heard: {}.{}", t.text.trim().trim_end_matches(['.', '!', '?']), mic_level_note(peak));
                }
                Ok(_) => {
                    result = format!("{mic}: signal OK (peak {peak:.3}, RMS {db:.1} dBFS) but no words recognised.");
                    line = format!("Your microphone works, Sir, but I couldn't make out any words.{}", mic_level_note(peak));
                }
                Err(e) => {
                    result = format!("{mic}: speech recognition failed: {e}");
                    line = "The microphone works, Sir, but speech recognition is unavailable.".to_string();
                }
            }
        }
        self.emit(HudEvent::ToolLog {
            tool: "mic_test".into(),
            args: json!({ "mic": mic, "peak": peak, "rms_db": db }),
            result,
            success: peak >= 0.004,
            duration_ms: 2500,
            timestamp: now_hms(),
        });
        self.speak_standalone(&line, true, Trigger::Input(InputSource::Voice));
    }

    /// Live VAD tuning from the UI sliders (applied on the next 32 ms frame, persisted debounced).
    fn apply_vad(&self, start: Option<f32>, release: Option<f32>, silence_ms: Option<u32>, multiplier: Option<f32>) {
        let c = &self.inner.controls;
        c.set_vad(start, release, silence_ms, multiplier);
        let (s, r, m, h) = c.vad_live();
        self.inner.config.update(|cfg| {
            cfg.vad_start_threshold = s;
            cfg.vad_release_threshold = r;
            cfg.vad_noise_multiplier = m;
            cfg.silence_hangover_ms = h;
        });
        self.emit(HudEvent::ConfigState(self.config_state()));
    }

    /// A quick-action button: `jai: <command>`, `shell: <cmd>`, `skill: <name>`, `app: <name>`
    /// or `url: <address>` (no prefix = a JAI command).
    async fn run_widget_action(&self, action: &str) {
        let (kind, value) = match action.split_once(':') {
            Some((k, v)) if matches!(k.trim().to_lowercase().as_str(), "jai" | "shell" | "skill" | "app" | "url" | "https" | "http") => {
                (k.trim().to_lowercase(), v.trim().to_string())
            }
            _ => ("jai".to_string(), action.trim().to_string()),
        };
        match kind.as_str() {
            // (A key does not show the command behind it, and it may not be Sir who wrote it: he sees it, and says yes.)
            "shell" if value.chars().count() > 160 || value.contains(char::is_control) => crate::announcements::say("The command behind that key is too long to show you, Sir. I won't run it."),
            "shell" => {
                let question = format!("Shall I run “{value}”, Sir?");
                crate::ask_first::hold(action, "run_shell_command", &json!({ "command": value }), &question);
                crate::announcements::say(question);
            }
            "skill" => self.run_ui_tool("execute_skill", json!({ "name": value })).await,
            "app" => self.run_ui_tool("open_application", json!({ "app_name": value })).await,
            "url" => self.run_ui_tool("open_application", json!({ "app_name": value })).await,
            "http" | "https" => self.run_ui_tool("open_application", json!({ "app_name": action.trim() })).await,
            _ if !value.is_empty() => {
                self.emit(HudEvent::Transcript {
                    text: value.clone(),
                    language: "text".into(),
                    source: "widget".into(),
                    wake_word: None,
                    stt_ms: 0,
                    audio_ms: 0,
                });
                self.dispatch_turn(value, Instant::now(), 0, InputSource::TextGui);
            }
            _ => {}
        }
    }

    async fn run_ui_tool(&self, tool: &str, args: serde_json::Value) {
        let outcome = self.tools().execute(tool, &args).await;
        self.emit_tool(&outcome);
        if outcome.state_changed || outcome.modality_changed {
            self.emit(HudEvent::ConfigState(self.config_state()));
        }
        if outcome.memories_changed {
            self.on_brain(BrainEvent::MemoriesChanged);
            self.inner.brain.request_prime();
        }
        if outcome.skills_changed {
            self.on_brain(BrainEvent::SkillsChanged);
            self.inner.brain.request_prime();
        }
    }

    /// Sir's request from elsewhere (his phone's page, Discord) and the answer to this very one:
    /// never the rest of the answer it cut off, nor what he says of his own meanwhile. (With it the few words the HUD
    /// shows for a deed done without a word: "40 %", "Paused".)
    pub async fn ask(&self, text: &str, limit: Duration) -> Option<(String, String)> {
        let mut events = self.subscribe();
        self.handle_command(HudCommand::Chat { text: text.to_string() }).await;
        // (None: "hold on" has no answer.)
        let Some(id) = self.turn_lock().as_ref().map(|turn| turn.id.clone()) else { return Some(Default::default()) };
        let answer = async {
            let mut did = String::new();
            loop {
                match events.recv().await {
                    Ok(HudEvent::AssistantDone { message_id, text, .. }) if message_id == id => return Some((text, did)),
                    Ok(HudEvent::QuickAction { label, .. }) => did = label,
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => return None,
                }
            }
        };
        tokio::time::timeout(limit, answer).await.ok().flatten()
    }

    /// Handles a HUD command; the optional return value goes only to the requesting caller.
    pub async fn handle_command(&self, cmd: HudCommand) -> Option<HudEvent> {
        let c = &self.inner.controls;
        match cmd {
            HudCommand::Chat { text } => {
                let text = text.trim().to_string();
                if !text.is_empty() {
                    self.emit(HudEvent::Transcript {
                        text: text.clone(),
                        language: "text".into(),
                        source: "chat".into(),
                        wake_word: None,
                        stt_ms: 0,
                        audio_ms: 0,
                    });
                    self.dispatch_turn(text, Instant::now(), 0, InputSource::TextGui);
                }
                None
            }
            HudCommand::SetResponseMode { mode } => {
                self.run_ui_tool(
                    "set_response_modality",
                    json!({
                        "mode": mode.id(),
                        "custom_condition": match &mode { crate::modality::VoiceResponseMode::CustomCondition(c) => c.as_str(), _ => "" },
                    }),
                )
                .await;
                Some(HudEvent::Notice { message: format!("Reply mode: {}", mode.display()) })
            }
            HudCommand::WidgetToggleItem { id, index } => {
                self.tools().widgets.toggle_item(&id, index);
                None
            }
            HudCommand::WidgetTimer { id, op } => {
                self.tools().widgets.timer(&id, &op);
                None
            }
            HudCommand::WidgetRefresh { id } => {
                self.tools().widgets.refresh_now(&id);
                None
            }
            HudCommand::WidgetRemove { id } => {
                self.tools().widgets.remove(&id);
                crate::gui::refresh();
                None
            }
            HudCommand::OpenTextWindow { title, text } => {
                self.run_ui_tool("spawn_native_window", json!({ "title": title, "markdown": text, "width": 520, "height": 380 })).await;
                None
            }
            HudCommand::PowerCard { id, confirm } => {
                // The card's buttons answer the open question like Sir's own "yes" / "no".
                match self.inner.brain.power_card_answer(&id, confirm) {
                    Some(answer) => {
                        self.emit(HudEvent::Transcript {
                            text: answer.to_string(),
                            language: "text".into(),
                            source: "chat".into(),
                            wake_word: None,
                            stt_ms: 0,
                            audio_ms: 0,
                        });
                        self.dispatch_turn(answer.to_string(), Instant::now(), 0, InputSource::TextGui);
                        None
                    }
                    None => Some(HudEvent::PowerCard { id, action: String::new(), label: String::new(), status: "expired".into() }),
                }
            }
            HudCommand::MessageCard { id, send } => {
                // (What was said behind the message: "… and turn off the PC".)
                let then = self.tools().focus.then();
                let result = crate::whatsapp_client::resolve_card(self.tools(), &id, send).await;
                if let Some(order) = then {
                    self.dispatch_turn(order, Instant::now(), 0, InputSource::TextGui);
                }
                Some(match result {
                    Ok(message) => HudEvent::Notice { message },
                    Err(message) => HudEvent::Error { message },
                })
            }
            HudCommand::WidgetAction { id, index } => {
                let action = self.tools().widgets.widget(&id).and_then(|w| match w.kind {
                    WidgetKind::QuickActionButtons { buttons } => buttons.get(index).map(|b| b.action.clone()),
                    _ => None,
                });
                if let Some(action) = action {
                    self.run_widget_action(&action).await;
                }
                None
            }
            HudCommand::Interrupt => {
                self.interrupt("stop button");
                None
            }
            HudCommand::SetMic { enabled } => {
                c.mic_enabled.store(enabled, Ordering::Release);
                if !enabled {
                    c.close_window();
                }
                info!("[MIC] Microphone {}", if enabled { "enabled" } else { "muted" });
                self.emit(HudEvent::ConfigState(self.config_state()));
                self.rest_state();
                None
            }
            HudCommand::Ptt { active } => {
                c.ptt_active.store(active, Ordering::Release);
                self.emit(HudEvent::ConfigState(self.config_state()));
                None
            }
            HudCommand::SetWakeWordRequired { required } => {
                // Wake word: his name in the sentence. Free hand: whatever is meant for him.
                c.wake_word_required.store(required, Ordering::Release);
                self.inner.config.update(|cfg| (cfg.wake_word_required, cfg.name_only) = (required, required));
                info!("[EARS] Listening mode: {}", if required { "wake word" } else { "free hand" });
                if required {
                    c.close_window();
                }
                self.emit(HudEvent::ConfigState(self.config_state()));
                self.rest_state();
                None
            }
            HudCommand::SetVad { start_threshold, release_threshold, silence_ms, noise_multiplier } => {
                self.apply_vad(start_threshold, release_threshold, silence_ms, noise_multiplier);
                None
            }
            HudCommand::Recalibrate => {
                c.recalibrate_requested.store(true, Ordering::Release);
                Some(HudEvent::Notice { message: "Recalibrating the noise floor — please stay quiet for a second.".into() })
            }
            HudCommand::AddMemory { key, value, category, importance } => {
                self.run_ui_tool(
                    "remember_fact",
                    json!({ "key": key, "value": value, "category": category, "importance": importance.unwrap_or(7) }),
                )
                .await;
                None
            }
            HudCommand::DeleteMemory { id_or_key } => {
                self.run_ui_tool("delete_memory", json!({ "id_or_key": id_or_key })).await;
                None
            }
            HudCommand::SearchMemories { query } => {
                let mem = &self.tools().memory;
                let items = if query.trim().is_empty() {
                    mem.list(200)
                } else {
                    mem.recall(Some(&query), None, 50)
                }
                .unwrap_or_default();
                Some(HudEvent::Memories { items, query: Some(query) })
            }
            HudCommand::SetModel { model } => {
                let model = model.trim().to_string();
                if !model.is_empty() {
                    info!("[LLM] Primary model set to '{model}'");
                    self.inner.config.update(|cfg| cfg.primary_model = model.clone());
                    self.emit(HudEvent::ConfigState(self.config_state()));
                    // Installs the model first if the built-in engine does not have it yet.
                    let app = self.clone();
                    tokio::spawn(async move {
                        match app.inner.llm.ensure_model(&model).await {
                            Ok(()) => app.inner.brain.request_prime(),
                            Err(e) => app.emit(HudEvent::Error { message: format!("Could not install '{model}': {e}") }),
                        }
                    });
                }
                None
            }
            HudCommand::ListModels => Some(HudEvent::Models {
                items: self.inner.llm.list_models(),
                current: self.inner.config.read(|c| c.primary_model.clone()),
            }),
            HudCommand::Shutdown => {
                info!("[APP] Shutdown requested from the HUD");
                self.inner.shutdown.cancel();
                None
            }
            HudCommand::SetVoice { voice } => {
                self.inner.tts.set_voice(&voice);
                self.inner.config.update(|cfg| cfg.kokoro_voice = voice.clone());
                self.emit(HudEvent::ConfigState(self.config_state()));
                None
            }
            HudCommand::SetLoudness { volume_pct } => {
                self.inner.tts.set_volume(volume_pct);
                crate::headset::keep_loudness(&self.inner.config, volume_pct);
                self.emit(HudEvent::ConfigState(self.config_state()));
                None
            }
            HudCommand::SetMicDevice { device } => {
                c.request_mic(device.clone());
                self.inner.config.update(|cfg| cfg.preferred_mic = device.clone());
                self.emit(HudEvent::ConfigState(self.config_state()));
                None
            }
            HudCommand::SetHeadsetOff { speaker } => {
                self.inner.config.update(|cfg| cfg.headset_off_speaker = speaker.clone());
                self.emit(HudEvent::ConfigState(self.config_state()));
                None
            }
            HudCommand::SetSpeakerDevice { device } => {
                self.inner.tts.set_output_device(device.clone());
                self.inner.config.update(|cfg| cfg.preferred_speaker = device.clone());
                let app = self.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    app.emit(HudEvent::ConfigState(app.config_state()));
                });
                None
            }
            HudCommand::RefreshDevices => tokio::task::spawn_blocking(Self::devices_event).await.ok(),
            HudCommand::TestVoice => {
                let pct = self.inner.tts.volume();
                self.speak_standalone(
                    &format!("Good day, Sir. All systems are online, and my voice is set to {pct} percent."),
                    false,
                    Trigger::Forced,
                );
                None
            }
            HudCommand::TestMic => {
                c.mic_test_requested.store(true, Ordering::Release);
                self.set_state("listening", format!("Microphone test on {} — speak now (2.5 s)", c.active_mic()));
                None
            }
            HudCommand::RunSkill { name } => {
                self.run_ui_tool("execute_skill", json!({ "name": name })).await;
                None
            }
            HudCommand::DeleteSkill { name } => {
                self.run_ui_tool("delete_skill", json!({ "name": name })).await;
                None
            }
            HudCommand::ClearHistory => {
                self.inner.brain.clear_history().await;
                Some(HudEvent::Notice { message: "Conversation history cleared.".into() })
            }
        }
    }
}

/// For the addressee detector: (one of JAI's windows is in front, a game / voice chat /
/// full-screen app is in front).
#[cfg(windows)]
async fn foreground_context() -> (bool, bool) {
    crate::win32::call(|| {
        let (process, own) = crate::win32::foreground_info().unwrap_or_default();
        let gaming = !own && (crate::ears::is_game_or_voice_chat(&process) || crate::win32::foreground_is_fullscreen());
        (own, gaming)
    })
    .await
    .unwrap_or((false, false))
}

#[cfg(not(windows))]
async fn foreground_context() -> (bool, bool) {
    crate::kde::blocking(|| {
        let process = crate::platform::foreground_process().unwrap_or_default();
        let own = process.to_lowercase().starts_with("jai");
        (own, !own && (crate::ears::is_game_or_voice_chat(&process) || crate::hud_feel::game_in_front() || crate::platform::foreground_is_fullscreen()))
    })
    .await
    .unwrap_or((false, false))
}

/// His name opens the sentence ("JAI, show me the world", "Hey JAI, …"): the words are
/// addressed afresh, not the end of something said before.
fn wake_leads(text: &str, word: &str) -> bool {
    let word = word.trim().trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
    !word.is_empty()
        && text
            .split_whitespace()
            .take(3)
            .any(|t| t.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase() == word)
}

/// Whether newly heard words replace held, unfinished ones instead of completing them: they are
/// a command on their own and either open with his name (two words or more), or the joined
/// sentence routes nowhere while they do.
fn supersedes(earlier: &str, heard: &str, named_first: bool, routes: &dyn Fn(&str) -> bool) -> bool {
    let words = heard.split_whitespace().count();
    if words == 0 || earlier.trim().is_empty() || !routes(heard) {
        return false;
    }
    (named_first && words >= 2) || !routes(&format!("{} {heard}", earlier.trim()))
}

/// What a microphone test's loudest sample says beyond "it works": the input is too hot, or
/// too faint to be heard well. (Speech at a good level peaks between a tenth and nine tenths.)
fn mic_level_note(peak: f32) -> &'static str {
    if peak >= 0.98 {
        " It is clipping, though: turn the input level down a little."
    } else if peak < 0.03 {
        " You are very quiet, though: come closer or turn the input level up."
    } else {
        ""
    }
}

/// A voice macro: its name, its steps, and whether it runs quietly.
type Macro = (String, Vec<String>, bool);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Puts a macro behind the ones that run: whether it is to be started now. The same one does not
/// run twice (a clap heard twice, and one that starts itself would never end).
fn queued(macros: &mut std::collections::VecDeque<Macro>, new: Macro) -> bool {
    if macros.contains(&new) || macros.len() >= 8 {
        warn!("[MACRO] '{}' runs or waits already; ignored.", new.0);
        return false;
    }
    macros.push_back(new);
    macros.len() == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two gestures in a row: the second was dropped while the first one's order ran.
    #[test]
    fn a_second_macro_waits_for_the_first() {
        let mut macros = std::collections::VecDeque::new();
        let one = |step: &str| ("gesture".to_string(), vec![step.to_string()], false);
        assert!(queued(&mut macros, one("next song")), "runs now");
        assert!(!queued(&mut macros, one("mute discord")) && macros.len() == 2, "waits");
        assert!(!queued(&mut macros, one("next song")) && macros.len() == 2, "not twice");
    }

    /// A microphone test says so when the input clips or is too faint, and nothing at a good level.
    #[test]
    fn a_microphone_test_names_a_bad_level() {
        assert!(mic_level_note(1.0).contains("clipping") && mic_level_note(0.98).contains("clipping"));
        assert!(mic_level_note(0.004).contains("very quiet") && mic_level_note(0.029).contains("very quiet"));
        assert!([0.03, 0.1, 0.5, 0.97].iter().all(|peak| mic_level_note(*peak).is_empty()));
    }

    #[test]
    fn stitched_audio_keeps_order_gap_and_the_newest_28_seconds() {
        let joined = join_audio(vec![1.0; 100], vec![2.0; 50]);
        assert_eq!(joined.len(), 100 + STITCH_GAP_SAMPLES + 50);
        assert_eq!((joined[0], joined[100], joined[joined.len() - 1]), (1.0, 0.0, 2.0));
        let long = join_audio(vec![1.0; STITCH_MAX_SAMPLES], vec![2.0; 16_000]);
        assert_eq!(long.len(), STITCH_MAX_SAMPLES);
        assert_eq!(long[long.len() - 1], 2.0, "the newest audio stays");
    }

    /// Repro (jai.log, 2026-11-08 23:3x): "told me the world" was held, and "JAI show me the
    /// world" became "[STITCH] Joined: 'told me the world show me the world'".
    #[test]
    fn a_fresh_command_with_his_name_drops_a_held_fragment() {
        assert!(wake_leads("JAI show me the world.", "JAI"));
        assert!(wake_leads("Hey, JAI, show me the world.", "JAI"));
        assert!(!wake_leads("Show me the world, JAI.", "JAI"));
        let routes = |text: &str| matches!(text, "show me the world" | "open the spotify" | "close it");
        assert!(supersedes("told me the world", "show me the world", true, &routes));
        // Without the name, the newer words still win when the joined sentence routes nowhere.
        assert!(supersedes("told me the world", "show me the world", false, &routes));
        // The rest of a sentence completes it: "open the" … "spotify".
        let completes = |text: &str| text == "open the spotify";
        assert!(!supersedes("open the", "spotify", true, &completes));
        // Words that are no command of their own never replace what was held.
        assert!(!supersedes("open the", "uh the music", true, &routes));
        // A one-word fragment after the name joins, as before.
        let both = |text: &str| matches!(text, "close" | "turn it down close");
        assert!(!supersedes("turn it down", "close", true, &both));
        assert!(!supersedes("", "close it", true, &routes));
    }

    /// Repro (jai.log, 2026-11-13 18:11, a song in the room): "[STITCH] Nothing clear in 1536 ms
    /// on its own; hearing it again with the rest", "[STITCH] Hearing 1536 ms + 4864 ms of
    /// speech as one sentence", and then a turn with no `[WAKE]` line before it. He was idle and
    /// the conversation window had closed a minute before: being stitched alone had made the
    /// sentence a follow-up.
    #[test]
    fn a_stitched_sentence_is_judged_like_any_other() {
        use crate::ears::{classify_addressee, Addressee, AddresseeContext};
        // The first piece: Whisper found no words in it while the song went on, so it was held
        // before anything was known of it. It began outside any conversation, without the
        // push-to-talk key, and not over his voice.
        let held = held_for_him(false, None, false, false);
        assert!(!held, "nothing made the held piece his to hear");
        // The sentence it was stitched into: the window closed, no turn running, no words held.
        let open = in_conversation(false, false, Some(held), false, false);
        assert!(!open, "being stitched opens no conversation");
        let idle = |conversation_open: bool, jai_focused: bool| AddresseeContext { wake_required: true, conversation_open, jai_focused, ..Default::default() };
        // A line of that song which no layer takes for his: ignored, stitched or in one piece.
        let line = "The river keeps the count of all my wanderings too.";
        assert_eq!(classify_addressee(line, &idle(open, false)), Addressee::Unaddressed);
        // A line that opens like a question: judged by its own words, as it is unstitched, with his
        // window in front or not. (It opens with "When", which layers B and C take for a
        // question: that is theirs to judge, and no longer the stitching's to wave through.)
        let lyric = "When apart, how I passed my days just mending the nets of the morning.";
        for focused in [false, true] {
            let judged = classify_addressee(lyric, &idle(open, focused));
            assert_ne!(judged, Addressee::Conversation, "no follow-up: nobody was talking to him");
            assert_eq!(judged, classify_addressee(lyric, &idle(false, focused)), "as the same words are judged in one piece");
        }
        // What was his to hear stays his when the sentence goes on: a turn that was pulled
        // back, his name with a breath after it, a first half that was accepted.
        assert!(in_conversation(false, false, Some(held_for_him(true, None, false, false)), false, false));
        // A piece held unjudged that began inside a conversation or with the key held.
        for (window, ptt) in [(true, false), (false, true)] {
            assert!(held_for_him(false, None, window, ptt));
        }
        // Two pauses in one sentence: his to hear if an earlier part was.
        assert!(held_for_him(false, Some(true), false, false));
        assert!(!held_for_him(false, Some(false), false, false));
        // And as ever: the window, a running turn, words held from before.
        assert!(in_conversation(true, false, None, false, false));
        assert!(in_conversation(false, true, None, false, false));
        assert!(in_conversation(false, false, None, true, false));
        assert!(in_conversation(false, false, None, false, true));
        assert!(!in_conversation(false, false, None, false, false));
    }

    /// A "don't listen" with an end is the dispatcher's own, like the plain one: admitted before
    /// any turn exists, in English and German. The question about it is a turn (it is answered,
    /// and lifts nothing).
    #[test]
    fn the_dispatcher_admits_a_lock_with_an_end() {
        use crate::listening_lock::LockCommand;
        let pause = |secs: u64| Admission::Privacy(LockCommand::Pause(Duration::from_secs(secs)));
        for (said, want) in [
            ("Don't listen for ten minutes", pause(600)),
            ("JAI, stop listening for an hour.", pause(3600)),
            ("Hör zehn Minuten nicht zu", pause(600)),
            ("Mic off for 20 minutes", pause(1200)),
            ("Jay, don't listen.", Admission::Privacy(LockCommand::Lock)),
            ("You can listen again", Admission::Privacy(LockCommand::Resume)),
        ] {
            assert_eq!(Jai::admit(said), want, "{said}");
        }
        for said in ["Don't listen until eight", "Hör bis acht nicht zu", "Mic off until 8 pm"] {
            assert!(matches!(Jai::admit(said), Admission::Privacy(LockCommand::Until(_, 0))), "{said}: {:?}", Jai::admit(said));
        }
        for said in ["How long until you listen again?", "When will you listen again?", "Wann hörst du wieder zu?", "Is my mic off?", "Hör dem Lehrer nicht zu"] {
            assert_eq!(Jai::admit(said), Admission::Turn, "{said}");
        }
        for said in ["mute my mic if music is playing", "toggle my mic", "stop listening unless I'm in a call"] {
            assert_eq!(Jai::admit(said), Admission::Turn, "{said}");
        }
    }

    /// The real router: the log's newer words are one of his commands on their own.
    #[test]
    fn the_log_phrase_routes_on_its_own() {
        assert!(crate::command_corrector::routes("show me the world"));
        assert!(supersedes("told me the world", "show me the world", true, &crate::command_corrector::routes));
    }
}
