//! The Settings Atlas (`pc_setting`): the desktop's settings Sir names in a sentence ("move my
//! taskbar to the top", "make my terminal font 14", "Nachtlicht an"), changed in a moment and
//! without the language model. Each is a recipe kept as data (`assets/pc_settings.json`): where
//! the setting lives, the words that name it and its values. He reads the old value, writes the
//! new one, lets the desktop take it, reads it back, and keeps the old one for "undo that".
//!
//! A value is always one of the recipe's own (a word of its list, a number in its range) and every
//! command is a list of arguments, never a shell line, so no sentence can add a command.

use crate::pattern::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

pub const TOOL: &str = "pc_setting";

/// Where a setting is kept.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Store {
    /// A property of every Plasma panel ("location", "hiding", …).
    Panel { property: String },
    /// A setting of every Plasma widget `plugin` in the panels.
    Widget { plugin: String, group: String, key: String },
    /// A key of a KDE config file.
    Kconfig { file: String, group: String, key: String },
    /// A key of Konsole's default profile; `field`: its place in a comma list (a font's size: 1).
    Konsole { group: String, key: String, field: usize },
    /// A "key value" line of a config file (kitty's).
    Keyvalue { file: String, key: String },
    /// A value in a JSON file (Windows Terminal's settings).
    Json { file: String, pointer: String },
    /// A DWORD under HKEY_CURRENT_USER.
    Registry { key: String, name: String },
    /// Windows' taskbar hiding itself.
    Appbar,
    /// Something of every mouse that is there (KWin's name for it; on Windows "speed", "flat" or "size").
    Mouse { property: String },
}

#[derive(Debug, Deserialize)]
struct Entry {
    id: String,
    /// "kde" or "windows".
    os: String,
    /// The terminal it belongs to, where it is only Sir's while that is his terminal.
    #[serde(default)]
    app: Option<String>,
    /// Words naming the thing ("taskbar"), and this setting of it ("hide").
    subject: String,
    #[serde(default)]
    aspect: Option<String>,
    /// (what he says, the words naming it, the value kept).
    #[serde(default)]
    choices: Vec<(String, String, Value)>,
    /// (lowest, highest, step) of a number Sir says.
    #[serde(default)]
    range: Option<[f64; 3]>,
    #[serde(default)]
    unit: String,
    /// What is kept = what is said × scale (a percentage kept as a fraction).
    #[serde(default = "one")]
    scale: f64,
    /// … + offset (a mouse's speed from -1 to 1 is 0 to 100 percent).
    #[serde(default)]
    offset: f64,
    /// Words for a step up or down, and words that turn a number around ("30 % transparent").
    #[serde(default)]
    up: Option<String>,
    #[serde(default)]
    down: Option<String>,
    #[serde(default)]
    invert: Option<String>,
    /// What it is while nothing is written.
    #[serde(default)]
    default: Value,
    /// Said when it is done ("{}": the value in words).
    done: String,
    /// Orders that must reach it (the tests read them).
    #[allow(dead_code)]
    say: Vec<String>,
    store: Store,
    /// Commands that make the desktop take the change.
    #[serde(default)]
    apply: Vec<Vec<String>>,
}

fn one() -> f64 {
    1.0
}

/// A recipe with its words compiled.
struct Recipe {
    e: Entry,
    subject: Regex,
    aspect: Option<Regex>,
    choices: Vec<Regex>,
    up: Option<Regex>,
    down: Option<Regex>,
    invert: Option<Regex>,
}

fn words(pattern: &str) -> Regex {
    Regex::new(&format!(r"(?i)\b(?:{pattern})\b")).expect("an atlas pattern")
}

static ATLAS: LazyLock<Vec<Recipe>> = LazyLock::new(|| {
    let entries: Vec<Entry> = serde_json::from_str(include_str!("../assets/pc_settings.json")).expect("the atlas parses");
    entries
        .into_iter()
        .map(|e| Recipe {
            subject: words(&e.subject),
            aspect: e.aspect.as_deref().map(words),
            choices: e.choices.iter().map(|c| words(&c.1)).collect(),
            up: e.up.as_deref().map(words),
            down: e.down.as_deref().map(words),
            invert: e.invert.as_deref().map(words),
            e,
        })
        .collect()
});

/// The desktop whose recipes apply here (Linux is KDE Plasma; on another desktop its tools are
/// missing, and setting something says so).
fn os() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "linux") {
        "kde"
    } else {
        "none"
    }
}

