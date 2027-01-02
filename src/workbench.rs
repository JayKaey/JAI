//! The workbench: ten everyday systems on top of the field systems, each a tool of its own
//! with deterministic voice routes in English and German and a row in the Feature Lab.
//!
//! * `manage_flashcards` — spaced-repetition flashcards (`flashcards`);
//! * `lookup_formula` — the maths / physics / chemistry formula sheet (`formula_sheet`);
//! * `chemistry_helper` — molar masses and mole / gram conversion (`chem_helper`);
//! * `show_app_shortcuts` — shortcut sheets for the program in front (`shortcut_overlay`);
//! * `screen_time_report` — screen time and the break coach (`screen_time`);
//! * `suggest_routine` — routines learned from what Sir asks for (`routine_learner`);
//! * `thermal_advisor` — an hour of temperatures, a verdict, a fan curve (`thermal_advisor`);
//! * `clipboard_history` — the last copies, in memory only (`clipboard_history`);
//! * `tile_windows` — program windows arranged on a monitor (`window_tiler`);
//! * `suggest_commands` — the console's predictive completion (`command_palette`).
//!
//! This hub owns their shared state, the tool list, the dispatcher, the voice routes and the
//! four quiet background samplers (foreground program, temperatures, clipboard, routines).

use crate::features::{spoken, str_arg};
use crate::integration_router::{Mode, Route};
use crate::tools::{ToolContext, ToolOutcome};
use crate::pattern::{re, Regex};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

/// Shared state of the workbench (cheap to clone).
#[derive(Clone)]
pub struct Workbench {
    pub cards: crate::flashcards::Deck,
    pub screen: crate::screen_time::Tracker,
    pub routines: crate::routine_learner::Routines,
    pub thermals: crate::thermal_advisor::History,
    pub clips: crate::clipboard_history::Ring,
}

impl Workbench {
    pub fn open(db: &Path) -> Self {
        let warn = |what: &str, e: String| tracing::warn!("[WORKBENCH] {what} cannot be persisted ({e}); it lasts for this session only.");
        Self {
            cards: crate::flashcards::Deck::open(db).unwrap_or_else(|e| {
                warn("Flashcards", e);
                crate::flashcards::Deck::in_memory()
            }),
            screen: crate::screen_time::Tracker::open(db).unwrap_or_else(|e| {
                warn("Screen time", e);
                crate::screen_time::Tracker::in_memory()
            }),
            routines: crate::routine_learner::Routines::open(db).unwrap_or_else(|e| {
                warn("Routines", e);
                crate::routine_learner::Routines::in_memory()
            }),
            thermals: crate::thermal_advisor::History::default(),
            clips: crate::clipboard_history::Ring::default(),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            cards: crate::flashcards::Deck::in_memory(),
            screen: crate::screen_time::Tracker::in_memory(),
            routines: crate::routine_learner::Routines::in_memory(),
            thermals: crate::thermal_advisor::History::default(),
            clips: crate::clipboard_history::Ring::default(),
        }
    }

    /// The four samplers: the program in front (15 s), the temperatures (10 s), the clipboard
    /// (when it changes) and the routine offers (every five minutes). All of them only read.
    pub fn start_background(&self, tools: &ToolContext) {
        let (bench, monitor) = (self.clone(), tools.monitor.clone());
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(crate::thermal_advisor::SAMPLE_SECS));
            loop {
                tick.tick().await;
                let t = monitor.latest();
                bench.thermals.push(crate::thermal_advisor::Sample {
                    cpu_temp: t.cpu_temp_c,
                    cpu_load: t.cpu_usage_pct,
                    gpu_temp: t.gpu.as_ref().and_then(|g| g.temperature_c),
                    gpu_load: t.gpu.as_ref().and_then(|g| g.utilization_pct),
                });
            }
        });
        let bench = self.clone();
        tokio::spawn(async move {
            bench.screen.restore_coach();
            let mut tick = tokio::time::interval(Duration::from_secs(crate::screen_time::SAMPLE_SECS));
            loop {
                tick.tick().await;
                let Some(process) = crate::platform::foreground_process() else { continue };
                let idle = crate::platform::idle_seconds().unwrap_or(0);
                let day = chrono::Local::now().format("%Y-%m-%d").to_string();
                let fullscreen = crate::platform::foreground_is_fullscreen();
                // (Never over a game, a call or a full-screen film or presentation.)
                if let Some(stretch) = bench.screen.sample(&day, &process, idle, fullscreen || crate::discord_bot::in_call()) {
                    crate::proactive_butler::show(&break_card(stretch));
                    if bench.screen.speaks() {
                        crate::announcements::say(crate::screen_time::break_line(stretch));
                    }
                }
                // His limits count what is in front while he is there (a full-screen game played
                // with a pad leaves the mouse still), and are said in a game too.
                crate::screen_time::keep_shut();
                if idle < crate::screen_time::AWAY_AFTER_SECS || fullscreen {
                    let title = crate::platform::foreground_title().unwrap_or_default();
                    for line in crate::screen_time::count_limits(&day, &process, &title) {
                        crate::announcements::say(line);
                    }
                }
            }
        });
        let bench = self.clone();
        tokio::spawn(async move {
            // (`None`: what the clipboard holds is not his to keep. It was there before he was, or
            // was copied while the history was paused.)
            let mut seen = None;
            let mut tick = tokio::time::interval(Duration::from_millis(1200));
            loop {
                tick.tick().await;
                if bench.clips.paused() {
                    seen = None;
                    continue;
                }
                let now = copy_stamp().await;
                let new = seen.as_ref().is_some_and(|before| *before != now);
                #[cfg(windows)]
                let text = if new { crate::clipboard::read().await.ok() } else { None };
                #[cfg(not(windows))]
                let text = new.then_some(&now);
                if let Some(text) = text {
                    bench.clips.note(&text);
                }
                seen = Some(now);
            }
        });
        let bench = self.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(300));
            loop {
                tick.tick().await;
                // Never over a game or a film, and not while Sir is not there to see it.
                if crate::platform::foreground_is_fullscreen() || crate::platform::idle_seconds().unwrap_or(0) > 300 {
                    continue;
                }
                if let Some(habit) = bench.routines.offer(chrono::Local::now().naive_local()) {
                    crate::proactive_butler::show(&routine_card(&habit));
                }
            }
        });
    }

    /// A line for the live context while a flashcard quiz runs.
    pub fn live_context(&self) -> Option<String> {
        let card = self.cards.get(self.cards.asking()?)?;
        Some(format!("Flashcard quiz running (card: \"{}\"). Sir's answer goes to manage_flashcards with action answer.", card.front))
    }
}

/// The break coach's card: silent, with one button that turns the coach off.
/// What tells a new copy from the last one: Windows' clipboard sequence number; elsewhere the
/// text itself (KDE's Klipper keeps no number).
async fn copy_stamp() -> String {
    #[cfg(windows)]
    return crate::win32::clipboard_sequence().to_string();
    #[cfg(not(windows))]
    crate::clipboard::read().await.unwrap_or_default()
}

pub fn break_card(stretch_secs: u64) -> crate::proactive_butler::Card {
    crate::proactive_butler::Card {
        title: "BREAK COACH".to_string(),
        body: format!("{} at the screen without a break, Sir. Five minutes away would do you good.", crate::screen_time::span(stretch_secs)),
        fixes: vec![crate::proactive_butler::Fix { label: "COACH OFF".to_string(), tool: "screen_time_report", args: json!({ "action": "coach_off" }) }],
        spoken: None,
    }
}

/// A routine's offer: one button that carries it out.
pub fn routine_card(habit: &crate::routine_learner::Habit) -> crate::proactive_butler::Card {
    crate::proactive_butler::Card {
        title: "ROUTINE".to_string(),
        body: format!("Around {} you usually {}, Sir ({} days running).", crate::routine_learner::clock(habit.usual_minute), habit.label, habit.days),
        fixes: vec![crate::proactive_butler::Fix { label: "DO IT".to_string(), tool: "suggest_routine", args: json!({ "action": "run" }) }],
        spoken: None,
    }
}

// --------------------------------------------------------------------------- tools ----

