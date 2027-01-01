//! Protocols — named multi-step routines, the way Tony Stark has his "House Party Protocol":
//! "engage gaming protocol" opens Steam and Discord, sets the volume and keeps JAI quiet in
//! full-screen games. Sir creates his own by voice or chat ("create a protocol called …");
//! they are persisted in `jai_memory.db` and run through the normal tools — steps on
//! different things (each application, the music, JAI's own windows) side by side, steps on
//! the same thing in their order (`plan`).
//!
//! Focus mode is the built-in protocol with a timer: replies stay silent except for alerts, a
//! "Focus session" countdown appears in the HUD, and the previous reply mode returns at the end.
//!
//! Stark Protocols: "save my current setup as Gaming Protocol" captures the whole workspace —
//! every open application (its executable, monitor, position, size and maximised state), JAI's
//! own live windows and the playlist he started last — as steps; engaging it relaunches the apps,
//! moves each window back to its monitor and place, reopens the telemetry windows and starts the
//! music. A protocol says one line as it starts ("Activating the Gaming Protocol, Sir."), then
//! its steps run without a word; only a step that asks something is answered aloud, and only a
//! step that failed is mentioned afterwards.

use crate::modality::{ModalityStore, VoiceResponseMode};
use crate::tools::str_arg;
use crate::widgets::WidgetEngine;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::Duration;
use tracing::{info, warn};

/// Tools a protocol may not call (no recursion, no self-destruction mid-routine).
const FORBIDDEN_STEPS: &[&str] = &["protocols", "manage_stark_protocol", "patch_own_source", "recompile_and_restart", "restore_source_backup"];
/// Built-in protocols and their version: a newer version replaces the stored copy once; one Sir
/// deleted stays deleted.
const SEED_VERSION: i64 = 2;
const MAX_STEPS: usize = 24;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Step {
    pub tool: String,
    #[serde(default)]
    pub args: Value,
}

/// A step in Sir's own words ("open Spotify", "tell Max's PC to open Minecraft"): carried out
/// after the others as if he had said it (`StarkEvent::RunMacro`), so it can be anything he
/// understands.
pub const ORDER: &str = "order";

/// The actions of `manage_stark_protocol` that start a protocol ("run" when none is given).
pub const RUNS: &[&str] = &["run", "engage", "start", "activate", "execute", "execute_protocol", "initiate"];

/// Whether these arguments of `manage_stark_protocol` start a protocol.
pub fn runs(args: &Value) -> bool {
    RUNS.contains(&str_arg(args, &["action"]).unwrap_or("run").to_lowercase().replace([' ', '-'], "_").as_str())
}

/// The one line a protocol starts with; its steps follow without a word (Sir, 2026-11-21: "He
/// should just say something like activating protocol and than execute the things that are
/// asked from him").
pub fn activating(name: &str) -> String {
    format!("Activating the {}, Sir.", display_name(name))
}

/// Whether a step in his own words is there to be heard (a question, "tell me the weather",
/// "read my mail"): it is answered aloud. Every other step is carried out without a word.
pub fn wants_an_answer(order: &str) -> bool {
    static TELLS: LazyLock<crate::pattern::Regex> = LazyLock::new(|| {
        crate::pattern::Regex::new(r"^(?:please\s+|then\s+|and\s+)?(?:tell\s+me|read|say|give\s+me\s+(?:the|my|a)|brief\s+me|sag\s+mir|lies|nenn\s+mir|gib\s+mir\s+(?:die|den|das|meine))\b").expect("valid regex")
    });
    crate::intents::only_asks(order) || TELLS.is_match(&crate::ear::words(order).join(" "))
}

/// A step in his words that only waits ("wait 10 seconds", "warte 2 Minuten"): what follows it
/// starts that much later. Nothing else in a protocol waits (Sir, 2026-12-03: everything should
/// happen immediately, "except if stated in the protocol").
pub fn pause(order: &str) -> Option<Duration> {
    static WAIT: LazyLock<crate::pattern::Regex> = LazyLock::new(|| {
        crate::pattern::Regex::new(r"^(?:then |and |dann |und )?(?:wait|warte|pause)(?: for)? (\d+|an?|one|eine?n?) (sec|second|seconds|s|sekunde|sekunden|min|mins|minute|minutes|minuten|hour|hours|stunde|stunden)$").expect("valid regex")
    });
    let words = crate::ear::words(order).join(" ");
    let Some(found) = WAIT.captures(&words) else {
        // ("Wait ten seconds", "warte fünf Minuten".)
        static SPELLED: LazyLock<crate::pattern::Regex> = LazyLock::new(|| crate::pattern::re(r"^(?:then |and |dann |und )?(?:wait|warte|pause) ((?:for |für )?\S+(?: \S+){1,4})$"));
        return Some(Duration::from_secs(crate::later::span_secs(&SPELLED.captures(&words)?[1])?.try_into().ok()?));
    };
    let count: u64 = found[1].parse().unwrap_or(1);
    let unit = match &found[2] {
        u if u.starts_with('s') => 1,
        u if u.starts_with('m') => 60,
        _ => 3600,
    };
    Some(Duration::from_secs(count * unit))
}

/// A step in his own words as the call it is, when the fast path knows it for an order that asks
/// nothing back: it starts with the others, at once. None for a question, "tell me …", a pause,
/// an order that waits for his "yes", and words only the language model understands: those
/// follow as if he had said them (`StarkEvent::RunMacro`).
pub fn as_call(order: &str) -> Option<Step> {
    use crate::brain::Fast;
    use crate::intents::Intent;
    if wants_an_answer(order) || pause(order).is_some() {
        return None;
    }
    let fast = crate::brain::fast_as_said(order).or_else(|| crate::brain::another_way(order).map(|(_, fast)| fast));
    let (tool, mut args) = match fast {
        Some(Fast::Intent(Intent::Tool { name, args })) => (name.to_string(), args),
        Some(Fast::Intent(Intent::Silent(action))) => (action.tool.to_string(), action.args),
        // (An order he taught me, as it was taught.)
        None if !crate::live_self_tester::dry() => crate::examples::remembered(order)?,
        _ => return None,
    };
    crate::show_me::take_line(&mut args);
    let apart = FORBIDDEN_STEPS.contains(&tool.as_str()) || crate::compound_planner::needs_confirmation(&tool) || args["action"] == "welcome_home";
    (!apart).then_some(Step { tool, args })
}

/// A part of a protocol: how long it waits after the part before, the calls that start together
/// then, and the orders in his words that follow them as if he had said them.
pub type Phase = (Duration, Vec<Step>, Vec<String>);

/// A protocol's steps by its pauses (the first part waits for nothing), and whether a step says
/// "tell me" (what set it off is said at once). Set off by a `message`, its "read it out" is the
/// message, which `kit_notes::wrote` has said: no step of its own.
pub fn phases(steps: &[Step], message: bool) -> (Vec<Phase>, bool) {
    let mut phases: Vec<Phase> = vec![Default::default()];
    let mut told = false;
    for step in steps {
        let phase = phases.len() - 1;
        if step.tool != ORDER {
            phases[phase].1.push(step.clone());
            continue;
        }
        let Some(order) = step.args["order"].as_str() else { continue };
        if let Some(wait) = pause(order) {
            phases.push((wait, Vec::new(), Vec::new()));
        } else if crate::kit_notes::is_tell_me(order) || (message && crate::kit_notes::is_read_out(order)) {
            told = true;
        } else if let Some(call) = as_call(order) {
            phases[phase].1.push(call);
        } else {
            phases[phase].2.push(order.to_string());
        }
    }
    (phases, told)
}

/// What follows the pauses of the protocols that run: a number, whose it is, when its next part is due (Unix time in ms),
/// and its parts.
static RESTS: Mutex<Vec<(u64, String, i64, Vec<Phase>)>> = Mutex::new(Vec::new());

