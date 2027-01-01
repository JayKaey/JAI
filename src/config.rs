//! Persistent configuration (`jai_config.json`).
//!
//! * Every field has a default (`#[serde(default)]`), so older or partial files load cleanly.
//! * `config_version` drives one-time migrations of tuned parameters (VAD timings etc.)
//!   while user preferences (devices, voice, model, loudness) are preserved.
//! * Writes are atomic (temp file + rename) and debounced so live UI sliders don't thrash the disk.

use crate::interface::InterfaceSettings;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;
use tracing::{error, info, warn};

pub const CONFIG_FILE: &str = "jai_config.json";
/// Bump whenever tuned defaults change and old persisted values must be migrated.
pub const CONFIG_VERSION: u32 = 35;

/// His name as the settings list it (`wake::WakeWordMatcher` knows how it is misheard and spelt;
/// further names may be added here).
pub const DEFAULT_WAKE_WORDS: &[&str] = &["jai", "jay"];

/// The language model since v31 (`migrate`): Qwen3.5 2B, a 1.3 GB file that answers on the
/// processor alone. Named by where it is fetched from (`runtime::model_url`).
pub const PRIMARY_MODEL: &str = "unsloth/Qwen3.5-2B-GGUF/Qwen3.5-2B-Q4_K_M.gguf";
/// Its larger sister, for the graphics card while no game runs (`larger_mind`): 2.7 GB.
pub const LARGER_MODEL: &str = "unsloth/Qwen3.5-4B-GGUF/Qwen3.5-4B-Q4_K_M.gguf";
/// The window of each prompt the engine keeps (`runtime::SLOT_*`). His own prompts are a few
/// hundred tokens; what a tool returned and a long conversation take the rest.
pub const NUM_CTX: u32 = 8192;
/// His Workshop's model (`workshop`), for a device with 24 GB or more: Ornith 1.5 35B-A3B in
/// APEX's mixed precision, 13.5 GB, about 3B of its parameters used per token.
pub const WORKSHOP_MODEL: &str = "mudler/Ornith-1.5-35B-A3B-APEX-GGUF/Ornith-1.5-35B-A3B-APEX-I-Mini.gguf";
/// The same model for a device with 15–24 GB (a Raspberry Pi with 16 GB): 10.3 GB.
pub const WORKSHOP_SMALL_MODEL: &str = "bartowski/Ornith-1.5-35B-A3B-GGUF/Ornith-1.5-35B-A3B-IQ2_XXS.gguf";

/// A Qwen3.5 model by its name: its own sampling.
pub fn is_qwen35(model: &str) -> bool {
    let m = model.to_lowercase();
    m.contains("qwen3.5") || m.contains("qwen3_5") || m.contains("qwen35")
}

/// Whisper's initial prompt: the name as Sir says it ("Jay") plus his own short domain words, so
/// "core" stops coming out as "car" / "call" / "for C-O-R-E". Short on purpose (the long v9
/// list made Whisper invent words on quiet audio); `no_context` + `single_segment` keep it from
/// echoing, and `stt::normalize_stt_transcript` / `typos::core_homophones` repair what still
/// slips through. It opens with a greeting as a sentence: a bare list of words made the
/// self-test mishear the name (2026-11-02 A/B, same clips).
pub const WHISPER_DOMAIN_PROMPT: &str = "Hey Jay. Show your core, hide your core, close your core. Orb, HUD, board, blocks, Sonora, Spotify, WebUntis, itslearning.";

