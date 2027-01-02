//! The fifteen field systems on top of the Stark hub: Stark Air-Drop, Instant Replay, the Project
//! Architect, the Exam Coach, the Network Guardian, the Deal Sniper, the Media Grabber, the Stress
//! Tester, the Deep Researcher, the Sandbox Runner, the Minecraft Doctor, the Mobile Scanner, the
//! Finance Tracker, the File Janitor and the Smart Alarm.
//!
//! This hub owns their shared state, tool schemas, dispatcher, background work, deterministic
//! voice routes ("clip that", "quiz me on photosynthesis", "wake me at 6:30") and the small
//! helpers they share (PowerShell, child processes, native result windows, folders).

use crate::integration_router::{Mode, Route};
use crate::tools::ToolContext;
use crate::pattern::Regex;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;

/// Shared state of the field systems (cheap to clone).
#[derive(Clone)]
pub struct Features {
    pub replay: crate::instant_replay::Replay,
    pub exam: crate::exam_coach::ExamCoach,
    pub deals: crate::deal_sniper::DealSniper,
    pub finance: crate::finance_tracker::Finance,
    pub janitor: crate::file_janitor::Janitor,
    pub alarm: crate::smart_alarm::AlarmClock,
    pub airdrop: crate::airdrop_bridge::AirDrop,
    pub scanner: crate::mobile_scanner::Scanner,
    pub media: crate::media_grabber::MediaJobs,
    /// The workbench: flashcards, screen time, routines, thermals, clipboard history.
    pub bench: crate::workbench::Workbench,
}

impl Features {
    pub fn open(db: &Path) -> Self {
        let warn = |what: &str, e: String| tracing::warn!("[FEATURES] {what} cannot be persisted ({e}); it lasts for this session only.");
        let deals = crate::deal_sniper::DealSniper::open(db).unwrap_or_else(|e| {
            warn("Price snipers", e);
            crate::deal_sniper::DealSniper::in_memory()
        });
        let finance = crate::finance_tracker::Finance::open(db).unwrap_or_else(|e| {
            warn("Finances", e);
            crate::finance_tracker::Finance::in_memory()
        });
        let alarm = crate::smart_alarm::AlarmClock::open(db).unwrap_or_else(|e| {
            warn("Alarms", e);
            crate::smart_alarm::AlarmClock::in_memory()
        });
        let dir = db.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
        Self::with(deals, finance, alarm, crate::file_janitor::Janitor::new(dir.join("jai_cleanup")), crate::workbench::Workbench::open(db))
    }

    pub fn in_memory() -> Self {
        Self::with(
            crate::deal_sniper::DealSniper::in_memory(),
            crate::finance_tracker::Finance::in_memory(),
            crate::smart_alarm::AlarmClock::in_memory(),
            crate::file_janitor::Janitor::new(std::env::temp_dir().join("jai_cleanup_test")),
            crate::workbench::Workbench::in_memory(),
        )
    }

    fn with(deals: crate::deal_sniper::DealSniper, finance: crate::finance_tracker::Finance, alarm: crate::smart_alarm::AlarmClock, janitor: crate::file_janitor::Janitor, bench: crate::workbench::Workbench) -> Self {
        Self {
            bench,
            replay: crate::instant_replay::Replay::default(),
            exam: crate::exam_coach::ExamCoach::default(),
            deals,
            finance,
            janitor,
            alarm,
            airdrop: crate::airdrop_bridge::AirDrop::default(),
            scanner: crate::mobile_scanner::Scanner::default(),
            media: crate::media_grabber::MediaJobs::default(),
        }
    }

    /// The rolling screen buffer, the deal checks and the alarm clock.
    pub fn start_background(&self, tools: &ToolContext) {
        self.replay.start(tools.config.clone());
        self.deals.start(tools.clone());
        self.alarm.start(tools.clone());
        self.bench.start_background(tools);
    }

    /// Lines for the live context block.
    pub fn live_context(&self) -> String {
        let mut out = String::new();
        if let Some(line) = self.exam.describe() {
            out.push_str(&line);
            out.push('\n');
        }
        if let Some(line) = self.alarm.describe() {
            out.push_str(&line);
            out.push('\n');
        }
        let snipers = self.deals.active_count();
        if snipers > 0 {
            out.push_str(&format!("Price snipers watching: {snipers} (manage_price_sniper)\n"));
        }
        if let Some(line) = self.media.describe() {
            out.push_str(&line);
            out.push('\n');
        }
        if let Some(line) = self.bench.live_context() {
            out.push_str(&line);
            out.push('\n');
        }
        out
    }
}

// --------------------------------------------------------------------------- tools ----

/// (tool, core node) of every field-system tool.
const TOOL_NODES: &[(&str, &str)] = &[
    ("beam_to_device", "airdrop"),
    ("save_instant_replay", "replay"),
    ("spawn_coding_project", "architect"),
    ("start_oral_exam_session", "exam"),
    ("answer_oral_exam", "exam"),
    ("diagnose_network_and_ping", "network"),
    ("manage_price_sniper", "deals"),
    ("download_or_extract_media", "media"),
    ("stress_test_idea_or_code", "stress"),
    ("start_background_research", "research"),
    ("run_sandbox_calculation_or_script", "sandbox"),
    ("diagnose_minecraft_or_server", "minecraft"),
    ("scan_with_phone", "scanner"),
    ("manage_finances_and_goals", "finance"),
    ("smart_folder_cleanup", "janitor"),
    ("undo_last_cleanup", "janitor"),
    ("set_smart_morning_alarm", "alarm"),
];

pub fn is_tool(name: &str) -> bool {
    TOOL_NODES.iter().any(|(t, _)| *t == name) || crate::workbench::is_tool(name)
}

/// The tool name as `'static` (routes and fast-path intents need one).
pub fn static_name(name: &str) -> Option<&'static str> {
    TOOL_NODES.iter().map(|(t, _)| *t).find(|t| *t == name).or_else(|| crate::workbench::static_name(name))
}

pub fn node_of(name: &str) -> Option<&'static str> {
    TOOL_NODES.iter().find(|(t, _)| *t == name).map(|(_, n)| *n).or_else(|| crate::workbench::is_tool(name).then_some("context"))
}

/// Tools that take a few seconds (JAI acknowledges first).
pub fn is_slow(name: &str) -> bool {
    matches!(
        name,
        "diagnose_network_and_ping"
            | "spawn_coding_project"
            | "stress_test_idea_or_code"
            | "run_sandbox_calculation_or_script"
            | "diagnose_minecraft_or_server"
            | "start_oral_exam_session"
            | "answer_oral_exam"
            | "save_instant_replay"
            | "smart_folder_cleanup"
    )
}

pub fn tool_definitions() -> Vec<Value> {
    let mut all = field_definitions();
    all.extend(crate::workbench::tool_definitions());
    all
}

fn field_definitions() -> Vec<Value> {
    vec![
        crate::airdrop_bridge::tool_definition(),
        crate::instant_replay::tool_definition(),
        crate::project_architect::tool_definition(),
        crate::exam_coach::tool_definition(),
        crate::exam_coach::answer_tool_definition(),
        crate::network_guardian::tool_definition(),
        crate::deal_sniper::tool_definition(),
        crate::media_grabber::tool_definition(),
        crate::stress_tester::tool_definition(),
        crate::deep_researcher::tool_definition(),
        crate::sandbox_runner::tool_definition(),
        crate::minecraft_doctor::tool_definition(),
        crate::mobile_scanner::tool_definition(),
        crate::finance_tracker::tool_definition(),
        crate::file_janitor::tool_definition(),
        crate::file_janitor::undo_tool_definition(),
        crate::smart_alarm::tool_definition(),
    ]
}

pub async fn run_tool(tools: &ToolContext, name: &str, args: &Value) -> Result<String, String> {
    if crate::workbench::is_tool(name) {
        return crate::workbench::run_tool(tools, name, args).await;
    }
    let node = node_of(name).unwrap_or("brain");
    tools.stark.pulse(&["brain", node], false);
    let f = &tools.stark.features;
    match name {
        "beam_to_device" => crate::airdrop_bridge::run_tool(tools, args).await,
        "save_instant_replay" => f.replay.save(tools, args).await,
        "spawn_coding_project" => crate::project_architect::run_tool(tools, args).await,
        "start_oral_exam_session" => f.exam.start(tools, args).await,
        "answer_oral_exam" => f.exam.answer(tools, args).await,
        "diagnose_network_and_ping" => crate::network_guardian::run_tool(tools, args).await,
        "manage_price_sniper" => f.deals.tool(tools, args).await,
        "download_or_extract_media" => f.media.tool(tools, args).await,
        "stress_test_idea_or_code" => crate::stress_tester::run_tool(tools, args).await,
        "start_background_research" => crate::deep_researcher::run_tool(tools, args),
        "run_sandbox_calculation_or_script" => crate::sandbox_runner::run_tool(tools, args).await,
        "diagnose_minecraft_or_server" => crate::minecraft_doctor::run_tool(tools, args).await,
        "scan_with_phone" => f.scanner.tool(tools, args),
        "manage_finances_and_goals" => f.finance.tool(tools, args),
        "smart_folder_cleanup" => f.janitor.tool(tools, args).await,
        "undo_last_cleanup" => f.janitor.undo(),
        "set_smart_morning_alarm" => {
            crate::phone_alarms::joined(&f.alarm);
            let (before, there) = (f.alarm.stamp(), crate::smart_alarm::on_his_phone());
            let said = f.alarm.tool(tools, args);
            crate::phone_alarms::handed_on(tools, before, there && !crate::smart_alarm::on_his_phone(), said).await
        }
        other => Err(format!("Unknown field-system tool '{other}'.")),
    }
}

// ------------------------------------------------------------------------- voice routes ----

static AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
    const SUM: &str = r"\d{1,3}(?:[.,]\d{3})+(?:[.,]\d{1,2})?|\d+(?:[.,]\d{1,2})?";
    Regex::new(&format!(r"(?i)({SUM})\s*(?:€|euros?|eur\b|bucks)|€\s*({SUM})")).unwrap()
});
/// A price in a question, in a plan or in what somebody else paid: no expense of Sir's.
static NOT_PAID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)^(?:(?:hey|so|ok|okay|and|well|but|jai|jay|also|und|aber)[\s,]+)*(?:(?:should|shall|would|do|does|did|can|could|will|have|had|may|might)\ (?:i|we|he|she|they|it|my|the)
          |did\ you|how|what|when|where|why|who|which|is|are|am|was|were|soll|sollte|kann|könnte|darf|habe?\ ich|wie|wann|wo|warum|wer|ist|sind)\b
          |\b(?:(?:i|we)\ (?:\w+ly\ |just\ )?(?:want|need|have|plan|hope|wish|may|might|will|would|could|can|should|must|intend|am|are|gotta|can't|won't|don't|didn't)\ (?:\w+\ ){0,3}
            |(?:i|we)'(?:d|ll|m|re)\ (?:\w+\ ){0,4})(?:spend|pay|buy|get|earn|have\ (?:paid|spent|bought))\b
          |\b(?:if\ i|wenn\ ich|ich\ (?:will|möchte|würde|hätte|werde|könnte|wollte|muss))\b
          |\b(?:he|she|they|you|(?:my|his|her|their|our|the|mein|meine|sein|seine|ihr|ihre|der|die)\ \w+|er|sie)\ (?:has\ |have\ |had\ |just\ |hat\ |haben\ )?(?:spent|paid|bought|earned|bezahlt|gekauft|verdient)\b",
    )
    .unwrap()
});
static CLOCK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(\d{1,2})(?:(?:[:.]| uhr )(\d{2}))?\s*(a\.?m\.?|p\.?m\.?|uhr|o'?clock)?\b").unwrap());
static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"https?://[^\s"'<>]+"#).unwrap());
static SPAN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)from\s+(\d{1,2}:\d{2}(?::\d{2})?)\s+(?:to|until|till|-)\s+(\d{1,2}:\d{2}(?::\d{2})?)").unwrap());
/// "in 20 minutes", "in an hour", "in 1.5 hours", "in einer Stunde".
static IN_TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bin\s+(\d{1,3}(?:[.,]\d)?|an?|one|half an|einer halben|einer|eine)\s+(hours?|minutes?|mins?|stunden?|minuten?)\b").unwrap());

fn has(lower: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| lower.contains(p))
}

fn words(lower: &str) -> Vec<String> {
    lower.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(String::from).collect()
}

/// "1,200", "12,50" and "1.200,50" in euros: three digits after a separator are thousands.
pub(crate) fn euros(said: &str) -> Option<f64> {
    let mut parts: Vec<&str> = said.split(['.', ',']).collect();
    let cents = if parts.len() > 1 && parts.last()?.len() < 3 { parts.pop()? } else { "0" };
    format!("{}.{cents}", parts.concat()).parse().ok()
}

fn verbatim(tool: &'static str, args: Value) -> Option<Route> {
    Some(Route { tool, args, mode: Mode::Verbatim })
}