/// What follows a pause runs on its own, its wait counted from now (`due`: when the first is due, where that is known): a
/// word of his meanwhile stops none of it.
pub fn after_its_pauses(tools: &crate::tools::ToolContext, name: String, mut phases: Vec<Phase>, due: Option<i64>) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let (tools, id) = (tools.clone(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let in_turn = |phases: &[Phase]| crate::widgets::now_ms() + phases.first().map_or(0, |next| next.0.as_millis() as i64);
    let keeps = move |name: &str, due: i64, phases: &[Phase]| {
        let mut rests = crate::crash_guard::lock(&RESTS);
        rests.retain(|(rest, ..)| *rest != id);
        if !phases.is_empty() {
            rests.push((id, name.to_string(), due, phases.to_vec()));
        }
    };
    let mut due = due.unwrap_or_else(|| in_turn(&phases));
    keeps(&name, due, &phases);
    tokio::spawn(crate::live_self_tester::carry(async move {
        while !phases.is_empty() {
            tokio::time::sleep(Duration::from_millis((due - crate::widgets::now_ms()).max(0) as u64)).await;
            let (_, steps, orders) = phases.remove(0);
            // (What comes after these is known while they run, too.)
            keeps(&name, in_turn(&phases), &phases);
            for stage in plan(&steps) {
                let lanes = stage.iter().map(|lane| lane.iter().map(|i| (*i, steps[*i].tool.clone(), steps[*i].args.clone())).collect()).collect();
                for (index, outcome) in crate::hyper_cortex::run_lanes(tools.clone(), lanes).await.into_iter().filter(|(_, o)| !o.success) {
                    warn!("[PROTOCOL] '{name}': {} failed after its pause: {}", steps[index].tool, outcome.output.lines().next().unwrap_or(""));
                }
            }
            // shortcut: `run_macro` drops these while the orders before the pause still run;
            // queue macros if a protocol mixes long model orders with short pauses.
            if !orders.is_empty() {
                let _ = tools.stark.events.send(crate::stark::StarkEvent::RunMacro { name: format!("{name} protocol"), steps: orders, quiet: true });
            }
            due = in_turn(&phases);
            keeps(&name, due, &phases);
        }
    }));
}

/// For his next start (`goes_on`).
pub fn rests_stand() -> Option<Value> {
    let rests = crate::crash_guard::lock(&RESTS);
    (!rests.is_empty()).then(|| json!(*rests))
}

pub fn rests_take_up(tools: &crate::tools::ToolContext, was: Value) {
    for (_, name, due, phases) in serde_json::from_value::<Vec<(u64, String, i64, Vec<Phase>)>>(was).unwrap_or_default() {
        after_its_pauses(tools, name, phases, Some(due));
    }
}

impl Step {
    /// A line of the protocol window as a step: "tool_name {…}" stays that tool's call, any
    /// other line is an order in his words.
    pub fn of_line(line: &str) -> Option<Step> {
        let line = line.trim();
        let call = line.split_once(' ').filter(|(tool, _)| tool.chars().all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit()));
        if let Some((tool, Ok(args @ Value::Object(_)))) = call.map(|(tool, args)| (tool, serde_json::from_str::<Value>(args.trim()))) {
            return Some(Step { tool: tool.to_string(), args });
        }
        (!line.is_empty()).then(|| Step { tool: ORDER.to_string(), args: json!({ "order": line }) })
    }

    /// The step in plain words, for the protocol window: his own words as he gave them, a
    /// built-in step as what it does ("Open Spotify", "Set the volume to 65 %").
    pub fn words(&self) -> String {
        let a = &self.args;
        let text = |keys: &[&str]| str_arg(a, keys).map(String::from).or_else(|| keys.iter().find_map(|k| a.get(*k).filter(|v| v.is_number()).map(Value::to_string)));
        let app = || crate::apps::display_name(str_arg(a, &["app_name", "app_or_window_name", "name"]).unwrap_or("the app"));
        let pairs = || a.as_object().map(|o| o.iter().map(|(k, v)| format!("{} {}", k.replace('_', " "), v.as_str().map_or_else(|| v.to_string(), String::from))).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        match (self.tool.as_str(), str_arg(a, &["action"])) {
            (ORDER, _) => text(&["order"]).unwrap_or_default(),
            ("open_application", _) => format!("Open {}", app()),
            ("place_application_window" | "move_window_to_monitor", _) => {
                format!("Put {} on monitor {}{}", app(), text(&["monitor", "target_monitor"]).unwrap_or_else(|| "1".into()), if a["maximized"] == true { ", full size" } else { "" })
            }
            ("control_music", Some("pause")) => "Pause the music".into(),
            ("control_music", Some("resume")) => "Resume the music".into(),
            ("control_music", Some("toggle")) => "Play or pause the music".into(),
            ("control_music", _) => format!("Play {}", text(&["playlist_name", "song_name", "query"]).unwrap_or_else(|| "music".into())),
            ("media_and_volume_control", Some("set_volume")) => format!("Set the volume to {} %", text(&["level"]).unwrap_or_default()),
            ("spawn_native_window", _) => format!("Open the {} window", text(&["title", "live"]).unwrap_or_else(|| "extra".into()).replace('_', " ")),
            ("close_native_window", _) => "Close my extra windows".into(),
            ("window_management", Some("minimize_all")) => "Clear the desktop".into(),
            ("focus_mode", _) => format!("Start {} minutes of focus", text(&["minutes"]).unwrap_or_else(|| "25".into())),
            ("open_jai_view", _) => format!("Show the {} view", text(&["view"]).unwrap_or_default().replace('_', " ")),
            ("configure_interface", _) => format!("Change my look: {}", pairs()),
            ("set_response_modality", _) if a["custom_condition"] == "mute_when_fullscreen_app_active" => "Stay quiet while a game is full screen".into(),
            ("sync_study_materials_and_deadlines", _) => "Show my school deadlines".into(),
            (crate::party_lyrics::TOOL, _) => crate::party_lyrics::words(a),
            (tool, _) => {
                let tool = crate::kit_notes::capitalised(&tool.replace('_', " "));
                match pairs() {
                    rest if rest.is_empty() => tool,
                    rest => format!("{tool}: {rest}"),
                }
            }
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Protocol {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Extra phrases besides "engage <name> protocol" ("gaming mode", "zeit zu zocken").
    #[serde(default)]
    pub trigger_phrases: Vec<String>,
    pub steps: Vec<Step>,
    /// A toggle's other steps: what it does every second time (`ProtocolStore::due`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub next: Vec<Step>,
    /// When it runs by itself, in the rules' words (`kit_notes::when_of`): "Minecraft starts",
    /// "every day at 7:30", "Max comes online", "I start a game".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<String>,
    /// What else must be so for that (`conditions::if_of`): "I say party time" right after it,
    /// "no music is playing".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only_if: Vec<String>,
    /// It starts without "Activating the …" (his switch in the protocol window).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
}

fn key(name: &str) -> String {
    let n = name.trim().to_lowercase().replace('&', " and ").replace(['-', '_', '/'], " ");
    let n = n.trim_end_matches(" protocol").trim_end_matches(" protokoll").trim_start_matches("the ");
    n.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// "music and chill" and "music chill" (the fast path drops "&") are the same protocol.
fn loose(name: &str) -> String {
    name.split_whitespace().filter(|w| !matches!(*w, "and" | "und")).collect::<Vec<_>>().join(" ")
}

/// (protocol name, extra trigger phrases), for the instant command parser.
type TriggerTable = Vec<(String, Vec<String>)>;

/// Names and phrases for the instant command parser (no database access there).
static TRIGGERS: LazyLock<RwLock<TriggerTable>> = LazyLock::new(|| RwLock::new(Vec::new()));

/// A phrase of his as it is compared: "the party is over" is "the party's over".
fn spoken(phrase: &str) -> String {
    crate::intents::normalize_phrase(phrase).replace(" is ", "s ").replace(" am ", "m ").replace(" are ", "re ")
}

/// The protocol a whole sentence asks for: "engage the house party protocol", "gaming
/// protocol", "aktiviere das Gaming-Protokoll", or one of its trigger phrases.
pub fn match_utterance(normalized: &str) -> Option<String> {
    static ENGAGE: LazyLock<crate::pattern::Regex> = LazyLock::new(|| {
        crate::pattern::Regex::new(r"^(?:(?:engage|activate|initiate|run|start|execute|begin|launch|aktiviere|aktivier|starte|start|führe|fuehre)\s+)?(?:the\s+|das\s+|den\s+)?(.+?)[\s-]+(?:protocol|protokoll)(?:\s+aus)?$")
            .expect("valid protocol regex")
    });
    let s = normalized.trim();
    let triggers = TRIGGERS.read().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = ENGAGE.captures(s) {
        let wanted = key(&c[1]);
        if let Some((name, _)) = triggers.iter().find(|(n, _)| *n == wanted || loose(n) == loose(&wanted)) {
            return Some(name.clone());
        }
        // A spoken name close to a stored one ("house partie").
        return triggers
            .iter()
            .map(|(n, _)| (n, strsim::jaro_winkler(n, &wanted)))
            .filter(|(_, score)| *score >= 0.9)
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(n, _)| n.clone());
    }
    drop(triggers);
    his_phrase(s)
}

/// The protocol whose own phrase a sentence is ("wake up daddys home"): what Sir set is his
/// order as it stands, before every other router.
pub fn his_phrase(text: &str) -> Option<String> {
    let s = spoken(text);
    let triggers = TRIGGERS.read().unwrap_or_else(|e| e.into_inner());
    // (A protocol of Sir's own before one that came with him.)
    let holds = |phrases: &[String]| !s.is_empty() && phrases.iter().any(|p| *p == s);
    triggers.iter().filter(|(_, phrases)| holds(phrases)).min_by_key(|(name, _)| built_in(name)).map(|(name, _)| name.clone())
}

struct FocusSession {
    until_ms: i64,
    previous: VoiceResponseMode,
    generation: u64,
}

struct Inner {
    conn: Option<Mutex<Connection>>,
    protocols: RwLock<Vec<Protocol>>,
    /// The toggles whose other steps are next.
    turned: Mutex<HashSet<String>>,
    focus: Mutex<Option<FocusSession>>,
    focus_generation: Mutex<u64>,
}

#[derive(Clone)]
pub struct ProtocolStore {
    inner: Arc<Inner>,
}

impl ProtocolStore {
    pub fn open<P: AsRef<Path>>(db_path: P) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(db_path.as_ref())?;
        conn.busy_timeout(Duration::from_secs(3))?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS protocols (name TEXT PRIMARY KEY, spec_json TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS protocol_seeds (name TEXT PRIMARY KEY, version INTEGER NOT NULL);",
        )?;
        let mut protocols: Vec<Protocol> = {
            let mut stmt = conn.prepare("SELECT spec_json FROM protocols ORDER BY name")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.flatten().filter_map(|raw| serde_json::from_str(&raw).ok()).collect()
        };
        // Built-ins new to this database, or newer than the copy it holds (once: a built-in Sir
        // deleted or re-captured is left alone afterwards).
        let seeded: Vec<(String, i64)> = {
            let mut stmt = conn.prepare("SELECT name, version FROM protocol_seeds")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
            rows.flatten().collect()
        };
        let fresh_db = protocols.is_empty() && seeded.is_empty();
        let mut upgraded = Vec::new();
        for p in starter_protocols() {
            let version = seeded.iter().find(|(n, _)| *n == p.name).map(|(_, v)| *v);
            let stored = protocols.iter().any(|x| x.name == p.name);
            // The first built-ins were seeded before this table existed: one of them missing from
            // the store was deleted by Sir. Built-ins added since are simply new.
            const V1_BUILTINS: &[&str] = &["house party", "gaming", "clean slate", "focus"];
            let due = match version {
                None => fresh_db || stored || !V1_BUILTINS.contains(&p.name.as_str()),
                Some(v) => v < SEED_VERSION && stored,
            };
            if due {
                protocols.retain(|x| x.name != p.name);
                upgraded.push(p.name.clone());
                protocols.push(p);
            }
        }
        protocols.sort_by(|a, b| a.name.cmp(&b.name));
        let store = Self::with(protocols, Some(conn));
        for name in &upgraded {
            if let Some(p) = store.get(name) {
                store.persist(&p);
            }
        }
        if let Some(conn) = &store.inner.conn {
            let conn = conn.lock().unwrap_or_else(|e| e.into_inner());
            for p in starter_protocols() {
                let _ = conn.execute(
                    "INSERT INTO protocol_seeds (name, version) VALUES (?1, ?2) ON CONFLICT(name) DO UPDATE SET version = excluded.version",
                    params![p.name, SEED_VERSION],
                );
            }
        }
        if !upgraded.is_empty() {
            info!("[PROTOCOL] Built-in protocols installed or upgraded: {}", upgraded.join(", "));
        }
        info!("[PROTOCOL] {} protocol(s): {}", store.list().len(), store.list().iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "));
        Ok(store)
    }

    pub fn in_memory() -> Self {
        Self::with(starter_protocols(), None)
    }

    fn with(protocols: Vec<Protocol>, conn: Option<Connection>) -> Self {
        let store = Self {
            inner: Arc::new(Inner {
                conn: conn.map(Mutex::new),
                protocols: RwLock::new(protocols),
                turned: Mutex::default(),
                focus: Mutex::new(None),
                focus_generation: Mutex::new(0),
            }),
        };
        store.publish_triggers();
        store
    }

    pub fn list(&self) -> Vec<Protocol> {
        self.inner.protocols.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn get(&self, name: &str) -> Option<Protocol> {
        let k = key(name);
        self.list().into_iter().find(|p| p.name == k)
    }

    /// The steps a protocol runs now: a toggle's other ones every second time. Where the one
    /// list sets music going and the other stops it, what plays decides.
    pub fn due(&self, p: &Protocol, playing: bool) -> Vec<Step> {
        let other = !p.next.is_empty()
            && match (music(&p.steps), music(&p.next)) {
                (Some(true), Some(false)) => playing,
                (Some(false), Some(true)) => !playing,
                // shortcut: which is next is forgotten at a restart; keep it in the database if that is missed.
                _ => {
                    let mut turned = self.inner.turned.lock().unwrap_or_else(|e| e.into_inner());
                    !turned.insert(p.name.clone()) && turned.remove(&p.name)
                }
            };
        if other { p.next.clone() } else { p.steps.clone() }
    }

    fn publish_triggers(&self) {
        let triggers = self
            .list()
            .into_iter()
            .map(|p| (p.name.clone(), p.trigger_phrases.iter().map(|t| spoken(t)).collect()))
            .collect();
        *TRIGGERS.write().unwrap_or_else(|e| e.into_inner()) = triggers;
    }

    fn persist(&self, p: &Protocol) {
        if let Some(conn) = &self.inner.conn {
            let raw = serde_json::to_string(p).unwrap_or_default();
            if let Err(e) = conn.lock().unwrap_or_else(|e| e.into_inner()).execute(
                "INSERT INTO protocols (name, spec_json) VALUES (?1, ?2) ON CONFLICT(name) DO UPDATE SET spec_json = excluded.spec_json",
                params![p.name, raw],
            ) {
                warn!("[PROTOCOL] Could not save '{}': {e}", p.name);
            }
        }
    }

    pub fn save(&self, mut p: Protocol) -> Result<Protocol, String> {
        p.name = key(&p.name);
        if p.name.is_empty() {
            return Err("A protocol needs a name.".into());
        }
        if p.steps.is_empty() {
            return Err("A protocol needs at least one step.".into());
        }
        if p.steps.len().max(p.next.len()) > MAX_STEPS {
            return Err(format!("A protocol may have at most {MAX_STEPS} steps."));
        }
        if let Some(bad) = p.steps.iter().chain(&p.next).find(|s| FORBIDDEN_STEPS.contains(&s.tool.as_str())) {
            return Err(format!("'{}' cannot be a protocol step.", bad.tool));
        }
        p.trigger_phrases.retain(|t| !t.trim().is_empty());
        // (A phrase starts one protocol, the one saved last; where conditions tell two apart both
        // keep it. "Party time" was House Party's, and his own of that phrase never ran.)
        let mine: Vec<String> = p.trigger_phrases.iter().filter(|_| p.only_if.is_empty()).map(|t| spoken(t)).collect();
        let mut others = Vec::new();
        {
            let mut list = self.inner.protocols.write().unwrap_or_else(|e| e.into_inner());
            for x in list.iter_mut().filter(|x| x.name != p.name && x.only_if.is_empty() && x.trigger_phrases.iter().any(|t| mine.contains(&spoken(t)))) {
                x.trigger_phrases.retain(|t| !mine.contains(&spoken(t)));
                others.push(x.clone());
            }
            list.retain(|x| x.name != p.name);
            list.push(p.clone());
            list.sort_by(|a, b| a.name.cmp(&b.name));
        }
        for other in &others {
            info!("[PROTOCOL] '{}' starts '{}' now, no longer '{}'", mine.join("', '"), p.name, other.name);
            self.persist(other);
        }
        self.persist(&p);
        self.publish_triggers();
        Ok(p)
    }

    pub fn delete(&self, name: &str) -> bool {
        let k = key(name);
        let removed = {
            let mut list = self.inner.protocols.write().unwrap_or_else(|e| e.into_inner());
            let before = list.len();
            list.retain(|p| p.name != k);
            before != list.len()
        };
        if removed {
            if let Some(conn) = &self.inner.conn {
                let _ = conn.lock().unwrap_or_else(|e| e.into_inner()).execute("DELETE FROM protocols WHERE name = ?1", params![k]);
            }
            self.publish_triggers();
        }
        removed
    }

    // ----------------------------------------------------------------------- focus ----

    pub fn focus_remaining_ms(&self) -> Option<i64> {
        let focus = self.inner.focus.lock().unwrap_or_else(|e| e.into_inner());
        focus.as_ref().map(|f| (f.until_ms - crate::widgets::now_ms()).max(0))
    }

    /// For his next start (`goes_on`): when the focus session ends, and the toggles whose other steps are next.
    pub fn stands(&self) -> Option<Value> {
        let until = self.inner.focus.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|f| f.until_ms);
        let mut turned: Vec<String> = self.inner.turned.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect();
        turned.sort();
        (until.is_some() || !turned.is_empty()).then(|| json!({ "until": until, "turned": turned }))
    }

    pub fn take_up(&self, was: Value, modality: &ModalityStore, widgets: &WidgetEngine) {
        *self.inner.turned.lock().unwrap_or_else(|e| e.into_inner()) = serde_json::from_value(was["turned"].clone()).unwrap_or_default();
        if let Some(left) = was["until"].as_i64().map(|until| until - crate::widgets::now_ms()).filter(|left| *left > 0) {
            if let Err(e) = self.start_focus(left as f64 / 60_000.0, modality, widgets) {
                warn!("[FOCUS] It could not go on: {e}");
            }
        }
    }

    /// Silent replies (alerts still spoken), a countdown in the HUD, restore at the end.
    pub fn start_focus(&self, minutes: f64, modality: &ModalityStore, widgets: &WidgetEngine) -> Result<String, String> {
        let minutes = minutes.clamp(1.0, 240.0);
        let generation = {
            let mut g = self.inner.focus_generation.lock().unwrap_or_else(|e| e.into_inner());
            *g += 1;
            *g
        };
        let previous = {
            let mut focus = self.inner.focus.lock().unwrap_or_else(|e| e.into_inner());
            let previous = focus.as_ref().map(|f| f.previous.clone()).unwrap_or_else(|| modality.get());
            *focus = Some(FocusSession { until_ms: crate::widgets::now_ms() + (minutes * 60_000.0) as i64, previous: previous.clone(), generation });
            previous
        };
        modality.set_for_now(VoiceResponseMode::CustomCondition("only_on_alerts".into()));
        widgets.create_or_update(&json!({
            "id": "focus_session", "type": "CountdownOrStopwatch", "title": "Focus session", "mode": "countdown",
            "duration_secs": minutes * 60.0, "running": true, "elapsed_ms": 0, "alerted": false, "started_at_ms": crate::widgets::now_ms(),
        }))?;
        let (store, modality, widgets) = (self.clone(), modality.clone(), widgets.clone());
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs_f64(minutes * 60.0)).await;
            let current = store.inner.focus.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|f| f.generation);
            if current == Some(generation) {
                // The countdown widget itself announces the end; give it a moment.
                tokio::time::sleep(Duration::from_secs(3)).await;
                store.end_focus(&modality, &widgets);
            }
        });
        info!("[FOCUS] {minutes} minute session (reply mode before: {})", previous.display());
        Ok(format!("Focus mode for {minutes:.0} minutes: replies stay silent except alerts until it ends; previous reply mode {} returns afterwards.", previous.display()))
    }

    pub fn end_focus(&self, modality: &ModalityStore, widgets: &WidgetEngine) -> Option<String> {
        let session = self.inner.focus.lock().unwrap_or_else(|e| e.into_inner()).take()?;
        modality.set(session.previous.clone());
        widgets.remove("focus_session");
        info!("[FOCUS] Ended; reply mode back to {}", session.previous.display());
        Some(format!("Focus mode ended; reply mode is {} again.", session.previous.display()))
    }
}