/// A value's fingerprint (FNV-1a, 64 bit). The stock values of earlier settings versions are
/// kept as fingerprints: a settings file from before v24 is brought up to date as it always
/// was, and the name he had then is written nowhere.
pub(crate) fn fingerprint(value: &str) -> u64 {
    value.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Earlier default prompts, whitespace collapsed (v12-v17, v18-v23, v18's first build, v9-v10,
/// v4, v5, v6-v8, v22): replaced on migration; a prompt Sir wrote himself stays.
const STOCK_PROMPTS: [u64; 8] = [
    0xf36e_a15a_d215_d828,
    0x1199_73a0_01f5_c968,
    0xfed6_77b4_7bc6_dbe4,
    0xfd42_252b_0eb3_adc3,
    0x179e_290d_0566_afbe,
    0x5fa3_00bd_7bff_9f5e,
    0x5ab7_18fe_bb4b_c004,
    0x4681_af27_8122_e3c4,
];
/// The stock wake words of v1-v23 (lower case).
const STOCK_WAKE_WORDS: [u64; 7] = [0x979e_eefc_7363_6064, 0xa760_0ad3_2f22_bd2a, 0x6dbc_2d77_f26c_4c41, 0xffbe_25f7_baf8_72c5, 0x979e_e7fc_7363_547f, 0xd9cf_874f_5ed7_7792, 0x869e_b459_8016_e517];
/// The stock paths of the memory database and the log (v1-v24), and the film voice's alias
/// (v15-v25).
const STOCK_DB_PATH: u64 = 0xac98_211b_7100_d85e;
const STOCK_LOG_FILE: u64 = 0xec79_b0f6_831d_d6f4;
const STOCK_VOICE_ALIAS: u64 = 0x43cd_6bae_b2a4_ddc1;

/// The v8 voice: replaced by the v9 film voice unless Sir chose another.
const V8_VOICE_BLEND: &str = "bm_george:0.45+bm_fable:0.35+bm_lewis:0.2";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum HardwareProfile {
    /// x86_64 desktop (Windows or Linux), optionally with an NVIDIA GPU.
    #[default]
    #[serde(alias = "DesktopRtx3060Ti")]
    Desktop,
    /// Raspberry Pi 5 class ARM64 edge device.
    #[serde(alias = "EdgePi5AiHat")]
    EdgePi5,
}

impl HardwareProfile {
    pub fn detect() -> Self {
        if let Ok(value) = std::env::var("JAI_PROFILE") {
            let v = value.to_lowercase();
            if v.contains("pi") || v.contains("edge") || v.contains("arm") {
                return Self::EdgePi5;
            }
            if v.contains("desktop") || v.contains("pc") {
                return Self::Desktop;
            }
        }
        if cfg!(feature = "edge-pi5") {
            return Self::EdgePi5;
        }
        if cfg!(any(target_arch = "aarch64", target_arch = "arm")) {
            let model = fs::read_to_string("/proc/device-tree/model").unwrap_or_default();
            if model.to_lowercase().contains("raspberry pi") {
                return Self::EdgePi5;
            }
        }
        Self::Desktop
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Desktop => "Desktop PC",
            Self::EdgePi5 => "Raspberry Pi 5 (edge)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct JaiConfig {
    /// Missing in pre-v4 files, which must therefore read as version 0 to trigger migration.
    #[serde(default = "legacy_config_version")]
    pub config_version: u32,
    pub hardware_profile: HardwareProfile,

    // ---- HUD window -----------------------------------------------------------------------
    /// Show the HUD window at start-up (otherwise JAI starts in the tray).
    pub open_ui_on_start: bool,
    /// Look and layout of the HUD; JAI changes it on request (`configure_interface`).
    pub interface: InterfaceSettings,
    /// Last HUD window placement on the desktop (x, y, width, height in physical pixels).
    pub hud_window: Option<[i32; 4]>,
    pub hud_maximized: bool,
    /// J.A.I.OS: the programs pinned in the [J] menu, by their menu entry's id; empty means
    /// the stock ones (`os_shell::FAVOURITES`). The shell reads them from the settings file.
    pub os_favourites: Vec<String>,

    // ---- LLM ----------------------------------------------------------------------------
    /// The engine shipped with JAI (llama.cpp's server).
    pub llm_runtime_dir: String,
    /// Where the engine's model files are kept.
    pub llm_models_dir: String,
    /// Preferred localhost port of the built-in engine (the next free one is used if taken).
    pub llm_port: u16,
    /// The model: "owner/repository/file.gguf" on Hugging Face (fetched when it is missing), or
    /// the name of a GGUF file in `llm_models_dir`.
    pub primary_model: String,
    /// Tokens of context for each prompt the engine keeps.
    pub num_ctx: u32,
    /// Threads the engine may use; 0 = its own choice (the processor's cores).
    pub num_thread: u32,
    /// A larger model answers from the graphics card while no game and no call runs (`larger_mind`).
    pub larger_mind: bool,
    /// The Workshop's model, named like `primary_model`; empty: the stock one for this device's
    /// memory (`workshop::model_for`).
    pub workshop_model: String,
    /// Minutes without a job after which the Workshop's engine lets its memory go.
    pub workshop_idle_minutes: u32,
    pub temperature: f32,
    pub top_p: f32,
    /// Hard cap on generated tokens per LLM round (spoken replies are short).
    pub max_reply_tokens: i32,
    /// Sliding conversation window, in user turns.
    pub history_turns: usize,
    /// How many of the highest-importance memories ride on every message to the model (the
    /// ones a request touches are found for it besides).
    pub core_memories_in_prompt: usize,
    /// Anti-repetition sampling for spoken/chat replies (JSON one-shots keep plain sampling).
    pub repeat_penalty: f32,
    pub repeat_last_n: i32,
    pub presence_penalty: f32,
    pub frequency_penalty: f32,

    // ---- Voice activity detection (512-sample / 32 ms frames @ 16 kHz) ------------------
    pub vad_start_threshold: f32,
    pub vad_release_threshold: f32,
    /// Speech start also requires RMS > noise_floor * multiplier.
    pub vad_noise_multiplier: f32,
    /// Consecutive voiced frames needed to open an utterance (2 = 64 ms).
    pub vad_start_frames: u32,
    /// Trailing silence that closes a normal sentence (450 ms; the HUD's "silence before
    /// end-of-speech" slider). Utterance stitching and the unfinished-thought wait keep longer
    /// thinking pauses together.
    pub silence_hangover_ms: u32,
    /// Trailing silence after which the words so far go to Whisper for a head start: 220 ms
    /// (160 ms behind a one-word reflex, `reflex_hangover_ms`). The utterance itself only ends
    /// after `short_command_commit_ms` / `silence_hangover_ms`.
    pub short_command_hangover_ms: u32,
    /// Trailing silence that closes a short burst ("stop", "pause", "JAI, next page"): 280 ms,
    /// long enough for the breath between "JAI" and the command.
    pub short_command_commit_ms: u32,
    /// Up to this much voiced audio an utterance counts as a short command burst.
    pub short_command_max_ms: u32,
    /// The head start behind a one-word reflex burst ("mute", "stop", "weiter"): after 160 ms of
    /// silence the word reaches Whisper's small reflex window, while the utterance stays open
    /// until `short_command_commit_ms` in case more follows ("JAI … open Discord").
    pub reflex_hangover_ms: u32,
    /// A reflex burst has at least this much voiced audio …
    pub reflex_min_ms: u32,
    /// … and at most this much.
    pub reflex_max_ms: u32,
    /// Extra wait after a fragment that sounds unfinished ("… und", "open the", < 4 words).
    pub incomplete_thought_wait_ms: u32,
    /// Speech that resumes before JAI has answered is joined onto the previous transcript.
    pub utterance_stitching: bool,
    pub pre_roll_ms: u32,
    /// Utterances with less voiced audio than this are discarded as noise.
    pub min_speech_ms: u32,
    pub max_utterance_secs: u32,
    pub noise_calibration_ms: u32,
    pub barge_in_enabled: bool,
    pub barge_in_min_ms: u32,
    /// Added to the start threshold while JAI is talking (speaker-echo guard).
    pub barge_in_threshold_boost: f32,
    /// After JAI answers (or asks something), Sir may talk on without the wake word.
    pub active_conversation_window_secs: u64,

    // ---- Wake word ----------------------------------------------------------------------
    pub wake_words: Vec<String>,
    pub wake_word_similarity_threshold: f64,
    pub wake_word_required: bool,
    /// The addressee detector: speech meant for JAI is answered without the wake word (an
    /// open conversation, his window in front, a direct command or question), while gamer
    /// chatter over a game or Discord is ignored even in hands-free mode.
    pub addressee_detection: bool,
    /// With the wake word required: only a sentence with his name in it is his ("only answer
    /// when I say your name", Sir, 2026-11-26), not an open conversation, his window in front or
    /// a plain order alone.
    pub name_only: bool,

    // ---- Models -------------------------------------------------------------------------
    pub auto_download_models: bool,
    pub silero_vad_model_path: String,
    pub whisper_model_path: String,
    pub whisper_fallback_model_path: String,
    /// 0 = auto (physical cores).
    pub whisper_threads: i32,
    pub whisper_initial_prompt: String,
    /// Beam-search width (≤ 1 = greedy). 2 recovers mumbled words at a small latency cost.
    pub whisper_beam_size: i32,
    /// Language auto-detection is constrained to these codes. Empty = unconstrained.
    pub whisper_languages: Vec<String>,
    /// Shrink the Whisper encoder window to the utterance length (large CPU speed-up).
    pub whisper_dynamic_audio_ctx: bool,
    /// Smallest encoder window (frames, 50 per second) used with the dynamic window.
    pub whisper_min_audio_ctx: i32,
    /// Omitted = select attention for the device. True and false force a choice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whisper_flash_attn: Option<bool>,
    /// Whisper runs on the graphics card (Vulkan) when there is room, with
    /// `whisper_gpu_model_path`; on the CPU it keeps `whisper_model_path` (`stt::Models`).
    pub whisper_gpu: bool,
    /// The model on the graphics card; missing, the CPU's model is used there too.
    pub whisper_gpu_model_path: String,
    /// The whole process runs above normal priority for the half second a decode lasts
    /// (`platform::urgent`), so a busy CPU does not slow the transcript. Off: Whisper shares
    /// the cores evenly with whatever else runs.
    pub whisper_priority_boost: bool,
    /// One encoder pass per clip: greedy in the last clip's language, the language read from the
    /// same pass, the beam search only for an unsure sentence (`stt::one_pass`). False = the v22
    /// decoding (separate language detection, beam search for every sentence).
    pub whisper_fast_decode: bool,
    /// Words spoken to him that lead nowhere get a second, careful hearing of their clip (the
    /// beam search, a wide window, the names of Sir's applications): `stt::transcribe_carefully`.
    pub whisper_second_hearing: bool,
    /// The last clips of Sir's own orders are kept on this PC (`voice_clips`: his hearing is
    /// tested on them; never sent anywhere). Sir, 2026-11-13: "Keep them".
    pub keep_voice_clips: bool,
    pub kokoro_model_path: String,
    /// `voices.bin` (npz) from the kokoro-onnx v0.19 release; voices are extracted on demand.
    pub kokoro_voices_archive_path: String,
    pub kokoro_voice: String,
    pub kokoro_speed: f32,
    /// The accent of his English: "british" (his own), "american" or "scottish"
    /// (`phonemizer::set_accent`; "speak with an American accent").
    pub voice_accent: String,
    /// How much the voice's pitch movement is flattened around each clause's median (0 = off,
    /// 0.35 = the film voice's level intonation; `fish_zero_shot_tts::flatten_f0`).
    pub voice_f0_flatten: f32,
    /// 0 = auto.
    pub tts_threads: usize,
    /// Run Kokoro on the GPU via DirectML (Windows). Falls back to CPU if unavailable.
    pub tts_gpu: bool,
    /// eSpeak-NG install directory or library path override.
    pub espeak_path: Option<String>,

    // ---- Audio devices & output ---------------------------------------------------------
    /// JAI voice loudness (0-200 %), independent of the system volume.
    pub loudness_pct: u8,
    pub preferred_mic: Option<String>,
    pub preferred_speaker: Option<String>,
    /// Where he is heard while Sir's wireless headset is switched off (`headset`): "all" monitors and speakers, one of them by its name, or
    /// "off" (he stays with the headset).
    pub headset_off_speaker: String,
    /// His loudness there (0-200 %): a monitor's small speakers are no headset.
    pub headset_off_loudness_pct: u8,
    /// The output JAI speaks on while he may talk in Sir's Discord call: a channel that reaches
    /// Discord's microphone (with Wave Link, one in the Chat Mix). None: found once by a silent
    /// probe (`discord_bridge`), then kept here. JAI never changes Wave Link itself.
    pub discord_call_output: Option<String>,
    /// The output whose sound is the call, for listening (None: Discord's own channel or session,
    /// found automatically). Set from the HUD's `DISCORD // AUDIO ROUTING` block.
    pub discord_listen_source: Option<String>,
    /// The Stream Deck bridge's secret (`streamdeck_bridge`; generated on first start).
    pub streamdeck_token: String,
    pub startup_greeting: bool,
    /// What his name stands for, as Sir put it (kept in the settings file, not in the code:
    /// it may hold Sir's own name). Empty: he is J.A.I. and says no more.
    #[serde(default)]
    pub name_meaning: String,
    /// He keeps in mind which songs Sir listens to, on this PC alone (`music_memory`).
    pub music_memory: bool,
    /// JAI warns on his own about overheating, full memory or disks (`watchdog`).
    pub proactive_alerts: bool,
    /// While another program holds a call on the microphone he says nothing unprompted
    /// (`call_mode`). He never turns another program down for it.
    pub call_mode: bool,
    /// The PC warnings Sir switched off one by one, by `guardian::Kind::warning` ("memory").
    #[serde(default)]
    pub quiet_warnings: Vec<String>,
    /// RSS feed for the headlines of the daily briefing ("" = no headlines).
    pub briefing_news_feed: String,
    /// The parts Sir left out of his briefing ("news", "weather" …: `briefing::PARTS`).
    pub briefing_skip: Vec<String>,

    // ---- Stark systems --------------------------------------------------------------------
    /// WhatsApp: desktop URI handler, notification listener and the optional local bridge.
    pub whatsapp: WhatsAppSettings,
    /// JAI's own Discord account (a bot Sir created; its token lives in the vault).
    pub discord_bot: DiscordBotSettings,
    /// Away Mode: the answering machine, alerts to Sir's phone and the digest when he's back.
    pub away: AwaySettings,
    /// JAI's own telephone, an IP phone on Sir's router (its password and the code live in the vault).
    pub telephone: TelephoneSettings,
    /// The mobile web satellite (phone / iPad HUD with live GPS).
    pub satellite: SatelliteSettings,
    /// On another PC than Sir's: the address of Sir's PC, the main one (`fleet`). Empty on
    /// Sir's own PC.
    pub main_pc: String,
    /// Home / school coordinates, IP fallback, the home geofence and the commute advisor.
    pub location: LocationSettings,
    /// Double-clap wake gesture and the door-knock radar.
    pub acoustic: AcousticSettings,
    /// The field systems: Instant Replay, projects, network, deals, Minecraft, alarm.
    pub features: FeatureSettings,
    /// Zero-VRAM standby: his ears and voice leave the GPU when idle; which programs are games.
    pub vram_guard: crate::vram_guard::VramGuardConfig,
    /// His keys in every program (the Hotkeys window): the microphone, his windows, the console.
    pub hotkeys: crate::hotkeys::HotkeySettings,
    /// live layers (C1): the rain note before rain arrives and the ISS pass heads-up.
    pub live_layers: crate::live_layers::LiveLayerSettings,

    // ---- Storage ------------------------------------------------------------------------
    pub memory_db_path: String,
    pub skills_dir: String,
    pub log_file: String,
}

fn legacy_config_version() -> u32 {
    0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WhatsAppSettings {
    /// Reads WhatsApp Desktop's toasts from the Windows notification database.
    pub notification_listener: bool,
    /// Local bridge (whatsapp-web.js, Baileys, WAHA …) base URL; empty = no bridge.
    pub bridge_url: String,
    /// "generic" (`GET /messages`, `POST /send`) or "waha" (`POST /api/sendText`).
    pub bridge_kind: String,
    /// WAHA session name.
    pub bridge_session: String,
    /// Without a bridge, "send it now" presses Enter in WhatsApp Desktop once the chat is open.
    pub desktop_auto_send: bool,
    /// Country code for numbers written without one ("0151…" → "+49151…").
    pub default_country_code: String,
    /// How often the listener and the bridge are read.
    pub poll_seconds: u64,
    /// He is a linked device of Sir's WhatsApp (`whatsapp_link`) and links again at every start.
    pub link: bool,
    /// A message he writes waits for Sir's yes, unless Sir said to send it now.
    pub ask_before_sending: bool,
    /// Group chats are read too (off: direct chats only).
    pub groups: bool,
}

impl Default for WhatsAppSettings {
    fn default() -> Self {
        Self {
            notification_listener: true,
            bridge_url: String::new(),
            bridge_kind: "generic".into(),
            bridge_session: "default".into(),
            desktop_auto_send: true,
            default_country_code: "+49".into(),
            poll_seconds: 15,
            link: false,
            ask_before_sending: true,
            groups: false,
        }
    }
}

/// JAI's own Discord account (`discord_bot`). The token is in the vault, never here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiscordBotSettings {
    pub enabled: bool,
    /// Sir's Discord user id (set by pairing): his DMs are orders, everyone else only chats.
    pub owner_id: String,
    /// Friends who DM or mention JAI get a short answer in character.
    pub answer_others: bool,
    /// Away Mode, reminders and alerts reach Sir as DMs.
    pub notify_owner: bool,
    /// JAI joins whatever voice channel Sir joins (and leaves with him).
    pub follow_owner_voice: bool,
    /// "Tell me when Max comes online" (the Presence Intent must be on in the Developer Portal).
    pub presence_intent: bool,
    /// JAI says once per channel, in its text chat, that he transcribes the call.
    pub announce_listening: bool,
    /// "Watching …" under his name.
    pub status_text: String,
}

impl Default for DiscordBotSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            owner_id: String::new(),
            answer_others: true,
            notify_owner: true,
            follow_owner_voice: false,
            presence_intent: false,
            announce_listening: true,
            status_text: "over Sir".into(),
        }
    }
}