/// The text after the first of `markers` ("quiz me on |the french revolution|").
fn after<'a>(text: &'a str, lower: &'a str, markers: &[&str]) -> Option<&'a str> {
    markers
        .iter()
        .find_map(|m| lower.find(m).map(|i| text.get(i + m.len()..).unwrap_or(&lower[i + m.len()..]).trim().trim_end_matches(['?', '.', '!']).trim()))
        .filter(|s| !s.is_empty())
}

/// `s` up to the first of `stops` ("StarkNet in rust on monitor 2" → "StarkNet").
fn cut<'a>(s: &'a str, stops: &[&str]) -> &'a str {
    let lower = s.to_lowercase();
    let end = stops.iter().filter_map(|st| lower.find(st)).min().unwrap_or(s.len());
    s.get(..end).unwrap_or(s).trim()
}

/// "on my second monitor" / "on monitor 2" / "on the left screen".
fn monitor_in(lower: &str) -> Option<String> {
    let ws = words(lower);
    let i = ws.iter().position(|w| matches!(w.as_str(), "monitor" | "screen" | "display" | "bildschirm"))?;
    let near: Vec<&str> = ws[i.saturating_sub(2)..(i + 2).min(ws.len())].iter().map(String::as_str).collect();
    for (word, value) in [("left", "left"), ("right", "right"), ("primary", "primary"), ("main", "primary"), ("first", "1"), ("second", "2"), ("third", "3"), ("1", "1"), ("2", "2"), ("3", "3"), ("other", "next")] {
        if near.contains(&word) {
            return Some(value.to_string());
        }
    }
    None
}

/// The music an alarm is to play: "with Highway to Hell at seven", "at 6:30 with my gym playlist",
/// "for 7 and play Thunderstruck"; "music": any of his.
fn wakes_with(text: &str) -> Option<String> {
    // ("By phone", "with a call": `telephone` rings his phone then.)
    static CALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:by|over the|per|übers|with an?|mit einem)\s+(?:phone\s+call|phone|telephone|call|anruf|telefon)\b").unwrap());
    if CALL.is_match(text) {
        return Some("call".into());
    }
    static MUSIC: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(concat!(
            r"(?i)\b(?:with|mit|(?:and|und) (?:play|spiele?)|playing)\s+(?:(?:the|my|some|a|an|meiner?|meinem|dem|der|etwas|einem)\s+)?(?:(?:songs?|playlist|track|lied)\s+(?:(?:called|named|namens)\s+)?)?",
            r"(?P<what>.+?)(?:\s+playlist)?(?:,?\s+(?:(?:at|for|on|um|am|für)\s+(?:\d|the\b|half\b|quarter\b|noon\b|one\b|two\b|three\b|four\b|five\b|six\b|seven\b|eight\b|nine\b|ten\b|eleven\b|twelve\b|eins\b|zwei\b|drei\b|vier\b|fünf\b|sechs\b|sieben\b|acht\b|neun\b|zehn\b|elf\b|zwölf\b|halb\b|\w+(?:day|tag)s?\b)|tomorrow\b|today\b|every\b|each\b|morgen\b|heute\b|jeden\b|no matter\b|don'?t adjust\b|do not adjust\b|please\b|bitte\b).*)?[.!?\s]*$"
        )).unwrap()
    });
    let what = MUSIC.captures(text)?["what"].trim_matches(['"', '“', '”', '\'']).to_string();
    match what.to_lowercase().as_str() {
        "music" | "musik" | "song" | "lied" | "something nice" | "something" => Some("music".into()),
        // ("With the lights on", "with a quiet tone": no music.)
        other if other.split(' ').any(|w| matches!(w, "light" | "lights" | "licht" | "tone" | "sound" | "ton" | "alarm" | "news" | "briefing" | "weather" | "label" | "name" | "me" | "you" | "coffee" | "kaffee")) => None,
        _ => Some(what),
    }
}

