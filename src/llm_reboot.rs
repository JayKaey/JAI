//! `[ ⟳ REBOOT LLM ]` / "JAI, reboot your language model": a hard reset of the language engine
//! when it is stuck (a wedged generation, a poisoned conversation, an engine that stopped
//! answering).
//!
//! 1. Abort: the running turn is cancelled (from the button; a spoken request is itself the
//!    running turn), so its `ThinkingStateGuard` drops, and the conversation history is cleared.
//! 2. Restart: the engine process is killed and started fresh (two seconds: it reads its model
//!    from RAM, and holds nothing on the graphics card that would need flushing first).
//! 3. Warm reload: a one-token answer shows that it is back; then both prompts are read again
//!    in the background.
//!
//! The HUD's header button shows the phase (amber while rebooting, the latency once online) and
//! JAI confirms "Language model rebooted and online, Sir."

use serde_json::{json, Value};
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tracing::{info, warn};

pub const TOOL: &str = "reboot_language_model";
pub const CONFIRMATION: &str = "Language model rebooted and online, Sir.";

/// What started the reboot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The HUD button: the running turn is cancelled first.
    Button,
    /// Sir asked: the running turn is the one rebooting, so it carries on.
    Voice,
    /// A turn found the engine unavailable: JAI recovers on his own (at most once a minute).
    Auto,
}

static AUTO_AT: Mutex<Option<Instant>> = Mutex::new(None);

/// Starts an automatic reboot in the background unless one ran in the last minute; true when
/// one started. (Live 2026-11-03: a 40 s start timeout left the engine "unavailable" until
/// restart, and "then you reboot it" could not reach the reboot tool without the model.)
pub fn auto_recover() -> bool {
    {
        let mut at = AUTO_AT.lock().unwrap_or_else(|e| e.into_inner());
        if CONTEXT.get().is_none() || at.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return false;
        }
        *at = Some(Instant::now());
    }
    tokio::spawn(async {
        let _ = reboot(Trigger::Auto).await;
    });
    true
}

/// The button's state.
#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    Idle,
    Rebooting { since: Instant, step: &'static str },
    Online { latency_ms: u64 },
    Failed(String),
}

static PHASE: LazyLock<Mutex<Phase>> = LazyLock::new(|| Mutex::new(Phase::Idle));

