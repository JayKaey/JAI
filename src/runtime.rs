//! Built-in LLM engine.
//!
//! JAI ships llama.cpp's server in `runtime/llama` and runs it as a hidden child process on a
//! private localhost port. It answers on the processor alone: no graphics card is needed.
//!
//! * Windows: the engine runs inside a job object, so it dies with JAI — even after a crash.
//! * The model is one GGUF file in `models/llm`; a missing one is fetched from Hugging Face,
//!   taken up again where an earlier download stopped.
//! * A crashed engine is restarted automatically.
//! * It keeps three prompts warm, one per slot (`SLOT_*`): the router's, the conversation's
//!   and one for everything else, so that none of them throws another's cache away.

use crate::config::JaiConfig;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tracing::{info, warn};

const MAX_RESTARTS: u32 = 5;
/// A crash this long after the last begins a new row.
const CRASHES_APART: Duration = Duration::from_secs(600);

/// The engine's crashes in a row: how many, and when the last was.
#[derive(Default)]
struct Crashes(u32, Option<Instant>);

impl Crashes {
    /// One more: whether it is started again.
    fn again(&mut self, now: Instant) -> bool {
        let row = if self.1.is_some_and(|last| now - last < CRASHES_APART) { self.0 } else { 0 };
        *self = Self(row + 1, Some(now));
        self.0 <= MAX_RESTARTS
    }
}
/// The prompt a request continues (its `id_slot`): which order a sentence is (`examples`), …
pub const SLOT_ROUTE: u32 = 0;
/// … the conversation, …
pub const SLOT_TALK: u32 = 1;
/// … and everything else (a summary, a translation, a JSON extraction).
pub const SLOT_SIDE: u32 = 2;
const SLOTS: u32 = 3;
/// Inside the phone: what the engine has read of each slot's beginning, a file for each (some 70 MB).
const READ_BEFORE: &str = "read_before";
/// How long the engine may take to load the model (a cold disk reads 1.3 GB slowly).
const LOAD_WINDOW: Duration = Duration::from_secs(120);
/// How long the leading engine may take to its first words; then his own answers.
const LEADER_WINDOW: Duration = Duration::from_secs(20);
/// The stock models as they were when they were chosen (the voice brain's two and the Workshop's
/// two): the revision of its repository each is fetched at, and the file's SHA-256. What does
/// not match is thrown away: whoever holds a repository tomorrow sends nothing JAI would load.
const PINNED: &[(&str, &str, &str)] = &[
    (crate::config::PRIMARY_MODEL, "f6d5376be1edb4d416d56da11e5397a961aca8ae", "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223"),
    (crate::config::LARGER_MODEL, "e87f176479d0855a907a41277aca2f8ee7a09523", "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4"),
    (crate::config::WORKSHOP_MODEL, "0f80fb29e615e72e1361b5db2436ff7980a7043f", "fff248f2de2483c2c2a363c697cf8aec5f245baabdabf06679d3eb9f7824d7b8"),
    (crate::config::WORKSHOP_SMALL_MODEL, "64b0493d34a5ca4c1b4ad67bb99b41d74b4f07d6", "14963c6830ae8287ad42a53c0fd87ca9fc67a8de8da1d18e3a076a348e96a32f"),
];

/// A stock model's pinned revision and SHA-256.
fn pinned(spec: &str) -> Option<(&'static str, &'static str)> {
    PINNED.iter().find(|p| p.0 == spec.trim()).map(|p| (p.1, p.2))
}

/// How an engine runs: the voice brain's (`voice`) or the Workshop's (`workshop::profile`).
#[derive(Debug, Clone)]
pub struct Profile {
    /// Its program's folder (`runtime/llama`).
    pub engine_dir: PathBuf,
    pub models_dir: PathBuf,
    /// The model it starts with: "owner/repository/file.gguf" on Hugging Face, or a file of
    /// `models_dir` (`LlmRuntime::model` is the one in use).
    pub model: String,
    /// Tokens of context per slot, and how many slots.
    pub ctx: u32,
    pub slots: u32,
    /// Threads (0: its own choice, the processor's cores).
    pub threads: u32,
    /// The port it tries first.
    pub port: u16,
    /// The rest of its command line.
    pub args: Vec<String>,
    /// Its log, beside `jai.log`.
    pub log: &'static str,
    /// How long loading may take.
    pub load_window: Duration,
    /// Below everything Sir does, so a game keeps every core: Linux `SCHED_IDLE`, Windows' idle
    /// class (else a little below him).
    pub idle: bool,
    /// Where it computes, as the HUD says it ("on the processor").
    pub place: &'static str,
}