/// Every workbench tool.
pub const TOOLS: &[&str] = &["manage_flashcards", "lookup_formula", "chemistry_helper", "show_app_shortcuts", "screen_time_report", "suggest_routine", "thermal_advisor", "clipboard_history", "tile_windows", "suggest_commands"];

pub fn is_tool(name: &str) -> bool {
    TOOLS.contains(&name)
}

/// The tool name as `'static` (routes and fast-path intents need one).
pub fn static_name(name: &str) -> Option<&'static str> {
    TOOLS.iter().copied().find(|t| *t == name)
}

pub fn tool_definitions() -> Vec<Value> {
    vec![
        crate::flashcards::tool_definition(),
        crate::formula_sheet::tool_definition(),
        crate::chem_helper::tool_definition(),
        crate::shortcut_overlay::tool_definition(),
        crate::screen_time::tool_definition(),
        crate::routine_learner::tool_definition(),
        crate::thermal_advisor::tool_definition(),
        crate::clipboard_history::tool_definition(),
        crate::window_tiler::tool_definition(),
        json!({"type": "function", "function": {
            "name": "suggest_commands",
            "description": "Commands JAI understands that begin with or contain the given words (the text console's predictive completion): 'what can I say that starts with open'.",
            "parameters": {"type": "object", "properties": {"prefix": {"type": "string", "description": "The first words or letters of a command."}}, "required": ["prefix"]}
        }}),
    ]
}

/// A routine's action as a tool call of its own. Boxed: this hub is itself reached through
/// `ToolContext::execute`, whose future would otherwise have to contain itself.
fn carry_out(tools: ToolContext, tool: String, args: Value) -> std::pin::Pin<Box<dyn std::future::Future<Output = ToolOutcome> + Send>> {
    Box::pin(async move { tools.execute(&tool, &args).await })
}

pub async fn run_tool(tools: &ToolContext, name: &str, args: &Value) -> Result<String, String> {
    let bench = &tools.stark.features.bench;
    tools.stark.pulse(&["brain", "context"], false);
    match name {
        "manage_flashcards" if args["action"] == "from_screenshot" => {
            let path = match str_arg(args, &["path"]) {
                Some(p) => std::path::PathBuf::from(p),
                None => tokio::task::spawn_blocking(crate::image_viewer::latest_screenshot).await.ok().flatten().ok_or("I can't find a screenshot on this PC, Sir.")?,
            };
            let text = crate::screen::ocr_file(&path).await?;
            let mut import = args.clone();
            import["action"] = json!("import");
            import["text"] = json!(text);
            bench.cards.tool(tools, &import)
        }
        "manage_flashcards" if args["action"] == "make" => {
            if crate::platform::hands_off() {
                return Ok("A test makes no cards, Sir.".into());
            }
            let (deck, from, cards) = crate::card_maker::make(tools, args).await?;
            let at = chrono::Utc::now().timestamp();
            for (front, back) in &cards {
                bench.cards.add(&deck, front, back, at)?;
            }
            let all: Vec<String> = cards.iter().map(|(front, back)| format!("{front}\n    {back}")).collect();
            crate::kit::show_text("flashcards_made", &format!("FLASHCARDS // {}", deck.to_uppercase()), &format!("{}\n\nFrom {from}", all.join("\n\n")), [480.0, 560.0]);
            tools.focus.note_offer(crate::focus::PendingOffer { tool: "manage_flashcards".into(), args: json!({ "action": "quiz", "deck": deck }), terminate: None });
            Ok(crate::features::spoken(&format!("{} cards added to {deck}, from {from}.\n{}", cards.len(), all.join("\n")), &format!("{} cards on {deck}, Sir, out of {from}. Shall I quiz you?", crate::kit_notes::capitalised(&crate::hud_board::number_words(cards.len())))))
        }
        "manage_flashcards" => bench.cards.tool(tools, args),
        "lookup_formula" => {
            let said = crate::formula_sheet::run_tool(args)?;
            show(tools, "formula_sheet", "Formula sheet", &said, 620.0, 360.0);
            Ok(said)
        }
        "chemistry_helper" => crate::chem_helper::run_tool(args),
        "show_app_shortcuts" => {
            #[cfg(windows)]
            let front = crate::win32::user_window().map(|w| (w.process, w.title));
            #[cfg(not(windows))]
            let front = crate::winctl::kde_front().map(|w| (w.program(), w.title));
            let said = crate::shortcut_overlay::run_tool(args, front)?;
            show(tools, "shortcut_overlay", "Shortcuts", &said, 620.0, 520.0);
            Ok(said)
        }
        "screen_time_report" => {
            let said = bench.screen.tool(args)?;
            if !matches!(str_arg(args, &["action"]).unwrap_or("today"), "coach_on" | "coach_off") {
                show(tools, "screen_time", "Screen time", &said, 560.0, 380.0);
            }
            Ok(said)
        }
        "suggest_routine" => {
            let now = chrono::Local::now().naive_local();
            if str_arg(args, &["action"]).is_some_and(|a| matches!(a.to_lowercase().as_str(), "run" | "do" | "go")) {
                let habit = crate::routine_learner::habits_now(&bench.routines.events(), now).into_iter().next().ok_or("There's nothing you usually do at this hour, Sir.")?;
                let outcome = carry_out(tools.clone(), habit.tool.clone(), habit.args.clone()).await;
                return if outcome.success { Ok(outcome.output) } else { Err(outcome.output) };
            }
            bench.routines.tool(args, now)
        }
        "thermal_advisor" => {
            let said = bench.thermals.tool(args)?;
            show(tools, "thermal_advisor", "Thermal advisor", &said, 640.0, 360.0);
            Ok(said)
        }
        "clipboard_history" => {
            let (said, restore) = bench.clips.tool(args)?;
            match restore {
                Some(text) => {
                    crate::clipboard::write(&text).await?;
                    if args["paste"] == true {
                        return crate::kit_typing::keys(tools, &json!({ "keys": "paste" })).await;
                    }
                }
                None if !matches!(str_arg(args, &["action"]).unwrap_or("list"), "clear" | "pause" | "resume") => show(tools, "clipboard_history", "Clipboard history", &said, 620.0, 460.0),
                None => {}
            }
            Ok(said)
        }
        "tile_windows" => crate::window_tiler::run_tool(args).await,
        "suggest_commands" => {
            let prefix = str_arg(args, &["prefix", "text", "query"]).ok_or("Which words should they begin with, Sir?")?;
            let found = crate::command_palette::complete(prefix, &[], 8);
            if found.is_empty() {
                return Ok(spoken(format!("No command begins with '{prefix}'."), format!("I know no command that begins with {prefix}, Sir.")));
            }
            Ok(spoken(found.join("\n"), format!("For instance: {}.", found.iter().take(3).cloned().collect::<Vec<_>>().join("; "))))
        }
        other => Err(format!("Unknown workbench tool '{other}'.")),
    }
}

/// The display part of a tool result as a block on the board (the spoken line is not shown).
fn show(tools: &ToolContext, id: &str, title: &str, said: &str, width: f32, height: f32) {
    let display = said.split("\nSpoken:").next().unwrap_or(said).trim();
    // Each line its own paragraph, so the block keeps the table's rows.
    let markdown = display.lines().map(|l| if l.trim().is_empty() { String::new() } else { format!("`{}`", l.replace('`', "'")) }).collect::<Vec<_>>().join("\n\n");
    crate::features::show_window(tools, id, title, &markdown, width, height);
}

// ------------------------------------------------------------------------- voice routes ----

fn verbatim(tool: &'static str, args: Value) -> Option<Route> {
    Some(Route { tool, args, mode: Mode::Verbatim })
}