/// Sir's terminal on KDE: Plasma's choice of terminal application (Konsole unless he chose one).
fn terminal() -> String {
    let told = std::process::Command::new("kreadconfig6").args(["--file", "kdeglobals", "--group", "General", "--key", "TerminalApplication"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let name = told.split_whitespace().next().unwrap_or("").rsplit('/').next().unwrap_or("").trim_end_matches(".desktop").to_ascii_lowercase();
    if name.is_empty() {
        "konsole".into()
    } else {
        name
    }
}

/// Whether a recipe is Sir's on this desktop with this terminal.
fn mine(r: &Recipe, os: &str, terminal: &mut dyn FnMut() -> String) -> bool {
    r.e.os == os && r.e.app.as_deref().is_none_or(|app| app == terminal())
}

static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,3}(?:[.,]\d+)?)\b").expect("number pattern"));
/// A figure past 999, for a range that high ("4500", and "4,500" as the fast path leaves it: "4 500").
static THOUSANDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(\d{1,2})[., ]?(\d{3})\b").expect("number pattern"));
static QUESTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(is|are|what|what's|whats|how|which|does|do|ist|sind|was|wie|welche\w*)\b").expect("question pattern"));

/// The value an order names for `r`: a number in its range ("14"), a step ("+", "-") or the word
/// of one of its choices, as `set` takes it.
fn said_value(r: &Recipe, s: &str) -> Option<Value> {
    if let Some([_, high, _]) = r.e.range {
        // (Kelvin go by the thousand: the 20 of "20 percent warmer" is no value of such a range.)
        // ("After five minutes": a number in words counts where the setting's unit follows it.)
        let spelled = || s.split(' ').zip(s.split(' ').skip(1)).find(|(_, unit)| unit.get(..5).is_some_and(|start| r.e.unit.starts_with(start))).and_then(|(n, _)| crate::reminders::number(n));
        let n = if high >= 1000.0 { THOUSANDS.captures(s).and_then(|c| format!("{}{}", &c[1], &c[2]).parse::<f64>().ok()) } else { NUMBER.captures(s).and_then(|c| c[1].replace(',', ".").parse::<f64>().ok()).or_else(spelled) };
        // (Of a percentage there is no 800: "set the mouse sensitivity to 800 dpi" is the mouse's own affair.)
        if let Some(n) = n.filter(|n| r.e.unit != "percent" || *n <= high) {
            let n = if r.e.scale < 1.0 && n <= 1.0 { n / r.e.scale } else { n };
            let n = if r.invert.as_ref().is_some_and(|i| i.is_match(s)) { 100.0 - n } else { n };
            return Some(json!(n));
        }
        if r.up.as_ref().is_some_and(|w| w.is_match(s)) {
            return Some(json!("+"));
        }
        if r.down.as_ref().is_some_and(|w| w.is_match(s)) {
            return Some(json!("-"));
        }
    }
    r.choices.iter().position(|c| c.is_match(s)).map(|i| json!(r.e.choices[i].0))
}

/// The recipe an order is for, and the value it names (None: a question about it).
fn order<'a>(s: &str, os: &str, terminal: &mut dyn FnMut() -> String) -> Option<(&'a Recipe, Option<Value>)> {
    // ("My friend has his taskbar on the left", "the night light was on all night" ask for
    // nothing; "my taskbar is on the left, move it up" does.)
    static TELLS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:i (?:think|guess|believe|noticed|see|saw|like|love|hate)\b|(?:(?:my|his|her|their|our|the|mein\w*|sein\w*|unser\w*|der|die|das)\b.*\b(?:is|are|was|were|has|had|shows|showed|uses|ist|sind|war|hat|hatte|zeigt)\b))").expect("statement pattern"));
    static WANTS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(?:make|set|put|move|turn|switch|change|show|hide|should|shall|must|want|need|please|too|mach\w*|stell\w*|setz\w*|schalt\w*|schieb\w*|soll\w*|zeig|bitte|zu)\b").expect("order pattern"));
    if TELLS.is_match(s) && !WANTS.is_match(s) {
        return None;
    }
    // ("Do not disturb off" is no question.)
    let question = QUESTION.is_match(s) && !s.starts_with("do not ");
    let named = |r: &&Recipe| r.subject.is_match(s) && r.aspect.as_ref().is_none_or(|a| a.is_match(s));
    let mut known: Option<String> = None;
    let mut terminal = || known.get_or_insert_with(&mut *terminal).clone();
    let atlas: &'a [Recipe] = &ATLAS;
    let candidates: Vec<&Recipe> = atlas.iter().filter(named).filter(|r| mine(r, os, &mut terminal)).collect();
    if question {
        return candidates.first().map(|r| (*r, None));
    }
    candidates.into_iter().find_map(|r| said_value(r, s).map(|v| (r, Some(v))))
}

/// An order for the Atlas in Sir's words: `{"action": "set", "id", "value"}`, or `"get"` for a
/// question about one ("is night light on?").
pub fn command(s: &str) -> Option<Value> {
    let s = s.trim().trim_end_matches(['?', '.', '!']);
    // ("Turn off my notifications" are the desktop's; "your notifications" are his own: `guardian`.)
    static NOTICES: LazyLock<Regex> = LazyLock::new(|| {
        const ALL: &str = r"(?:(?:my|the|these|desktop|meine|die) )*(?:notifications|benachrichtigungen)";
        Regex::new(&format!(r"(?i)^(?:(?:(?:turn|switch) off|disable|mute|silence|stop(?: showing(?: me)?)?|no(?: more)?|keine) {ALL}|(?:turn|switch) {ALL} off|(?:schalte? )?{ALL} (?:aus|ab|stumm)|(?:do not|don'?t) disturb(?: me)?(?: mode)?|dnd(?: mode)?|i (?:do not|don'?t) want to be disturbed|nicht stören|störe? mich nicht|ich (?:will|möchte) nicht gestört werden)$|^(?P<on>(?:(?:turn|switch) (?:back )?on|enable|unmute) {ALL}(?: again)?|(?:turn|switch) {ALL} (?:back )?on(?: again)?|(?:schalte? )?{ALL} (?:wieder )?(?:an|ein)|(?:you (?:can|may) )?disturb me again|du (?:kannst|darfst) mich wieder stören)$")).expect("notices pattern")
    });
    if let Some(c) = NOTICES.captures(s) {
        return Some(json!({"action": "set", "id": "do_not_disturb", "value": if c.name("on").is_some() { "off" } else { "on" }}));
    }
    // (His own look stays his: "clock with seconds" is the clock on his desktop, not the taskbar's.)
    // ("Every evening at eight, turn on night light" is a rule for that hour: `kit_notes`.)
    // ("Read the notifications at the bottom" and "your notifications" say nothing of where the desktop shows its own.)
    static OTHERS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:read|close|open|clear|dismiss|hide|lies|öffne|schlie(?:ß|ss)e?|lösche?)\b.*\b(?:notifications?|benachrichtigungen|mitteilungen)\b|\b(?:your|jais?|jays?|deine)\b.*\b(?:notifications?|benachrichtigungen|mitteilungen)\b").expect("notification words")
    });
    let (r, value) = order(s, os(), &mut terminal).filter(|(r, _)| !(r.e.id.starts_with("notifications.") && OTHERS.is_match(s)) && crate::hud_feel::command(s).is_none() && !crate::kit_notes::comes_again(s))?;
    Some(match value {
        Some(value) => json!({"action": "set", "id": r.e.id, "value": value}),
        None => json!({"action": "get", "id": r.e.id}),
    })
}

/// Whether a call only reads.
pub fn only_looks(args: &Value) -> bool {
    matches!(args["action"].as_str(), Some("get" | "find" | "list"))
}

/// Carries out an Atlas call.
pub async fn run(args: &Value) -> Result<String, String> {
    let id = args["id"].as_str().unwrap_or("");
    match args["action"].as_str().unwrap_or("set") {
        "find" | "list" => Ok(find(args["query"].as_str().unwrap_or("")).await),
        "get" => {
            let r = here(id)?;
            let now = read(r).await?;
            Ok(crate::kit::say(r.e.done.replace(" now", "").replace("{}", &shown(r, &now)), r.e.done.replace(" now", "").replace("{}", &shown(r, &now))))
        }
        "set" => set_as(id, &args["value"], args["raw"].as_bool().unwrap_or(false)).await,
        other => Err(format!("The Atlas has no action '{other}'.")),
    }
}