impl Profile {
    /// The voice brain: one window per slot, and a model that can reason does so only when asked
    /// to. The engine keeps prompts it has read in memory to answer a repeated one at once: up
    /// to 8 GB as it comes, a quarter of one here (a few dozen of his short prompts).
    pub fn voice(cfg: &JaiConfig) -> Self {
        // (An iPhone ends an app that takes too much: there the engine reads the weights where they lie, and keeps less of what
        // it has read. Measured: 390 MB of its own instead of 1130, as fast as before.)
        // (There it also reads in small steps, so that it is out of the way at once when Sir speaks, and no thread of it runs idle.)
        let (keeps, reads): (&[&str], [&str; 4]) = if crate::platform::inside() {
            (&["--cache-ram", "0", "--no-repack", "--ctx-checkpoints", "2", "--poll", "0"], ["-b", "128", "-ub", "128"])
        } else {
            (&["--cache-ram", "256"], ["-b", "512", "-ub", "256"])
        };
        // (What it has read is kept from one start to the next: a phone ends the app again and again, and on a PC reading it took
        // every core for four seconds at each start.)
        let kept = Some(absolute(Path::new(READ_BEFORE))).filter(|dir| !cfg!(test) && std::fs::create_dir_all(dir).is_ok()).map(|dir| ["--slot-save-path".to_string(), format!("{}/", dir.display())]);
        Self {
            engine_dir: PathBuf::from(&cfg.llm_runtime_dir),
            models_dir: PathBuf::from(&cfg.llm_models_dir),
            model: cfg.primary_model.clone(),
            ctx: cfg.num_ctx,
            slots: SLOTS,
            threads: cfg.num_thread,
            port: cfg.llm_port,
            args: [&["--no-webui", "--reasoning", "off"], keeps, &["-fa", "on", "-ctk", "q8_0", "-ctv", "q8_0"], &reads].concat().into_iter().map(String::from).chain(kept.into_iter().flatten()).collect(),
            log: "jai-llm.log",
            load_window: LOAD_WINDOW,
            idle: false,
            place: "on the processor",
        }
    }
}

/// Whether a phone with this much memory has no room for the language model beside his ears and
/// voice: Android ended him over and over with it on a 6 GB phone (2026-12-06). 8 GB phones
/// report a little over 7 GiB.
fn phone_lacks_room(total: u64) -> bool {
    total < 7 << 30
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Starting,
    Installing,
    Ready,
    Unavailable,
}

#[derive(Debug, Clone)]
pub struct EngineStatus {
    pub phase: Phase,
    /// Shown in the HUD, e.g. "built-in engine · 127.0.0.1:11435".
    pub detail: String,
}

pub struct LlmRuntime {
    url: String,
    /// The engine that answers in this one's place (`larger_mind`).
    leader: Mutex<Option<Arc<LlmRuntime>>>,
    port: u16,
    /// The engine's program; `None` when the runtime folder holds none.
    engine: Option<PathBuf>,
    models_dir: PathBuf,
    /// The model in use: "owner/repository/file.gguf" on Hugging Face, or a file of `models/llm`.
    model: Mutex<String>,
    profile: Profile,
    log_path: PathBuf,
    status: watch::Sender<EngineStatus>,
    child: Mutex<Option<Child>>,
    #[cfg(windows)]
    job: Option<job::Job>,
    install_lock: tokio::sync::Mutex<()>,
    stopping: AtomicBool,
    /// A deliberate restart (`restart_engine`) is running: the watchdog stays out of it.
    restarting: AtomicBool,
    client: reqwest::Client,
}

impl LlmRuntime {
    /// Starts the voice brain's engine in the background; `wait_ready`/`settled` tell callers
    /// when it is usable.
    pub fn start(cfg: &JaiConfig) -> Arc<Self> {
        Self::start_with(cfg, Profile::voice(cfg))
    }

    /// Starts an engine as `profile` says, in the background.
    pub fn start_with(cfg: &JaiConfig, profile: Profile) -> Arc<Self> {
        let runtime = Arc::new(Self::new(cfg, profile));
        let supervisor = Arc::clone(&runtime);
        tokio::spawn(async move { supervisor.supervise().await });
        runtime
    }