fn step(tool: &str, args: Value) -> Step {
    Step { tool: tool.into(), args }
}

/// Whether steps set music going (true) or stop it (false).
fn music(steps: &[Step]) -> Option<bool> {
    steps.iter().find_map(|s| {
        let call = if s.tool == ORDER { as_call(s.args["order"].as_str()?)? } else { s.clone() };
        match (call.tool.as_str(), call.args["action"].as_str()?) {
            ("control_music", "play" | "play_from_playlist" | "pick_music" | "resume") => Some(true),
            ("control_music", "pause" | "stop" | "stop_all") => Some(false),
            _ => None,
        }
    })
}

/// Applications the music step launches itself: their window is placed after it.
const PLAYERS: &[&str] = &["spotify", "sonora", "music", "apple music", "itunes", "vlc", "tidal", "deezer", "foobar2000", "youtube music"];

/// What a step works on. Steps on the same thing keep their order; steps on different things
/// may run side by side. None: the step may depend on whatever came before it (a key press, a
/// shell command, "minimise everything"), so it runs alone, once all of that is done.
fn lane_of(step: &Step, index: usize) -> Option<String> {
    match step.tool.as_str() {
        "open_application" | "place_application_window" | "move_window_to_monitor" => {
            let app = str_arg(&step.args, &["app_name", "app_or_window_name", "name"])?.trim().to_lowercase();
            Some(if PLAYERS.contains(&app.as_str()) { "media".to_string() } else { format!("app:{app}") })
        }
        "control_music" | "media_and_volume_control" | "control_audio_mixer" | crate::youtube::TOOL | crate::situations::TOOL => Some("media".to_string()),
        "spawn_native_window" | "close_native_window" | "update_native_window" | "configure_interface" | "control_orb_mode" | "open_jai_view" | "hud_board" | "pop_up_ui_card" | "arrange_jai_window" => {
            Some("hud".to_string())
        }
        "set_response_modality" | "focus_mode" | "set_listening_mode" => Some("mode".to_string()),
        // A step that only reads disturbs nothing and waits for nothing.
        tool if crate::hyper_cortex::is_read_only(tool, &step.args) => Some(format!("read:{index}")),
        _ => None,
    }
}