/// "How long was I on the PC yesterday?", "which program did I use most this week?", "how long did I
/// use Discord on Monday?", "wie lange war ich gestern am PC?": days that are over, too.
fn screen_past(s: &str) -> Option<Value> {
    static AT: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^(?:how (?:long|much)(?: time)? (?:was i|have i been|did i (?:spend|sit|work))(?: sitting| working)? (?:at|on|in front of) (?:the|my) (?:screen|pc|computer|desk)|(?:show me |show |whats |what's |what is |what was )?(?:my )?screen ?time|(?:meine )?bildschirmzeit|(?:what|which (?:programs?|apps?)) (?:did|have) i (?:use|used)(?P<most>(?: the)? most)?)$")
    });
    static GERMAN: LazyLock<Regex> = LazyLock::new(|| {
        re(r"^wie (?:lange|viel) (?:war|saß|habe) ich (?P<when>.+?) (?:am|vor dem) (?:pc|rechner|computer|bildschirm)(?: (?:gesessen|verbracht))?$|^welches programm habe ich (?P<when2>.+?) am (?:meisten|längsten) (?:benutzt|verwendet)$|^wie lange habe ich (?P<when3>(?:gestern|vorgestern|heute|(?:diese|letzte|diesen|letzten|am) \S+)) (?P<app>.+?) (?:benutzt|verwendet|offen gehabt)$")
    });
    static WITH: LazyLock<Regex> = LazyLock::new(|| re(r"^how (?:long|much)(?: time)? (?:(?:did|have) i (?:use[d]?|spen[dt](?: (?:on|in|with))?|been (?:on|in|using))|was i (?:on|in|using)) (?P<app>.+)$"));
    if let Some(c) = GERMAN.captures(s) {
        let when = c.name("when").or(c.name("when2")).or(c.name("when3"))?.as_str();
        let mut args = json!({ "action": "past", "when": when });
        if c.name("when2").is_some() {
            args["most"] = true.into();
        }
        if let Some(app) = c.name("app") {
            args["app"] = app.as_str().into();
        }
        return Some(args);
    }
    let (rest, when) = crate::music_memory::with_time(s).unwrap_or_else(|| (s.to_string(), "today".to_string()));
    if let Some(c) = AT.captures(&rest) {
        let mut args = json!({ "action": "past", "when": when });
        if c.name("most").is_some() {
            args["most"] = true.into();
        }
        return Some(args);
    }
    // (Only of a program: "how long did I spend on my homework" is another question.)
    let app = WITH.captures(&rest)?["app"].to_string();
    (crate::apps::find_spec(&app).is_some() || crate::appindex::is_known(&app)).then(|| json!({ "action": "past", "when": when, "app": app }))
}

/// The sentence without the wake word, courtesies and closing punctuation, lower case.
fn core(text: &str) -> String {
    let lower = text.trim().to_lowercase();
    let mut s = lower.trim_end_matches(['?', '.', '!', ',']).trim();
    for lead in ["hey jai", "jai", ",", "please", "bitte", "can you", "could you", "kannst du", "would you", "ok", "okay"] {
        s = s.trim_start_matches(lead).trim_start_matches([',', ' ']);
    }
    s.trim_end_matches(" please").trim_end_matches(" bitte").trim_end_matches([',', ' ']).to_string()
}

static CARD_ADD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:add|create|make|new|neue|erstelle|füge)\s+(?:a\s+|an\s+|eine\s+)?(?:new\s+|neue\s+)?(?:flash\s?card|karteikarte|card)(?:\s+hinzu)?(?:\s+(?:to|in|for|zu|für)\s+(?:my\s+|the\s+|meinem\s+|dem\s+)?(.+?)(?:\s+deck|\s+stapel)?)?\s*[:,]\s*(.+?)\s+(?:means|is|equals|are|bedeutet|ist|heißt|sind)\s+(.+)$"));
/// "Make flashcards from my latest screenshot (for Spanish)", "mach Karteikarten aus meinem letzten Screenshot".
static CARD_SHOT: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:make|create|turn|build)\s+(?:me\s+)?(?:some\s+)?(?:flash\s?cards|cards)\s+(?:from|out of|of)\s+(?:my|the|this)\s+(?:latest\s+|last\s+|newest\s+)?screenshot(?:\s+(?:for|in|into|to)\s+(?:my\s+|the\s+)?(.+?)(?:\s+deck)?)?$|^(?:mach|erstelle)\s+(?:mir\s+)?karteikarten\s+(?:aus|von)\s+(?:meinem|dem)\s+(?:letzten\s+|neuesten\s+)?screenshot$"));
static CARD_QUIZ: LazyLock<Regex> =LazyLock::new(|| re(r"^(?:quiz me on|test me on|study|learn|review|start|lets do|let's do|do)\s+(?:my\s+|the\s+|some\s+)?(?:(.+?)\s+)?(?:flash\s?cards|cards|karteikarten)(?:\s+quiz)?$|^(?:flash\s?card|karteikarten)\s?(?:quiz|abfrage|time)$|^(?:frag|frage)\s+mich\s+(?:meine\s+|die\s+)?karteikarten\s+ab$|^karteikarten\s+(?:lernen|abfragen|üben)$"));
static CARD_DUE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many|which|what)\s+(?:flash\s?cards|cards)\s+(?:are|is)\s+due(?:\s+today)?$|^(?:wie viele|welche)\s+karteikarten\s+sind\s+(?:heute\s+)?fällig$|^(?:flash\s?card|karteikarten)\s?(?:stats|status|statistik)$"));
static CARD_ANSWER: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:the answer is|answer is|answer|my answer is|its|it's|it is|that is|that's|thats|die antwort ist|antwort|das ist|es ist)\s*[:,]?\s+(.+)$"));
static FORMULA: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:(?:what is|what's|whats|show me|show|give me|tell me|whats|remind me of)\s+)?(?:the\s+)?(?:formula|equation)\s+(?:for|of|to calculate)\s+(?:the\s+)?(.+)$|^(?:show me|show|give me|what is|what's)\s+(?:the\s+)?(.+?)\s+(?:formula|equation)$|^(?:wie lautet|zeig mir|zeig|nenn mir|was ist)\s+(?:die\s+)?(?:formel|gleichung)\s+(?:für|der|von|zur)\s+(?:die\s+|den\s+|das\s+|der\s+)?(.+)$|^(?:die\s+)?(?:formel|gleichung)\s+(?:für|der|von)\s+(?:die\s+|den\s+|das\s+|der\s+)?(.+)$"));
static MOLAR: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what is|what's|whats|calculate|give me|tell me|was ist|wie groß ist|berechne)?\s*(?:the\s+|die\s+)?(?:molar mass|molecular weight|molecular mass|molare masse|molmasse)\s+(?:of|von|für)\s+(.+)$"));
static MOLES: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many|wie viel|wie viele)\s+(?:moles?|mol)\s+(?:are\s+in|is\s+in|sind\s+in|ist\s+in|are|is|in|sind|ist)\s+(\d+(?:[.,]\d+)?)\s*(?:grams?|g|gramm)\s+(?:of\s+)?(.+)$"));
static GRAMS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how many|wie viel|wie viele)\s+(?:grams?|gramm)\s+(?:are\s+in|is\s+in|sind\s+in|ist\s+in|are|is|in|sind|ist|do|weigh)\s+(\d+(?:[.,]\d+)?)\s*(?:moles?|mol)\s+(?:of\s+)?(.+?)(?:\s+weigh)?$"));
static COMPOSITION: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what is|what's|whats|show me|was ist)?\s*(?:the\s+|die\s+)?(?:mass\s+)?(?:composition|zusammensetzung)\s+(?:of|von)\s+(.+)$"));
static SHORTCUT_SHEET: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:show me|show|open|list|give me|zeig mir|zeig)?\s*(?:the\s+|all\s+|die\s+)?(?:keyboard\s+)?(?:shortcuts|shortcut sheet|hotkeys|cheat sheet|tastenkürzel|tastenkombinationen)(?:\s+(?:for|in|of|für)\s+(.+))?$"));
static SHORTCUT_FIND: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what is|what's|whats|which is|tell me|was ist|wie ist|wie lautet)?\s*(?:the\s+|a\s+|der\s+|die\s+|das\s+)?(?:keyboard\s+)?(?:shortcut|hotkey|key combination|tastenkürzel|tastenkombination)\s+(?:for|to|für|zum|zu)\s+(.+?)(?:\s+(?:in|on)\s+(.+))?$"));
static SCREEN_STRETCH: LazyLock<Regex> = LazyLock::new(|| re(r"^how long (?:have i been|am i) (?:sitting )?(?:at|on|in front of) (?:the|my|this) (?:screen|pc|computer|desk)(?: (?:today|now|already))?$|^how long (?:since|without) (?:my last|a) break$|^wie lange (?:sitze|bin) ich (?:schon |jetzt )*(?:am|vor dem) (?:bildschirm|pc|computer|rechner)$|^wann war meine letzte pause$"));
static SCREEN_TODAY: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what|which programs|which apps) (?:did|have) i (?:use|used|been using) today$|^(?:show me |show |whats |what's |what is )?(?:my )?screen ?time(?: today| for today)?$|^(?:meine )?bildschirmzeit(?: heute)?$|^was habe ich heute (?:benutzt|verwendet|gemacht am pc)$"));
static SCREEN_WEEK: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:show me |show |whats |what's |what is )?(?:my )?screen ?time (?:this|for the|of the) week$|^(?:meine )?bildschirmzeit (?:diese|der) woche$"));
static COACH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:turn|switch|schalte?)?\s*(on|off|an|aus|ein)?\s*(?:the\s+|den\s+)?(?:break|pausen)[ -]?coach(?:\s+(on|off|an|aus|ein))?$"));
/// "Remind me to take breaks" (said aloud from then on), "stop the break reminders".
static BREAKS_ON: LazyLock<Regex> = LazyLock::new(|| re(r"^remind me to (?:take|have) (?:regular |more |some )?(?:breaks|brakes)$|^(?:turn|switch) on (?:the )?(?:break|brake) reminders$|^(?:start|enable) (?:the )?(?:break|brake) reminders$|^(?:break|brake) reminders on$|^erinnere? mich (?:regelmäßig )?an (?:die )?pausen$|^erinnere? mich(?:,)? pausen zu machen$|^(?:schalte? |mach )?(?:die )?pausenerinnerung(?:en)? an$"));
static BREAKS_OFF: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop|disable|cancel) (?:the |my )?(?:break|brake) reminders$|^(?:turn|switch) off (?:the )?(?:break|brake) reminders$|^(?:break|brake) reminders off$|^no more (?:break|brake) reminders$|^(?:stop|quit) reminding me to take (?:breaks|brakes)$|^keine pausenerinnerung(?:en)? mehr$|^(?:schalte? |mach )?(?:die )?pausenerinnerung(?:en)? aus$|^hör auf(?:,)? mich an (?:die )?pausen zu erinnern$"));
/// "Warn me after two hours of Fortnite", "limit YouTube to an hour a day", "sag mir nach zwei
/// Stunden Fortnite Bescheid", "begrenze YouTube auf eine Stunde am Tag".
static LIMIT_AFTER: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:warn|tell|remind|notify) me after (?P<span>.+?) (?:of|on|in) (?P<app>.+?)(?: a day| per day| each day| every day| today)?$"));
static LIMIT_TO: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:limit|begrenz|begrenze) (?P<app>.+?) (?:to|auf) (?P<span>.+?)(?: a day| per day| each day| every day| daily| am tag| pro tag| täglich)?$"));
static LIMIT_NACH: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:sag|sage) mir nach (?P<rest>.+) bescheid$|^(?:warn|warne) mich nach (?P<rest2>.+)$"));
static LIMITS_LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what|which) limits (?:do i have|have i got|have i set|are set|are there)$|^(?:show|list)(?: me)? (?:my |the )?(?:app )?limits$|^my limits$|^welche limits (?:habe ich|hab ich|gibt es)$|^(?:zeig|zeige)(?: mir)? (?:meine |die )?limits$"));
static LIMIT_REMOVE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:remove|delete|drop|clear|cancel|lift) (?:the |my )?(.+?) limit$|^(?:remove|delete|drop|clear|cancel|lift) (?:the |my )?limit (?:on|for) (.+)$|^(?:lösch|lösche|entferne|entfern) (?:das |mein )?(.+?)[ -]limit$|^(?:lösch|lösche|entferne|entfern) (?:das |mein )?limit (?:für|von|auf) (.+)$"));

