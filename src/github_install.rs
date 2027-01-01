//! The GitHub installer (`github_installer`; Sir, 2026-12-13): "install that on my screen",
//! "install <address>" or only "install local send". He finds the project (`github_find`), works
//! out how it gets onto this PC and puts it there so that it runs, every step in his window
//! (`gui_github`): what he does now and how much of the download is there.
//!
//! The ways, the first that works: the release's file for this PC (`github_files`), Flathub, the
//! system's own package of the same project (winget's on Windows), another distribution's package,
//! and building it from its source (`github_build`). What cannot be installed is told, with why.
//!
//! A program gets a folder of its own (~/.local/opt/<name>, on Windows
//! %LOCALAPPDATA%\Programs\<name>), a launcher in ~/.local/bin and, when it has windows, an entry
//! in the applications menu. He looks whether it starts before he says it is installed; one that
//! does not is taken away again, and what was there before comes back (`Spot`). Nothing of it
//! needs root but a package of the system, for which KDE asks the password.

use crate::crash_guard::lock;
use crate::disk_map::spoken_size;
use crate::github_build::{self, run, Built};
use crate::github_files::{self as release, plain, runnable, Asset, Kind, Release, HERE, SURE};
use crate::github_find::{self as find, Project};
use crate::kit::say;
use crate::pattern::{re, Regex};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

pub const TOOL: &str = "github_installer";
/// What he installed, in the kit's store, by the project's name.
const KIND: &str = "github_app";
/// In a program's folder: that it is his, and whose program it holds.
const MARK_FILE: &str = ".installed-by-jai";
/// Lines of output the window keeps.
const LINES: usize = 200;

// ------------------------------------------------------------------------ what he shows ----

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Idle,
    Working,
    /// A question of his waits for Sir's yes.
    Asking,
    Done,
    Failed,
    Stopped,
}

/// One step of the installation.
#[derive(Debug, Clone, Default)]
pub struct Step {
    pub text: String,
    /// What is under way in it ("28 of 62 MB, 8.4 MB a second").
    pub detail: String,
    /// How much of it is done, where that can be told.
    pub part: Option<f32>,
    pub state: State,
}

#[derive(Debug, Clone, Default)]
pub struct View {
    pub title: String,
    /// Whose project it is and what is known of it ("localsend/localsend", "71,000 stars").
    pub project: Vec<String>,
    pub about: String,
    pub state: State,
    pub steps: Vec<Step>,
    pub output: VecDeque<String>,
    /// The question, or how it ended.
    pub outcome: String,
    pub installed: Option<Installed>,
}

static VIEW: LazyLock<Mutex<View>> = LazyLock::new(|| Mutex::new(View::default()));
static OPEN: AtomicBool = AtomicBool::new(false);
static JOB: Mutex<Option<tokio::task::AbortHandle>> = Mutex::new(None);
/// Held by the tests that write the view.
#[cfg(test)]
pub(crate) static VIEW_TESTS: Mutex<()> = Mutex::new(());

pub(crate) fn set_view(f: impl FnOnce(&mut View)) {
    f(&mut lock(&VIEW));
}

pub fn view<R>(f: impl FnOnce(&View) -> R) -> R {
    f(&lock(&VIEW))
}

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

pub fn open() {
    OPEN.store(true, Ordering::Release);
}

pub fn close() {
    OPEN.store(false, Ordering::Release);
}

fn end_step(v: &mut View, state: State) {
    if let Some(last) = v.steps.last_mut().filter(|s| s.state == State::Working) {
        last.state = state;
    }
}

/// The next step begins; the one before it is done.
pub fn step(text: impl Into<String>) {
    let text = text.into();
    tracing::info!("[GITHUB] {text}");
    set_view(|v| {
        end_step(v, State::Done);
        v.steps.push(Step { text, state: State::Working, ..Step::default() });
    });
}

/// What is under way in this step.
pub fn detail(text: impl Into<String>) {
    let text = text.into();
    set_view(|v| v.steps.last_mut().into_iter().for_each(|s| s.detail = text.clone()));
}

/// How much of this step is done.
pub fn share(part: f32) {
    set_view(|v| v.steps.last_mut().into_iter().for_each(|s| s.part = Some(part.clamp(0.0, 1.0))));
}

/// A line of a command's output.
pub fn output(line: &str) {
    set_view(|v| {
        if v.output.len() == LINES {
            v.output.pop_front();
        }
        v.output.push_back(crate::crash_guard::clip(line, 300).replace('\t', "    "));
    });
}

/// This step did not work out; what it said is kept beside it.
fn failed(why: &str) {
    tracing::info!("[GITHUB] That did not work: {why}");
    set_view(|v| {
        end_step(v, State::Failed);
        v.steps.last_mut().into_iter().for_each(|s| s.detail = why.to_string());
    });
}

// ------------------------------------------------------------------------------- orders ----

const VERB: &str = r"(?:(?:download|get|fetch) and )?(?:install|set up|installiere?)(?: me| mir)?";
/// What "install …" never means a project by: J.A.I.'s own things and the system's.
const NOT_NAMES: &[&str] = &["update", "updates", "upgrade", "upgrades", "theme", "themes", "skill", "skills", "jai", "yourself", "driver", "drivers", "treiber", "printer", "drucker", "font", "fonts", "language", "languages", "sprache", "voice", "voices", "stimme", "stimmen", "model", "models", "everything", "alles", "something", "etwas", "them", "media", "on", "auf", "app", "apps", "program", "programs", "programm", "programme", "software", "and", "und", "or", "oder", "here", "hier", "not", "nicht", "windows", "linux", "steam", "epic", "how", "what", "why", "when", "where", "which", "should", "i", "we", "in", "im", "for", "für", "then", "dann", "later", "später", "wie", "was", "warum", "wann", "wo", "welche", "soll", "ich", "wir"];

static SCREEN: LazyLock<Regex> = LazyLock::new(|| {
    re(&format!(
        r"^{VERB} (?:(?:that|this|it|whats|what is|das|dies|dieses|diese|den|es|was)(?: (?:thing|one|app|program|project|repo|repository|software|tool|page|github|ding|programm|projekt|seite))*|the(?: (?:thing|one|app|program|project|repo|repository|software|tool|page|github))+)(?: (?:that is|thats|which is|da))?(?: (?:(?:on|from|off|in|auf|von|aus|in) (?:my |the |this |meinem |dem |der |mein )?(?:screen|monitor|display|browser|tab|page|bildschirm|seite|github)))*(?: (?:ist|steht))?$|^set (?:this|that)(?: (?:thing|one|app|program|project|repo|repository|software|tool))? up(?: (?:on|from) (?:my |the |this )?(?:screen|pc|computer|browser|page))?$|^(?:das|dies|dieses programm|das programm|das projekt|es) (?:auf meinem bildschirm |da )?installieren$"
    ))
});
static COPIED: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"^{VERB} (?:the |that |this |my |den |was )?(?:(?:copied |kopierten )?(?:link|address|url)(?: (?:that )?i (?:just )?copied| (?:in|from|aus|in) (?:my |the |der |meiner )?(?:clipboard|zwischenablage))?|(?:whats |what is )?(?:in|from|aus|in) (?:my |the |der |meiner )?(?:clipboard|zwischenablage)(?: ist)?)$")));
/// A name with a word that says it is GitHub's.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    re(r"^(?:(?:download|get|fetch) and )?(?:install|set up|get|download|fetch|grab|installiere?|hole?|lade?|besorge?)(?: me| mir)? (?:the |das |die |den )?(?:(?:project|repo|repository|program|app|tool|programm|projekt) )?(?P<a>.+?) (?:(?:from|off|on|via|through|with|von|aus|auf|über|mit) (?:the )?github(?: (?:herunter|runter))?|(?:github )?(?:repo|repository|github project|github-projekt))(?: and install (?:it|that)| und installiere? (?:es|ihn|sie|das))?$|^(?:install|set up|get|download|installiere?|hole?)(?: me| mir)? (?:the |das )?github[ -](?:project|repo|repository|program|app|tool|projekt|programm) (?:called |named |namens )?(?P<b>.+)$|^(?P<c>.+?) (?:von|aus) github installieren$")
});
/// The name alone.
static PLAIN: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:install|installiere?)(?: me| mir)? (?:the |das |die |den )?(?:(?:project|program|app|tool|software|programm|projekt) )?(?P<a>.+?)(?: (?:on|auf) (?:my |this |meinem |diesem )?(?:pc|computer|rechner|laptop|machine|system))?$|^(?P<b>.+?) installieren$"));
static STATUS: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how far|how is|hows|wie weit) (?:is |are you with |bist du mit |ist )?(?:the |that |my |der |die )?(?:install|installation|installer|installing|installieren)(?: going| coming along)?$|^(?:is|ist) (?:the |die )?(?:install|installation) (?:done|finished|ready|complete|through|fertig|durch)(?: yet| schon)?$"));
/// "The download" is this one's only while one runs (Steam's has the same question).
static DOWNLOAD: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:how far is|how is|hows|wie weit ist) (?:the |that |der )?download(?: going)?$|^how much (?:is|has been|of it is) (?:downloaded|left|there)(?: yet)?$|^wie viel ist (?:schon )?(?:heruntergeladen|geladen|da)$|^(?:stop|cancel) (?:the |that )?download$"));
static STOP: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:stop|cancel|abort|end) (?:the |that |this )?(?:install|installation|installer|installing)(?: .+)?$|^(?:brich|stoppe?) die installation(?: ab)?$|^installation (?:abbrechen|stoppen)$"));
static SHOW: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:show|open|zeige?|öffne)(?: me| mir)? (?:the |your |den |die |deinen )?(?:github[ -])?(?:installer|installation)(?: window|sfenster)?$"));
static LIST: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:what|which (?:programs|apps|projects)) (?:have you|did you|you have) install(?:ed)?(?: from github)?$|^(?:what is|whats) installed from github$|^(?:show|list)(?: me)? (?:the |all )?(?:programs|apps|projects|things|what) (?:that )?you(?: have)? installed(?: from github)?$|^was hast du (?:alles |schon )?(?:von github )?installiert$"));
static REMOVE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:uninstall|remove|delete|deinstalliere?|entferne?|lösche?) (?:the |das )?(?:(?:program|app|programm) )?(?P<a>.+?)(?: (?:from|off|von) (?:my |this |the |meinem |diesem |dem )?(?:pc|computer|rechner|laptop|machine|system))?(?: again| wieder)?$|^(?:das programm )?(?P<b>.+?) (?:wieder )?deinstallieren$"));
static UPDATE: LazyLock<Regex> = LazyLock::new(|| re(r"^(?:update|upgrade|aktualisiere?) (?:the |das )?(?:(?:program|app|programm) )?(?P<a>.+)$"));

/// `s` with the marks of "Notepad++" as words: it has lost them.
fn marked(s: &str, original: &str) -> String {
    if original.contains("++") { crate::intents::normalize_phrase(&original.replace("++", " plus plus")) } else { s.to_string() }
}