/// The recipe `id` on this PC.
fn here(id: &str) -> Result<&'static Recipe, String> {
    let os = os();
    let atlas: &'static [Recipe] = &ATLAS;
    atlas.iter().find(|r| r.e.id == id && mine(r, os, &mut terminal)).ok_or_else(|| format!("There is no setting '{id}' I know on this desktop, Sir."))
}

/// The settings a few words are about, with their values now: what the Workshop reads.
pub async fn find(query: &str) -> String {
    let os = os();
    let query = query.to_lowercase();
    let wanted: Vec<&str> = query.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).collect();
    let mut lines = Vec::new();
    let atlas: &'static [Recipe] = &ATLAS;
    for r in atlas.iter().filter(|r| mine(r, os, &mut terminal)) {
        let near = r.subject.is_match(&query) || r.aspect.as_ref().is_some_and(|a| a.is_match(&query)) || wanted.iter().any(|w| r.e.id.contains(w));
        if !near && !wanted.is_empty() {
            continue;
        }
        let now = read(r).await.map_or_else(|e| format!("unreadable: {e}"), |v| shown(r, &v));
        let values = match r.e.range {
            Some([low, high, _]) => format!("a number from {low} to {high} ({})", r.e.unit),
            None => r.e.choices.iter().map(|c| format!("\"{}\"", c.0)).collect::<Vec<_>>().join(", "),
        };
        lines.push(format!("{}: now {now}; values: {values}", r.e.id));
    }
    if lines.is_empty() {
        format!("No desktop setting I know matches '{query}'. Change it with the tools (config files, commands) instead.")
    } else {
        lines.join("\n")
    }
}

/// Whether the setting an order sets (`run`'s arguments) stands as the order would have it.
pub async fn stands(args: &Value) -> Result<bool, String> {
    let r = here(args["id"].as_str().unwrap_or(""))?;
    let now = read(r).await?;
    Ok(shown(r, &now) == shown(r, &value_for(r, &args["value"], &now)?))
}

/// Sets a setting found with `find` (`value`: one of its words, a number, "+" or "-").
pub async fn set(id: &str, value: &Value) -> Result<String, String> {
    set_as(id, value, false).await
}

/// `raw`: the value as it was kept (an undo), not one Sir said.
async fn set_as(id: &str, given: &Value, raw: bool) -> Result<String, String> {
    let r = here(id)?;
    if raw && !plain(given) {
        return Err("That is no value a setting keeps.".into());
    }
    if crate::platform::hands_off() || crate::live_self_tester::dry() {
        return Ok(format!("(A test session: {id} stays as it is.)"));
    }
    let old = read(r).await?;
    let new = if raw { given.clone() } else { value_for(r, given, &old)? };
    write(r, &new).await?;
    for command in &r.e.apply {
        apply(command).await;
    }
    let now = read(r).await?;
    if !same(&now, &new) {
        return Err(format!("The desktop did not take it, Sir: it still reads {}.", shown(r, &now)));
    }
    if !raw {
        crate::undo::keep(crate::undo::Step { done: "the setting is back as it was", interface: None, made: None, windows: Vec::new(), widgets: Vec::new(), calls: vec![(TOOL, json!({"action": "set", "id": id, "value": old, "raw": true}))] });
    }
    let line = r.e.done.replace("{}", &shown(r, &new));
    Ok(crate::kit::say(&line, &line))
}

/// A value a setting may keep: a number, a word on one line, true or false, nothing, or a list of
/// those (one a panel).
fn plain(v: &Value) -> bool {
    match v {
        Value::String(s) => s.len() < 200 && !s.chars().any(char::is_control),
        Value::Array(items) => items.len() < 32 && items.iter().all(|i| !i.is_array() && plain(i)),
        Value::Object(_) => false,
        _ => true,
    }
}

/// The value to keep for what Sir gave: a word of the choices, a number in the range, a step.
fn value_for(r: &Recipe, given: &Value, old: &Value) -> Result<Value, String> {
    let text = match given {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    };
    let lower = text.to_lowercase();
    if let Some(i) = r.e.choices.iter().position(|c| c.0 == lower || c.2 == *given || c.2.as_str() == Some(lower.as_str())).or_else(|| r.choices.iter().position(|c| c.is_match(&lower))) {
        return Ok(r.e.choices[i].2.clone());
    }
    let Some([low, high, step]) = r.e.range else {
        let words: Vec<&str> = r.e.choices.iter().map(|c| c.0.as_str()).collect();
        return Err(format!("{} can be {}, Sir.", r.e.id, words.join(", ")));
    };
    let said = match lower.as_str() {
        "+" | "-" => {
            let base = number(first(old)).or_else(|| number(&r.e.default)).map_or(low, |kept| (kept - r.e.offset) / r.e.scale);
            if lower == "+" {
                base + step
            } else {
                base - step
            }
        }
        _ => lower.replace(',', ".").trim_end_matches(['%', ' ']).parse::<f64>().map_err(|_| format!("{} takes a number from {low} to {high}, Sir.", r.e.id))?,
    };
    let said = said.clamp(low, high);
    // (What is kept keeps its kind: a word in a config file, a number in JSON.)
    let kept = ((said * r.e.scale + r.e.offset) * 1000.0).round() / 1000.0;
    Ok(match (&r.e.store, first(old)) {
        (Store::Kconfig { .. }, _) | (_, Value::String(_)) => json!(trim_number(kept)),
        _ if kept.fract() == 0.0 && r.e.scale == 1.0 => json!(kept as i64),
        _ => json!(kept),
    })
}

