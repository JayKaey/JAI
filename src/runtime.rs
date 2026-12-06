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
/// The prompt a request continues (its `id_slot`): which order a sentence is (`examples`), …
pub const SLOT_ROUTE: u32 = 0;
/// … the conversation, …
pub const SLOT_TALK: u32 = 1;
/// … and everything else (a summary, a translation, a JSON extraction).
pub const SLOT_SIDE: u32 = 2;
const SLOTS: u32 = 3;
/// How long the engine may take to load the model (a cold disk reads 1.3 GB slowly).
const LOAD_WINDOW: Duration = Duration::from_secs(120);
/// The stock model (`config::PRIMARY_MODEL`) as it was when it was chosen: the revision of its
/// repository it is fetched at, and the file's SHA-256. What does not match is thrown away:
/// whoever holds that repository tomorrow sends nothing JAI would load.
const STOCK_REVISION: &str = "f6d5376be1edb4d416d56da11e5397a961aca8ae";
const STOCK_SHA256: &str = "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223";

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
    port: u16,
    /// The engine's program; `None` when the runtime folder holds none.
    engine: Option<PathBuf>,
    models_dir: PathBuf,
    /// The model in use: "owner/repository/file.gguf" on Hugging Face, or a file of `models/llm`.
    model: Mutex<String>,
    /// Tokens of context per slot.
    ctx: u32,
    /// Threads the engine may use (0: its own choice, the processor's cores).
    threads: u32,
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
    /// Starts the engine in the background; `wait_ready`/`settled` tell callers when it is usable.
    pub fn start(cfg: &JaiConfig) -> Arc<Self> {
        let port = free_port(cfg.llm_port);
        let (status, _) = watch::channel(EngineStatus { phase: Phase::Starting, detail: "starting the language engine…".into() });
        let runtime = Arc::new(Self {
            url: format!("http://127.0.0.1:{port}"),
            port,
            engine: engine_binary(Path::new(&cfg.llm_runtime_dir)).map(|p| absolute(&p)),
            models_dir: absolute(Path::new(&cfg.llm_models_dir)),
            model: Mutex::new(cfg.primary_model.clone()),
            ctx: cfg.num_ctx,
            threads: cfg.num_thread,
            log_path: Path::new(&cfg.log_file).with_file_name("jai-llm.log"),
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
        });
        let supervisor = Arc::clone(&runtime);
        tokio::spawn(async move { supervisor.supervise().await });
        runtime
    }

    pub fn url(&self) -> &str {
        &self.url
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
        format!("built-in engine · {} · on the processor", model_file(&self.model()).trim_end_matches(".gguf"))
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
        if let Err(e) = self.launch(&engine).await {
            warn!("[LLM] Built-in engine failed: {e}");
            self.set_status(Phase::Unavailable, format!("built-in engine failed: {e}"));
            return;
        }
        info!("[LLM] Built-in engine running at {} with '{}' ({} ms)", self.url, model_file(&self.model()), started.elapsed().as_millis());
        self.set_status(Phase::Ready, self.ready_detail());
        self.watchdog(&engine).await;
    }

    /// Fetches the model if it is missing, spawns the engine and waits until it answers.
    async fn launch(&self, engine: &Path) -> Result<(), String> {
        if cfg!(target_os = "android") {
            let mut system = sysinfo::System::new();
            system.refresh_memory();
            if phone_lacks_room(system.total_memory()) {
                return Err("this phone has too little memory for the language model".into());
            }
        }
        let model = self.fetch_model().await?;
        self.set_status(Phase::Starting, "starting the built-in engine…");
        self.spawn_engine(engine, &model)?;
        self.wait_healthy(LOAD_WINDOW).await
    }

    /// Restarts the engine if it stops unexpectedly (out of memory, a crash).
    async fn watchdog(&self, engine: &Path) {
        let mut restarts = 0;
        loop {
            tokio::time::sleep(Duration::from_secs(2)).await;
            if self.stopping.load(Ordering::Acquire) {
                return;
            }
            if self.restarting.load(Ordering::Acquire) {
                continue;
            }
            let Some(exit) = self.exit_status() else { continue };
            restarts += 1;
            if restarts > MAX_RESTARTS {
                warn!("[LLM] The built-in engine keeps stopping ({exit}); giving up. See {}", self.log_path.display());
                self.set_status(Phase::Unavailable, format!("the engine keeps stopping ({exit})"));
                return;
            }
            warn!("[LLM] The built-in engine stopped unexpectedly ({exit}); restarting it ({restarts}/{MAX_RESTARTS}).");
            self.set_status(Phase::Starting, "restarting the built-in engine…");
            match self.launch(engine).await {
                Ok(()) => self.set_status(Phase::Ready, self.ready_detail()),
                Err(e) => warn!("[LLM] Restart failed: {e}"),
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
        let stock = spec == crate::config::PRIMARY_MODEL;
        // (Hashing 1.3 GB takes seconds: off the runtime's threads.)
        let sound = tokio::task::spawn_blocking(move || is_gguf(&checked) && (!stock || crate::installer::sha256(&checked).is_ok_and(|sum| sum == STOCK_SHA256))).await.unwrap_or(false);
        if !sound {
            let _ = std::fs::remove_file(&part);
            return Err(format!("what {url} sent is not the model: it is thrown away"));
        }
        std::fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))?;
        info!("[LLM] '{name}' downloaded ({:.0} MB)", done as f64 / 1e6);
        Ok(path)
    }

    fn spawn_engine(&self, engine: &Path, model: &Path) -> Result<(), String> {
        let log = std::fs::File::create(&self.log_path).map_err(|e| format!("{}: {e}", self.log_path.display()))?;
        let log_err = log.try_clone().map_err(|e| e.to_string())?;
        let dir = engine.parent().unwrap_or(Path::new("."));
        let mut cmd = Command::new(engine);
        cmd.arg("-m")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", &self.port.to_string()])
            // One window per slot; a model that can reason does so only when asked to. The
            // engine keeps prompts it has read in memory to answer a repeated one at once: up
            // to 8 GB as it comes, a quarter of one here (a few dozen of his short prompts).
            .args(["-c", &(self.ctx * SLOTS).to_string(), "-np", &SLOTS.to_string(), "--no-webui", "--reasoning", "off", "--cache-ram", "256"])
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(log_err));
        if self.threads > 0 {
            cmd.args(["-t", &self.threads.to_string()]);
        }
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
        // idle PC, all of it). No console window.
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
            cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        }
        #[cfg(target_os = "linux")]
        tie_to_me(&mut cmd);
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
        let resp = self.client.post(format!("{}/v1/chat/completions", self.url)).json(&body).timeout(timeout).send().await.map_err(|e| e.to_string())?;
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
        if let Some(mut child) = self.child.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = child.kill();
            let _ = child.wait();
        }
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
        if let Some(mut child) = self.child.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = child.kill();
            let _ = child.wait();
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