/// An order for the installer that says so: an address, the screen, a name "from GitHub", and
/// the questions about an installation. `original` keeps the address (`s` has lost its marks).
pub fn command(s: &str, original: &str) -> Option<Value> {
    static INSTALL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:install(?:iere?n?)?|set (?:this |that |it )?up)\b"));
    // ("Is … easy to install?", "don't install …": nothing he is to do.)
    static NO_ORDER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\W*(?:(?:hey |ok(?:ay)? )?jai\W+)?(?:is|are|was|were|does|do|did|should|have|has|how|what|why|when|where|which|who|(?:can|could|may|must) i|ist|sind|soll|sollte|hast|wie|was|warum|wann|wo|welche[rs]?|(?:kann|darf|muss) (?:ich|man))\b|\b(?:don'?t|don’t|not|never|nicht|nie)\b"));
    static FETCH: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)^\W*(?:(?:hey |ok(?:ay)? )?jai\W+)?(?:please |can you |could you |bitte |kannst du )?(?:get|download|fetch|grab|hole?|lade?)\b"));
    // ("owner/name"; "get" takes it only from GitHub: milk/bread is none.)
    static SLUG: LazyLock<Regex> = LazyLock::new(|| {
        let slug = r"[a-z0-9][a-z0-9-]{0,38}/[a-z0-9._-]*[a-z0-9_-]";
        re(&format!(r"(?i)\b(?:install|installiere?|set up)(?: me| mir)?(?: the)?(?: github)?(?: project| repo| repository| projekt)? (?P<a>{slug})(?:\s+(?:from|off|on|von|aus) github)?(?: for me| please| bitte)?\W*$|\b(?:get|download|fetch|hole?|lade?)(?: me| mir)?(?: the| das)?(?: project| repo| repository| projekt)? (?P<b>{slug})\s+(?:from|off|von|aus) github\b"))
    });
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)https?://\S+"));
    // (As it is heard: "git hub", "get hub".)
    static HEARD: LazyLock<Regex> = LazyLock::new(|| re(r"\bg[ei]t ?hub\b"));
    let s = marked(s, original);
    let s = &*HEARD.replace_all(s.trim().trim_end_matches(['?', '.', '!']).trim(), "github");
    let wants = INSTALL.is_match(original) && !NO_ORDER.is_match(original);
    if let Some(repo) = find::links(original).into_iter().next() {
        // (The address alone: he asks what he is to do with it. "Open <address>" is the browser's.)
        let alone = original.split_whitespace().count() == 1;
        let file = original.contains("/releases/download/");
        return (wants || alone || (FETCH.is_match(original) && !file)).then(|| json!({"action": "install", "target": repo, "asked": alone}));
    }
    if wants && ADDRESS.is_match(original) && s.split_whitespace().count() <= 12 {
        return Some(json!({"action": "install", "elsewhere": true}));
    }
    // ("Set up 24/7" names no project.)
    let slug = SLUG.captures(original).and_then(|c| c.name("a").or(c.name("b"))).map(|m| m.as_str());
    if let Some(repo) = slug.filter(|r| r.split('/').all(|part| part.contains(|c: char| c.is_ascii_alphabetic()))) {
        return Some(json!({"action": "install", "target": repo}));
    }
    let action = |a: &str| Some(json!({"action": a}));
    if STOP.is_match(s) || (running() && DOWNLOAD.is_match(s) && s.contains("download") && (s.starts_with("stop") || s.starts_with("cancel"))) {
        return action("stop");
    }
    if STATUS.is_match(s) || (running() && DOWNLOAD.is_match(s)) {
        return action("status");
    }
    if SHOW.is_match(s) {
        return action("show");
    }
    if LIST.is_match(s) {
        return action("list");
    }
    if COPIED.is_match(s) {
        return Some(json!({"action": "install", "from": "clipboard"}));
    }
    if SCREEN.is_match(s) {
        return Some(json!({"action": "install", "from": "screen"}));
    }
    if let Some(c) = NAMED.captures(s) {
        let said = c.name("a").or(c.name("b")).or(c.name("c"))?.as_str();
        return a_name(said).then(|| json!({"action": "install", "target": said}));
    }
    // (Only what he put here himself: anything else is the system's, or another helper's.)
    let known = |c: regex::Captures| his(c.name("a").or(c.name("b"))?.as_str());
    if let Some(app) = REMOVE.captures(s).and_then(known) {
        return Some(json!({"action": "remove", "target": app.repo}));
    }
    UPDATE.captures(s).and_then(known).map(|app| json!({"action": "install", "target": app.repo}))
}

/// "Install local send", "uninstall it": nothing that says GitHub, asked after every other order
/// that begins so.
pub fn by_name_alone(s: &str, original: &str) -> Option<Value> {
    let s = marked(s, original);
    let s = s.trim().trim_end_matches(['?', '.', '!']).trim();
    // (Only a program is uninstalled. Of one he did not bring he says so: the model would claim
    // to have done it. "It" is what came last.)
    if s.starts_with("uninstall") || s.contains("deinstallier") {
        let c = REMOVE.captures(s)?;
        let said = c.name("a").or(c.name("b"))?.as_str();
        let it = matches!(said, "it" | "that" | "this" | "es" | "das" | "wieder");
        let target = if it { installed().pop().map(|a| a.repo) } else { a_name(said).then(|| said.to_string()) };
        return target.map(|target| json!({"action": "remove", "target": target}));
    }
    let c = PLAIN.captures(s)?;
    let said = c.name("a").or(c.name("b"))?.as_str();
    a_name(said).then(|| json!({"action": "install", "target": said}))
}

/// "Install Blender and call me when it's done", "install Blender, then shut down the PC": the installation, and
/// the order that waits for its end. (Read before the rest: "shut down when it's done" is not to be done now.)
pub fn with_what_follows(text: &str) -> Option<Value> {
    static END: LazyLock<Regex> = LazyLock::new(|| {
        re(r" (?:(?:when|once|as soon as|after) (?:it is|its|it has|that is|thats|the installation is) (?:done|finished|installed|ready|over|through|in)|afterwards|after that|when done|danach|anschließend|hinterher|(?:wenn|sobald) (?:es|er|sie|das) (?:fertig|installiert|drin|durch) ist)$")
    });
    // ("… und fahr danach den PC runter")
    static THEN: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:then|dann|danach|anschließend|hinterher) ?"));
    let s = crate::intents::normalize_phrase(text);
    if crate::os_system::is_jaios() || !["install ", "download and install ", "installiere ", "installier "].iter().any(|verb| s.starts_with(verb)) {
        return None;
    }
    let words: Vec<&str> = s.split(' ').collect();
    (2..words.len()).find_map(|at| {
        let (name, rest) = (words[..at].join(" ").replacen("download and ", "", 1), words[at..].join(" "));
        let joined = ["and ", "und "].iter().find_map(|word| rest.strip_prefix(word));
        let order = joined.unwrap_or(&rest);
        if joined.is_none() && !["then ", "dann ", "danach "].iter().any(|word| order.starts_with(word)) {
            return None;
        }
        let after = END.is_match(order) || THEN.is_match(order);
        let order = THEN.replace(&END.replace(order, ""), "").trim().to_string();
        // ("Install it, then …": what is on the screen.)
        let found = if ["install it", "install that", "install this", "installiere es", "installiere das"].contains(&name.as_str()) { Some(json!({"action": "install", "from": "screen"})) } else { command(&name, &name) };
        if let Some(mut install) = found.clone().filter(|args| args["target"].is_null() && args["action"] == "install") {
            let order = crate::ways::as_said(text, &order);
            install["then"] = json!(order);
            return (after && crate::later::carries_out(&order)).then_some(install);
        }
        let install = found.filter(|args| args["target"].is_string()).or_else(|| by_name_alone(&name, &name))?;
        let program = crate::ways::as_said(text, install["target"].as_str()?);
        // (He tells its end anyway.)
        if ["tell me", "let me know", "say so", "sag mir bescheid", "sag bescheid", "gib mir bescheid", "notify me"].contains(&order.as_str()) {
            return Some(json!({"action": "install", "target": program}));
        }
        if ["open it", "start it", "launch it", "run it", "öffne es", "starte es"].contains(&order.as_str()) {
            return Some(json!({"action": "install", "target": program, "then": format!("open {program}")}));
        }
        let order = crate::ways::as_said(text, &order);
        (after && crate::later::carries_out(&order)).then(|| json!({"action": "install", "target": program, "then": order}))
    })

}

fn a_name(said: &str) -> bool {
    let words: Vec<&str> = said.split_whitespace().collect();
    words.len() <= 4 && plain(said).len() > 1 && !words.iter().any(|w| NOT_NAMES.contains(w)) && !matches!(words[0], "a" | "an" | "my" | "new" | "ein" | "eine" | "einen" | "mein" | "meine" | "some" | "more" | "all")
}

/// What he noted of a project he installed ("owner/name").
fn noted(repo: &str) -> Option<Installed> {
    crate::kit::get(KIND, repo).and_then(|v| serde_json::from_value(v).ok())
}

/// What he installed, the newest last.
fn installed() -> Vec<Installed> {
    crate::kit::list(KIND).into_iter().filter_map(|(_, v, _)| serde_json::from_value(v).ok()).collect()
}

/// What he installed under a name Sir says.
fn his(said: &str) -> Option<Installed> {
    let same = |name: &str| !plain(name).is_empty() && (plain(name) == plain(said) || short(name) == short(said));
    installed().into_iter().find(|a| [&a.title, &a.command, &a.said].iter().any(|n| same(n)) || same(a.repo.rsplit('/').next().unwrap_or("")))
}

/// A program's name without the word for its kind: "Telegram Desktop" and "Prism Launcher" are
/// Telegram and Prism.
fn short(name: &str) -> String {
    let words: Vec<&str> = name.split([' ', '-', '_']).filter(|w| !w.is_empty()).collect();
    let kind = words.len() > 1 && words.last().is_some_and(|w| ["desktop", "app", "browser", "launcher", "client", "program", "programm"].contains(&w.to_lowercase().as_str()));
    plain(&words[..words.len() - usize::from(kind)].concat())
}

// ---------------------------------------------------------------------------- the order ----

/// What an installation left on the PC.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    pub repo: String,
    pub title: String,
    /// What Sir called it: "Telegram Desktop" is "tdesktop".
    pub said: String,
    pub version: String,
    pub way: Way,
    /// What starts it: the program, or its launcher.
    pub start: Vec<String>,
    /// The word it is called by in a terminal.
    pub command: String,
    /// Whether it opens windows.
    pub windowed: bool,
    /// Its folder, then its launchers and its menu entry.
    pub files: Vec<PathBuf>,
    /// The package's name, where one brought it.
    pub package: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    /// In a folder of its own.
    #[default]
    Folder,
    Flatpak,
    /// The system's package manager (pacman, winget).
    System,
    /// A Windows setup, which keeps its own uninstaller.
    Setup,
}

fn outside_is_left_alone() -> bool {
    crate::platform::hands_off() || crate::live_self_tester::dry() || crate::tools::silent_session()
}

pub fn running() -> bool {
    lock(&JOB).as_ref().is_some_and(|j| !j.is_finished())
}