/// Deterministic routes for the field systems (the small local model rarely calls tools).
pub fn route_text(text: &str) -> Option<Route> {
    let lower = text.to_lowercase();
    let ws = words(&lower);
    if ws.is_empty() || ws.len() > 40 {
        return None;
    }
    // The network radar, the disk map and the Earth are panels of JAI's own ("check the
    // network" sweeps it on the radar now, "scan my wifi" too): `intents::panel_request`.
    if crate::intents::panel_request(text).is_some() {
        return None;
    }
    let lead = lower.trim_start_matches("jai").trim_start_matches([',', ' ']).trim_start_matches("please ").trim();

    // ---- The workbench first: "quiz me on my flashcards" is the deck, not an oral exam ----
    if let Some(route) = crate::workbench::route_text(text) {
        return Some(route);
    }

    // ---- The Deal Sniper ----
    if let Some((tool, args)) = crate::deal_sniper::order(text) {
        return verbatim(tool, args);
    }


    // ("Move this window a bit to the left", "keep Discord on top".)
    if let Some(args) = crate::window_shape::asked(&crate::intents::normalize_phrase(text)) {
        return verbatim("window_management", args);
    }

    // ---- Instant Replay ----
    let bare = lead.trim_end_matches(['.', '!', '?']);
    if let Some(args) = crate::instant_replay::asked(bare).or_else(|| crate::film_share::asked(bare)) {
        return verbatim("save_instant_replay", crate::clip_shelf::meant(args, bare));
    }
    if !lead.starts_with("set ") && has(&lower, &["clip that", "clip this", "clip it", "clipped it", "clipped that", "save that clip", "save the clip", "instant replay", "save a replay", "save the replay", "save the last", "clip the last", "clip what happened", "clip das", "speicher das als clip", "nimm das auf"]) {
        let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        // ("Clip that in ten minutes" is when.)
        let span = crate::listening_lock::span_in(&words).filter(|(_, at)| at.start == 0 || words[at.start - 1] != "in").map(|(span, _)| span.as_secs());
        let seconds = span.or_else(|| has(&lower, &["last minute", "letzte minute"]).then_some(60));
        let mut args = json!({ "seconds": seconds });
        if let Some(limit) = crate::film_share::limit_said(&lower) {
            args["limit_mb"] = json!(limit);
        }
        // ("Clip that and make a GIF of it".)
        if has(&lower, &[" gif"]) {
            args["gif"] = json!(true);
        }
        return verbatim("save_instant_replay", args);
    }

    // ---- Exam Coach ("quiz me on the 7 times table" is his own drill: `drill`, "on my music"
    // the song quiz) ----
    let phrase = crate::intents::normalize_phrase(text);
    if crate::drill::command(&phrase).is_some() || crate::song_quiz::command(&phrase).is_some() {
        return None;
    }
    if let Some(topic) = after(text, &lower, &["quiz me on ", "quiz me about ", "test me on ", "test me about ", "examine me on ", "oral exam on ", "oral exam about ", "prüf mich in ", "prüfe mich in ", "frag mich ab in ", "frag mich ab zu "]) {
        return verbatim("start_oral_exam_session", json!({ "subject": topic, "source_file_or_topic": topic }));
    }
    if has(lead, &["quiz me", "start an oral exam", "start a quiz", "start the quiz", "frag mich ab"]) {
        return verbatim("start_oral_exam_session", json!({}));
    }

    // ---- Project Architect (before Minecraft: "a new minecraft modpack project") ----
    let commands = |verbs: &[&str]| verbs.iter().any(|v| lead.starts_with(v));
    // (A new one, and only what a project is called may stand before the word: "start the
    // projector", "build my project" and "make a note that the project meeting moved to Friday"
    // each made a folder with a program in it.)
    static NEW_PROJECT: LazyLock<Regex> = LazyLock::new(|| {
        let kind = r"(?:(?:new|small|little|simple|quick|empty|fresh|blank|coding|programming|code|software|rust|cargo|python|pytorch|torch|cuda|machine|learning|neural|network|web|website|html|javascript|minecraft|fabric|forge|neoforge|quilt|modpack|game|react|vue|flask|django|java|kotlin|typescript|node|discord|api|cli|console|desktop|opencv|tensorflow|test|demo|neues|neue|kleines|leeres)\s+){0,4}(?:project|projekt|modpack|web\s?app|scaffold)\b";
        crate::pattern::re(&format!(
            r"^(?:scaffold\s|spawn\s.*\bproject|(?:create|make|start|set\s?up|build|erstell\w*|leg\w*)\s+(?:(?:me|mir|up)\s+)?(?:a|an|another|ein|eine)\s+{kind}|(?:create|set\s?up|erstell\w*)\s+{kind}|(?:(?:create|make|start|set\s?up|build|open|leg\w*)\s+(?:(?:me|mir|a|the|my|ein|eine)\s+){{0,2}})?(?:new|neues?)\s+{kind})"
        ))
    });
    if NEW_PROJECT.is_match(lead) {
        let name = after(text, &lower, &["called ", "named ", "name it ", "namens "]).map(|s| cut(s, &[" on ", " in ", " with ", " using ", " for ", " as "]).to_string());
        let template = if has(&lower, &["pytorch", "torch", "cuda", "machine learning", "neural"]) {
            "PyTorch_CUDA"
        } else if has(&lower, &["rust", "cargo"]) {
            "Rust_Binary"
        } else if has(&lower, &["web", "website", "html", "javascript"]) {
            "Web_App"
        } else if has(&lower, &["modpack", "minecraft"]) {
            "Minecraft_Modpack"
        } else {
            "Python_App"
        };
        return verbatim("spawn_coding_project", json!({ "project_name": name, "template_type": template, "target_monitor": monitor_in(&lower) }));
    }

    // ---- Network Guardian ----
    let scan = !lower.contains("code") && has(&lower, &["scan my network", "scan the network", "scan my wifi", "scan the wifi", "devices on my network", "devices are on my", "what's on my network", "who is on my wifi", "who's on my wifi", "devices in my wifi", "lan scan", "netzwerk scannen"]);
    let hog = has(&lower, &["bandwidth", "hogging my internet", "hogging the internet", "hogging my wifi", "hogging the wifi", "hogging my connection", "using my internet", "eating my internet", "eating my bandwidth", "what's downloading", "what is downloading"]);
    // ("Close Discord, it's lagging" closes it, lyrics that lag come too late, and "ping me at
    // 4:30" is a reminder.)
    static OTHERS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:close|kill|quit|open|restart|lyrics?|subtitles?|songtext\w*|untertitel|schlie(?:ß|ss)\w*|beende|öffne)\b").unwrap());
    let lag = ws.iter().any(|w| w == "ping" || w == "jitter" || w == "latency") && !lower.contains("ping me")
        || lower.contains("lagging") && !OTHERS.is_match(&lower) && crate::frames::command(&crate::intents::normalize_phrase(text)).is_none()
        || has(&lower, &["packet loss", "internet is slow", "internet slow", "internet lag", "network lag", "why is my internet", "is my internet", "connection is bad", "high ping", "internet ist langsam"]) && crate::frames::command(&crate::intents::normalize_phrase(text)).is_none();
    // "Diagnose my network": everything at once (before the integrations check claims "diagnose").
    let full = has(&lower, &["diagnose my network", "diagnose the network", "diagnose my internet", "diagnose my connection", "network diagnos", "check my network", "check the network", "test my network", "check my internet", "test my internet", "test my connection", "speed test", "speedtest", "internet speed", "download speed", "upload speed", "netzwerk prüfen", "netzwerk diagnose", "internet prüfen"]);
    if scan || hog || lag || full {
        let action = match (scan, hog, lag) {
            _ if full => "full",
            (true, false, false) => "scan_lan",
            (false, true, false) => "bandwidth",
            (false, false, true) => "ping",
            _ => "full",
        };
        return verbatim("diagnose_network_and_ping", json!({ "action": action }));
    }

    // ---- Minecraft Doctor ----
    if has(&lower, &["minecraft", "modpack", "mc server", "my server crashed"]) {
        // (Where the command goes is no part of it: "say restarting soon on my minecraft server"
        // was said to the players with these last words.)
        static ON_THE_SERVER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*\b(?:on|in)\s+(?:(?:my|the|our)\s+)?(?:(?:minecraft|mc)(?:\s+server)?|server)$").unwrap());
        static ADDRESS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:(?:[a-z0-9-]+\.)+[a-z]{2,}|\d{1,3}(?:\.\d{1,3}){3})(?::\d{1,5})?\b").unwrap());
        let fault = has(&lower, &["crash", "error", "broken", "won't start", "doesn't start", "does not start", "not starting", "won't load", "latest.log", "the log", "diagnose", "fix my", "abgestürzt", "stürzt"]);
        // (What he writes to the players is no question; the address stands between the words.)
        let up = !fault && !lower.contains("command") && has(&ADDRESS.replace_all(&lower, " ").split_whitespace().collect::<Vec<_>>().join(" "), &["server up", "server online", "server running", "server offline", "server down", "server läuft"])
            || !fault && lower.contains("server") && has(&lower, &["läuft mein ", "läuft der "]);
        let action = if up || has(&lower, &["who is on", "who's on", "players on", "players online", "server status", "status of"]) {
            // "Status of the Minecraft server play.example.net": that one, not the one in the settings.
            if let Some(named) = ADDRESS.find(text) {
                return verbatim("diagnose_minecraft_or_server", json!({ "action": "status", "log_path_or_command": named.as_str() }));
            }
            "status"
        } else if let Some(cmd) = after(text, &lower, &["run the command ", "run command ", "execute "]).map(|c| ON_THE_SERVER.replace(c, "").to_string()).filter(|c| !c.is_empty()) {
            return verbatim("diagnose_minecraft_or_server", json!({ "action": "rcon", "log_path_or_command": cmd }));
        } else if fault {
            "diagnose"
        } else {
            ""
        };
        if !action.is_empty() {
            return verbatim("diagnose_minecraft_or_server", json!({ "action": action }));
        }
    }

    // ---- Finance Tracker ----
    // ("Max paid me back 10 euros" is between the two of them: `debts`.)
    let amount = AMOUNT.captures(&lower).and_then(|c| c.get(1).or_else(|| c.get(2)).and_then(|m| euros(m.as_str()))).filter(|_| crate::debts::command(text).is_none());
    if let Some(amount) = amount {
        // (Not the price itself: "bought a headset for 40 euros".)
        let category = after(text, &lower, &[" for ", " on "]).filter(|s| !AMOUNT.is_match(s)).map(|s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" "));
        if has(&lower, &["saving for", "savings goal", "save up for", "goal of", "sparziel"]) {
            // ("A bike for 300 euros" is the goal "a bike": a new price would be a second goal.)
            static LOOSE_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(?:(?:^|[\s,]+)(?:for|with|of|at|worth|für|mit))*[\s,]*$").unwrap());
            let goal = after(text, &lower, &["saving for ", "save up for ", "goal for ", "goal called "])
                .map(|s| LOOSE_END.replace(&AMOUNT.replace(s.split(" with ").next().unwrap_or(s), "").split_whitespace().collect::<Vec<_>>().join(" "), "").into_owned())
                .filter(|goal| !goal.is_empty());
            return verbatim("manage_finances_and_goals", json!({ "action": "set_goal", "amount_eur": amount, "goal_name": goal }));
        }
        if has(&lower, &["towards", "to my savings", "into my savings", "to the goal", "put aside", "set aside"]) {
            let goal = after(text, &lower, &["towards ", "to my ", "into my "]).map(|s| s.trim_end_matches(" goal").to_string());
            return verbatim("manage_finances_and_goals", json!({ "action": "add_to_goal", "amount_eur": amount, "goal_name": goal }));
        }
        let paid = !NOT_PAID.is_match(&lower);
        if paid && has(&lower, &["earned", "got paid", "received", "income", "salary", "pocket money", "taschengeld", "verdient"]) {
            return verbatim("manage_finances_and_goals", json!({ "action": "add_income", "amount_eur": amount, "category": category.clone().unwrap_or_else(|| "income".into()), "description": text }));
        }
        if paid && has(&lower, &["spent", "spend", "paid", "bought", "expense", "ausgegeben", "bezahlt", "gekauft"]) {
            return verbatim("manage_finances_and_goals", json!({ "action": "add_expense", "amount_eur": amount, "category": category, "description": text }));
        }
    }
    if has(&lower, &["how much have i spent", "how much did i spend", "my spending", "my finances", "my budget", "finance summary", "savings goals", "my savings", "wie viel habe ich ausgegeben"]) {
        return verbatim("manage_finances_and_goals", json!({ "action": "summary" }));
    }

    // ---- File Janitor ----
    if has(&lower, &["undo the cleanup", "undo last cleanup", "undo the last cleanup", "revert the cleanup", "put my files back"]) {
        return verbatim("undo_last_cleanup", json!({}));
    }
    if has(&lower, &["apply the cleanup", "go ahead with the cleanup", "do the cleanup", "run the cleanup", "execute the cleanup"]) {
        return verbatim("smart_folder_cleanup", json!({ "action": "apply" }));
    }
    if has(&lower, &["clean up my", "clean my", "tidy up my", "tidy my", "organize my", "organise my", "sort my", "clean up the", "aufräumen"])
        && has(&lower, &["download", "desktop", "documents", "pictures", "videos", "folder", "files", "ordner", "schreibtisch"])
    {
        let folder = ["downloads", "desktop", "documents", "pictures", "videos", "music"].iter().find(|f| lower.contains(&f[..f.len() - 1])).copied();
        let folder = folder.unwrap_or(if lower.contains("schreibtisch") { "desktop" } else { "downloads" });
        return verbatim("smart_folder_cleanup", json!({ "target_folder": folder, "dry_run_first": true }));
    }

    // ("How do I set an alarm?" asks how, not which there are.)
    if has(&lower, &["alarm", "wecker"]) && ["how do ", "how can ", "how would ", "how to ", "how does ", "wie stell", "wie kann ", "wie mach"].iter().any(|how| lower.trim_start().starts_with(how)) {
        return None;
    }

    // ---- Alarms ----
    // ("Wake me 20 minutes before my first lesson": the timetable's, and no alarm at eight in the evening.)
    if crate::kit_school::wakes(text) {
        return None;
    }
    // (While one rings: "snooze", "I'm up", "turn it off".)
    let ringing = crate::smart_alarm::ringing();
    let snooze = has(&lower, &["snooze", "schlummer"]) && (ringing || has(&lower, &["alarm", "wecker"]));
    // ("Five more minutes.")
    let more = (snooze || ringing).then(|| crate::reminders::more(&crate::intents::normalize_phrase(text))).flatten();
    if snooze || more.is_some() {
        let mut args = json!({ "action": "snooze" });
        if let Some(span) = more.flatten() {
            args["minutes"] = json!((span.as_secs() / 60).max(1));
        }
        return verbatim("set_smart_morning_alarm", args);
    }
    if ringing && (has(&lower, &["i'm up", "i am up", "i'm awake", "i am awake", "ich bin wach", "ich bin auf"]) || matches!(ws.iter().map(String::as_str).collect::<Vec<_>>().as_slice(), ["turn", "it", "off"] | ["stop", "it"] | ["ok"] | ["okay"])) {
        return verbatim("set_smart_morning_alarm", json!({ "action": "stop" }));
    }
    static WAKING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:get me up (?:at|in|by|tomorrow|on)|mich\b.*\bwecken)\b").unwrap());
    // "Move my alarm to half past seven", "change the alarm from 7 to 8".
    static MOVES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:move|change|shift|push|reschedule|switch) (?:my|the|that|tomorrow's|tomorrows) (?:\S+ ){0,2}?alarm\b.*\bto\b|\b(?:verschieb|verleg|änder)\w*\b.*\bwecker\b.*\bauf\b").unwrap());
    // ("I need to get up at ten tomorrow", "ich muss morgen um sechs aufstehen": he offers to wake him.)
    static GETS_UP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:(?:jai|so|ok|okay|well),? )*(?:(?:i|we) (?:(?:really|still|also) )?(?:(?:need|have|want|ought|would like)(?: got)? to|must|should|gotta)|(?:i|we)['’](?:d like|ve got) to) (?:get|wake|be) up\b").unwrap());
    static STEHT_AUF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:(?:jai|also|so|ok|okay),? )*ich (?:muss|will|möchte|sollte) (.+?) (?:aufstehen|aufwachen)\b").unwrap());
    let gets_up = GETS_UP.is_match(text).then(|| GETS_UP.replace(text, "wake me up")).or_else(|| STEHT_AUF.is_match(text).then(|| STEHT_AUF.replace(text, "weck mich $1")));
    if let Some(alarm) = gets_up.and_then(|order| route_text(&order)).filter(|alarm| alarm.args["wake_time"].is_string()) {
        let day = match (alarm.args["day"].as_str(), alarm.args["repeat"].as_str()) {
            (Some("tomorrow" | "morgen"), _) => " tomorrow".to_string(),
            (Some(day), _) => format!(" on {}", crate::pim::capitalise(day)),
            (_, Some(days)) => format!(" {days}"),
            _ => String::new(),
        };
        let question = format!("Shall I wake you at {}{day}, Sir?", alarm.args["wake_time"].as_str()?.trim_start_matches('0'));
        return Some(Route { tool: crate::missing::TOOL, args: json!({ "question": question, "offer": { "tool": alarm.tool, "args": alarm.args } }), mode: Mode::Act });
    }
    // ("Don't wake me tomorrow", "weck mich morgen nicht": that alarm goes.)
    static SLEEPS_ON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:(?:don['’]?t|do not|never)(?: you| ever)?|(?:don['’]?t|do not) (?:have|need) to|no need to|need not|needn['’]?t) wake me\b|\b(?:don['’]?t|do not) (?:set|ring|sound|start)\b.*\balarm\b|\bweck\w* mich\b(?: (?:bitte|morgen|heute|doch|mal|früh|am|\w+tag|diesmal|um [\w:]+(?: uhr)?))* nicht\b").unwrap());
    let sleeps_on = SLEEPS_ON.is_match(&lower);
    // ("Don't wake me before eight", "… if it's a holiday": that cancels nothing.)
    if sleeps_on && has(&lower, &[" before ", " until ", " till ", " unless ", " if ", " vor ", " bevor ", " bis ", " wenn "]) {
        return None;
    }
    // ("Don't wake me so early": when then, he asks.)
    if sleeps_on && has(&lower, &["so early", "too early", "that early", "this early", "so früh", "zu früh"]) {
        let order = if has(&lower, &["tomorrow", "morgen"]) { "move tomorrow's alarm to {}" } else { "move my alarm to {}" };
        return Some(Route { tool: crate::missing::TOOL, args: json!({ "question": "When then, Sir?", "orders": [order], "tool": "set_smart_morning_alarm" }), mode: Mode::Act });
    }
    // ("Set a wake-up for Thursday at seven", "set an alert for 2 pm": alarms by another name.)
    static ANOTHER_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bset (?:me )?(?:up )?(?:an? |my |another )?(?:wake[ -]?up(?: call)?|alert)\b").unwrap());
    let waking = (WAKING.is_match(&lower) || ANOTHER_NAME.is_match(&lower)) && !sleeps_on && !has(&lower, &[" nicht "]);
    let moves = MOVES.is_match(&lower);
    // ("Push my alarm back by half an hour", "make my alarm ten minutes earlier".)
    static SHIFTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:move|push|shift|put|bring|make|set|delay) (?:(?:my |the |that )?(?P<day>tomorrow'?s |\w+day'?s? )?|(?:my|the|that) (?P<name>(?:[\p{L}-]+ ){1,2}?))alarm (?:clock )?(?P<way>back|forward|up|later|earlier)?(?: ?by)? ?(?P<span>(?:an?|half an|\w+|\d+) (?:hours?|minutes?|mins?))(?: (?P<way2>back|forward|up|later|earlier))?(?: (?:(?P<on>tomorrow|today|(?:on )?\w+day)|(?P<once>next time)))?(?: please)?[.!?]*$").unwrap());
    let shifted = SHIFTS.captures(&lower).and_then(|c| Some((c.name("way").or(c.name("way2"))?.as_str().to_string(), crate::later::span_secs(&c["span"])? / 60, c)));
    if let Some((way, minutes, c)) = shifted {
        let mut args = json!({ "action": "move", "by_minutes": if matches!(way.as_str(), "forward" | "up" | "earlier") { -minutes } else { minutes } });
        if let Some(day) = c.name("day").or(c.name("on")) {
            args["day"] = json!(day.as_str().trim().trim_end_matches("'s").trim_start_matches("on ").replace("tomorrows", "tomorrow"));
        } else if c.name("once").is_some() {
            args["once"] = json!(true);
        }
        // ("My school alarm".)
        if let Some(name) = c.name("name").and_then(|_| crate::smart_alarm::name_in(&lower)) {
            args["which"] = json!(name);
        }
        return verbatim("set_smart_morning_alarm", args);
    }
    // ("Let me sleep ten more minutes", with none ringing: the one that comes rings later.)
    let plain = crate::intents::normalize_phrase(text);
    if plain.starts_with("let me sleep ") || plain.starts_with("lass mich ") && plain.ends_with(" schlafen") {
        if let Some(Some(span)) = crate::reminders::more(&plain) {
            return verbatim("set_smart_morning_alarm", json!({ "action": "move", "by_minutes": (span.as_secs() / 60).max(1), "once": true }));
        }
    }
    // ("Wake me earlier tomorrow": by how much, he asks. The model had set a second alarm for a time of its own.)
    static HOW_MUCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:wake me(?: up)?|weck(?:e)? mich)( tomorrow| morgen)? (later|earlier|später|früher)( tomorrow| than usual| than that| auf)?$").unwrap());
    if let Some(c) = HOW_MUCH.captures(&plain) {
        let way = if matches!(&c[2], "later" | "später") { "later" } else { "earlier" };
        // (That day alone: one that rings every day was moved for good.)
        let orders = if c.get(1).is_some() || c.get(3).is_some_and(|tail| tail.as_str() == " tomorrow") { [format!("set the alarm {{}} {way} tomorrow"), "move tomorrow's alarm to {}".to_string()] } else { [format!("set the alarm {{}} {way} next time"), "move my alarm to {}".to_string()] };
        return Some(Route { tool: crate::missing::TOOL, args: json!({ "question": format!("How much {way}, Sir?"), "orders": orders, "tool": "set_smart_morning_alarm" }), mode: Mode::Act });
    }
    // ("What time is my alarm?", "do I have an alarm set for tomorrow?", "are there any alarms?")
    static LOOKS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:(?:jai|and|so|ok|okay|please|can you|could you),? )*(?:(?:do|did|have) (?:i|you) (?:still )?(?:have|got|set)?|(?:is|are) (?:there|my)|what|what's|which|when|when's|show|check|see|review|read|list|tell me|view|display|(?:get|give)(?: me)? (?:my|the|all)|welche|wann|habe ich|ist mein|sind|zeig)\b.*\b(?:alarms?|wecker)\b|^(?:my )?(?:(?:set|current) alarms?|alarm (?:settings|status))$").unwrap()
    });
    let looks = LOOKS.is_match(lead.trim_end_matches(['?', '.', '!'])) && !has(&lower, &["how to", "how do", "how can", "way to", "possible to", "alarm clock", "fire alarm", "smoke alarm", "false alarm", "alarm system", "alarm sound", "alarm app", "about alarm", "about the alarm", "about your alarm", "set me ", "turn off", "turn it off", "switch off"]);
    if waking || sleeps_on || has(&lower, &["alarm", "wake me", "weck mich", "wecker"]) {
        // ("From 7 to 8" is no "7 to 8", seven minutes before eight: each is read by itself.)
        static FROM_TO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:from|von) (.+?) (?:to|auf) (.+?)[.!?]*$").unwrap());
        let bare = |w: String| if w == "tomorrows" { "tomorrow".to_string() } else { w.trim_end_matches("'s").to_string() };
        let day_in = |lower: &str| words(lower).into_iter().map(bare).find(|w| matches!(w.as_str(), "tomorrow" | "today" | "tonight" | "morgen" | "heute") || (w.len() >= 6 && crate::pim::weekday_named(w).is_some()));
        if let Some(c) = FROM_TO.captures(text).filter(|_| moves) {
            let at = |said: &str| Some(route_text(&format!("move my alarm to {said}"))?.args["wake_time"].as_str()?.to_string());
            if let (Some(from), Some(to)) = (at(&c[1]), at(&c[2])) {
                let mut args = json!({ "action": "move", "wake_time": to, "from": from });
                if let Some(day) = day_in(&lower) {
                    args["day"] = json!(day);
                }
                return verbatim("set_smart_morning_alarm", args);
            }
        }
        // ("The day after tomorrow", "in two days": no tomorrow.)
        let dated = crate::later::by_its_date(text);
        let text = dated.as_deref().unwrap_or(text);
        // ("Skip tomorrow's alarm", "forget the alarm".)
        static LETS_GO: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:(?:jai|please|just|ok|okay|bitte),? )*(?:skip|forget|never ?mind|vergiss|überspring\w*) (?:about )?(?:my |the |that |tomorrow'?s |\w+day'?s? |den |meinen )?(?:next |nächsten )?(?:\S+ )?(?:alarm|wecker)\b").unwrap());
        let skips = LETS_GO.is_match(&lower);
        let cancels = sleeps_on || skips || has(&lower, &["cancel", "delete", "remove", "turn off", "switch off", "no alarm", "lösch", "stop the alarm", "alarm off", "alarms off", "wecker aus", "kein wecker", "keinen wecker", "keine wecker", "get rid of", "dismiss", "disable", "deactivate", "erase", "clear my", "clear the", "clear all"]);
        // ("Cancel the two alarms", "the one at seven": how many, and no hour.)
        static COUNTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?P<and>(?:and|or|und|oder) )?(?:\d|two|three|four|five|six|zwei|drei|vier|fünf) (?P<they>alarms|wecker)\b").unwrap());
        static THE_ONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?P<the>the|my|that) one (?P<at>at|for|on|from|set|that|i|in|which|tomorrow|today|called|named)\b").unwrap());
        let plain_text = cancels.then(|| {
            let counted = COUNTED.replace_all(text, |c: &regex::Captures| if c.name("and").is_some() { c[0].to_string() } else { format!("all {}", &c["they"]) });
            THE_ONE.replace_all(&counted, "$the alarm $at").into_owned()
        });
        // ("Ten minutes to eight".)
        static TO_THE_HOUR: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i)\b(\S+) (?:minutes?|mins?|minuten?) (to|past|before|after|vor|nach) (\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|eins|zwei|drei|vier|fünf|sechs|sieben|acht|neun|zehn|elf|zwölf)\b").unwrap()
        });
        // ("Ten minutes before 7:30": the figure itself.)
        static TO_A_TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(\S+)(?: (?:minutes?|mins?|minuten?))? (to|past|before|after|vor|nach) (\d{1,2}):(\d\d)\b").unwrap());
        let to_a_time = TO_A_TIME.replace_all(plain_text.as_deref().unwrap_or(text), |c: &regex::Captures| {
            let figure = |at: usize| c[at].parse::<i64>().unwrap_or(0);
            let ahead = matches!(c[2].to_lowercase().as_str(), "to" | "before" | "vor");
            match crate::reminders::number(&c[1].to_lowercase()).filter(|by| *by < 60.0) {
                Some(by) => {
                    let at = (figure(3) * 60 + figure(4) + if ahead { -(by as i64) } else { by as i64 }).rem_euclid(24 * 60);
                    format!("{}:{:02}", at / 60, at % 60)
                }
                None => c[0].to_string(),
            }
        });
        let to_the_hour = TO_THE_HOUR.replace_all(&to_a_time, |c: &regex::Captures| format!("{} {} {}", &c[1], c[2].to_lowercase().replace("before", "to").replace("after", "past"), &c[3]));
        let text = to_the_hour.as_ref();
        // ("Half past six", "viertel vor acht", "seven fifteen": read as the figures they are.)
        const STANDS_BEHIND: [&str; 31] = [
            "at", "by", "um", "for", "für", "auf", "gegen", "alarm", "tomorrow", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", // to set one, and
            "the", "my", "that", "this", "only", "den", "der", "dem", "meinen", "and", "und", "except", "but", "außer", "not", // to switch it off
        ];
        let behind: &[&str] = if moves { &["from", "to", "von", "auf", "the", "my", "for"] } else if cancels { &STANDS_BEHIND } else { &STANDS_BEHIND[..16] };
        let mut figures = crate::listening_lock::times_in_figures(text, behind);
        // ("The alarms at seven and at eight": each of them.)
        for _ in 0..if cancels { 4 } else { usize::from(moves) } {
            match figures.as_deref().and_then(|read| crate::listening_lock::times_in_figures(read, behind)) {
                Some(more) => figures = Some(more),
                None => break,
            }
        }
        // ("For school days" is "on weekdays"; a day of the calendar, "January 3rd", is out of the
        // way of the time.)
        static SCHOOL_DAYS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:(?:on|for|every|an) )?(?:school ?days?|schultagen?)\b").unwrap());
        static THE_NTH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bthe \d{1,2}(?:st|nd|rd|th)\b").unwrap());
        let text = SCHOOL_DAYS.replace_all(figures.as_deref().unwrap_or(text), "on weekdays");
        let date = crate::pim::named_date(&text.to_lowercase(), chrono::Local::now().date_naive()).or_else(|| THE_NTH.find(&text).map(|m| m.as_str().to_lowercase()));
        let text = date.as_ref().and_then(|date| Some(text.to_lowercase().replacen(date.as_str(), "", 1)).filter(|rest| rest.len() < text.len())).unwrap_or_else(|| text.to_string());
        let text = text.as_str();
        let lower = text.to_lowercase();
        let day = || date.clone().or_else(|| day_in(&lower));
        // ("Cancel the 7 pm alarm": only that one. `days`: what says the day beside the time.)
        let time = |c: regex::Captures, days: &str| -> Option<String> {
            let mut hour: i32 = c[1].parse().ok()?;
            let minute: i32 = c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0);
            let half = c.get(3).map_or("", |m| m.as_str());
            // (Tonight at 1 is the small hours'.)
            let evening = has(days, &["evening", "afternoon", "abend", "nachmittag"]) || (has(days, &["tonight"]) && hour > 4);
            if hour < 12 && (half.starts_with('p') || (evening && !half.starts_with('a'))) {
                hour += 12;
            } else if hour == 12 && (half.starts_with('a') || has(days, &["tonight"])) {
                hour = 0;
            }
            // "Quarter to 7", "half past 6", "halb 7".
            let before = lower[..c.get(0)?.start()].trim_end();
            let beside = [("quarter to", -15), ("quarter past", 15), ("half past", 30), ("viertel vor", -15), ("viertel nach", 15), ("halb", -30)];
            let at = (hour * 60 + minute + beside.iter().find(|(said, _)| before.ends_with(said)).map_or(0, |(_, by)| *by)).rem_euclid(24 * 60);
            (hour < 24 && minute < 60).then(|| format!("{:02}:{:02}", at / 60, at % 60))
        };
        if cancels {
            // ("The alarm and the timer": each is an order of its own.)
            if has(&lower, &["timer", "reminder", "stopwatch", "stoppuhr", "erinnerung"]) && has(&lower, &[" and ", " und "]) {
                return None;
            }
            let times: Vec<(usize, String)> = CLOCK.captures_iter(&lower).filter_map(|c| Some((c.get(0)?.start(), time(c, &lower)?))).collect();
            let mut args = crate::smart_alarm::what_goes(&lower, &times, &|part| date.clone().or_else(|| day_in(part)))?;
            // ("Don't wake me", "skip the alarm": the one that comes; those of other days ring as before.)
            if (sleeps_on || skips) && (args.as_object().is_some_and(|args| args.len() == 1) || args["which"] == "one") {
                args["which"] = json!("next");
            }
            return verbatim("set_smart_morning_alarm", args);
        }
        if looks || ws.iter().any(|w| w == "list") || has(&lower, &["what alarm", "which alarm", "my alarms", "is my alarm", "does my alarm", "will my alarm", "klingelt mein wecker", "klingelt der wecker"]) {
            return verbatim("set_smart_morning_alarm", json!({ "action": "list" }));
        }
        if moves {
            let mut times = CLOCK.captures_iter(&lower).filter_map(|c| time(c, &lower)).collect::<Vec<_>>();
            if let Some(to) = times.pop() {
                let mut args = json!({ "action": "move", "wake_time": to });
                if let Some(from) = times.pop() {
                    args["from"] = json!(from);
                }
                // ("Move tomorrow's alarm": that day's alone.)
                if let Some(day) = day() {
                    args["day"] = json!(day);
                } else if let Some(name) = crate::smart_alarm::name_in(&lower) {
                    args["which"] = json!(name);
                }
                return verbatim("set_smart_morning_alarm", args);
            }
        }
        // ("Alarm six am", "a 6 am alarm".)
        static BARE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:an? |another |my )?(?:new )?alarm (?:on )?(?:\w+day |tomorrow )?(?:at )?\d|^(?:an? )?\d[\d:.]*(?: ?[ap]\.?m\.?)? alarm\b").unwrap());
        let setting = waking || BARE.is_match(lower.trim_start_matches("jai").trim_start_matches([',', ' '])) || has(&lower, &["wake me", "weck mich", "set an alarm", "set alarm", "set the alarm", "set my alarm", "alarm for", "alarm at", "alarm in", "new alarm", "an alarm", "wecker auf", "wecker für", "wecker in", "stell"]);
        // "In 20 minutes", "in thirty minutes", "in an hour", "in 1.5 hours": from now.
        // ("For fifteen minutes from now".)
        static FROM_NOW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:for\s+|at\s+)?((?:half\s+)?\S+\s+(?:hours?|minutes?|mins?))\s+from\s+now\b").unwrap());
        let from_now = FROM_NOW.replace(&lower, "in $1").into_owned();
        // ("Set an alarm for ten minutes".)
        static SO_LONG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(alarm|wecker)\s+(?:for|für)\s+((?:half\s+)?\S+\s+(?:hours?|minutes?|mins?|stunden?|minuten?))[\s.!?]*$").unwrap());
        let from_now = SO_LONG.replace(&from_now, "$1 in $2").into_owned();
        let counted = crate::calc::as_digits(&from_now);
        if let Some(c) = IN_TIME.captures(&from_now).or_else(|| IN_TIME.captures(&counted)).filter(|_| setting) {
            let n: f64 = match &c[1] {
                "a" | "an" | "one" | "einer" | "eine" => 1.0,
                "half an" | "einer halben" => 0.5,
                n => n.replace(',', ".").parse().ok()?,
            };
            let minutes = if c[2].starts_with('h') || c[2].starts_with("stunde") { n * 60.0 } else { n };
            let label = after(text, &lower, &[" to remind me to ", " to remind me ", " so i can ", " damit ich "]);
            let mut args = json!({ "in_minutes": minutes.round(), "label": label.unwrap_or("") });
            if let Some(music) = label.is_none().then(|| wakes_with(text)).flatten() {
                args["playlist_name"] = json!(music);
            }
            return verbatim("set_smart_morning_alarm", args);
        }
        // ("Set alarms for 7, 8 and 9": each of them.)
        static SEVERAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:alarms?|wecker|wake me(?: up)?|weck mich) (?:(?:tomorrow|morgen) )?(?:for |at |um |auf |für )(?P<all>\d{1,2}(?:[:.]\d{2})?(?: ?(?:[ap]\.?m\.?|uhr|o'?clock))?(?:(?:,| and| und|, and) (?:at |um )?\d{1,2}(?:[:.]\d{2})?(?: ?(?:[ap]\.?m\.?|uhr|o'?clock))?)+)(?P<day>(?: (?:for |für )?(?:tomorrow|morgen|tonight|today|heute|in the (?:morning|afternoon|evening)|morning|afternoon|evening|früh|abend|abends|morgens))*)[.!]?$").unwrap());
        let digits = crate::calc::as_digits(&lower);
        if let Some(c) = SEVERAL.captures(&digits).filter(|_| setting) {
            // ("5, 6 and 7 pm": all three in the evening.)
            let said: Vec<(String, Option<&'static str>)> = CLOCK
                .captures_iter(&c["all"])
                .map(|c| (format!("{}{}", &c[1], c.get(2).map_or(String::new(), |minute| format!(":{}", minute.as_str()))), c.get(3).and_then(|half| ["a", "p"].into_iter().find(|first| half.as_str().starts_with(first)))))
                .collect();
            let of_day = c.name("day").map_or("", |day| day.as_str());
            let times: Vec<String> = (0..said.len())
                .filter_map(|i| {
                    // ("11, 12 and 1 pm": the first is in the morning, twelve lies between them.)
                    let hour = |at: usize| said[at].0.split(':').next().and_then(|hour| hour.parse::<u32>().ok()).unwrap_or(0) % 12;
                    let turned = |half: &'static str| if half == "a" { "p" } else { "a" };
                    let half = (i..said.len()).chain((0..i).rev()).find_map(|at| said[at].1.map(|half| if at > i && hour(i) > hour(at) || at < i && hour(i) < hour(at) { turned(half) } else { half }));
                    let half = half.map_or(of_day.to_string(), |half| format!(" {half}m"));
                    route_text(&format!("set an alarm for {}{half}", said[i].0))?.args["wake_time"].as_str().map(String::from)
                })
                .collect();
            if times.len() > 1 {
                let mut args = json!({ "action": "set", "wake_times": times });
                if let Some(day) = day() {
                    args["day"] = json!(day);
                }
                return verbatim("set_smart_morning_alarm", args);
            }
        }
        if let Some(c) = CLOCK.captures(&lower).filter(|_| setting) {
            let (start, end) = c.get(0).map_or((0, 0), |m| (m.start(), m.end()));
            // "… at 7 on Saturday to call mum": the day stands before the time or right after it.
            let rest = text.get(end..).unwrap_or("").trim_start();
            let of_day = |w: &str| {
                let w = w.trim().trim_matches(',').to_lowercase();
                matches!(w.as_str(), "on" | "for" | "am" | "in" | "the" | "this" | "next" | "coming" | "every" | "each" | "jeden" | "jede" | "and" | "und" | "today" | "heute" | "tonight" | "tomorrow" | "morgen" | "morning" | "früh" | "evening" | "abend" | "abends" | "afternoon" | "nachmittag" | "nachmittags") || crate::reminders::days_mask(&w).is_some()
            };
            let (day, rest) = rest.split_at(rest.split_inclusive(' ').take_while(|w| of_day(w.trim_end_matches(['.', '!', '?']))).map(str::len).sum());
            let days = format!("{} {}", &lower[..start], day.to_lowercase());
            if let Some(at) = time(c, &days) {
                let repeat = crate::reminders::days_said(&days);
                let said = words(&days);
                // ("Every second Tuesday": the model reads it.)
                if repeat.is_none() && said.iter().any(|w| matches!(w.as_str(), "every" | "each" | "jeden" | "jede")) {
                    return None;
                }
                let day = said.iter().find(|w| matches!(w.as_str(), "tomorrow" | "morgen") || (w.len() >= 6 && crate::pim::weekday_named(w).is_some()));

                let adjust = !has(&lower, &["don't adjust", "do not adjust", "no matter what", "fixed"]);
                // "… at 7 pm to call mum": what it is for, after the time. ("For school" is
                // why he gets up, no label: a wake-up stays one.)
                let label = ["to remind me to ", "to remind me ", "to ", "um "].iter().find_map(|m| rest.to_lowercase().starts_with(m).then(|| rest.get(m.len()..).unwrap_or("").trim().trim_end_matches(['.', '!', '?']))).filter(|l| !l.is_empty());
                // ("An alarm called gym for six".)
                static CALLED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:called|named|labell?ed|titled|namens)\s+(.+?)\s+(?:for|at|on|um|für)\b").unwrap());
                let called = CALLED.captures(text).map(|c| c[1].to_string());
                let label = label.or(called.as_deref());
                let playlist = label.is_none().then(|| wakes_with(text)).flatten();
                let mut args = json!({ "wake_time": at, "adjust_for_cancelled_classes": adjust, "playlist_name": playlist, "label": label.unwrap_or("") });
                if let Some(days) = repeat {
                    args["repeat"] = json!(crate::reminders::repeat_label(days));
                } else if let Some(day) = date.as_ref().or(day) {
                    args["day"] = json!(day);
                }
                return verbatim("set_smart_morning_alarm", args);
            }
        }
    }

    // ---- Media Grabber ----
    let url = URL.find(text).map(|m| m.as_str().to_string());
    let media_words = has(&lower, &["as mp3", "as an mp3", "as mp4", "as an mp4", "as wav", "as a wav", "rip the audio", "extract the audio", "download this video", "download the video", "download that video", "download this song", "download the song", "download this as", "download it as", "grab this video", "grab the audio"]);
    // (A GitHub project's address is the installer's: "install …/ripgrep" holds "rip".)
    let installs = || crate::github_install::command(&crate::intents::normalize_phrase(text), text).is_some();
    if media_words || (url.is_some() && has(&lower, &["download", "grab", "rip"]) && !installs()) {
        let format = if has(&lower, &["wav"]) {
            "wav"
        } else if has(&lower, &["mp3", "audio", "song", "music"]) {
            "mp3"
        } else {
            "mp4"
        };
        let (start, end) = SPAN.captures(&lower).map(|c| (Some(c[1].to_string()), Some(c[2].to_string()))).unwrap_or((None, None));
        return verbatim("download_or_extract_media", json!({ "url_or_active_browser": url.unwrap_or_else(|| "active_browser".into()), "format": format, "start_time": start, "end_time": end }));
    }

    // ---- Deep Researcher ----
    static RESEARCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:can you |could you )?(?:do |run |start )?(?:a |some )?(?:(deep|thorough|quick|background) )?research(?:ing)? (?:on |about |into )?(.+)$").unwrap());
    // "Research X for two hours (, focus on cost and safety)": a multi-hour Deep Research mission.
    static DURATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*\bfor (\d+(?:[.,]\d+)?|an?|one|two|three|four|five|six|half an?) (hours?|hrs?|h|minutes?|mins?)\b").unwrap());
    static FOCUS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[,;]?\s*\b(?:focus(?:ing)? on|with (?:a )?focus on)\s+(.+)$").unwrap());
    let request = RESEARCH.captures(lead).map(|c| c[2].to_string()).unwrap_or_default();
    if let Some(d) = DURATION.captures(&request) {
        let c = &request;
        let n = match d[1].to_lowercase().as_str() {
            "a" | "an" | "one" => 1.0,
            "two" => 2.0,
            "three" => 3.0,
            "four" => 4.0,
            "five" => 5.0,
            "six" => 6.0,
            s if s.starts_with("half") => 0.5,
            s => s.replace(',', ".").parse::<f64>().unwrap_or(1.0),
        };
        let minutes = if d[2].to_lowercase().starts_with('h') { n * 60.0 } else { n };
        let rest = DURATION.replace(c, "").to_string();
        let focus: Vec<String> = FOCUS
            .captures(&rest)
            .map(|f| f[1].trim_end_matches(['?', '.', '!']).split([',', '&', ';']).flat_map(|p| p.split(" and ")).map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect())
            .unwrap_or_default();
        let topic = FOCUS.replace(&rest, "").trim_end_matches(['?', '.', '!', ',']).trim().to_string();
        if !topic.is_empty() {
            return verbatim("manage_deep_research", json!({ "action": "start", "topic": topic, "duration_minutes": minutes.round() as u64, "focus_areas": focus }));
        }
    }
    if let Some(c) = RESEARCH.captures(lead) {
        let topic = c[2].trim_end_matches(['?', '.', '!']).trim();
        let statement = ["shows", "says", "suggests", "has", "is", "indicates", "found", "proves"].contains(&topic.split_whitespace().next().unwrap_or(""));
        // A plain "research X" is the HUD board's research agent (`intents::board_command`): its
        // report goes up on the board. The background dossier is asked for by name: "deep /
        // thorough / quick / background research on X", "a dossier on X".
        let depth = match c.get(1).map(|m| m.as_str()) {
            Some("deep") | Some("thorough") => Some("deep"),
            Some("quick") => Some("quick"),
            Some(_) => Some("standard"),
            None => None,
        };
        if let Some(depth) = depth.filter(|_| !topic.is_empty() && !statement) {
            return verbatim("start_background_research", json!({ "topic": topic, "depth": depth }));
        }
    }
    if let Some(topic) = after(text, &lower, &["find out everything about ", "investigate ", "write me a dossier on ", "dossier about ", "dossier on "]) {
        return verbatim("start_background_research", json!({ "topic": topic, "depth": "deep" }));
    }

    // ---- Stress Tester ----
    if lead.starts_with("stress test") || lead.starts_with("stress-test") || has(&lower, &["stress test my", "stress test this", "stress test the", "poke holes", "find the flaws", "find flaws in", "tear apart", "tear this apart", "what could go wrong with", "find the bottlenecks", "bottlenecks in"]) {
        let target = after(text, &lower, &["stress test ", "stress-test ", "poke holes in ", "flaws in ", "tear apart ", "what could go wrong with ", "bottlenecks in "])
            .filter(|t| !matches!(t.to_lowercase().as_str(), "this" | "that" | "it" | "my plan" | "this plan" | "my code" | "this code"))
            .unwrap_or("clipboard");
        return verbatim("stress_test_idea_or_code", json!({ "target_plan_or_file": target }));
    }

    // ---- Sandbox Runner ----
    let python = has(&lower, &["in python", "with python", "using python", "python script"]);
    let rust = has(&lower, &["in rust", "with rust", "using rust"]);
    if ws.iter().any(|w| w == "sandbox")
        || ((python || rust) && commands(&["calculate", "compute", "simulate", "plot", "run", "solve", "work out", "berechne", "use python", "use rust", "write a script", "write a program", "make a chart", "draw a graph", "can you calculate"]))
    {
        return verbatim("run_sandbox_calculation_or_script", json!({ "language": if rust { "rust" } else { "python" }, "code_or_task": text }));
    }

    // ---- Stark Air-Drop ----
    let device = has(&lower, &["phone", "iphone", "ipad", "handy", "tablet", "mobile"]);
    if let Some(args) = Some(text).filter(|_| device).and_then(crate::airdrop_bridge::command) {
        return verbatim("beam_to_device", args);
    }
    if (device && has(&lower, &["send this", "send that", "send it", "beam", "push this", "push that", "put this on", "put that on", "share this", "share that", "throw this", "throw that"])) || has(&lower, &["airdrop", "air-drop", "air drop"]) {
        let content = after(text, &lower, &[": "]).map(String::from).or(url).unwrap_or_else(|| if has(&lower, &["selected", "selection", "highlighted"]) { "selection".into() } else if has(&lower, &["send it", "beam it"]) { "it".into() } else { "clipboard".into() });
        return verbatim("beam_to_device", json!({ "content": content, "target": crate::phone_sound::meant(lower.split(": ").next().unwrap_or(&lower)) }));
    }

    // ---- Mobile Scanner ----
    // (A QR code is read off the screen or the webcam: `qr_read`.)
    if has(&lower, &["scan a document", "scan the document", "scan this document", "scan a barcode", "scan the barcode", "scan this barcode", "open the scanner", "phone scanner", "document scanner"]) || lower.contains("with my phone") && crate::intents::normalize_phrase(&lower).starts_with("scan ") {
        let mode = if has(&lower, &["document", "page", "worksheet", "paper", "contract", "letter", "receipt", "form", "homework", "note"]) { "document" } else { "code" };
        return verbatim("scan_with_phone", json!({ "mode": mode }));
    }
    None
}