/// "14", "0.85" (no ".0").
fn trim_number(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// A panel's or widget's list stands for its first.
fn first(v: &Value) -> &Value {
    v.as_array().and_then(|a| a.first()).unwrap_or(v)
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
}

/// Whether what is read back is what was written (numbers as numbers, words as words).
fn same(now: &Value, new: &Value) -> bool {
    match (now, new) {
        (Value::Array(a), Value::Array(b)) => a.len() >= b.len() && a.iter().zip(b).all(|(x, y)| same(x, y)),
        (Value::Array(a), single) => !a.is_empty() && a.iter().all(|x| same(x, single)),
        (Value::Null, Value::Null) => true,
        _ => match (number(now), number(new)) {
            (Some(x), Some(y)) => (x - y).abs() < 1e-6,
            _ => now.to_string().trim_matches('"').eq_ignore_ascii_case(new.to_string().trim_matches('"')),
        },
    }
}

/// A moment as KConfig writes it: "2026,12,25,14,30,0".
fn moment(v: &Value) -> Option<chrono::NaiveDateTime> {
    let n: Vec<f64> = v.as_str()?.split(',').map(|part| part.trim().parse().ok()).collect::<Option<_>>()?;
    let [year, month, day, hour, minute, ..] = n[..] else { return None };
    chrono::NaiveDate::from_ymd_opt(year as i32, month as u32, day as u32)?.and_hms_opt(hour as u32, minute as u32, 0)
}

/// A value in Sir's words: its choice's, or the number with its unit.
fn shown(r: &Recipe, v: &Value) -> String {
    let v = if first(v).is_null() { &r.e.default } else { first(v) };
    // (What holds until a moment is on until then, whichever moment Plasma itself wrote.)
    if let (Some(until), Some(on)) = (moment(v), r.e.choices.iter().find(|c| moment(&c.2).is_some())) {
        let off = r.e.choices.iter().find(|c| moment(&c.2).is_none()).unwrap_or(on);
        return if until > chrono::Local::now().naive_local() { on } else { off }.0.clone();
    }
    if let Some(c) = r.e.choices.iter().find(|c| same(v, &c.2)) {
        return c.0.clone();
    }
    match number(v) {
        Some(n) if r.e.range.is_some() => format!("{} {}", trim_number(((n - r.e.offset) / r.e.scale * 10.0).round() / 10.0), r.e.unit),
        _ => v.to_string().trim_matches('"').to_string(),
    }
}

// ---------------------------------------------------------------------- reading and writing ----

async fn read(r: &Recipe) -> Result<Value, String> {
    match &r.e.store {
        Store::Panel { property } => parsed(plasma(format!("print(JSON.stringify(panels().map(p => p[{}])))", js(property))).await?),
        Store::Widget { plugin, group, key } => parsed(plasma(format!("print(JSON.stringify({}.map(w => {{ w.currentConfigGroup = [{}]; return w.readConfig({}, {}); }})))", widgets(plugin), js(group), js(key), r.e.default)).await?),
        Store::Kconfig { file, group, key } => Ok(kread(file, group, key).await?.map_or(Value::Null, Value::String)),
        Store::Konsole { group, key, field } => {
            let font = match kread(&konsole_profile(false).await?.display().to_string(), group, key).await? {
                Some(font) => font,
                None => kread("kdeglobals", "General", "fixed").await?.unwrap_or_else(|| "Monospace,10".into()),
            };
            Ok(font.split(',').nth(*field).and_then(|f| f.trim().parse::<f64>().ok()).map_or(Value::Null, |n| json!(n)))
        }
        // (As the file writes it: "undo that" puts back "12.0", not "12".)
        Store::Keyvalue { file, key } => Ok(keyvalue_get(&std::fs::read_to_string(expand(file)).unwrap_or_default(), key).map_or(Value::Null, Value::String)),
        Store::Json { file, pointer } => {
            let text = std::fs::read_to_string(expand(file)).map_err(|e| format!("{file}: {e}"))?;
            let doc: Value = serde_json::from_str(&text).map_err(|_| "Its settings file holds comments; I'd rather not rewrite it, Sir.".to_string())?;
            Ok(doc.pointer(pointer).cloned().unwrap_or(Value::Null))
        }
        Store::Registry { key, name } => registry_read(key, name).await,
        Store::Appbar => appbar(None).map(Value::Bool),
        Store::Mouse { property } => mice(property, None).await,
    }
}

async fn write(r: &Recipe, value: &Value) -> Result<(), String> {
    match &r.e.store {
        Store::Panel { property } => plasma(format!("(() => {{ const v = {value}; panels().forEach((p, i) => {{ if (!Array.isArray(v)) p[{0}] = v; else if (i < v.length) p[{0}] = v[i]; }}); }})()", js(property))).await.map(drop),
        Store::Widget { plugin, group, key } => plasma(format!("(() => {{ const v = {value}; {}.forEach((w, i) => {{ if (Array.isArray(v) && i >= v.length) return; w.currentConfigGroup = [{}]; w.writeConfig({}, Array.isArray(v) ? v[i] : v); w.reloadConfig(); }}); }})()", widgets(plugin), js(group), js(key))).await.map(drop),
        Store::Kconfig { file, group, key } => kwrite(file, group, key, value).await,
        Store::Konsole { group, key, field } => {
            let profile = konsole_profile(true).await?.display().to_string();
            let font = match kread(&profile, group, key).await? {
                Some(font) => font,
                None => kread("kdeglobals", "General", "fixed").await?.unwrap_or_else(|| "Monospace,10".into()),
            };
            let mut parts: Vec<String> = font.split(',').map(str::to_string).collect();
            if parts.len() <= *field {
                parts.resize(field + 1, String::new());
            }
            parts[*field] = number(value).map(trim_number).ok_or("A font size is a number.")?;
            kwrite(&profile, group, key, &json!(parts.join(","))).await
        }
        Store::Keyvalue { file, key } => {
            let path = expand(file);
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let new = keyvalue_set(&text, key, value.as_f64().map(trim_number).or_else(|| value.as_str().map(str::to_string)).as_deref());
            std::fs::write(&path, new).map_err(|e| format!("{}: {e}", path.display()))
        }
        Store::Json { file, pointer } => {
            let path = expand(file);
            let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let mut doc: Value = serde_json::from_str(&text).map_err(|_| "Its settings file holds comments; I'd rather not rewrite it, Sir.".to_string())?;
            json_set(&mut doc, pointer, value.clone());
            std::fs::write(&path, serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n").map_err(|e| format!("{}: {e}", path.display()))
        }
        Store::Registry { key, name } => registry_write(key, name, value).await,
        Store::Appbar => appbar(Some(value.as_bool().unwrap_or(false))).map(drop),
        Store::Mouse { property } => mice(property, Some(value)).await.map(drop),
    }
}

/// A string as a script's literal.
fn js(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_default()
}

/// Every widget `plugin` in the panels, as Plasma's script language reaches them.
fn widgets(plugin: &str) -> String {
    format!("[].concat.apply([], panels().map(p => p.widgets({})))", js(plugin))
}

fn parsed(text: String) -> Result<Value, String> {
    serde_json::from_str(text.trim()).map_err(|_| format!("Plasma answered '{}'.", crate::crash_guard::clip(text.trim(), 80)))
}

/// Runs a script in Plasma's shell and returns what it printed.
async fn plasma(script: String) -> Result<String, String> {
    #[cfg(unix)]
    {
        tokio::task::spawn_blocking(move || crate::kde::call::<_, String>("org.kde.plasmashell", "/PlasmaShell", "org.kde.PlasmaShell", "evaluateScript", &(script.as_str(),))).await.map_err(|e| e.to_string())?
    }
    #[cfg(not(unix))]
    {
        let _ = script;
        Err("Plasma is not on this PC.".into())
    }
}

pub(crate) async fn helper(program: &str, args: &[&str]) -> Result<String, String> {
    let out = crate::shell::run_helper(Path::new(program), args, None, &[], Duration::from_secs(10)).await.map_err(|e| format!("{program}: {e}"))?;
    if out.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(format!("{program}: {}", crate::shell::combine_output(&out.stdout, &out.stderr, 300)))
    }
}

/// A KDE config key (None: not written).
pub(crate) async fn kread(file: &str, group: &str, key: &str) -> Result<Option<String>, String> {
    Ok(Some(helper("kreadconfig6", &["--file", file, "--group", group, "--key", key]).await?).filter(|v| !v.is_empty()))
}

pub(crate) async fn kwrite(file: &str, group: &str, key: &str, value: &Value) -> Result<(), String> {
    let text = match value {
        Value::Null => return helper("kwriteconfig6", &["--file", file, "--group", group, "--key", key, "--notify", "--delete"]).await.map(drop),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    helper("kwriteconfig6", &["--file", file, "--group", group, "--key", key, "--notify", &text]).await.map(drop)
}

/// Konsole's default profile; `make`: one of his own when Konsole has none yet.
async fn konsole_profile(make: bool) -> Result<PathBuf, String> {
    #[cfg(not(windows))]
    let dir = crate::installer::data_home().ok_or("no data folder")?.join("konsole");
    #[cfg(windows)]
    let dir = PathBuf::from("konsole");
    if let Some(name) = kread("konsolerc", "Desktop Entry", "DefaultProfile").await? {
        return Ok(dir.join(name));
    }
    let path = dir.join("JAI.profile");
    if make && !path.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(&path, "[General]\nName=JAI\nParent=FALLBACK/\n").map_err(|e| e.to_string())?;
        kwrite("konsolerc", "Desktop Entry", "DefaultProfile", &json!("JAI.profile")).await?;
    }
    Ok(path)
}

/// `~` and `%VARIABLE%` in a path.
fn expand(file: &str) -> PathBuf {
    PathBuf::from(crate::apps::expand_env(file))
}

/// The value of the last `key value` line (the one that counts).
fn keyvalue_get(text: &str, key: &str) -> Option<String> {
    text.lines().rev().find_map(|line| {
        let mut parts = line.trim_start().splitn(2, char::is_whitespace);
        (parts.next() == Some(key)).then(|| parts.next().unwrap_or("").trim().to_string())
    })
}

/// `text` with the last `key` line set to `value` (spacing kept), added at the end where there is
/// none, or taken out (None).
fn keyvalue_set(text: &str, key: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let last = lines.iter().rposition(|line| line.trim_start().split_whitespace().next() == Some(key));
    match (last, value) {
        (Some(i), Some(value)) => {
            let line = &lines[i];
            let after_key = line.find(key).map_or(0, |p| p + key.len());
            let rest = &line[after_key..];
            let gap = &rest[..rest.len() - rest.trim_start().len()];
            lines[i] = format!("{}{}{value}", &line[..after_key], if gap.is_empty() { " " } else { gap });
        }
        (Some(i), None) => {
            lines.remove(i);
        }
        (None, Some(value)) => lines.push(format!("{key} {value}")),
        (None, None) => {}
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Sets `pointer` in `doc`, making the objects on the way (Null takes it out).
fn json_set(doc: &mut Value, pointer: &str, value: Value) {
    let keys: Vec<&str> = pointer.trim_start_matches('/').split('/').collect();
    let Some((last, path)) = keys.split_last() else { return };
    let mut at = doc;
    for key in path {
        if !at[*key].is_object() {
            at[*key] = json!({});
        }
        at = &mut at[*key];
    }
    if let Some(map) = at.as_object_mut() {
        if value.is_null() {
            map.remove(*last);
        } else {
            map.insert((*last).to_string(), value);
        }
    }
}

pub(crate) async fn registry_read(key: &str, name: &str) -> Result<Value, String> {
    match helper("reg", &["query", key, "/v", name]).await {
        Ok(out) => Ok(out.lines().find(|l| l.trim_start().starts_with(name)).and_then(|l| l.split_whitespace().last()).and_then(|hex| u32::from_str_radix(hex.trim_start_matches("0x"), 16).ok()).map_or(Value::Null, |n| json!(n))),
        // (A value never written reads as nothing.)
        Err(_) => Ok(Value::Null),
    }
}

async fn registry_write(key: &str, name: &str, value: &Value) -> Result<(), String> {
    match value.as_u64() {
        Some(n) => helper("reg", &["add", key, "/v", name, "/t", "REG_DWORD", "/d", &n.to_string(), "/f"]).await.map(drop),
        None => helper("reg", &["delete", key, "/v", name, "/f"]).await.map(drop),
    }
}

/// Makes the desktop take a change (a failure only leaves it for the next start).
async fn apply(command: &[String]) {
    match command {
        [first, area] if first == "broadcast" => {
            #[cfg(windows)]
            crate::kit_pc::tell_windows(area);
            #[cfg(not(windows))]
            let _ = area;
        }
        [program, args @ ..] => {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            if let Err(e) = helper(program, &args).await {
                tracing::debug!("atlas: {e}");
            }
        }
        [] => {}
    }
}

/// A `property` of every mouse as it stands, one value for each (`set`: first made so, where it is a list each mouse's own). KWin keeps it
/// for the mouse, as its own settings do.
#[cfg(not(windows))]
async fn mice(property: &str, set: Option<&Value>) -> Result<Value, String> {
    const KWIN: [&str; 2] = ["org.kde.KWin", "/org/kde/KWin/InputDevice"];
    const MOUSE: &str = "org.kde.KWin.InputDevice";
    let there = helper("busctl", &["--user", "--json=short", "call", KWIN[0], KWIN[1], "org.kde.KWin.InputDeviceManager", "ListPointers"]).await?;
    let there: Value = serde_json::from_str(&there).map_err(|e| e.to_string())?;
    let mut values = Vec::new();
    for name in there["data"][0].as_array().into_iter().flatten().filter_map(Value::as_str) {
        let path = format!("{}/{name}", KWIN[1]);
        let said = helper("busctl", &["--user", "--json=short", "get-property", KWIN[0], &path, MOUSE, "touchpad", "supportsPointerAcceleration", property]).await?;
        let told: Vec<Value> = said.lines().filter_map(|line| Some(serde_json::from_str::<Value>(line).ok()?["data"].clone())).collect();
        // (A touchpad has settings of its own, and a keyboard that counts as a pointer has none.)
        let [Value::Bool(false), Value::Bool(true), now] = &told[..] else { continue };
        let new = set.and_then(|set| if let Value::Array(each) = set { each.get(values.len()) } else { Some(set) });
        if let Some(new) = new {
            let (kind, text) = match new {
                Value::Bool(on) => ("b", on.to_string()),
                new => ("d", number(new).map(trim_number).ok_or("That is no number, Sir.")?),
            };
            helper("busctl", &["--user", "set-property", KWIN[0], &path, MOUSE, property, kind, "--", &text]).await?;
        }
        values.push(now.clone());
    }
    if values.is_empty() { Err("I see no mouse at this PC, Sir.".into()) } else { Ok(Value::Array(values)) }
}

/// Windows' mouse: its speed (1 to 20), whether it goes only as far as the hand does ("flat": no acceleration) and the pointer's size.
#[cfg(windows)]
async fn mice(property: &str, set: Option<&Value>) -> Result<Value, String> {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_GETMOUSE, SPI_GETMOUSESPEED, SPI_SETMOUSE, SPI_SETMOUSESPEED, SYSTEM_PARAMETERS_INFO_ACTION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    // (What Windows' own settings call for the pointer's size; it has no name in the headers.)
    const SET_CURSOR_SIZE: SYSTEM_PARAMETERS_INFO_ACTION = SYSTEM_PARAMETERS_INFO_ACTION(0x2029);
    let tell = |action, pointer: *mut std::ffi::c_void, keep: bool| {
        let keep = if keep { SPIF_UPDATEINIFILE | SPIF_SENDCHANGE } else { SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0) };
        // SAFETY: each action below gets what it is documented to take: a number in the pointer's place, or three numbers that outlive the call.
        unsafe { SystemParametersInfoW(action, 0, Some(pointer), keep) }.map_err(|e| e.to_string())
    };
    let set = set.map(first);
    match property {
        "speed" => {
            if let Some(speed) = set.and_then(number) {
                tell(SPI_SETMOUSESPEED, speed.round().clamp(1.0, 20.0) as usize as *mut _, true)?;
            }
            let mut now = 0i32;
            tell(SPI_GETMOUSESPEED, std::ptr::from_mut(&mut now).cast(), false)?;
            Ok(json!(now))
        }
        "flat" => {
            // (Two thresholds, and whether it speeds up beyond them: as Windows comes, or not at all.)
            if let Some(flat) = set.and_then(Value::as_bool) {
                let mut how: [i32; 3] = if flat { [0; 3] } else { [6, 10, 1] };
                tell(SPI_SETMOUSE, how.as_mut_ptr().cast(), true)?;
            }
            let mut now = [0i32; 3];
            tell(SPI_GETMOUSE, now.as_mut_ptr().cast(), false)?;
            Ok(json!(now[2] == 0))
        }
        _ => {
            if let Some(size) = set.and_then(number) {
                tell(SET_CURSOR_SIZE, size.round().clamp(32.0, 256.0) as usize as *mut _, true)?;
            }
            registry_read(r"HKCU\Control Panel\Cursors", "CursorBaseSize").await
        }
    }
}

/// Windows' taskbar hiding itself: whether it does (`set`: first make it so).
#[cfg(windows)]
fn appbar(set: Option<bool>) -> Result<bool, String> {
    use windows::core::{w, PCWSTR};
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, APPBARDATA};
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    const AUTOHIDE: u32 = 1;
    const ALWAYS_ON_TOP: u32 = 2;
    let mut data = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
    // SAFETY: the class name is a static string.
    data.hWnd = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) };
    if let Some(hide) = set {
        data.lParam = LPARAM((if hide { AUTOHIDE } else { ALWAYS_ON_TOP }) as isize);
        // SAFETY: `data` lives through the call.
        unsafe { SHAppBarMessage(ABM_SETSTATE, &mut data) };
    }
    // SAFETY: as above.
    Ok(unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) } as u32 & AUTOHIDE != 0)
}