/// For his next start (`goes_on`): an installation ends with him, and he says so.
pub fn stands() -> Option<Value> {
    running().then(|| json!(view(|v| v.title.clone()))).filter(|title| title != "")
}

pub fn take_up(was: Value) {
    if let Some(title) = was.as_str() {
        crate::goes_on::tell_later(format!("Since I was restarted, Sir, the installation of {title} is cut off. Shall I install {title}?"));
    }
}

pub async fn tool(args: &Value) -> Result<String, String> {
    match args["action"].as_str().unwrap_or("") {
        "status" => Ok(say(status(), status())),
        "show" => {
            open();
            Ok(say("The installer.", "Here it is, Sir."))
        }
        "list" => Ok(list()),
        "stop" if view(|v| v.state != State::Working) => Ok(say("No installation is running.", "Nothing is being installed, Sir.")),
        "stop" => {
            let line = stop();
            Ok(say(&line, &line))
        }
        _ if cfg!(target_os = "android") => Err("Programs from GitHub go onto a PC, Sir, not onto the phone.".into()),
        _ if outside_is_left_alone() => Ok(say("Noted, not carried out: this session installs nothing.", "Noted, Sir.")),
        "remove" => remove(args).await,
        "install" => order(args).await,
        other => Err(format!("The installer knows no '{other}', Sir.")),
    }
}

fn status() -> String {
    view(|v| match v.state {
        State::Working => {
            let now = v.steps.last().cloned().unwrap_or_default();
            let part = now.part.map(|p| format!(", {:.0} percent", p * 100.0)).unwrap_or_default();
            let mut what = now.text;
            if let Some(first) = what.get_mut(..1) {
                first.make_ascii_lowercase();
            }
            format!("{}, Sir: {what}{part}.", v.title)
        }
        State::Idle => "Nothing is being installed, Sir.".to_string(),
        _ => v.outcome.clone(),
    })
}

fn list() -> String {
    let apps = installed();
    if apps.is_empty() {
        return say("Nothing installed from GitHub yet.", "I have installed nothing from GitHub yet, Sir.");
    }
    let names: Vec<String> = apps.iter().map(|a| a.title.clone()).collect();
    let lines: Vec<String> = apps.iter().map(|a| format!("{}  {}  ({})", a.title, a.version, a.repo)).collect();
    say(lines.join("\n"), format!("From GitHub I have installed {}, Sir.", crate::briefing::join_and(&names)))
}

/// Lives as long as he is at it: where his search is cut off (Sir took the order back) or the
/// work falls over, the window does not go on as if something ran.
struct AtWork;

impl Drop for AtWork {
    fn drop(&mut self) {
        set_view(|v| {
            if v.state == State::Working {
                end_step(v, State::Stopped);
                (v.state, v.outcome) = (State::Stopped, "That was cut off, Sir. Nothing was installed.".into());
            }
        });
    }
}

/// "Install …": the project is found, what is not plain is asked, and the work begins.
async fn order(args: &Value) -> Result<String, String> {
    if running() {
        open();
        return Ok(say(format!("One at a time. {}", status()), format!("One at a time, Sir. {}", status())));
    }
    if args["elsewhere"] == true {
        return Err("That address is not on GitHub, Sir, and I install from GitHub alone.".into());
    }
    let target = args["target"].as_str().unwrap_or("").trim();
    set_view(|v| *v = View { title: target.rsplit('/').next().unwrap_or("").to_string(), state: State::Working, ..View::default() });
    let at_work = AtWork;
    // (The window must not stand over what he is to read.)
    let from = args["from"].as_str().unwrap_or("");
    if from != "screen" {
        open();
    }
    let found = match from {
        "screen" => {
            step("Looking at your screen");
            find::on_screen().await
        }
        "clipboard" => {
            step("Looking at the address you copied");
            find::copied().await
        }
        _ if target.contains('/') => {
            step("Looking the project up on GitHub");
            find::project(target).await.map(|p| (p, args["asked"] != true))
        }
        _ => {
            step(format!("Looking for {target} on GitHub"));
            find::by_name(target).await
        }
    };
    open();
    let (mut project, plainly) = match found {
        Ok(found) => found,
        Err(why) => {
            failed(&why);
            let line = format!("{}, Sir.", upper(why.trim_end_matches('.')));
            set_view(|v| (v.state, v.outcome) = (State::Failed, line.clone()));
            return Ok(say(&line, &line));
        }
    };
    describe(&project);
    project.said = noted(&project.repo).map(|a| a.said).or(args["said"].as_str().map(str::to_string)).unwrap_or_else(|| target.to_string());
    if project.repo.eq_ignore_ascii_case("JayKaey/JAI") {
        let line = "That is me, Sir. I'm here already.";
        set_view(|v| (v.state, v.outcome) = (State::Done, line.to_string()));
        return Ok(say(line, line));
    }
    let question = if args["confirmed"] == true || (plainly && noted(&project.repo).is_some()) {
        None
    } else {
        step("Looking whether it is here already");
        let here = already(&project).await;
        let by = format!("{} by {}", project.title(), project.owner());
        let about = if project.about.is_empty() { String::new() } else { format!(": {}", crate::brain::first_sentence(&project.about).trim_end_matches(['.', '!', '…'])) };
        match here {
            Some(package) if plainly => Some((format!("The system has it already, as its package {package}. Shall I install it from GitHub as well?"), format!("{} is here already, Sir, as the system's package. Shall I install it from GitHub as well?", project.title()))),
            Some(package) => Some((format!("{by}{about}. The system has it already, as its package {package}. Shall I install it from GitHub as well?"), format!("I find {by}{about}. The system has it already. Shall I install it from GitHub as well, Sir?"))),
            None if plainly => None,
            None => Some((format!("{by}{about} ({} stars). Shall I install it?", crate::disk_map::group(project.stars)), format!("I find {by}{about}.{} Shall I install it, Sir?", if project.stars < 100 { " It is little known." } else { "" }))),
        }
    };
    // (STOP, while he was still looking.)
    if view(|v| v.state != State::Working) {
        return Ok(say("Stopped.", "Stopped, Sir."));
    }
    if let Some((shown, spoken)) = question {
        set_view(|v| {
            end_step(v, State::Done);
            (v.state, v.outcome) = (State::Asking, shown.clone());
        });
        crate::ask_first::hold("install", TOOL, &json!({"action": "install", "target": project.repo, "said": project.said, "then": args["then"], "confirmed": true}), &spoken);
        return Ok(say(shown, spoken));
    }
    let mut line = format!("I am installing {}, Sir.", project.title());
    begin(project, at_work);
    if let Some(then) = args["then"].as_str() {
        let kept = crate::later::wait_for(&json!({"action": "set", "order": then, "once": {"watch": "install"}}), chrono::Local::now()).await;
        line += &match (kept, crate::system_power::power_request(then)) {
            (Err(why), _) => format!(" {why}"),
            (Ok(_), Some(power)) => format!(" When it's in, your PC {}.", power.deed()),
            (Ok(_), None) if crate::telephone::with_reason(then, "when it is in").is_some() => " I'll call you when it's in.".to_string(),
            (Ok(_), None) => " When it's in, I'll see to the rest.".to_string(),
        };
    }
    Ok(say(&line, &line))
}

fn upper(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// What the window says about the project.
fn describe(project: &Project) {
    let facts = [project.repo.clone(), project.language.clone(), format!("{} stars", crate::disk_map::group(project.stars))];
    set_view(|v| {
        v.title = project.title().to_string();
        v.project = facts.into_iter().filter(|f| !f.is_empty()).collect();
        v.about = project.about.clone();
    });
}

/// The installation, in the background; how it ended is told.
fn begin(project: Project, at_work: AtWork) {
    github_build::DECLINED.store(false, Ordering::Release);
    let job = tokio::spawn(async move {
        let _at_work = at_work;
        let title = project.title().to_string();
        let (state, line, app) = match install(&project).await {
            Ok(app) => (State::Done, ready(&app), Some(Installed { said: project.said.clone(), ..app })),
            Err(why) => (State::Failed, format!("I cannot install {title}, Sir: {}.", why.trim_end_matches('.')), None),
        };
        if let Some(app) = &app {
            if let Err(e) = crate::kit::put(KIND, &app.repo, &json!(app)) {
                tracing::warn!("[GITHUB] The installation was not noted: {e}");
            }
        }
        tracing::info!("[GITHUB] {line}");
        set_view(|v| {
            end_step(v, state);
            (v.state, v.outcome, v.installed) = (state, line.clone(), app);
        });
        // ("Open <name>" finds it from now on. After the end: a STOP now has nothing to stop.)
        if state == State::Done {
            let _ = aside(crate::appindex::rebuild).await;
        }
        crate::announcements::say(line);
    });
    *lock(&JOB) = Some(job.abort_handle());
}

/// What he says of a program that is in.
fn ready(app: &Installed) -> String {
    // ("jq-1.8.2" is version 1.8.2; a date and a commit's name are nothing to be said.)
    let version = app.version.find(|c: char| c.is_ascii_digit()).map_or("", |at| &app.version[at..]);
    let name = if version.contains('.') && version.len() < 14 { format!("{} {version}", app.title) } else { app.title.clone() };
    if app.windowed || app.command.is_empty() {
        return format!("{name} is installed, Sir.");
    }
    // (None of several is called like the project: "inferno-flamegraph", "inferno-diff".)
    let all: Vec<String> = app.files.iter().skip(1).filter_map(|f| f.file_name()).map(|n| n.to_string_lossy().to_string()).collect();
    if all.len() > 1 && plain(&app.command) != plain(&app.title) && all.iter().all(|c| plain(c).contains(&plain(&app.title))) {
        return format!("{name} is installed, Sir. It works in a terminal, where its commands are {}.", crate::briefing::join_and(&all));
    }
    format!("{name} is installed, Sir. It works in a terminal, where you type {}.", app.command)
}

/// Stops the installation: what it started ends (`github_build`), what it left goes (`Spot`).
pub fn stop() -> String {
    if let Some(job) = lock(&JOB).take() {
        job.abort();
    }
    let (title, repo) = view(|v| (v.title.clone(), v.project.first().cloned().unwrap_or_default()));
    let line = if noted(&repo).is_some() { format!("Stopped, Sir. The {title} you had is as it was.") } else { format!("Stopped, Sir. Nothing of {title} stays on the PC.") };
    set_view(|v| {
        end_step(v, State::Stopped);
        (v.state, v.outcome) = (State::Stopped, line.clone());
    });
    line
}

/// Starts what was installed (the window's OPEN key): a program of the terminal in one, with its help.
pub fn start_it(app: &Installed) {
    let Some((program, args)) = app.start.split_first() else { return };
    #[cfg(not(windows))]
    let started = if app.windowed { crate::apps::spawn_detached(program, args) } else { crate::apps::in_terminal(program, &[args, &["--help".to_string()]].concat()) };
    #[cfg(windows)]
    let started = if app.windowed { crate::platform::open(program) } else { std::process::Command::new("cmd").args(["/c", "start", "", "cmd", "/k", program]).args(args).arg("--help").spawn().map(drop).map_err(|e| e.to_string()) };
    if let Err(e) = started {
        crate::announcements::say(format!("{} did not start, Sir: {e}.", app.title));
    }
}

// --------------------------------------------------------------------------------- ways ----

/// What he says of a file that holds only the source: no reason of its own, the source is next.
const NO_PROGRAM: &str = "there is no program for this PC in it";

/// Puts the project on the PC, the first way that works; else why none does.
async fn install(project: &Project) -> Result<Installed, String> {
    step("Looking at its releases");
    let releases = find::releases(&project.repo).await?;
    let files = release::choose(&releases, &project.repo, HERE);
    let best = files.first().map_or(0, |f| f.0);
    let (sure, guesses): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| f.0 >= SURE);
    let mut why: Option<String> = None;
    // (One far behind the best is another program of the same release.)
    for (_, tag, asset) in sure.iter().filter(|f| f.0 + 15 >= best).take(3) {
        match from_file(project, tag, asset).await {
            Ok(app) => return Ok(app),
            Err(e) => {
                failed(&e);
                why = why.or(Some(e).filter(|e| e != NO_PROGRAM));
            }
        }
    }
    step("Looking for it among the system's packages");
    let readme = find::readme(&project.repo).await;
    match from_packages(project, &readme).await {
        Ok(Some(app)) => return Ok(app),
        Ok(None) => detail("They do not have it"),
        // (That way is open: it was the password, or the network.)
        Err(e) => {
            failed(&e);
            why = Some(e);
        }
    }
    for (_, tag, asset) in guesses.iter().take(2) {
        match from_file(project, tag, asset).await {
            Ok(app) => return Ok(app),
            // (It was a guess: why it was no good says nothing of the project.)
            Err(e) => failed(&e),
        }
    }
    // Made for other systems alone, and its makers do not speak of this one: no use building it.
    let others = release::made_for(&releases, &project.repo);
    let here = if cfg!(windows) { "Windows" } else { "Linux" };
    if !others.is_empty() && !others.contains(&here) && !readme.to_lowercase().contains(&here.to_lowercase()) {
        return Err(format!("its makers offer it for {} only", crate::briefing::join_and(&others.iter().map(|o| o.to_string()).collect::<Vec<_>>())));
    }
    match from_source(project, &releases).await {
        Ok(app) => Ok(app),
        Err(e) => {
            failed(&e);
            // (What went wrong with its own file says more than that its source is no use either.)
            Err(why.unwrap_or(e))
        }
    }
}