/// Where a model named "owner/repository/file.gguf" is fetched from (the stock one at its
/// pinned revision); a bare file name has no source but `models/llm`. (Nothing but a plain
/// path below huggingface.co is ever asked for.)
fn model_url(spec: &str) -> Option<String> {
    let spec = spec.trim();
    let parts: Vec<&str> = spec.split('/').collect();
    let plain = |p: &&str| !p.is_empty() && !p.starts_with('.') && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let revision = if spec == crate::config::PRIMARY_MODEL { STOCK_REVISION } else { "main" };
    (parts.len() == 3 && parts.iter().all(plain) && parts[2].to_lowercase().ends_with(".gguf")).then(|| format!("https://huggingface.co/{}/{}/resolve/{revision}/{}", parts[0], parts[1], parts[2]))
}

/// A GGUF file opens with those four letters (an error page saved under its name does not).
fn is_gguf(path: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && &magic == b"GGUF"
}

fn absolute(p: &Path) -> PathBuf {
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
/// a core busy for no one. (`launch` runs on a runtime worker, a thread that stays.)
#[cfg(target_os = "linux")]
fn tie_to_me(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: only the async-signal-safe prctl and setpriority run between fork and exec.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
            libc::setpriority(libc::PRIO_PROCESS as _, 0, 5);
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

    /// A model is named by where it is fetched from, and kept under its file's name; nothing
    /// but a plain path below Hugging Face is ever turned into an address.
    #[test]
    fn a_model_is_named_by_its_source_and_kept_as_its_file() {
        let spec = crate::config::PRIMARY_MODEL;
        assert_eq!(model_file(spec), "Qwen3.5-2B-Q4_K_M.gguf");
        // The stock model comes from the revision it was chosen at; one Sir names, from its newest.
        assert_eq!(model_url(spec), Some(format!("https://huggingface.co/unsloth/Qwen3.5-2B-GGUF/resolve/{STOCK_REVISION}/Qwen3.5-2B-Q4_K_M.gguf")));
        assert_eq!(model_url("owner/some-GGUF/some.Q4_K_M.gguf").as_deref(), Some("https://huggingface.co/owner/some-GGUF/resolve/main/some.Q4_K_M.gguf"));
        assert_eq!(model_file("my-own.gguf"), "my-own.gguf");
        for local in ["my-own.gguf", "qwen3.5:4b", "a/b/c.bin", "a/../c.gguf", "https://evil.example/x/y.gguf", "a/b/c d.gguf", ""] {
            assert_eq!(model_url(local), None, "{local}");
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
            tie_to_me(&mut cmd);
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