impl DiscordBotSettings {
    pub fn owner(&self) -> Option<u64> {
        self.owner_id.trim().parse().ok().filter(|id| *id > 0)
    }
}

/// Away Mode (`away_mode`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AwaySettings {
    /// Away Mode turns on by itself once the PC has been locked this long (0 = only by voice).
    pub auto_after_locked_mins: u64,
    /// A DM to Sir when someone unlocks the PC while he's away.
    pub alert_on_unlock: bool,
    /// A DM to Sir when a USB drive is plugged in while he's away.
    pub alert_on_usb: bool,
    /// Friends' messages are answered and collected for the digest.
    pub answering_machine: bool,
}

impl Default for AwaySettings {
    fn default() -> Self {
        Self { auto_after_locked_mins: 10, alert_on_unlock: true, alert_on_usb: true, answering_machine: true }
    }
}

/// JAI's own telephone (`telephone`). The password and the code are in the vault, never here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TelephoneSettings {
    pub enabled: bool,
    /// The router he logs in at; empty: this network's own.
    pub router: String,
    /// The user name of the IP phone set up for him there.
    pub user: String,
    /// Sir's number: the one he rings, and the only one whose calls he takes.
    pub number: String,
    /// The number he rings from and is reached at, for his contact card.
    pub own: String,
    /// Whose assistant he is, as he tells other people.
    pub name: String,
    /// How long Sir's call rings before he takes it: somebody at home may be quicker.
    pub after_secs: u32,
    /// A ringing alarm rings Sir's phone too.
    pub alarms: bool,
    /// While Sir is away, what he has to tell rings Sir's phone.
    pub alerts: bool,
}