    fn new(cfg: &JaiConfig, profile: Profile) -> Self {
        let port = free_port(profile.port);
        let (status, _) = watch::channel(EngineStatus { phase: Phase::Starting, detail: "starting the language engine…".into() });
        Self {
            url: format!("http://127.0.0.1:{port}"),
            leader: Mutex::new(None),
            port,
            engine: engine_binary(&profile.engine_dir).map(|p| absolute(&p)),
            models_dir: absolute(&profile.models_dir),
            model: Mutex::new(profile.model.clone()),
            log_path: Path::new(&cfg.log_file).with_file_name(profile.log),
            profile,
            status,
            child: Mutex::new(None),
            #[cfg(windows)]
            job: job::Job::kill_on_close(),
            install_lock: tokio::sync::Mutex::new(()),
            stopping: AtomicBool::new(false),
            restarting: AtomicBool::new(false),
            client: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(3))
                .read_timeout(Duration::from_secs(300))
                .no_proxy()
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    /// This engine's own address (`post` sends to the one that leads).
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The engine that answers in this one's place, if one does.
    pub fn leader(&self) -> Option<Arc<LlmRuntime>> {
        self.leader.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// From now on `leader` answers in this one's place (none: it answers itself).
    pub fn led_by(&self, leader: Option<Arc<LlmRuntime>>) {
        let now = leader.is_some();
        let was = std::mem::replace(&mut *self.leader.lock().unwrap_or_else(|e| e.into_inner()), leader);
        if was.is_some() != now {
            info!("[LLM] '{}' answers from here on", self.answers_with());
            if self.status().phase == Phase::Ready {
                self.set_status(Phase::Ready, self.ready_detail());
            }
        }
    }

    /// The model that answers now, by its file's name.
    pub fn answers_with(&self) -> String {
        model_file(&self.leader().map_or_else(|| self.model(), |leader| leader.model())).trim_end_matches(".gguf").to_string()
    }

    /// Sends one request to the engine that leads, else to this one. A leader that does not take
    /// it loses the lead, and this one gets the request.
    pub async fn post(&self, client: &reqwest::Client, body: &Value, timeout: Option<Duration>) -> reqwest::Result<reqwest::Response> {
        let send = |url: &str| {
            let mut request = client.post(format!("{url}/v1/chat/completions")).json(body);
            if let Some(limit) = timeout {
                request = request.timeout(limit);
            }
            request.send()
        };
        if let Some(leader) = self.leader() {
            let why = match tokio::time::timeout(timeout.unwrap_or(LEADER_WINDOW), send(leader.url())).await {
                Ok(Ok(resp)) if resp.status().is_success() => return Ok(resp),
                Ok(Ok(resp)) => format!("HTTP {}", resp.status()),
                Ok(Err(e)) => e.to_string(),
                Err(_) => "no answer in time".into(),
            };
            warn!("[LLM] The leading engine did not take a request ({why}): his own does");
            self.led_by(None);
        }
        send(&self.url).await
    }

    /// A request about a slot and what it has read, and the engine's answer.
    async fn about_slots(&self, path: &str, body: Value) -> Result<Value, String> {
        let answer = self.client.post(format!("{}{path}", self.url)).json(&body).timeout(Duration::from_secs(120)).send().await.map_err(|e| e.to_string())?;
        if answer.status().is_success() { answer.json().await.map_err(|e| e.to_string()) } else { Err(format!("HTTP {}", answer.status())) }
    }

    /// The file that keeps what the engine has read of `system`, with which the requests to this slot begin.
    fn read_before(&self, slot: u32, system: &str) -> String {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        // (By the engine that read it, not by his own version: after an update the words are mostly the same. In the app the engine is
        // built in.)
        let by = if crate::platform::inside() { env!("CARGO_PKG_VERSION") } else { crate::installer::ENGINE.0 };
        std::hash::Hash::hash(&(system, self.model(), by), &mut hasher);
        format!("{slot}-{:016x}.slot", std::hash::Hasher::finish(&hasher))
    }

    /// The engine takes up what it had read of it before the app ended, in a moment. (Measured on four cores: 23 ms instead of 8 s for a
    /// thousand tokens.) Whether there was any.
    pub async fn recalls(&self, slot: u32, system: &str) -> bool {
        let file = self.read_before(slot, system);
        Path::new(READ_BEFORE).join(&file).is_file() && self.about_slots(&format!("/slots/{slot}?action=restore"), json!({ "filename": file })).await.is_ok_and(|did| did["n_restored"].as_u64() > Some(0))
    }

    /// … or reads it now, and keeps that for the next time.
    pub async fn learns(&self, slot: u32, system: &str) -> Result<(), String> {
        let file = self.read_before(slot, system);
        // (The system's block alone: whatever Sir says after it, nothing has to be taken back.)
        let whole = self.about_slots("/apply-template", json!({ "messages": [{ "role": "system", "content": system }, { "role": "user", "content": "Good day." }] })).await?;
        let whole = whole["prompt"].as_str().unwrap_or("");
        let block = whole.rfind("<|im_start|>user").map(|at| &whole[..at]).filter(|block| !block.is_empty()).ok_or("the model's template has no such block")?;
        self.about_slots("/completion", json!({ "prompt": block, "n_predict": 0, "cache_prompt": true, "id_slot": slot })).await?;
        self.about_slots(&format!("/slots/{slot}?action=save"), json!({ "filename": file })).await?;
        // (What was read for other words, or by another engine, is of no use any more.)
        for old in std::fs::read_dir(READ_BEFORE).into_iter().flatten().flatten().filter(|old| old.file_name().to_str().is_some_and(|other| other.starts_with(&format!("{slot}-")) && other != file)) {
            let _ = std::fs::remove_file(old.path());
        }
        Ok(())
    }

    /// Whether it works on a request.
    pub async fn is_writing(&self) -> bool {
        let slots = self.client.get(format!("{}/slots", self.url)).timeout(Duration::from_secs(1)).send().await;
        let Ok(slots) = slots else { return false };
        slots.json::<Value>().await.is_ok_and(|slots| slots.as_array().is_some_and(|slots| slots.iter().any(|slot| slot["is_processing"] == true)))
    }

    /// Whether it was told to end (he quits).
    pub fn stopped(&self) -> bool {
        self.stopping.load(Ordering::Acquire)
    }

    /// The model in use, as the settings name it.
    pub fn model(&self) -> String {
        self.model.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn status(&self) -> EngineStatus {
        self.status.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<EngineStatus> {
        self.status.subscribe()
    }

    fn set_status(&self, phase: Phase, detail: impl Into<String>) {
        self.status.send_replace(EngineStatus { phase, detail: detail.into() });
    }

    fn ready_detail(&self) -> String {
        format!("built-in engine · {} · {}", self.answers_with(), self.leader().map_or(self.profile.place, |leader| leader.profile.place))
    }

    /// Ok once the engine can serve requests. Waits while it is starting; fails fast while a
    /// model is being installed or when the engine is unavailable.
    pub async fn wait_ready(&self, timeout: Duration) -> Result<(), EngineStatus> {
        let mut rx = self.status.subscribe();
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let status = rx.borrow_and_update().clone();
            match status.phase {
                Phase::Ready => return Ok(()),
                Phase::Installing | Phase::Unavailable => return Err(status),
                Phase::Starting => {}
            }
            if !matches!(tokio::time::timeout_at(deadline, rx.changed()).await, Ok(Ok(()))) {
                return Err(status);
            }
        }
    }

    /// Waits until start-up has settled (ready or failed). True when the engine is ready.
    pub async fn settled(&self) -> bool {
        let mut rx = self.status.subscribe();
        loop {
            match rx.borrow_and_update().phase {
                Phase::Ready => return true,
                Phase::Unavailable => return false,
                Phase::Starting | Phase::Installing => {}
            }
            if rx.changed().await.is_err() {
                return false;
            }
        }
    }

    async fn supervise(self: Arc<Self>) {
        let Some(engine) = self.engine.clone() else {
            warn!("[LLM] No language engine in the runtime folder");
            self.set_status(Phase::Unavailable, "the language engine is missing (runtime/llama)");
            return;
        };
        let started = Instant::now();
        self.set_status(Phase::Starting, "starting the built-in engine…");
        match self.launch(&engine).await {
            Ok(()) => {
                info!("[LLM] Built-in engine running at {} with '{}' ({} ms)", self.url, model_file(&self.model()), started.elapsed().as_millis());
                self.set_status(Phase::Ready, self.ready_detail());
            }
            // (Looked after all the same: a reboot may bring it up later.)
            Err(e) => {
                warn!("[LLM] Built-in engine failed: {e}");
                self.end_engine();
                self.set_status(Phase::Unavailable, format!("built-in engine failed: {e}"));
            }
        }
        self.watchdog(&engine).await;
    }

    /// Fetches the model if it is missing, spawns the engine and waits until it answers.
    async fn launch(&self, engine: &Path) -> Result<(), String> {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            let mut system = sysinfo::System::new();
            system.refresh_memory();
            if phone_lacks_room(system.total_memory()) {
                return Err("this phone has too little memory for the language model".into());
            }
        }
        let model = self.fetch_model().await?;
        // (Stopped while the model came: a game started, or the job was stopped. No engine now.)
        if self.stopping.load(Ordering::Acquire) {
            return Err("stopped".into());
        }
        // (Inside the phone his ears and his voice come first: they are what an order needs.)
        let began = Instant::now();
        while crate::platform::inside() && !crate::phone_self::hears_and_speaks() {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        crate::phone_self::took("his ears and his voice are there", began);
        self.set_status(Phase::Starting, "starting the built-in engine…");
        self.spawn_engine(engine, &model)?;
        self.wait_healthy(self.profile.load_window).await
    }

    /// Ends the engine, if one is there.
    fn end_engine(&self) -> bool {
        let Some(mut child) = self.child.lock().unwrap_or_else(|e| e.into_inner()).take() else { return false };
        let _ = child.kill();
        let _ = child.wait();
        true
    }

    /// Restarts the engine if it stops unexpectedly (out of memory, a crash).
    async fn watchdog(&self, engine: &Path) {
        let mut crashes = Crashes::default();
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if self.stopping.load(Ordering::Acquire) {
                return;
            }
            if self.restarting.load(Ordering::Acquire) {
                crashes = Crashes::default();
                continue;
            }
            let Some(exit) = self.exit_status() else { continue };
            // JAI began to quit while this tick ran: the engine's exit (even status 0) is the shutdown's.
            if self.stopping.load(Ordering::Acquire) {
                return;
            }
            if !crashes.again(Instant::now()) {
                warn!("[LLM] The built-in engine keeps stopping ({exit}); giving up. See {}", self.log_path.display());
                self.end_engine();
                self.set_status(Phase::Unavailable, format!("the engine keeps stopping ({exit})"));
                continue;
            }
            warn!("[LLM] The built-in engine stopped unexpectedly ({exit}); restarting it ({}/{MAX_RESTARTS}).", crashes.0);
            self.set_status(Phase::Starting, "restarting the built-in engine…");
            match self.launch(engine).await {
                Ok(()) => self.set_status(Phase::Ready, self.ready_detail()),
                Err(e) => {
                    warn!("[LLM] Restart failed: {e}");
                    // (One that never answered is still there: ended, so that the next look finds it.)
                    if let Some(child) = self.child.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                        let _ = child.kill();
                    }
                }
            }
        }
    }

    /// The model's file; downloaded first when it is not in `models/llm` yet.
    async fn fetch_model(&self) -> Result<PathBuf, String> {
        let spec = self.model();
        let name = model_file(&spec).to_string();
        let path = self.models_dir.join(&name);
        if path.is_file() {
            return Ok(path);
        }
        while !crate::platform::may_fetch() && !self.stopped() {
            self.set_status(Phase::Installing, "it comes over the Wi-Fi at home");
            tokio::time::sleep(Duration::from_secs(5)).await;
            if path.is_file() {
                return Ok(path);
            }
        }
        let url = model_url(&spec).ok_or_else(|| format!("'{spec}' is not in {}", self.models_dir.display()))?;
        std::fs::create_dir_all(&self.models_dir).map_err(|e| format!("{}: {e}", self.models_dir.display()))?;
        let part = self.models_dir.join(format!("{name}.part"));
        let have = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        info!("[LLM] Downloading '{name}' from {url}{}", if have > 0 { format!(" (from {} MB on)", have / 1_000_000) } else { String::new() });
        self.set_status(Phase::Installing, format!("downloading {name}…"));
        let mut request = self.client.get(&url);
        if have > 0 {
            request = request.header("Range", format!("bytes={have}-"));
        }
        let resp = request.send().await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("HTTP {} for {url}", resp.status()));
        }
        // 206: the server sends the rest. 200: it sends the whole file again.
        let resumed = resp.status().as_u16() == 206;
        let mut done = if resumed { have } else { 0 };
        let total = resp.content_length().map(|n| n + done);
        let mut file = std::fs::OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(&part).map_err(|e| format!("{}: {e}", part.display()))?;
        let mut stream = resp.bytes_stream();
        let mut last_report = Instant::now();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("the download stopped ({e}); it goes on from there at the next start"))?;
            // (A game started: the line is its own, and the next engine goes on with this file.)
            if self.stopped() {
                return Err("stopped".into());
            }
            file.write_all(&chunk).map_err(|e| format!("{}: {e}", part.display()))?;
            done += chunk.len() as u64;
            if let Some(total) = total.filter(|t| *t > 0 && last_report.elapsed() > Duration::from_secs(2)) {
                last_report = Instant::now();
                let pct = done * 100 / total;
                self.set_status(Phase::Installing, format!("downloading {name} — {pct} % of {:.1} GB", total as f64 / 1e9));
                info!("[LLM]   {name}: {pct} % ({:.0}/{:.0} MB)", done as f64 / 1e6, total as f64 / 1e6);
            }
        }
        drop(file);
        if total.is_some_and(|t| done < t) {
            return Err("the download ended early; it goes on from there at the next start".into());
        }
        let checked = part.clone();
        let want = pinned(&spec).map(|(_, sha)| sha);
        // (Hashing gigabytes takes seconds: off the runtime's threads.)
        let sound = tokio::task::spawn_blocking(move || is_gguf(&checked) && want.is_none_or(|want| crate::installer::sha256(&checked).is_ok_and(|sum| sum == want))).await.unwrap_or(false);
        if !sound {
            let _ = std::fs::remove_file(&part);
            return Err(format!("what {url} sent is not the model: it is thrown away"));
        }
        std::fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))?;
        info!("[LLM] '{name}' downloaded ({:.0} MB)", done as f64 / 1e6);
        Ok(path)
    }

    #[cfg(target_os = "ios")]
    fn spawn_engine(&self, _: &Path, model: &Path) -> Result<(), String> {
        crate::ios_inside::start_engine(command_line(&self.profile, self.port, model))
    }

    #[cfg(not(target_os = "ios"))]
    fn spawn_engine(&self, engine: &Path, model: &Path) -> Result<(), String> {
        let log = std::fs::File::create(&self.log_path).map_err(|e| format!("{}: {e}", self.log_path.display()))?;
        let log_err = log.try_clone().map_err(|e| e.to_string())?;
        let dir = engine.parent().unwrap_or(Path::new("."));
        let mut cmd = Command::new(engine);
        cmd.args(command_line(&self.profile, self.port, model)).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::from(log)).stderr(Stdio::from(log_err));
        // Settings of a llama.cpp of Sir's own must not leak into the private engine.
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_ascii_uppercase().starts_with("LLAMA_") {
                cmd.env_remove(&key);
            }
        }
        // (Its libraries stand beside it.)
        #[cfg(not(windows))]
        cmd.env("LD_LIBRARY_PATH", dir);
        // He thinks on every core for a few seconds at a time, and below everything Sir is doing:
        // a game, a video or a build keeps the processor, and he takes what they leave (on an
        // idle PC, all of it). An idle engine takes only what every other program leaves. No
        // console window.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;
            cmd.creation_flags(CREATE_NO_WINDOW | if self.profile.idle { IDLE_PRIORITY_CLASS } else { BELOW_NORMAL_PRIORITY_CLASS });
        }
        #[cfg(target_os = "linux")]
        tie_to_me(&mut cmd, self.profile.idle);
        let child = cmd.spawn().map_err(|e| format!("{}: {e}", engine.display()))?;
        #[cfg(windows)]
        if !self.job.as_ref().is_some_and(|job| job.assign(&child)) {
            warn!("[LLM] Could not tie the engine to JAI's lifetime (job object).");
        }
        *self.child.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
        Ok(())
    }

    fn exit_status(&self) -> Option<String> {
        let mut guard = self.child.lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_mut()?.try_wait() {
            Ok(Some(status)) => Some(status.to_string()),
            _ => None,
        }
    }

    /// Waits until the engine has loaded the model (`/health` answers 503 until then).
    async fn wait_healthy(&self, timeout: Duration) -> Result<(), String> {
        let started = Instant::now();
        loop {
            let probe = self.client.get(format!("{}/health", self.url)).timeout(Duration::from_millis(800)).send().await;
            if probe.is_ok_and(|r| r.status().is_success()) {
                return Ok(());
            }
            if let Some(exit) = self.exit_status() {
                return Err(format!("the engine stopped ({exit}): {}", log_tail(&self.log_path, 3)));
            }
            if started.elapsed() > timeout {
                return Err(format!("the engine did not answer within {} s", timeout.as_secs()));
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    /// The model files in `models/llm`.
    pub fn list_models(&self) -> Vec<String> {
        let mut found: Vec<String> = std::fs::read_dir(&self.models_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.to_lowercase().ends_with(".gguf"))
            .collect();
        found.sort();
        found
    }

    /// Sir picked another model: it is fetched if need be and the engine starts again with it.
    pub async fn ensure_model(&self, name: &str) -> Result<(), String> {
        let _guard = self.install_lock.lock().await;
        if self.model() == name && self.status().phase == Phase::Ready {
            return Ok(());
        }
        *self.model.lock().unwrap_or_else(|e| e.into_inner()) = name.to_string();
        self.restart_engine().await
    }

    /// One request outside the conversation (a summary, a translation, a JSON extraction): the
    /// reply's text. It has a slot of its own, so the conversation's prompt stays warm.
    pub async fn ask(&self, messages: Value, json_only: bool, max_tokens: i32, temperature: f64, timeout: Duration) -> Result<String, String> {
        let mut body = json!({ "messages": messages, "max_tokens": max_tokens, "temperature": temperature, "stream": false, "cache_prompt": true, "id_slot": SLOT_SIDE });
        if json_only {
            body["response_format"] = json!({ "type": "json_object" });
        }
        self.answer(&body, timeout).await
    }

    /// The reply to one request as it stands.
    pub async fn answer(&self, body: &Value, timeout: Duration) -> Result<String, String> {
        let resp = self.post(&self.client, body, Some(timeout)).await.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            let status = resp.status();
            return Err(format!("HTTP {status}: {}", resp.text().await.unwrap_or_default().chars().take(300).collect::<String>()));
        }
        let reply: Value = resp.json().await.map_err(|e| e.to_string())?;
        Ok(reply["choices"][0]["message"]["content"].as_str().unwrap_or("").trim().to_string())
    }

    /// Kills the built-in engine and starts it fresh (`llm_reboot`, another model).
    pub async fn restart_engine(&self) -> Result<(), String> {
        let Some(engine) = self.engine.clone() else {
            return Err("the language engine is missing (runtime/llama)".into());
        };
        if self.restarting.swap(true, Ordering::AcqRel) {
            return Err("the engine is already restarting".into());
        }
        self.end_engine();
        self.set_status(Phase::Starting, "rebooting the built-in engine…");
        let result = self.launch(&engine).await;
        match &result {
            Ok(()) => {
                info!("[LLM] Built-in engine restarted at {} with '{}'", self.url, model_file(&self.model()));
                self.set_status(Phase::Ready, self.ready_detail());
            }
            Err(e) => {
                warn!("[LLM] The engine did not come back: {e}");
                self.set_status(Phase::Unavailable, format!("restart failed: {e}"));
            }
        }
        self.restarting.store(false, Ordering::Release);
        result
    }

    /// Stops the engine (also happens automatically when JAI exits).
    pub fn shutdown(&self) {
        self.stopping.store(true, Ordering::Release);
        if self.end_engine() {
            info!("[LLM] Language engine stopped.");
        }
    }
}

impl Drop for LlmRuntime {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// The engine executable inside `dir` (`runtime/llama`).
pub fn engine_binary(dir: &Path) -> Option<PathBuf> {
    // (A part of the app: `ios_inside`.)
    if cfg!(target_os = "ios") {
        return Some(dir.join("inside"));
    }
    // The phone: Android lets him start a program only from where it unpacked the app's own.
    #[cfg(target_os = "android")]
    let (_, dir, names) = (dir, crate::android::programs()?, ["libllama-server.so"]);
    #[cfg(not(target_os = "android"))]
    let names: &[&str] = if cfg!(windows) { &["llama-server.exe"] } else { &["llama-server", "bin/llama-server"] };
    names.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

/// The file a model is kept as in `models/llm`: the last part of its name.
pub fn model_file(spec: &str) -> &str {
    spec.trim().rsplit(['/', '\\']).next().unwrap_or(spec)
}

/// An engine's command line after its program: the model, its private port, one window per
/// slot, then the profile's own arguments.
fn command_line(profile: &Profile, port: u16, model: &Path) -> Vec<std::ffi::OsString> {
    let mut line: Vec<std::ffi::OsString> = vec!["-m".into(), model.into()];
    let (c, np) = ((profile.ctx * profile.slots).to_string(), profile.slots.to_string());
    line.extend(["--host", "127.0.0.1", "--port", &port.to_string(), "-c", &c, "-np", &np].map(Into::into));
    line.extend(profile.args.iter().map(Into::into));
    let logical = std::thread::available_parallelism().map_or(0, |n| n.get());
    if split_threads(profile, model, crate::config::physical_cores(), logical) {
        line.extend(["-t", "7", "--poll", "0", "-tb", "8"].map(Into::into));
    } else if profile.threads > 0 || cfg!(target_os = "ios") {
        let threads = if profile.threads > 0 { profile.threads as usize } else { crate::config::physical_cores() };
        line.extend(["-t".into(), threads.to_string().into()]);
    }
    line
}

// On an 8-core/16-thread desktop the stock model still needs eight workers
// to read a prompt. Seven keep up with it when generating one token at a time.
fn split_threads(profile: &Profile, model: &Path, physical: usize, logical: usize) -> bool {
    (physical, logical) == (8, 16)
        && profile.slots == SLOTS
        && matches!(profile.threads, 0 | 8)
        && model.file_name().and_then(|n| n.to_str()) == Some(model_file(crate::config::PRIMARY_MODEL))
}

/// Where a model named "owner/repository/file.gguf" is fetched from (a stock one at its
/// pinned revision); a bare file name has no source but `models/llm`. (Nothing but a plain
/// path below huggingface.co is ever asked for.)
fn model_url(spec: &str) -> Option<String> {
    let spec = spec.trim();
    let parts: Vec<&str> = spec.split('/').collect();
    let plain = |p: &&str| !p.is_empty() && !p.starts_with('.') && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let revision = pinned(spec).map_or("main", |(revision, _)| revision);
    (parts.len() == 3 && parts.iter().all(plain) && parts[2].to_lowercase().ends_with(".gguf")).then(|| format!("https://huggingface.co/{}/{}/resolve/{revision}/{}", parts[0], parts[1], parts[2]))
}

/// A GGUF file opens with those four letters (an error page saved under its name does not).
fn is_gguf(path: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && &magic == b"GGUF"
}

pub(crate) fn absolute(p: &Path) -> PathBuf {
    std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf())
}

/// First free localhost port at or after `preferred`.
fn free_port(preferred: u16) -> u16 {
    let free = |port: u16| {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        TcpStream::connect_timeout(&addr, Duration::from_millis(80)).is_err() && TcpListener::bind(addr).is_ok()
    };
    (preferred.max(1)..preferred.saturating_add(16))
        .find(|p| free(*p))
        .or_else(|| TcpListener::bind("127.0.0.1:0").ok().and_then(|l| l.local_addr().ok()).map(|a| a.port()))
        .unwrap_or(preferred)
}

fn log_tail(path: &Path, lines: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let tail: Vec<&str> = text.lines().rev().take(lines).collect();
    tail.into_iter().rev().collect::<Vec<_>>().join(" | ")
}

/// Linux: the child is killed when the thread that starts it ends, so with JAI however he ends
/// (the twin of the Windows job object), and runs a little below him. Killed, not asked: after
/// a killed JAI the engine went on computing through two SIGTERMs, for half a minute and more,
/// a core busy for no one. (`launch` runs on a runtime worker, a thread that stays.) An `idle`
/// child is scheduled only when no other program wants a core (`SCHED_IDLE`), its threads too.
#[cfg(target_os = "linux")]
fn tie_to_me(cmd: &mut Command, idle: bool) {
    use std::os::unix::process::CommandExt;
    // SAFETY: only the async-signal-safe prctl, sched_setscheduler and setpriority run between
    // fork and exec.
    unsafe {
        cmd.pre_exec(move || {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            if idle {
                libc::sched_setscheduler(0, libc::SCHED_IDLE, &libc::sched_param { sched_priority: 0 });
            }
            libc::setpriority(libc::PRIO_PROCESS as _, 0, if idle { 19 } else { 5 });
            Ok(())
        });
    }
}

#[cfg(windows)]
mod job {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };

    /// Processes in this job are killed when its last handle closes — at the latest when
    /// JAI exits or crashes.
    pub struct Job(HANDLE);

    // SAFETY: a job object handle may be used from any thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn kill_on_close() -> Option<Self> {
            // SAFETY: plain object creation; `info` outlives the call.
            unsafe {
                let handle = CreateJobObjectW(None, PCWSTR::null()).ok()?;
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let set = SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION as *const c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if set.is_err() {
                    let _ = CloseHandle(handle);
                    return None;
                }
                Some(Self(handle))
            }
        }

        pub fn assign(&self, child: &std::process::Child) -> bool {
            // SAFETY: both handles are valid for the duration of the call.
            unsafe { AssignProcessToJobObject(self.0, HANDLE(child.as_raw_handle() as isize)).is_ok() }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is owned by this struct.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_six_gigabyte_phone_goes_without_the_model() {
        // (The S21 FE as it reports itself, then what 4, 8 and 12 GB phones report.)
        assert!(phone_lacks_room(5_493_784 * 1024) && phone_lacks_room(3_800_000_000));
        assert!(!phone_lacks_room(7_700_000 * 1024) && !phone_lacks_room(11_500_000 * 1024));
    }

    /// The larger model answers while it leads; what it does not take, his own answers.
    #[tokio::test]
    async fn a_leader_that_takes_no_request_loses_the_lead() {
        use crate::llm_reboot::tests::fake_engine;
        let at = |url: String| {
            let cfg = JaiConfig::default();
            let mut engine = LlmRuntime::new(&cfg, Profile::voice(&cfg));
            engine.url = url;
            Arc::new(engine)
        };
        let ((own, took), (larger, seen), (sick, refused)) = (fake_engine(true).await, fake_engine(true).await, fake_engine(false).await);
        let count = |log: &Arc<Mutex<Vec<(String, Value)>>>| log.lock().unwrap().len();
        let (own, client) = (at(own), reqwest::Client::builder().no_proxy().build().unwrap());
        own.led_by(Some(at(larger)));
        assert!(own.post(&client, &json!({ "max_tokens": 1 }), None).await.unwrap().status().is_success());
        assert_eq!((count(&seen), count(&took), own.leader().is_some()), (1, 0, true));
        // (It fails, then it is gone: the same request is answered both times.)
        for gone in [at(sick), at("http://127.0.0.1:9".into())] {
            let before = count(&took);
            own.led_by(Some(gone));
            assert!(own.post(&client, &json!({ "max_tokens": 1 }), Some(Duration::from_secs(5))).await.unwrap().status().is_success());
            assert_eq!((count(&took) - before, own.leader().is_some()), (1, false));
        }
        assert_eq!(count(&refused), 1);
    }

    #[test]
    fn he_gives_up_on_crashes_in_a_row_and_not_on_one_now_and_then() {
        let (start, mut crashes) = (Instant::now(), Crashes::default());
        assert!((0..20).all(|k| crashes.again(start + CRASHES_APART * k)), "one in ten minutes is no row");
        let mut crashes = Crashes::default();
        assert_eq!((0..7).map(|k| crashes.again(start + Duration::from_secs(30) * k)).collect::<Vec<_>>(), [true, true, true, true, true, false, false]);
    }

    /// A model is named by where it is fetched from, and kept under its file's name; nothing
    /// but a plain path below Hugging Face is ever turned into an address.
    #[test]
    fn a_model_is_named_by_its_source_and_kept_as_its_file() {
        let spec = crate::config::PRIMARY_MODEL;
        assert_eq!(model_file(spec), "Qwen3.5-2B-Q4_K_M.gguf");
        // A stock model comes from the revision it was chosen at; one Sir names, from its newest.
        assert_eq!(model_url(spec).as_deref(), Some("https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/f6d5376be1edb4d416d56da11e5397a961aca8ae/Qwen3.5-2B-Q4_K_M.gguf"));
        assert_eq!(model_url("owner/some-GGUF/some.Q4_K_M.gguf").as_deref(), Some("https://huggingface.co/owner/some-GGUF/resolve/main/some.Q4_K_M.gguf"));
        assert_eq!(model_file("my-own.gguf"), "my-own.gguf");
        for local in ["my-own.gguf", "qwen3.5:4b", "a/b/c.bin", "a/../c.gguf", "https://evil.example/x/y.gguf", "a/b/c d.gguf", ""] {
            assert_eq!(model_url(local), None, "{local}");
        }
    }

    /// The voice brain's engine starts as it always did (the Workshop's has a profile of its own).
    #[test]
    fn the_voice_engine_keeps_its_command_line() {
        let mut cfg = JaiConfig { num_ctx: 8192, num_thread: 0, ..Default::default() };
        let line = |cfg: &JaiConfig| command_line(&Profile::voice(cfg), 11435, Path::new("m.gguf")).iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ");
        assert_eq!(line(&cfg), "-m m.gguf --host 127.0.0.1 --port 11435 -c 24576 -np 3 --no-webui --reasoning off --cache-ram 256 -fa on -ctk q8_0 -ctv q8_0 -b 512 -ub 256");
        cfg.num_thread = 6;
        assert!(line(&cfg).ends_with("-ub 256 -t 6"));
    }

    #[test]
    fn only_the_stock_voice_on_eight_cores_splits_prompt_and_answer_workers() {
        let model = Path::new(model_file(crate::config::PRIMARY_MODEL));
        let mut profile = Profile::voice(&JaiConfig::default());
        for n in [0, 8] {
            profile.threads = n;
            assert!(split_threads(&profile, model, 8, 16));
        }
        assert!(!split_threads(&profile, Path::new("other.gguf"), 8, 16));
        for (physical, logical) in [(4, 8), (8, 8), (12, 16)] {
            assert!(!split_threads(&profile, model, physical, logical));
        }
        profile.slots = 1;
        assert!(!split_threads(&profile, model, 8, 16));
        profile.slots = SLOTS;
        for n in [4, 7, 9] {
            profile.threads = n;
            assert!(!split_threads(&profile, model, 8, 16));
        }
    }

    /// Every stock model is pinned to a revision and a SHA-256, and fetched at that revision.
    #[test]
    fn every_stock_model_is_pinned() {
        let hex = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        for (spec, revision, sha) in PINNED {
            assert!(hex(revision, 40) && hex(sha, 64), "{spec}");
            let (repo, file) = spec.rsplit_once('/').unwrap();
            assert_eq!(model_url(spec), Some(format!("https://huggingface.co/{repo}/resolve/{revision}/{file}")), "{spec}");
        }
    }

    /// What is saved under a model's name is a model: an error page is thrown away.
    #[test]
    fn only_a_gguf_file_counts_as_a_model() {
        let dir = std::env::temp_dir().join(format!("jai_gguf_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ok.gguf"), b"GGUF\x03\x00\x00\x00rest").unwrap();
        std::fs::write(dir.join("page.gguf"), b"<html>Not found</html>").unwrap();
        std::fs::write(dir.join("short.gguf"), b"GG").unwrap();
        assert!(is_gguf(&dir.join("ok.gguf")));
        assert!(!is_gguf(&dir.join("page.gguf")) && !is_gguf(&dir.join("short.gguf")) && !is_gguf(&dir.join("missing.gguf")));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Linux: a child tied to him is killed when the thread that started it ends, also one that
    /// ignores a polite end (a killed JAI left his engine computing for no one).
    #[cfg(target_os = "linux")]
    #[test]
    fn a_child_tied_to_him_ends_with_the_thread_that_started_it() {
        use std::os::unix::process::ExitStatusExt;
        let started = std::thread::spawn(|| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", "trap '' TERM; exec sleep 30"]).stdin(Stdio::null());
            tie_to_me(&mut cmd, false);
            cmd.spawn().expect("sh starts")
        });
        let mut child = started.join().expect("the thread ends");
        let since = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().expect("the child is his") {
                break status;
            }
            assert!(since.elapsed() < Duration::from_secs(5), "the child outlived the thread that started it");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(status.signal(), Some(libc::SIGKILL));
    }

    /// The quit stops the engine before anything that takes its time. (Stopped last, after
    /// Plasma's wallpapers were given back, the engine systemd had ended with him counted as
    /// stopped unexpectedly and was started again while he quit, 2026-12-05.)
    #[test]
    fn the_quit_stops_the_engine_first() {
        let source = include_str!("lib.rs");
        let quit = &source[source.find("async fn shutdown_sequence").expect("the quit")..];
        let quit = &quit[..quit.find("async fn session_end").expect("its end")];
        let at = |what: &str| quit.find(what).unwrap_or_else(|| panic!("no {what} in the quit"));
        assert!(at("llm.shutdown();") < at("give_back_desktop"), "the engine is stopped after the desktop is given back");
    }
}