/// The order a protocol's steps run in, as indices into `steps`: stages one after another;
/// within a stage, lanes side by side; within a lane, steps in order.
pub fn plan(steps: &[Step]) -> Vec<Vec<Vec<usize>>> {
    fn close(open: &mut Vec<(String, Vec<usize>)>, stages: &mut Vec<Vec<Vec<usize>>>) {
        if !open.is_empty() {
            stages.push(std::mem::take(open).into_iter().map(|(_, lane)| lane).collect());
        }
    }
    let mut stages: Vec<Vec<Vec<usize>>> = Vec::new();
    // The lanes of the stage being built, by what they work on.
    let mut open: Vec<(String, Vec<usize>)> = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        match lane_of(step, index) {
            Some(key) => match open.iter_mut().find(|(k, _)| *k == key) {
                Some((_, lane)) => lane.push(index),
                None => open.push((key, vec![index])),
            },
            None => {
                close(&mut open, &mut stages);
                stages.push(vec![vec![index]]);
            }
        }
    }
    close(&mut open, &mut stages);
    stages
}

/// Whether a protocol is one J.A.I. comes with (his to change all the same).
pub fn built_in(name: &str) -> bool {
    static NAMES: LazyLock<Vec<String>> = LazyLock::new(|| starter_protocols().into_iter().map(|p| p.name).collect());
    NAMES.iter().any(|n| *n == key(name))
}