/// How long a day and on what, as a limit is said.
fn limit_of(s: &str) -> Option<(i64, String)> {
    if let Some(c) = LIMIT_AFTER.captures(s).or_else(|| LIMIT_TO.captures(s)) {
        return Some((crate::later::span_secs(&c["span"])?, c["app"].to_string()));
    }
    // German says the time first and the program after it: "nach zwei Stunden Fortnite".
    let c = LIMIT_NACH.captures(s)?;
    let words: Vec<&str> = c.name("rest").or(c.name("rest2"))?.as_str().split_whitespace().collect();
    (1..words.len()).rev().find_map(|k| Some((crate::later::span_secs(&words[..k].join(" "))?, words[k..].join(" "))))
}

/// Words of the lower-case phrase as they were written in `text` ("youtube" is "YouTube").
fn as_written(text: &str, words: &str) -> String {
    // (Whisper writes the game as the fortnight it sounds like.)
    if words == "fortnight" {
        return "Fortnite".to_string();
    }
    let lower = text.to_lowercase();
    lower.find(words).filter(|_| lower.len() == text.len()).and_then(|at| text.get(at..at + words.len())).unwrap_or(words).to_string()
}
static ROUTINE_NOW: LazyLock<Regex> = LazyLock::new(|| re(r"^what do i (?:usually|normally|typically) do (?:now|at this time|around now|at this hour|about now)$|^(?:whats|what's|what is) my (?:usual )?routine(?: now| right now)?$|^was mache ich (?:normalerweise|sonst|gewöhnlich|üblicherweise)(?: immer)? (?:jetzt|um diese zeit|um die zeit)$"));
static ROUTINE_LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:show me|show|list|what are|zeig mir|zeig)\s+(?:all\s+)?(?:my|meine)\s+(?:routines|habits|routinen|gewohnheiten)$|^(?:my routines|meine routinen)$"));
static ROUTINE_RUN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:do|run|start)\s+(?:my|the)\s+(?:usual|usual thing|routine)$|^the usual$|^(?:das übliche|wie immer|mach das übliche)$"));
static ROUTINE_FORGET: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:forget|reset|clear|vergiss)\s+(?:all\s+)?(?:my|meine)\s+(?:routines|habits|routinen|gewohnheiten)$"));
static THERMAL: LazyLock<Regex> = LazyLock::new(|| re(r"^how are (?:my|the) (?:temperatures|temps|thermals)$|^(?:is|are) (?:my|the) (?:pc|computer|system|cpu|gpu|graphics card)(?: and (?:cpu|gpu))? (?:running |getting |too )*(?:hot|warm|overheating)$|^(?:show me |show |give me )?(?:the |a |my )?(?:thermal|temperature) (?:report|advisor|advice|check|status)$|^(?:check|show)(?: me)? (?:my|the) (?:temperatures|temps|thermals)$|^thermals$|^wie sind (?:meine|die) temperaturen$|^(?:wird|ist|läuft) mein (?:pc|rechner|computer)(?: zu)? (?:heiß|warm)$|^temperatur(?:en)?(?: ?bericht| ?check)$"));
static FAN_CURVE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:give me |show me |what |which |suggest |recommend )?(?:a |the |my )?(?:good |better )?fan curve(?: advice| should i use| do you recommend| for my (?:pc|gpu|cpu))?$|^(?:fan curve|lüfterkurve)(?: advice| empfehlung| vorschlag)?$|^(?:welche|was für eine) lüfterkurve(?: empfiehlst du| soll ich nehmen)?$"));
static CLIP_LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:show me|show|open|list|zeig mir|zeig)?\s*(?:my\s+|the\s+|meinen\s+|den\s+)?(?:clipboard history|clipboard verlauf|zwischenablage[- ]?verlauf|copy history)$|^what did i copy(?: before| earlier| before that| last)?$|^was habe ich (?:vorher |davor |zuletzt )?kopiert$"));
static CLIP_CONTROL: LazyLock<Regex> = LazyLock::new(|| re(r"^(clear|empty|forget|pause|stop|resume|continue|lösche|leere|pausiere)\s+(?:my\s+|the\s+|den\s+|meinen\s+)?(?:clipboard history|zwischenablage[- ]?verlauf|copy history)$"));
static CLIP_RESTORE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:restore|copy|bring back|put back)\s+(?:the\s+)?(?:(first|second|third|fourth|fifth|1st|2nd|3rd|4th|5th|last|previous|one before)\s+)?(?:clipboard\s+)?(?:entry|copy|thing i copied|clipboard)(?:\s+(?:number\s+)?(\d{1,2}))?(?:\s+again)?$|^copy (?:the\s+)?(?:previous|last) (?:thing|one)(?: again)?$"));
static TILE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:tile|arrange|organi[sz]e|put|place|line up|snap|sort)\s+(?:all\s+)?my\s+(?:open\s+)?(?:windows|apps|programs|programme)(?:\s+(.+))?$|^(?:ordne|kachel|sortiere)\s+meine\s+(?:fenster|programme)(?:\s+(.+))?$|^(?:meine\s+)?fenster\s+(nebeneinander|untereinander|im raster|kacheln)(?:\s+(.+))?$"));
static COMPLETE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what can i say|which commands?|what commands?)\s+(?:that\s+)?(?:starts?|begins?|beginning|starting)\s+with\s+(.+)$|^(?:complete|autocomplete|suggest commands for|commands (?:for|with|starting with))\s+(.+)$|^welche befehle (?:beginnen|fangen) mit\s+(.+?)(?:\s+an)?$"));