/// Where a job downloads and builds; gone when it is over.
struct Work(PathBuf);

impl Work {
    fn new(project: &Project) -> Result<Self, String> {
        // (Not the temporary folder: on Linux that is memory, and a build takes gigabytes.)
        let base = if cfg!(windows) { std::env::temp_dir() } else { std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| crate::apps::home_dir().map(|h| h.join(".cache"))).ok_or("there is no home folder")? };
        let dir = base.join("jai-github").join(folder_name(project));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{} cannot be written ({e})", dir.display()))?;
        Ok(Self(dir))
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The name of a project's folder: its title, with nothing a path reads as something else.
fn folder_name(project: &Project) -> String {
    let name: String = project.title().chars().map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' }).collect();
    let name = name.trim_matches('.').to_lowercase();
    if name.is_empty() { "project".into() } else { name }
}

/// The program's own folder. An older version stands aside until the new one is proven, and
/// comes back when that fails or is stopped.
struct Spot {
    folder: PathBuf,
    old: Option<PathBuf>,
    kept: bool,
}

impl Spot {
    fn take(project: &Project) -> Result<Self, String> {
        let home = crate::apps::home_dir().ok_or("there is no home folder")?;
        #[cfg(windows)]
        let base = std::env::var_os("LOCALAPPDATA").map_or_else(|| home.join("AppData").join("Local"), PathBuf::from).join("Programs");
        #[cfg(not(windows))]
        let base = home.join(".local").join("opt");
        Self::take_in(&base, project)
    }

    fn take_in(base: &Path, project: &Project) -> Result<Self, String> {
        let ours = |dir: &Path| std::fs::read_to_string(dir.join(MARK_FILE)).is_ok_and(|repo| repo.trim().eq_ignore_ascii_case(&project.repo));
        let name = folder_name(project);
        // (The one it stands in; else a free one: a folder of Sir's, or another project's of the
        // same name, is left alone.)
        let folders = [base.join(&name), base.join(format!("{name}-{}", project.owner().to_lowercase()))];
        let folder = folders.iter().find(|dir| ours(dir)).or(folders.iter().find(|dir| !dir.exists())).cloned().ok_or_else(|| format!("{} holds something else already", folders[0].display()))?;
        let old = folder.with_file_name(format!("{}.old", folder.file_name().unwrap_or_default().to_string_lossy()));
        let fault = |e: std::io::Error| format!("{} cannot be written ({e})", folder.display());
        // (What a crash left: the old version is the good one.)
        if old.exists() && ours(&old) {
            if folder.exists() {
                std::fs::remove_dir_all(&folder).map_err(fault)?;
            }
            std::fs::rename(&old, &folder).map_err(fault)?;
        }
        let before = folder.exists();
        if before {
            std::fs::rename(&folder, &old).map_err(fault)?;
        }
        let spot = Self { folder, old: before.then_some(old), kept: false };
        std::fs::create_dir_all(&spot.folder).and_then(|()| std::fs::write(spot.folder.join(MARK_FILE), &project.repo)).map_err(|e| format!("{} cannot be written ({e})", spot.folder.display()))?;
        Ok(spot)
    }
}

impl Drop for Spot {
    fn drop(&mut self) {
        if !self.kept {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
        if let Some(old) = &self.old {
            let _ = if self.kept { std::fs::remove_dir_all(old) } else { std::fs::rename(old, &self.folder) };
        }
    }
}

/// Runs what would hold up the others on a thread of its own.
pub(crate) async fn aside<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
    tokio::task::spawn_blocking(f).await.map_err(|e| e.to_string())
}

/// A release's file: downloaded, checked against GitHub's own checksum, unpacked and set up.
async fn from_file(project: &Project, tag: &str, asset: &Asset) -> Result<Installed, String> {
    let kind = release::kind(&asset.name).ok_or("that file is no program")?;
    let work = Work::new(project)?;
    let file = work.0.join(Path::new(&asset.name).file_name().ok_or("that file has no name")?);
    download(asset, &file).await?;
    #[cfg(windows)]
    if matches!(kind, Kind::Setup | Kind::Msi) {
        return setup(project, tag, kind, &file).await;
    }
    if kind == Kind::Flatpak {
        step("Installing the Flatpak");
        let before = flatpaks(&["--user"]).await;
        run("flatpak", &["install", "--user", "--noninteractive", "-y", &file.display().to_string()], None, &[]).await?;
        // (The one that came with it. One that was here before is Sir's, unless he noted it himself.)
        let own = noted(&project.repo).map(|a| a.package);
        let id = flatpaks(&["--user"]).await.into_iter().find(|id| !before.contains(id) || Some(id) == own.as_ref()).ok_or("it is here already, as a Flatpak")?;
        return Ok(flatpak(project, tag, &id));
    }
    let spot = Spot::take(project)?;
    step("Unpacking it");
    unpack(&file, kind, &spot.folder).await?;
    // (A source has scripts as well, and none of them is the program.)
    let inside = release::files(&spot.folder);
    if kind == Kind::Archive && !inside.iter().any(|f| release::is_program(f)) {
        let depth = |f: &PathBuf| f.strip_prefix(&spot.folder).map_or(9, |p| p.components().count());
        let top: Vec<String> = inside.iter().filter(|f| depth(f) <= 2).filter_map(|f| f.file_name()).map(|n| n.to_string_lossy().to_string()).collect();
        if github_build::recipe(&top, project.name()).is_ok() {
            return Err(NO_PROGRAM.into());
        }
    }
    set_up(project, tag, spot, Built::default(), &asset.name).await
}

async fn download(asset: &Asset, to: &Path) -> Result<(), String> {
    let all = spoken_size(asset.size);
    step(format!("Downloading {all} from GitHub"));
    detail(&asset.name);
    let last = Mutex::new((Instant::now(), 0u64));
    let got = |here: u64, size: Option<u64>| {
        let mut last = lock(&last);
        let speed = here.saturating_sub(last.1) as f64 / last.0.elapsed().as_secs_f64().max(0.1);
        *last = (Instant::now(), here);
        share(here as f32 / size.unwrap_or(asset.size).max(1) as f32);
        detail(format!("{}: {} of {all}, {} a second", asset.name, spoken_size(here), spoken_size(speed as u64)));
    };
    crate::models::download_to(&find::HTTP, &asset.url, to, Some(asset.size), &got).await.map_err(|e| format!("the download broke off ({e})"))?;
    share(1.0);
    detail(format!("{}: {all}", asset.name));
    if let Some(published) = asset.sha256.clone() {
        step("Checking the download");
        let file = to.to_path_buf();
        if aside(move || crate::installer::sha256(&file)).await?? != published {
            return Err("the file that came is not the one GitHub published".into());
        }
    }
    Ok(())
}

/// Puts a downloaded file's content into the program's folder.
async fn unpack(file: &Path, kind: Kind, into: &Path) -> Result<(), String> {
    let path = file.display().to_string();
    let name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
    let own = into.join(release::command_name(&name));
    let keep = |from: &Path| std::fs::copy(from, &own).map(drop).map_err(|e| format!("{} cannot be written ({e})", own.display())).and_then(|()| runnable(&own));
    match kind {
        Kind::AppImage => {
            runnable(file)?;
            // Its files, not the image: an image runs only where FUSE is, its files everywhere.
            if run(&path, &["--appimage-extract"], Some(into), &[]).await.is_err() || !into.join("squashfs-root").join("AppRun").exists() {
                let _ = std::fs::remove_dir_all(into.join("squashfs-root"));
                keep(file)?;
            }
        }
        Kind::Program if cfg!(windows) => std::fs::copy(file, own.with_extension("exe")).map(drop).map_err(|e| e.to_string())?,
        Kind::Program => keep(file)?,
        Kind::Packed => {
            let tool = match name.rsplit('.').next().unwrap_or("") {
                "gz" => "gzip",
                "xz" => "xz",
                "zst" => "zstd",
                _ => "bzip2",
            };
            run(tool, &["-d", &path], None, &[]).await?;
            let plain_file = file.with_extension("");
            let own = into.join(release::command_name(&plain_file.file_name().unwrap_or_default().to_string_lossy()));
            std::fs::copy(&plain_file, &own).map_err(|e| e.to_string())?;
            runnable(&own)?;
        }
        _ => {
            untar(&path, into).await?;
            // A .deb holds its files in an archive of its own.
            let inner = std::fs::read_dir(into).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("data.tar")));
            if let Some(inner) = inner {
                untar(&inner.display().to_string(), into).await?;
                let _ = std::fs::remove_file(inner);
            }
            // An archive around an AppImage.
            let image = release::files(into).into_iter().find(|p| release::is_appimage(p));
            if let Some(image) = image {
                runnable(&image)?;
                if run(&image.display().to_string(), &["--appimage-extract"], Some(into), &[]).await.is_ok() && into.join("squashfs-root").join("AppRun").exists() {
                    let _ = std::fs::remove_file(image);
                }
            }
        }
    }
    Ok(())
}