fn starter_protocols() -> Vec<Protocol> {
    vec![
        Protocol {
            name: "house party".into(),
            description: "Music on, volume up, party colours.".into(),
            trigger_phrases: vec!["party time".into(), "party mode".into()],
            steps: vec![
                step("open_application", json!({ "app_name": "spotify" })),
                step("media_and_volume_control", json!({ "action": "set_volume", "level": 65 })),
                step("configure_interface", json!({ "accent_color": "magenta" })),
            ],
            ..Protocol::default()
        },
        Protocol {
            name: crate::party_lyrics::PROTOCOL.into(),
            description: "The song's lyrics over the whole monitor, in time with it, a new look for every song. With no music on, your playlist starts: change it in the step.".into(),
            trigger_phrases: vec!["party lyrics".into(), "party lyrics mode".into(), "start party lyrics".into(), "lyrics party".into()],
            steps: vec![step(crate::party_lyrics::TOOL, json!({ "action": "start", "playlist": "JaysRock" }))],
            ..Protocol::default()
        },
        Protocol {
            name: "gaming".into(),
            description: "Steam up, Discord on Monitor 2, JaysRock playing, volume at 40 %, JAI silent while a full-screen game runs.".into(),
            trigger_phrases: vec!["gaming mode".into(), "zeit zu zocken".into(), "game time".into()],
            steps: vec![
                step("open_application", json!({ "app_name": "steam" })),
                step("place_application_window", json!({ "app_name": "discord", "monitor": 2, "maximized": true })),
                step("control_music", json!({ "action": "play", "playlist_name": "JaysRock" })),
                step("media_and_volume_control", json!({ "action": "set_volume", "level": 40 })),
                step("set_response_modality", json!({ "mode": "custom_condition", "custom_condition": "mute_when_fullscreen_app_active" })),
            ],
            ..Protocol::default()
        },
        Protocol {
            name: "coding".into(),
            description: "VS Code on Monitor 1, the browser and live PC stats on Monitor 2, focus music.".into(),
            trigger_phrases: vec!["coding mode".into(), "time to code".into(), "zeit zu coden".into()],
            steps: vec![
                step("place_application_window", json!({ "app_name": "vscode", "monitor": 1, "maximized": true })),
                step("place_application_window", json!({ "app_name": "browser", "monitor": 2, "maximized": true })),
                step("spawn_native_window", json!({ "live": "pc_stats", "title": "PC Stats", "monitor": 2, "width": 520, "height": 640 })),
                step("control_music", json!({ "action": "play", "playlist_name": "Jays Focus" })),
            ],
            ..Protocol::default()
        },
        Protocol {
            name: "study".into(),
            description: "A 50-minute focus session, the timetable and the course files on screen, quiet focus music.".into(),
            trigger_phrases: vec!["study mode".into(), "time to study".into(), "lernmodus".into(), "zeit zu lernen".into()],
            steps: vec![
                step("focus_mode", json!({ "action": "start", "minutes": 50 })),
                step("open_jai_view", json!({ "view": "schedule" })),
                step("sync_study_materials_and_deadlines", json!({ "action": "list" })),
                step("control_music", json!({ "action": "play", "playlist_name": "Jays Focus" })),
                step("media_and_volume_control", json!({ "action": "set_volume", "level": 25 })),
            ],
            ..Protocol::default()
        },
        Protocol {
            name: "modding".into(),
            description: "VS Code on Monitor 1, the browser and live PC stats on Monitor 2, focus music; a failed Gradle build shows up as a card.".into(),
            trigger_phrases: vec!["modding mode".into(), "time to mod".into(), "zeit zu modden".into()],
            steps: vec![
                step("place_application_window", json!({ "app_name": "vscode", "monitor": 1, "maximized": true })),
                step("place_application_window", json!({ "app_name": "browser", "monitor": 2, "maximized": true })),
                step("spawn_native_window", json!({ "live": "pc_stats", "title": "PC Stats", "monitor": 2, "width": 520, "height": 640 })),
                step("control_music", json!({ "action": "play", "playlist_name": "Jays Focus" })),
                step("media_and_volume_control", json!({ "action": "set_volume", "level": 30 })),
            ],
            ..Protocol::default()
        },
        Protocol {
            name: "music and chill".into(),
            description: "Spotify on Monitor 2 with JaysRock, volume at 35 %, the HUD as just the core.".into(),
            trigger_phrases: vec!["music and chill".into(), "chill mode".into(), "chill time".into()],
            steps: vec![
                step("control_music", json!({ "action": "play", "playlist_name": "JaysRock" })),
                step("place_application_window", json!({ "app_name": "spotify", "monitor": 2 })),
                step("media_and_volume_control", json!({ "action": "set_volume", "level": 35 })),
                step("configure_interface", json!({ "layout": "orb" })),
            ],
            ..Protocol::default()
        },
        Protocol {
            name: "clean slate".into(),
            description: "Stealth: music paused, JAI's extra windows closed, every window out of the way.".into(),
            trigger_phrases: vec!["clear my desk".into(), "clean up my screen".into(), "stealth protocol".into(), "stealth mode".into()],
            steps: vec![
                step("control_music", json!({ "action": "pause" })),
                step("close_native_window", json!({ "id": "all" })),
                step("window_management", json!({ "action": "minimize_all" })),
            ],
            ..Protocol::default()
        },
        Protocol {
            name: "focus".into(),
            description: "A 25-minute focus session (silent except alerts).".into(),
            trigger_phrases: vec![],
            steps: vec![step("focus_mode", json!({ "action": "start", "minutes": 25 }))],
            ..Protocol::default()
        },
    ]
}