// ---------------------------------------------------------------------------- helpers ----

/// A tool result JAI reads himself: the block in the chat, one short line aloud.
pub fn spoken(display: impl AsRef<str>, spoken: impl AsRef<str>) -> String {
    format!("{}\nSpoken: {}", display.as_ref().trim_end(), spoken.as_ref().trim())
}

/// Opens (or refreshes) a native result window with Markdown content.
pub fn show_window(tools: &ToolContext, id: &str, title: &str, markdown: &str, width: f32, height: f32) {
    if !crate::gui::windows_supported() {
        return;
    }
    let _ = tools.widgets.spawn_window(&json!({ "id": id, "title": title, "markdown": markdown, "replace_content": true, "width": width, "height": height }));
    crate::gui::sync_windows();
}

/// A number argument (`12`, `"12,50"`, `"12 €"`).
pub fn num_arg(args: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| match args.get(*k)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches(['€', '%']).trim().replace(',', ".").parse().ok(),
        _ => None,
    })
}

pub fn str_arg<'a>(args: &'a Value, keys: &[&str]) -> Option<&'a str> {
    crate::tools::str_arg(args, keys)
}

pub fn bool_arg(args: &Value, key: &str, default: bool) -> bool {
    crate::tools::bool_arg(args, key).unwrap_or(default)
}