impl Default for TelephoneSettings {
    fn default() -> Self {
        Self { enabled: true, router: String::new(), user: String::new(), number: String::new(), own: String::new(), name: String::new(), after_secs: 10, alarms: false, alerts: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FeatureSettings {
    /// Instant Replay: a rolling buffer of screen frames (JPEG) kept in memory.
    pub replay_enabled: bool,
    pub replay_seconds: u32,
    /// Frames per second of the buffer (1-15). 5 keeps the background capture light; the
    /// capture never includes the cursor or layered windows (no cursor flicker).
    pub replay_fps: f32,
    /// Width the frames are scaled to (pixels).
    pub replay_width: u32,
    /// Where new coding projects go ("" = D:\Code when it exists, else ~\Projects).
    pub projects_dir: String,
    /// Extra hosts the Network Guardian pings (game servers: "euw.leagueoflegends.com", "1.2.3.4").
    pub game_servers: Vec<String>,
    /// How often the Deal Sniper checks the marketplaces (minutes).
    pub deal_interval_min: u32,
    /// The Minecraft folder ("" = %APPDATA%\.minecraft and the launchers' instances).
    pub minecraft_dir: String,
    /// The Minecraft server ("host:25565") for status pings.
    pub minecraft_server: String,
    /// RCON ("host:25575") and its password, for server commands.
    pub rcon_address: String,
    pub rcon_password: String,
    /// `user@host` for SSH commands to the server.
    pub ssh_target: String,
    /// Smart Alarm: fade-in time and the volume it fades to (percent).
    pub alarm_fade_secs: u32,
    pub alarm_volume: u32,
}

impl Default for FeatureSettings {
    fn default() -> Self {
        Self {
            replay_enabled: false,
            replay_seconds: 60,
            replay_fps: 5.0,
            replay_width: 1280,
            projects_dir: String::new(),
            game_servers: Vec::new(),
            deal_interval_min: 30,
            minecraft_dir: String::new(),
            minecraft_server: String::new(),
            rcon_address: String::new(),
            rcon_password: String::new(),
            ssh_target: String::new(),
            alarm_fade_secs: 120,
            alarm_volume: 60,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SatelliteSettings {
    pub enabled: bool,
    pub port: u16,
    /// Browsers only hand out GPS to secure pages, so HTTPS (self-signed) is the default.
    pub https: bool,
    /// The iPhone app's pairing key (`X-JAI-Key`, from its own code in the pairing window); generated once. The phone page
    /// is logged in to instead (`accounts::log_in_page`).
    pub token: String,
    /// Public HTTPS tunnel. Disable to retain local-network access only.
    pub worldwide_enabled: bool,
    /// auto/cloudflare, tailscale, or ssh. SSH requires an HTTPS reverse proxy on the VPS.
    pub tunnel_provider: String,
    /// The permanent address (`https://jai.your-domain`): with a Cloudflare tunnel token in
    /// the vault it is the named tunnel's own hostname, the same after every restart; with
    /// SSH it is the reverse proxy's. Empty with Cloudflare: a quick tunnel, whose
    /// trycloudflare.com address is new on every start.
    pub tunnel_public_url: String,
    /// The loopback port the tunnel forwards to. A permanent Cloudflare address names it in
    /// the tunnel's own settings (service `http://127.0.0.1:8444`), so it must not change.
    pub tunnel_origin_port: u16,
    pub tunnel_ssh_target: String,
    pub tunnel_ssh_key: String,
    pub tunnel_ssh_remote_port: u16,
    /// Optional LAN machine to wake; this PC cannot serve requests while asleep.
    pub wake_mac: String,
    pub wake_broadcast: String,
    /// Independent always-on relay URL for waking this PC while its satellite is offline.
    pub wake_relay_url: String,
}

impl Default for SatelliteSettings {
    fn default() -> Self {
        Self {
            enabled: true, port: 8443, https: true, token: String::new(),
            worldwide_enabled: true, tunnel_provider: "auto".into(),
            tunnel_public_url: String::new(), tunnel_origin_port: 8444, tunnel_ssh_target: String::new(),
            tunnel_ssh_key: String::new(), tunnel_ssh_remote_port: 18443,
            wake_mac: String::new(), wake_broadcast: "255.255.255.255".into(),
            wake_relay_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocationSettings {
    pub home_lat: Option<f64>,
    pub home_lon: Option<f64>,
    pub home_label: String,
    pub school_lat: Option<f64>,
    pub school_lon: Option<f64>,
    pub school_label: String,
    /// Without a phone fix or home coordinates, locate the PC by its IP (ip-api.com).
    pub ip_fallback: bool,
    pub geofence_enabled: bool,
    /// Leaving: farther than this from home. Arriving: back within `geofence_arrive_m`.
    pub geofence_leave_m: f64,
    pub geofence_arrive_m: f64,
    pub arrival_wake_hud: bool,
    pub arrival_greeting: bool,
    /// Playlist started on arrival ("" = none).
    pub arrival_playlist: String,
    /// Stark protocol engaged on arrival ("" = none).
    pub arrival_protocol: String,
    /// Minutes added to every commute for parking, helmet and the walk in.
    pub commute_buffer_min: u32,
    /// motorcycle, car, bike, walk or transit.
    pub default_travel_mode: String,
}

impl Default for LocationSettings {
    fn default() -> Self {
        Self {
            home_lat: None,
            home_lon: None,
            home_label: String::new(),
            school_lat: None,
            school_lon: None,
            school_label: String::new(),
            ip_fallback: true,
            geofence_enabled: true,
            geofence_leave_m: 500.0,
            geofence_arrive_m: 150.0,
            arrival_wake_hud: true,
            arrival_greeting: true,
            arrival_playlist: String::new(),
            arrival_protocol: String::new(),
            commute_buffer_min: 10,
            default_travel_mode: "motorcycle".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AcousticSettings {
    /// Two sharp claps 150-500 ms apart.
    pub double_clap: bool,
    /// "wake" (JAI listens) or "toggle_music" (play / pause).
    pub clap_action: String,
    /// Rhythmic low knocks (100-900 Hz) raise an amber alert, said over the music.
    pub knock_alert: bool,
    /// Knock alerts only while music is playing (Sir wears headphones), not all the time.
    pub knock_only_with_music: bool,
    /// 0.5 (fewer false alarms) … 2.0 (quieter claps and knocks count).
    pub sensitivity: f32,
    /// "Bless you, Sir." when he sneezes (Sir, 2026-11-26).
    pub bless_sneezes: bool,
}

impl Default for AcousticSettings {
    fn default() -> Self {
        Self { double_clap: true, clap_action: "wake".into(), knock_alert: true, knock_only_with_music: true, sensitivity: 1.0, bless_sneezes: true }
    }
}

impl Default for JaiConfig {
    fn default() -> Self {
        let profile = HardwareProfile::detect();
        let env = |key: &str, fallback: &str| std::env::var(key).unwrap_or_else(|_| fallback.to_string());

        Self {
            config_version: CONFIG_VERSION,
            hardware_profile: profile,

            open_ui_on_start: true,
            interface: InterfaceSettings::default(),
            hud_window: None,
            hud_maximized: false,
            os_favourites: Vec::new(),

            llm_runtime_dir: "runtime/llama".to_string(),
            llm_models_dir: "models/llm".to_string(),
            llm_port: 11435,
            primary_model: env("JAI_PRIMARY_MODEL", PRIMARY_MODEL),
            num_ctx: NUM_CTX,
            num_thread: 0,
            larger_mind: false,
            workshop_model: String::new(),
            workshop_idle_minutes: 15,
            temperature: 0.55,
            top_p: 0.9,
            max_reply_tokens: 384,
            history_turns: 20,
            core_memories_in_prompt: 8,
            repeat_penalty: 1.18,
            repeat_last_n: 256,
            presence_penalty: 0.5,
            frequency_penalty: 0.4,

            vad_start_threshold: 0.50,
            vad_release_threshold: 0.35,
            vad_noise_multiplier: 2.2,
            vad_start_frames: 2,
            silence_hangover_ms: 450,
            short_command_hangover_ms: 220,
            short_command_commit_ms: 280,
            short_command_max_ms: 1100,
            reflex_hangover_ms: 160,
            reflex_min_ms: 150,
            reflex_max_ms: 850,
            incomplete_thought_wait_ms: 400,
            utterance_stitching: true,
            pre_roll_ms: 500,
            min_speech_ms: 200,
            max_utterance_secs: 20,
            noise_calibration_ms: 1000,
            barge_in_enabled: true,
            barge_in_min_ms: 160,
            barge_in_threshold_boost: 0.15,
            active_conversation_window_secs: 5,

            wake_words: DEFAULT_WAKE_WORDS.iter().map(|s| s.to_string()).collect(),
            wake_word_similarity_threshold: 0.80,
            wake_word_required: true,
            addressee_detection: true,
            name_only: false,

            auto_download_models: true,
            silero_vad_model_path: env("SILERO_VAD_MODEL", "models/silero_vad.onnx"),
            // The full-precision small model hears "core" / accented English best; base (or the
            // q8 builds) only when it is missing (`stt::WhisperEngine::load` walks the list).
            whisper_model_path: env("WHISPER_MODEL", "models/ggml-small.bin"),
            whisper_fallback_model_path: "models/ggml-base.bin".to_string(),
            whisper_threads: 0,
            whisper_initial_prompt: WHISPER_DOMAIN_PROMPT.to_string(),
            // Beam search for sentences; one-word commands stay greedy (`stt::run_full`).
            whisper_beam_size: 2,
            whisper_languages: vec!["de".to_string(), "en".to_string()],
            whisper_dynamic_audio_ctx: true,
            // The encoder window follows the clip ((secs / 30 × 1500) + 64 frames); 128 is the floor.
            whisper_min_audio_ctx: 128,
            whisper_flash_attn: None,
            whisper_gpu: true,
            whisper_gpu_model_path: "models/ggml-large-v3-turbo-q5_0.bin".to_string(),
            whisper_priority_boost: true,
            whisper_fast_decode: true,
            whisper_second_hearing: true,
            keep_voice_clips: true,
            kokoro_model_path: env("KOKORO_MODEL", crate::models::KOKORO_V1_MODEL),
            kokoro_voices_archive_path: crate::models::KOKORO_V1_VOICES.to_string(),
            kokoro_voice: env("KOKORO_VOICE", crate::tts::JAI_VOICE),
            kokoro_speed: crate::tts::JAI_VOICE_SPEED,
            voice_accent: "british".into(),
            voice_f0_flatten: crate::fish_zero_shot_tts::DEFAULT_F0_FLATTEN,
            tts_threads: 0,
            tts_gpu: false,
            espeak_path: None,

            loudness_pct: 100,
            preferred_mic: None,
            preferred_speaker: None,
            headset_off_speaker: crate::headset::ALL.into(),
            headset_off_loudness_pct: 100,
            discord_call_output: None,
            discord_listen_source: None,
            streamdeck_token: String::new(),
            startup_greeting: true,
            name_meaning: String::new(),
            music_memory: true,
            proactive_alerts: true,
            call_mode: true,
            quiet_warnings: crate::guardian::QUIET.map(String::from).to_vec(),
            briefing_news_feed: crate::briefing::DEFAULT_FEED.to_string(),
            briefing_skip: Vec::new(),

            whatsapp: WhatsAppSettings::default(),
            discord_bot: DiscordBotSettings::default(),
            away: AwaySettings::default(),
            telephone: TelephoneSettings::default(),
            satellite: SatelliteSettings::default(),
            main_pc: String::new(),
            location: LocationSettings::default(),
            acoustic: AcousticSettings::default(),
            features: FeatureSettings::default(),
            vram_guard: crate::vram_guard::VramGuardConfig::default(),
            hotkeys: crate::hotkeys::HotkeySettings::default(),
            live_layers: crate::live_layers::LiveLayerSettings::default(), // live layers (C1)

            memory_db_path: env("JAI_MEMORY_DB", "jai_memory.db"),
            skills_dir: "skills".to_string(),
            log_file: "jai.log".to_string(),
        }
    }
}

impl JaiConfig {
    /// Loads `jai_config.json` (or defaults), migrates old versions and clamps ranges.
    /// The (possibly migrated) result is written back so the file always reflects reality.
    pub fn load() -> Self {
        let path = Path::new(CONFIG_FILE);
        let mut readable = true;
        // (Read as bytes: a file an editor saved in another encoding is a broken one, not none.)
        let mut cfg = match fs::read(path) {
            Ok(raw) => match serde_json::from_slice::<JaiConfig>(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw)) {
                Ok(cfg) => cfg,
                Err(e) => {
                    let backup = format!("backups/{CONFIG_FILE}.broken");
                    error!("Config file is invalid ({e}); keeping a copy at {backup} and using defaults.");
                    let _ = fs::create_dir_all("backups").and_then(|()| fs::copy(path, &backup));
                    Self::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                info!("No {CONFIG_FILE} found, creating one with defaults.");
                Self::default()
            }
            Err(e) => {
                error!("{CONFIG_FILE} cannot be read ({e}): it is left as it is, and he runs on the defaults.");
                readable = false;
                Self::default()
            }
        };

        // Before an update changes the settings, the file as Sir left it is kept with the other
        // backups (`backups/jai_config.json.v26`): one copy per version, so there is a way back.
        if !cfg!(test) && path.is_file() && cfg.config_version < CONFIG_VERSION {
            let kept = format!("backups/{CONFIG_FILE}.v{}", cfg.config_version);
            if !Path::new(&kept).exists() && fs::create_dir_all("backups").and_then(|()| fs::copy(path, &kept)).is_ok() {
                info!("The settings as they were before this update are kept in {kept}.");
            }
        }
        cfg.migrate();
        cfg.sanitize();
        if readable {
            if let Err(e) = cfg.save() {
                warn!("Could not write {CONFIG_FILE}: {e}");
            }
        }
        cfg
    }

    fn migrate(&mut self) {
        if self.config_version >= CONFIG_VERSION {
            return;
        }
        let defaults = Self::default();
        info!(
            "Migrating {CONFIG_FILE} v{} -> v{CONFIG_VERSION} (tuning updated to new defaults; devices, voice, loudness and a model Sir chose kept).",
            self.config_version
        );
        if self.config_version < 4 {
            // v<4: the old VAD stack used a single 0.38 threshold and forced 260 ms silence; the
            // new dual-threshold state machine has its own calibrated defaults.
            self.vad_start_threshold = defaults.vad_start_threshold;
            self.vad_release_threshold = defaults.vad_release_threshold;
            self.vad_noise_multiplier = defaults.vad_noise_multiplier;
            self.vad_start_frames = defaults.vad_start_frames;
            self.pre_roll_ms = defaults.pre_roll_ms;
            self.max_utterance_secs = defaults.max_utterance_secs;
            self.barge_in_min_ms = defaults.barge_in_min_ms;
            self.barge_in_threshold_boost = defaults.barge_in_threshold_boost;
            self.wake_word_similarity_threshold = defaults.wake_word_similarity_threshold;
            self.whisper_threads = 0;
            self.whisper_initial_prompt = defaults.whisper_initial_prompt.clone();
        }
        if self.config_version < 5 {
            // v5: 350 ms of silence cut Sir off whenever he paused to breathe or think; 750 ms
            // (24 frames) plus utterance stitching lets him finish. Beam search, the live context
            // block and the larger tool set need more context.
            self.silence_hangover_ms = self.silence_hangover_ms.max(defaults.silence_hangover_ms);
            self.whisper_beam_size = defaults.whisper_beam_size;
            self.history_turns = self.history_turns.max(defaults.history_turns);
        }
        if self.config_version < 8 {
            // v8: a 45 s conversation window (Sir never repeats "JAI" mid-dialogue), and the
            // film voice: the British blend at 1.06 instead of a single stock voice at 1.0.
            self.active_conversation_window_secs = self.active_conversation_window_secs.max(defaults.active_conversation_window_secs);
            // The old stock default only; a voice Sir picked himself stays.
            if matches!(self.kokoro_voice.trim(), "" | "bm_george") {
                self.kokoro_voice = defaults.kokoro_voice.clone();
            }
            if (self.kokoro_speed - 1.0).abs() < 0.01 {
                self.kokoro_speed = defaults.kokoro_speed;
            }
        }
        if self.config_version < 9 {
            // v9: the Fable/George film voice at 1.05, the frameless Stark window with its own
            // title bar, and the vocabulary prompt with the quick commands and Sonora/JaysRock.
            if self.kokoro_voice.trim() == V8_VOICE_BLEND {
                self.kokoro_voice = defaults.kokoro_voice.clone();
            }
            if (self.kokoro_speed - 1.06).abs() < 0.005 {
                self.kokoro_speed = defaults.kokoro_speed;
            }
            self.interface.frameless = true;
            // The native recorder makes real video: the old one-frame-a-second buffer becomes 12 fps.
            if self.features.replay_fps <= 1.0 {
                self.features.replay_fps = defaults.features.replay_fps;
            }
        }
        if self.config_version < 10 {
            // v10: Kokoro v1.0 with its voice pack (the only one with Fable), once both files are
            // installed; a model Sir configured himself stays.
            self.upgrade_kokoro(Path::new(crate::models::KOKORO_V1_MODEL).exists() && Path::new(crate::models::KOKORO_V1_VOICES).exists());
        }
        if self.config_version < 11 {
            // v11, latency: adaptive end of speech (220 ms after a short command, 450 ms after a
            // sentence), greedy Whisper with the encoder window scaled to the clip, and a 5 s
            // follow-up window after JAI has finished (45 s picked up unrelated room speech).
            self.silence_hangover_ms = defaults.silence_hangover_ms;
            self.short_command_hangover_ms = defaults.short_command_hangover_ms;
            self.short_command_max_ms = defaults.short_command_max_ms;
            self.active_conversation_window_secs = defaults.active_conversation_window_secs;
            self.whisper_beam_size = defaults.whisper_beam_size;
            self.whisper_min_audio_ctx = defaults.whisper_min_audio_ctx;
            self.whisper_dynamic_audio_ctx = true;
            // The light background capture (no cursor flicker); a lower rate Sir chose stays.
            self.features.replay_fps = self.features.replay_fps.min(defaults.features.replay_fps);
        }
        if self.config_version < 12 {
            // v12, voice input: the name prompt (no prompt made "JAI" unrecognisable) and the
            // beam search for sentences (greedy decoding looped and misheard names).
            if self.whisper_initial_prompt.trim().is_empty() {
                self.whisper_initial_prompt = defaults.whisper_initial_prompt.clone();
            }
            self.whisper_beam_size = self.whisper_beam_size.max(defaults.whisper_beam_size);
        }
        if self.config_version < 14 {
            // v14, film cadence: the stock 1.05× voice speed becomes 1.06× (Sir's own speed stays).
            if (self.kokoro_speed - 1.05).abs() < 1e-3 {
                self.kokoro_speed = 1.06;
            }
        }
        if self.config_version < 15 {
            // v15, the film voice: the 62/28/10 Fable-George-Lewis blend (`bm_jai_movie_1to1`)
            // through the 48 kHz mastering chain at 1.04× (the chain's pitch lock stretches 2 %, so
            // the synthesis itself runs faster). Only the stock voices and speeds move.
            if [crate::tts::LEGACY_VOICE_BLEND, crate::tts::JAI_VOICE_BLEND, crate::tts::V15_VOICE_BLEND, V8_VOICE_BLEND, ""].contains(&self.kokoro_voice.trim()) {
                self.kokoro_voice = defaults.kokoro_voice.clone();
            }
            if [1.0f32, 1.05, 1.06].iter().any(|v| (self.kokoro_speed - v).abs() < 1e-3) {
                self.kokoro_speed = defaults.kokoro_speed;
            }
        }
        if self.config_version < 16 {
            // v16: the HUD board is a fullscreen canvas (VIEW → FULLSCREEN or a double-click on the
            // canvas leaves it, and that choice is kept).
            self.interface.fullscreen = true;
        }
        if self.config_version < 17 {
            // v17, the reference-matched film voice: 75 % Fable / 25 % George at an unhurried 0.98×
            // (−0.55 semitones, dry studio chain). Only the stock voices and the stock tempo move.
            if [crate::tts::V15_VOICE_BLEND, crate::tts::LEGACY_VOICE_BLEND, ""].contains(&self.kokoro_voice.trim()) {
                self.kokoro_voice = crate::tts::JAI_VOICE.to_string();
            }
            if (self.kokoro_speed - crate::tts::V15_VOICE_SPEED).abs() < 1e-3 {
                self.kokoro_speed = crate::tts::JAI_VOICE_SPEED;
            }
        }
        if self.config_version < 18 {
            // v18, "core" heard as "car": the stock quantised small model gives way to the
            // full-precision one when it is on disk (pre-emphasis is gone for good).
            if self.whisper_model_path.replace('\\', "/") == "models/ggml-small-q8_0.bin" && Path::new("models/ggml-small.bin").exists() {
                self.whisper_model_path = "models/ggml-small.bin".to_string();
            }
        }
        if self.config_version < 21 {
            // v21: the stock 90 s idle standby sent nearly every sentence to cold engines; they
            // now stay for 30 minutes (a game or sleep still clears the card), and Batman: Arkham
            // Knight counts as a game.
            let stock = crate::vram_guard::VramGuardConfig::default();
            let guard = &mut self.vram_guard;
            if guard.idle_secs == 90 {
                guard.idle_secs = crate::vram_guard::RESIDENT_SECS;
            }
            for game in stock.game_processes {
                if !guard.game_processes.iter().any(|g| g.eq_ignore_ascii_case(&game)) {
                    guard.game_processes.push(game);
                }
            }
        }
        if self.config_version < 31 {
            // v31 (Sir, 2026-12-01: "way more lightweight … shouldn't even need any VRAM"): the
            // language model answers on the processor (llama.cpp's server, a 1.3 GB model, prompts
            // of a few hundred tokens). Ollama, its 26k-token prompt and 3.9 GB of the graphics
            // card are gone, and a model named the old engine's way cannot be loaded by the new.
            self.llm_runtime_dir = defaults.llm_runtime_dir.clone();
            self.primary_model = defaults.primary_model.clone();
            self.num_ctx = defaults.num_ctx;
            // (The processor reads every memory in the prompt anew each turn: the few that
            // matter always, the ones a request touches found for it.)
            self.core_memories_in_prompt = self.core_memories_in_prompt.min(defaults.core_memories_in_prompt);
        }
        if self.config_version < 32 && (self.voice_f0_flatten - 0.35).abs() < 1e-3 {
            // v32 (Sir, 2026-12-06: his voice "sounds very robotic"): the stock flattening of his
            // pitch is gone; an amount Sir chose himself stays.
            self.voice_f0_flatten = defaults.voice_f0_flatten;
        }
        if self.config_version < 33 && self.whisper_flash_attn == Some(false) {
            // v33: the old off-by-default setting becomes automatic. Keep an existing opt-in.
            self.whisper_flash_attn = None;
        }
        if self.config_version < 24 {
            // v24 (2026-11-11): his name is J.A.I. ("Jay"). The stock wake words of before leave
            // (names Sir added himself stay), the stock window title follows, and the stock look
            // (or the yellow accent the 2026-11-09 helmet mishap left behind) becomes the new
            // amber default.
            self.wake_words.retain(|w| !STOCK_WAKE_WORDS.contains(&fingerprint(&w.trim().to_lowercase())));
            for name in DEFAULT_WAKE_WORDS.iter().rev() {
                if !self.wake_words.iter().any(|w| w.eq_ignore_ascii_case(name)) {
                    self.wake_words.insert(0, name.to_string());
                }
            }
            self.interface.renamed_v24();
        }
        if self.config_version < 25 {
            // v25 (2026-11-11): his files carry his name too. The stock paths follow; a path Sir
            // chose himself stays.
            if fingerprint(&self.memory_db_path) == STOCK_DB_PATH {
                self.memory_db_path = defaults.memory_db_path.clone();
            }
            if fingerprint(&self.log_file) == STOCK_LOG_FILE {
                self.log_file = defaults.log_file.clone();
            }
        }
        if self.config_version < 26 && fingerprint(self.kokoro_voice.trim()) == STOCK_VOICE_ALIAS {
            // v26: the film voice's alias carries his name of today.
            self.kokoro_voice = crate::tts::JAI_VOICE.to_string();
        }
        if self.config_version < 27 {
            // v27 (Sir, 2026-11-13: "he only answers to me except if I tell him otherwise"): the
            // voice lock is on. It holds as soon as his voice is known, and the bar for it is
            // read anew from the print (`speaker_id`).
            self.interface.voice_lock = true;
        }
        if self.config_version < 29 {
            // v29 (Sir, 2026-11-21: "my whole PC feels laggy when JAI is open"): Instant Replay
            // no longer copies his screen five times a second unasked; its switch in the
            // Integrations window starts it.
            self.features.replay_enabled = false;
        }
        if self.config_version < 30 && self.interface.address.is_none() {
            // v30: a new install asks how to address its owner; one that has run before keeps "Sir".
            self.interface.address = Some("Sir".into());
        }
        if self.config_version < 35 {
            // v35: every link to the phone page held this key until now; what still lies in a phone or a chat opens nothing.
            self.satellite.token.clear();
        }
        if self.config_version < 34 {
            // v34 (Sir, 2026-12-11: "really annoying"): what the PC is busy with is told only
            // where he asks for it.
            crate::guardian::QUIET.iter().for_each(|word| crate::guardian::set_warning(self, word, false));
        }
        if self.config_version < 22 && self.pre_roll_ms == 320 {
            // v22: 500 ms of audio before the onset, so "JAI" / "Move" keep their first
            // syllable.
            self.pre_roll_ms = defaults.pre_roll_ms;
        }
        // A stock prompt (v4-v21) becomes today's domain prompt; a prompt Sir wrote himself stays.
        let prompt = self.whisper_initial_prompt.split_whitespace().collect::<Vec<_>>().join(" ");
        let stock = STOCK_PROMPTS.contains(&fingerprint(&prompt));
        if stock {
            self.whisper_initial_prompt = defaults.whisper_initial_prompt;
        }
        self.config_version = CONFIG_VERSION;
    }

    /// Moves the stock v0.19 model and voice pack to v1.0 (`available`: both v1.0 files exist).
    fn upgrade_kokoro(&mut self, available: bool) {
        let stock = self.kokoro_model_path.replace('\\', "/") == crate::models::KOKORO_V019_MODEL;
        if available && stock {
            self.kokoro_model_path = crate::models::KOKORO_V1_MODEL.to_string();
            self.kokoro_voices_archive_path = crate::models::KOKORO_V1_VOICES.to_string();
            info!("Kokoro TTS upgraded to v1.0 ({}, {})", self.kokoro_model_path, self.kokoro_voices_archive_path);
        } else if !available && !Path::new(&self.kokoro_model_path).exists() && Path::new(crate::models::KOKORO_V019_MODEL).exists() {
            // A fresh config on a machine that only has the v0.19 files keeps using them.
            self.kokoro_model_path = crate::models::KOKORO_V019_MODEL.to_string();
            self.kokoro_voices_archive_path = crate::models::KOKORO_V019_VOICES.to_string();
        }
    }

    fn sanitize(&mut self) {
        self.vad_start_threshold = self.vad_start_threshold.clamp(0.05, 0.98);
        self.vad_release_threshold = self
            .vad_release_threshold
            .clamp(0.02, self.vad_start_threshold);
        self.vad_noise_multiplier = self.vad_noise_multiplier.clamp(1.0, 10.0);
        self.vad_start_frames = self.vad_start_frames.clamp(1, 10);
        self.silence_hangover_ms = self.silence_hangover_ms.clamp(96, 3000);
        self.short_command_hangover_ms = self.short_command_hangover_ms.clamp(96, self.silence_hangover_ms);
        // A short burst never ends before its head start, nor later than a sentence would.
        self.short_command_commit_ms = self.short_command_commit_ms.clamp(self.short_command_hangover_ms, self.silence_hangover_ms);
        self.short_command_max_ms = self.short_command_max_ms.min(3000);
        self.reflex_hangover_ms = self.reflex_hangover_ms.clamp(96, self.short_command_hangover_ms);
        self.reflex_max_ms = self.reflex_max_ms.min(self.short_command_max_ms);
        self.reflex_min_ms = self.reflex_min_ms.min(self.reflex_max_ms);
        self.incomplete_thought_wait_ms = self.incomplete_thought_wait_ms.min(2000);
        self.whisper_beam_size = self.whisper_beam_size.clamp(0, 8);
        self.pre_roll_ms = self.pre_roll_ms.clamp(0, 1000);
        self.min_speech_ms = self.min_speech_ms.clamp(32, 2000);
        self.max_utterance_secs = self.max_utterance_secs.clamp(3, 60);
        self.noise_calibration_ms = self.noise_calibration_ms.clamp(256, 5000);
        self.barge_in_min_ms = self.barge_in_min_ms.clamp(64, 2000);
        self.barge_in_threshold_boost = self.barge_in_threshold_boost.clamp(0.0, 0.5);
        self.active_conversation_window_secs = self.active_conversation_window_secs.clamp(0, 120);
        self.wake_word_similarity_threshold = self.wake_word_similarity_threshold.clamp(0.5, 0.99);
        if self.wake_words.is_empty() {
            self.wake_words = DEFAULT_WAKE_WORDS.iter().map(|s| s.to_string()).collect();
        }
        self.loudness_pct = self.loudness_pct.min(200);
        self.kokoro_speed = self.kokoro_speed.clamp(0.5, 2.0);
        self.history_turns = self.history_turns.clamp(1, 50);
        self.num_ctx = self.num_ctx.clamp(2048, 32_768);
        self.max_reply_tokens = self.max_reply_tokens.clamp(32, 4096);
        if self.llm_port == 0 {
            self.llm_port = 11435;
        }
        self.whisper_languages.retain(|l| !l.trim().is_empty());
        self.repeat_penalty = self.repeat_penalty.clamp(1.0, 2.0);
        self.repeat_last_n = self.repeat_last_n.clamp(-1, 4096);
        self.presence_penalty = self.presence_penalty.clamp(0.0, 2.0);
        self.frequency_penalty = self.frequency_penalty.clamp(0.0, 2.0);
        if self.satellite.token.trim().len() < 16 {
            self.satellite.token = uuid::Uuid::new_v4().simple().to_string()[..24].to_string();
        }
        if self.satellite.port == 0 {
            self.satellite.port = 8443;
        }
        self.whatsapp.poll_seconds = self.whatsapp.poll_seconds.clamp(5, 600);
        if !matches!(self.whatsapp.bridge_kind.as_str(), "generic" | "waha") {
            self.whatsapp.bridge_kind = "generic".into();
        }
        self.location.geofence_arrive_m = self.location.geofence_arrive_m.clamp(30.0, 2000.0);
        self.location.geofence_leave_m = self.location.geofence_leave_m.clamp(self.location.geofence_arrive_m + 50.0, 20_000.0);
        self.location.commute_buffer_min = self.location.commute_buffer_min.min(120);
        self.acoustic.sensitivity = self.acoustic.sensitivity.clamp(0.5, 2.0);
        if !matches!(self.acoustic.clap_action.as_str(), "wake" | "toggle_music") {
            self.acoustic.clap_action = "wake".into();
        }
        self.interface.sanitize();
        for opt in [&mut self.preferred_mic, &mut self.preferred_speaker] {
            if opt
                .as_deref()
                .map(|s| s.trim().is_empty() || s.eq_ignore_ascii_case("auto"))
                .unwrap_or(false)
            {
                *opt = None;
            }
        }
    }

    /// Atomic write: temp file + rename, so a crash never leaves a half-written config. In a
    /// read-only run (`set_read_only`) nothing is written, and the unit tests never write Sir's
    /// settings file at all.
    pub fn save(&self) -> std::io::Result<()> {
        if READ_ONLY.load(std::sync::atomic::Ordering::Acquire) || cfg!(test) {
            return Ok(());
        }
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        let tmp = format!("{CONFIG_FILE}.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, CONFIG_FILE)
    }

    /// Whisper's threads: Sir's number, else up to eight of the available cores (with the encoder window
    /// scaled to a short clip there is too little work per step for more threads to pay off).
    pub fn whisper_thread_count(&self) -> i32 {
        if self.whisper_threads > 0 {
            self.whisper_threads
        } else {
            physical_cores().min(8) as i32
        }
    }

    pub fn tts_thread_count(&self) -> usize {
        if self.tts_threads > 0 {
            self.tts_threads
        } else {
            inference_threads()
        }
    }
}

/// How many quick cores an iPhone's chip has.
#[cfg(target_os = "ios")]
fn quick_cores() -> Option<usize> {
    let (mut is, mut long) = (0i32, std::mem::size_of::<i32>());
    // SAFETY: Apple's own name for it, read into an integer of the size that is given with it.
    let read = unsafe { libc::sysctlbyname(c"hw.perflevel0.physicalcpu".as_ptr(), (&raw mut is).cast(), &mut long, std::ptr::null_mut(), 0) };
    usize::try_from(is).ok().filter(|cores| read == 0 && *cores > 0)
}

/// Real cores available to J.A.I. A quota or affinity mask can allow fewer than the
/// machine has, in which case extra Whisper workers would wait for each other.
pub fn physical_cores() -> usize {
    static CORES: std::sync::LazyLock<Option<usize>> = std::sync::LazyLock::new(|| {
        // (A phone has two quick cores and some small ones: a model that works on all of them waits for the slowest at every step,
        // and the app's own pictures wait for it.)
        #[cfg(target_os = "ios")]
        if let Some(quick) = quick_cores() {
            return Some(quick + 2);
        }
        sysinfo::System::new().physical_core_count()
    });
    let available = std::thread::available_parallelism().map_or(4, |n| n.get());
    CORES.unwrap_or(available).clamp(1, available)
}

/// A model session that nobody asks for is memory for nothing: how long one may sit idle.
pub const SESSION_IDLE: std::time::Duration = std::time::Duration::from_secs(600);

fn millis_up() -> u64 {
    static START: std::sync::LazyLock<std::time::Instant> = std::sync::LazyLock::new(std::time::Instant::now);
    START.elapsed().as_millis() as u64
}

/// Marks a session as used just now (`unload_when_idle`'s `last`).
pub fn touched(last: &std::sync::atomic::AtomicU64) {
    last.store(millis_up(), std::sync::atomic::Ordering::Relaxed);
}

/// Starts the thread that drops what is in `slot` once `last` (see `touched`) is `idle` old, and
/// ends; the next asker loads it anew and starts another.
pub fn unload_when_idle<T: Send + 'static>(slot: &'static std::sync::Mutex<Option<T>>, last: &'static std::sync::atomic::AtomicU64, idle: std::time::Duration) {
    touched(last);
    let poll = (idle / 10).clamp(std::time::Duration::from_millis(10), std::time::Duration::from_secs(60));
    std::thread::spawn(move || loop {
        std::thread::sleep(poll);
        let mut held = slot.lock().unwrap_or_else(|e| e.into_inner());
        if held.is_none() {
            return;
        }
        if millis_up().saturating_sub(last.load(std::sync::atomic::Ordering::Relaxed)) as u128 >= idle.as_millis() {
            *held = None;
            return;
        }
    });
}

/// A session of ONNX Runtime that keeps no scratch memory for its own: no arena that never
/// gives back what a longer input once asked for, no memory plan for shapes that change
/// (the arena is the CPU provider's setting). Not for a session that chooses its providers.
pub fn lean(builder: ort::session::builder::SessionBuilder) -> ort::session::builder::SessionBuilder {
    builder
        .with_memory_pattern(false)
        .unwrap_or_else(|e| e.recover())
        .with_execution_providers([ort::ep::CPU::default().with_arena_allocator(false).build()])
        .unwrap_or_else(|e| e.recover())
}

/// Opens a net that is built into the program, on one thread.
pub fn built_in_net(net: &[u8]) -> Result<ort::session::Session, String> {
    lean(ort::session::Session::builder(ort_env().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?)
        .with_intra_threads(1)
        .unwrap_or_else(|e| e.recover())
        .commit_from_memory(net)
        .map_err(|e| e.to_string())
}

/// Measured on an 8-core/16-thread desktop: ¾ of the logical cores (12) beat both the physical
/// core count (8) and all logical cores (16, SMT contention ~3× slower). Without SMT (e.g. a
/// Raspberry Pi 5) every core is used.
pub fn inference_threads() -> usize {
    if cfg!(target_os = "ios") {
        return physical_cores();
    }
    let logical = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    if logical >= 8 {
        (logical * 3 / 4).min(12)
    } else {
        logical
    }
}

/// The settings file is not to be touched in this run (the live self-test and the exhaustive
/// verifier change settings in memory only: silent, and whatever a probe switches).
static READ_ONLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Makes every save of the settings a no-op for the rest of this process.
pub fn set_read_only(on: bool) {
    READ_ONLY.store(on, std::sync::atomic::Ordering::Release);
}

/// Shared, thread-safe config with debounced persistence.
#[derive(Clone)]
pub struct ConfigStore {
    inner: Arc<RwLock<JaiConfig>>,
    dirty: Arc<tokio::sync::Notify>,
}

impl ConfigStore {
    pub fn new(cfg: JaiConfig) -> Self {
        crate::persona::set_address(cfg.interface.address.clone());
        Self {
            inner: Arc::new(RwLock::new(cfg)),
            dirty: Arc::new(tokio::sync::Notify::new()),
        }
    }

    pub fn snapshot(&self) -> JaiConfig {
        self.read(|c| c.clone())
    }

    pub fn read<R>(&self, f: impl FnOnce(&JaiConfig) -> R) -> R {
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    /// Mutates the config and schedules a debounced save.
    pub fn update(&self, f: impl FnOnce(&mut JaiConfig)) {
        {
            let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
            f(&mut guard);
            guard.sanitize();
            crate::persona::set_address(guard.interface.address.clone());
        }
        self.dirty.notify_one();
    }

    pub fn save_now(&self) {
        if let Err(e) = self.snapshot().save() {
            warn!("Could not save {CONFIG_FILE}: {e}");
        }
    }

    /// Background task: coalesces bursts of updates (e.g. slider drags) into one write.
    pub fn spawn_autosave(&self) {
        let store = self.clone();
        tokio::spawn(async move {
            loop {
                store.dirty.notified().await;
                tokio::time::sleep(Duration::from_millis(600)).await;
                store.save_now();
            }
        });
    }
}

static ORT_ENV: OnceLock<ort::environment::Environment> = OnceLock::new();

/// Process-wide ONNX Runtime environment shared by Silero VAD and Kokoro TTS.
pub fn ort_env() -> ort::Result<&'static ort::environment::Environment> {
    ort_env_made(|| ort::init().with_name("jai").build())
}

/// One asker at a time. ONNX Runtime refuses to build a second environment once one is built, so
/// an asker who found none here while another had just built his, and not yet put it down, was
/// refused and went without its model (Silero, on the phone, where Kokoro asks in the same moment).
fn ort_env_made(
    make: impl FnOnce() -> ort::Result<ort::environment::Environment>,
) -> ort::Result<&'static ort::environment::Environment> {
    static MAKING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _making = MAKING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(env) = ORT_ENV.get() {
        return Ok(env);
    }
    let env = make()?;
    Ok(ORT_ENV.get_or_init(|| env))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A session nobody asks for is dropped after its idle time; one in use is kept.
    #[test]
    fn an_idle_session_is_unloaded_and_a_used_one_kept() {
        use std::sync::atomic::AtomicU64;
        use std::sync::Mutex;
        use std::time::Duration;
        static KEPT: Mutex<Option<u8>> = Mutex::new(Some(1));
        static KEPT_LAST: AtomicU64 = AtomicU64::new(0);
        static IDLE: Mutex<Option<u8>> = Mutex::new(Some(2));
        static IDLE_LAST: AtomicU64 = AtomicU64::new(0);
        unload_when_idle(&KEPT, &KEPT_LAST, Duration::from_millis(400));
        unload_when_idle(&IDLE, &IDLE_LAST, Duration::from_millis(100));
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(30));
            touched(&KEPT_LAST);
        }
        assert!(KEPT.lock().unwrap().is_some(), "used within its idle time: kept");
        assert!(IDLE.lock().unwrap().is_none(), "idle past its time: dropped");
    }

    /// The physical core count is never zero and never above the logical one.
    #[test]
    fn physical_cores_are_at_least_one_and_no_more_than_the_logical_ones() {
        let logical = std::thread::available_parallelism().map_or(1, |n| n.get());
        assert!((1..=logical).contains(&physical_cores()));
        let mut cfg = JaiConfig::default();
        assert_eq!(cfg.whisper_thread_count() as usize, physical_cores().min(8));
        cfg.whisper_threads = 6;
        assert_eq!(cfg.whisper_thread_count(), 6, "an explicit setting wins");
    }

    /// Kokoro and Silero ask for the ONNX environment in the same moment at the start. The second
    /// asks while the first has built it and still holds it: he gets it too (he was refused, "only
    /// one environment is allowed per process", and the voice detector ran on loudness alone).
    #[test]
    fn the_onnx_environment_is_there_for_an_asker_who_comes_while_it_is_made() {
        use std::sync::mpsc::channel;
        let build = || ort::init().with_name("jai").build();
        let (built, first_built) = channel();
        let (asked, second_asked) = channel();
        let first = std::thread::spawn(move || {
            ort_env_made(|| {
                let env = build();
                let _ = built.send(());
                // Held until the second one has asked (or, kept at the door, cannot).
                let _ = second_asked.recv_timeout(std::time::Duration::from_millis(300));
                env
            })
            .map(|_| ())
            .map_err(|e| e.to_string())
        });
        let second = std::thread::spawn(move || {
            let _ = first_built.recv();
            ort_env_made(|| {
                let _ = asked.send(());
                build()
            })
            .map(|_| ())
            .map_err(|e| e.to_string())
        });
        assert_eq!(first.join().unwrap(), Ok(()));
        assert_eq!(second.join().unwrap(), Ok(()));
    }

    #[test]
    fn legacy_config_migrates_tuning_but_keeps_preferences() {
        let legacy = r#"{
            "hardware_profile": "DesktopRtx3060Ti",
            "primary_model": "qwen3:30b-a3b",
            "num_ctx": 2048,
            "vad_threshold": 0.38,
            "silence_end_of_speech_ms": 260,
            "max_utterance_secs": 18,
            "wake_word_similarity_threshold": 0.72,
            "kokoro_voice": "bm_lewis",
            "loudness_pct": 10,
            "preferred_mic": "Audio Mix (Elgato Virtual Audio)"
        }"#;
        let mut cfg: JaiConfig = serde_json::from_str(legacy).expect("legacy config parses");
        assert_eq!(cfg.config_version, 0, "a file without config_version must migrate");
        cfg.migrate();
        cfg.sanitize();
        assert_eq!(cfg.hardware_profile, HardwareProfile::Desktop);
        assert_eq!(cfg.vad_start_threshold, 0.50);
        assert_eq!(cfg.vad_release_threshold, 0.35);
        assert_eq!((cfg.silence_hangover_ms, cfg.short_command_hangover_ms, cfg.short_command_max_ms), (450, 220, 1100));
        assert_eq!(cfg.max_utterance_secs, 20);
        assert_eq!((cfg.primary_model.as_str(), cfg.num_ctx), (PRIMARY_MODEL, NUM_CTX), "the old engine's model gives way to the light one");
        assert_eq!(cfg.whisper_initial_prompt, WHISPER_DOMAIN_PROMPT, "the name and the short domain words");
        assert_eq!(cfg.whisper_beam_size, 2, "beam search for sentences");
        assert_eq!(cfg.active_conversation_window_secs, 5);
        assert_eq!(cfg.history_turns, 20);
        assert_eq!(cfg.kokoro_voice, "bm_lewis");
        assert_eq!(cfg.loudness_pct, 10);
        assert_eq!(cfg.preferred_mic.as_deref(), Some("Audio Mix (Elgato Virtual Audio)"));
        assert_eq!(cfg.config_version, CONFIG_VERSION);
    }

    /// v31: the settings of the old engine (its folder, a model named by its tag, the 40k
    /// window, and the fields only it read) become the light engine's, whatever model was set.
    #[test]
    fn v30_configs_move_to_the_engine_that_needs_no_card() {
        for model in ["qwen3.5:4b", "llama3.1:8b"] {
            let old = format!(
                r#"{{ "config_version": 30, "llm_runtime_dir": "runtime/ollama", "primary_model": "{model}", "fallback_model": "qwen2.5:7b-instruct",
                    "num_ctx": 40960, "keep_alive": 1800, "num_gpu": -1, "ollama_url": "http://127.0.0.1:11434" }}"#
            );
            let mut cfg: JaiConfig = serde_json::from_str(&old).unwrap();
            cfg.migrate();
            cfg.sanitize();
            assert_eq!((cfg.llm_runtime_dir.as_str(), cfg.primary_model.as_str(), cfg.num_ctx, cfg.config_version), ("runtime/llama", PRIMARY_MODEL, NUM_CTX, CONFIG_VERSION), "{model}");
        }
        // A model he sets from now on is his.
        let own = format!(r#"{{ "config_version": {CONFIG_VERSION}, "primary_model": "my-own.gguf", "num_ctx": 4096 }}"#);
        let mut cfg: JaiConfig = serde_json::from_str(&own).unwrap();
        cfg.migrate();
        cfg.sanitize();
        assert_eq!((cfg.primary_model.as_str(), cfg.num_ctx), ("my-own.gguf", 4096));
    }

    #[test]
    fn v20_configs_keep_the_engines_resident_and_know_batman() {
        let mut cfg: JaiConfig = serde_json::from_str(r#"{ "config_version": 20, "vram_guard": { "idle_secs": 90, "game_processes": ["GTA5.exe", "MyGame.exe"] } }"#).unwrap();
        cfg.migrate();
        cfg.sanitize();
        let g = &cfg.vram_guard;
        assert_eq!(g.idle_secs, 1800);
        assert!(g.game_processes.iter().any(|p| p == "BatmanAK.exe") && g.game_processes.iter().any(|p| p == "MyGame.exe"));
        // Sir's own shorter value stays.
        let mut own: JaiConfig = serde_json::from_str(r#"{ "config_version": 20, "vram_guard": { "idle_secs": 600 } }"#).unwrap();
        own.migrate();
        assert_eq!(own.vram_guard.idle_secs, 600);
    }

    /// The stock values of earlier settings are known by fingerprint, so the name he had then
    /// is written nowhere. (The numbers were made from those values with the same sum.)
    #[test]
    fn earlier_stock_values_are_known_by_their_fingerprints() {
        assert_eq!(fingerprint("Hey Jay."), 0xa202_2afb_e1f5_133d, "FNV-1a, 64 bit");
        assert_eq!(fingerprint(""), 0xcbf2_9ce4_8422_2325);
        // Today's defaults are no earlier stock.
        let now = JaiConfig::default();
        assert!(!STOCK_PROMPTS.contains(&fingerprint(&now.whisper_initial_prompt)));
        assert!(now.wake_words.iter().all(|w| !STOCK_WAKE_WORDS.contains(&fingerprint(w))));
        assert!(fingerprint(&now.memory_db_path) != STOCK_DB_PATH && fingerprint(&now.log_file) != STOCK_LOG_FILE && fingerprint(&now.kokoro_voice) != STOCK_VOICE_ALIAS);
        // What Sir set himself comes through every migration untouched.
        let own = r##"{ "config_version": 23, "wake_words": ["friday"], "whisper_initial_prompt": "Sir's own words.", "memory_db_path": "D:/data/mine.db", "log_file": "mine.log", "kokoro_voice": "bm_george",
            "interface": { "title": "Workshop", "hud_palette": "rose_crimson" } }"##;
        let mut cfg: JaiConfig = serde_json::from_str(own).unwrap();
        cfg.migrate();
        assert_eq!(cfg.wake_words, ["jai", "jay", "friday"], "his name in front, a name Sir added stays");
        assert_eq!((cfg.whisper_initial_prompt.as_str(), cfg.memory_db_path.as_str(), cfg.log_file.as_str(), cfg.kokoro_voice.as_str()), ("Sir's own words.", "D:/data/mine.db", "mine.log", "bm_george"));
        assert_eq!((cfg.interface.hud_palette.as_str(), cfg.interface.title.as_str()), ("rose_crimson", "Workshop"));
        assert_eq!(cfg.config_version, CONFIG_VERSION);
        // The stock look of then (the cyan theme) becomes his yellow; fields that are gone
        // since (a theme name, an accent, a background, round corners) are read past.
        let stock = r##"{ "config_version": 23, "interface": { "theme": "stark", "accent": "#00e5ff", "background": "#0f0507", "hud_palette": "arc_cyan", "corner_rounding": 18.0, "zen_mode": true } }"##;
        let mut cfg: JaiConfig = serde_json::from_str(stock).unwrap();
        cfg.migrate();
        assert_eq!((cfg.interface.hud_palette.as_str(), cfg.interface.title.as_str()), ("stark_gold", "J.A.I."));
        // A fresh install is his from the start.
        let fresh = JaiConfig::default();
        assert_eq!((fresh.wake_words.as_slice(), fresh.interface.hud_palette.as_str()), (["jai".to_string(), "jay".to_string()].as_slice(), "stark_gold"));
        assert!(fresh.name_meaning.is_empty(), "what the name stands for is Sir's to set, not the code's");
        assert_eq!(CONFIG_FILE, "jai_config.json");
    }

    #[test]
    fn a_look_of_the_old_engine_still_names_a_theme_and_its_dead_fields_are_dropped() {
        // The look v24-v27 left on his PC: the stock yellow under its name of then, beside
        // settings the hologram interface has no use for.
        let stock = r##"{ "config_version": 27, "interface": { "theme": "custom", "accent": "#ffd400", "background": "#070b12", "hud_palette": "jai_gold",
            "ui_paradigm": "modern_oled_minimal", "corner_rounding": 18.0, "header_telemetry": false, "hidden_panels": ["chat"], "zen_mode": true } }"##;
        let mut cfg: JaiConfig = serde_json::from_str(stock).unwrap();
        cfg.migrate();
        cfg.sanitize();
        assert_eq!(cfg.interface.hud_palette, "stark_gold", "kept under the preset's name of today");
        let saved = serde_json::to_string(&cfg.interface).unwrap();
        for gone in ["\"theme\"", "\"accent\"", "\"background\"", "ui_paradigm", "corner_rounding", "header_telemetry", "hidden_panels", "zen_mode"] {
            assert!(!saved.contains(gone), "{gone} is saved no more");
        }
        // A theme he picked himself is his: the preset it is today, or his own colour.
        for (stored, now) in [("rose_crimson", "hot_rod"), ("arc_cyan", "arc_reactor"), ("custom:#FFD400", "custom:#FFD400")] {
            let mine = format!(r##"{{ "config_version": 27, "interface": {{ "hud_palette": "{stored}" }} }}"##);
            let mut cfg: JaiConfig = serde_json::from_str(&mine).unwrap();
            cfg.migrate();
            cfg.sanitize();
            assert_eq!(cfg.interface.hud_palette, now);
        }
        assert_eq!(CONFIG_VERSION, 35);
        let mut old = JaiConfig { config_version: 34, ..Default::default() };
        old.satellite.token = "an-old-link-held-this-key".into();
        old.migrate();
        assert!(old.satellite.token.is_empty(), "the old links to the phone page open nothing");
    }

    #[test]
    fn whisper_attention_migrates_the_old_default_and_respects_new_overrides() {
        for (v, value, expected) in [(32, false, None), (32, true, Some(true)), (33, false, Some(false)), (33, true, Some(true))] {
            let mut cfg = JaiConfig { config_version: v, whisper_flash_attn: Some(value), ..JaiConfig::default() };
            cfg.migrate();
            let text = serde_json::to_string(&cfg).unwrap();
            assert_eq!(text.contains("whisper_flash_attn"), expected.is_some());
            assert_eq!(serde_json::from_str::<JaiConfig>(&text).unwrap().whisper_flash_attn, expected);
        }
    }

    /// v32: the stock flattening of his pitch leaves; an amount Sir chose stays.
    #[test]
    fn the_stock_pitch_flattening_leaves_and_sirs_own_stays() {
        for (stored, now) in [(0.35, 0.0), (0.2, 0.2)] {
            let mut cfg: JaiConfig = serde_json::from_str(&format!(r#"{{ "config_version": 31, "voice_f0_flatten": {stored} }}"#)).unwrap();
            cfg.migrate();
            assert_eq!(cfg.voice_f0_flatten, now, "{stored}");
        }
    }

    #[test]
    fn an_install_that_ran_before_keeps_sir_and_a_new_one_asks() {
        let mut old: JaiConfig = serde_json::from_str(r#"{ "config_version": 29 }"#).unwrap();
        old.migrate();
        assert_eq!(old.interface.address.as_deref(), Some("Sir"));
        assert_eq!(JaiConfig::default().interface.address, None);
        let mut chosen: JaiConfig = serde_json::from_str(r#"{ "config_version": 29, "interface": { "address": "Max" } }"#).unwrap();
        chosen.migrate();
        assert_eq!(chosen.interface.address.as_deref(), Some("Max"));
    }

    #[test]
    fn the_screen_is_recorded_only_once_sir_switches_it_on() {
        let mut old: JaiConfig = serde_json::from_str(r#"{ "config_version": 28, "features": { "replay_enabled": true } }"#).unwrap();
        old.migrate();
        assert!(!old.features.replay_enabled, "the old default stops");
        let mut his: JaiConfig = serde_json::from_str(r#"{ "config_version": 29, "features": { "replay_enabled": true } }"#).unwrap();
        his.migrate();
        assert!(his.features.replay_enabled, "switched on since: his");
        assert!(!JaiConfig::default().features.replay_enabled);
    }

    #[test]
    fn old_configs_get_the_v11_latency_tuning_but_keep_a_custom_prompt() {
        let v4 = r#"{ "config_version": 4, "silence_hangover_ms": 350, "history_turns": 15, "num_ctx": 8192,
                      "whisper_initial_prompt": "JAI, Sir's own words." }"#;
        let mut cfg: JaiConfig = serde_json::from_str(v4).expect("v4 config parses");
        cfg.migrate();
        assert_eq!(cfg.silence_hangover_ms, 450);
        assert_eq!(cfg.history_turns, 20);
        assert_eq!(cfg.whisper_initial_prompt, "JAI, Sir's own words.");
        for version in [4, 5, 8, 10] {
            let raw = format!(r#"{{ "config_version": {version}, "whisper_beam_size": 3, "silence_hangover_ms": 750, "whisper_min_audio_ctx": 256 }}"#);
            let mut cfg: JaiConfig = serde_json::from_str(&raw).unwrap();
            cfg.migrate();
            assert_eq!((cfg.whisper_beam_size, cfg.whisper_min_audio_ctx, cfg.silence_hangover_ms), (2, 128, 450), "v{version}");
        }
        // v11 files (no prompt, greedy) get the name prompt and the beam back.
        let v11 = r#"{ "config_version": 11, "whisper_initial_prompt": "", "whisper_beam_size": 1 }"#;
        let mut cfg: JaiConfig = serde_json::from_str(v11).unwrap();
        cfg.migrate();
        assert_eq!((cfg.whisper_initial_prompt.as_str(), cfg.whisper_beam_size), (WHISPER_DOMAIN_PROMPT, 2));
        let v10 = r#"{ "config_version": 10, "active_conversation_window_secs": 45, "features": { "replay_fps": 12.0 } }"#;
        let mut cfg: JaiConfig = serde_json::from_str(v10).unwrap();
        cfg.migrate();
        cfg.sanitize();
        assert_eq!(cfg.active_conversation_window_secs, 5);
        assert_eq!(cfg.features.replay_fps, 5.0);
        assert!(cfg.short_command_hangover_ms <= cfg.silence_hangover_ms);
    }

    #[test]
    fn v7_config_gets_the_follow_up_window_and_the_film_voice() {
        let v7 = r#"{ "config_version": 7, "active_conversation_window_secs": 8, "kokoro_voice": "bm_george", "kokoro_speed": 1.0, "wake_word_required": false }"#;
        let mut cfg: JaiConfig = serde_json::from_str(v7).unwrap();
        cfg.migrate();
        cfg.sanitize();
        assert_eq!(cfg.active_conversation_window_secs, 5);
        assert_eq!(cfg.kokoro_voice, crate::tts::JAI_VOICE);
        assert!((cfg.kokoro_speed - crate::tts::JAI_VOICE_SPEED).abs() < 1e-6);
        assert!(cfg.addressee_detection, "on by default for files that predate it");
        assert!(!cfg.wake_word_required, "Sir's own choice stays");
        let custom = r#"{ "config_version": 7, "active_conversation_window_secs": 90, "kokoro_voice": "bf_emma", "kokoro_speed": 1.2 }"#;
        let mut cfg: JaiConfig = serde_json::from_str(custom).unwrap();
        cfg.migrate();
        assert_eq!((cfg.active_conversation_window_secs, cfg.kokoro_voice.as_str()), (5, "bf_emma"));
        assert!((cfg.kokoro_speed - 1.2).abs() < 1e-6);
    }

    #[test]
    fn v14_config_moves_to_the_movie_voice_and_its_tempo() {
        let v14 = r#"{ "config_version": 14, "kokoro_voice": "bm_fable:0.45+bm_george:0.4+bm_lewis:0.15", "kokoro_speed": 1.06 }"#;
        let mut cfg: JaiConfig = serde_json::from_str(v14).unwrap();
        cfg.migrate();
        assert_eq!(cfg.kokoro_voice, crate::tts::JAI_VOICE);
        assert!((cfg.kokoro_speed - crate::tts::JAI_VOICE_SPEED).abs() < 1e-6, "0.98× since v17");
        assert!(cfg.interface.fullscreen, "v16: the HUD board starts fullscreen");
        // v16 → v17: the stock 1.04× film tempo becomes the unhurried 0.98×, the old blend the alias.
        let v16 = r#"{ "config_version": 16, "kokoro_voice": "bm_fable:0.62+bm_george:0.28+bm_lewis:0.10", "kokoro_speed": 1.04 }"#;
        let mut cfg: JaiConfig = serde_json::from_str(v16).unwrap();
        cfg.migrate();
        assert_eq!(cfg.kokoro_voice, crate::tts::JAI_VOICE);
        assert!((cfg.kokoro_speed - 0.98).abs() < 1e-6);
        assert_eq!(cfg.config_version, CONFIG_VERSION);
        // Leaving fullscreen afterwards sticks.
        let windowed = r#"{ "config_version": 16, "interface": { "fullscreen": false } }"#;
        let mut cfg: JaiConfig = serde_json::from_str(windowed).unwrap();
        cfg.migrate();
        assert!(!cfg.interface.fullscreen);
        let custom = r#"{ "config_version": 14, "kokoro_voice": "bf_emma", "kokoro_speed": 1.2 }"#;
        let mut cfg: JaiConfig = serde_json::from_str(custom).unwrap();
        cfg.migrate();
        assert_eq!(cfg.kokoro_voice, "bf_emma", "Sir's own voice stays");
        assert!((cfg.kokoro_speed - 1.2).abs() < 1e-6);
    }

    #[test]
    fn v9_config_moves_to_kokoro_v1_only_when_installed() {
        let v9 = r#"{ "config_version": 9, "kokoro_model_path": "models/kokoro-v0_19.onnx", "kokoro_voices_archive_path": "models/voices_npz.bin" }"#;
        let mut cfg: JaiConfig = serde_json::from_str(v9).unwrap();
        cfg.upgrade_kokoro(false);
        assert_eq!(cfg.kokoro_model_path, "models/kokoro-v0_19.onnx", "nothing to upgrade to");
        cfg.upgrade_kokoro(true);
        assert_eq!((cfg.kokoro_model_path.as_str(), cfg.kokoro_voices_archive_path.as_str()), (crate::models::KOKORO_V1_MODEL, crate::models::KOKORO_V1_VOICES));
        let custom = r#"{ "config_version": 9, "kokoro_model_path": "D:/my/kokoro-custom.onnx", "kokoro_voices_archive_path": "D:/my/voices.bin" }"#;
        let mut cfg: JaiConfig = serde_json::from_str(custom).unwrap();
        cfg.upgrade_kokoro(true);
        assert_eq!(cfg.kokoro_model_path, "D:/my/kokoro-custom.onnx", "Sir's own model stays");
    }

    #[test]
    fn v8_config_gets_the_v9_voice_and_the_stark_window() {
        let v8 = r#"{ "config_version": 8, "kokoro_voice": "bm_george:0.45+bm_fable:0.35+bm_lewis:0.2", "kokoro_speed": 1.06, "interface": { "frameless": false } }"#;
        let mut cfg: JaiConfig = serde_json::from_str(v8).unwrap();
        cfg.migrate();
        assert_eq!(cfg.kokoro_voice, crate::tts::JAI_VOICE);
        assert!((cfg.kokoro_speed - crate::tts::JAI_VOICE_SPEED).abs() < 1e-6);
        assert!(cfg.interface.frameless, "the custom title bar");
        let custom = r#"{ "config_version": 8, "kokoro_voice": "bf_emma", "kokoro_speed": 1.2 }"#;
        let mut cfg: JaiConfig = serde_json::from_str(custom).unwrap();
        cfg.migrate();
        assert_eq!(cfg.kokoro_voice, "bf_emma");
        assert!((cfg.kokoro_speed - 1.2).abs() < 1e-6);
    }

    #[test]
    fn whisper_runs_with_the_domain_prompt_and_the_short_command_cutoff() {
        let cfg = JaiConfig::default();
        assert_eq!(cfg.whisper_initial_prompt, WHISPER_DOMAIN_PROMPT);
        // Short: a long vocabulary list makes Whisper invent words on quiet audio.
        assert!(cfg.whisper_initial_prompt.split_whitespace().count() <= 20);
        assert!(cfg.whisper_initial_prompt.contains("core"), "\"core\" is primed");
        assert_eq!(cfg.whisper_model_path, "models/ggml-small.bin");
        assert!(cfg.short_command_hangover_ms < cfg.silence_hangover_ms);
        // (A machine with fewer than four real cores, GitHub's, gets all it has.)
        let threads = cfg.whisper_thread_count() as usize;
        assert!((4..=8).contains(&threads) || threads == physical_cores(), "{threads} threads on {} cores", physical_cores());
    }
}