/// "Moving Discord to Monitor 2 and starting JaysRock": what engaging a protocol does, in words.
pub fn choreography(p: &Protocol) -> String {
    let app = |args: &Value| crate::apps::display_name(str_arg(args, &["app_name", "app_or_window_name", "name"]).unwrap_or("the app"));
    let mut parts: Vec<String> = Vec::new();
    for s in &p.steps {
        let phrase = match s.tool.as_str() {
            "place_application_window" | "move_window_to_monitor" => {
                let monitor = s.args.get("monitor").or_else(|| s.args.get("target_monitor")).map(|m| match m {
                    Value::String(x) => x.clone(),
                    other => other.to_string(),
                });
                Some(match monitor {
                    Some(m) if m.chars().all(|c| c.is_ascii_digit()) => format!("moving {} to Monitor {m}", app(&s.args)),
                    Some(m) => format!("moving {} to the {m} monitor", app(&s.args)),
                    None => format!("bringing up {}", app(&s.args)),
                })
            }
            "open_application" => Some(format!("opening {}", app(&s.args))),
            "control_music" => match (str_arg(&s.args, &["action"]), str_arg(&s.args, &["playlist_name", "song_name"])) {
                (Some("play") | None, Some(name)) => Some(format!("starting {name}")),
                (Some("pause"), _) => Some("pausing the music".into()),
                _ => None,
            },
            "spawn_native_window" => str_arg(&s.args, &["live"]).map(|l| format!("opening the {} window", l.replace('_', " "))),
            "close_native_window" => Some("closing my extra windows".into()),
            "window_management" if str_arg(&s.args, &["action"]) == Some("minimize_all") => Some("clearing the desktop".into()),
            _ => None,
        };
        if let Some(phrase) = phrase {
            parts.push(phrase);
        }
    }
    parts.truncate(3);
    let mut sentence = match parts.as_slice() {
        [] => return String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    if let Some(first) = sentence.get(..1) {
        sentence = first.to_uppercase() + &sentence[1..];
    }
    format!("{sentence}.")
}

/// "Gaming" → "Gaming Protocol", "music and chill" → "Music And Chill Protocol".
pub fn display_name(name: &str) -> String {
    let title: Vec<String> = name
        .split_whitespace()
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect();
    format!("{} Protocol", title.join(" ").replace(" And ", " & "))
}

/// Its steps in plain words, numbered: "1. Open Steam; 2. Play my rock playlist".
fn steps_said(steps: &[Step]) -> String {
    steps.iter().enumerate().map(|(i, s)| format!("{}. {}", i + 1, s.words())).collect::<Vec<_>>().join("; ")
}

/// What a protocol does ("what does the gaming protocol do").
pub fn described(p: &Protocol) -> String {
    let only_if: String = p.only_if.iter().map(|line| format!(", and {line}")).collect();
    let when = if p.when.is_empty() { String::new() } else { format!(" It runs by itself when {}{only_if}.", p.when.join(", or when ")) };
    let next = if p.next.is_empty() { String::new() } else { format!(" The next time: {}.", steps_said(&p.next)) };
    let also = if p.trigger_phrases.is_empty() { String::new() } else { format!(" It answers to \"{}\" as well.", p.trigger_phrases.join("\" and \"")) };
    format!("The {}, Sir: {}.{next}{when}{also}", display_name(&p.name), steps_said(&p.steps))
}

/// The step he means: its number ("step 2", "the second step", "the last one") or its words.
fn which_step(steps: &[Step], said: &str) -> Option<usize> {
    const ORDINALS: [&[&str]; 5] = [&["first", "ersten", "erste"], &["second", "zweiten", "zweite"], &["third", "dritten", "dritte"], &["fourth", "vierten", "vierte"], &["fifth", "fünften", "fünfte"]];
    let s = said.trim().to_lowercase();
    let words: Vec<&str> = s.split_whitespace().filter(|w| !matches!(*w, "the" | "step" | "one" | "den" | "der" | "schritt" | "number" | "nummer")).collect();
    let numbered = match words.as_slice() {
        [w] if w.parse::<usize>().is_ok_and(|n| n >= 1) => w.parse::<usize>().ok().map(|n| n - 1),
        [w] if matches!(*w, "last" | "letzten" | "letzte") => steps.len().checked_sub(1),
        [w] => ORDINALS.iter().position(|names| names.contains(w)),
        _ => None,
    };
    if let Some(at) = numbered {
        return (at < steps.len()).then_some(at);
    }
    let said: String = words.join(" ");
    let near = |s: &Step| {
        let w = s.words().to_lowercase();
        if w.contains(&said) || (!w.is_empty() && said.contains(&w)) { 1.0 } else { strsim::jaro_winkler(&w, &said) }
    };
    steps.iter().enumerate().map(|(i, s)| (i, near(s))).filter(|(_, score)| *score >= 0.85).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}

/// A protocol changed by his word, and the line that says so: `add_step` (`step` in his
/// words, or `steps`), `remove_step` (`step`: its words or its number), `rename` (`new_name`),
/// `update` (what is given replaces what was; the rest stays as it was).
pub fn edit(was: &Protocol, action: &str, args: &Value) -> Result<(Protocol, String), String> {
    let mut p = was.clone();
    let shown = display_name(&p.name);
    let said = str_arg(args, &["step", "order", "words"]).unwrap_or("").trim();
    let line = match action {
        "add_step" | "add_steps" => {
            let new: Vec<Step> = if said.is_empty() { parse_steps(args) } else { Step::of_line(said).into_iter().collect() };
            if new.is_empty() {
                return Err(format!("What should the {shown} do as well, Sir?"));
            }
            let mut words = new.iter().map(Step::words).collect::<Vec<_>>().join(", then ");
            if let Some(first) = words.get(..1) {
                words = first.to_lowercase() + &words[1..];
            }
            p.steps.extend(new);
            format!("Done, Sir. The {shown} will {words} as well; that makes {} steps.", p.steps.len())
        }
        "remove_step" => {
            let at = which_step(&p.steps, said).ok_or_else(|| format!("The {shown} has no step \"{said}\", Sir. Its steps: {}.", steps_said(&p.steps)))?;
            if p.steps.len() == 1 {
                return Err(format!("That is the {shown}'s only step, Sir."));
            }
            let gone = p.steps.remove(at);
            format!("Done, Sir. The {shown} no longer does \"{}\"; {} steps are left.", gone.words(), p.steps.len())
        }
        "rename" => {
            let new = str_arg(args, &["new_name", "to"]).unwrap_or("").trim();
            if new.is_empty() {
                return Err("What should it be called, Sir?".into());
            }
            p.name = new.to_string();
            format!("Done, Sir. It is the {} now.", display_name(&key(new)))
        }
        _ => {
            if let Some(d) = str_arg(args, &["description"]) {
                p.description = d.to_string();
            }
            if let Some(t) = args.get("trigger_phrases").and_then(Value::as_array) {
                p.trigger_phrases = t.iter().filter_map(|v| v.as_str().map(String::from)).collect();
            }
            let steps = parse_steps(args);
            if !steps.is_empty() {
                p.steps = steps;
            }
            if let Some(new) = str_arg(args, &["new_name"]) {
                p.name = new.to_string();
            }
            format!("Done, Sir. The {} now does this: {}.", display_name(&key(&p.name)), steps_said(&p.steps))
        }
    };
    Ok((p, line))
}

/// One application window of a captured workspace.
#[derive(Debug, Clone, PartialEq)]
pub struct CapturedWindow {
    pub process: String,
    pub exe: String,
    pub title: String,
    pub monitor: usize,
    /// Visible bounds relative to the monitor's work area (x, y, width, height).
    pub rect: [i32; 4],
    pub maximized: bool,
}

/// Processes that are part of Windows (or of KDE), not Sir's workspace.
fn is_shell_process(p: &str) -> bool {
    matches!(
        p,
        "" | "explorer" | "applicationframehost" | "textinputhost" | "shellexperiencehost" | "searchhost" | "startmenuexperiencehost"
            | "systemsettings" | "lockapp" | "jai" | "nvidia overlay" | "gamebar" | "widgets" | "shellhost" | "crossdeviceresume"
            | "plasmashell" | "krunner" | "kwin_wayland"
    )
}

/// The open application windows: one per program (its top window), with monitor and place.
#[cfg(windows)]
pub fn scan_workspace() -> Vec<CapturedWindow> {
    use crate::win32;
    let monitors = crate::monitors::list();
    let mut out: Vec<CapturedWindow> = Vec::new();
    for w in win32::app_windows() {
        if win32::is_jai_window(&w) || is_shell_process(&w.process) || matches!(w.class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            continue;
        }
        if out.iter().any(|c| c.process == w.process) {
            continue;
        }
        let Some((rect, maximized, minimised)) = win32::window_state(w.hwnd) else { continue };
        if minimised {
            continue;
        }
        // Maximised windows: the monitor they fill; others: where their centre is.
        let (cx, cy) = (rect[0] + rect[2] / 2, rect[1] + rect[3] / 2);
        let Some(index) = crate::monitors::monitor_at(&monitors, cx, cy) else { continue };
        let work = monitors[index - 1].work;
        out.push(CapturedWindow {
            process: w.process.clone(),
            exe: win32::process_path(w.pid).unwrap_or_default(),
            title: w.title.clone(),
            monitor: index,
            rect: [rect[0] - work[0], rect[1] - work[1], rect[2], rect[3]],
            maximized,
        });
    }
    out
}

/// KDE: Plasma's window list, the same way (a program's exe stays empty: it starts by its name).
#[cfg(not(windows))]
pub fn scan_workspace() -> Vec<CapturedWindow> {
    use crate::plasma::state;
    let monitors = crate::monitors::list();
    let me = std::process::id();
    let mut out: Vec<CapturedWindow> = Vec::new();
    for w in crate::plasma::windows() {
        let process = w.program();
        if w.pid == me || w.is(state::SKIP_TASKBAR) || w.is(state::MINIMIZED) || is_shell_process(&process.to_lowercase()) || out.iter().any(|c| c.process == process) {
            continue;
        }
        let [x, y, width, height] = w.geometry;
        let Some(index) = crate::monitors::monitor_at(&monitors, x + width / 2, y + height / 2) else { continue };
        let work = monitors[index - 1].work;
        out.push(CapturedWindow { process, exe: String::new(), title: w.title.clone(), monitor: index, rect: [x - work[0], y - work[1], width, height], maximized: w.is(state::MAXIMIZED) });
    }
    out
}

/// The steps that rebuild a captured workspace.
pub fn workspace_steps(apps: &[CapturedWindow], jai_windows: &[crate::widgets::NativeWindowSpec], music: Option<&crate::music::LibraryItem>) -> Vec<Step> {
    let mut steps: Vec<Step> = apps
        .iter()
        .map(|a| {
            step(
                "place_application_window",
                json!({
                    "app_name": a.process, "exe_path": a.exe, "title": a.title, "monitor": a.monitor,
                    "x": a.rect[0], "y": a.rect[1], "width": a.rect[2], "height": a.rect[3], "maximized": a.maximized,
                }),
            )
        })
        .collect();
    for w in jai_windows {
        let live = w.live_kinds();
        if let Some(kind) = live.first() {
            let mut args = json!({ "id": w.id, "title": w.title, "live": kind, "width": w.actual.map(|a| a[2]).unwrap_or(w.width), "height": w.actual.map(|a| a[3]).unwrap_or(w.height) });
            if let Some(m) = w.monitor {
                args["monitor"] = json!(m);
            }
            if live.len() > 1 {
                args["add_content"] = json!(live[1..]);
            }
            if w.always_on_top {
                args["always_on_top"] = json!(true);
            }
            steps.push(step("spawn_native_window", args));
        }
    }
    if let Some(m) = music {
        let key = if m.kind == crate::music::ItemKind::Track { "song_name" } else { "playlist_name" };
        steps.push(step("control_music", json!({ "action": "play", key: m.name })));
    }
    steps.truncate(MAX_STEPS);
    steps
}

pub fn tool_definitions() -> Vec<Value> {
    vec![
        json!({"type": "function", "function": {
            "name": "manage_stark_protocol",
            "description": "Stark Protocols: named workspace setups and routines. execute_protocol (\"initiate coding protocol\": launches apps, moves windows to their monitors, opens live windows, starts music); capture_current_workspace (\"save my current setup as Gaming Protocol\": records every open app's monitor, position and size, your live windows and the playlist); list; describe (its steps); edit (opens it in the protocol window); create (steps [{tool, args}], or {tool: \"order\", args: {order: \"open Spotify\"}} for a step in Sir's words; or only sentence: \"when I clap twice and say party time, open Spotify\"); add_step / remove_step (step: in Sir's words, or its number); rename (new_name); update (only what is given changes); delete.",
            "parameters": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["execute_protocol", "capture_current_workspace", "list", "describe", "edit", "create", "add_step", "remove_step", "rename", "update", "delete"]},
                "protocol_name": {"type": "string"},
                "sentence": {"type": "string"},
                "step": {"type": "string"},
                "new_name": {"type": "string"},
                "description": {"type": "string"},
                "trigger_phrases": {"type": "array", "items": {"type": "string"}},
                "steps": {"type": "array", "items": {"type": "object", "properties": {"tool": {"type": "string"}, "args": {"type": "object"}}}}
            }, "required": ["action"]}
        }}),
        json!({"type": "function", "function": {
            "name": "focus_mode",
            "description": "Focus session: action start (minutes, default 25) keeps you silent except for alerts and shows a countdown; stop ends it early.",
            "parameters": {"type": "object", "properties": {
                "action": {"type": "string", "enum": ["start", "stop"]},
                "minutes": {"type": "number"}
            }, "required": ["action"]}
        }}),
    ]
}