/// `C:\Users\<Sir>\<name>` (Videos, Downloads, Music, Documents, Desktop, Pictures).
pub fn user_folder(name: &str) -> PathBuf {
    #[cfg(not(windows))]
    if let Some(dir) = xdg_folder(name) {
        return dir;
    }
    let home = crate::apps::home_dir().unwrap_or_else(std::env::temp_dir);
    // OneDrive may have taken over Documents / Desktop / Pictures.
    let onedrive = std::env::var_os("OneDrive").map(PathBuf::from).map(|o| o.join(name)).filter(|p| p.is_dir());
    let local = home.join(name);
    if local.is_dir() {
        local
    } else {
        onedrive.unwrap_or(local)
    }
}

/// Sir's folder `name` ("Documents", "Downloads", "Pictures" …) where Linux's
/// `~/.config/user-dirs.dirs` puts it: translated ("Dokumente") or moved; None when it names none.
#[cfg(not(windows))]
pub fn xdg_folder(name: &str) -> Option<PathBuf> {
    let home = crate::apps::home_dir()?;
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()).map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    xdg_dir(&std::fs::read_to_string(config.join("user-dirs.dirs")).ok()?, name, &home).filter(|p| p.is_dir())
}

/// The `XDG_<KEY>_DIR="$HOME/Bilder"` line of user-dirs.dirs for folder `name`, $HOME filled in.
#[cfg(not(windows))]
fn xdg_dir(text: &str, name: &str, home: &Path) -> Option<PathBuf> {
    let key = match name {
        "Downloads" => "DOWNLOAD".to_string(),
        "Desktop" | "Documents" | "Pictures" | "Music" | "Videos" => name.to_uppercase(),
        _ => return None,
    };
    let value = text.lines().find_map(|l| l.trim().strip_prefix(&format!("XDG_{key}_DIR=")))?.trim().trim_matches('"');
    Some(match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    })
}