/// "Paste the one before", "paste the third thing I copied", "füg das davor ein": an older copy, put in where he writes.
static CLIP_PASTE: LazyLock<Regex> = LazyLock::new(|| {
    re(concat!(
        r"^(?:paste|insert)(?: in)? (?:the )?(?:(first|second|third|fourth|fifth|1st|2nd|3rd|4th|5th|previous|one before)(?: clipboard)?(?: (?:entry|copy|one|text|thing))?|(?:last but one|second[ -]last|second to last|one i copied before|text i copied before|what i (?:had )?copied before)(?: (?:entry|copy|one|text|thing))?)(?: i copied)?(?: (?:that|this|it))?$",
        r"|^füge? (?:das|den text) (?:davor|vorherige|vorletzte|von vorhin) ein$"
    ))
});

/// The 1-based clipboard entry an ordinal means ("second" → 2, "last" → 1, "previous" → 2).
fn ordinal(word: &str) -> usize {
    match word {
        "first" | "1st" | "last" => 1,
        "third" | "3rd" => 3,
        "fourth" | "4th" => 4,
        "fifth" | "5th" => 5,
        // "second", "previous", "the one before".
        _ => 2,
    }
}

/// "on monitor 2", "on the left screen", "auf dem zweiten bildschirm": the monitor named.
fn monitor_in(lower: &str) -> Option<String> {
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let i = words.iter().position(|w| matches!(*w, "monitor" | "screen" | "display" | "bildschirm"))?;
    let near = &words[i.saturating_sub(2)..(i + 2).min(words.len())];
    [("left", "left"), ("linken", "left"), ("right", "right"), ("rechten", "right"), ("primary", "primary"), ("main", "primary"), ("haupt", "primary"), ("first", "1"), ("ersten", "1"), ("second", "2"), ("zweiten", "2"), ("third", "3"), ("dritten", "3"), ("1", "1"), ("2", "2"), ("3", "3")]
        .iter()
        .find(|(word, _)| near.contains(word))
        .map(|(_, value)| value.to_string())
}