async fn untar(archive: &str, into: &Path) -> Result<(), String> {
    let into = into.display().to_string();
    #[cfg(windows)]
    let tar = crate::installer::tar().display().to_string();
    // (libarchive's tar reads every kind here; where it is missing, the system's reads the usual.)
    #[cfg(not(windows))]
    let tar = if crate::apps::which("bsdtar").is_some() { "bsdtar" } else { "tar" }.to_string();
    if cfg!(not(windows)) && tar == "tar" && archive.ends_with(".zip") {
        return run("unzip", &["-q", archive, "-d", &into], None, &[]).await.map(drop);
    }
    run(&tar, &["-xf", archive, "-C", &into], None, &[]).await.map(drop).map_err(|e| format!("it could not be unpacked: {e}"))
}

// ------------------------------------------------------------------------------ setting up ----

/// The program is in its folder: it is found there, tried, and given its launcher and its place
/// in the menu.
async fn set_up(project: &Project, version: &str, mut spot: Spot, built: Built, asset: &str) -> Result<Installed, String> {
    step("Setting it up");
    let folder = spot.folder.clone();
    let files = release::files(&folder);
    let app_run = folder.join("squashfs-root").join("AppRun");
    let mut programs = if built.programs.is_empty() && built.start.is_none() { release::programs(&folder, &project.repo, asset) } else { built.programs };
    for program in &programs {
        runnable(program)?;
    }
    let image = app_run.exists();
    let (start, home) = match &built.start {
        Some((line, home)) => (line.clone(), Some(home.clone())),
        None if image => (vec![app_run.display().to_string()], None),
        None => (vec![programs.first().ok_or(NO_PROGRAM)?.display().to_string()], None),
    };
    let libraries = match programs.first() {
        Some(main) => missing_libraries(main, &files, image).await?,
        None => Vec::new(),
    };
    #[cfg(not(windows))]
    let (entry, words) = {
        let entry = release::menu_file(&files, &project.repo);
        let words = entry.as_ref().and_then(|e| std::fs::read_to_string(e).ok());
        (entry, words)
    };
    #[cfg(not(windows))]
    let windowed = match &words {
        Some(words) => release::entry_value(words, "Terminal") != Some("true"),
        None => image || (!project.of_the_terminal() && programs.first().is_some_and(|p| release::draws(p))),
    };
    #[cfg(windows)]
    let windowed = programs.first().is_some_and(|p| release::draws(p));
    if !windowed && !image {
        try_it(&start, home.as_deref(), &libraries).await?;
    }
    // The word it is called by: its own file's, for an AppImage the one its menu entry names.
    let file_word = |p: &Path| release::command_name(&p.file_name().unwrap_or_default().to_string_lossy());
    #[cfg(not(windows))]
    let named = words.as_deref().filter(|_| image).and_then(|w| release::entry_value(w, "Exec")).and_then(|e| e.split_whitespace().next()).map(|p| file_word(Path::new(p.trim_matches('"')))).filter(|n| !n.eq_ignore_ascii_case("apprun"));
    #[cfg(windows)]
    let named: Option<String> = None;
    let word = named.unwrap_or_else(|| match (&built.start, image) {
        (None, false) => programs.first().map(|p| file_word(p)).unwrap_or_default(),
        (None, true) => release::command_name(asset).to_lowercase(),
        _ => folder_name(project),
    });
    let mut app = Installed { repo: project.repo.clone(), title: project.title().to_string(), version: version.to_string(), way: Way::Folder, windowed, files: vec![folder.clone()], ..Installed::default() };
    // ("Telegram" is the program of "tdesktop": its file bears the name its makers' words use.)
    if windowed && word.starts_with(char::is_uppercase) && format!("{} {}", project.about, project.repo).split(|c: char| !c.is_alphanumeric()).any(|w| w.eq_ignore_ascii_case(&word)) {
        app.title = word.clone();
    }
    #[cfg(not(windows))]
    {
        let launch = |word: &str, start: &[String], home: Option<&Path>| -> Result<(String, PathBuf), String> {
            let bin = crate::apps::home_dir().ok_or("there is no home folder")?.join(".local").join("bin");
            let name = free_word(word, &bin, &project.repo);
            let path = bin.join(&name);
            std::fs::create_dir_all(&bin).and_then(|()| std::fs::write(&path, release::launcher(&project.repo, start, &libraries, home))).map_err(|e| format!("{} cannot be written ({e})", path.display()))?;
            runnable(&path)?;
            Ok((name, path))
        };
        let (name, path) = launch(&word, &start, home.as_deref())?;
        app.start = vec![path.display().to_string()];
        app.command = name;
        app.files.push(path.clone());
        // Its other commands beside the main one ("uvx" beside "uv"), where no one has the word yet.
        if !windowed && !image && programs.len() > 1 {
            let main = programs.remove(0);
            for other in programs.iter().filter(|p| p.parent() == main.parent() && (!release::is_script(p) || p.parent().is_some_and(|d| d.ends_with("bin")))).take(6) {
                let word = file_word(other);
                if crate::apps::which(&word).is_none_or(|p| is_his_launcher(&p, &project.repo)) {
                    app.files.push(launch(&word, &[other.display().to_string()], None)?.1);
                }
            }
        }
        if windowed {
            // (Its own menu entry writes its name as its makers do: "LocalSend".)
            if let Some(name) = words.as_deref().and_then(|w| release::entry_value(w, "Name")) {
                app.title = name.to_string();
            }
            let dir = crate::installer::data_home().ok_or("there is no home folder")?.join("applications");
            let id = entry.as_ref().and_then(|e| e.file_stem()).map_or_else(|| app.command.clone(), |s| s.to_string_lossy().to_string());
            // (An entry in Sir's folder hides the system's or a Flatpak's of the same id.)
            let file = format!("{id}.desktop");
            let taken = crate::appindex::menu_folders().iter().filter(|d| **d != dir).any(|d| d.join(&file).exists()) || std::fs::read_to_string(dir.join(&file)).is_ok_and(|t| !t.contains(&path.display().to_string()));
            let id = if taken { format!("{id}-github") } else { id };
            let root = if image { folder.join("squashfs-root") } else { folder.clone() };
            let icon = release::icon(&root, &files, words.as_deref().and_then(|w| release::entry_value(w, "Icon")), &project.repo);
            let file = dir.join(format!("{id}.desktop"));
            let text = release::menu_entry(words.as_deref(), &app.title, &project.about, false, &path, icon.as_deref());
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&file, text)).map_err(|e| format!("{} cannot be written ({e})", file.display()))?;
            app.files.push(file);
        }
    }
    #[cfg(windows)]
    {
        app.start = start.clone();
        app.command = word.trim_end_matches(".exe").to_string();
        if windowed {
            // (A shortcut of that name that is not his is another program's, or its own setup's.)
            let menu = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs");
            let theirs = |file: PathBuf| file.exists() && noted(&project.repo).is_none_or(|a| !a.files.contains(&file));
            let title = if theirs(menu.join(format!("{}.lnk", app.title))) { format!("{} (GitHub)", app.title) } else { app.title.clone() };
            let exe = PathBuf::from(&start[0]);
            let about = project.about.clone();
            app.files.push(aside(move || crate::installer::shortcut(&exe, &title, &about)).await??);
        } else if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            // (A folder of the user's that is on the PATH of every Windows.)
            let bin = PathBuf::from(local).join("Microsoft").join("WindowsApps");
            app.command = free_word(&app.command, &bin, &project.repo);
            let shim = bin.join(format!("{}.cmd", app.command));
            let line = start.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(" ");
            let home = home.map(|h| format!("@if \"%~1\"==\"\" cd /d \"{}\"\r\n", h.display())).unwrap_or_default();
            std::fs::write(&shim, format!("@rem {}{}\r\n{home}@{line} %*\r\n", release::MARK, project.repo)).map_err(|e| format!("{} cannot be written ({e})", shim.display()))?;
            app.files.push(shim);
        }
        let _ = &mut programs;
    }
    // What an older version left beside it and this one has no more.
    if let Some(before) = noted(&project.repo).filter(|b| b.way == Way::Folder) {
        for gone in before.files.iter().skip(1).filter(|f| !app.files.contains(f)) {
            take_off(gone, &project.repo);
        }
    }
    spot.kept = true;
    Ok(app)
}

/// The launcher's name: the program's, unless that word is Sir's, the system's or another
/// project's already.
fn free_word(word: &str, bin: &Path, repo: &str) -> String {
    let word: String = word.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+') { c } else { '-' }).collect();
    let word = if word.trim_matches(['-', '.']).is_empty() { "program".to_string() } else { word };
    let free = |word: &String| {
        let here = bin.join(if cfg!(windows) { format!("{word}.cmd") } else { word.clone() });
        if here.exists() { is_his_launcher(&here, repo) } else { crate::apps::which(word).is_none() }
    };
    let with_maker = format!("{word}-{}", repo.replace('/', "-").to_lowercase());
    [word.clone(), format!("{word}-github")].into_iter().find(free).unwrap_or(with_maker)
}

/// Whether a file is a launcher he wrote for this project.
fn is_his_launcher(file: &Path, repo: &str) -> bool {
    std::fs::read_to_string(file).is_ok_and(|t| t.lines().take(3).any(|l| l.split_once(release::MARK).is_some_and(|(_, whose)| whose.trim().eq_ignore_ascii_case(repo))))
}

/// Takes away a launcher or a menu entry he wrote, while it is still his.
fn take_off(file: &Path, repo: &str) {
    if file.extension().is_some_and(|e| e == "desktop" || e == "lnk") || is_his_launcher(file, repo) {
        let _ = std::fs::remove_file(file);
    }
}