/// Parses `steps` from tool arguments (also accepts "tool" / "name" and "args" / "arguments").
pub fn parse_steps(args: &Value) -> Vec<Step> {
    args.get("steps")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|s| {
                    let tool = str_arg(s, &["tool", "name", "function"])?.to_string();
                    let args = s.get("args").or_else(|| s.get("arguments")).cloned().unwrap_or_else(|| json!({}));
                    Some(Step { tool, args })
                })
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One test: the trigger table is process-wide.
    #[test]
    fn engage_phrases_find_protocols_and_new_ones_are_validated() {
        let store = ProtocolStore::in_memory();
        assert!(store.get("House Party Protocol").is_some());
        assert_eq!(match_utterance("engage the house party protocol").as_deref(), Some("house party"));
        assert_eq!(match_utterance("house party protocol").as_deref(), Some("house party"));
        assert_eq!(match_utterance("aktiviere das gaming protokoll").as_deref(), Some("gaming"));
        assert_eq!(match_utterance("gaming mode").as_deref(), Some("gaming"));
        assert_eq!(match_utterance("initiate house partie protocol").as_deref(), Some("house party"));
        assert_eq!(match_utterance("engage the barn door protocol"), None);
        assert_eq!(match_utterance("open spotify"), None);

        let saved = store
            .save(Protocol {
                name: "Movie Night Protocol".into(),
                trigger_phrases: vec!["movie time".into()],
                steps: parse_steps(&json!({"steps": [{"tool": "media_and_volume_control", "arguments": {"action": "set_volume", "level": 30}}]})),
                ..Protocol::default()
            })
            .unwrap();
        assert_eq!(saved.name, "movie night");
        assert_eq!(match_utterance("movie time").as_deref(), Some("movie night"));
        // Sir's own (2026-11-21): his phrase wins over the built-in homecoming, a step is his words
        // or a tool's call, and the protocol window reads both in plain words.
        let lines = ["open Spotify", "media_and_volume_control {\"action\":\"set_volume\",\"level\":30}"];
        store
            .save(Protocol { name: "daddy".into(), trigger_phrases: vec!["Wake up, Daddy's home!".into()], when: vec!["Max comes online".into()], steps: lines.iter().filter_map(|l| Step::of_line(l)).collect(), ..Protocol::default() })
            .unwrap();
        // (Every store another test opens publishes its own phrases: the table is published
        // again before each look, and the phrase is withdrawn at once.)
        let (said, routed) = (0..20)
            .map(|_| {
                store.publish_triggers();
                (his_phrase("wake up daddy is home"), crate::phrasings::route("Wake up, daddy's home.").map(|(tool, args)| (tool, args["protocol_name"].clone())))
            })
            .find(|(said, routed)| said.is_some() && routed.as_ref().is_some_and(|(tool, _)| tool == "manage_stark_protocol"))
            .unwrap_or_default();
        let daddy = store.get("daddy").unwrap();
        assert!(store.delete("daddy"));
        assert_eq!(said.as_deref(), Some("daddy"));
        assert_eq!(routed, Some(("manage_stark_protocol".to_string(), json!("daddy"))));
        assert_eq!(daddy.steps[0], Step { tool: ORDER.into(), args: json!({"order": "open Spotify"}) });
        assert_eq!(daddy.steps[1], Step { tool: "media_and_volume_control".into(), args: json!({"action": "set_volume", "level": 30}) });
        assert_eq!(daddy.steps.iter().map(Step::words).collect::<Vec<_>>(), ["open Spotify", "Set the volume to 30 %"]);
        assert_eq!(Step::of_line("  "), None);
        assert!(store.save(Protocol { name: "loop".into(), steps: vec![step("protocols", json!({}))], ..Protocol::default() }).is_err());
        // A phrase another one has goes to the one saved last (his "party time" started House Party).
        let named = |name: &str| Protocol { name: name.into(), steps: vec![step("open_application", json!({"app_name": "Firefox"}))], trigger_phrases: vec!["It's my time".into()], ..Protocol::default() };
        store.save(named("a first")).unwrap();
        store.save(named("his own")).unwrap();
        assert!(store.get("a first").unwrap().trigger_phrases.is_empty() && store.get("his own").unwrap().trigger_phrases.len() == 1);
        for (words, secs) in [("wait ten seconds", 10), ("warte fünf Minuten", 300), ("wait 3 seconds", 3)] {
            assert_eq!(pause(words), Some(Duration::from_secs(secs)), "{words}");
        }
        assert_eq!(pause("wait for me at the door"), None);
        assert!(store.delete("movie night"));

        // The Stark Protocols Sir names: study, modding, gaming, house party.
        for (said, name) in [("engage the study protocol", "study"), ("study mode", "study"), ("zeit zu lernen", "study"), ("initiate modding protocol", "modding"), ("time to mod", "modding"), ("gaming protocol", "gaming"), ("party mode", "house party")] {
            assert_eq!(match_utterance(said).as_deref(), Some(name), "{said}");
        }
        assert_eq!(match_utterance("study time"), None, "that phrase is Sir's to teach a macro");
    }

    #[test]
    fn independent_steps_run_side_by_side_and_dependent_ones_keep_their_order() {
        let store = ProtocolStore::in_memory();
        let stages = |name: &str| plan(&store.get(name).unwrap().steps);
        // Gaming: Steam, Discord, the music with its volume, and the reply mode — four lanes.
        assert_eq!(stages("gaming"), vec![vec![vec![0], vec![1], vec![2, 3], vec![4]]]);
        // Modding: two applications, the stats window, the music then its volume.
        assert_eq!(stages("modding"), vec![vec![vec![0], vec![1], vec![2], vec![3, 4]]]);
        // Study: the focus session, the timetable, the course files (a read), the music then its volume.
        assert_eq!(stages("study"), vec![vec![vec![0], vec![1], vec![2], vec![3, 4]]]);
        // House party: Spotify is the player, so its start, the volume stay in order; the colours beside them.
        assert_eq!(stages("house party"), vec![vec![vec![0, 1], vec![2]]]);
        // The player's window is placed after the music step that launches it.
        assert_eq!(stages("music and chill"), vec![vec![vec![0, 1, 2], vec![3]]]);
        // "Minimise everything" waits for all before it and runs alone.
        assert_eq!(stages("clean slate"), vec![vec![vec![0], vec![1]], vec![vec![2]]]);
        // A step that may depend on what came before splits the plan around it; every step is
        // planned exactly once.
        let custom = vec![
            step("open_application", json!({ "app_name": "notepad" })),
            step("open_application", json!({ "app_name": "discord" })),
            step("run_shell_command", json!({ "command": "echo hi" })),
            step("place_application_window", json!({ "app_name": "notepad", "monitor": 2 })),
            step("get_system_status", json!({})),
            step("open_application", json!({})),
        ];
        assert_eq!(plan(&custom), vec![vec![vec![0], vec![1]], vec![vec![2]], vec![vec![3], vec![4]], vec![vec![5]]]);
        let mut all: Vec<usize> = plan(&custom).into_iter().flatten().flatten().collect();
        all.sort_unstable();
        assert_eq!(all, (0..custom.len()).collect::<Vec<_>>());
        assert!(plan(&[]).is_empty());
    }

    /// One line as it starts, then its steps without a word: only a step that asks something is
    /// answered aloud (Sir, 2026-11-21).
    #[test]
    fn a_protocol_says_one_line_and_only_questions_are_answered() {
        assert_eq!(activating("gaming"), "Activating the Gaming Protocol, Sir.");
        for (args, starts) in [(json!({}), true), (json!({ "action": "engage" }), true), (json!({ "action": "Execute Protocol" }), true), (json!({ "action": "list" }), false), (json!({ "action": "capture" }), false)] {
            assert_eq!(runs(&args), starts, "{args}");
        }
        for order in ["what's the weather?", "tell me the weather", "read my emails", "what is on my schedule today", "wie wird das Wetter", "sag mir die Uhrzeit"] {
            assert!(wants_an_answer(order), "{order}");
        }
        for order in ["open Discord", "play my gym playlist", "set the volume to 40", "move Spotify to monitor 2", "öffne Discord", "dim the lights"] {
            assert!(!wants_an_answer(order), "{order}");
        }
    }

    /// Sir, 2026-11-26: his protocols changed by his word, a step at a time.
    #[test]
    fn a_protocol_is_changed_a_step_at_a_time() {
        let steps = |lines: &[&str]| lines.iter().filter_map(|l| Step::of_line(l)).collect::<Vec<_>>();
        let p = Protocol { name: "gaming".into(), trigger_phrases: vec!["gaming mode".into()], when: vec!["Minecraft starts".into()], steps: steps(&["open Steam", "open Discord", "play my rock playlist"]), ..Protocol::default() };
        let (added, line) = edit(&p, "add_step", &json!({"step": "set the volume to 30"})).expect("added");
        assert_eq!(added.steps.last(), Step::of_line("set the volume to 30").as_ref());
        assert_eq!((added.when.clone(), added.trigger_phrases.clone()), (p.when.clone(), p.trigger_phrases.clone()), "what starts it stays");
        assert!(line.contains("set the volume to 30 as well"), "{line}");
        for (said, left) in [
            ("discord", ["open Steam", "play my rock playlist"]),
            ("step 1", ["open Discord", "play my rock playlist"]),
            ("the second one", ["open Steam", "play my rock playlist"]),
            ("the last step", ["open Steam", "open Discord"]),
        ] {
            assert_eq!(edit(&p, "remove_step", &json!({"step": said})).expect(said).0.steps, steps(&left), "{said}");
        }
        assert!(edit(&p, "remove_step", &json!({"step": "teleport me"})).unwrap_err().contains("Its steps: 1. open Steam"));
        let one = Protocol { steps: steps(&["open Steam"]), ..p.clone() };
        assert!(edit(&one, "remove_step", &json!({"step": "steam"})).unwrap_err().contains("only step"));
        let (renamed, line) = edit(&p, "rename", &json!({"new_name": "focus"})).expect("renamed");
        assert_eq!((renamed.name.as_str(), renamed.steps.len()), ("focus", 3));
        assert!(line.contains("Focus Protocol"), "{line}");
        let (updated, _) = edit(&p, "update", &json!({"description": "for the evening"})).expect("updated");
        assert_eq!((updated.description.as_str(), &updated.steps), ("for the evening", &p.steps), "only what is given changes");
        let said = described(&p);
        assert!(said.contains("1. open Steam; 2. open Discord") && said.contains("Minecraft starts") && said.contains("gaming mode"), "{said}");
    }

    /// Sir, 2026-12-03: a protocol's steps all happen at once, "except if stated in the
    /// protocol". His words the fast path knows start with the rest; "wait …" holds back what
    /// follows; a question, and an order that waits for his yes, follow as if he had said them.
    #[test]
    fn a_protocols_steps_start_at_once_unless_it_says_wait() {
        for (said, secs) in [("wait 10 seconds", 10), ("Wait a minute.", 60), ("then wait 2 minutes", 120), ("warte 5 Sekunden", 5), ("warte eine Minute", 60), ("wait one hour", 3600)] {
            assert_eq!(pause(said), Some(Duration::from_secs(secs)), "{said}");
        }
        for said in ["wait for me", "wait", "open Steam", "wait until 5 pm", "pause the music"] {
            assert_eq!(pause(said), None, "{said}");
        }
        let steps: Vec<Step> = ["open Steam", "pause the music", "wait 10 seconds", "set the volume to 30", "what time is it", "shut down my PC", "tell me"].iter().filter_map(|l| Step::of_line(l)).collect();
        let (parts, told) = phases(&steps, false);
        assert!(told, "a step says \"tell me\"");
        // Set off by a message, "read it out" is the message (said by `kit_notes::wrote`), not a
        // step; set off by his word it stays the order it was.
        let reads: Vec<Step> = ["read it out", "open Steam"].iter().filter_map(|l| Step::of_line(l)).collect();
        assert!(phases(&reads, true).1 && !phases(&reads, false).1);
        assert_eq!(phases(&reads, true).0[0].1.len() + phases(&reads, true).0[0].2.len(), 1, "only Steam is left to do");
        let calls = |part: &Phase| part.1.iter().map(|s| format!("{} {}", s.tool, s.args)).collect::<Vec<_>>();
        assert_eq!(parts.len(), 2, "{parts:?}");
        assert_eq!(parts[0].0, Duration::ZERO);
        assert_eq!(calls(&parts[0]).len(), 2, "both start at once: {:?}", calls(&parts[0]));
        assert!(calls(&parts[0])[0].starts_with("open_application "), "{:?}", calls(&parts[0]));
        assert!(parts[0].2.is_empty(), "{:?}", parts[0].2);
        assert_eq!(parts[1].0, Duration::from_secs(10));
        assert_eq!(calls(&parts[1]).len(), 1, "{:?}", calls(&parts[1]));
        assert_eq!(parts[1].2, ["what time is it", "shut down my PC"], "a question and the power follow as said");
        assert!(parts.iter().flat_map(|p| &p.1).all(|s| s.tool != ORDER));
        // A built-in step is a call already; a protocol without a pause is one part.
        let gaming = starter_protocols().into_iter().find(|p| p.name == "gaming").unwrap();
        assert_eq!(phases(&gaming.steps, false).0, vec![(Duration::ZERO, gaming.steps.clone(), Vec::new())]);
        // His switch: it starts without its line, and keeps that when saved and read again.
        let store = ProtocolStore::in_memory();
        let saved = store.save(Protocol { quiet: true, ..gaming }).unwrap();
        assert!(saved.quiet && store.get("gaming").unwrap().quiet);
        assert!(!serde_json::to_string(&Protocol { quiet: false, ..saved.clone() }).unwrap().contains("quiet"), "a protocol that speaks stores as before");
        assert!(serde_json::from_str::<Protocol>(&serde_json::to_string(&saved).unwrap()).unwrap().quiet);
    }

    /// Sir, 2026-12-11: a toggle does one thing, and the next time the other; where the one sets
    /// music going and the other stops it, what plays decides.
    #[test]
    fn a_toggle_does_the_one_thing_then_the_other() {
        let steps = |line: &str| Step::of_line(line).into_iter().collect::<Vec<_>>();
        let store = ProtocolStore::in_memory();
        let toggle = Protocol { name: "toggle".into(), when: vec!["I snap my fingers".into()], only_if: vec!["no game is running".into()], steps: steps("open Spotify"), next: steps("close Spotify"), ..Protocol::default() };
        let toggle = store.save(toggle).unwrap();
        assert_eq!((0..3).map(|_| store.due(&toggle, false)[0].words()).collect::<Vec<_>>(), ["open Spotify", "close Spotify", "open Spotify"]);
        let said = described(&toggle);
        assert!(said.contains("The next time: 1. close Spotify.") && said.contains("when I snap my fingers, and no game is running."), "{said}");
        let music = Protocol { steps: steps("play my rock playlist"), next: steps("pause the music"), ..toggle.clone() };
        assert_eq!([true, false, false].map(|playing| store.due(&music, playing)[0].words()), ["pause the music", "play my rock playlist", "play my rock playlist"]);
        assert!(store.save(Protocol { next: vec![step("protocols", json!({}))], ..toggle.clone() }).is_err());
        assert_eq!(serde_json::from_str::<Protocol>(&serde_json::to_string(&toggle).unwrap()).unwrap(), toggle);
        let plain = serde_json::to_string(&store.get("gaming").unwrap()).unwrap();
        assert!(!plain.contains("only_if") && !plain.contains("next"), "one without them stores as before: {plain}");
    }
}