/// Deterministic routes for the workbench (asked before the field systems' and the integration
/// routes: "quiz me on my flashcards" is the deck, never an oral exam about flashcards).
pub fn route_text(text: &str) -> Option<Route> {
    let s = core(text);
    if s.is_empty() || s.split_whitespace().count() > 40 {
        return None;
    }
    let group = |c: &regex::Captures<'_>, from: usize| -> Option<String> { (from..c.len()).find_map(|i| c.get(i)).map(|m| m.as_str().trim().to_string()).filter(|g| !g.is_empty()) };

    // ---- A running flashcard quiz hears its answers first ----
    if crate::flashcards::quiz_running() {
        if matches!(s.as_str(), "i dont know" | "i don't know" | "no idea" | "show me the answer" | "show the answer" | "reveal" | "reveal it" | "flip the card" | "flip it" | "keine ahnung" | "weiß ich nicht" | "zeig die antwort" | "zeig mir die antwort" | "auflösen") {
            return verbatim("manage_flashcards", json!({ "action": "reveal" }));
        }
        let shown = crate::flashcards::answer_shown();
        if matches!(s.as_str(), "i got it right" | "i knew it" | "i had it" | "correct" | "right" | "richtig" | "wusste ich" | "hatte ich" | "yes i had it") || shown && crate::intents::is_affirmation(text) {
            return verbatim("manage_flashcards", json!({ "action": "answer", "correct": true }));
        }
        if matches!(s.as_str(), "i got it wrong" | "wrong" | "i didnt know" | "i didn't know" | "falsch" | "wusste ich nicht" | "hatte ich nicht" | "no i didnt" | "no i didn't") || shown && crate::intents::is_negation(text) {
            return verbatim("manage_flashcards", json!({ "action": "answer", "correct": false }));
        }
        if matches!(s.as_str(), "next card" | "skip" | "skip it" | "skip this one" | "next one" | "nächste karte" | "überspringen") {
            return verbatim("manage_flashcards", json!({ "action": "next" }));
        }
        if matches!(s.as_str(), "stop the quiz" | "end the quiz" | "stop quizzing me" | "thats enough" | "that's enough" | "enough for now" | "quiz beenden" | "genug" | "das reicht" | "hör auf mit dem quiz") {
            return verbatim("manage_flashcards", json!({ "action": "stop" }));
        }
        if let Some(c) = CARD_ANSWER.captures(&s) {
            return verbatim("manage_flashcards", json!({ "action": "answer", "answer": c[1].trim() }));
        }
    }

    // ---- Flashcards ----
    // Sir's own capitals for the card ("Mitosis", "ATP") and the deck ("Spanish").
    let as_said = |at: Option<usize>, part: &str| at.and_then(|i| text.get(i..i + part.len())).unwrap_or(part).trim().trim_end_matches(['.', '!']).to_string();
    let original = |part: &str| as_said(text.to_lowercase().find(part), part);
    // "Add a flashcard, the front is mitochondria and the back is powerhouse of the cell".
    static CARD_SIDES: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:add|create|make|new|neue|erstelle|füge)\s+(?:a\s+|an\s+|eine\s+)?(?:new\s+|neue\s+)?(?:flash\s?card|karteikarte|card)(?:\s+hinzu)?(?:\s+(?:to|in|for|zu|für)\s+(?:my\s+|the\s+|meinem\s+|dem\s+)?([^,:]+?)(?:\s+deck|\s+stapel)?)?\s*[:,]?\s*(?:the\s+|die\s+)?(?:front|question|vorderseite|frage)(?:\s+side)?\s*(?:is|ist|:)?\s+(.+?)\s*[,;]?\s+(?:and\s+|und\s+)?(?:the\s+|die\s+)?(?:back|answer|rückseite|antwort)(?:\s+side)?\s*(?:is|ist|:)?\s+(.+)$"));
    // "Add a card to my biology deck, what is osmosis, water moving through a membrane".
    static CARD_QUESTION: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:add|create|make|new|neue|erstelle|füge)\s+(?:a\s+|an\s+|eine\s+)?(?:new\s+|neue\s+)?(?:flash\s?card|karteikarte|card)(?:\s+hinzu)?(?:\s+(?:to|in|for|zu|für)\s+(?:my\s+|the\s+|meinem\s+|dem\s+)?([^,:]+?)(?:\s+deck|\s+stapel)?)?\s*[:,]\s*((?:what|who|when|where|which|why|how|was|wer|wann|wo|wie|warum|welche[rs]?)\b.+?)\s*,\s*(.+)$"));
    if let Some(c) = CARD_SIDES.captures(&s).or_else(|| CARD_QUESTION.captures(&s)).or_else(|| CARD_ADD.captures(&s)) {
        let deck = c.get(1).map(|m| original(m.as_str()));
        return verbatim("manage_flashcards", json!({ "action": "add", "front": original(&c[2]), "back": original(&c[3]), "deck": deck }));
    }
    if let Some(args) = crate::card_maker::command(&s) {
        return verbatim("manage_flashcards", args);
    }
    if let Some(c) = CARD_SHOT.captures(&s) {
        return verbatim("manage_flashcards", json!({ "action": "from_screenshot", "deck": c.get(1).map(|m| original(m.as_str())) }));
    }
    if let Some(c) = CARD_QUIZ.captures(&s) {
        let deck = c.get(1).map(|m| m.as_str().trim()).filter(|d| !matches!(*d, "my" | "the" | "all" | "some"));
        return verbatim("manage_flashcards", json!({ "action": "quiz", "deck": deck }));
    }
    if CARD_DUE.is_match(&s) {
        return verbatim("manage_flashcards", json!({ "action": "due" }));
    }

    // ---- Chemistry (before the formula sheet: "molar mass of" is arithmetic, not a formula) ----
    // (With his own capitals: CoCl2 is a salt, COCl2 a poison gas. It stands last: "composition
    // of CO" begins with a "co" as well.)
    let formula = |part: &str| as_said(text.to_lowercase().rfind(part), part);
    if let Some(c) = MOLES.captures(&s) {
        if crate::chem_helper::formula_from(c[2].trim()).is_some() {
            return verbatim("chemistry_helper", json!({ "action": "moles", "formula": formula(&c[2]), "grams": c[1].replace(',', ".").parse::<f64>().ok() }));
        }
    }
    if let Some(c) = GRAMS.captures(&s) {
        if crate::chem_helper::formula_from(c[2].trim()).is_some() {
            return verbatim("chemistry_helper", json!({ "action": "grams", "formula": formula(&c[2]), "moles": c[1].replace(',', ".").parse::<f64>().ok() }));
        }
    }
    for (pattern, action) in [(&*MOLAR, "molar_mass"), (&*COMPOSITION, "composition")] {
        if let Some(c) = pattern.captures(&s) {
            if crate::chem_helper::formula_from(c[1].trim()).is_some() {
                return verbatim("chemistry_helper", json!({ "action": action, "formula": formula(&c[1]) }));
            }
        }
    }

    // ---- The formula sheet (only for what is on it) ----
    if let Some(c) = FORMULA.captures(&s) {
        if let Some(asked) = group(&c, 1).filter(|q| !crate::formula_sheet::lookup(q, None).is_empty()) {
            return verbatim("lookup_formula", json!({ "query": asked }));
        }
    }

    // ---- Shortcuts ----
    if let Some(c) = SHORTCUT_FIND.captures(&s) {
        let what = c[1].trim().to_string();
        let app = c.get(2).map(|m| m.as_str().trim().to_string());
        // "The shortcut for VS Code" is that program's sheet.
        if app.is_none() && crate::shortcut_overlay::named(&what).is_some() {
            return verbatim("show_app_shortcuts", json!({ "app": what }));
        }
        // Only what the sheets hold, in a program they know ("the shortcut to happiness in
        // life" is a question for the model).
        let sheet = app.as_deref().and_then(crate::shortcut_overlay::named);
        let stranger = app.is_some() && sheet.is_none();
        if !stranger && !crate::shortcut_overlay::find(&what, sheet).is_empty() {
            return verbatim("show_app_shortcuts", json!({ "query": what, "app": app }));
        }
    }
    if let Some(c) = SHORTCUT_SHEET.captures(&s) {
        let app = c.get(1).map(|m| m.as_str().trim()).filter(|a| !matches!(*a, "this app" | "this program" | "this" | "here" | "this window" | "dieses programm" | "hier"));
        return verbatim("show_app_shortcuts", json!({ "app": app }));
    }

    // ---- Screen time and the break coach ----
    if SCREEN_STRETCH.is_match(&s) {
        return verbatim("screen_time_report", json!({ "action": "break" }));
    }
    if SCREEN_WEEK.is_match(&s) {
        return verbatim("screen_time_report", json!({ "action": "week" }));
    }
    if SCREEN_TODAY.is_match(&s) {
        return verbatim("screen_time_report", json!({ "action": "today" }));
    }
    if let Some(args) = screen_past(&s) {
        return verbatim("screen_time_report", args);
    }
    if let Some(c) = COACH.captures(&s) {
        if let Some(word) = c.get(1).or(c.get(2)) {
            let on = matches!(word.as_str(), "on" | "an" | "ein");
            return verbatim("screen_time_report", json!({ "action": if on { "coach_on" } else { "coach_off" } }));
        }
    }
    if BREAKS_ON.is_match(&s) {
        return verbatim("screen_time_report", json!({ "action": "remind" }));
    }
    if BREAKS_OFF.is_match(&s) {
        return verbatim("screen_time_report", json!({ "action": "coach_off" }));
    }
    if let Some(order) = crate::screen_time::block_order(&s) {
        return match order {
            Ok(args) => verbatim("screen_time_report", args),
            Err(ask) => verbatim(crate::missing::TOOL, ask),
        };
    }
    if LIMITS_LIST.is_match(&s) {
        return verbatim("screen_time_report", json!({ "action": "limits" }));
    }
    // ("Limit my gaming to two hours a day": all games together, no program of that name.)
    if crate::kit_games::play_limit(&s).is_some() {
        return None;
    }
    if let Some(c) = LIMIT_REMOVE.captures(&s) {
        return verbatim("screen_time_report", json!({ "action": "unlimit", "app": as_written(text, &group(&c, 1)?) }));
    }
    if let Some((secs, app)) = limit_of(&s) {
        return verbatim("screen_time_report", json!({ "action": "limit", "app": as_written(text, &app), "secs": secs }));
    }

    // ---- Routines ----
    if ROUTINE_NOW.is_match(&s) {
        return verbatim("suggest_routine", json!({ "action": "now" }));
    }
    if ROUTINE_LIST.is_match(&s) {
        return verbatim("suggest_routine", json!({ "action": "list" }));
    }
    if ROUTINE_RUN.is_match(&s) {
        return verbatim("suggest_routine", json!({ "action": "run" }));
    }
    if ROUTINE_FORGET.is_match(&s) {
        return verbatim("suggest_routine", json!({ "action": "forget" }));
    }

    // ---- Thermals ----
    if FAN_CURVE.is_match(&s) {
        return verbatim("thermal_advisor", json!({ "action": "advice" }));
    }
    if THERMAL.is_match(&s) {
        return verbatim("thermal_advisor", json!({ "action": "status" }));
    }

    // ---- Clipboard history ----
    if CLIP_LIST.is_match(&s) {
        return verbatim("clipboard_history", json!({ "action": "list" }));
    }
    if let Some(c) = CLIP_CONTROL.captures(&s) {
        let action = match &c[1] {
            "pause" | "stop" | "pausiere" => "pause",
            "resume" | "continue" => "resume",
            _ => "clear",
        };
        return verbatim("clipboard_history", json!({ "action": action }));
    }
    if let Some(c) = CLIP_PASTE.captures(&s) {
        return verbatim("clipboard_history", json!({ "action": "restore", "index": ordinal(c.get(1).map_or("previous", |m| m.as_str())), "paste": true }));
    }
    if let Some(c) = CLIP_RESTORE.captures(&s) {
        let index = c.get(2).and_then(|m| m.as_str().parse::<usize>().ok()).unwrap_or_else(|| ordinal(c.get(1).map_or("previous", |m| m.as_str())));
        return verbatim("clipboard_history", json!({ "action": "restore", "index": index }));
    }

    // ---- The window tiler ----
    if let Some(c) = TILE.captures(&s) {
        let how = group(&c, 1).unwrap_or_default();
        let layout = crate::window_tiler::parse_layout(&how).map(|l| match l {
            crate::window_tiler::Layout::SideBySide => "side_by_side",
            crate::window_tiler::Layout::Rows => "rows",
            crate::window_tiler::Layout::Grid => "grid",
            crate::window_tiler::Layout::MainAndStack => "main_and_stack",
        });
        return verbatim("tile_windows", json!({ "layout": layout, "monitor": monitor_in(&how) }));
    }

    // ---- The command palette ----
    if let Some(c) = COMPLETE.captures(&s) {
        if let Some(prefix) = group(&c, 1) {
            return verbatim("suggest_commands", json!({ "prefix": prefix }));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(text: &str) -> Option<(&'static str, Value)> {
        route_text(text).map(|r| (r.tool, r.args))
    }

    /// The route for `text` must be `tool` with at least `wanted`'s fields.
    fn expect(text: &str, tool: &str, wanted: Value) {
        let (got_tool, got) = route(text).unwrap_or_else(|| panic!("no route for '{text}'"));
        assert_eq!(got_tool, tool, "{text}: {got}");
        for (key, value) in wanted.as_object().into_iter().flatten() {
            assert_eq!(&got[key], value, "{text}: {key} in {got}");
        }
    }

    #[test]
    fn every_system_answers_in_english() {
        expect("Add a flashcard: Mitosis means cell division into two identical cells", "manage_flashcards", json!({"action": "add", "front": "Mitosis", "back": "cell division into two identical cells"}));
        expect("JAI, new card to my Biology deck: ATP is the energy currency of the cell.", "manage_flashcards", json!({"action": "add", "front": "ATP", "back": "the energy currency of the cell", "deck": "Biology"}));
        expect("add a flashcard, the front is mitochondria and the back is powerhouse of the cell", "manage_flashcards", json!({"action": "add", "front": "mitochondria", "back": "powerhouse of the cell"}));
        expect("new flashcard: front is hund, back is dog", "manage_flashcards", json!({"action": "add", "front": "hund", "back": "dog"}));
        expect("add a flashcard, question what is 2 plus 2, answer 4", "manage_flashcards", json!({"action": "add", "front": "what is 2 plus 2", "back": "4"}));
        expect("add a card to my biology deck, what is osmosis, water moving through a membrane", "manage_flashcards", json!({"action": "add", "front": "what is osmosis", "back": "water moving through a membrane", "deck": "biology"}));
        expect("Quiz me on my flashcards", "manage_flashcards", json!({"action": "quiz"}));
        expect("study my biology flashcards", "manage_flashcards", json!({"action": "quiz", "deck": "biology"}));
        expect("How many flashcards are due?", "manage_flashcards", json!({"action": "due"}));
        expect("Make flashcards from my latest screenshot for Spanish.", "manage_flashcards", json!({"action": "from_screenshot", "deck": "Spanish"}));
        // The whole road, not the workbench alone: the picture viewer must not take the screenshot.
        for (said, road) in [("Make flashcards from my latest screenshot.", "manage_flashcards"), ("Copy the text of this window.", "inspect_screen_or_selection")] {
            assert_eq!(crate::phrasings::route(said).map(|r| r.0).as_deref(), Some(road), "{said}");
        }
        expect("Show me the formula for kinetic energy", "lookup_formula", json!({"query": "kinetic energy"}));
        expect("What is the formula for the pq formula?", "lookup_formula", json!({}));
        expect("What is the molar mass of H2SO4?", "chemistry_helper", json!({"action": "molar_mass", "formula": "H2SO4"}));
        expect("What is the molar mass of CoCl2?", "chemistry_helper", json!({"action": "molar_mass", "formula": "CoCl2"}));
        expect("How many moles are 36 grams of water?", "chemistry_helper", json!({"action": "moles", "formula": "water", "grams": 36.0}));
        expect("how many grams are 2 moles of NaCl", "chemistry_helper", json!({"action": "grams", "moles": 2.0}));
        expect("Show shortcuts for this app", "show_app_shortcuts", json!({"app": null}));
        expect("show me the shortcuts for VS Code", "show_app_shortcuts", json!({"app": "vs code"}));
        expect("What is the shortcut for split screen?", "show_app_shortcuts", json!({"query": "split screen"}));
        expect("what's the shortcut to mute the microphone in discord", "show_app_shortcuts", json!({"query": "mute the microphone", "app": "discord"}));
        expect("How long have I been at the screen?", "screen_time_report", json!({"action": "break"}));
        expect("What did I use today?", "screen_time_report", json!({"action": "today"}));
        expect("How long was I on the PC yesterday?", "screen_time_report", json!({"action": "past", "when": "yesterday"}));
        expect("Screen time last week", "screen_time_report", json!({"action": "past", "when": "last week"}));
        expect("How long was I on the PC in the last ten days?", "screen_time_report", json!({"action": "past", "when": "in the last ten days"}));
        expect("Which program did I use most this week?", "screen_time_report", json!({"action": "past", "when": "this week", "most": true}));
        expect("How long did I use Discord on Monday?", "screen_time_report", json!({"action": "past", "when": "monday", "app": "discord"}));
        expect("Wie lange war ich gestern am PC?", "screen_time_report", json!({"action": "past", "when": "gestern"}));
        expect("Wie lange habe ich letzte Woche Discord benutzt?", "screen_time_report", json!({"action": "past", "when": "letzte woche", "app": "discord"}));
        for other in ["How long did I spend on my homework yesterday?", "How long was I in the shower yesterday?", "What did I eat yesterday?"] {
            assert!(screen_past(&core(other)).is_none(), "{other}");
        }
        expect("screen time this week", "screen_time_report", json!({"action": "week"}));
        expect("turn off the break coach", "screen_time_report", json!({"action": "coach_off"}));
        expect("break coach on", "screen_time_report", json!({"action": "coach_on"}));
        expect("What do I usually do now?", "suggest_routine", json!({"action": "now"}));
        expect("show me my routines", "suggest_routine", json!({"action": "list"}));
        expect("do my usual", "suggest_routine", json!({"action": "run"}));
        expect("How are my temperatures?", "thermal_advisor", json!({"action": "status"}));
        expect("Is my PC running hot?", "thermal_advisor", json!({"action": "status"}));
        expect("fan curve advice", "thermal_advisor", json!({"action": "advice"}));
        expect("Show my clipboard history", "clipboard_history", json!({"action": "list"}));
        expect("what did I copy before that", "clipboard_history", json!({"action": "list"}));
        expect("clear the clipboard history", "clipboard_history", json!({"action": "clear"}));
        expect("pause the clipboard history", "clipboard_history", json!({"action": "pause"}));
        expect("restore the third clipboard entry", "clipboard_history", json!({"action": "restore", "index": 3}));
        expect("Paste the one before", "clipboard_history", json!({"action": "restore", "index": 2, "paste": true}));
        expect("Paste what I copied before that", "clipboard_history", json!({"action": "restore", "index": 2, "paste": true}));
        expect("Paste the third thing I copied", "clipboard_history", json!({"action": "restore", "index": 3, "paste": true}));
        expect("Füg das davor ein", "clipboard_history", json!({"action": "restore", "index": 2, "paste": true}));
        expect("Tile my windows side by side", "tile_windows", json!({"layout": "side_by_side"}));
        expect("put my windows in a grid on monitor 2", "tile_windows", json!({"layout": "grid", "monitor": "2"}));
        expect("arrange my windows", "tile_windows", json!({"layout": null}));
        expect("what can I say that starts with open", "suggest_commands", json!({"prefix": "open"}));
    }

    #[test]
    fn every_system_answers_in_german() {
        expect("Neue Karteikarte: Mitose bedeutet Zellteilung in zwei identische Zellen", "manage_flashcards", json!({"action": "add", "front": "Mitose", "back": "Zellteilung in zwei identische Zellen"}));
        expect("Frag mich meine Karteikarten ab", "manage_flashcards", json!({"action": "quiz"}));
        expect("Wie viele Karteikarten sind fällig?", "manage_flashcards", json!({"action": "due"}));
        expect("Mach mir Karteikarten aus meinem letzten Screenshot", "manage_flashcards", json!({"action": "from_screenshot", "deck": null}));
        expect("Zeig mir die Formel für die kinetische Energie", "lookup_formula", json!({}));
        expect("Wie lautet die Formel für die Kettenregel?", "lookup_formula", json!({"query": "kettenregel"}));
        expect("Molare Masse von Kochsalz", "chemistry_helper", json!({"action": "molar_mass", "formula": "Kochsalz"}));
        expect("Composition of CO", "chemistry_helper", json!({"action": "composition", "formula": "CO"}));
        expect("Wie viel Mol sind 36 Gramm Wasser?", "chemistry_helper", json!({"action": "moles", "grams": 36.0}));
        expect("Zeig mir die Tastenkürzel", "show_app_shortcuts", json!({"app": null}));
        expect("Tastenkürzel für Screenshot", "show_app_shortcuts", json!({"query": "screenshot"}));
        expect("Wie lange sitze ich schon am Bildschirm?", "screen_time_report", json!({"action": "break"}));
        expect("Bildschirmzeit diese Woche", "screen_time_report", json!({"action": "week"}));
        expect("Pausen-Coach aus", "screen_time_report", json!({"action": "coach_off"}));
        expect("Was mache ich normalerweise um diese Zeit?", "suggest_routine", json!({"action": "now"}));
        expect("Wie immer", "suggest_routine", json!({"action": "run"}));
        expect("Wie sind meine Temperaturen?", "thermal_advisor", json!({"action": "status"}));
        expect("Lüfterkurve Empfehlung", "thermal_advisor", json!({"action": "advice"}));
        expect("Zeig meinen Zwischenablage-Verlauf", "clipboard_history", json!({"action": "list"}));
        expect("Was habe ich vorher kopiert?", "clipboard_history", json!({"action": "list"}));
        expect("Ordne meine Fenster nebeneinander", "tile_windows", json!({"layout": "side_by_side"}));
        expect("Welche Befehle beginnen mit Theme?", "suggest_commands", json!({"prefix": "theme"}));
    }

    #[test]
    fn limits_and_break_reminders_are_orders_in_both_tongues() {
        let limit = |app: &str, secs: i64| json!({"action": "limit", "app": app, "secs": secs});
        for (said, want) in [
            ("Warn me after two hours of Fortnite", limit("Fortnite", 7200)),
            ("warn me after two hours of fortnight", limit("Fortnite", 7200)),
            ("tell me after an hour and a half of Minecraft", limit("Minecraft", 5400)),
            ("Limit YouTube to an hour a day.", limit("YouTube", 3600)),
            ("limit Rocket League to 30 minutes per day", limit("Rocket League", 1800)),
            ("Sag mir nach zwei Stunden Fortnite Bescheid", limit("Fortnite", 7200)),
            ("warne mich nach einer halben Stunde YouTube", limit("YouTube", 1800)),
            ("Begrenze YouTube auf eine Stunde am Tag", limit("YouTube", 3600)),
        ] {
            assert_eq!(route(said).map(|(_, args)| args), Some(want), "{said}");
        }
        for (said, action) in [
            ("What limits do I have?", "limits"),
            ("Welche Limits habe ich?", "limits"),
            ("Remind me to take breaks", "remind"),
            ("remind me to take regular brakes", "remind"),
            ("Erinnere mich an Pausen", "remind"),
            ("Stop the break reminders", "coach_off"),
            ("no more break reminders", "coach_off"),
            ("Keine Pausenerinnerungen mehr", "coach_off"),
        ] {
            expect(said, "screen_time_report", json!({"action": action}));
        }
        for (said, app) in [("Remove the Fortnite limit", "Fortnite"), ("delete the limit on YouTube", "YouTube"), ("Lösch das Fortnite-Limit", "Fortnite"), ("entferne das Limit für YouTube", "YouTube")] {
            expect(said, "screen_time_report", json!({"action": "unlimit", "app": app}));
        }
        // What says no time is no limit.
        for said in ["limit the volume to 50 percent", "tell me after the movie of the week", "warn me after lunch of tomorrow"] {
            assert!(route(said).is_none_or(|(_, args)| args["action"] != "limit"), "{said}");
        }
        // No other road takes them first (nor a question an order).
        for said in ["Warn me after two hours of Fortnite", "Limit YouTube to an hour a day", "Sag mir nach zwei Stunden Fortnite Bescheid", "What limits do I have?", "Remove the Fortnite limit", "Remind me to take breaks", "Stop the break reminders", "Erinnere mich an Pausen"] {
            let routed = crate::phrasings::route(&crate::wake::canon(said)).map(|(name, _)| name).unwrap_or_default();
            assert_eq!(routed, "screen_time_report", "\"{said}\"");
        }
    }

    #[test]
    fn other_peoples_sentences_are_left_alone() {
        let _one = crate::flashcards::test_lock();
        for text in [
            "Quiz me on photosynthesis",
            "What is the formula for a good life?",
            "What is the molar mass of my patience?",
            "Tidy the windows",
            "Arrange the windows",
            "Close the windows",
            "Play some music",
            "What time is it?",
            "What's the shortcut to happiness in life and love and everything else that matters",
            "Open my WebUntis schedule",
            "How hot is the sun?",
            "the answer is 42",
            "correct",
            "",
        ] {
            assert_eq!(route(text), None, "{text}");
        }
    }

    #[test]
    fn a_running_quiz_hears_its_answers() {
        let _one = crate::flashcards::test_lock();
        let bench = Workbench::in_memory();
        bench.cards.run(&json!({"action": "add", "front": "Mitosis", "back": "cell division"}), 1_800_000_000).unwrap();
        bench.cards.run(&json!({"action": "quiz"}), 1_800_000_000).unwrap();
        assert!(crate::flashcards::quiz_running());
        expect("The answer is cell division", "manage_flashcards", json!({"action": "answer", "answer": "cell division"}));
        expect("It's cell division.", "manage_flashcards", json!({"action": "answer", "answer": "cell division"}));
        expect("I don't know", "manage_flashcards", json!({"action": "reveal"}));
        expect("I got it right", "manage_flashcards", json!({"action": "answer", "correct": true}));
        expect("falsch", "manage_flashcards", json!({"action": "answer", "correct": false}));
        expect("next card", "manage_flashcards", json!({"action": "next"}));
        // "Did you have it, Sir?": a plain yes or no, once the answer was told.
        assert_eq!(route("Yes"), None, "nothing was asked yet");
        bench.cards.run(&json!({"action": "reveal"}), 1_800_000_000).unwrap();
        expect("Yes, JAI.", "manage_flashcards", json!({"action": "answer", "correct": true}));
        expect("Nein", "manage_flashcards", json!({"action": "answer", "correct": false}));
        expect("That's enough", "manage_flashcards", json!({"action": "stop"}));
        assert!(bench.live_context().is_some_and(|l| l.contains("Mitosis")));
        bench.cards.run(&json!({"action": "stop"}), 1_800_000_000).unwrap();
        assert!(!crate::flashcards::quiz_running() && bench.live_context().is_none());
        assert_eq!(route("the answer is cell division"), None, "no quiz, no answer");
    }

    #[test]
    fn every_tool_is_defined_once_and_the_cards_carry_valid_calls() {
        let defs = tool_definitions();
        let names: Vec<&str> = defs.iter().filter_map(|d| d["function"]["name"].as_str()).collect();
        assert_eq!(names, TOOLS, "the definitions and the tool list agree, in order");
        for def in &defs {
            assert!(def["function"]["description"].as_str().is_some_and(|d| d.len() > 30), "{def}");
            assert_eq!(def["function"]["parameters"]["type"], "object");
        }
        assert!(is_tool("thermal_advisor") && !is_tool("web_search"));
        assert_eq!(static_name("tile_windows"), Some("tile_windows"));
        for card in [break_card(3000), routine_card(&crate::routine_learner::Habit { tool: "open_jai_view".into(), args: json!({"view": "schedule"}), label: "open the schedule view".into(), days: 3, usual_minute: 430 })] {
            assert!(!card.body.is_empty() && card.spoken.is_none(), "the cards are silent");
            for fix in &card.fixes {
                assert!(is_tool(fix.tool), "{}", fix.tool);
                crate::live_self_tester::check_call(&defs, fix.tool, &fix.args).unwrap_or_else(|e| panic!("{}: {e}", fix.label));
            }
        }
        assert!(routine_card(&crate::routine_learner::Habit { tool: "x".into(), args: json!({}), label: "open the schedule view".into(), days: 3, usual_minute: 430 }).body.contains("Around 07:10 you usually open the schedule view"));
    }
}