/// The folders in the program's own files that hold libraries the system lacks; an error where
/// one is nowhere, or the system is older than the one it was built on.
async fn missing_libraries(program: &Path, files: &[PathBuf], image: bool) -> Result<Vec<PathBuf>, String> {
    if cfg!(windows) || release::is_script(program) {
        return Ok(Vec::new());
    }
    let Ok(out) = crate::shell::run_helper(Path::new("ldd"), [program], None, &[], Duration::from_secs(15)).await else { return Ok(Vec::new()) };
    let said = format!("{}\n{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    lacking(&said, files).map(|folders| if image { Vec::new() } else { folders })
}

fn lacking(ldd: &str, files: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    static NEWER: LazyLock<Regex> = LazyLock::new(|| re(r"version `([\w.]+)' not found"));
    if let Some(c) = NEWER.captures(ldd) {
        return Err(format!("it was built for a newer system than this one ({})", c[1].replace('_', " ")));
    }
    let mut folders: Vec<PathBuf> = Vec::new();
    for library in ldd.lines().filter_map(|l| l.trim().strip_suffix("=> not found")).map(str::trim) {
        let own = files.iter().find(|f| f.file_name().is_some_and(|n| n == library)).ok_or_else(|| format!("it needs {library}, which this PC does not have"))?;
        let dir = own.parent().unwrap_or(Path::new("/")).to_path_buf();
        if !folders.contains(&dir) {
            folders.push(dir);
        }
    }
    Ok(folders)
}

/// Starts a program of the terminal for a moment: one that the system cannot run, or that falls
/// over at once, is no good. (What it answers does not matter: not every one knows `--version`.)
async fn try_it(start: &[String], home: Option<&Path>, libraries: &[PathBuf]) -> Result<(), String> {
    let (program, args) = start.split_first().ok_or("there is no program in it")?;
    if let Some(interpreter) = std::fs::read(program).ok().filter(|b| b.starts_with(b"#!")).and_then(|b| String::from_utf8_lossy(b[2..].split(|c| *c == b'\n').next().unwrap_or_default()).split_whitespace().map(str::to_string).find(|w| !w.ends_with("/env") && !w.starts_with('-'))) {
        crate::apps::which(&interpreter).ok_or_else(|| format!("it needs {}, which this PC does not have", interpreter.rsplit('/').next().unwrap_or("")))?;
    }
    detail("Trying whether it starts");
    let mut command = tokio::process::Command::new(program);
    command.args(args).arg("--version").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    if let Some(home) = home {
        command.current_dir(home);
    }
    if !libraries.is_empty() {
        command.env("LD_LIBRARY_PATH", libraries.iter().map(|l| l.display().to_string()).collect::<Vec<_>>().join(":"));
    }
    crate::shell::hide_console(&mut command);
    let child = command.spawn().map_err(|e| format!("it does not start on this PC ({e})"))?;
    // (Still running after a few seconds: it started.)
    let Ok(Ok(ended)) = tokio::time::timeout(Duration::from_secs(6), child.wait_with_output()).await else { return Ok(()) };
    detail("");
    #[cfg(unix)]
    let fell = std::os::unix::process::ExitStatusExt::signal(&ended.status).is_some() || matches!(ended.status.code(), Some(126 | 127));
    // (An entry point or a library that is not there, as Windows counts them.)
    #[cfg(not(unix))]
    let fell = matches!(ended.status.code().map(|c| c as u32), Some(0xC000_0135 | 0xC000_0139 | 0xC000_0005 | 0xC000_001D));
    if fell {
        let said = String::from_utf8_lossy(&ended.stderr).lines().find(|l| !l.trim().is_empty()).map(|l| format!(": {}", crate::crash_guard::clip(l.trim(), 160))).unwrap_or_default();
        return Err(format!("it does not start on this PC{said}"));
    }
    Ok(())
}

// --------------------------------------------------------------------- the system's packages ----

/// The system's packages of this very project in pacman's own words (`-Si`, `-Qi`): the name and
/// the version of the one called like it, else of the one with the shortest name.
#[cfg_attr(windows, allow(dead_code))]
fn package(info: &str, project: &Project) -> Option<(String, String)> {
    let address = |url: &str| url.trim().to_lowercase().trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").trim_end_matches('/').trim_end_matches(".git").to_string();
    let (repo, home) = (format!("github.com/{}", project.repo.to_lowercase()), address(&project.homepage));
    let called = |name: &str| plain(name) == plain(project.title()) || plain(name) == plain(project.name());
    // Another page of the project's own site, or its maker's by the name ("videolan.org/vlc");
    // a site of many makers says nothing.
    let host = |url: &str| url.split('/').next().unwrap_or("").to_string();
    let own_site = |url: &str| {
        let site = host(url);
        let maker = site.rsplit('.').nth(1).unwrap_or("").to_string();
        !matches!(site.as_str(), "github.com" | "gitlab.com" | "codeberg.org" | "sourceforge.net" | "bitbucket.org" | "pypi.org" | "crates.io" | "npmjs.com") && (site == host(&home) || (maker.len() > 3 && plain(project.owner()).contains(&plain(&maker))))
    };
    info.split("\n\n")
        .filter_map(|block| {
            let value = |key: &str| block.lines().find_map(|l| l.strip_prefix(key)?.trim_start().strip_prefix(':').map(|v| v.trim().to_string()));
            let (name, version, url) = (value("Name")?, value("Version")?, address(&value("URL")?));
            (url == repo || (called(&name) && (url == home || own_site(&url)))).then_some((name, version))
        })
        .min_by_key(|(name, _)| (!called(name), name.len()))
}

/// What a program of the system answers, past the window's output (nothing where it is not there).
async fn ask(program: &str, args: &[&str]) -> String {
    let Some(path) = crate::apps::which(program) else { return String::new() };
    let out = crate::shell::run_helper(&path, args, None, &[("LC_ALL".into(), "C".into())], Duration::from_secs(60)).await;
    out.map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default()
}

/// The ids of the Flatpaks that are here (`whose`: ["--user"] for Sir's own alone).
async fn flatpaks(whose: &[&str]) -> Vec<String> {
    let list = ask("flatpak", &[&["list", "--app", "--columns=application"], whose].concat()).await;
    list.lines().map(|l| l.trim().to_string()).collect()
}

/// What the system has of this project already: its package and version, or its Flatpak.
async fn already(project: &Project) -> Option<String> {
    if let Some((name, version)) = package(&ask("pacman", &["-Qi"]).await, project) {
        return Some(format!("{name} {version}"));
    }
    flatpaks(&[]).await.into_iter().find(|id| plain(id.rsplit('.').next().unwrap_or("")) == plain(project.title()) && names(id, project))
}

/// Whether a part of a package's id ("md.obsidian.Obsidian") is this name.
fn holds(id: &str, name: &str) -> bool {
    let name = plain(name);
    !name.is_empty() && id.split('.').map(plain).any(|part| part == name || (name.len() > 3 && part.contains(&name)))
}

/// Whether a package's id names this project: its title or its maker stands in it.
fn names(id: &str, project: &Project) -> bool {
    holds(id, project.title()) || holds(id, project.owner())
}

fn flatpak(project: &Project, version: &str, id: &str) -> Installed {
    Installed { repo: project.repo.clone(), title: project.title().to_string(), version: version.to_string(), way: Way::Flatpak, start: vec!["flatpak".into(), "run".into(), id.to_string()], windowed: true, package: id.to_string(), ..Installed::default() }
}

/// From Flathub, else from the system's own repositories (None: neither has it). What was here
/// before he came is Sir's: it is neither taken over now nor removed later.
#[cfg(not(windows))]
async fn from_packages(project: &Project, readme: &str) -> Result<Option<Installed>, String> {
    static FLATHUB: LazyLock<Regex> = LazyLock::new(|| re(r"flathub\.org/(?:[a-z]{2}(?:-[A-Z]{2})?/)?apps/(?:details/)?([A-Za-z][\w-]*(?:\.[\w-]+){2,})"));
    let own = noted(&project.repo).map(|a| a.package).unwrap_or_default();
    let mut id = FLATHUB.captures_iter(readme).map(|c| c[1].to_string()).find(|id| names(id, project));
    // (Flathub has programs with windows: by the name alone it would be the sister of one for the terminal.)
    if id.is_none() && !project.of_the_terminal() {
        // (The maker's own site; "max.github.io" names GitHub, which half of Flathub's ids do.)
        let site = project.homepage.trim_start_matches("https://").split('/').next().unwrap_or("").rsplit('.').nth(1).filter(|s| !matches!(*s, "github" | "gitlab" | "codeberg" | "sourceforge")).unwrap_or("").to_string();
        // (It finds "OBS Studio" by "obs studio", not by "obs-studio".)
        let found = ask("flatpak", &["search", "--columns=application,name", "--", &project.title().replace(['-', '_'], " ")]).await;
        id = found.lines().filter_map(|l| l.split_once('\t')).find(|(id, name)| plain(name) == plain(project.title()) && (holds(id, project.owner()) || holds(id, &site))).map(|(id, _)| id.trim().to_string());
    }
    if let Some(id) = id.filter(|_| crate::apps::which("flatpak").is_some()) {
        if id != own && flatpaks(&[]).await.contains(&id) {
            return Err("it is here already, from Flathub".into());
        }
        step("Installing it from Flathub");
        let whose = if ask("flatpak", &["remotes", "--system", "--columns=name"]).await.lines().any(|l| l.trim() == "flathub") { "--system" } else { "--user" };
        if whose == "--user" {
            run("flatpak", &["remote-add", "--user", "--if-not-exists", "flathub", "https://dl.flathub.org/repo/flathub.flatpakrepo"], None, &[]).await?;
        }
        run("flatpak", &["install", whose, "--noninteractive", "-y", "--or-update", "flathub", &id], None, &[]).await?;
        return Ok(Some(flatpak(project, "", &id)));
    }
    let Some((name, version)) = package(&ask("pacman", &["-Si"]).await, project) else { return Ok(None) };
    if name != own && !ask("pacman", &["-Qq", "--", &name]).await.is_empty() {
        return Err(format!("it is here already, as the system's package {name}"));
    }
    step(format!("Installing the system's package {name}"));
    github_build::system_install(&[&name]).await?;
    let held = ask("pacman", &["-Ql", "--", &name]).await;
    let paths: Vec<&str> = held.lines().filter_map(|l| l.split_once(' ')).map(|(_, path)| path.trim()).collect();
    let entry = paths.iter().copied().find(|p| p.starts_with("/usr/share/applications/") && p.ends_with(".desktop") && std::fs::read_to_string(p).is_ok_and(|t| release::entry_value(&t, "NoDisplay") != Some("true") && release::entry_value(&t, "Terminal") != Some("true")));
    let commands: Vec<&str> = paths.iter().filter_map(|p| p.strip_prefix("/usr/bin/")).filter(|p| !p.is_empty()).collect();
    let command = commands.iter().copied().find(|c| plain(c) == plain(project.title())).or(commands.first().copied()).unwrap_or("").to_string();
    let start = match entry.and_then(|e| Path::new(e).file_stem()) {
        Some(id) => vec!["gtk-launch".to_string(), id.to_string_lossy().to_string()],
        None => vec![command.clone()],
    };
    Ok(Some(Installed { repo: project.repo.clone(), title: project.title().to_string(), version, way: Way::System, start, command, windowed: entry.is_some(), package: name, ..Installed::default() }))
}

/// From winget, under the id its README names (None: it names none).
#[cfg(windows)]
async fn from_packages(project: &Project, readme: &str) -> Result<Option<Installed>, String> {
    static WINGET: LazyLock<Regex> = LazyLock::new(|| re(r"winget install (?:(?:--id|--exact|-e|--source winget|-s winget)[= ]*)*([A-Za-z0-9][\w+-]*(?:\.[\w+-]+)+)"));
    if crate::apps::which("winget").is_none() {
        return Ok(None);
    }
    let Some(id) = WINGET.captures_iter(readme).map(|c| c[1].to_string()).find(|id| names(id, project)) else { return Ok(None) };
    let own = noted(&project.repo).map(|a| a.package).unwrap_or_default();
    if id != own && ask("winget", &["list", "--id", &id, "-e", "--accept-source-agreements", "--disable-interactivity"]).await.contains(&id) {
        return Err("it is here already, through winget".into());
    }
    step("Installing it with winget");
    run("winget", &["install", "--id", &id, "-e", "--silent", "--accept-source-agreements", "--accept-package-agreements", "--disable-interactivity"], None, &[]).await?;
    Ok(Some(Installed { repo: project.repo.clone(), title: project.title().to_string(), way: Way::System, windowed: !project.of_the_terminal(), package: id, ..Installed::default() }))
}

/// A Windows setup, quietly where its kind is known; Windows itself asks for the administrator.
#[cfg(windows)]
async fn setup(project: &Project, tag: &str, kind: Kind, file: &Path) -> Result<Installed, String> {
    step("Running its setup");
    let path = file.to_path_buf();
    let bytes = aside(move || std::fs::read(path)).await?.map_err(|e| e.to_string())?;
    let holds = |mark: &str| bytes.windows(mark.len()).any(|w| w == mark.as_bytes());
    let quoted = file.display().to_string().replace('\'', "''");
    let (program, args) = match kind {
        Kind::Msi => ("msiexec.exe".to_string(), format!("/i \"{quoted}\" /passive /norestart")),
        _ if holds("Inno Setup") => (quoted, "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART".into()),
        _ if holds("Nullsoft") => (quoted, "/S".into()),
        _ if holds(".wixburn") => (quoted, "/quiet /norestart".into()),
        _ if holds("Squirrel") => (quoted, "--silent".into()),
        _ => (quoted, String::new()),
    };
    detail(if args.is_empty() { "Please go through its window" } else { "Windows may ask for your permission" });
    let list = if args.is_empty() { String::new() } else { format!(" -ArgumentList '{args}'") };
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &format!("$p = Start-Process -FilePath '{program}'{list} -Wait -PassThru; exit $p.ExitCode")], None, &[]).await.map_err(|e| format!("its setup did not finish ({e})"))?;
    Ok(Installed { repo: project.repo.clone(), title: project.title().to_string(), version: tag.to_string(), way: Way::Setup, windowed: !project.of_the_terminal(), ..Installed::default() })
}