/// A name safe for a file or folder.
pub fn safe_name(raw: &str) -> String {
    let s: String = raw.chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.') { c } else { '_' }).collect();
    let s = s.trim().trim_matches('.').trim();
    if s.is_empty() {
        "untitled".into()
    } else {
        s.chars().take(80).collect()
    }
}

pub fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string()
}

/// What a child process left behind.
#[derive(Debug, Clone, Default)]
pub struct ProcOut {
    pub ok: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl ProcOut {
    /// The first meaningful error line.
    pub fn error_line(&self) -> String {
        match self.stderr.lines().chain(self.stdout.lines()).map(str::trim).find(|l| !l.is_empty()) {
            Some(line) => line.chars().take(240).collect(),
            None => self.code.map(|c| format!("exit code {c}")).unwrap_or_else(|| "unknown error".into()),
        }
    }
}

/// Runs a program without a console window (and without the busy cursor); killed when
/// `timeout` passes.
pub async fn run(program: &Path, args: &[&str], cwd: Option<&Path>, timeout: Duration) -> Result<ProcOut, String> {
    // .cmd / .bat shims (code.cmd, yt-dlp from pip) need the command interpreter.
    let script = program.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
    let name = program.file_name().and_then(|n| n.to_str()).unwrap_or("The program").to_string();
    if !script {
        return match crate::shell::run_helper(program, args, cwd, &[], timeout).await {
            Ok(out) => Ok(ProcOut {
                ok: out.success(),
                code: out.code,
                stdout: String::from_utf8_lossy(&out.stdout).to_string(),
                stderr: String::from_utf8_lossy(&out.stderr).to_string(),
            }),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Err(format!("{name} took longer than {} s and was stopped.", timeout.as_secs())),
            Err(e) => Err(format!("{} could not start: {e}", program.display())),
        };
    }
    // Batch shims keep std's spawner: it escapes arguments for cmd.exe safely.
    let mut cmd = tokio::process::Command::new("cmd");
    cmd.arg("/C").arg(program);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    crate::shell::hide_console(&mut cmd);
    let out = tokio::time::timeout(timeout, cmd.output())
        .await
        .map_err(|_| format!("{name} took longer than {} s and was stopped.", timeout.as_secs()))?
        .map_err(|e| format!("{} could not start: {e}", program.display()))?;
    Ok(ProcOut {
        ok: out.status.success(),
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).to_string(),
        stderr: String::from_utf8_lossy(&out.stderr).to_string(),
    })
}

/// Runs a PowerShell script (UTF-8 output); Err with its first error line when it fails.
pub async fn powershell(script: &str, timeout: Duration) -> Result<String, String> {
    let full = format!("$ErrorActionPreference='Stop'\n[Console]::OutputEncoding=[System.Text.Encoding]::UTF8\n{script}");
    let encoded: Vec<u8> = full.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let b64 = crate::screen::base64(&encoded);
    let out = run(Path::new("powershell"), &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &b64], None, timeout).await?;
    if out.ok {
        Ok(out.stdout.trim().to_string())
    } else {
        Err(format!("PowerShell: {}", out.error_line()))
    }
}

/// A real Python interpreter (never the Microsoft Store stub in WindowsApps).
pub fn python() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        if dir.to_string_lossy().to_lowercase().contains("windowsapps") {
            continue;
        }
        for name in ["python.exe", "python3.exe", "python"] {
            let p = dir.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
    let manager = local.join("Python").join("bin").join("python.exe");
    if manager.is_file() {
        return Some(manager);
    }
    let programs = local.join("Programs").join("Python");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&programs).ok()?.flatten().map(|e| e.path().join("python.exe")).filter(|p| p.is_file()).collect();
    found.sort();
    found.pop().or_else(|| crate::apps::which("py"))
}

/// A program on PATH or next to JAI (`runtime\tools\<name>.exe`).
pub fn find_tool(name: &str) -> Option<PathBuf> {
    crate::apps::which(name).or_else(|| {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        [dir.join("runtime").join("tools").join(format!("{name}.exe")), dir.join("runtime").join(format!("{name}.exe"))].into_iter().find(|p| p.is_file())
    })
    .or_else(|| {
        // winget installs portable tools here.
        let links = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?.join("Microsoft").join("WinGet").join("Links").join(format!("{name}.exe"));
        links.is_file().then_some(links)
    })
}

/// Text of a document (PDF, Markdown, text, HTML, source code).
pub async fn read_document(path: &Path) -> Result<String, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let p = path.to_path_buf();
    match ext.as_str() {
        "pdf" => tokio::task::spawn_blocking(move || pdf_extract::extract_text(&p).map_err(|e| format!("the PDF could not be read: {e}"))).await.map_err(|e| e.to_string())?,
        "html" | "htm" => tokio::fs::read_to_string(&p).await.map(|h| crate::websearch::extract_readable(&h, 20_000).text).map_err(|e| e.to_string()),
        _ => {
            let bytes = tokio::fs::read(&p).await.map_err(|e| format!("{} could not be read: {e}", path.display()))?;
            if bytes.iter().take(4096).filter(|b| **b == 0).count() > 4 {
                return Err(format!("{} is not a text file.", path.display()));
            }
            Ok(String::from_utf8_lossy(&bytes).to_string())
        }
    }
}

/// A path Sir named, expanded ("~\Downloads\x.pdf", "%USERPROFILE%\…", "Downloads/x.pdf").
pub fn resolve_path(raw: &str) -> Option<PathBuf> {
    let raw = raw.trim().trim_matches('"');
    if raw.is_empty() {
        return None;
    }
    let expanded = crate::apps::expand_env(raw);
    let p = if let Some(rest) = expanded.strip_prefix("~") {
        crate::apps::home_dir()?.join(rest.trim_start_matches(['\\', '/']))
    } else {
        PathBuf::from(&expanded)
    };
    if p.exists() {
        return Some(p);
    }
    let home = crate::apps::home_dir()?;
    [home.join(&expanded), user_folder("Downloads").join(&expanded), user_folder("Documents").join(&expanded), user_folder("Desktop").join(&expanded)].into_iter().find(|c| c.exists())
}