pub fn phase() -> Phase {
    PHASE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_phase(p: Phase) {
    *PHASE.lock().unwrap_or_else(|e| e.into_inner()) = p;
    crate::gui::refresh();
}

/// The header button's label for a phase (and whether it glows amber).
pub fn button_label(p: &Phase) -> (String, bool) {
    match p {
        Phase::Idle => ("REBOOT LLM".into(), false),
        Phase::Rebooting { step, .. } => (format!("{step}…"), true),
        Phase::Online { latency_ms } => (format!("LLM ONLINE · {:.1} S", *latency_ms as f32 / 1000.0), false),
        Phase::Failed(_) => ("REBOOT FAILED".into(), true),
    }
}

/// The one-token answer that shows the engine is back.
pub fn warm_payload() -> Value {
    json!({ "messages": [{ "role": "user", "content": "ok" }], "max_tokens": 1, "stream": false, "id_slot": crate::runtime::SLOT_SIDE })
}

/// What a reboot did.
#[derive(Debug, Clone, PartialEq)]
pub struct CycleReport {
    pub latency_ms: u64,
    pub warm_ms: u64,
}

/// Steps 2 and 3 against an engine at `url` (`restart`: kills and relaunches the engine process).
pub async fn cycle_engine<F, Fut>(client: &reqwest::Client, url: &str, restart: F, on_step: impl Fn(&'static str)) -> Result<CycleReport, String>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = Result<(), String>>,
{
    let started = Instant::now();
    on_step("RESTARTING ENGINE");
    restart().await?;
    on_step("WARM RELOAD");
    let warm = Instant::now();
    let resp = client
        .post(format!("{url}/v1/chat/completions"))
        .json(&warm_payload())
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .map_err(|e| format!("the engine did not answer after its restart: {e}"))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body: String = resp.text().await.unwrap_or_default().chars().take(200).collect();
        return Err(format!("the engine answered HTTP {status} after its restart: {body}"));
    }
    let _ = resp.bytes().await;
    Ok(CycleReport { latency_ms: started.elapsed().as_millis() as u64, warm_ms: warm.elapsed().as_millis() as u64 })
}

/// What the reboot needs from the running JAI (registered at startup).
pub struct RebootContext {
    pub llm: Arc<crate::runtime::LlmRuntime>,
    pub brain: crate::brain::Brain,
    /// Cancels the running turn and silences JAI.
    pub interrupt: Box<dyn Fn() + Send + Sync>,
    /// A notice in the HUD.
    pub notice: Box<dyn Fn(String) + Send + Sync>,
    /// Says a line outside of a turn (the button's confirmation).
    pub say: Box<dyn Fn(&str) + Send + Sync>,
}

static CONTEXT: OnceLock<RebootContext> = OnceLock::new();

/// His language engine, for what asks it on its own ("a widget with the gold price").
pub fn engine() -> Option<Arc<crate::runtime::LlmRuntime>> {
    CONTEXT.get().map(|ctx| Arc::clone(&ctx.llm))
}

pub fn install(ctx: RebootContext) {
    let _ = CONTEXT.set(ctx);
}

/// The whole reboot. Errs while another one runs.
pub async fn reboot(trigger: Trigger) -> Result<CycleReport, String> {
    let ctx = CONTEXT.get().ok_or("the language engine is not running in this mode")?;
    if matches!(phase(), Phase::Rebooting { .. }) {
        return Err("A reboot is already running, Sir.".into());
    }
    let since = Instant::now();
    set_phase(Phase::Rebooting { since, step: "ABORTING" });
    crate::mind_activity::chain(&["llm_reboot.rs", "brain.rs", "runtime.rs"]);
    info!("[REBOOT] Language model reboot ({trigger:?})");
    if trigger == Trigger::Button {
        (ctx.interrupt)();
    }
    ctx.brain.clear_history().await;
    crate::vram_guard::touch();
    // (The larger model comes back by itself, started afresh too.)
    crate::larger_mind::step_aside().await;
    let client = reqwest::Client::builder().no_proxy().connect_timeout(Duration::from_secs(2)).build().map_err(|e| e.to_string())?;
    let llm = Arc::clone(&ctx.llm);
    let url = llm.url().to_string();
    let result = cycle_engine(&client, &url, || async move { llm.restart_engine().await }, |step| set_phase(Phase::Rebooting { since, step })).await;
    match &result {
        Ok(report) => {
            info!("[REBOOT] Online in {} ms (warm-up {} ms); ACTIVE LLM // {}", report.latency_ms, report.warm_ms, crate::runtime::model_file(&ctx.llm.model()));
            set_phase(Phase::Online { latency_ms: report.latency_ms });
            (ctx.notice)(format!("SYSTEM // LLM REBOOT COMPLETE — LATENCY: {} ms", report.latency_ms));
            // (The fresh engine has read nothing yet.)
            ctx.brain.forget_primed_prefix();
            ctx.brain.request_prime();
            if trigger == Trigger::Button {
                (ctx.say)(CONFIRMATION);
            }
        }
        Err(e) => {
            warn!("[REBOOT] Failed: {e}");
            set_phase(Phase::Failed(e.clone()));
            (ctx.notice)(format!("SYSTEM // LLM REBOOT FAILED — {e}"));
        }
    }
    result
}

/// Starts a button reboot in the background.
pub fn reboot_from_button(rt: &tokio::runtime::Handle) {
    rt.spawn(async {
        let _ = reboot(Trigger::Button).await;
    });
}

pub fn is_tool(name: &str) -> bool {
    name == TOOL
}

pub fn definitions() -> Vec<Value> {
    vec![json!({
        "type": "function",
        "function": {
            "name": TOOL,
            "description": "Hard-reset YOUR OWN language model when Sir asks to reboot or restart it (or your brain): cancels stuck work, clears the conversation, restarts the engine and has it read its prompts again.",
            "parameters": { "type": "object", "properties": {} }
        }
    })]
}

/// The tool: the result ends with the "Spoken:" line.
pub async fn run_tool() -> Result<String, String> {
    let report = reboot(Trigger::Voice).await?;
    Ok(format!("Language model rebooted in {} ms (warm-up {} ms, engine process restarted).\nSpoken: {CONFIRMATION}", report.latency_ms, report.warm_ms))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A fake language engine: answers every request with `{}` (or 503 when `healthy` is
    /// false) and records (path, body).
    pub(crate) async fn fake_engine(healthy: bool) -> (String, Arc<Mutex<Vec<(String, Value)>>>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&seen);
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { return };
                let log = Arc::clone(&log);
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut chunk = [0u8; 4096];
                    loop {
                        let n = sock.read(&mut chunk).await.unwrap_or(0);
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&buf).to_string();
                        if let Some(head_end) = text.find("\r\n\r\n") {
                            let len = text[..head_end].lines().find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                            if buf.len() >= head_end + 4 + len {
                                let path = text.split_whitespace().nth(1).unwrap_or("").to_string();
                                let body: Value = serde_json::from_slice(&buf[head_end + 4..head_end + 4 + len]).unwrap_or(Value::Null);
                                let status = if healthy { "200 OK" } else { "503 Service Unavailable" };
                                log.lock().unwrap_or_else(|e| e.into_inner()).push((path, body));
                                let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
                                let _ = sock.write_all(reply.as_bytes()).await;
                                return;
                            }
                        }
                    }
                });
            }
        });
        (url, seen)
    }

    #[test]
    fn button_labels_follow_the_phase() {
        assert_eq!(button_label(&Phase::Idle), ("REBOOT LLM".into(), false));
        let (label, amber) = button_label(&Phase::Rebooting { since: Instant::now(), step: "WARM RELOAD" });
        assert!(amber && label.contains("WARM RELOAD"));
        assert_eq!(button_label(&Phase::Online { latency_ms: 2400 }).0, "LLM ONLINE · 2.4 S");
        assert!(button_label(&Phase::Failed("x".into())).1);
    }

    /// The engine is restarted, then asked for one token on the slot that is no conversation's.
    #[tokio::test]
    async fn the_engine_is_restarted_and_then_asked_for_one_token() {
        let (url, seen) = fake_engine(true).await;
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let steps = Mutex::new(Vec::new());
        let restarted = Arc::new(Mutex::new(false));
        let flag = Arc::clone(&restarted);
        let restart = || async move {
            *flag.lock().unwrap_or_else(|e| e.into_inner()) = true;
            Ok(())
        };
        cycle_engine(&client, &url, restart, |s| steps.lock().unwrap_or_else(|e| e.into_inner()).push(s)).await.unwrap();
        assert!(*restarted.lock().unwrap_or_else(|e| e.into_inner()));
        let seen = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let (path, warm) = seen.first().expect("the warm-up was sent");
        assert_eq!((path.as_str(), &warm["max_tokens"], &warm["id_slot"]), ("/v1/chat/completions", &json!(1), &json!(crate::runtime::SLOT_SIDE)));
        assert_eq!(*steps.lock().unwrap_or_else(|e| e.into_inner()), vec!["RESTARTING ENGINE", "WARM RELOAD"]);
    }

    /// An engine that cannot be restarted, or does not answer afterwards: an honest error.
    #[tokio::test]
    async fn a_reboot_that_fails_says_why() {
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let dead = cycle_engine(&client, "http://127.0.0.1:9", || async { Err::<(), _>("the language engine is missing".to_string()) }, |_| {}).await;
        assert_eq!(dead, Err("the language engine is missing".to_string()));
        let (url, _) = fake_engine(false).await;
        let unwell = cycle_engine(&client, &url, || async { Ok(()) }, |_| {}).await.unwrap_err();
        assert!(unwell.contains("503"), "{unwell}");
    }

    #[tokio::test]
    async fn without_a_running_jai_the_reboot_says_so() {
        if CONTEXT.get().is_none() {
            assert!(reboot(Trigger::Voice).await.is_err());
            assert!(!auto_recover(), "no automatic reboot without a running engine");
        }
        assert!(is_tool(TOOL) && definitions()[0]["function"]["name"] == TOOL);
    }
}