// --------------------------------------------------------------------------------- source ----

/// Builds it here from its source, at the newest finished release where it has one.
async fn from_source(project: &Project, releases: &[Release]) -> Result<Installed, String> {
    step("Looking at how it is built");
    let tag = releases.iter().find(|r| !r.early).map(|r| r.tag.clone());
    let at = tag.as_ref().map(|t| format!("?ref={}", urlencoding::encode(t))).unwrap_or_default();
    let root = find::api(&format!("repos/{}/contents/{at}", project.repo)).await?;
    let root: Vec<String> = root.as_array().into_iter().flatten().filter_map(|f| f["name"].as_str().map(str::to_string)).collect();
    let recipe = github_build::recipe(&root, project.name())?;
    let work = Work::new(project)?;
    let source = work.0.join("source");
    step("Fetching its source");
    let address = format!("https://github.com/{}", project.repo);
    if crate::apps::which("git").is_some() {
        let mut args = vec!["-c", "advice.detachedHead=false", "clone", "--depth", "1", "--progress", "--recurse-submodules", "--shallow-submodules"];
        if let Some(tag) = &tag {
            args.extend(["--branch", tag]);
        }
        let to = source.display().to_string();
        args.extend(["--", &address, &to]);
        run("git", &args, None, &[("GIT_TERMINAL_PROMPT", "0")]).await?;
    } else {
        // (shortcut: without git its submodules are missing; enough for most projects)
        let which = tag.as_ref().map_or_else(|| "HEAD".to_string(), |t| format!("refs/tags/{t}"));
        let archive = work.0.join("source.tar.gz");
        crate::models::download_to(&find::HTTP, &format!("{address}/archive/{which}.tar.gz"), &archive, None, &|got, _| detail(spoken_size(got))).await?;
        let into = work.0.join("unpacked");
        std::fs::create_dir_all(&into).map_err(|e| e.to_string())?;
        untar(&archive.display().to_string(), &into).await?;
        let inner = std::fs::read_dir(&into).into_iter().flatten().flatten().next().ok_or("its source is empty")?.path();
        std::fs::rename(inner, &source).map_err(|e| e.to_string())?;
    }
    let spot = Spot::take(project)?;
    let built = github_build::build(recipe, &source, &spot.folder, project).await?;
    set_up(project, tag.as_deref().unwrap_or("newest source"), spot, built, project.name()).await
}

// ------------------------------------------------------------------------------- removing ----