/// A text bar for Markdown cards: `██████░░░░ 60 %`.
pub fn bar(fraction: f64, width: usize) -> String {
    let f = fraction.clamp(0.0, 1.0);
    let full = (f * width as f64).round() as usize;
    format!("{}{} {:.0} %", "█".repeat(full), "░".repeat(width - full.min(width)), f * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(text: &str) -> Option<&'static str> {
        route_text(text).map(|r| r.tool)
    }

    #[cfg(not(windows))]
    #[test]
    fn xdg_folders_come_from_user_dirs() {
        let text = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Schreibtisch\"\nXDG_DOWNLOAD_DIR=\"/data/Downloads\"\nXDG_PICTURES_DIR=\"$HOME/Bilder\"\n";
        let home = Path::new("/home/mustermann");
        assert_eq!(xdg_dir(text, "Desktop", home), Some(home.join("Schreibtisch")));
        assert_eq!(xdg_dir(text, "Downloads", home), Some(PathBuf::from("/data/Downloads")), "Downloads is XDG_DOWNLOAD_DIR, singular");
        assert_eq!(xdg_dir(text, "Pictures", home), Some(home.join("Bilder")));
        assert_eq!(xdg_dir(text, "Music", home), None);
        assert_eq!(xdg_dir(text, "Screenshots", home), None);
    }

    /// Sir, 2026-11-26: "JAI should be able to set alarms": for any time, in so many minutes,
    /// for something; one cancelled by its time.
    #[test]
    fn alarms_by_his_word() {
        let args = |said: &str| route_text(said).map(|r| (r.tool, r.args)).expect(said);
        let (tool, a) = args("Set an alarm in 20 minutes.");
        assert_eq!((tool, a["in_minutes"].as_f64()), ("set_smart_morning_alarm", Some(20.0)));
        assert_eq!(args("wake me in an hour").1["in_minutes"], 60.0);
        assert_eq!(args("Stell einen Wecker in 1,5 Stunden").1["in_minutes"], 90.0);
        let a = args("Set an alarm for 7 pm to call mum.").1;
        assert_eq!((a["wake_time"].as_str(), a["label"].as_str()), (Some("19:00"), Some("call mum")));
        assert_eq!(args("wake me at 6:30 for school").1["label"], "", "why he gets up is no label");
        // The day he names, and the days it repeats, before the time or after it.
        for (said, at, day, repeat, label) in [
            ("Wake me at 6:30 every weekday", "06:30", None, Some("every weekday"), ""),
            ("Wake me up every weekday at 6:30 with JaysRock", "06:30", None, Some("every weekday"), ""),
            ("Set an alarm for 9 every Saturday and Sunday", "09:00", None, Some("on weekends"), ""),
            ("Weck mich jeden Morgen um 7", "07:00", None, Some("every day"), ""),
            ("Set an alarm for 7 on Saturday.", "07:00", Some("saturday"), None, ""),
            ("Set an alarm for Saturday at 7 to call mum", "07:00", Some("saturday"), None, "call mum"),
            ("Wake me tomorrow at 9", "09:00", Some("tomorrow"), None, ""),
            ("Wake me at 7 tomorrow to call mum", "07:00", Some("tomorrow"), None, "call mum"),
            ("Weck mich am Samstag um 8 Uhr", "08:00", Some("samstag"), None, ""),
            ("Wake me at quarter to 7", "06:45", None, None, ""),
            ("Weck mich um halb 7", "06:30", None, None, ""),
            ("Weck mich jeden Werktag um halb sieben", "06:30", None, Some("every weekday"), ""),
            ("Weck mich morgen um halb acht", "07:30", Some("morgen"), None, ""),
            ("Wake me at quarter to seven every weekday", "06:45", None, Some("every weekday"), ""),
            ("Set an alarm for six thirty", "06:30", None, None, ""),
            ("Set the alarm for eight o'clock", "08:00", None, None, ""),
            ("Wake me up at six tomorrow", "06:00", Some("tomorrow"), None, ""),
            ("Stell einen Wecker für Samstag um neun", "09:00", Some("samstag"), None, ""),
            ("Set an alarm for 7 tonight", "19:00", None, None, ""),
            ("Set an alarm for 1 tonight", "01:00", None, None, ""),
            ("Set an alarm for 12 am", "00:00", None, None, ""),
            ("Wake me at 7 to walk the dog every evening", "07:00", None, None, "walk the dog every evening"),
            // A day of the calendar, school days, and other words for waking him.
            ("Set an alarm for January 3rd at 7", "07:00", Some("january 3rd"), None, ""),
            ("Set an alarm for the 3rd at 7", "07:00", Some("the 3rd"), None, ""),
            ("Set my alarm to 6:45 for school days", "06:45", None, Some("every weekday"), ""),
            ("Wake me at 6:45 on school days", "06:45", None, Some("every weekday"), ""),
            ("set an alarm for school days at 6:45", "06:45", None, Some("every weekday"), ""),
            ("set an alarm for 6:45 for weekdays", "06:45", None, Some("every weekday"), ""),
            ("Kannst du mich um 7 wecken?", "07:00", None, None, ""),
            ("get me up at 7", "07:00", None, None, ""),
            ("alarm 10 am", "10:00", None, None, ""),
            ("Set a wake-up for 6:30", "06:30", None, None, ""),
            ("set an alert for 2 pm", "14:00", None, None, ""),
            ("Set an alarm called gym for 6 am", "06:00", None, None, "gym"),
        ] {
            let a = args(said).1;
            assert_eq!((a["wake_time"].as_str(), a["day"].as_str(), a["repeat"].as_str(), a["label"].as_str()), (Some(at), day, repeat, Some(label)), "{said}");
        }
        assert!(route_text("Wake me every second Tuesday at 7").is_none());
        assert_eq!(args("Cancel the 7 pm alarm").1, json!({"action": "cancel", "wake_time": "19:00"}));
        assert_eq!(args("cancel my alarms").1, json!({"action": "cancel"}));
        assert_eq!(args("Delete all my alarms.").1, json!({"action": "cancel"}));
        assert_eq!(args("Delete my next alarm").1, json!({"action": "cancel", "which": "next"}));
        assert_eq!(args("Delete the last alarm").1, json!({"action": "cancel", "which": "last"}));
        assert_eq!(args("Delete all my alarms for Sunday").1, json!({"action": "cancel", "day": "sunday"}));
        // One of them is not all of them.
        for (said, goes) in [
            ("Cancel the seven o'clock alarm", json!({"wake_time": "07:00"})),
            ("cancel the seven o'clock one, not the alarm at eight", json!({"wake_time": "07:00"})),
            ("cancel my six thirty alarm", json!({"wake_time": "06:30"})),
            ("Delete the half past seven alarm", json!({"wake_time": "07:30"})),
            ("lösche den sieben Uhr Wecker", json!({"wake_time": "07:00"})),
            ("cancel the alarms at seven and at eight", json!({"wake_times": ["07:00", "08:00"]})),
            ("cancel all alarms except the one at seven", json!({"except": ["07:00"]})),
            ("delete all my alarms but not the 7 o'clock one", json!({"except": ["07:00"]})),
            ("lösche alle Wecker außer den um sieben", json!({"except": ["07:00"]})),
            ("cancel all alarms except tomorrow's", json!({"except_day": "tomorrow"})),
            ("cancel all alarms except the first one", json!({"except_which": "first"})),
            ("cancel all alarms, not just the one at seven", json!({})),
            ("no alarm this weekend", json!({"week": "this weekend"})),
            ("cancel the alarm next weekend", json!({"week": "next weekend"})),
            ("dieses Wochenende keinen Wecker", json!({"week": "this weekend"})),
            ("cancel the two alarms", json!({})),
            ("cancel both alarms", json!({})),
            ("turn all my alarms off", json!({})),
            ("lösche meine Wecker", json!({})),
            ("cancel the alarm", json!({"which": "one"})),
            ("cancel my stupid alarm please", json!({"which": "one"})),
            ("Mach den Wecker aus", json!({"which": "one"})),
            ("cancel the second alarm", json!({"which": "second"})),
            ("cancel the gym alarm", json!({"which": "gym"})),
            ("cancel the alarm for school", json!({"which": "school"})),
            ("delete all my school alarms", json!({"which": "school", "each": true})),
            ("cancel the morning alarm", json!({"which": "morning"})),
            ("don't wake me up", json!({"which": "next"})),
            ("skip the alarm", json!({"which": "next"})),
            ("skip my alarm tomorrow", json!({"day": "tomorrow"})),
            ("don't wake me on weekends", json!({"days": "on weekends"})),
            ("no alarm on Sundays", json!({"days": "every Sunday"})),
            ("cancel my weekend alarms", json!({"days": "on weekends"})),
            ("no alarms this week", json!({"week": "this"})),
        ] {
            let mut whole = goes;
            whole["action"] = json!("cancel");
            assert_eq!(args(said).1, whole, "{said}");
        }
        assert_eq!(args("Don't wake me so early tomorrow").1["orders"], json!(["move tomorrow's alarm to {}"]));
        assert_eq!(args("Set alarms for 7, 8 and 9").1, json!({"action": "set", "wake_times": ["07:00", "08:00", "09:00"]}));
        assert_eq!(args("set alarms for 7 and 7:30 tomorrow").1["wake_times"], json!(["07:00", "07:30"]));
        assert_eq!(args("set alarms for 5, 6 and 7 pm").1["wake_times"], json!(["17:00", "18:00", "19:00"]));
        assert_eq!(args("set alarms for 7 am, 8 am and 9 pm").1["wake_times"], json!(["07:00", "08:00", "21:00"]));
        for (said, at) in [("set an alarm for 10 minutes to eight", "07:50"), ("set an alarm for 5 minutes past seven", "07:05"), ("wake me ten minutes before eight", "07:50"), ("stell einen Wecker auf 10 Minuten vor acht", "07:50"), ("wake me half an hour before eight", "07:30"), ("wake me thirty minutes before 8:15", "07:45"), ("weck mich zehn Minuten vor acht", "07:50"), ("weck mich eine halbe Stunde vor sieben", "06:30")] {
            assert_eq!(args(&crate::typos::normalize_user_input_typos(said)).1["wake_time"], at, "{said}");
        }
        assert_eq!(args("set alarms for 11, 12 and 1 pm").1["wake_times"], json!(["11:00", "12:00", "13:00"]));
        assert_eq!(args("set alarms for 7, 8 and 9 in the evening tomorrow").1["wake_times"], json!(["19:00", "20:00", "21:00"]));
        assert_eq!(args("set alarms for 7, 8 and 9 for tomorrow").1, json!({"action": "set", "wake_times": ["07:00", "08:00", "09:00"], "day": "tomorrow"}));
        assert_eq!(args("set alarms for 9 and 10 tonight").1["wake_times"], json!(["21:00", "22:00"]));
        assert_eq!(args("Cancel my alarm for tomorrow, I don't have school.").1, json!({"action": "cancel", "day": "tomorrow"}));
        assert_eq!(args("cancel the 7 o'clock alarm on Saturday").1, json!({"action": "cancel", "day": "saturday", "wake_time": "07:00"}));
        assert_eq!(args("move my alarm to half past seven").1, json!({"action": "move", "wake_time": "07:30"}));
        assert_eq!(args("move tomorrow's alarm to 8").1, json!({"action": "move", "wake_time": "08:00", "day": "tomorrow"}));
        assert_eq!(args("change my saturday alarm to 9").1, json!({"action": "move", "wake_time": "09:00", "day": "saturday"}));
        assert_eq!(args("Push my alarm back by half an hour").1, json!({"action": "move", "by_minutes": 30}));
        assert_eq!(args("make my alarm ten minutes earlier").1, json!({"action": "move", "by_minutes": -10}));
        assert_eq!(args("Let me sleep ten more minutes").1, json!({"action": "move", "by_minutes": 10, "once": true}));
        assert_eq!(args("Lass mich noch eine halbe Stunde schlafen").1, json!({"action": "move", "by_minutes": 30, "once": true}));
        assert_eq!(args("set the alarm 15 minutes later next time").1, json!({"action": "move", "by_minutes": 15, "once": true}));
        assert_eq!(args("Wake me earlier tomorrow").1["question"], "How much earlier, Sir?");
        assert_eq!([&args("Wake me earlier tomorrow").1["orders"][0], &args("Weck mich morgen später").1["orders"][1], &args("Wake me earlier").1["orders"][0]], ["set the alarm {} earlier tomorrow", "move tomorrow's alarm to {}", "set the alarm {} earlier next time"]);
        assert_eq!(args("Weck mich morgen später").1["question"], "How much later, Sir?");
        assert_eq!(args("Move tomorrow's alarm an hour later.").1, json!({"action": "move", "by_minutes": 60, "day": "tomorrow"}));
        assert_eq!(args("set my alarm 15 minutes earlier tomorrow").1, json!({"action": "move", "by_minutes": -15, "day": "tomorrow"}));
        for (said, minutes) in [("set my alarm for 15 minutes from now", 15.0), ("wake me up half an hour from now", 30.0), ("set an alarm in twenty minutes", 20.0), ("Set an alarm for 10 minutes.", 10.0), ("Stell einen Wecker für 10 Minuten", 10.0)] {
            assert_eq!(args(said).1["in_minutes"], json!(minutes), "{said}");
        }
        assert!(route_text("set my alarm ten minutes").is_none_or(|r| r.args["by_minutes"].is_null()));
        for (said, action) in [("Weck mich morgen nicht", "cancel"), ("weck mich morgen um sieben nicht", "cancel"), ("Weck mich morgen um 7, ich darf nicht verschlafen", "set"), ("Weck mich um 7, nicht um 8", "set")] {
            assert_eq!(args(said).1["action"].as_str().unwrap_or("set"), action, "{said}");
        }
        assert_eq!(args("change tomorrow's alarm from 7 to 8").1, json!({"action": "move", "wake_time": "08:00", "from": "07:00", "day": "tomorrow"}));
        assert_eq!(args("change the alarm from 7 to 8").1, json!({"action": "move", "wake_time": "08:00", "from": "07:00"}));
        assert_eq!(args("Move my alarm from half past six to seven.").1, json!({"action": "move", "wake_time": "07:00", "from": "06:30"}));
        assert_eq!(args("Move the school alarm to 7").1, json!({"action": "move", "wake_time": "07:00", "which": "school"}));
        assert_eq!(args("change my morning alarm to 8").1, json!({"action": "move", "wake_time": "08:00", "which": "morning"}));
        assert_eq!(args("push my school alarm back by ten minutes").1, json!({"action": "move", "by_minutes": 10, "which": "school"}));
        assert_eq!(args("push my alarm back by ten minutes").1, json!({"action": "move", "by_minutes": 10}));
        assert_eq!(args("change the seven o'clock alarm to eight").1, json!({"action": "move", "wake_time": "08:00", "from": "07:00"}));
        assert_eq!(args("move my usual alarm to half past six").1, json!({"action": "move", "wake_time": "06:30"}));
        assert_eq!(args("Wann klingelt mein Wecker?").1, json!({"action": "list"}));
        assert_eq!(args("Kannst du mich in einer Stunde wecken").1["in_minutes"], 60.0);
        assert_eq!(args("snooze the alarm").1, json!({"action": "snooze"}));
        assert_eq!(args("snooze the alarm for five minutes").1, json!({"action": "snooze", "minutes": 5}));
        assert_eq!(args("Wake me in thirty minutes").1["in_minutes"], 30.0);
        for (said, want) in [
            ("What alarms do I have?", json!({"action": "list"})),
            ("do I have an alarm set for tomorrow", json!({"action": "list"})),
            ("when is my alarm", json!({"action": "list"})),
            ("get rid of my alarms", json!({"action": "cancel"})),
            ("disable tomorrow's alarm", json!({"action": "cancel", "day": "tomorrow"})),
            ("Don't wake me up tomorrow", json!({"action": "cancel", "day": "tomorrow"})),
            ("Give me my alarms", json!({"action": "list"})),
        ] {
            assert_eq!(args(said).1, want, "{said}");
        }
        // What he has to do is offered, not set.
        for said in ["I need to get up at 10 tomorrow", "Ich muss morgen um sechs aufstehen"] {
            let (tool, args) = args(said);
            assert_eq!((tool, args["offer"]["tool"].as_str()), (crate::missing::TOOL, Some("set_smart_morning_alarm")), "{said}: {args}");
        }
        let set = args("Give me an alarm for 7 tomorrow").1;
        assert_eq!((&set["wake_time"], &set["day"]), (&json!("07:00"), &json!("tomorrow")));
        for other in ["Don't wake me before eight", "is there a way to set an alarm", "I need to get up earlier", "the fire alarm went off", "how do alarms work"] {
            assert!(route_text(other).is_none_or(|r| r.tool != "set_smart_morning_alarm"), "{other}");
        }
    }

    #[test]
    fn field_system_routes() {
        assert_eq!(tool("JAI, clip that"), Some("save_instant_replay"));
        assert_eq!(route_text("save the last 30 seconds").unwrap().args["seconds"], 30);
        assert_eq!(tool("quiz me on the french revolution"), Some("start_oral_exam_session"));
        assert_eq!(tool("why is my ping so high"), Some("diagnose_network_and_ping"));
        assert_eq!(route_text("lan scan").unwrap().args["action"], "scan_lan");
        // The radar's now (`intents::panel_request`).
        for text in ["scan my network", "Hey JAI, check the network.", "Who's on my wifi?"] {
            assert!(route_text(text).is_none(), "{text}");
        }
        let net = route_text("Diagnose my network").unwrap();
        assert_eq!((net.tool, net.args["action"].as_str()), ("diagnose_network_and_ping", Some("full")));
        assert_eq!(route_text("clip it").unwrap().tool, "save_instant_replay");
        for (said, keep) in [
            ("Turn on instant replay", Some(true)), ("JAI, turn instant replay off.", Some(false)), ("stop instant replay", Some(false)), ("enable the replay buffer", Some(true)),
            ("Keep the last minute of my screen", Some(true)), ("always keep the last five minutes of my screen", Some(true)), ("stop keeping the last minute of my screen", Some(false)),
            ("Set instant replay to two minutes", Some(true)), ("Keep the last five minutes instead", Some(true)), ("Schalte die Sofortwiederholung ein", Some(true)), ("Schalte die Sofortwiederholung aus", Some(false)), ("instant replay", None), ("clip the last 30 seconds", None), ("save the replay", None),
        ] {
            assert_eq!(route_text(said).filter(|route| route.tool == "save_instant_replay").and_then(|route| route.args["keep"].as_bool()), keep, "{said}");
        }
        for (said, key, value) in [
            ("Is instant replay on?", "action", json!("status")), ("Are you keeping my screen?", "action", json!("status")), ("Play the last clip", "action", json!("play")), ("Show me the last clip.", "action", json!("play")),
            ("Spiel den letzten Clip ab", "action", json!("play")), ("Where are my clips?", "action", json!("folder")), ("Open the clips folder", "action", json!("folder")), ("Wo sind meine Clips?", "action", json!("folder")),
            ("Open my clips", "action", json!("show")), ("Show me my last clips", "action", json!("show")), ("Which clips did I make today?", "action", json!("show")), ("Show today's clips", "action", json!("show")), ("Zeig mir meine Clips", "action", json!("show")),
            ("How many clips did I make today?", "of", json!("today")), ("Wie viele Clips habe ich gestern gemacht?", "of", json!("yesterday")), ("How many clips do I have?", "of", Value::Null), ("Delete this clip", "action", json!("trash")),
            ("Play the clip from yesterday", "of", json!("yesterday")), ("Clip that and make a GIF of it", "gif", json!(true)), ("Clip that", "gif", Value::Null), ("Clip that in ten minutes", "seconds", Value::Null), ("Clip what happened in the last 30 seconds", "seconds", json!(30)),
            ("Delete the last clip", "action", json!("trash")), ("Lösch den letzten Clip", "action", json!("trash")), ("Make a clip", "seconds", Value::Null), ("Mach einen Clip davon", "seconds", Value::Null),
            ("Clippe das", "seconds", Value::Null), ("Speicher die letzten 30 Sekunden", "seconds", json!(30)), ("Speichere die letzte Minute", "seconds", json!(60)), ("Set instant replay to two minutes", "seconds", json!(120)),
        ] {
            assert_eq!(route_text(said).filter(|route| route.tool == "save_instant_replay").map(|route| route.args[key].clone()), Some(value), "{said}");
        }
        for said in ["Set instant replay to loud", "Speicher die letzten Änderungen", "Play the clip from the zoo", "Keep the last cookie"] {
            assert!(route_text(said).is_none_or(|route| route.tool != "save_instant_replay"), "{said}");
        }
        assert_eq!(route_text("JAI clipped it").unwrap().tool, "save_instant_replay");
        for (said, secs) in [("save the last 30 seconds", json!(30)), ("clip the last minute", json!(60)), ("save the last two minutes", json!(120)), ("clip the last half a minute", json!(30)), ("clip that", json!(null))] {
            assert_eq!(route_text(said).unwrap().args["seconds"], secs, "{said}");
        }
        assert_eq!(tool("I'm going shopping later"), None);
        let r = route_text("I spent 12,50 euro on pizza").unwrap();
        assert_eq!((r.tool, r.args["action"].as_str(), r.args["amount_eur"].as_f64()), ("manage_finances_and_goals", Some("add_expense"), Some(12.5)));
        // Repro (eighth review): "1,200 euros" was booked as 200 and "€1,200" as 1.20, and a
        // price said last was the category.
        for (said, sum, category) in [
            ("I spent 1,200 euros on a gaming PC", 1200.0, Some("a gaming PC")),
            ("I paid €1,200 for the monitor", 1200.0, Some("the monitor")),
            ("ich habe 1.200,50 Euro bezahlt", 1200.5, None),
            ("I bought a headset for 40 euros", 40.0, None),
            ("log that I spent 5 euros on a snack", 5.0, Some("a snack")),
            ("I'd like you to log that I paid 5 euros to get in", 5.0, None),
        ] {
            let r = route_text(said).unwrap_or_else(|| panic!("{said}"));
            assert_eq!((r.args["action"].as_str(), r.args["amount_eur"].as_f64(), r.args["category"].as_str()), (Some("add_expense"), Some(sum), category), "{said}");
        }
        for said in ["Should I spend 500 euros on a new GPU?", "I want to spend 500 euros on a GPU", "did I spend 20 euros on pizza", "I'm going to buy a bike, I'll have paid 300 euros", "my brother bought a game for 40 euros", "what have I paid 40 euros for"] {
            assert!(route_text(said).is_none_or(|r| r.args["action"] != "add_expense"), "{said}");
        }
        for (said, goal) in [("I'm saving for a bike for 300 euros", "a bike"), ("I'm saving for a new GPU with 600 euros", "a new GPU"), ("I'm saving for a 300 euro bike", "a bike")] {
            assert_eq!(route_text(said).unwrap().args["goal_name"], goal, "{said}");
        }
        assert_eq!(route_text("Schreibtisch aufräumen").unwrap().args["target_folder"], "desktop");
        assert_eq!(route_text("clean up my downloads folder").unwrap().args["target_folder"], "downloads");
        let a = route_text("wake me at 6:30 with JaysRock").unwrap();
        assert_eq!((a.tool, a.args["wake_time"].as_str(), a.args["playlist_name"].as_str()), ("set_smart_morning_alarm", Some("06:30"), Some("JaysRock")));
        assert_eq!(route_text("set an alarm for 7 pm").unwrap().args["wake_time"], "19:00");
        for (said, at, music) in [
            ("Wake me up with Highway to Hell at seven", "07:00", json!("Highway to Hell")), ("Wake me at seven with my gym playlist", "07:00", json!("gym")),
            ("Wake me tomorrow at 6:30 with the song Back in Black.", "06:30", json!("Back in Black")), ("Set an alarm for 7 and play Thunderstruck", "07:00", json!("Thunderstruck")),
            ("Weck mich um 7 mit Highway to Hell", "07:00", json!("Highway to Hell")), ("Wake me with some music at 8", "08:00", json!("music")),
            ("Wake me at 7 with the lights on", "07:00", Value::Null), ("Set an alarm for 7 pm to play tennis with Max", "19:00", Value::Null), ("Wake me at 7", "07:00", Value::Null),
        ] {
            let args = route_text(said).unwrap_or_else(|| panic!("{said}")).args;
            assert_eq!((args["wake_time"].as_str(), &args["playlist_name"]), (Some(at), &music), "{said}");
        }
        let m = route_text("download this video as mp3 from 1:20 to 2:05").unwrap();
        assert_eq!((m.args["format"].as_str(), m.args["start_time"].as_str()), (Some("mp3"), Some("1:20")));
        assert_eq!(route_text("do some deep research on solid state batteries").unwrap().args["depth"], "deep");
        let p = route_text("create a project called StarkNet in rust on my second monitor").unwrap();
        assert_eq!((p.args["template_type"].as_str(), p.args["target_monitor"].as_str()), (Some("Rust_Binary"), Some("2")));
        assert_eq!(p.args["project_name"], "StarkNet");
        assert_eq!(route_text("wake me at 6:30 with playlist JaysRock").unwrap().args["playlist_name"], "JaysRock");
        assert_eq!(tool("why did my minecraft crash"), Some("diagnose_minecraft_or_server"));
        assert_eq!(tool("send this to my phone"), Some("beam_to_device"));
        assert_eq!(tool("calculate the orbit period in python"), Some("run_sandbox_calculation_or_script"));
        assert_eq!(tool("stress test my plan"), Some("stress_test_idea_or_code"));
        assert_eq!(tool("what's the weather"), None);
        // Statements are not commands.
        assert_eq!(tool("why is minecraft so popular"), None);
        assert_eq!(tool("my alarm didn't go off at 7"), None);
        assert_eq!(tool("I'm starting a new project at school"), None);
        assert_eq!(tool("research shows that coffee is healthy"), None);
        assert_eq!(tool("I have a stress test at the doctor"), None);
        assert_eq!(tool("I'm learning to plot graphs in python"), None);
        assert_eq!(tool("new rust project called Forge"), Some("spawn_coding_project"));
        for new in ["make me a small python project", "open a new minecraft modpack project", "erstelle ein neues Projekt namens Forge", "set up a web app called Notes", "scaffold a rust project", "start a new project", "create project Forge", "JAI, build a modpack", "create a new fabric modpack", "make me a react web app", "create a new game project"] {
            assert_eq!(tool(new), Some("spawn_coding_project"), "{new}");
        }
        for other in ["start the projector", "make a note that the project meeting moved to Friday", "build my project", "start project zomboid", "make a note about the project", "open the project folder"] {
            assert_ne!(tool(other), Some("spawn_coding_project"), "{other}");
        }
        let server = |t: &str| route_text(t).map(|r| (r.args["action"].as_str().unwrap_or("").to_string(), r.args["log_path_or_command"].as_str().unwrap_or("").to_string()));
        for (said, action, rest) in [
            ("run the command say restarting soon on my minecraft server", "rcon", "say restarting soon"),
            ("Run command time set day on the Minecraft server.", "rcon", "time set day"),
            ("on my minecraft server run the command say Hi", "rcon", "say Hi"),
            ("run the command say hello to minecraft", "rcon", "say hello to minecraft"),
            ("status of the minecraft server play.example.net", "status", "play.example.net"),
            ("Is my Minecraft server mc.example.net running?", "status", "mc.example.net"),
            ("who's on the minecraft server 10.0.0.5:25566?", "status", "10.0.0.5:25566"),
            ("who is on my minecraft server", "status", ""),
            ("status of my minecraft 1.21 server", "status", ""),
            ("Läuft mein Minecraft Server?", "status", ""),
            ("Warum läuft mein Minecraft nicht, es stürzt immer ab", "diagnose", ""),
            ("run the command say server offline in 5 minutes on my minecraft server", "rcon", "say server offline in 5 minutes"),
        ] {
            assert_eq!(server(said), Some((action.to_string(), rest.to_string())), "{said}");
        }
        // A plain "research X" is left to the HUD board; the dossier is asked for by name.
        assert_eq!(tool("research solid state batteries"), None);
        assert!(matches!(crate::intents::parse("research solid state batteries"), Some(crate::intents::Intent::Tool { name: "hud_board", .. })));
        assert_eq!(tool("do some deep research on solid state batteries"), Some("start_background_research"));
        assert_eq!(tool("background research on solid state batteries"), Some("start_background_research"));
        assert_eq!(tool("research solid state batteries for two hours"), Some("manage_deep_research"));
        let deep = route_text("Research solid-state batteries for 3 hours, focus on cost and safety").expect("deep research route");
        assert_eq!(deep.args["topic"], "solid-state batteries");
        assert_eq!(deep.args["duration_minutes"], 180);
        assert_eq!(deep.args["focus_areas"], json!(["cost", "safety"]));
        assert_eq!(tool("who is on my minecraft server"), Some("diagnose_minecraft_or_server"));
        assert_eq!(bar(0.5, 10), "█████░░░░░ 50 %");
        for (t, _) in TOOL_NODES {
            assert!(tool_definitions().iter().any(|d| d["function"]["name"] == *t), "{t} has no schema");
        }
    }
}