#[cfg(not(windows))]
fn appbar(_set: Option<bool>) -> Result<bool, String> {
    Err("Only Windows has that taskbar.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(s: &str, os: &str, terminal: &str) -> Option<(String, Option<Value>)> {
        order(&s.to_lowercase(), os, &mut || terminal.to_string()).map(|(r, v)| (r.e.id.clone(), v))
    }

    /// Every recipe's own example orders reach it with a value, on its desktop and terminal.
    #[test]
    fn every_say_line_reaches_its_setting() {
        for r in ATLAS.iter() {
            let terminal = r.e.app.clone().unwrap_or_else(|| "konsole".into());
            for say in &r.e.say {
                let got = route(say, &r.e.os, &terminal);
                assert_eq!(got.as_ref().map(|g| g.0.as_str()), Some(r.e.id.as_str()), "'{say}' on {} reached {got:?}", r.e.os);
                let value = got.and_then(|g| g.1).unwrap_or_else(|| panic!("'{say}' names no value"));
                assert!(value_for(r, &value, &r.e.default).is_ok(), "'{say}' gave {value}, which {} does not take", r.e.id);
            }
        }
    }

    /// "My notifications" are the desktop's, "your notifications" his own.
    #[test]
    fn notifications_go_off_and_come_back() {
        for (said, value) in [("Turn off notifications", "on"), ("mute my notifications", "on"), ("Benachrichtigungen aus", "on"), ("turn notifications back on", "off"), ("unmute my notifications", "off")] {
            assert_eq!(command(&crate::intents::normalize_phrase(said)), Some(json!({"action": "set", "id": "do_not_disturb", "value": value})), "{said}");
        }
        for other in ["turn off your notifications", "disable all notifications", "turn off the ram notifications", "read my notifications"] {
            assert_eq!(command(other), None, "{other}");
        }
    }

    /// The value is the one Sir said, a step he asked for, or the number in its unit.
    #[test]
    fn orders_give_their_values() {
        let value = |s: &str, os: &str, terminal: &str| route(s, os, terminal).and_then(|r| r.1);
        assert_eq!(value("move my taskbar to the top", "kde", "kitty"), Some(json!("at the top")));
        assert_eq!(value("make my taskbar hide itself", "kde", "kitty"), Some(json!("hiding itself")));
        assert_eq!(value("stop hiding my taskbar", "kde", "kitty"), Some(json!("always visible")));
        assert_eq!(value("make my terminal font 14", "kde", "kitty"), Some(json!(14.0)));
        assert_eq!(value("make the terminal text bigger", "kde", "kitty"), Some(json!("+")));
        assert_eq!(value("make my terminal 30 percent transparent", "kde", "kitty"), Some(json!(70.0)));
        assert_eq!(value("turn on night light", "kde", "kitty"), Some(json!("on")));
        assert_eq!(value("nachtlicht aus", "kde", "kitty"), Some(json!("off")));
        assert_eq!(value("zentriere die taskleiste", "kde", "kitty"), Some(json!("in the middle")));
        // Kelvin by the figure or by the step; a small number beside the step is no kelvin.
        assert_eq!(value("set night light to 4500 kelvin", "kde", "kitty"), Some(json!(4500.0)));
        assert_eq!(value("night light temperature 3 500", "kde", "kitty"), Some(json!(3500.0)));
        assert_eq!(value("make night light 20 percent warmer", "kde", "kitty"), Some(json!("-")));
        assert_eq!(value("make the night light cooler", "kde", "kitty"), Some(json!("+")));
        // How long the PC is left alone, in figures or in words.
        assert_eq!(value("lock my screen after five minutes", "kde", "kitty"), Some(json!(5.0)));
        assert_eq!(value("sperr den bildschirm nach zehn minuten", "kde", "kitty"), Some(json!(10.0)));
        assert_eq!(value("lock my screen after 15 minutes", "kde", "kitty"), Some(json!(15.0)));
        assert_eq!(value("make the terminal font one size bigger", "kde", "kitty"), Some(json!("+")));
        // "Don't show" hides.
        assert_eq!(value("dont show the title bars of maximized windows", "kde", "kitty"), Some(json!("hidden")));
        assert_eq!(value("zeig die titelleisten maximierter fenster nicht an", "kde", "kitty"), Some(json!("hidden")));
        assert_eq!(value("show the title bars of maximised windows", "kde", "kitty"), Some(json!("shown")));
        assert_eq!(route("is night light on?", "kde", "kitty").map(|r| r.0), Some("night_light".into()));
        // (The font of a terminal that is not Sir's is not his: Konsole's recipe for Konsole.)
        assert_eq!(route("make my terminal font 14", "kde", "kitty").map(|r| r.1.is_some()), Some(true));
        assert!(ATLAS.iter().any(|r| r.e.app.as_deref() == Some("konsole")));
    }

    /// Sentences about other things stay with their own routes.
    #[test]
    fn what_is_only_told_changes_nothing() {
        for said in ["my taskbar is at the top at school", "my friend has his taskbar on the left", "the night light was on all night", "I think the night light is on", "my taskbar is hiding itself again"] {
            assert_eq!(route(said, "kde", ""), None, "{said}");
        }
        assert!(route("my taskbar is on the left, move it to the top", "kde", "").is_some());
        assert!(route("night light on", "kde", "").is_some());
    }

    #[test]
    fn other_orders_are_not_the_atlas() {
        // (His own panels, console and strip: "hide the network panel" hid Sir's taskbar, 2026-12-10.)
        let his = ["hide the network panel", "show me the now playing panel", "move the radar panel to the left", "make the mixer panel bigger", "make the settings panel transparent", "show the widgets on the panel", "make the text console bigger", "mach dich mal klein nur die leiste oben"];
        for s in ["open the terminal", "change the theme to mono", "dark mode on", "play an animation", "install an extension", "set a timer for 30 seconds", "lock my screen", "double click the recycle bin", "make the text bigger", "open the control panel", "what time is it"].into_iter().chain(his) {
            assert_eq!(route(s, "kde", "kitty"), None, "{s}");
            assert_eq!(route(s, "windows", "kitty"), None, "{s}");
        }
        assert_eq!(route("move the plasma panel to the top", "kde", "kitty"), Some(("taskbar.position".into(), Some(json!("at the top")))));
        for s in ["clock with seconds", "clock without the seconds", "uhr mit sekunden"] {
            assert_eq!(command(s), None, "{s}");
        }
        assert_eq!(command("show seconds on the clock").map(|c| c["id"].clone()), Some(json!("clock.seconds")));
    }

    /// The mouse, its wheel and the notifications, and the orders about them that are others' ("move the mouse there", "scroll down").
    #[test]
    fn the_mouse_and_the_notifications_go_by_word() {
        for (said, id, value) in [
            ("make my mouse faster", "pointer.speed", json!("+")),
            ("set the mouse speed to 60 percent", "pointer.speed", json!(60.0)),
            ("mach die maus langsamer", "pointer.speed", json!("-")),
            ("make the mouse pointer bigger", "pointer.size", json!("+")),
            ("turn off mouse acceleration", "pointer.acceleration", json!("off")),
            ("keep notifications on screen for 10 seconds", "notifications.time", json!(10.0)),
        ] {
            for os in ["kde", "windows"] {
                assert_eq!(route(said, os, "kitty"), Some((id.to_string(), Some(value.clone()))), "{said} on {os}");
            }
        }
        for (said, id) in [
            ("make the mouse wheel faster", "pointer.wheel"), ("reverse the scroll direction", "pointer.scrolling"), ("notifications position top right", "notifications.position"),
            ("turn off the hot corner", "corner.overview"), ("turn num lock on at startup", "keyboard.numlock"),
        ] {
            assert_eq!(route(said, "kde", "kitty").map(|(id, _)| id).as_deref(), Some(id), "{said}");
        }
        for other in ["scroll down", "where is my mouse", "put discord in the top left corner", "move discord to the top left corner of my second monitor", "pause the music for 10 seconds", "show my notifications", "turn on num lock", "make the game faster", "what is the fastest mouse"] {
            assert!(route(other, "kde", "kitty").is_none_or(|(_, value)| value.is_none()), "{other}");
        }
        for other in ["read the notifications at the bottom", "move your notifications to the top right", "make jais notifications stay longer", "set the mouse sensitivity to 800 dpi", "make the popups stay on top"] {
            assert_eq!(command(other), None, "{other}");
        }
        let r = |id: &str, os: &str| ATLAS.iter().find(|r| r.e.id == id && r.e.os == os).unwrap();
        // (KWin keeps a mouse's speed from -1 to 1, one for each mouse.)
        let speed = r("pointer.speed", "kde");
        assert_eq!(value_for(speed, &json!(60), &json!([-0.6])).unwrap(), json!(0.2));
        assert_eq!(value_for(speed, &json!("+"), &json!([-0.6, 0.0])).unwrap(), json!(-0.4));
        assert_eq!(value_for(speed, &json!(400), &Value::Null).unwrap(), json!(1.0));
        assert_eq!((shown(speed, &json!([-0.6, 0.0])), shown(speed, &Value::Null)), ("20 percent".to_string(), "50 percent".to_string()));
        assert_eq!(value_for(r("pointer.speed", "windows"), &json!(60), &json!(10)).unwrap(), json!(12.0));
        assert_eq!(value_for(r("notifications.time", "kde"), &json!(10), &Value::Null).unwrap(), json!("10000"));
        assert_eq!(shown(r("notifications.time", "kde"), &json!("5000")), "5 seconds");
        assert_eq!(shown(r("pointer.wheel", "kde"), &json!([1.5])), "150 percent");
    }

    /// What Sir says becomes what the setting keeps, and only that.
    #[test]
    fn values_are_checked_and_kept_in_their_kind() {
        let r = |id: &str, os: &str| ATLAS.iter().find(|r| r.e.id == id && r.e.os == os).unwrap();
        assert_eq!(value_for(r("taskbar.position", "kde"), &json!("at the top"), &json!(["bottom"])).unwrap(), json!("top"));
        assert_eq!(value_for(r("taskbar.position", "kde"), &json!("top"), &Value::Null).unwrap(), json!("top"));
        assert!(value_for(r("taskbar.position", "kde"), &json!("top; rm -rf ~"), &Value::Null).is_ok_and(|v| v == json!("top")));
        assert!(value_for(r("taskbar.position", "kde"), &json!("sideways"), &Value::Null).is_err());
        assert_eq!(value_for(r("taskbar.height", "kde"), &json!("+"), &json!([44, 52])).unwrap(), json!(52));
        assert_eq!(value_for(r("taskbar.height", "kde"), &json!(500), &json!([44])).unwrap(), json!(96));
        assert_eq!(value_for(r("lock.timeout", "kde"), &json!(10), &json!("5")).unwrap(), json!("10"));
        assert_eq!(value_for(r("night_light", "kde"), &json!("on"), &json!("false")).unwrap(), json!("true"));
        let kitty = ATLAS.iter().find(|r| r.e.id == "terminal.opacity" && r.e.app.as_deref() == Some("kitty")).unwrap();
        assert_eq!(value_for(kitty, &json!(70.0), &json!(1.0)).unwrap(), json!(0.7));
        assert_eq!(value_for(kitty, &json!("-"), &json!(0.9)).unwrap(), json!(0.8));
        assert_eq!(value_for(r("terminal.opacity", "windows"), &json!(80), &json!(100)).unwrap(), json!(80));
        assert_eq!(shown(kitty, &json!(0.7)), "70 percent opaque");
        assert_eq!(shown(r("taskbar.position", "kde"), &json!(["top", "top"])), "at the top");
        // Do not disturb holds until a moment, whichever Plasma itself wrote.
        for (until, reads) in [(json!("2099,1,1,0,0,0"), "on"), (json!("2098,12,25,14,30,12.5"), "on"), (json!("2020,1,1,0,0,0"), "off"), (Value::Null, "off")] {
            assert_eq!(shown(r("do_not_disturb", "kde"), &until), reads, "{until}");
        }
        assert!(!plain(&json!("12\nshell /bin/evil")) && !plain(&json!({"a": 1})) && plain(&json!(["top", "bottom"])) && plain(&Value::Null));
    }

    /// kitty's lines: the last one counts, its spacing stays, a missing one is added and an added
    /// one taken out again.
    #[test]
    fn key_value_files_keep_their_shape() {
        let text = "include theme.conf\nfont_family  Mono\nfont_size        12.0\n# font_size 9\n";
        assert_eq!(keyvalue_get(text, "font_size").as_deref(), Some("12.0"));
        let set = keyvalue_set(text, "font_size", Some("14"));
        assert!(set.contains("font_size        14\n") && set.contains("# font_size 9"), "{set}");
        let added = keyvalue_set(text, "background_opacity", Some("0.8"));
        assert!(added.ends_with("background_opacity 0.8\n"));
        assert_eq!(keyvalue_set(&added, "background_opacity", None), text);
        // (A key with no value yet gets one after a space.)
        assert_eq!(keyvalue_set("font_size\n", "font_size", Some("14")), "font_size 14\n");
        let mut doc = json!({"profiles": {"list": []}});
        json_set(&mut doc, "/profiles/defaults/font/size", json!(14));
        assert_eq!(doc.pointer("/profiles/defaults/font/size"), Some(&json!(14)));
        json_set(&mut doc, "/profiles/defaults/font/size", Value::Null);
        assert_eq!(doc.pointer("/profiles/defaults/font/size"), None);
        std::env::set_var("JAI_ATLAS_TEST", "C:\\Users\\Max");
        assert_eq!(expand("%JAI_ATLAS_TEST%\\a.json"), PathBuf::from("C:\\Users\\Max\\a.json"));
    }
}