async fn remove(args: &Value) -> Result<String, String> {
    let said = args["target"].as_str().unwrap_or("");
    let app = noted(said).or_else(|| his(said)).ok_or_else(|| format!("I did not install {said}, Sir, so I leave it alone."))?;
    let repo = &app.repo;
    if args["confirmed"] != true {
        let question = format!("Shall I remove {} from this PC, Sir?", app.title);
        crate::ask_first::hold("remove", TOOL, &json!({"action": "remove", "target": repo, "confirmed": true}), &question);
        return Ok(say(&question, &question));
    }
    if running() {
        return Err("An installation is running, Sir. I remove it when that is over.".into());
    }
    match app.way {
        Way::Folder => {
            for (i, file) in app.files.iter().enumerate() {
                // (Only what is still his: the folder with his mark, launchers and entries he wrote.)
                if i == 0 {
                    if std::fs::read_to_string(file.join(MARK_FILE)).is_ok_and(|r| r.trim() == app.repo) {
                        let dir = file.clone();
                        aside(move || std::fs::remove_dir_all(dir)).await?.map_err(|e| format!("{} could not be removed, Sir ({e}).", app.title))?;
                    }
                } else {
                    take_off(file, &app.repo);
                }
            }
        }
        Way::Flatpak => run("flatpak", &["uninstall", "--noninteractive", "-y", &app.package], None, &[]).await.map(drop).map_err(|e| format!("Flatpak did not remove it, Sir: {e}."))?,
        Way::System if cfg!(windows) => run("winget", &["uninstall", "--id", &app.package, "-e", "--silent", "--disable-interactivity"], None, &[]).await.map(drop).map_err(|e| format!("winget did not remove it, Sir: {e}."))?,
        Way::System => run("pkexec", &["/usr/bin/pacman", "-Rns", "--noconfirm", "--", &app.package], None, &[]).await.map(drop).map_err(|e| format!("pacman did not remove it, Sir: {e}."))?,
        Way::Setup => {
            crate::kit::remove(KIND, repo);
            crate::platform::open("ms-settings:appsfeatures")?;
            let line = format!("{} has its own uninstaller, Sir. Windows' list of programs is open.", app.title);
            return Ok(say(&line, &line));
        }
    }
    crate::kit::remove(KIND, repo);
    let _ = aside(crate::appindex::rebuild).await;
    set_view(|v| {
        if v.installed.as_ref().is_some_and(|i| i.repo == app.repo) {
            *v = View::default();
        }
    });
    let line = format!("{} is gone, Sir.", app.title);
    Ok(say(&line, &line))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(said: &str) -> Option<Value> {
        command(&crate::intents::normalize_phrase(said), said)
    }

    /// "Install Blender, then shut down the PC when it's done" installs first, and nothing goes off at once.
    #[test]
    fn an_order_waits_for_the_installation() {
        let read = |said: &str| with_what_follows(said).map(|args| (args["target"].as_str().unwrap_or("").to_string(), args["then"].as_str().unwrap_or("").to_string()));
        for (said, name, then) in [
            ("Install Blender, then shut down the computer when it's done.", "Blender", "shut down the computer"),
            ("Install Blender and then shut down the PC", "Blender", "shut down the PC"),
            ("Install OBS Studio and call me when it's done", "OBS Studio", "call me"),
            ("Install Blender and open it", "Blender", "open Blender"),
            ("Install Blender and tell me when it's done", "Blender", ""),
            ("Installiere Blender und fahr danach den PC runter", "Blender", "fahr den pc runter"),
            ("Install it, then shut down the PC when it's done", "", "shut down the PC"),
        ] {
            assert_eq!(read(said), Some((name.to_string(), then.to_string())), "{said}");
        }
        assert_eq!(with_what_follows("Install it, then shut down the PC").map(|args| args["from"].clone()), Some(json!("screen")));
        for said in ["Install Blender", "Install GIMP and Inkscape", "Install Blender and open Discord", "Install the updates and shut down", "Open Blender and shut down the PC", "How do I install Blender and then uninstall it?"] {
            assert_eq!(read(said), None, "{said}");
        }
    }

    #[test]
    fn an_order_for_the_installer_is_read_in_both_languages() {
        let _kit = crate::kit::test_lock();
        let to = |what: &str| Some(json!({"action": "install", "target": what}));
        let from = |what: &str| Some(json!({"action": "install", "from": what}));
        for (said, wanted) in [
            ("Install that on my screen", from("screen")),
            ("JAI, install the program on my screen for me, please", from("screen")),
            ("install what's on my screen", from("screen")),
            ("can you set this up for me", from("screen")),
            ("Installiere das auf meinem Bildschirm", from("screen")),
            ("Installier mir das Programm auf dem Bildschirm", from("screen")),
            ("install the link I copied", from("clipboard")),
            ("install the address in my clipboard", from("clipboard")),
            ("install local send from GitHub", to("local send")),
            ("install local send from get hub", to("local send")),
            ("get me ripgrep from github and install it", to("ripgrep")),
            ("install the github project called local send", to("local send")),
            ("installiere local send von GitHub", to("local send")),
            ("install localsend/localsend", to("localsend/localsend")),
            ("install the repo BurntSushi/ripgrep from github", to("BurntSushi/ripgrep")),
            ("get BurntSushi/ripgrep from github", to("BurntSushi/ripgrep")),
            ("install it on my screen", from("screen")),
            ("how far is the installation?", Some(json!({"action": "status"}))),
            ("wie weit ist die Installation", Some(json!({"action": "status"}))),
            ("stop the installation", Some(json!({"action": "stop"}))),
            ("brich die Installation ab", Some(json!({"action": "stop"}))),
            ("show me the installer", Some(json!({"action": "show"}))),
            ("what have you installed?", Some(json!({"action": "list"}))),
        ] {
            assert_eq!(read(said), wanted, "{said}");
        }
        let link = |repo: &str, asked: bool| Some(json!({"action": "install", "target": repo, "asked": asked}));
        assert_eq!(read("install https://github.com/BurntSushi/ripgrep"), link("BurntSushi/ripgrep", false));
        assert_eq!(read("download https://github.com/BurntSushi/ripgrep for me"), link("BurntSushi/ripgrep", false));
        assert_eq!(read("kannst du https://github.com/BurntSushi/ripgrep installieren"), link("BurntSushi/ripgrep", false));
        assert_eq!(read("https://github.com/localsend/localsend"), link("localsend/localsend", true), "the address alone is asked about");
        assert_eq!(read("install https://example.com/tool"), Some(json!({"action": "install", "elsewhere": true})));
        // What only sounds like it.
        for said in ["open https://github.com/BurntSushi/ripgrep", "don't install https://github.com/max/tool", "is https://github.com/max/tool easy to install?", "installiere https://github.com/max/tool nicht", "set up 24/7", "get 1/2", "get milk/bread", "install the", "how far is the download", "install the updates", "installiere die Updates", "how do I install rust", "what does install mean", "install this theme", "watch the releases of ripgrep", "uninstall vlc", "remove the last note", "update yourself", "what did you do", "show me the installed apps"] {
            assert_eq!(read(said), None, "{said}");
        }
    }

    #[test]
    fn a_bare_name_is_a_project_but_his_own_things_are_none() {
        for (said, name) in [("install local send", "local send"), ("install the program ripgrep on my pc", "ripgrep"), ("installiere obsidian", "obsidian"), ("install yt-dlp", "yt-dlp"), ("local send installieren", "local send"), ("Install Notepad++.", "notepad plus plus")] {
            assert_eq!(by_name_alone(&crate::intents::normalize_phrase(said), said), Some(json!({"action": "install", "target": name})), "{said}");
        }
        assert_eq!(read("install notepad++ from github"), Some(json!({"action": "install", "target": "notepad plus plus"})));
        for said in ["install the updates", "install the lamp in the kitchen", "install linux", "install a new theme", "install something", "install them", "install the media tools", "installiere die Treiber", "install", "install it and then tell me how the weather is", "wie kann ich Fenster installieren", "eine Lampe installieren"] {
            assert_eq!(by_name_alone(&crate::intents::normalize_phrase(said), said), None, "{said}");
        }
    }

    #[test]
    fn what_he_installed_is_removed_and_updated_by_its_name() {
        let _kit = crate::kit::test_lock();
        let app = Installed { repo: "max/local-tool".into(), title: "Local Tool".into(), command: "ltool".into(), said: "my helper".into(), ..Installed::default() };
        crate::kit::put(KIND, &app.repo, &json!(app)).unwrap();
        let bare = |said: &str| by_name_alone(&crate::intents::normalize_phrase(said), said);
        for said in ["uninstall local tool", "remove the program ltool again", "deinstalliere Local Tool", "Uninstall my helper.", "uninstall the local tool app from my pc", "delete Local Tool Desktop"] {
            assert_eq!(read(said), Some(json!({"action": "remove", "target": "max/local-tool"})), "{said}");
        }
        assert_eq!(read("update local tool"), Some(json!({"action": "install", "target": "max/local-tool"})));
        assert_eq!(bare("uninstall it"), Some(json!({"action": "remove", "target": "max/local-tool"})), "what came last");
        for said in ["uninstall another tool", "remove it", "delete the local file"] {
            assert_eq!(read(said), None, "{said}");
        }
        // Of one he did not bring he says so himself: the model would say it is done.
        assert_eq!(bare("uninstall another tool"), Some(json!({"action": "remove", "target": "another tool"})));
        assert_eq!(bare("remove another tool"), None);
        crate::kit::remove(KIND, &app.repo);
        assert_eq!(read("uninstall local tool"), None, "gone, it is no longer his");
        assert_eq!(bare("uninstall it"), None);
    }

    #[test]
    fn the_systems_own_package_is_known_by_the_projects_address() {
        let project = Project { repo: "max/Fast-Tool".into(), homepage: "https://www.fast-tool.example/".into(), ..Project::default() };
        let block = |name: &str, url: &str| format!("Repository      : extra\nName            : {name}\nVersion         : 1.2-1\nURL             : {url}\nDepends On      : glibc");
        let info = |blocks: &[String]| blocks.join("\n\n");
        let of = |text: String| package(&text, &project).map(|(name, _)| name);
        assert_eq!(package(&info(&[block("other", "https://github.com/max/other"), block("fast-tool", "https://github.com/Max/Fast-Tool.git")]), &project), Some(("fast-tool".into(), "1.2-1".into())));
        assert_eq!(of(info(&[block("fast-tool-docs", "https://github.com/max/fast-tool"), block("fasttool", "https://fast-tool.example")])), Some("fasttool".into()), "the one called like it");
        assert_eq!(of(info(&[block("something", "https://fast-tool.example")])), None, "its homepage alone is another package's as well");
        assert_eq!(of(info(&[block("fast-tool", "https://github.com/other/fast-tool")])), None, "another maker's of the same name");
        assert_eq!(of(info(&[block("fast-tool", "https://www.fast-tool.example/linux/")])), Some("fast-tool".into()), "another page of its own site");
        assert_eq!(of(String::new()), None);
        // Its maker's site, where the project names none.
        let maker = |repo: &str, homepage: &str, url: &str| package(&block("tool", url), &Project { repo: repo.into(), homepage: homepage.into(), ..Project::default() }).is_some();
        assert!(maker("Mustermann-Labs/tool", "", "https://www.mustermann.example/tool/"));
        assert!(!maker("max/tool", "", "https://www.mustermann.example/tool/"));
        assert!(!maker("max/tool", "https://gitlab.com/max/tool", "https://gitlab.com/other/tool"), "a site of many makers");
    }

    #[test]
    fn a_library_that_is_missing_is_named_or_found_in_its_own_files() {
        let files = ["/opt/tool/lib/libown.so.1", "/opt/tool/bin/tool"].map(PathBuf::from);
        assert_eq!(lacking("\tlibc.so.6 => /usr/lib/libc.so.6 (0x00007f)\n\tlibown.so.1 => not found", &files), Ok(vec![PathBuf::from("/opt/tool/lib")]));
        assert_eq!(lacking("\tlibc.so.6 => /usr/lib/libc.so.6 (0x00007f)", &files), Ok(Vec::new()));
        assert_eq!(lacking("\tstatically linked", &files), Ok(Vec::new()));
        assert!(lacking("\tlibodd.so.4 => not found", &files).is_err_and(|e| e == "it needs libodd.so.4, which this PC does not have"));
        assert!(lacking("./tool: /usr/lib/libc.so.6: version `GLIBC_2.99' not found (required by ./tool)", &files).is_err_and(|e| e.contains("GLIBC 2.99")));
    }

    #[test]
    fn the_version_before_comes_back_unless_the_new_one_is_proven() {
        let base = std::env::temp_dir().join(format!("jai-spot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let project = Project { repo: "max/Tool".into(), ..Project::default() };
        let own = base.join("tool");
        let holds = |text: &str| std::fs::read_to_string(own.join("program")).is_ok_and(|t| t == text);
        let write = |text: &str, kept: bool| {
            let mut spot = Spot::take_in(&base, &project).unwrap();
            assert_eq!(spot.folder, own);
            std::fs::write(own.join("program"), text).unwrap();
            spot.kept = kept;
        };
        write("one", false);
        assert!(!own.exists(), "nothing stays of one that failed");
        write("one", true);
        assert!(holds("one"));
        write("two", false);
        assert!(holds("one"), "the version before is back");
        write("two", true);
        assert!(holds("two") && !base.join("tool.old").exists());
        // (A crash left both: the old one is the good one.)
        std::fs::rename(&own, base.join("tool.old")).unwrap();
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join(MARK_FILE), &project.repo).unwrap();
        write("three", false);
        assert!(holds("two"));
        // A folder of Sir's own, and another project's, are left alone.
        std::fs::remove_file(own.join(MARK_FILE)).unwrap();
        let spot = Spot::take_in(&base, &project).unwrap();
        assert_eq!(spot.folder, base.join("tool-max"));
        drop(spot);
        assert!(holds("two"));
        // (Once it stands there it stays there, though the other name is free by now.)
        Spot::take_in(&base, &project).unwrap().kept = true;
        std::fs::remove_dir_all(&own).unwrap();
        assert_eq!(Spot::take_in(&base, &project).unwrap().folder, base.join("tool-max"));
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_launcher_is_his_only_for_the_very_project_it_names() {
        let bin = std::env::temp_dir().join(format!("jai-words-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&bin);
        std::fs::create_dir_all(&bin).unwrap();
        let file = |word: &str| bin.join(if cfg!(windows) { format!("{word}.cmd") } else { word.to_string() });
        let write = |word: &str, repo: &str| std::fs::write(file(word), format!("#!/bin/sh\n# {}{repo}\n", release::MARK)).unwrap();
        assert_eq!(free_word("jai lab tool", &bin, "max/tool"), "jai-lab-tool");
        write("jai-lab-tool", "xmax/tool");
        assert!(is_his_launcher(&file("jai-lab-tool"), "xmax/tool") && !is_his_launcher(&file("jai-lab-tool"), "max/tool"));
        assert_eq!(free_word("jai-lab-tool", &bin, "xmax/tool"), "jai-lab-tool", "his own, written anew");
        assert_eq!(free_word("jai-lab-tool", &bin, "max/tool"), "jai-lab-tool-github");
        write("jai-lab-tool-github", "erika/tool");
        assert_eq!(free_word("jai-lab-tool", &bin, "max/tool"), "jai-lab-tool-max-tool", "a third project's has both words");
        // Only his own is taken away again.
        take_off(&file("jai-lab-tool"), "max/tool");
        assert!(file("jai-lab-tool").exists());
        take_off(&file("jai-lab-tool"), "xmax/tool");
        assert!(!file("jai-lab-tool").exists());
        std::fs::remove_dir_all(&bin).unwrap();
        // A package's id names the project or its maker by a whole word, or by one long enough.
        let of = |repo: &str, id: &str| names(id, &Project { repo: repo.into(), ..Project::default() });
        assert!(of("obsidianmd/obsidian", "md.obsidian.Obsidian") && of("max/go", "org.example.go"));
        assert!(!of("max/go", "org.gnome.Gorilla") && !of("erika/tool", "org.example.Player"));
    }

    #[test]
    fn he_tells_how_it_is_started_and_how_far_it_is() {
        let app = |version: &str, command: &str, windowed: bool| Installed { title: "Tool".into(), version: version.into(), command: command.into(), windowed, ..Installed::default() };
        assert_eq!(ready(&app("v2.1.0", "tool", true)), "Tool 2.1.0 is installed, Sir.");
        assert_eq!(ready(&app("tool-1.8.2", "tool-github", false)), "Tool 1.8.2 is installed, Sir. It works in a terminal, where you type tool-github.");
        assert_eq!(ready(&app("newest source", "", false)), "Tool is installed, Sir.");
        let _view = lock(&VIEW_TESTS);
        set_view(|v| *v = View { title: "Tool".into(), state: State::Working, ..View::default() });
        step("Looking at its releases");
        step("Downloading 60 MB from GitHub");
        share(0.474);
        assert_eq!(status(), "Tool, Sir: downloading 60 MB from GitHub, 47 percent.");
        assert_eq!(view(|v| v.steps[0].state), State::Done);
        // The order is taken back in the middle of it: the window does not go on.
        drop(AtWork);
        assert_eq!(view(|v| (v.state, v.steps[1].state)), (State::Stopped, State::Stopped));
        assert_eq!(status(), "That was cut off, Sir. Nothing was installed.");
        set_view(|v| *v = View::default());
        assert_eq!(status(), "Nothing is being installed, Sir.");
    }
}
